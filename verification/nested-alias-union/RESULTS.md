# Actual verification results — nested named projected reference joins

Restored official Rust 1.85.1 compiler, rust-std and Cargo 1.85.1 from offline supplied distribution archives into /mnt/data/rust-prefix.

`cargo check --locked --offline`: passed.
`cargo test --locked --offline --test inference nested_conditional_named_projected_borrow_x86 -- --exact --nocapture`: passed, 1 test.

Nine regression test suites, run serially:
- lib: 46 passed
- casts: 2 passed
- cli: 16 passed
- compound: 2 passed
- differential: 7 passed
- graph: 2 passed
- inference: 86 passed
- ir: 2 passed
- native: 22 passed
Total: 185 passed, 0 failed.

`cargo build --release --locked --offline`: passed.
`target/release/blitz --version`: blitz 0.4.47.
`git diff --check`: passed.

Initial compilation failed due to a closure borrowing `self` across a flat_map; corrected to an explicit collection loop. Targeted test initially had an invalid format string and unsupported else-if fixture; both corrected before successful verification. No Windows native execution tested. ARM64 maintenance-only; existing native and IR suites passed.
