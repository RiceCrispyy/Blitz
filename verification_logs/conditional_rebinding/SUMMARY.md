# Conditional mutable scalar-reference joins — verification

Source baseline: d22aa90. Target: Linux x86-64. Version: 0.4.47 (unchanged).

After final range-offset correction, all nine suites were rerun on this worktree, using single-threaded integration suites and individually bounded inference runs:
- library 58/58
- casts 2/2
- CLI 16/16
- compound 2/2
- differential 7/7
- graph 2/2
- inference 103/103 (six bounded batches)
- IR 2/2
- native 22/22
- **Total 214/214**

`cargo check --locked --offline`: passed. `cargo build --release --locked --offline`: passed; binary reports `blitz 0.4.47`. New conditional reference test ran optimized/unoptimized native x86-64 and compared with rustc; negative conflicting mutation rejected. Loop reference-value reassignment remains unsupported. No Windows native execution or physical ARM64 execution was claimed.
