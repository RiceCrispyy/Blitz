# Provenance identity audit — multi-leaf call arguments

Baseline: `f3f73d6` (303 verified tests). This checkpoint adds four automated tests (two library, two Linux native/rustc) and verifies 307/307.

## Reproduced defect and correction

The direct whole-record call-argument `Op::Address` identities changed from `(11,12)` to `(15,16)` after changing only an unrelated initializer. Backing origins stayed `(2,3)`. Baseline regression exited 101, while the corrected regression passes. The `visit_call_argument_sites` traversal (`src/ir.rs`, ~291) now supplies the callee and parameter index to the lexical prepass. For direct aggregate borrows, the prepass reserves one distinct pointer ID per ABI leaf from the aggregate parameter shape. `Lowerer::call_inputs` (`src/ir.rs`, ~1830-1870) uses the matching reserved leaf identity. Independent call sites and their leaves remain distinct; no aliasing inference is made from distinct IDs.

## Actual identity creation and remaining limitations

- Local and aggregate backing storage: `visit_local_declarations`, `stabilize_aggregate_storage`, and parameter setup in `lower_records`. Finite lexical declarations are reserved; dynamic heap storage allocations remain runtime-instance-dependent.
- Scalar call-argument pointers and loan keys: `visit_call_argument_sites` and `call_argument_identity`. Multi-leaf direct aggregate arguments are now reserved per argument and leaf. Boxed aggregate projection and dynamically formed call operands still have paths allocating temporary IDs during lowering.
- Parent reborrows: `Lowerer::call_inputs`, `projected_call_loans`, `loop_predecessor_origins`. Parent identities are correlated with origin, access width and mutability; some temporary keys remain lowering-dependent.
- Join tokens: `JoinLoanIdentities` interned by complete `LoanFact`, and `retain_loop_join_alternatives`/`retain_join_alternatives`. Canonical but not proof that all recursively reachable parent facts have a finite universe.
- Lifetime reservations: whole-aggregate signature loans remain range-free where appropriate, independently of precise returned-leaf pointer provenance. Return lifetime checks retain all possible origins.
- Runtime projections: bounded index reads and supported runtime-index scalar borrows use conservative aliasing; different site IDs do not imply disjoint runtime addresses.

## Quantitative replay evidence

The `canonical_nested_projected_loop_edges_x86` diagnostic test passes with an inner newly-joined-facts sequence `2,1,0`, and an outer `3,0`. The measured current state contains storage=2, references=2, parents=0, joins=3, facts=3. This is not a parent-heavy stress case.

`loop_distinct_signature_parents_x86` passes with pass 1: storage=5, references=3, parents=14, joins=5, facts=7, new_facts=4, cumulative_ssa=14, allocation_events=14; pass 2: same semantic counts, new_facts=0, cumulative_ssa=14, allocation_events=24. Repeated physical allocation events do not increase cumulative unique SSA identities in this example.

`aggregate_call_loops_provenance_stress_x86` passes in native debug/optimized and rustc; its two nested loop traces each finish in one pass, with zero loan facts. This demonstrates execution coverage but not multi-pass call-loan convergence.

Neither a fixed global finite universe nor monotonicity of all transfer functions has been proved. The 128-pass convergence safeguard remains mandatory; exhaustion must not result in unsafe acceptance. Windows x86-64 and physical ARM64 execution have not been verified.

## Verification commands and boundaries

- `cargo check --locked --offline`: passed
- `cargo test --locked --offline --lib`: 104/104
- Inference: 150/150 in four exact-name batches (37,38,37,38), after a combined invocation timed out following 130 passing tests
- `cargo test --locked --offline --test {casts,cli,compound,differential,graph,ir,native}`: all passed
- `cargo build --locked --offline --release`: passed; `target/release/blitz --version` = `blitz 0.4.47`
- Native Linux x86-64 optimized/unoptimized execution: new tests exit 42; rustc comparison also exits 42; invalid duplicate mutable aggregate call and signature-wide returned-reference lifetime violations rejected by both.
