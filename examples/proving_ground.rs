//! Proving-ground harness for `constraint-dynamics`: runs the README quick-start workload
//! 20 times, asserting its checks every iteration, and prints a deterministic
//! iteration count plus measured wall time. Same count on every machine;
//! elapsed time is the measured part. See docs/THOR-PROVING-GROUND.md.
#![allow(unused_variables, unused_mut)]

use constraint_dynamics::*;

fn main() {
    let iterations: u64 = 20;
    let start = std::time::Instant::now();
    let mut count_checksum: u64 = 0;
    for i in 0..iterations {
        count_checksum += i + 1;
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
    }
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    println!(
        "proving_ground crate=constraint-dynamics iterations={iterations} count_checksum={count_checksum} elapsed_ms={elapsed_ms:.3}"
    );
}
