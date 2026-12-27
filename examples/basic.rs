//! Basic example for `constraint-dynamics`, from the README quick-start (verified as a doctest where the crate includes it).
#![allow(unused_variables, unused_mut)]

use constraint_dynamics::*;

fn main() {
    // Build a constraint system
    let mut system: ConstraintSystem<i64> = ConstraintSystem::new();
    system.add_variable("x", Domain::Discrete(vec![1, 2, 3]));
    system.add_variable("y", Domain::Discrete(vec![1, 2, 3]));
    system.add_variable("z", Domain::Discrete(vec![1, 2, 3]));

    // Add constraints (graph coloring K3 with 3 colors)
    system.add_constraint(Constraint::inequality("x", "y"));
    system.add_constraint(Constraint::inequality("y", "z"));
    system.add_constraint(Constraint::inequality("x", "z"));

    // Propagate to achieve arc consistency
    let mut system = ArcConsistency3::run(system).unwrap();

    // Assign and verify
    system.assign("x", 1);
    system.assign("y", 2);
    system.assign("z", 3);
    assert!((system.overall_satisfaction() - 1.0).abs() < 1e-9);
    println!("constraint-dynamics basic example ok");
}
