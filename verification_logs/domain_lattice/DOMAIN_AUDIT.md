# Finite provenance domain — observed incremental verification

Starting revision: ff5665d. This increment changes the production `ProvenanceFacts` lattice interface and the while-loop replay update in `src/ir.rs`. It does not change the supported Rust subset, enable conditional Box consumption, or remove the replay safeguard.

## Actual production components

| Component | Production implementation | Current equality / ordering | Join / transfer | Finite-universe obligation |
| --- | --- | --- | --- | --- |
| Complete loan alternative `(storage, parent, offset)` | `LoanFact`, `ProvenanceFacts` | Exact tuple equality; set inclusion | Deterministic BTreeSet union; `join_assign`; `grows_from` rejects unexpected loss | Finite only if storage IDs, parent names and offsets have finite abstract universes |
| Synthetic loan identifiers | `JoinLoanIdentities`, `retain_join_alternatives`, `retain_loop_join_alternatives` | Semantic fact tuple interning, BTreeMap key equality | Reuses token for identical complete tuple across replay; removes obsolete materialized site keys before replacing | Recursively produced parent keys may enlarge input universe; not globally bounded |
| Branch reference alternatives | `conditional_reference_join_origins`, `loop_reference_origin_edges` | Complete origin/parent/offset tuples | Set union of reaching predecessor alternatives; break edges excluded from loop header, included in exit | Bounded conditional on predecessor facts |
| Replay header state | `Stmt::While` lowering and `loop_predecessor_origins` | Reconstructed reference, reborrow and offset maps; explicit provenance subset checks | Replay from baseline; update on strict growth of complete fact set; abort on nonmonotone facts | Map state and parent-key generation not globally proven finite; 128-pass guard retained |
| Ownership of Box | `Lowerer.boxes`, `box_slots`, `owned_value`, `free_boxes_except`, conditional `yes_boxes/no_boxes` merge | Concrete lexical owner maps, None denotes consumed | Move/take, drop, branch state equality check | Finite per lexical slots in a fixed lowering frame; repeated dynamic instances require a proven abstract owner distinction |
| Heap instruction IDs and address | `visit_heap_allocation_sites`, `heap_allocation_slots`, `Op::HeapAlloc` | Lexically reserved instruction IDs; runtime addresses differ | Every runtime execution allocates a new object; native ownership checks retained | Lexical instruction IDs finite, but not a sound proof of finite heap-instance alias abstraction |
| Projection offsets, unknown-range reservations | `heap_field_loans`, `write_loan_alternative` | Exact offset or absence (`None` reserves whole origin) | Parent/offset replaced atomically; whole-origin protection retained | Finite for fixed known record/array layouts; runtime index paths use conservative unknown ranges |
| Runtime references and storage | `Lowerer.references`, lexical `local_slots`, `aggregate_local_slots`, `aggregate_borrow_slots` | Current map with pointer/element/mutability/storage origin | Transfer, scoped expiry, loop joins | SSA IDs are not themselves a complete finite ownership abstraction |
| Lifetime and return origin restrictions | `loop_predecessor_origins`, `emit_return`, call lowering | Origin alternatives plus parent/offset metadata | Reject invalid origin lifetime or conflicting mutable ancestry | Requires finite abstract region/parent name identity universe |

## Properties actually executed

- `provenance_domain_join_laws_with_parent_offsets_and_reservations`: 32 complete fact subsets; all pairwise commutative, inflationary and idempotent unions; all 32^3 associative triples, including distinct ownership origins, shared/mutable parents, projected offsets and range-free reservations.
- `loop_join_transfer_monotone_for_finite_parent_alternatives`: eight subsets of three complete parent-loan facts are transferred through the actual loop join writer and predecessor reader. All inclusion-ordered input pairs produce inclusion-ordered output sets; precisely three synthetic semantic tokens were interned across the transfers.
- This checks *specific* joins and a supported finite transfer family. It does **not** prove all lowering transfers monotone: expiring loans, conditional ownership assignments, dynamic heap creation and recursion through synthetic parent names remain open proof obligations.

## Runtime evidence

All nine existing suites passed including native Linux x86-64 and rustc differential tests. A measured parent-heavy loop with `BLITZ_PROVENANCE_DIAGNOSTICS=1` ran three equivalent instances, each with two passes; each pass contained 14 parent relationships, five synthetic join identities and seven complete facts. Newly introduced facts were 4 then 0; cumulative unique SSA IDs remained 12 while allocation events increased from 12 to 20. Wall-time/RSS for the targeted rustc-comparison Cargo test invocation: 0.17 s / 87496 KB. Optimized release compilation: 13.62 s / 450216 KB peak RSS. These are environment-local observations only.

## Outstanding correctness and termination arguments

1. Establish a finite abstract universe for recursively generated parent-loan keys and for heap ownership identities under repeated dynamic allocations.
2. Model definitely available, definitely moved, and conditionally available ownership states with justified joins; current conditional outer Box moves remain conservatively unsupported.
3. Prove monotonicity (under an appropriate product ordering) of every replay transfer, including loan expiry and ownership moves, not merely fact unions.
4. Justify a fixed-point scheduling bound or worklist termination for the whole analysis before replacing the 128-pass safeguard.

`AGENTS.md` is unchanged; no Windows execution or ARM64/BlitzVM expansion was performed.
