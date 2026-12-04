# Provenance identity audit — boxed aggregate call leaves (2026-12-04)

Baseline: `d058335` (307 verified regressions). Added one library identity regression and two Linux-native/rustc tests, now 310/310.

## Baseline and fix

`boxed_aggregate_call_leaf_identities_ignore_unrelated_temporaries` compiled the actual source through `compile_source`. `sum(&*p)` had leaf call input IDs [14,16] when preceded by `let padding=1` but [18,20] when preceded by `let padding=1+2+3`, while the source-level call site was unchanged. The baseline test exited 101 for the expected behavioral assertion (see baseline_failure.log). The corrected test passes.

`Lowerer::call_inputs` in `src/ir.rs` now applies the lexical `call_aggregate_leaf_slots` (reserved by `visit_call_argument_sites` in `lower_records`) to boxed direct aggregate call leaves. Every leaf still computes its runtime heap offset via `heap_reference_layout`/`heap_offset`. The emitted `Copy` transfers that computed address into the reserved leaf pointer ID; the temporary loan key uses that reserved ID. Individual leaf identities and boxed allocation origins remain distinct concepts. The existing whole-box conservative conflict reservation remains intact. No disjointness is inferred from leaf-pointer inequality.

## Actual identity construction paths and finite-domain gaps

- Lexical scalar/aggregate storage: `visit_local_declarations`, `stabilize_aggregate_storage`, `lower_records` in `src/ir.rs`. Finite source declarations, but the repeated dynamic heap allocation instances have no proven finite *concrete* identity universe.
- Scalar/aggregate argument creation: `visit_call_argument_sites`, `call_argument_identity`, `call_aggregate_leaf_slots`, `Lowerer::call_inputs`. Lexical reservation is finite per call site and aggregate type bounded by existing 256-leaf layout restrictions. Boxed runtime offset arithmetic still creates intermediate `heap_offset` SSA temporaries; these are *not* semantic borrow identities.
- Parent loans and ancestor metadata: `Lowerer::projected_call_loans`, `loop_predecessor_origins`, `reference`/`reborrow` mappings. Unbounded repeated parent ancestry without a fixed canonical site abstraction remains unproven.
- Synthetic join loans: `JoinLoanIdentities` interns complete `LoanFact` keys, and `retain_loop_join_alternatives` does canonical set merging. Finite height is conditional on a fixed finite fact universe; recursive parent-fact closure has not been proven finite.
- Lifetime reservations: whole-aggregate loans use range-free storage origins where required; field-specific pointer offsets do not weaken signature-wide borrow lifetime. Returned projected references retain their caller-loan ancestry.
- Dynamic projection/heap storage: runtime index selection and allocation-site representation remain conservative; two dynamically live boxes must not be identified as the same physical allocation.

## Executed validation

- Library baseline: exit 101, `[14,16] != [18,20]`; after production edit: passed, 105/105 library tests.
- Linux x86-64: `boxed_aggregate_call_leaves_and_returned_projection_x86` and `boxed_aggregate_reference_call_nested_loop_stress_x86` both passed unoptimized and optimized native execution and rustc exit-42 differential checks. Negative overlapping mutable aggregate calls and dropping a Box while a returned projected reference is live were rejected by Blitz and rustc.
- Inference: 152/152 tests in five bounded exact-name batches: 38,38,38,19,19. The first attempted 38-test fourth batch timed out before completion, so the remaining 38 tests were executed in two new batches.
- Other integration suites: casts=2, cli=16, compound=2, differential=7, graph=2, ir=2, native=22, all passed.
- Offline `cargo check --locked --offline`: passed. Optimized release built and executable reports `blitz 0.4.47`.

## Actual diagnostics: `BLITZ_PROVENANCE_DIAGNOSTICS`

- 1,2,3-level boxed-call stress: all compiled; logged 1,2,3 separate loop analyses respectively, each with one replay pass and no additional joined facts. Current abstract reference/parent state for those examples is empty at loop snapshot, so these do not prove parent-loan convergence. Peak memory: 5180, 5248, 5296 KiB (CLI process, `/usr/bin/time`); wall-time rounded to 0.00s (insufficient timing resolution).
- Existing parent-heavy `loop_header_signature_conflicts_x86`: pass 1 storage=5, reference=3, parent=14, join=5, facts=7, new_facts=4, cumulative_ssa=14, allocation_events=14; pass 2 same semantic counts, new_facts=0, cumulative_ssa=14, allocation_events=24. This test verifies multi-pass state stabilization but is not a complete fixed-point termination proof.

The complete semantic fact universe is not proven finite, and all analysis transfers are not proven monotonic. Retain the 128-pass safeguard. Windows x86-64 execution remains unverified; no ARM64/BlitzVM changes were made.
