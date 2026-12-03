# Mutable scalar reference-binding rebinding — verified incremental scope

Baseline: bcb22c7. Production change: src/ir.rs.

Implemented: scalar reference bindings declared with `let mut` can be rebound in straight-line code using `&place` or a matching named reference; a stable pointer slot is updated and conservative reference-origin metadata is kept. Reject mismatched referent type/mutability, immutable binding reassignment, and reassignment with live child reborrows. For safety, reassignment inside a nested conditional or loop remains rejected pending predecessor-specific reference-region joins. Conditional reference initializers and aggregate bindings retain their existing restrictions; this is not full Rust NLL.

Verification: cargo check offline passed; targeted mutable_shared_reference_binding_reassignment_x86 passed (native x86-64 optimized and unoptimized, rustc same exit status 42, three negative cases). All nine suites passed: lib 58, casts 2, cli 16, compound 2, differential 7, graph 2, inference 102, ir 2, native 22 = 213. Inference was executed as 102 bounded standalone cases, 20+20+20+20+20+2. Optimized offline release passed and executable version is blitz 0.4.47. Logs are in this directory. Windows native not verified; ARM64 maintained only.
