# Loop terminal-edge liveness verification
Baseline: c82b84d. Rust 1.85.1, edition 2024, offline Linux x86-64.

Commands:
- cargo check --locked --offline
- cargo test --locked --offline --lib -- --test-threads=1
- cargo test --locked --offline --test {casts,cli,compound,differential,graph,inference,ir,native} -- --test-threads=1 (each suite separately)
- cargo build --locked --offline --release
- target/release/blitz --version

Passes: library 51; casts 2; CLI 16; compound 2; differential 7; graph 2; inference 98; IR 2; native 22. Total 202/202. Release reports blitz 0.4.47. Original new test fixture was unsound against rustc E0506 and was repaired before passing validation; final negative case confirms rejection on both compilers.
