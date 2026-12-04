# Aggregate lexical storage identity verification

Baseline: 711be9053e857d979b354bedbf76a2488d804760 (Blitz 0.4.47).

Production: lexical reservations for statically sized record and array leaf slots in `src/ir.rs`; array element zero retains the descending-stack slot orientation used by raw pointer offsets. Iteration-local escape validation includes aggregate reserved slots. No alteration to `ProvenanceFacts`, `JoinLoanIdentities`, or the 128-pass safeguard.

Observed regression before correction: `aggregate_declaration_identity_independent_of_allocation_order` failed on `[12, 19, 25]` versus `[16, 23, 29]`. After correction the targeted test passes. The first edit attempt failed with `SyntaxError: unterminated string literal` before applying any change; a corrected script applied the changes. The first full inference run reached its command timeout after 124 completed tests. The initial array reservation order failed `bounded_raw_pointer_offsets` (exit 1 versus 42). Reversing reserved array slot order fixed it. An intermediate direct test execution lacked the Rust toolchain on PATH and failed while trying to invoke `rustc`; re-execution with the required PATH passed.

Final test runs: library 84/84; inference 144/144 (two independent 72-test batches); native 22/22; CLI 16/16; differential 7/7; casts 2/2; compound 2/2; graph 2/2; IR 2/2. Total 281 tests passed, none failed or ignored. Inference integration includes positive optimized/unoptimized x86-64 native versus rustc and negative iteration-local record/array projection escapes compared against rustc. Offline Cargo check passed; optimized release build passed and executable identifies Blitz 0.4.47.

Scope: lexical identity stabilization for statically sized record and array declarations. It does not prove correct identity behavior for all dynamic/heap allocation sites and does not establish global dataflow convergence. The existing 128-pass replay cap remains. Windows native execution and physical ARM64 are not verified.
