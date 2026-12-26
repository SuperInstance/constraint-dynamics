//! Symmetry detection and exploitation.

use crate::constraint::{Constraint, ConstraintSystem, Domain, NumericValue};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymmetryGroup {
    pub variables: Vec<String>,
    pub orbits: Vec<Vec<String>>,
    pub reduction_factor: usize,
}

impl SymmetryGroup {
    fn factorial(n: usize) -> usize {
        (1..=n)
            .try_fold(1usize, |acc, i| acc.checked_mul(i))
            .unwrap_or(usize::MAX)
    }

    pub fn compute_reduction_factor(&mut self) {
        self.reduction_factor = Self::factorial(self.variables.len()).max(1);
    }
}

pub struct SymmetryDetector;

impl SymmetryDetector {
    pub fn detect<V: NumericValue>(system: &ConstraintSystem<V>) -> Vec<SymmetryGroup> {
        let mut all_vars: Vec<String> = system.variables.keys().cloned().collect();
        all_vars.sort();
        let mut groups: Vec<SymmetryGroup> = Vec::new();
        let mut assigned: HashSet<String> = HashSet::new();

        for i in 0..all_vars.len() {
            if assigned.contains(&all_vars[i]) {
                continue;
            }
            let mut group_vars = vec![all_vars[i].clone()];
            assigned.insert(all_vars[i].clone());

            for j in (i + 1)..all_vars.len() {
                if assigned.contains(&all_vars[j]) {
                    continue;
                }
                if Self::are_symmetric(system, &all_vars[i], &all_vars[j]) {
                    group_vars.push(all_vars[j].clone());
                    assigned.insert(all_vars[j].clone());
                }
            }

            if group_vars.len() > 1 {
                let mut group = SymmetryGroup {
                    variables: group_vars.clone(),
                    orbits: vec![group_vars],
                    reduction_factor: 1,
                };
                group.compute_reduction_factor();
                groups.push(group);
            }
        }
        groups
    }

    /// True if exchanging the two names leaves domains, assignments and the
    /// weighted constraints exactly as they were.
    fn are_symmetric<V: NumericValue>(system: &ConstraintSystem<V>, a: &str, b: &str) -> bool {
        let domain = |name: &str| match system.variables.get(name) {
            Some(Domain::Discrete(d)) => {
                let mut bits: Vec<u64> = d.iter().map(|v| v.to_f64().to_bits()).collect();
                bits.sort_unstable();
                format!("{bits:?}")
            }
            other => format!("{other:?}"),
        };
        domain(a) == domain(b)
            && system.assignments.get(a) == system.assignments.get(b)
            && Self::shape(system, |v| v)
                == Self::shape(system, |v| {
                    if v == a {
                        b
                    } else if v == b {
                        a
                    } else {
                        v
                    }
                })
    }

    /// The constraints after renaming, in an order that ignores what does not matter.
    fn shape<'a, V: NumericValue>(
        system: &'a ConstraintSystem<V>,
        rename: impl Fn(&'a str) -> &'a str,
    ) -> Vec<String> {
        let mut out: Vec<String> = system
            .constraints
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let mut vars: Vec<&str> = c.variables().into_iter().map(&rename).collect();
                let kind = match c {
                    Constraint::Equality { .. } => "eq".to_string(),
                    Constraint::Inequality { .. } => "ne".to_string(),
                    Constraint::Resource { total, .. } => format!("res {total}"),
                    Constraint::Temporal { gap, .. } => format!("time {gap:?}"),
                    Constraint::Dependency { .. } => "dep".to_string(),
                    Constraint::MutualExclusion { .. } => "mutex".to_string(),
                };
                // Order matters only for these two.
                if !matches!(
                    c,
                    Constraint::Temporal { .. } | Constraint::Dependency { .. }
                ) {
                    vars.sort_unstable();
                }
                format!("{kind} {} {vars:?}", system.weight(i))
            })
            .collect();
        out.sort();
        out
    }

    pub fn total_reduction(groups: &[SymmetryGroup]) -> usize {
        groups
            .iter()
            .map(|g| g.reduction_factor)
            .fold(1usize, usize::saturating_mul)
    }

    /// Orders each group (`v[0] <= v[1] <= ...`) with zero-gap Temporal
    /// constraints. Interchangeable values can always be sorted, so a
    /// satisfiable system stays satisfiable.
    pub fn break_symmetries<V: NumericValue>(
        system: &mut ConstraintSystem<V>,
        groups: &[SymmetryGroup],
    ) {
        for group in groups {
            for pair in group.variables.windows(2) {
                system.add_constraint(Constraint::temporal(&pair[0], &pair[1], Duration::ZERO));
            }
        }
    }
}
