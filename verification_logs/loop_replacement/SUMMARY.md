# Loop-origin replacement checkpoint

- Production change: `src/ir.rs::retain_loop_join_alternatives` replaces existing same-loop synthetic origins, parent regions and projection offset metadata on each reification.
- Added regression: `loop_replacement_removes_only_obsolete_same_edge_origins`.
- Test results: library 67, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 106 (individual bounded runs), IR 2, native 22; **226 passed, zero failed**.
- Offline Cargo check and optimized release build passed; executable `blitz 0.4.47`.
- Limitation: general path-sensitive convergence and true per-iteration origin replacement remain unimplemented.
