# Heap allocation-site and parent-loan transfer verification — 2026-12-04

Baseline: `32b595bac1464e21abb753f6022aa8ba330904f8` (316 verified tests).

## Baseline and corrected behavior

- Added `box_argument_site_ignores_unrelated_temporary_order` against unchanged `heap_allocation_identity` / lexical pre-reservation. Baseline `cargo test --locked --offline --lib box_argument_site_ignores_unrelated_temporary_order` exited 101: SSA `Op::HeapAlloc` IDs `[2,5]` versus `[6,9]` under an unrelated arithmetic initializer. The call-argument Box creation itself is supported.
- Extended the existing `heap_allocation_slots` lexical reservation walker to all `Box::new` expression occurrences, traversing calls, returns, conditionals, assignments, arrays, records and nested operands. No new identity subsystem or runtime object abstraction was added. This is a **stable allocation instruction ID**, not a claim that multiple executions of the instruction refer to the same heap allocation.
- Corrected regression passes. `returned_heap_site_and_dynamic_call_instances_are_stable` confirms stable return-expression allocation IDs.
- `heap_return_site_two_live_owners_cross_backend_x86` exercises two simultaneously live `Box` results from the **same function allocation site**, borrowing one and destroying the other, in optimized/unoptimized native Linux x86-64 and rustc. Both compilers reject destroying the borrowed one instead.
- `heap_return_site_multiple_live_owner_scaling_x86` executes 2, 3 and 4 simultaneously live `Box` results of the same allocation site on optimized/unoptimized Linux x86-64 and rustc. All return exit 42.
- `repeated_real_loop_parent_transfers_reuse_semantic_tokens` exercises the production `retain_loop_join_alternatives` and `loop_predecessor_origins` transfer operations through 256 equivalent replays with reverse predecessor ordering. Three distinct semantic loan facts retain three interned tokens and two distinct parent-loan relationships. A manually inserted cyclic mutable ancestry is rejected. This is transfer-level invariant testing, not a demonstration that arbitrary recursive parent identities are reachable by valid programs.

## Complete regression verification

- `cargo check --locked --offline`: passed.
- Library: **111/111**.
- Inference: **157/157**, four predetermined bounded batches **40 + 40 + 40 + 37** (each executed, exit 0).
- Native: **22/22**; rustc differential: **7/7**; CLI: **16/16**; casts, compound, graph, IR: **2/2 each**.
- Grand total: **321/321**, preserving all 316 previous regressions and adding five tests.
- `cargo build --locked --offline --release`: passed; release executable reports `blitz 0.4.47`.

## Measured provenance diagnostics

- `BLITZ_PROVENANCE_DIAGNOSTICS=1` on `canonical_nested_projected_loop_edges_x86`: inner loop passes introduce facts **2, 1, 0** with **2 storage / 2 reference / 0 parent / 3 join / 3 complete facts**; cumulative unique SSA **38** remains constant while allocation events rise **38, 45, 52**. Outer join introduced **3, 0** facts in two passes. These are emitted analysis snapshots, not cumulative concrete heap allocations.
- `BLITZ_PROVENANCE_DIAGNOSTICS=1` on `loop_distinct_signature_parents_x86`: two passes; **5 storage / 3 reference / 14 parent relationships / 5 join / 7 facts**, newly introduced **4, 0**; cumulative SSA IDs **12, 12**, allocation events **12, 20**. Equivalent executions repeat the same counts.
- The heap-owner scaling test exercises multiple live instances, but does not itself include a loop fixed-point snapshot. The parent-heavy snapshot is a different program. No claim of joint heap + live parent chain convergence is made.

## Abstract domain and remaining obligations

- **Heap instruction site**: lexical expression node, equality by stable preassigned numeric SSA ID within a function. This set is finite because the parsed AST is finite. It is not a semantic equality comparison of concrete heap objects.
- **Runtime heap object**: each execution of `Op::HeapAlloc` produces a different heap object. The new preassignment does not conflate concrete live objects or perform strong updates on a summarized heap identity. A sound finite abstract domain for multiple dynamic instances has **not** been implemented.
- **Loan facts / joins**: `ProvenanceFacts` uses canonical ordered sets, `JoinLoanIdentities` interns tuples including origins and opaque immediate-parent names. For a fixed finite fact universe, subset order / union joins have finite height and are idempotent, associative and commutative. However, no proof currently bounds the reachable recursively generated parent-name universe for arbitrary valid programs.
- **Transfers**: reassignments, loan kills, loop and conditional joins may replace states, so complete-transfer monotonicity is still unproven under a globally specified ordering. The 128-pass guard remains intact.
- **Unsupported/generalization**: allocation sites in the supported AST now get reserved instruction IDs, but ownership-aware heap abstraction for dynamically repeating allocations and branch-dependent Box consumption remain outstanding. Physical ARM64 and Windows x86-64 execution are unverified. No ARM64/BlitzVM implementation expansion in this increment.

`AGENTS.md` unchanged. No existing tests were weakened, disabled or removed.
