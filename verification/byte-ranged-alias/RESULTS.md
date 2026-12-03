# Byte-range projected loan verification — 2026-12-03

Source baseline: `1121a34`.
Offline toolchain activation: `export PATH=/mnt/data/rust-prefix/bin:$PATH` (Rust/Cargo 1.85.1).

- `cargo check --locked --offline`: passed.
- `cargo test --locked --offline --test inference byte_ranged_projected_field_loans_x86 -- --test-threads=1`: passed, 1/1.
- Nine regression suites: library 46, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 89, IR 2, native 22; **188/188 passed**.
- Inference aggregate invocation timed out after starting; all 89 individual test names from the same test executable subsequently passed using `--exact` with bounded invocations. See `inference-bounded.log` and `inference-done.txt`.
- `cargo build --release --locked --offline`: passed.
- `target/release/blitz --version`: `blitz 0.4.47`.
- `git diff --check`: passed.

Linux x86-64 native debug/optimized and rustc validated by the targeted regression. Windows runtime and physical ARM64 execution not tested. No version promotion.
