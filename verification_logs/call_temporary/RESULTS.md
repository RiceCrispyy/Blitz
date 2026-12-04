# Call-site temporary loan identity increment (2026-12-04)

Baseline: 3e4b48235b6e9f22b6e8b0044304f72a1c3495e7 (Blitz 0.4.47; 299 existing tests).

## Test-first evidence

`call_site_temporary_reference_identity_independent_of_temporary_order` was added to `src/ir.rs` and run against unmodified production code. `cargo test --locked --offline --lib call_site_temporary_reference_identity_independent_of_temporary_order` failed (exit 101) with actual reference address pairs `[(4, 1)]` versus `[(8, 1)]`; the same local storage origin had different pointer identities after unrelated temporary operations. See `baseline.log`.

## Implementation

`src/ir.rs` now lexically reserves a pair `(reference pointer ID, temporary loan token)` for each named or directly borrowed call argument via `visit_call_argument_sites`; this covers calls in statements, nested expressions, conditionals, loops, and function tails. Production `call_inputs` uses these stable IDs for supported scalar reference call arguments and named/box-derived reborrows. Each argument position and syntactic call site has an independent reservation. Replayed source sites reuse the same tokens; no hash-based or recursively generated identity keys are introduced.

Multi-leaf aggregate direct borrow arguments retain per-leaf assignment to avoid conflating independent ABI leaf pointers; their call temporary identities are not yet stabilized by this scalar-focused implementation. Supported borrowed projection source/parent metadata and all preexisting lifetime and alias checks remain in place. No change to the 128-pass safeguard.

An early production test run still failed because the visitor missed the function tail expression; the source visitor was corrected and the original targeted test subsequently passed. A second correction restored distinct per-leaf aggregate call pointer identities after the initial scalar-focused replacement affected the multi-leaf path.

## Verification

- Offline `cargo check --locked --offline`: passed.
- Library suite: 102 passed; 0 failed (three added tests).
- Inference suite: 148 total. Combined command timed out after 136 recorded successes; the 12 remaining cases were identified from the test binary inventory and executed individually, each passing. No inference test was counted without execution.
- Casts 2/2, CLI 16/16, compound 2/2, graph 2/2, IR 2/2, differential 7/7 and native 22/22 passed.
- Total 303/303 completed across nine suites; all 299 previously recorded tests retained.
- New native test `call_site_temporary_loans_x86_rustc`: optimized and unoptimized x86-64 native return code 42, rustc return 42, overlapping mutable direct arguments rejected by both.
- Separate nested-loop call fixture (`call_loop.rs`) compiled with Blitz native and rustc; both exit 42.
- Optimized `cargo build --locked --offline --release`: passed in 13.52s; executable version `blitz 0.4.47`.
- `git diff --check`: passed for production and regression source.

## Observed diagnostics

`BLITZ_PROVENANCE_DIAGNOSTICS=1 target/release/blitz ir verification_logs/call_temporary/call_loop.rs` reported two loop sites with pass numbers `1` and `1`, current storage/ref `1/1` at each, parent relationships `1/0`, complete facts `2/1`, new facts `0/0`, cumulative unique SSA identities `17/19` and allocation events `17/19`. This is one small representative program; it neither establishes replay-wide termination nor proves that every synthetic temporary loan has a bounded identity universe.

## Limitations

Lexical call-site argument slots are local to one lowering of the syntax tree. Direct multi-leaf aggregate arguments, synthesized temporary expressions not mapped to source AST nodes, and more general path-sensitive lifetime reservation still need separate verification and architectural work. Windows execution unverified. ARM64 and BlitzVM expansion deferred.
