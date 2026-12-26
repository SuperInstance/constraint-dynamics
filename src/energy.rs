//! Constraint energy landscape: gradient descent and simulated annealing.

use crate::constraint::{ConstraintSystem, Domain, NumericValue};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub type State = HashMap<String, i64>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnergyLandscape {
    pub states: Vec<State>,
    pub energy: Vec<f64>,
    pub transitions: Vec<(usize, usize, f64)>,
}

impl EnergyLandscape {
    pub fn new() -> Self {
        Self {
            states: Vec::new(),
            energy: Vec::new(),
            transitions: Vec::new(),
        }
    }

    pub fn add_state(&mut self, state: State, energy: f64) -> usize {
        let idx = self.states.len();
        self.states.push(state);
        self.energy.push(energy);
        idx
    }

    /// Records a transition between two existing states.
    pub fn add_transition(&mut self, from: usize, to: usize, barrier: f64) -> bool {
        let known = from < self.states.len() && to < self.states.len();
        if known {
            self.transitions.push((from, to, barrier));
        }
        known
    }

    /// Lowest finite energy; states with NaN or infinite energy are not ranked.
    pub fn global_minimum(&self) -> Option<(usize, f64)> {
        self.energy
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, e)| e.is_finite())
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    pub fn local_minima(&self) -> Vec<usize> {
        let mut lowest: Vec<bool> = self.energy.iter().map(|e| e.is_finite()).collect();
        for &(a, b, _) in &self.transitions {
            for (x, y) in [(a, b), (b, a)] {
                if let (Some(&ex), Some(&ey)) = (self.energy.get(x), self.energy.get(y)) {
                    // A neighbour with unknown energy does not prove a minimum.
                    if x != y && (ey.is_nan() || ey < ex) {
                        lowest[x] = false;
                    }
                }
            }
        }
        (0..lowest.len()).filter(|&i| lowest[i]).collect()
    }
}

impl Default for EnergyLandscape {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Gradient Descent
// ---------------------------------------------------------------------------

pub struct GradientDescent {
    /// Not used: every step is 1.
    pub learning_rate: f64,
    pub max_iterations: usize,
    pub tolerance: f64,
}

impl GradientDescent {
    pub fn new(learning_rate: f64, max_iterations: usize) -> Self {
        Self {
            learning_rate,
            max_iterations,
            tolerance: 1e-8,
        }
    }

    /// Greedy search: move one assigned variable by 1 when that lowers the
    /// energy, staying inside its domain. Stops at a local minimum. Returns the
    /// final assignments and their energy.
    pub fn run<V: NumericValue>(
        &self,
        system: &mut ConstraintSystem<V>,
    ) -> (HashMap<String, V>, f64) {
        let mut names: Vec<String> = system.assignments.keys().cloned().collect();
        names.sort();
        for _ in 0..self.max_iterations {
            let mut energy = system.total_violation();
            if energy < self.tolerance {
                break;
            }
            let mut moved = false;
            for name in &names {
                let original = system.assignments[name];
                for delta in [-1.0, 1.0] {
                    let value = V::from_f64(original.to_f64() + delta);
                    let allowed = match system.variables.get(name) {
                        Some(Domain::Discrete(d)) => d.contains(&value),
                        Some(Domain::Continuous { lo, hi }) => {
                            (*lo..=*hi).contains(&value.to_f64())
                        }
                        Some(Domain::Unbounded) | None => true,
                    };
                    if !allowed {
                        continue;
                    }
                    system.assignments.insert(name.clone(), value);
                    let next = system.total_violation();
                    if next < energy {
                        energy = next;
                        moved = true;
                        break;
                    }
                    system.assignments.insert(name.clone(), original);
                }
            }
            if !moved {
                break;
            }
        }
        (system.assignments.clone(), system.total_violation())
    }
}

// ---------------------------------------------------------------------------
// Simulated Annealing
// ---------------------------------------------------------------------------

mod rng {
    pub struct Rng {
        state: u64,
    }
    impl Rng {
        pub fn new(seed: u64) -> Self {
            Self {
                state: if seed == 0 { 1 } else { seed },
            }
        }
        pub fn next_u64(&mut self) -> u64 {
            self.state ^= self.state << 13;
            self.state ^= self.state >> 7;
            self.state ^= self.state << 17;
            self.state
        }
        pub fn next_f64(&mut self) -> f64 {
            (self.next_u64() as f64) / (u64::MAX as f64)
        }
    }
}

pub struct SimulatedAnnealing {
    pub initial_temperature: f64,
    pub cooling_rate: f64,
    pub max_iterations: usize,
    pub min_temperature: f64,
}

impl SimulatedAnnealing {
    pub fn new(initial_temp: f64, cooling_rate: f64, max_iterations: usize) -> Self {
        Self {
            initial_temperature: initial_temp,
            cooling_rate,
            max_iterations,
            min_temperature: 1e-6,
        }
    }

    pub fn run<V: NumericValue>(
        &self,
        system: &mut ConstraintSystem<V>,
        domains: &HashMap<String, Vec<i64>>,
        seed: u64,
    ) -> (f64, HashMap<String, V>) {
        let mut rng = rng::Rng::new(seed);
        let mut temperature = self.initial_temperature;

        // Sorted, so that a seed gives the same run every time.
        let mut var_names: Vec<&String> = domains.keys().collect();
        var_names.sort();

        // Initialize random
        for &var in &var_names {
            let vals = &domains[var];
            if !vals.is_empty() {
                let idx = (rng.next_u64() as usize) % vals.len();
                system.assign(var, V::from_f64(vals[idx] as f64));
            }
        }

        let mut current_energy = system.total_violation();
        let mut best_energy = current_energy;
        let mut best_assignments = system.assignments.clone();

        if var_names.is_empty() {
            return (best_energy, best_assignments);
        }

        for _ in 0..self.max_iterations {
            // Also stops on a NaN or non-positive temperature.
            if !(temperature > 0.0 && temperature >= self.min_temperature) {
                break;
            }

            let vi = (rng.next_u64() as usize) % var_names.len();
            let var = var_names[vi];
            let vals = match domains.get(var) {
                Some(v) if !v.is_empty() => v,
                _ => continue,
            };

            let new_val = vals[(rng.next_u64() as usize) % vals.len()];
            let old_val = system.assignments.get(var).copied();

            system.assign(var, V::from_f64(new_val as f64));
            let new_energy = system.total_violation();
            let delta = new_energy - current_energy;

            if delta < 0.0 || rng.next_f64() < (-delta / temperature).exp().min(1.0) {
                current_energy = new_energy;
                if current_energy < best_energy {
                    best_energy = current_energy;
                    best_assignments = system.assignments.clone();
                }
            } else {
                if let Some(old) = old_val {
                    system.assign(var, old);
                }
            }

            temperature *= self.cooling_rate;
        }

        (best_energy, best_assignments)
    }
}
