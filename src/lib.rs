//! # Constraint Dynamics
//!
//! The physics of constraints — how constraints propagate, collide, and create
//! emergent structure in agent systems.
//!
//! Constraints aren't limitations. They're the structure that makes complex
//! behavior possible. This library implements constraint propagation, conflict
//! resolution, energy landscapes, and emergent pattern detection.
//!
//! # Example
//!
//! ```
//! //! Basic example for `constraint-dynamics`, from the README quick-start (verified as a doctest where the crate includes it).
//! #![allow(unused_variables, unused_mut)]
//!
//! use constraint_dynamics::*;
//!
//! fn main() {
//!     // Build a constraint system
//!     let mut system: ConstraintSystem<i64> = ConstraintSystem::new();
//!     system.add_variable("x", Domain::Discrete(vec![1, 2, 3]));
//!     system.add_variable("y", Domain::Discrete(vec![1, 2, 3]));
//!     system.add_variable("z", Domain::Discrete(vec![1, 2, 3]));
//!
//!     // Add constraints (graph coloring K3 with 3 colors)
//!     system.add_constraint(Constraint::inequality("x", "y"));
//!     system.add_constraint(Constraint::inequality("y", "z"));
//!     system.add_constraint(Constraint::inequality("x", "z"));
//!
//!     // Propagate to achieve arc consistency
//!     let mut system = ArcConsistency3::run(system).unwrap();
//!
//!     // Assign and verify
//!     system.assign("x", 1);
//!     system.assign("y", 2);
//!     system.assign("z", 3);
//!     assert!((system.overall_satisfaction() - 1.0).abs() < 1e-9);
//!     println!("constraint-dynamics basic example ok");
//! }
//! ```
//!

pub mod collision;
pub mod constraint;
pub mod dynamics;
pub mod emergence;
pub mod energy;
pub mod propagation;
pub mod symmetry;

pub use collision::{Collision, CollisionDetector, ConflictResolution};

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;
pub use constraint::{
    Constraint, ConstraintSystem, Domain, NumericValue, Satisfaction, SatisfactionLevel,
};
pub use dynamics::{ConstraintDynamics, ConstraintMomentum, ConstraintVelocity};
pub use emergence::{EmergenceDetector, EmergentPattern, PatternType};
pub use energy::{EnergyLandscape, GradientDescent, SimulatedAnnealing};
pub use propagation::{ArcConsistency3, ForwardChecker, PropagationEngine};
pub use symmetry::{SymmetryDetector, SymmetryGroup};

#[cfg(test)]
#[allow(clippy::module_inception)]
mod tests;
