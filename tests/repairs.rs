use constraint_dynamics::*;
use std::time::Duration;

type System = ConstraintSystem<i64>;
type C = Constraint<i64>;

fn system(domains: &[&[i64]], constraints: Vec<C>) -> System {
    let mut s = System::new();
    for (i, d) in domains.iter().enumerate() {
        s.add_variable(format!("v{i}"), Domain::Discrete(d.to_vec()));
    }
    for c in constraints {
        s.add_constraint(c);
    }
    s
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn random(r: &mut Rng) -> System {
    let n = 2 + r.below(3);
    let mut s = System::new();
    for i in 0..n {
        let d: Vec<i64> = (-1..3).filter(|_| r.below(3) > 0).collect();
        let d = if d.is_empty() { vec![0] } else { d };
        s.add_variable(format!("v{i}"), Domain::Discrete(d));
    }
    for _ in 0..1 + r.below(4) {
        let mut v = || format!("v{}", r.below(n));
        let (a, b, c) = (v(), v(), v());
        let k = r.below(5);
        s.add_constraint(match k {
            0 => C::equality(a, b),
            1 => C::inequality(a, b),
            2 => C::resource("r", r.below(5) as f64 - 2.0, vec![a, b, c]),
            3 => C::temporal(a, b, Duration::from_secs(r.below(2))),
            _ => C::mutual_exclusion(vec![a, b, c]),
        });
    }
    s
}

/// Every full assignment that violates none of the chosen constraints.
fn solutions(s: &System, chosen: &[usize]) -> Vec<std::collections::HashMap<String, i64>> {
    let mut out = vec![std::collections::HashMap::new()];
    for (name, d) in &s.variables {
        let Domain::Discrete(values) = d else {
            unreachable!()
        };
        out = out
            .iter()
            .flat_map(|a| {
                values.iter().map(move |v| {
                    let mut a = a.clone();
                    a.insert(name.clone(), *v);
                    a
                })
            })
            .collect();
    }
    out.retain(|a| {
        chosen
            .iter()
            .all(|&i| !s.constraints[i].evaluate(a).is_violated())
    });
    out
}

#[test]
fn propagation_never_removes_a_value_that_is_in_a_solution() {
    let mut r = Rng(1);
    for case in 0..2000 {
        let original = random(&mut r);
        let all: Vec<usize> = (0..original.constraints.len()).collect();
        let sols = solutions(&original, &all);
        let mut pruned = original.clone();
        let ok = PropagationEngine::ac3(&mut pruned).unwrap();
        assert!(ok || sols.is_empty(), "case {case}");
        for s in &sols {
            for (name, v) in s {
                let Domain::Discrete(d) = &pruned.variables[name] else {
                    unreachable!()
                };
                assert!(d.contains(v), "case {case}: {name}={v} removed");
            }
        }
    }
}

#[test]
fn symmetry_is_a_real_swap_and_breaking_it_keeps_a_solution() {
    let s = system(
        &[&[1], &[1]],
        vec![
            C::resource("a", 5.0, vec!["v0".into()]),
            C::resource("b", 100.0, vec!["v1".into()]),
        ],
    );
    assert!(SymmetryDetector::detect(&s).is_empty());

    let mut r = Rng(2);
    for case in 0..2000 {
        let mut s = random(&mut r);
        let groups = SymmetryDetector::detect(&s);
        let before: Vec<usize> = (0..s.constraints.len()).collect();
        let had = !solutions(&s, &before).is_empty();
        SymmetryDetector::break_symmetries(&mut s, &groups);
        let after: Vec<usize> = (0..s.constraints.len()).collect();
        assert_eq!(had, !solutions(&s, &after).is_empty(), "case {case}");
    }
}

#[test]
fn removing_a_constraint_removes_it() {
    let mut s = system(
        &[&[6]],
        vec![
            C::resource("a", 5.0, vec!["v0".into()]),
            C::resource("b", 1.0, vec!["v0".into()]),
        ],
    );
    s.assign("v0", 6);
    let mut d = ConstraintDynamics::new(s);
    d.tighten(1, 2.0).unwrap();
    assert_eq!(d.system.weights[&1], 3.0);
    d.remove_constraint(0).unwrap();
    assert_eq!(d.system.constraint_count(), 1);
    assert_eq!(d.step(), 3.0);
    assert!(!d.is_converging(0));
    assert!(d.relax(0, f64::NAN).is_err());
}

#[test]
fn gradient_descent_returns_its_last_improvement_inside_the_domain() {
    let mut s = system(&[&[5, 6]], vec![C::resource("a", 5.0, vec!["v0".into()])]);
    s.assign("v0", 6);
    let (best, energy) = GradientDescent::new(1.0, 1).run(&mut s);
    assert_eq!((best["v0"], energy), (5, 0.0));
}

#[test]
fn annealing_is_reproducible() {
    let run = || {
        let mut s = system(
            &[],
            vec![C::mutual_exclusion(
                (0..8).map(|i| format!("v{i}")).collect(),
            )],
        );
        let d = (0..8)
            .map(|i| (format!("v{i}"), (0..8).collect()))
            .collect();
        SimulatedAnnealing::new(5.0, 0.99, 40).run(&mut s, &d, 7)
    };
    let first = run();
    for _ in 0..5 {
        assert_eq!(first, run());
    }
}

#[test]
fn nan_and_unassigned_never_count_as_satisfied() {
    let nan = [("a", f64::NAN), ("b", f64::NAN)]
        .map(|(k, v)| (k.to_string(), v))
        .into();
    assert!(Constraint::<f64>::inequality("a", "b")
        .evaluate(&nan)
        .is_violated());
    let one = [("a".to_string(), 1i64)].into();
    assert!(!C::mutual_exclusion(vec!["a".into(), "b".into()])
        .evaluate(&one)
        .is_satisfied());
}

#[test]
fn the_core_is_unsatisfiable_and_minimal() {
    let mut r = Rng(3);
    for case in 0..1000 {
        let s = random(&mut r);
        let all: Vec<usize> = (0..s.constraints.len()).collect();
        let core = CollisionDetector::unsatisfiable_core(&s).unwrap();
        assert_eq!(
            core.is_empty(),
            !solutions(&s, &all).is_empty(),
            "case {case}"
        );
        if !core.is_empty() {
            assert!(solutions(&s, &core).is_empty(), "case {case}");
            for skip in &core {
                let rest: Vec<usize> = core.iter().copied().filter(|i| i != skip).collect();
                assert!(!solutions(&s, &rest).is_empty(), "case {case}");
            }
        }
    }
}
