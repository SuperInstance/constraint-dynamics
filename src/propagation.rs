//! Constraint propagation engine: AC-3, forward checking, backjumping.

use crate::constraint::{Constraint, ConstraintSystem, Domain, NumericValue};
use anyhow::{bail, Result};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct Arc {
    pub variable: String,
    pub constraint_idx: usize,
}

pub struct PropagationEngine;

impl PropagationEngine {
    pub fn ac3<V: NumericValue>(system: &mut ConstraintSystem<V>) -> Result<bool> {
        if system.variables.values().any(Domain::is_empty)
            || !system.violated_constraints().is_empty()
        {
            return Ok(false);
        }
        let mut queue: VecDeque<Arc> = VecDeque::new();

        for (ci, c) in system.constraints.iter().enumerate() {
            for v in c.variables() {
                queue.push_back(Arc {
                    variable: v.to_string(),
                    constraint_idx: ci,
                });
            }
        }

        while let Some(arc) = queue.pop_front() {
            if Self::revise(system, &arc)? {
                if let Some(Domain::Discrete(vals)) = system.variables.get(&arc.variable) {
                    if vals.is_empty() {
                        return Ok(false);
                    }
                }
                for (ci, c) in system.constraints.iter().enumerate() {
                    if c.variables().contains(&arc.variable.as_str()) {
                        for v2 in c.variables() {
                            if v2 != arc.variable {
                                queue.push_back(Arc {
                                    variable: v2.to_string(),
                                    constraint_idx: ci,
                                });
                            }
                        }
                    }
                }
            }
        }

        system.propagation_queue.clear();
        Ok(true)
    }

    fn revise<V: NumericValue>(system: &mut ConstraintSystem<V>, arc: &Arc) -> Result<bool> {
        let constraint = system.constraints.get(arc.constraint_idx).cloned();
        let Some(constraint) = constraint else {
            return Ok(false);
        };

        let domain = system.variables.get(&arc.variable).cloned();
        let Some(domain) = domain else {
            return Ok(false);
        };

        match domain {
            Domain::Discrete(values) => {
                let surviving: Vec<V> = values
                    .iter()
                    .filter(|val| has_support(system, &constraint, &arc.variable, val))
                    .cloned()
                    .collect();

                if surviving.len() < values.len() {
                    system
                        .variables
                        .insert(arc.variable.clone(), Domain::Discrete(surviving));
                    return Ok(true);
                }
                Ok(false)
            }
            Domain::Continuous { .. } | Domain::Unbounded => Ok(false),
        }
    }
}

/// Can `constraint` still be met with `variable = value`? Values are removed only
/// when the answer is certainly no; MutualExclusion is checked pair by pair.
fn has_support<V: NumericValue>(
    system: &ConstraintSystem<V>,
    constraint: &Constraint<V>,
    variable: &str,
    value: &V,
) -> bool {
    let mut test = system.assignments.clone();
    test.insert(variable.to_string(), *value);
    if !value.to_f64().is_finite() {
        return false;
    }
    let vars = constraint.variables();
    // Values the other variable can take; None if they cannot be listed.
    let options = |name: &str| -> Option<Vec<V>> {
        match (test.get(name), system.variables.get(name)) {
            (Some(v), _) => Some(vec![*v]),
            (None, Some(Domain::Discrete(d))) => Some(d.clone()),
            _ => None,
        }
    };
    let pair_ok = |a: &str, b: &str, test_constraint: &Constraint<V>| {
        let other = if a == variable { b } else { a };
        let Some(values) = options(other) else {
            return true;
        };
        values.into_iter().any(|v| {
            let mut t = test.clone();
            t.insert(other.to_string(), v);
            !test_constraint.evaluate(&t).is_violated()
        })
    };
    match constraint {
        Constraint::Dependency { .. } => true,
        Constraint::Resource {
            total, usage_vars, ..
        } => {
            // The smallest possible sum decides.
            let mut least = 0.0;
            for name in usage_vars {
                let Some(values) = options(name) else {
                    return true;
                };
                let smallest = values
                    .iter()
                    .map(|v| v.to_f64())
                    .filter(|v| v.is_finite())
                    .reduce(f64::min);
                match smallest {
                    Some(x) => least += x,
                    None => return false,
                }
            }
            least <= *total
        }
        Constraint::MutualExclusion { variables } => {
            let mine = variables.iter().filter(|v| v.as_str() == variable).count();
            mine < 2
                && variables
                    .iter()
                    .filter(|v| v.as_str() != variable)
                    .all(|other| options(other).is_none_or(|d| d.iter().any(|v| v != value)))
        }
        _ => match vars.as_slice() {
            [a, b] if a != b => pair_ok(a, b, constraint),
            _ => !constraint.evaluate(&test).is_violated(),
        },
    }
}

pub struct ArcConsistency3;

impl ArcConsistency3 {
    pub fn run<V: NumericValue>(mut system: ConstraintSystem<V>) -> Result<ConstraintSystem<V>> {
        if PropagationEngine::ac3(&mut system)? {
            Ok(system)
        } else {
            bail!("AC-3: unsatisfiable (domain wipe-out)")
        }
    }
}

pub struct ForwardChecker;

impl ForwardChecker {
    pub fn check<V: NumericValue>(
        system: &mut ConstraintSystem<V>,
        variable: &str,
    ) -> Result<bool> {
        if !system.assignments.contains_key(variable) {
            return Ok(true);
        }

        let mut consistent = true;

        for i in 0..system.constraints.len() {
            let constraint = system.constraints[i].clone();
            let vars = constraint.variables();
            if !vars.contains(&variable) {
                continue;
            }
            if constraint.evaluate(&system.assignments).is_violated() {
                consistent = false;
            }

            for other_var in vars {
                if system.assignments.contains_key(other_var) {
                    continue;
                }

                if let Some(Domain::Discrete(vals)) = system.variables.get(other_var).cloned() {
                    let surviving: Vec<V> = vals
                        .iter()
                        .filter(|v| has_support(system, &constraint, other_var, v))
                        .cloned()
                        .collect();

                    if surviving.is_empty() {
                        consistent = false;
                    }
                    system
                        .variables
                        .insert(other_var.to_string(), Domain::Discrete(surviving));
                }
            }
        }

        Ok(consistent)
    }
}

#[derive(Debug, Clone, Default)]
pub struct BackjumpState {
    pub conflict_sets: HashMap<String, HashSet<String>>,
    pub assignment_order: Vec<String>,
}

impl BackjumpState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_conflict(&mut self, variable: impl Into<String>, culprit: impl Into<String>) {
        self.conflict_sets
            .entry(variable.into())
            .or_default()
            .insert(culprit.into());
    }

    pub fn backjump_target(&self, variable: &str) -> Option<usize> {
        let conflict = self.conflict_sets.get(variable)?;
        self.assignment_order
            .iter()
            .enumerate()
            .rfind(|(_, v)| conflict.contains(*v))
            .map(|(i, _)| i)
    }
}
