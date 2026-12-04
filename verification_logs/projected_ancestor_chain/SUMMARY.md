# Projected mutable ancestor loan validation — verified increment

Baseline: e928105. Production source: `src/ir.rs`.

`validate_mutable_parent_chain` traverses the recorded parent reborrow graph for each mutable predecessor origin, including synthetic projected alternatives. It rejects shared ancestor edges beyond the immediate parent and stops on repeated nodes (cyclic internal metadata), while allowing shared derived references. The validator is called by the predecessor-origin collector used in conditional joins, mutable reference forwarding, and loop provenance joins.

Verification (2026-12-03): `cargo check --locked --offline` passed; 73 library, 2 casts, 16 CLI, 2 compound, 7 rustc differential, 2 graph, 2 IR, 22 native, and 107 inference tests passed (233 total, zero failed). Inference ran as 107 isolated `--exact` invocations. Optimized offline release build passed and `target/release/blitz --version` printed `blitz 0.4.47`. See suite logs in this directory.

Scope: this is a conservative ancestor-chain safety validation, not full origin-specific projected-reference metadata convergence or general Rust NLL. Windows native execution remains unverified; ARM64 is maintenance-only.
