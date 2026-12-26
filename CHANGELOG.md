# Changelog

## 0.2.0

- Symmetry means the variables can really be swapped; breaking it orders them instead of forcing them equal.
- `remove_constraint` removes the constraint. `relax`, `tighten` and `step` use the constraint's real weight; `step` applies velocities.
- Propagation no longer removes values that are part of a solution.
- Gradient descent and annealing keep their last improvement, give the same result for the same seed, and return values of type `V`.
- `unsatisfiable_core` returns a minimal core, as a `Result`.
- NaN, infinity and unassigned variables no longer count as satisfied.
