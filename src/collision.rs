//! Constraint collision detection and resolution.

use crate::constraint::{ConstraintSystem, Domain, NumericValue};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Collision {
    pub constraints: Vec<usize>,
    pub variables: Vec<String>,
    pub severity: f64,
    pub resolution: ConflictResolution,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ConflictResolution {
    RelaxLowest { relax_idx: usize, factor: f64 },
    RemoveNewest { remove_idx: usize },
    Emergent { description: String },
}

pub struct CollisionDetector;

impl CollisionDetector {
    pub fn detect<V: NumericValue>(system: &ConstraintSystem<V>) -> Vec<Collision> {
        // Violated constraints that share variables, directly or through others.
        let mut groups: Vec<(BTreeSet<&str>, Vec<usize>)> = Vec::new();
        for i in system.violated_constraints() {
            let mut vars: BTreeSet<&str> = system.constraints[i].variables().into_iter().collect();
            let mut ids = vec![i];
            groups.retain(|(v, g)| {
                let joins =
                    !v.is_disjoint(&system.constraints[i].variables().into_iter().collect());
                if joins {
                    vars.extend(v);
                    ids.extend(g);
                }
                !joins
            });
            ids.sort_unstable();
            groups.push((vars, ids));
        }

        groups
            .into_iter()
            .map(|(vars, ids)| {
                let relax_idx = ids
                    .iter()
                    .copied()
                    .min_by(|&a, &b| system.weight(a).total_cmp(&system.weight(b)))
                    .unwrap_or(ids[0]);
                Collision {
                    severity: ids.len() as f64,
                    constraints: ids,
                    variables: vars.into_iter().map(String::from).collect(),
                    resolution: ConflictResolution::RelaxLowest {
                        relax_idx,
                        factor: 0.5,
                    },
                }
            })
            .collect()
    }

    /// A minimal set of constraints that no choice from the variable domains can
    /// satisfy together (dropping any one makes it satisfiable). Empty if the
    /// whole system is satisfiable. Current assignments are ignored.
    ///
    /// Search is exhaustive; it is an error if a variable has no discrete domain
    /// or the search is too large.
    pub fn unsatisfiable_core<V: NumericValue>(system: &ConstraintSystem<V>) -> Result<Vec<usize>> {
        let mut budget = 2_000_000usize;
        let mut core: Vec<usize> = (0..system.constraints.len()).collect();
        if satisfiable(system, &core, &mut budget)? {
            return Ok(Vec::new());
        }
        for i in 0..system.constraints.len() {
            let rest: Vec<usize> = core.iter().copied().filter(|&c| c != i).collect();
            if !satisfiable(system, &rest, &mut budget)? {
                core = rest;
            }
        }
        Ok(core)
    }

    pub fn resolve<V: NumericValue>(
        system: &mut ConstraintSystem<V>,
        collision: &Collision,
    ) -> Result<()> {
        let index = match &collision.resolution {
            ConflictResolution::RelaxLowest { relax_idx, factor } => {
                if !(factor.is_finite() && *factor >= 0.0) {
                    bail!("factor {factor} is not usable");
                }
                Some(*relax_idx)
            }
            ConflictResolution::RemoveNewest { remove_idx } => Some(*remove_idx),
            ConflictResolution::Emergent { .. } => None,
        };
        if index.is_some_and(|i| i >= system.constraints.len()) {
            bail!("constraint index out of range");
        }
        match &collision.resolution {
            ConflictResolution::RelaxLowest { relax_idx, factor } => {
                let current = system.weight(*relax_idx);
                system.weights.insert(*relax_idx, current * factor);
                Ok(())
            }
            ConflictResolution::RemoveNewest { remove_idx } => {
                system.weights.insert(*remove_idx, 0.0);
                Ok(())
            }
            ConflictResolution::Emergent { .. } => Ok(()),
        }
    }

    /// True if all the listed constraints exist and none is violated by the
    /// current assignments.
    pub fn is_consistent<V: NumericValue>(
        system: &ConstraintSystem<V>,
        constraint_indices: &[usize],
    ) -> bool {
        constraint_indices.iter().all(|&i| {
            system
                .constraints
                .get(i)
                .is_some_and(|c| !c.evaluate(&system.assignments).is_violated())
        })
    }
}

/// Backtracking search for values that violate none of the chosen constraints.
fn satisfiable<V: NumericValue>(
    system: &ConstraintSystem<V>,
    chosen: &[usize],
    budget: &mut usize,
) -> Result<bool> {
    let names: BTreeSet<&str> = chosen
        .iter()
        .flat_map(|&i| system.constraints[i].variables())
        .collect();
    if names.len() > 1000 {
        bail!("not supported: more than 1000 variables");
    }
    let mut domains = Vec::new();
    for &name in &names {
        match system.variables.get(name) {
            Some(Domain::Discrete(d)) => domains.push((name, d)),
            _ => bail!("not known: {name} has no discrete domain"),
        }
    }
    // Check each constraint as soon as its last variable has a value.
    let mut due: Vec<Vec<usize>> = vec![Vec::new(); domains.len() + 1];
    for &i in chosen {
        let last = system.constraints[i]
            .variables()
            .iter()
            .filter_map(|v| domains.iter().position(|d| d.0 == *v))
            .max();
        due[last.map_or(0, |p| p + 1)].push(i);
    }
    fn search<V: NumericValue>(
        system: &ConstraintSystem<V>,
        domains: &[(&str, &Vec<V>)],
        due: &[Vec<usize>],
        values: &mut HashMap<String, V>,
        depth: usize,
        budget: &mut usize,
    ) -> Result<bool> {
        *budget = budget
            .checked_sub(1 + due[depth].len())
            .ok_or_else(|| anyhow::anyhow!("not known: search too large"))?;
        if due[depth]
            .iter()
            .any(|&i| system.constraints[i].evaluate(values).is_violated())
        {
            return Ok(false);
        }
        let Some((name, domain)) = domains.get(depth) else {
            return Ok(true);
        };
        for &v in domain.iter() {
            values.insert(name.to_string(), v);
            if search(system, domains, due, values, depth + 1, budget)? {
                return Ok(true);
            }
        }
        values.remove(*name);
        Ok(false)
    }
    search(system, &domains, &due, &mut HashMap::new(), 0, budget)
}
