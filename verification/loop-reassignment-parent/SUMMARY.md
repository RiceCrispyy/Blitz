# Verified named-source parent transfer across loop reference reassignment

Baseline: a4a1de8; source changed: src/ir.rs; regression: tests/inference.rs.
Toolchain: local Rust/Cargo 1.85.1 compatible, offline `--locked`.

- Offline cargo check: passed (`check.log`)
- Library: 60/60
- Casts: 2/2
- CLI: 16/16
- Compound: 2/2
- rustc differential: 7/7
- Graph: 2/2
- Inference: 106/106 in six bounded per-test batches (`inference-0.log` ... `inference-5.log`)
- IR: 2/2
- Native: 22/22
- Total: 219/219
- Optimized release: passed (`release.log`)
- Executable: blitz 0.4.47 (`version.log`)
- Rustc positive behavior and negative loan conflict: included in new inference regression.

A combined suite invocation reached its execution deadline during graph; graph and subsequent suites were rerun separately and passed. Do not infer general Rust lifetime correctness from these results.
