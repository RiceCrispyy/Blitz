# Implementation plan

## Completed milestone: 0.4.47 — static lifetimes and static storage

- [x] Module-level scalar, float, and 128-bit compile-time constants and initializer validation.
- [x] Genuine persistent scalar, wide and aggregate static storage with stable addresses, distinct identities, alignment and read-only mappings.
- [x] Serialize records, arrays, multidimensional arrays and repeated elements using existing internal aggregate layout.
- [x] Integrate scalar, wide and aggregate static reference returns, arguments, forwarding, reborrows and direct getter calls with provenance checking.
- [x] Verify native x86-64, ARM64 VM/ELF, differential rustc cases, negative lifetime tests and static write protection.
- [x] Run all existing suites in bounded batches (156/156 passing), offline optimized build and executable version check.

## Next actionable milestone: 0.4.48 (development only)

- [ ] Extend static provenance through richer nested expressions and reference-returning control flow without unsound lifetime upgrades.
- [ ] Improve aggregate layout and address descriptors to enable safe nested projections and future packed layouts.
- [ ] Add path-sensitive lifetime/borrow analysis and further cross-backend negative memory-safety tests.

## Longer-term work

- Packed/ABI-compatible memory layout, full ownership and lifetime semantics, generics, traits, standard library compatibility, compiler bootstrap and physical ARM64 hardware validation.

Do not increment a milestone until its documented acceptance requirements are verified.

## Recovery branch: outstanding before milestone advancement

- [x] Restore newest actually available source (0.4.47 verified archive).
- [x] Implement branch-sensitive scalar static-reference return lowering and add regression coverage (unverified).
- [ ] Restore Rust toolchain; compile and run cross-backend tests; diagnose and fix any failures.
- [ ] Retrieve and reconcile missing 0.4.48/0.4.49 updates if a newer checkpoint becomes accessible.
- [ ] Complete and verify remaining static aggregate, wide-reference and path-sensitive ownership features before release promotion.

## Recovery continuation (work in progress; acceptance still open)

- [x] Preserve accepted recovery ZIP and import its source into local Git history.
- [x] Execute toolchain discovery, package availability and official distribution access checks; preserve actual failures.
- [x] Modify production lowering for typed conditional scalar/aggregate static values, static arguments, aggregate/wide forwarding, scalar multidimensional projections and conservative branch ownership protection; add positive/negative regression cases. **Source implementation only; not verified.**
- [x] Provide a reproducible verification script and environment restoration instructions.
- [ ] Restore a permitted Rust 1.85.1-compatible environment and run `bash scripts/verify-recovery.sh`; fix compile or behavior failures without weakening tests. First check the newly authored static aggregate conditional merge and inference, then the complete prior suite.
- [ ] Add inferred (unannotated) conditional reference bindings, remaining nested subaggregate/record projections, and broader region/provenance analysis; verify and checkpoint incrementally.
- [ ] Reconcile original 0.4.48/0.4.49 source if it becomes available, then meet release criteria before advancing version.

## Offline recovery acceptance update
- [x] Restore rustc, rust-std and Cargo 1.85.1 locally; execute all verification-script commands (bounded batches after timeout).
- [x] Verify recovered conditional reference implementation and all 159 regression tests; optimized build passes.
- [ ] Continue unannotated conditional reference inference, nested subaggregate projections and broader lifetime analysis; original later archives remain missing.

## Conditional inference increment
- [x] Infer immutable conditional static scalar and aggregate references with matching branch types and static origins.
- [x] Implement fixed static subarray projection forwarding and scalar projection inference.
- [x] Verify expanded cross-backend/rustc cases, all 159 regression functions, and optimized build.
- [ ] Integrate static aggregate shape/type constraints more fully into inference; expand wide-reference inference and nested record layout/projections.
- [ ] Implement safe shorter-lived conditional reference joins and broader region analysis; only promote version after milestone acceptance.

## Projection/provenance increment
- [x] Infer static scalar leaf borrows and forward through function returns.
- [x] Use checked static subarray arithmetic; restore static provenance with nested block reference state.
- [x] Add cross-backend and rustc positives plus lifetime/bounds negatives; verify full regression and optimized build.
- [ ] Extend wide frontend reference-kind inference; recursively nested record layouts and safe shorter-lived joins.

## Next dependency after direct static-reference call dereference
Implement non-static call-result dereferencing only after deriving and validating the returned borrow region from actual arguments (including mutable/shared access checks); avoid treating the return address as universally static. Then extend aggregate layout descriptors for recursively nested records and projections without duplicating Linux and Windows frontends. Preserve existing native x86-64 regression coverage.

## Immediate borrowed call-result dereference (verified)
- [x] Accept `*f(args)` for safe scalar reference returns with validated input-origin lifetimes; reject raw pointers.
- [x] Add positive Linux optimized/unoptimized native execution, rustc comparisons and negative lifetime/type tests.
- [x] Verify 161/161 regressions, offline Cargo check, optimized release build and executable version.
- [ ] Implement general nested record layouts and references with explicit memory descriptors.
- [ ] Implement shorter-lived conditional joins with proper region analysis; Windows native execution remains unverified.

## Nested local record construction increment (verified)
- [x] Preserve declared nested record field identities during lowering.
- [x] Construct deeply nested local records from local record bindings and nested literals.
- [x] Reject nominally incompatible nested records, missing/duplicate fields and wrong scalar shapes.
- [x] Verify unoptimized/optimized Linux native execution, rustc comparison, all 163 regression functions and offline optimized build.
- [ ] Support safe assignment to nested local record sub-records and add general alignment-aware recursive layout descriptors.

## Next ABI layout task

Retain source declaration order and supported repr metadata in record declarations,
then map the checked natural-byte descriptor to native loads, stores, and argument
passing in an incrementally testable path. Preserve scalar-slot lowering for old
programs until byte-addressed tests and rustc comparisons pass.

## Representation-aware record milestone
- [x] Retain `#[repr(C)]` record metadata and declaration order in the frontend.
- [x] Propagate metadata to recursive byte-layout validation; reject unsupported attributes.
- [x] Verify nested source-order layout, native Linux execution (current slot ABI), and rustc matching behavior.
- [ ] Introduce byte-addressed record loads/stores; prove native x86-64 field offsets and alignment against C layout before enabling FFI.
- [ ] Separate Linux SysV and Windows x64 by-value aggregate ABI lowering.

## Next after typed scalar-reference stores

Preserve the verified typed scalar write path and tackle the remaining
byte-width/offset metadata for whole-aggregate references before enabling
boxed repr(C) whole-record mutable borrows. Do not conflate internal
scalar-slot aggregate bundles with external C ABI struct pointers.


## Completed incremental objective (2026-12-03)

Allow whole boxed repr(C) record references via typed aggregate leaf bundles
across calls, with optimized/unoptimized native execution and rustc comparison.
Verified 179/179 serial regression tests. Next implement region-sensitive
aggregate field-reference returns and further negative ownership tests.

2026-12-03 verified increment: named aggregate projected-return parent reborrow validation, with nested boxed `repr(C)` returned field runtime and negative tests. Next actionable: conditional returned-reference origin tracking across aggregate aliases, then broader path-sensitive borrow/ownership analysis. Keep Linux x86-64 primary; do not promote release without complete milestone acceptance.

## Next after conditional reference return verification
Implement region-safe conditional reference-valued local bindings with tracked origins and conservative rejection of incompatible or escaping loans. Verify Linux x86-64 optimized/unoptimized and rustc, then complete serial regressions before release promotion.

## Completed increment: conditional local scalar-reference joins (2026-12-03)

The compiler now supports `let r = if cond { a } else { b }` for named,
compatible scalar references while retaining both parent borrow edges and
scalar origins. Validation: Linux native optimized/unoptimized, rustc,
negative type/mutability cases, all 182 regressions, offline Cargo check,
release build. Next bounded task: direct `&place` conditional arms with
conservative loan-union analysis and lifetime escape rejection.

## Next after conditional direct-borrow binding support

Extend conditional reference provenance to field projections with explicit parent-loan descriptors; then improve path-sensitive region joins while preserving conservative escape rejection. Verify native Linux x86-64 with rustc differential testing before widening ABI support.

## Next after conditional boxed-field joins

Extend region-safe conditional reference joining to named projected reborrows (including aliases of the same allocation with differing offsets). Exercise loan expiration and conflicts under nested blocks and branches before relaxing any conservative rejections. General path-sensitive lifetime inference, full aggregate ABI, and Windows execution remain separate milestones.

## Next incremental borrowing capability
Extend conservative join-origin accounting to additional reborrow forms and verify that alternate loans expire consistently after their final use. Do not treat this as a complete region solver. Implement and compare on Linux x86-64 before considering Windows ABI changes; preserve existing ARM64 behavior.

## Following conditional-arm last-use verification (2026-12-03)
Next implement and test aggregate alias region joins that preserve both branch origins and detect conflicts with live nested projected references. Preserve conservative loop lifetimes until iteration-aware safety is established. The verified conditional-arm last-use change is recorded in `IMPLEMENTATION_STATUS.md` and `HANDOFF.md`.

## Next increment after projected alias expiration (2026-12-03)
Improve conflict checks for overlapping projected aggregate paths and nested conditional joins without broadening unsupported reference and layout forms. Maintain Linux x86-64 and rustc behavioral testing; preserve ARM64 regression coverage as maintenance-only.

## Next actionable compiler increment (after projected byte-range checks)
Extend path-sensitive region and loan expiry to overlapping nested aggregate projections across conditional joins. Preserve actual scalar widths and parent ownership; add positive disjoint and negative overlapping x86-64 cases and compare with rustc. Retain ARM64 in maintenance mode and do not claim C ABI or Windows native parity.

## Continuation after checked conditional projected loan ranges
Preserve the verified byte-range conflict checks; next investigate path-sensitive loan kills across nested conditional joins and overlapping *computed* aggregate projections, with targeted positive/negative rustc comparisons and Linux x86-64 execution. Do not infer general Rust NLL semantics from the current restricted branch-origin union.

## Current continuation after projected-origin deduplication

Verified: suppress duplicate inherited phantom origins when a conditional alias selects previously joined references. Continue with path-sensitive last-use expiration for projected conditional aggregate aliases, conservative loop handling, and explicit negative borrow-conflict tests. Linux x86-64 remains primary; Windows execution is not yet verified.

2026-12-03 continuation: after synthetic conditional region-key expiration, implement explicit branch-sensitive loan generation/kill sets for more precise nested alias liveness. Add differential negative tests to prevent premature loan release. Preserve existing target-specific ABI restrictions and Linux x86-64 regression baseline.

### Next after conditional scalar reborrow joins (2026-12-03)
Preserve the now-verified conditional named scalar reborrow branch. Extend region generation/kill tracking for nested aggregate projections without permitting dangling references or premature expiration. Keep native Linux x86-64 and rustc differential tests primary; Windows native execution remains unverified.

## Continuation after terminal-branch liveness
Preserve the verified terminating-arm loan handling. Next extend branch-sensitive liveness to projected aggregate reference origins and cases with nested terminating branches, without weakening conflict rejection on paths that reach a continuation. Keep Linux x86-64 and rustc behavioral comparisons as the acceptance gate; Windows native remains unverified, ARM64 maintenance-only.

## Post-de34089 verified incremental work
Completed nested terminating aggregate borrow regression and declaration-site liveness correction (196/196, offline check, release). Next: explicit path-sensitive generated/killed loan sets for aliases across conditional joins; preserve inherited origins and reject overlapping live mutable loans. Linux x86-64 is primary; Windows native remains unverified, ARM64 maintenance-only.

## Next after synthetic loan owner expiration

Add finer branch-specific creation and expiration tracking for nested aggregate projected loans, with live-conflict and safe-final-use rustc differential cases. Preserve verified x86-64 regression behavior and retain conservative handling of dynamic aliases.

## Continuation after reachable branch-effects verification

Preserve verified branch-sensitive continuation reachability. Next implement bounded loop backedge liveness for aggregate projections, with negative tests for live aliases and positive tests after final use. Avoid release version promotion until complete acceptance criteria are satisfied. Keep Linux x86-64 native and rustc differential behavior as the primary validation target.

## Next increment after loop-backedge liveness
Extend the conservative header-visible backedge loan model to distinguish loop `continue`, `break`, and normal exits, verifying that references retained on `continue` paths cannot be mutated prematurely. Prioritize Linux x86-64 rustc comparisons and invalid projection-borrow tests. Preserve the existing scalar-slot and `repr(C)` byte-layout separation.

### After loop terminal-edge tracking
Implement explicit loop-carried region state, distinguishing loop-local borrow creation from references that survive a `continue` backedge. Keep break-arm outer origins protected and retain conservative rejection of lifetime escapes. Prove safety with positive and negative native x86-64/rustc comparisons before relaxing additional lifetime checks.

### Verified loop edge state continuation (2026-12-03)
Separate loop fallthrough/continue/exit reference use sets are implemented and tested. Next increment: reason about reference definitions and kills across loop backedges, with targeted positive and negative rustc differential cases. Do not drop break-only outer borrow reads or change release metadata without full acceptance.

### Next after loop-edge binding identity
Extend loop-carried reference value joins with explicit predecessor states and convergence, preserving all possible loan origins and rejecting overlapping mutable loans. Add a positive native Linux x86-64 case and invalid lifetime cases compared against rustc. Keep frontend shadowing support separate from this loan-identity groundwork.

## Continuation after loop-carried origin-set joins (2026-12-03)
Preserve the verified alias-origin unions and parent-closure implementation.
Next increment: model predecessor-origin transfers across loop backedges for
supported reference reassignments, terminating with a monotone finite-set
fixed point. Test distinct branch origins, alias reassignment, loop exit and
conflicting mutation on optimized/unoptimized Linux x86-64 against rustc.
Keep Windows native testing separate and ARM64 in maintenance mode.

- Next: add properly typed mutable reference bindings and reassignment lowering, honoring referent lifetime and conditional predecessor origin unions. Verify optimized/unoptimized Linux x86-64 and negative conflicting-borrow cases before promoting this frontend capability.

### Next: conditional and loop reference-value joins
Extend mutable scalar-reference rebinding to nested conditionals and loops through predecessor-specific runtime pointer values and conservative region-origin unions. Preserve active child-reborrow relationships, heap-field offsets and proven static provenance, add positive/negative rustc differential tests, then rerun all nine suites and release checks. Straight-line reference rebinding is implemented and verified separately; do not claim full NLL or branch/loop reassignment support.

## Conditional mutable reference binding joins — development checkpoint
Starting at `d22aa90`, `src/ir.rs` now lowers straight-line mutable scalar-reference binding reassignments inside non-loop `if` arms, records each arm's resulting reference origins, and joins reachable provenance under synthetic loans owned by the outer reference binding. Runtime pointer writes retain the existing stable reference slot; terminal arms do not contribute origins to the join. Differing projected offsets lose range-specific precision rather than taking an arbitrary branch's offset. Assignments in loops remain rejected until backedge reference-value transfer and region convergence are implemented. This is a scoped improvement, not full Rust NLL or broad mutable aggregate-reference reassignment. Regression `conditional_mutable_reference_binding_joins_x86` checks both arms in optimized/unoptimized Linux x86-64 against rustc and rejects conflicting mutation after a join; the prior negative fixture now exercises unsupported loop reassignment. Keep v0.4.47 until release criteria are met. See `verification_logs/conditional_rebinding/` for actual suite outputs.

## 2026-12-03 — loop mutable-reference value joins (`loop_rebinding`)

Production `src/ir.rs` now lowers loop-local and conditional-loop scalar mutable reference reassignments. At a while-loop join it retains both the incoming/preheader reference origins and the body-exit origins under owner-scoped synthetic loans, preserving stable runtime pointer slots, parent reborrows, and only a universally shared projected-field offset. The conservative join accommodates zero iterations and repeated backedges; this is not a full path-sensitive fixed-point solver. Additional native x86-64 optimized/unoptimized rustc comparisons cover straight-line and conditional loop transfers, including the existing prior frontend-boundary fixture now converted to a positive test. An invalid mutation conflicting with the possible preheader origin is rejected. The full nine-suite regression passes 217/217; optimized build and executable version `blitz 0.4.47` pass. Logs: `verification_logs/loop_rebinding/`.

Remaining work: fine-grained edge-specific reachability for `break`/`continue` and complete NLL alias expiration; projected aggregate reference rebinding and Windows native execution remain unverified. Retain release metadata at 0.4.47 until its broader release criteria pass.

### Next after terminal loop-edge snapshots
- Refine exit-specific vs backedge-specific reference-value states using a
  monotone fixed-point join, retaining exit-only origins for post-loop checks.
- Expand nested aggregate projections and child reborrow conflict coverage,
  including rustc negative cases on `break`, `continue`, and mixed branches.
- Verify native Linux x86-64 first; do not claim Windows native verification.

## Latest implemented step and next action (2026-12-03)
Implemented synthetic aggregate alternative parent preservation at loop joins with deterministic duplicate elimination by origin tuple. Verified all nine suites and optimized release. Next: add explicit separate header-backedge and post-loop exit origin convergence, including nested aggregate projected references, with positive/negative rustc tests. Retain conservative guards until a proved path-sensitive solution exists.

### Next implementation after loop-edge partition
Replace conservative loop-header summary with explicit fixed-point transfer functions for mutable reference values, preserving per-edge parent and projected byte-range provenance. Include positive and negative rustc comparison and both native optimization settings; keep version 0.4.47 until wider milestone acceptance.

### Verified conditional-source reference parent transfer
- [x] Preserve old binding reborrow parent under an owner-scoped synthetic region key on reassignment.
- [x] Forward named-source synthetic alternate origins with their corresponding reborrow parents and verify types/mutability.
- [x] Add native/rustc positive and negative regression and rerun all nine suites and release build (219/219).
- [ ] Compute precise path-specific reference-value fixed points across loop backedges, with definition kills/gens and nested projected aggregate addresses.

### Verified loop predecessor join checks (2026-12-03)
- [x] Validate stable pointer storage slot across incoming, fallthrough, continue, and break provenance alternatives.
- [x] Preserve projected offsets from synthetic alternative or matching region metadata.
- [x] Add positive and negative unit tests, check Cargo, nine regressions (220/220), and optimized release.
- [ ] Implement actual iterative value-transfer convergence and edge-specific expiration for nested aggregate projections, with rustc-positive and -negative native tests.

### 2026-12-03 — missing loop-edge binding guard (unverified)
Production `src/ir.rs` now rejects a reachable loop predecessor that lacks an expected header-visible mutable reference binding rather than dropping that predecessor's loan origins. A unit regression covers preheader, fallthrough, continue and break states. `git diff --check` passed. The attempt to run `cargo test --locked --offline --lib loop_join_rejects_missing_carried_binding_on_each_reachable_edge` failed with `cargo: command not found` (exit 127). Full regressions and release compilation are pending; do not promote the compiler version or call this release verified.

## After verified loop projection transfer

Complete reference-value dataflow fixed-point transfer for multiple loop backedges with branch-specific origin replacement/expiration and nested projected aggregate aliases. Retain the loop-terminal-edge snapshot protection and per-alternative offset metadata. Add positive and negative native x86-64 comparisons against rustc and only promote release metadata after the full release gate.

## Verified loop projected-offset consistency increment (2026-12-03)

Building on `e4360da`, `src/ir.rs::loop_predecessor_origins` now rejects contradictory byte-offset metadata when the synthetic `$aggregate$` alternative and corresponding `$region$` alias describe the same projected reference. Previously it silently preferred one entry, risking an incorrect borrow-range check. New unit test `loop_join_rejects_conflicting_projected_offsets` covers rejection, matching offsets, and region-only metadata. All nine regression suites passed 223/223 (library 64, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 106, IR 2, native 22). The inference suite was verified in six bounded batches. Offline check and optimized release build passed; executable remains `blitz 0.4.47`. Verification logs: `verification_logs/loop_offset_consistency/`. This is a safety validation increment, not a complete fixed-point borrow solver. Next: represent branch-sensitive loop reference transfers and expiration without losing projected-parent and byte-range provenance.

## Next after verified loop canonicalization
Implement path-sensitive mutable reference-value transfer on each loop backedge and exit, with an iterated fixed-point lattice for generated/replaced origins and sound borrow expiration. Add rustc differential positive and negative nested projected aggregate cases. Canonical projected predecessor ordering is now implemented and verified (224/224 tests); it is not a substitute for the fixed-point solver.

## Verified loop generic-statement alias liveness continuation (2026-12-03)

The production `loan_loop_edges` fallback now resolves reads of loop-local aliases
through their tracked outer reference origins, rather than filtering all
shadowed names. This covers compound expressions and other statement forms on
fallthrough, `continue`, and exit edges. Added the unit regression
`loop_terminal_compound_alias_read_tracks_outer_origin`. All nine offline
regression suites passed (225/225; 66 library, 106 inference); optimized
release built successfully and reports `blitz 0.4.47`. Logs are in
`verification_logs/loop_generic_alias/`. This is a conservative liveness
correctness fix, **not** a complete fixed-point origin-replacement solver.
Next: implement and test sound strong reference-value transfers and convergence
across loop backedges, including aggregate projections.

## Verified loop-edge replacement transfer — 2026-12-03

Production `src/ir.rs::retain_loop_join_alternatives` now removes obsolete
synthetic `$aggregate$` / `$region$` alternatives for the **same** loop label
before recording a new converged predecessor-origin set. Prior append-only
reification could retain phantom parent loans and projected offsets when a
second transfer had fewer alternatives. Alternatives from other loops and
conditional joins are preserved. Added
`loop_replacement_removes_only_obsolete_same_edge_origins` with old/new parent,
projected offset, and cross-loop isolation assertions. Verification:
`cargo check --locked --offline`, nine regression suites (226/226: 67 library,
106 inference, 2 casts, 16 CLI, 2 compound, 7 differential, 2 graph, 2 IR,
22 native), and optimized release build all passed; executable identifies
`blitz 0.4.47`. Logs: `verification_logs/loop_replacement/`. This enables
sound replacement of synthetic metadata on an individual loop-join rebuild;
it is **not** yet a complete path-sensitive fixed-point reference solver.
Next: implement sound transfer-state convergence and removal of unreachable
reference origins across nested backedges, with rustc positive/negative cases.

## Verified conditional projected-origin join increment (2026-12-03)

Starting from `2fca338`, conditional mutable-reference joins now collect each reachable arm using the validated `loop_predecessor_origins` routine and preserve per-alternative parent reborrow and projected byte offsets when materializing `$aggregate$`/`$region$` entries. Previously, this lowering flattened nested synthetic alternatives to `(origin, None, None)`, losing critical metadata across nested conditional-to-loop joins. A new library regression checks projection parent/offset preservation, terminated-arm exclusion and slot mismatch rejection. All nine suites pass (227/227: library 68, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 106, IR 2, native 22); offline Cargo check and optimized release pass, executable remains 0.4.47. Logs: `verification_logs/conditional_projection_join/`. This does not implement general fixed-point reference replacement or full NLL. Next: analyze conditional arm joins after reference reassignment when terminating paths carry different loan histories; extend path-sensitive joins and rustc negative cross-backend coverage.

## Verified reference-assignment alternative transfer (2026-12-03)

The production scalar-reference reassignment path now forwards every named-source alternative with its individual parent reborrow and projected byte offset, using the validated predecessor-origin collector. It also snapshots an overwritten primary reference when its projected offset or parent changes even if its base origin is identical, and retains the overwritten projection metadata on synthetic keys. The new unit regression covers alternative provenance, conflicting offsets, and pointer-slot mismatches; `reassigned_conditional_reference_alternatives_x86` verifies optimized and unoptimized native x86-64 against rustc and confirms both reject a conflicting mutation. Nine suites passed (229/229: library 69, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 107, IR 2, native 22). Offline Cargo check and optimized release passed; executable identifies `blitz 0.4.47`. Logs: `verification_logs/reference_assignment_offsets/`. This is a targeted reassignment provenance fix, not a complete path-sensitive lifetime solver. Next: implement fixed-point transfer semantics for reference assignments across repeated loop backedges and nested projected aggregates.

## Verified loop-local alias strong transfer (2026-12-03)

Production `src/ir.rs::loan_loop_edges` now treats reassignment of a
**loop-local reference alias** as a replacement of its current per-path origin
set, including after a nested conditional. Previously it accumulated old
origins even when that local binding had been overwritten. Header-visible
references remain conservative across zero-iteration paths and backedges;
reads already performed by a previous initializer are never removed from the
recorded edge reads. The new unit regression verifies replacement (including
empty transfers) and conservative unions for carried outer bindings.

Offline Cargo check, all nine regression suites (230/230: 70 library,
2 casts, 16 CLI, 2 compound, 7 rustc differential, 2 graph, 107 inference,
2 IR, 22 native), and optimized release build passed. The graph test was
rerun separately after a combined invocation exceeded its command deadline;
all 107 inference tests ran individually. The executable remains `blitz
0.4.47`. Logs: `verification_logs/loop-local-transfer/`. Scope: precision in
loop-edge *alias liveness*, not a general fixed-point borrow checker or
reference-value phi solver. Next: implement convergent loop-header origin
transfers and negative differential tests for nested projected reborrows.

## Verified loop-value liveness fixed point (2026-12-03)
Starting from `98a58f8`, `src/ir.rs::loan_loop_edges` now performs
strong replacement of reference-alias origins within each execution path,
restores only branch-local declarations at conditional scope exit, and joins
header-visible alias values from normal fallthrough and `continue` edges to
a finite, monotone fixed point. `break` and `return` remain exit-only and
cannot feed a later iteration. The regression test checks a two-iteration
forwarding chain and isolation of break-only assignments. Existing negative
borrow safety and native/rustc differential suites remain green.

Verification: offline Cargo check, 231/231 tests across all nine suites
(71 library, 2 casts, 16 CLI, 2 compound, 7 differential, 2 graph, 107
inference, 2 IR, 22 native), optimized release and binary `blitz 0.4.47`.
Evidence: `verification_logs/loop_value_fixedpoint/`. The analysis is a
liveness transfer over binding-origin names; it does not implement complete
runtime pointer-value joins, projected-record fixed-point provenance or
Rust non-lexical lifetimes. Next: integrate edge-specific reference-value
metadata (projected byte offsets and parent reborrows) into the fixed-point
join, backed by negative rustc comparisons. Linux x86-64 is the verified
primary target; Windows native execution remains unverified.

## Verified loop predecessor parent-loan mutability (2026-12-03)

Starting from `15f1d56`, `src/ir.rs::loop_predecessor_origins` now rejects mutable incoming reference origins whose recorded parent reborrow is shared, including each synthetic `$aggregate$`/`$region$` projected alternative. Shared child references remain permitted with either shared or mutable parents. Unit coverage: `loop_projected_predecessors_validate_parent_mutability`. This safeguards conditional/loop/reassignment predecessor collection, but does not implement the complete projected-reference metadata fixed-point solver. Verification logs: `verification_logs/loop_parent_mutability/`; all nine suites passed (232 tests: 72 library, 2 casts, 16 CLI, 2 compound, 7 differential, 2 graph, 107 inference, 2 IR, 22 native). Offline Cargo check, optimized release build, and executable `blitz 0.4.47` passed. Linux x86-64 remains primary. Next: converge origin-specific parent/offset metadata through loop backedges, with native rustc-positive and negative conflicts.

## Next after projected ancestor validation

The predecessor collector now checks full recorded parent-loan mutability for mutable projected references. Implement origin-specific metadata state transitions (parent, byte offset, and replacement) across loop backedges, with convergence checks and positive/negative Linux x86-64 rustc differential tests. Do not promote the package version until broader milestone gates pass.

## Cyclic ancestry verification
Mutable cyclic ancestry now rejects; acyclic and shared-child cases remain covered. All nine suites passed (233/233), offline check and release build passed with Rust 1.85.1. Initial combined test command timed out; inference rerun with eight threads passed. Logs: verification_logs/cyclic_ancestry/. Next: projected metadata fixed-point transfer across loop backedges; not yet implemented. Offline toolchain installed under /mnt/data/toolchain.

## Executable isolation and representative provenance (2026-12-04)
Inference tests use atomically allocated temporary directories and a test-wide execution mutex. Prior ETXTBSY failures were at child launch; concurrent fork inheritance of writable descriptors is a plausible but unproven cause. The representative conditional/loop origin now retains its own parent and offset. All nine suites passed 233/233; offline check and optimized release passed. Logs: verification_logs/artifact_isolation/. Full repeated projected metadata transfer remains outstanding; next implement header-state transfer without conflating origins or emitting duplicate runtime operations. Version remains 0.4.47.

## Repeated loop metadata replay (2026-12-04)
Loop lowering replays from a cloned allocation/operation baseline, monotonically adding origin/parent/offset tuples to header alternatives, retaining only the final pass's instructions. Break edges remain exit-only. Binding processing is sorted; 128 passes is a conservative rejection limit. Shared named-reference assignment copies inherited ancestry instead of creating a child of the source binding; mutable assignment retains the existing reborrow rule. New two-iteration forwarding native optimized/unoptimized and rustc positive/negative test initially failed with a live-child diagnostic, then passed after the shared-copy fix. All nine suites passed 234/234, offline check and optimized release passed; version 0.4.47. Logs: verification_logs/projected_replay/. Combined suite command timed out; remaining suites rerun separately. This is not a complete lifetime solver: next validate nested projected aggregate forwarding, stable allocation identities and parent correlations across reassignment, and replace the bounded replay with a canonical finite dataflow domain. Windows remains unverified.

## Stable reassignment transfer identities (2026-12-04)
Reference reassignment reserves one IR identity per transfer rather than one per discovered alternative, reducing allocation-ID drift during replay. Shared copies preserve the complete parent tuple and overwritten provenance compares the full tuple. New nested-loop boxed nested-field forwarding test passes native optimized/unoptimized and rustc (42), with conflicting mutation rejected by both. All nine suites passed 235/235 (73 library, 109 inference, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR). Offline check and release passed; executable 0.4.47. Combined command timed out after suites completed; release rerun passed. Logs: verification_logs/stable_transfer/. Remaining: canonical finite provenance domain, stable identities in other lowering paths, loop-local lifetime escape checks and origin-specific mutable reborrow forwarding. The 128-pass conservative limit remains.

## Loop iteration-local lifetime guard (2026-12-04)
Loop joins reject scalar reference origins allocated at or after the loop baseline allocation boundary, including break-only alternatives; reserved static/external origins are excluded. This conservative guard may reject valid derived temporaries and is not a complete lifetime solver. New differential regression rejects fallthrough and break escapes in Blitz and rustc. Offline check, all nine suites (236/236: 110 inference, 73 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR) and release build passed; combined command timed out during release, rerun succeeded. Version 0.4.47. Logs: verification_logs/loop_local_escape/. Next: distinguish allocation identity from derived pointer identity, test continue and nested lifetime escapes, canonicalize origin tuples and improve mutable reborrow correlations. Bounded 128-pass replay remains.

## Canonical provenance tuple ordering (2026-12-04)
Predecessor and loop edge joins preserve the primary origin and sort remaining complete origin/parent/offset tuples independently of synthetic key names. The canonical ordering unit test now deliberately permutes key-to-origin order. Lifetime escape differential coverage adds continue and nested loop cases. All nine suites passed 236/236 after an initial differential ETXTBSY at bitwise native launch; differential tests now serialize writes and launches with a mutex, and all seven passed on rerun. Root OS race remains unconfirmed. Offline check and release passed, version 0.4.47. Logs: verification_logs/canonical_tuples/. Remaining: separate storage and derived pointer identities, canonical finite-height domain (128-pass cap remains), mutable reborrow correlations and path-sensitive lifetime analysis. Windows execution remains unverified.

## Dereference reborrow provenance (2026-12-04)
Scalar dereference reborrow declarations now validate and forward all predecessor origin tuples, preserving each byte offset and recording the immediate parent loan for each alternative. New nested-loop boxed-field regression compares optimized/unoptimized native execution (42) and conflicting mutation rejection with rustc. Offline check, 237/237 tests (111 inference, 73 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), and optimized release passed; combined command timed out after tests, release rerun passed. Version remains 0.4.47. Logs: verification_logs/reborrow_alternatives/. Remaining: assignment and returned-reference reborrow paths, storage versus derived pointer identity, finite-height domain and full lifetime analysis. The 128-pass cap remains; Windows native execution unverified.

## Dereference reborrow reassignment (2026-12-04)
Scalar reference reassignment now handles dereference reborrows, forwarding all validated source origins with their offsets and immediate parent. Self reborrow assignment is conservatively rejected. New nested-loop boxed-field assignment regression matches rustc (42) in optimized/unoptimized native execution and rejects conflicting mutation in both compilers. Offline check, all nine suites (238/238: 112 inference, 73 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), and optimized release passed. Version 0.4.47. Logs: verification_logs/reborrow_assignment/. Next: returned-reference call provenance, storage versus derived pointer identities, mutable reborrow coverage and finite-height domain; 128-pass cap and Windows verification limitations remain.

## Scalar returned-reference alternatives (2026-12-04)
Single-input scalar reference-returning calls with named arguments now propagate all validated predecessor origins and offsets, attaching the immediate parent loan to each alternative. New nested-loop boxed-field regression matches rustc (42) in optimized/unoptimized native execution and rejects conflicting mutation in both compilers. Offline check, all nine suites (239/239: 113 inference, 73 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), and optimized release passed. Combined command timed out after suites; release rerun passed. Version 0.4.47. Logs: verification_logs/returned_reference/. Next: multi-input region return provenance (currently flattens alternatives), direct projected arguments, storage versus derived pointer identities, finite-height domain and path-sensitive lifetime analysis. The 128-pass cap remains; Windows native execution unverified.

## Multi-input scalar returned-reference provenance (2026-12-04)
Named scalar region-union arguments now forward all validated predecessor origins, pairing each with its immediate parent and known offset. Direct boxed-field arguments retain offsets; aggregate arguments retain conservative legacy reservations. New nested-loop multi-input native optimized/unoptimized regression matches rustc (42) and rejects conflicting mutation in both. Offline check, all nine suites (240/240: 114 inference, 73 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), and optimized release passed. Combined command timed out during differential suite; complete differential rerun and remaining suites passed. Version remains 0.4.47. Logs: verification_logs/multi_return/. Remaining: correlate aggregate argument parent-only loans with storage alternatives, direct projected reborrow propagation, separate storage and derived pointer identities, finite-height domain and path-sensitive lifetime analysis. The 128-pass cap remains; Windows execution unverified.

## Aggregate region return backing origins (2026-12-04)
Multi-input scalar returns now resolve aggregate backing loans through reborrow ancestry, retaining parent correlations and conservatively reserving whole origins for unknown field selection, including direct projected arguments. Cyclic ancestry rejects. New aggregate-region native optimized/unoptimized test matches rustc (42), with conflicting mutation rejected by both. Offline check, 241/241 tests (115 inference, 73 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), and optimized release passed. Combined command timed out after suites; release rerun passed. Version 0.4.47. Logs: verification_logs/aggregate_return/. Next: single-input aggregate return backing origins, direct projection precision, stable storage identities and finite-height domain. Whole-origin reservation may overreject; 128-pass cap and Windows verification limitations remain.

## Single-input aggregate return backing origins (2026-12-04)
Single-input scalar returns from aggregate references now resolve backing origins rather than using the derived result pointer, and attach parent loans to synthetic alternatives. New native optimized/unoptimized and rustc comparison passes (42), conflicting mutation rejected by both. Offline check, all nine suites (242/242: 116 inference, 73 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), release and version 0.4.47 passed. Combined command timed out after differential; remaining suites rerun successfully. Logs: verification_logs/single_aggregate/. Next: direct projected scalar arguments in single-input calls, field precision, stable storage identities and finite-height domain. Whole-origin reservations, 128-pass cap and Windows verification limitations remain.

## Direct projected scalar return arguments (2026-12-04)
Single-input scalar calls with direct aggregate field reborrows now resolve backing storage origins and retain parent loans for alternatives instead of using a derived pointer as storage. New single_projected_argument_return_x86 test passes optimized/unoptimized native and rustc (42), with conflicting mutation rejected by both. Offline check, all nine suites (243/243: 117 inference, 73 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), and optimized release passed. Combined command timed out after regression suites; independent release succeeded. Version 0.4.47. Logs: verification_logs/single_projection/. Next: direct scalar dereference call arguments, field-specific precision and finite-height provenance domain. Whole-origin reservation may overreject; 128-pass cap and Windows verification limitations remain.

## Direct scalar dereference call arguments (2026-12-04)
Direct scalar dereference arguments now validate parent access and forward origin/offset alternatives through single- and multi-input scalar return paths. Call argument reservations conservatively track all backing origins. New nested-loop direct dereference test matches rustc (42) in optimized/unoptimized native execution and rejects conflicting mutation in both. Offline check, all nine suites (244/244: 118 inference, 73 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), release and version 0.4.47 passed. Combined command timed out after suites; release rerun passed. Logs: verification_logs/direct_deref/. Next: dedicated multi-input and mutable direct dereference tests, consistent call-wide origin conflict checks, field precision and finite-height domain. Conservative whole-origin reservations, 128-pass cap and Windows verification limitations remain.

## Named call origin reservations (2026-12-04)
Named scalar arguments with multiple provenance tuples now reserve every backing origin, retaining legacy single-origin field precision. Multi-input direct dereference regression matches rustc (42) in optimized/unoptimized native execution and rejects conflicting mutation. Offline check, all nine suites (245/245: 119 inference, 73 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), release and version 0.4.47 passed. Combined command timed out after casts; remaining suites rerun successfully. Logs: verification_logs/call_origins/. Next: unify projected and named argument reservations using origin/offset overlap, dedicated mutable direct dereference tests, finite-height domain. Current whole-origin reservations can overreject and mixed field-pointer/backing-origin keys remain incomplete; 128-pass cap and Windows verification limitations remain.

## Call-wide byte-range reservations (2026-12-04)
Scalar named, direct heap-field and dereference call arguments now share atomic origin/span reservations; aggregate reservations remain whole-origin. Known spans use checked half-open overlap, unknown spans conservatively overlap. New unit test covers alternative atomicity and overlapping spans; native mutable disjoint dereference test matches rustc (42) optimized/unoptimized and rejects duplicate mutable argument. Offline check, all nine suites (247/247: 74 library, 120 inference, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), release and version 0.4.47 passed. Timeouts resolved by separate batches; logs verification_logs/call_spans/. Remaining: projected aggregate reborrow call path still uses temporary loan checks rather than unified spans; unknown aggregate provenance and external pointer identities remain conservative/limited. Next unify that path without losing disjoint aggregate fields, then finite-height dataflow and lifetime precision. 128-pass cap remains; Windows execution unverified.

## Projected aggregate call reservations (2026-12-04)
Projected aggregate scalar call arguments now reserve matching backing loans and known byte spans through aggregate ancestry, deduplicating alternatives and rejecting cyclic ancestry. External ABI leaf pointers remain distinct; unmatched local projections conservatively reserve backing origins. New disjoint mutable aggregate field test matches rustc (42) optimized/unoptimized and rejects duplicate mutable field arguments. Offline check, all nine suites (248/248: 74 library, 121 inference, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), release and version 0.4.47 passed. Combined batch timed out after graph; IR rerun passed. Logs: verification_logs/projected_call_spans/. Next: unify named and whole aggregate reservations with projected leaf provenance; verify local boxed and joined aggregate alternatives, external identities, finite-height domain and path-sensitive lifetime analysis. The 128-pass cap remains; Windows execution unverified.

## Whole aggregate call reservations (2026-12-04)
Named and direct aggregate reborrows now collect leaf ancestry loans atomically, removing first-match pointer lookup. Boxed mutable aggregate regression matches rustc (42) optimized/unoptimized and rejects duplicate mutable borrowing. All nine suites passed (249 tests: 122 inference, 74 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR); release 0.4.47 verified separately after combined timeout. Logs: verification_logs/whole_aggregate/. Next: conditional aggregate joins, external storage identities, finite-height domain. Unknown ranges remain conservative, 128-pass cap remains, Windows unverified.

## Conditional aggregate joins (2026-12-04)
Existing aggregate reference bundles and direct reborrows of named bundles can now join leaf addresses while retaining both parent loans and origin/span alternatives. New native regression matches rustc (42) optimized/unoptimized and rejects mutation of alternate backing storage. Offline check, all nine suites (250 tests: 123 inference, 74 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), release and version 0.4.47 passed. Combined test command timed out at inference; inference and remaining suites rerun successfully. Logs: verification_logs/conditional_aggregate/. Next: direct storage and nested expression joins, boxed and external argument aliasing coverage, finite-height domain. Conservative parent suspension, 128-pass cap and Windows verification limitations remain.

## Direct conditional aggregate storage (2026-12-04)
Conditional aggregate joins now accept direct stack and boxed storage borrows, evaluating the condition before creating conservative arm loans. Two new regressions match rustc (42) optimized/unoptimized and reject conflicting mutation. All nine suites passed (252 tests: 125 inference, 74 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR); offline check and release 0.4.47 passed. Combined test command timed out at inference; inference and remaining suites rerun. Logs: verification_logs/conditional_direct/. Both arm loans are reserved conservatively, including possible same-storage rejection. Next: nested conditional aggregate expressions, external identity resolution and finite-height domain; 128-pass cap and Windows verification limitations remain.

## Nested conditional aggregate storage (2026-12-04)
Recursive aggregate-reference lowering now emits each arm inside its own runtime branch, joins leaf addresses, retains conservative alternative origin/span loans and checks compatible layouts and mutability. Nested condition evaluation uses protected Box ownership checks. Two new regressions match rustc (42) on native x86-64 optimized/unoptimized, reject conflicting backing-storage mutation, verify lazy side-effecting conditions for both outer outcomes, and reject unsupported conditional Box consumption. Final offline check, all nine regression suites (254 tests: 127 inference, 74 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), release and version 0.4.47 passed. Initial combined run timed out; rerun succeeded and all suites were rerun after the ownership refinement. Logs: verification_logs/nested_conditional/. Next: improve conditional loan precision and external storage identities, expand nested boxed aggregate and cross-backend negative coverage, finite-height domain. Both arms remain conservatively reserved; branch-dependent Box consumption remains unsupported; 128-pass cap and Windows verification limitations remain. No release promotion.

## Conditional sibling loan isolation (2026-12-04)
Conditional aggregate lowering validates sibling arms against the same incoming reference, reborrow and field-offset maps, then conservatively merges the arm loans. The same-storage nested boxed regression matches rustc (42) on optimized and unoptimized native x86-64 and rejects conflicting mutation. All nine suites passed (255 tests: 128 inference, 74 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR); offline check, release build and executable version 0.4.47 passed. Logs: verification_logs/conditional_sibling/. Next: audit branch-state merge and mixed external storage identities, cross-backend negative coverage and finite-height provenance. Post-join loans remain conservative; conditional outer Box consumption remains unsupported; 128-pass cap and Windows verification limitations remain. No release promotion.

## Conditional provenance merge hardening (2026-12-04)
Sibling aggregate loan maps now reject inconsistent shared keys rather than overwrite branch metadata; identical joined leaf reservations are sorted and deduplicated. New regression checks both conditional outcomes on optimized/unoptimized x86-64, ARM64 VM and ELF VM, matches rustc (42), and rejects mutation of either backing allocation. Offline check, all nine suites (256 tests: 129 inference, 74 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), optimized release and executable version 0.4.47 passed. Logs: verification_logs/conditional_merge/. Divergent same-key states are conservatively rejected rather than represented as a general disjunction. Next: external storage identity resolution and finite-height dataflow; conditional outer Box consumption, 128-pass cap and Windows/physical ARM64 verification limitations remain. No release promotion.

## Projected reference identity preservation (2026-12-04)
Projected scalar bindings now resolve deterministic leaf-specific origin alternatives and retain their byte offsets and parent relationships; named call reservations no longer replace known aggregate origins with derived pointer identities. Synthetic region keys resolve their corresponding aggregate loan entries during projected access checks. New conditional external aggregate regression matches rustc (42) for both branches on optimized/unoptimized x86-64 and rejects duplicate mutable projection. Initial targeted run exposed a false conflict, corrected and rerun. Final offline check, nine suites (257 tests: 130 inference, 74 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR), release and version 0.4.47 passed. Logs: verification_logs/projected_identity/. External ABI leaves remain distinct identities; scalar reference reassignment and returned projections still need equivalent leaf-specific forwarding audit. New regression does not exercise ARM64 or Windows. Finite-height domain, 128-pass cap, branch-dependent Box consumption remain outstanding. No release promotion.

## Projected reference reassignment (2026-12-04)
Scalar projected reassignment retains alternative backing origins, parent loans and byte offsets. Projected access validates derived scalar slots against backing spans only when a conflicting child requires it, preserving direct static reads and existing leaf precision. Initial three inference failures corrected; static recheck 13/13 and final nine suites 258/258 (131 inference, 74 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR). New conditional reassignment regression matches rustc (42) for both outcomes on optimized/unoptimized x86-64, ARM64 VM and ELF VM; duplicate mutable projection rejected. Offline check, release and version 0.4.47 passed. Logs: verification_logs/projected_reassignment/. Unknown origins conservatively rejected; external ABI leaf identity, returned projection precision, finite-height domain, 128-pass cap, conditional Box consumption, Windows and physical ARM64 verification remain outstanding. Next: returned projection provenance audit. No release promotion.

## Direct returned projection provenance (2026-12-04)
Single-input and multi-input scalar reference-return lowering now resolves direct aggregate projection arguments through leaf-specific storage loans, retaining known offsets for primary and alternative origins. New conditional external aggregate regression matches rustc (42) for both outcomes on optimized/unoptimized x86-64, ARM64 VM and ELF VM, and rejects duplicate mutable projection. Offline check and complete cargo test passed (259 tests: 132 inference, 74 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR); optimized release and executable version 0.4.47 passed. Logs: verification_logs/projected_return/. Initial standalone inference run timed out; streaming execution was unavailable; full synchronous polling of a local process confirmed successful exit. Dedicated multi-input direct projection regression, general aggregate-to-scalar return leaf summaries, finite-height dataflow, 128-pass cap, conditional Box consumption, Windows and physical ARM64 remain outstanding. No release promotion.

## Direct aggregate return leaf and signature loan (2026-12-04)
Statement-free single-input direct record-field returns now retain leaf-specific storage provenance for named aggregate arguments while keeping a separate whole-aggregate signature loan. Complex bodies retain conservative fallback. Added multi-input direct projection cross-backend regression and signature lifetime regression (including rustc rejection of premature sibling mutation and successful access after last use). Full nine-suite verification 261/261 (134 inference, 74 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR). Combined command timed out during inference; isolated inference 134/134 and native/IR 24/24 passed. Offline check, release build (13.04s) and executable version 0.4.47 passed. Logs: verification_logs/return_leaf/. General interprocedural summaries, propagation of whole-call loan constraints through further transfers, finite-height dataflow, 128-pass cap, conditional Box consumption, Windows and physical ARM64 verification remain outstanding. No release promotion.

## Signature loan transfer reservations (2026-12-04)
Direct aggregate-to-scalar return summaries now retain signature-wide backing origins as conservative range-free alternatives, paired with parent edges in the existing transfer domain. Added regression covering forwarding calls, mutable dereference reborrows and scalar reassignment; all three valid cases return 42 on optimized/unoptimized x86-64, ARM64 VM and ELF VM and rustc, and premature sibling mutation is rejected by both compilers. Offline check and nine suites passed 262/262 (135 inference, 74 library, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR). Release build 12.43s; executable version 0.4.47. Logs: verification_logs/signature_transfer/. Signature reservations conservatively use unknown ranges and share the pointer-provenance transfer representation; more precise separation and conditional/loop transfer auditing remain necessary. Finite-height dataflow, 128-pass cap, conditional Box consumption, Windows and physical ARM64 remain outstanding. No release promotion.

## Conditional signature-loan transfer (2026-12-04)
Recovered verified a3b1b6a from bundle; prior uncommitted conditional changes unavailable. Restored offline Rust 1.85.1. Reconstructed scalar conditional lowering with immediate parent edges on primary and alternative origins, matching region keys and offsets, deterministic full-tuple deduplication, and child permissions. New return_signature_loan_survives_conditional_join tests both constant condition outcomes followed by forwarding; optimized/unoptimized x86-64, ARM64 VM and ELF VM and rustc agree (42), and premature sibling mutation rejected. Initial test used unsupported reference shadowing; distinct binding names corrected the fixture. Inference 136/136 and remaining eight suites 127/127, total 263/263; offline check passed. Combined run timed out during release; retry release succeeded in 11.45s, executable reports 0.4.47. Logs: verification_logs/signature_join/. Immediate parent retention is conservative; dedicated loop signature transfer coverage, separate lifetime reservation domain, finite-height dataflow, 128-pass cap, conditional Box consumption, Windows and physical ARM64 remain outstanding. No release promotion.

## Loop-carried signature loan reassignment (2026-12-04)
From 86e73c1, added and executed return_signature_loan_survives_loop_edges_x86 before production changes. Baseline rejects valid repeated mutable reborrow (conflicting access through reborrowed reference); negative case was already rejected, so no demonstrated unsound acceptance. Direct scalar dereference reassignment now ignores only destination-owned prior loans during its parent access check, preserving all other child checks and existing origin/parent/offset transfer metadata. Fallthrough, continue and break variants return 42 on optimized/unoptimized Linux x86-64 and rustc; premature sibling mutation rejected by both. Offline check, 137 inference and 127 other tests (264 total), release build 12.68s and executable version 0.4.47 passed. Combined run timed out; inference and native/IR rerun separately. Logs: verification_logs/signature_loop/. No new ARM64 or BlitzVM functionality. Existing conservative old-origin union and 128-pass cap remain; additional loop-header conflict and distinct-parent transfer coverage and separate lifetime reservation domain remain necessary. No release promotion.

## Synthetic loan metadata replacement (2026-12-04)
From 491bdc0, centralized synthetic alternative writes in write_loan_alternative, clearing previous parent and both offset keys before recording the replacement. Integrated with scalar reassignment old/source alternatives and loop join materialization. Added replacement_signature_loan_clears_stale_projection_metadata unit regression: replacing a projected loan with an unknown-range origin removes stale ancestry and offsets. This is a metadata-level safeguard; no end-to-end unsafe acceptance demonstrated and no pre-fix regression execution claimed. Offline check, targeted unit test, 75 library, 137 inference and 53 other tests (265 total) passed; combined run timed out during inference, inference and IR/native rerun independently. Release build 13.18s, executable 0.4.47. Logs verification_logs/loan_metadata/. Conservative old-origin union, distinct-parent/header behavioral coverage, separate lifetime reservation domain, 128-pass cap, conditional Box consumption, Windows and physical ARM64 remain outstanding. No ARM64/BlitzVM expansion or release promotion.

## Synthetic parent owner liveness (2026-12-04)
From eae9c78, added baseline-failing backedge_synthetic_parent_keeps_owner_and_sibling_loans_live unit regression and baseline-passing loop_distinct_signature_parents_x86 behavioral regression. Shared loop and statement expiry ancestry closure now retains owners of synthetic parent keys and their sibling loan alternatives. Targeted tests and offline check passed; distinct-parent valid program returns 42 with optimized/unoptimized Linux x86-64 and rustc; both reject premature mutation of either aggregate. Full regression 267/267 (76 library, 138 inference, 22 native, 16 CLI, 7 differential, 2 each casts, compound, graph, IR); combined run timed out during inference, inference and remaining suites rerun independently. Release build 12.95s, executable 0.4.47. Logs verification_logs/loop_distinct/. Unit defect is internal metadata, no baseline unsafe source acceptance demonstrated. Conservative owner retention may overreject. Separate lifetime domain, loop-header conflict coverage, 128-pass replay cap, conditional Box consumption and Windows verification remain outstanding. No ARM64/BlitzVM expansion or release promotion.

## Loop-header and static scalar origin validation (2026-12-04)
From live 8a5778b (267 previously verified tests), added baseline-passing loop_header_signature_conflicts_x86 and baseline-failing loop_static_origin_requires_all_predecessors. Baseline accepted a static return with a stack-origin loop alternative. New proven_static_scalar checks every alternative via the existing predecessor validator, used in static inference, named static return and dereference static return (including forwarding arguments). Expanded regression: nine static-only cases return 42 on optimized/unoptimized Linux x86-64 and rustc; eighteen mixed stack/heap cases rejected by both, across fallthrough, continue, break and direct/deref/forwarding returns. Initial expanded fixture format string error corrected. Offline check, inference 140/140, remaining eight suites 129/129 (269 total), release 12.63s and executable version 0.4.47 passed. Logs verification_logs/loop_header/. Streaming command unavailable; synchronous split suites passed. Conservative union can overreject when nonstatic alternatives are no longer reachable; separate lifetime domain, finite-height dataflow, 128-pass cap, conditional Box consumption and Windows verification remain outstanding. No ARM64/BlitzVM expansion or release promotion.

## Ordinary scalar return lifetime validation (2026-12-04)
From acbaef1, added baseline-failing ordinary_return_all_loop_origins_x86: unrelated input z could escape through a loop-carried binding with return lifetime a (rustc rejects). Ordinary scalar parameter origins now use their stable ABI ids, with raw unknown and static sentinels preserved; proven_return_scalar checks all predecessor origins against the eligible parameter set, not the derived pointer slot. Named and forwarding returns use this check. Expanded regression initially failed for valid direct dereference returns; implemented checked dereference return lowering and immutable static direct borrow returns in ordinary lifetime functions. Nine valid cases exit 42 with rustc and optimized/unoptimized native Linux x86-64; 27 invalid cases (unrelated input, stack, heap) rejected by both across fallthrough, continue, break and named/deref/forwarding returns. Offline check passed, 141 inference (139 plus 2 independently run), 129 other regression tests, 270 total. Release build 13.09s, executable 0.4.47. Initial combined inference timed out and streaming unavailable; final split runs passed. Logs verification_logs/ordinary_return/. Stable scalar parameter identities distinguish declared input origins; aggregate lifetime propagation remains conservative, and lifetime reservations are not yet fully separated from pointer provenance. Finite-height dataflow, 128-pass cap removal, conditional Box ownership, Windows and v0.4.48 acceptance remain outstanding. No ARM64/BlitzVM expansion.

## Canonical provenance fact domain (2026-12-04)
From 62a5831, test-first conditional_join_canonicalizes_equivalent_predecessor_orders failed on baseline because identical facts after the same primary were serialized in predecessor order. Production ProvenanceFacts uses BTreeSet of complete (storage origin, optional (parent, mutable permission), optional byte offset) tuples; join is union; subset is ordering; equality ignores serialization and duplicate facts; strict growth is checked at every loop-header binding, and a shrinking transfer is rejected. The primary alternative and stable runtime slot remain separate in existing lowering; binding type and mutability are checked by predecessor validation, as are mutable ancestry and matching offsets. For a fixed finite universe U, the powerset has bottom empty, height |U|+1, associative/commutative/idempotent union, and at most |U| strict increases per binding. The current loop replay is inflationary at these joins; this does not prove monotonicity of all transfers or bound the universe of generated parent keys and projection offsets across full replay. Declared lifetimes, ownership/initialization, aggregate paths and signature reservations continue through existing validated structures; reservations with absent byte offset remain distinct facts, not a separate complete lifetime domain. Retained the 128-pass safeguard and fail-closed behavior until a finite program-point identity universe and full transfer proof are implemented. No release promotion.
Regression coverage: baseline failure preserved; canonical ordering regression now passes, new strict-growth test executes 256 increases and duplicate/order equality plus range-free fact distinction; new test-only replay counter measures representative nested compile_source in three repetitions (6 total replay passes each, 2.956/2.475/2.313 ms debug); new canonical_nested_projected_loop_edges_x86 checks two boxed aggregate allocations, nested projection, fallthrough/continue/break, three valid native optimized/unoptimized exits 42 and three invalid mutations rejected by Blitz and rustc. Its six compile_source measurements 2.124–4.554 ms. Existing lifetime and cycle tests preserved. Offline check passed; 79 library, 142 inference (113 recorded passes before command timeout, 29 remaining executed successfully; targeted new test also passed), other seven suites 53 passed, total 274 distinct tests. Release build 15.14s, executable 0.4.47. Evidence verification_logs/finite_provenance/. No ARM64 or BlitzVM expansion; Windows not tested. Next: establish finite program-point identity universe for all parent/projection/ownership facts, canonicalize and validate those identities without losing origin-specific correlation, and replace arbitrary replay cap only after a proven bounded fixed-point algorithm and end-to-end >128-pass regression. Conditional Box ownership, general aggregate lifetime propagation and v0.4.48 remain outstanding.

## Stable synthetic join identities (2026-12-04)
From 50d7af4, preserved baseline-failing loop_join_identity_survives_alternative_insertion (baseline exit 101). Production JoinLoanIdentities interns complete LoanFact tuples in a per-function table shared by cloned replay states. Canonically ordered insertion and persistent tokens prevent identity changes when alternatives reorder, disappear or return. Synthetic names contain a join-site prefix and integer token; parent names are opaque interned components, not recursively expanded strings. Loop, conditional statement and conditional expression joins use the same replacement helper and atomic metadata writer. New conditional_join_reuses_semantic_tokens_across_replays covers distinct parent names, parent mutability, offsets, unknown-range reservations, duplicates, reordering, restoration and cloned table reuse. Existing tests that depended on index names retain semantic assertions; no tests removed. Offline check and 81 library tests passed; inference command returned 'Command failed because it timed out.' after 126 passing tests; 16 remaining distinct tests passed individually. All seven other suites passed (53 tests), giving 276/276 distinct tests. Existing native and rustc differential regressions preserved; release 12.65s, executable 0.4.47. Logs verification_logs/stable_join/. Tokens are stable within one lowering, not portable IDs across independent compilation histories; existing label and origin allocation scheme remains, and distinct newly generated parent facts can still grow. No complete finite-universe or replay termination proof is claimed. Retain 128-pass fail-closed safeguard, independent lifetime-domain work, conditional Box ownership and Windows verification remain outstanding. No ARM64/BlitzVM expansion or version promotion.

## Stable scalar-local storage slots (2026-12-04)
From 46382e5, lexical declaration traversal reserves scalar-local slots before temporary lowering in borrow-enabled functions. AST node addresses are lookup keys within the same function, not emitted storage identities. Nested and shadowed declarations receive distinct slots; loop escape validation includes pre-reserved iteration-local slots. Regression local_declaration_identity_independent_of_allocation_order compares emitted Address origins for different initializer complexity. Previous baseline failure and targeted success were reported; retained logs include targeted success and 82 library passes. The interrupted inference log contains 126 passing tests, and all 16 remaining tests passed individually; other seven suites passed 53 tests, for 277 distinct tests total. Offline check and release build (14.30s) passed; executable 0.4.47. Evidence verification_logs/stable_local/. No backend expansion. Aggregate storage still requires independent identity testing; lexical slots do not prove full finite convergence or distinguish dynamic instances absent lifetime restrictions. Retain ProvenanceFacts, JoinLoanIdentities and 128-pass fail-closed safeguard. Windows, conditional Box ownership and v0.4.48 acceptance remain outstanding.

## Lexical aggregate storage identity checkpoint (2026-12-04)
Production src/ir.rs reserves statically sized aggregate leaf IDs by declaration site before lowering, preserving descending native array slot order and validating iteration-local escapes for all reserved leaves. Targeted records, arrays, nested records, shadowed declarations, native x86-64 optimized/unoptimized, rustc differential, and invalid iteration-local reference escapes pass. All nine suites: 281/281 (84 library, 144 inference, 22 native, 16 CLI, 7 differential, 2 casts, 2 compound, 2 graph, 2 IR). Offline check and optimized release pass; executable remains blitz 0.4.47. Evidence: verification_logs/stable_aggregate/. ProvenanceFacts, JoinLoanIdentities, AGENTS.md and the 128-pass replay limit are unchanged. Remaining: dynamic allocation identity, complete finite universe, Windows validation, v0.4.48 acceptance.


## Reference creation lexical identity increment (2026-12-04)
Completed isolated lexical reference creation identity stabilization using pre-reserved declaration slots; leave 128-pass safeguard. Next priority: conditional-expression and returned-reference creation sites, parent-loan semantic identities, origin-correlated reservation representation and finite-domain proof.

## Conditional-arm reference identity increment (2026-12-04)
Implemented lexical identity reservation for conditional reference bindings and direct borrow arms. Verified baseline identity instability before production correction. Continue with stable projected reborrow/call-site identities and independently tracked parent-loan ancestry; retain 128-pass convergence safeguard until whole-state termination is proven.

## Projected aggregate reference identity checkpoint (2026-12-04)

Production `src/ir.rs` now reserves stable lexical pointer IDs per leaf for annotated record/array reference declarations, preventing unrelated temporaries from changing aggregate parent-pointer identities. Original targeted regression failed on (11,12) vs (15,16) and passed after correction. A second regression verifies six distinct stable pointer identities for two records and one array. Opt-in `BLITZ_PROVENANCE_DIAGNOSTICS` reports bounded loop replay identity/fact counts and new facts per pass without changing analysis. Offline check, optimized release and nine test suites passed (289/289); logs in `verification_logs/projected_reference_identity/`. Version is still 0.4.47. `ProvenanceFacts`, `JoinLoanIdentities`, and 128-pass guard remain. Unannotated/dynamic aggregate borrows are not yet covered by stable lexical leaf reservations; full finite-height convergence is unproven.

### Inferred aggregate borrow lexical IDs (2026-12-04)
Verified inferred record/array borrow leaf reservation, including branch shadowing and temporary-order identity stability. 291/291 regression tests passed; release version remains 0.4.47. See verification_logs/inferred_aggregate/RESULTS.md. General dynamic projected/call-site identities and full dataflow convergence remain open; 128-pass safeguard retained.

### Supported runtime-indexed reference projection identity (2026-12-04)
Implemented stable lexical selected-pointer IDs for existing runtime `r[i]` aggregate-reference reads (not for unsupported `&array[i]` scalar borrows). Baseline observed selected pointer IDs 22 vs 26 under unrelated temporaries; corrected repeated projections preserve site IDs, independent sites remain distinct. Optional diagnostics now distinguish current join-state facts, cumulative observed IDs/facts, unique SSA IDs and repeated SSA allocation events. Six native Linux x86-64 / rustc comparison variants passed; all nine suites passed (296/296); offline Cargo check and optimized release version 0.4.47 passed. See `verification_logs/dynamic_projection/RESULTS.md` for bounded batch evidence and measurements. `ProvenanceFacts`, `JoinLoanIdentities`, native array layout and 128-pass limit retained. Runtime-indexed borrow syntax, dynamic mutable aliases, call-site temporary loan identities and complete finite convergence remain outstanding.

### Runtime-indexed scalar borrow increment (2026-12-04)
Completed narrow local-array borrow lowering for `&a[i]` and `&mut a[i]` where `i` is a local scalar index and `a` is a supported one-dimensional scalar array. Follow-up: projected borrows through aggregate reference parents, nested runtime index expressions, call-site temporary loan identities, and a separate bounded dynamic alias domain. Preserve the 128-pass fail-closed replay safeguard until end-to-end convergence is proven.

### Verified scalar call-site temporary loan increment (2026-12-04)
- Completed lexical reference-pointer/temporary-loan reservation for source-level scalar call arguments and tail calls, plus replay-independent identity regressions and native/rustc behavioral checks.
- Next: consolidate remaining call-argument provenance identities, particularly multi-leaf aggregate and synthesized call-site temporaries; audit returned-reference loan lifetimes and full bounded fact universe before replacing the 128-pass safeguard.

### 2026-12-04 — multi-leaf aggregate call lexical identities
Verified source increment from `f3f73d6`: reserve each directly borrowed record/array call-argument ABI leaf identity at the lexical call site rather than allocating during expression lowering. The original production regression showed pointer IDs `(11,12)` vs `(15,16)` for identical semantic leaves; corrected tests pass, along with distinct multi-site leaf identity and Linux x86-64/rustc tests of returned projection lifetime protection and overlapping mutable-call rejection. Nested aggregate-call loops also execute correctly. All 307 tests passed (104 lib, 150 inference, 22 native, 16 CLI, 7 differential, 2 casts, 2 compound, 2 graph, 2 IR), plus offline check and optimized release build; version stays 0.4.47. Diagnostics include nonzero parent-loan relationships, canonical facts, new facts per pass, cumulative SSA identities and physical allocation events. Full audit and exact logs in `verification_logs/aggregate_call_leaves/IDENTITY_AUDIT.md`. Remaining limitations: dynamic boxed aggregate leaf call paths and parent fact universe are not proven bounded; 128-pass limit remains; Windows/physical ARM64 not verified. AGENTS.md unchanged.

## Verified boxed aggregate call-leaf identity continuation (2026-12-04)

From d058335, boxed direct whole-aggregate function argument leaves use pre-reserved lexical call-site pointer identities rather than heap-offset computation SSA IDs. This preserves separate leaf pointer IDs, original storage origins and conservative heap lifetime reservations, including returned-projection signature loans. Baseline ID drift [14,16] vs [18,20] corrected. New optimized/unoptimized Linux x86-64 + rustc positive and negative regressions passed. All 310/310 tests passed in bounded batches; offline check and release build passed, executable remains blitz 0.4.47. Logs and concrete identity audit: verification_logs/boxed_aggregate_call/. Full finite-domain proof incomplete; keep 128-pass safeguard, no Windows runtime verification. Next prioritize boxed/nested synthesized temporary paths and a complete bounded parent-loan abstract universe before convergence replacement.

## 2026-12-04 — Next provenance increments

Completed stable lexical reference reassignment-site identity reservation and semantic synthetic transfer tokens. Next: establish a finite and sound dynamic heap allocation abstraction while preserving distinct simultaneously live instances; probe parent-to-synthetic-parent cycles and monitor nonzero parent relationships during multi-pass loop stress; test synthesized call temporaries involving more complex aggregate expressions. Preserve existing 128-pass replay limit until complete transfer termination is proven.


### Verified heap allocation-site identity increment

- Added `heap_allocation_slots` for direct lexical `Box::new` declarations and reused the reserved instruction ID for scalar and aggregate `Op::HeapAlloc`; preserved distinct dynamic runtime heap allocations.
- Added executable tests for identity invariance to unrelated temporaries, independent live objects, repeated Box creation in loops, borrowed-Box destruction rejection, and 512 repeated semantic parent-fact intern transfers.
- All 316 regressions passed (108 library, 155 inference, 22 native, 16 CLI, 7 differential and 8 smaller suites); offline check and optimized release passed. An inference command timed out after 136 passes, with the remaining 19 individually rerun successfully.
- Audit and measurements: `verification_logs/heap_site/DOMAIN_AUDIT.md`. Existing 128-pass safeguard retained; full finite abstract heap/parent domain is NOT established. Runtime heap identity and ownership semantics unchanged. Windows not verified.


### Heap expression-site IDs and real parent-transfer stress (2026-12-04)
From `32b595b`, test-first regression showed `Box::new` call arguments shifted heap-instruction IDs `[2,5]` to `[6,9]` after unrelated temporaries. Extended **existing** heap allocation-site reservations over supported expression positions, without changing concrete dynamic heap object allocation or merging live owners. Added returned-Box site stability, native/rustc two-owner and 2/3/4-owner scaling, and a production transfer-level 256-pass parent-loan interning invariant. All **321/321** regressions passed (111 lib, 157 inference, 22 native, 16 CLI, 7 differential, 8 other) plus offline check and release; see `verification_logs/heap_recursive/RESULTS.md`. Parent-heavy snapshots: 14 relationships, new facts 4 then 0, stable semantic SSA identities. **No finite dynamic heap abstract domain or whole-analysis termination proof is claimed**; the 128-pass safeguard remains, as do unsupported conditional Box consumption and unverified Windows runtime. `AGENTS.md` unchanged.

### 2026-12-04 — Explicit provenance lattice joins and transfer-property verification

From `ff5665d`, `src/ir.rs` introduces `ProvenanceFacts::leq` and `join_assign`, integrated into fixed-point change counting and loop-exit facts. The existing 128-pass safeguard remains. Added 32-state exhaustive join-law tests and an 8-state actual loop-transfer monotonicity test with parent loans, offsets and whole-storage lifetime reservations. 323/323 regressions passed (113 lib, 157 inference, 22 native, 16 cli, 7 differential, 8 other), plus offline check and optimized release version 0.4.47. The first inference invocation timed out after 139 passing tests; all remaining 18 passed individually. Parent-heavy diagnostics observed 14 relationships and 4 then 0 new facts over two passes. Exact production-component inventory, limits and logs: `verification_logs/domain_lattice/`. This does not prove whole-analysis convergence, complete heap abstraction or conditional Box ownership correctness. AGENTS.md unchanged.

## 2026-12-04 — finite Box ownership-state domain (after f89d67b)

Implemented a finite per-binding `OwnershipState` powerset domain in `src/ir.rs` with explicit subset ordering, set-union joins and status transfer. Production conditional Box joins now calculate reachable ownership alternatives and reject conditionally moved owners while retaining exact Box pointer-slot agreement. Added exhaustive lattice/property regressions and native Linux x86-64/rustc positive and negative conditional Box behavior. All 326 regressions passed (115 library, 158 inference, 22 native, 16 CLI, 7 differential, and 2 each of four minor suites); release build and executable version 0.4.47 passed. Logs: `verification_logs/ownership_domain/`. The 128-pass safeguard remains unchanged. This is an integrated *conditional-join* increment, not a fully general ownership or finite solver proof: Uninitialized/Destroyed are not yet distinguished in production Box maps, and conditional destruction and dynamic summary ownership remain conservatively unsupported.

## 2026-12-04 — Conditional Box ownership and guarded destruction

Implementation in `src/ir.rs` adds runtime initialized-owner bits for local Box bindings, branch-sensitive may-moved validation, conditional frees at scope exit, and conditional reassignment cleanup. It preserves exact storage slots and preexisting borrow/lifetime validation. A previously valid conditional single-arm `drop` program failed on baseline and now compiles. Three legacy negative expectations for newly valid one-arm consumption were converted into positive checks without removing existing invalid cases.

Verification: 331/331 tests passed (118 library, 160 inference, 22 native, 16 CLI, 7 differential, and 2 each casts, compound, graph, IR). Eight fixed 20-test inference batches, offline check, Linux x86-64 optimized/unoptimized execution, rustc comparison, IR instruction-level deallocation accounting, and optimized release succeeded. Release executable is Blitz 0.4.47. See `verification_logs/conditional_box_ownership/RESULTS.md`.

Scope: mixed-ownership loop joins, arbitrary conditional-expression owner moves, and complete heap-instance abstraction remain unsupported or conservatively rejected. The IR trace records deallocation events independent of native exit codes but not kernel deallocation syscalls. The 128-pass safeguard is unchanged; no whole-solver termination proof is claimed.

## 2026-12-04 — Loop-local conditional Box ownership and native syscall accounting

From verified 277418c (331/331), enabled branch-dependent consumption of
Box owners declared *inside* a loop body. Conditionals now lower their else
arms from the same incoming concrete Box state as their then arms, and join
loop-local ownership may-states using existing runtime initialized-owner flags.
Loop-entry owners are deliberately excluded until loop-header/backedge ownership
joins can be proven safe. Loop-local uncertainty is removed on scope exit;
active borrows and read-after-conditional-destruction remain rejected.

Regression-first: new loop-local Box test initially failed with
`conditional Box destruction across loop unsupported`, then passed after the
production correction. Linux x86-64 native debug/optimized execution and
rustc comparisons passed for zero, one and three iterations, conditional
destruction, continue/break and independent owners. Actual executed native
mmap/munmap tracing with ptrace found 0/0, 2/2, 6/6, and 3/3 per-address
allocations/frees in the tested cases, plus 6/6 for three
conditional-reinitialization iterations. See
`verification_logs/loop_ownership/VERIFICATION.md` for scope and limitations.

Offline check, release build and all nine suites passed: 119 library,
161 inference, 22 native, 16 CLI, 7 differential and 2 each casts,
compound, graph, IR — total **333/333**. Inference was verified in bounded
batches after a combined-run timeout. Release reports `blitz 0.4.47`.
`AGENTS.md` and the 128-pass replay safeguard remain unchanged.

## 2026-12-04 — Loop-entry Box ownership joins and native deallocation verification

Production `src/ir.rs` now accepts a supported outer Box consumed and
reinitialized inside a loop. Branch joins retain the finite ownership-state
status domain; loop entry (including zero iterations) and normal backedges
join under subset ordering, and exact owner slots remain mandatory.
Continue/break edges reject consumed owners that have not been restored.
Uncertain ownership and unsupported generalized loop-carried transfers remain
conservatively rejected. `AGENTS.md`, provenance facts, join interning and the
128-pass convergence safeguard remain unchanged.

Regression-first baseline failed with `conditional Box destruction of
loop-entry owner unsupported`. Two new inference tests cover normal,
continue, break, zero/one/multiple iterations, two independent owners and
negative borrow/use-after-move behavior. Both native optimization modes and
rustc comparisons passed. 119 library, 163 inference (seven bounded batches),
53 additional integration tests = 335 passing. Offline Cargo check and
optimized release compilation succeeded; executable version 0.4.47. Native
ptrace accounting observed one, two and four allocations/frees respectively
for zero-iteration, continue/break and two-owner scenarios, with no duplicate
or missing successful frees in the tested programs. Details and traces:
`verification_logs/loop_entry/`. Remaining: generalized loop-header/exit
ownership for paths that do not restore owner bindings, interprocedural
consumption, dynamic heap abstraction, recursive ancestry termination,
and Windows verification.


### Loop break-edge ownership increment (2026-12-04)
Next: generalize path-sensitive loop-exit ownership beyond conservative may-moved joins, consuming function calls on break and loop-header alternatives; retain 128-pass replay safeguard pending proof.


### 2026-12-15 — Generalized loop-backedge ownership

- [x] Integrate normal and continue owner alternatives into the existing loop-header domain; preserve false-condition and break exit ownership, lexical slot checks, initialized-owner flags and the 128-pass safeguard.
- [x] Verify differential Rust behavior, invalid ownership paths, native resource cleanup and the recovered regression inventory (338/338 including two new tests).
- [ ] Generalize consuming function-call transfers across protected loop/control-flow paths and verify caller/callee destruction obligations.
- [ ] Extend ownership/loan stress cases and complete the remaining v0.4.48 release criteria.

## 2026-12-15 — Next milestone: conditional consuming calls across loop edges

Implement the smallest generalized interprocedural ownership increment beyond
the verified loop function-call transfer: permit an outer `Box` to be passed to
an ownership-taking call from a loop body when the call is guarded by a simple
conditional, and join the caller's ownership state at the normal backedge,
`continue`, `break`, and zero-iteration exit. The callee's destruction result
must be represented in the caller state; a path that may leave the caller
binding consumed must remain rejected unless every reachable path reinitializes
it before that edge.

Acceptance criteria:

- Add positive native and rustc-differential cases for one conditional call,
  both conditional arms, and reinitialization before normal exit, `continue`,
  and `break`, including zero, one, and multiple iterations.
- Add negative cases for use after a possibly consuming call, missing
  reinitialization on one arm, mismatched callee destruction/return ownership,
  and caller/callee slot disagreement; each must fail deterministically without
  emitting a partial or duplicate free.
- Verify debug and optimized Linux x86-64 behavior, the existing offline check,
  the focused ownership tests, and native allocation/free accounting. Preserve
  the finite ownership-state join and 128-pass replay safeguard.
- Keep the change limited to the ownership transfer/lowering path and its
  regressions; do not claim general interprocedural summaries, dynamic heap
  identity, Rust NLL completeness, Windows runtime support, or ABI equivalence.

Known unsupported nested conditional cases for this milestone: a consuming
call nested inside a conditional arm whose own result is conditionally moved;
different consuming callees or ownership summaries across the two arms;
conditional calls nested inside another loop/conditional join with an
unrestored outer owner; and nested conditionals that combine a call transfer
with `break`/`continue` while only one branch reinitializes the owner. These
must remain rejected until a separate path-sensitive ownership-summary and
join proof covers them; do not weaken the current conservative diagnostics.

## 2026-12-15 — Nested conditional ownership synchronization

Status: bounded nested conditional joins are implemented. Matching
type/mutability and reinitialization on every reachable branch canonicalize a
concrete `Box` back to its lexical owner slot and compose with verified loop
backedge/function-call transfers. Verified cases cover balanced branches,
normal exit, `continue`, `break`, repeated iterations, and zero-iteration
entry; missing restoration and use after consumption remain rejected.

Explicit non-goals remain conditional ownership-summary inference, caller/callee
slot or destruction mismatch, dynamic heap identity, arbitrary nested joins,
complete NLL, Windows runtime validation, and removal of the 128-pass safeguard.

## Next acceptance gate — mixed conditional call/control-flow ownership

- [ ] Add one- and two-arm consuming-call positives across normal exit,
  `continue`, `break`, and zero/one/multiple iterations.
- [ ] Add rustc-differential debug/optimized coverage and negatives for use
  after possible consumption, missing restoration, and slot/type/mutability or
  callee-ownership mismatch.
- [ ] Verify offline checking and native exactly-once allocation/free behavior.
- [ ] Preserve the finite ownership join and 128-pass fail-closed safeguard;
  do not generalize interprocedural summaries or arbitrary nested joins.

## 2026-12-15 — Provenance convergence milestone

### Verified ownership capabilities

The current verified boundary includes lexical `Box` owner slots,
type/mutability-checked consuming calls, conditional and loop-header joins,
caller/callee cleanup propagation, and restoration across normal,
`continue`, `break`, repeated-iteration, and zero-iteration paths. Nested
branch-local identities may converge only when they match the lexical owner;
cross-owner identity convergence remains rejected. The finite ownership-state
domain and 128-pass fail-closed replay safeguard are retained.

### Unsupported nested cleanup boundary

Do not accept a nested conditional consuming call when reachable arms disagree
about restoration of an outer owner before scope cleanup, loop exit,
`continue`, or `break`. Mixed call/control-flow joins, conditional ownership
summaries, dynamic heap instances, and any case lacking caller/callee
destruction agreement remain rejected. Acceptance must include exactly-once
allocation/free evidence; a successful compile alone is insufficient.

### Next precise milestone: finite semantic provenance domain

- [ ] Preallocate, per function and loop, the complete allowed universe of
  storage origins, parent-loan relations, projected byte offsets, and stable
  program-point identities before replay begins.
- [ ] Canonicalize every generated provenance fact against that universe and
  reject any fact not preallocated; preserve origin-specific parent and
  offset correlations rather than flattening alternatives.
- [ ] Prove and assert that every transfer is inflationary over the finite
  lattice; replace the 128-pass success criterion with convergence at the
  first unchanged fixed point, retaining 128 only as a defensive limit.
- [ ] Add nested-loop backedge and exit regressions with repeated conditional
  reborrows, projected parent offsets, `continue`, and `break`; compare
  optimized/unoptimized Blitz with rustc and preserve cleanup diagnostics.
- [ ] Record convergence counts and out-of-domain diagnostics, then rerun the
  full offline/release verification before considering removal of any
  conservative ownership rejection or release promotion.

This milestone is provenance bookkeeping and termination proof work. It must
not broaden nested ownership cleanup, general interprocedural summaries,
dynamic heap ownership, Rust NLL completeness, Windows runtime support, or
ABI claims.
## Next finite-provenance acceptance gate — measurable replay convergence

Define and verify a finite provenance replay contract before changing the
current 128-pass behavior:

- Preallocate a per-function/per-loop universe `U` of canonical origins,
  parent-loan edges, projected offsets, and program-point identities. Identity
  allocation during replay is an error unless it maps to `U`.
- Instrument every replay pass with `U`, canonical identity count, new
  identities, and fact-set growth. Require the first unchanged fixed point by
  pass `U + 1` and before pass 128; the fixed-point pass must have zero growth.
- Exercise two-level nested loops with conditional reborrows, projected parent
  offsets, fallthrough, `continue`, `break`, and an outer backedge. Compare
  debug/optimized output, rustc behavior, and predecessor-order permutations.
- Assert exact origin/parent/offset tuples at joins; equivalent sets may be
  reordered but may not lose correlation or acquire cross-owner facts.
- Add fail-closed regressions for an out-of-domain fact, non-monotone transfer,
  growth after convergence, and pass-128 exhaustion. Each identifies the
  loop/program point and counts, emits no executable output, and performs no
  partial cleanup.
- Preserve existing ownership, cleanup, and conditional-call rejection
  boundaries. Run offline checking, focused tests, optimized/unoptimized
  rustc differential tests, replay-log inspection, and `git diff --check`.

Completion requires recorded traces proving the bound and failure behavior;
identity snapshots or a successful compile without fixed-point evidence are
insufficient. This gate does not authorize general interprocedural summaries,
dynamic heap ownership, Rust NLL completion, Windows validation, or release
promotion.

### Staged implementation checklist

- [ ] Freeze immutable canonical origins, compatible parent-loan edges,
  projected byte ranges, and program points before replay; record `U`.
- [ ] Canonicalize complete origin/parent/offset tuples and reject unknown,
  malformed, contradictory, or cross-owner combinations before joins.
- [ ] Test subset ordering, idempotent/commutative/associative joins,
  inflationary and monotone transfers, and zero growth after a fixed point.
- [ ] Stop only at the first unchanged state for each loop component; require
  `passes <= U + 1`, with 128 retained solely as a defensive fail-closed
  assertion and diagnostic.
- [ ] Exercise nested loops with conditional reborrows, projected offsets,
  normal exit, `continue`, `break`, zero iterations, repeated backedges, and
  predecessor-order variation.
- [ ] Compare debug/optimized Blitz with rustc, inspect replay traces, run
  offline/release checks, and preserve ownership and exactly-once free gates.

Every failed invariant must report function, loop, program point, pass, `U`,
growth counts, and offending tuple, then stop before code generation. Partial
executable output and partial cleanup plans are forbidden. This milestone must
not remove conservative ownership, dynamic-heap, interprocedural, NLL,
Windows, or ABI limitations.

### Required monotonic identity invariant

For every replay pass `n`, define `I_n` as the canonical semantic identity set
and enforce `I_n ⊆ I_(n+1)`. Preserve complete `(origin, parent, offset,
program-point)` correlations. Replay may only map requests into preallocated
universe `U`; it must not lazily create, remove, rename, or cross-owner merge
semantic identities. After the first unchanged fixed point, all later
observations must have identical identities and facts.

### Acceptance criteria before replacing 128-pass success semantics

- [ ] Precompute and record complete finite `U` before replay; reject unknown
  identities before mutating state.
- [ ] Prove/test monotone, inflationary transfers and idempotent joins; counts
  never decrease and do not grow after the fixed point.
- [ ] Reach the first unchanged fixed point for every loop component by
  `|U| + 1` passes; retain 128 only as a defensive assertion during transition.
- [ ] Cover nested-loop backedges/exits, conditional reborrows, projected
  offsets, normal exit, `continue`, `break`, zero iterations, repeated
  backedges, and predecessor-order variation.
- [ ] Require identical canonical tuples in debug, optimized, and rustc runs,
  with traces for `U`, pass counts, growth, fixed-point status, and failures.
- [ ] Fail closed before code generation on out-of-domain facts, non-monotone
  transfer, post-fixed-point growth, or convergence-bound exhaustion.

### Current implementation boundary

Opt-in `BLITZ_PROVENANCE_DIAGNOSTICS` telemetry and repeated nested-loop
lowering tests now cover replay-pass counts, join-identity maxima, limit hits,
and observed monotonicity/convergence behavior. These checks are diagnostic
only; the finite preallocated universe, `|U| + 1` bound, and replacement of the
128-pass guard remain planned work.

## Immediate milestone for the next development pass

Implement and verify the preallocated finite provenance universe `U`: enumerate
canonical origins, parent-loan edges, projected offsets, and program-point
identities before replay; route transfers through that table; and reject unknown
or contradictory tuples. Stop each loop component at its first unchanged fixed
point, require convergence by `|U| + 1` passes, and retain 128 only as a
defensive fail-closed assertion. Accept only with nested-loop `continue`/
`break` and projected-reborrow regressions, optimized/unoptimized rustc
comparisons, replay traces showing zero growth at convergence, and existing
ownership/cleanup suites still passing.

## Documentation review checkpoint

Evidence in `src/ir.rs` and `tests/inference.rs` supports the current status:
replay has first-unchanged stopping, opt-in diagnostics, and repeated
nested-loop lowering stability coverage. It does not yet establish a finite
preallocated identity universe; the implementation still uses the defensive
128-pass loop and does not enforce `|U| + 1`. The next milestone is therefore
an implementation change: freeze `U` before replay, reject out-of-domain
facts, and add traces/tests proving the bound and zero post-fixed-point growth.

## Current finite-provenance checkpoint

Evidence in `src/ir.rs` and `tests/inference.rs` confirms opt-in replay
telemetry, stable repeated lowering, and first-unchanged stopping with the
defensive 128-pass cap. The finite preallocated universe `U` is still missing:
identities are not exhaustively enumerated before replay, and no `|U| + 1`
bound or out-of-domain rejection is enforced. The next implementation slice
is to add canonical origin/parent/offset/program-point tables and fail closed
on unknown facts, then validate nested-loop convergence in debug/optimized and
rustc-differential runs before changing the guard.
## Next finite-provenance milestone — evidence boundary

The implementation and tests currently support diagnostic replay telemetry,
first-unchanged stopping, stable nested-loop identities, and projected-loan
ownership regressions. They do not yet preallocate the complete provenance
universe or enforce `|U| + 1`. The next change must enumerate canonical
origin/parent/offset/program-point identities before replay, reject unknown
facts, and add traces proving bounded convergence. The existing 128-pass
fail-closed guard and ownership boundaries remain in place until that evidence
is validated. Current checks are offline Cargo checking, focused regressions,
and `git diff --check`.

## Current validation note

The latest working-tree validation passes offline Cargo checking, focused
provenance/ownership regressions, and `git diff --check`. These checks confirm
diagnostic replay observability and regression behavior only; they do not prove
the finite-universe milestone. Implement pre-replay canonical enumeration,
out-of-domain rejection, and the `|U| + 1` bound before replacing the existing
128-pass guard.

## GitHub upload readiness — current finite-provenance phase

`origin` is configured for the project, but this working tree is not yet an
uploadable milestone. The evidence supports opt-in replay telemetry,
first-unchanged stopping, stable repeated lowering, and focused nested-loop
projected-loan/ownership regressions. It does not yet support the finite-
provenance acceptance claim: `U` is not precomputed and frozen before replay,
unknown facts are not universally rejected at the domain boundary, and the
`|U| + 1` bound has not replaced the defensive 128-pass guard.

The next upload gate is to implement the canonical finite domain; validate
monotone transfers, correlated provenance identities, fixed-point traces, and
deterministic out-of-domain failure; run offline checking, focused/full tests,
optimized/unoptimized rustc comparisons, and `git diff --check`; review the
final diff; then commit and push the verified milestone. Release promotion
remains pending until those steps complete.

## Current blocker-resolution phase — no upload yet

Before pursuing the finite-provenance upload milestone, resolve the latest
validation blockers: reject the invalid post-`drop(b)` loop use in
`loop_entry_box_conditional_replacement_x86`; correct or explain the
`nested_loop_projected_borrow_box_transfer_continue_break_x86` expectation,
where rustc and Blitz both currently produce `62`; and restore the missing
`Moved` alternative in
`conditional_box_ownership_status_preserves_moved_alternative`. These are
blocking correctness issues, not documentation-only failures.

## Exact upload acceptance gate

The phase is complete only when the affected tests pass with rustc comparisons,
`cargo check --locked --offline` passes, every library and integration suite
passes with zero failures (including the full inference suite),
`cargo build --release --locked --offline` passes, the release binary version is
verified, and `git diff --check` passes. Capture the commands/results and
review the complete diff. Only after that evidence is recorded may the verified
milestone be committed and pushed to GitHub `origin`; any failure or unresolved
blocker keeps upload disabled.
## Finite-universe phase

Implement the next provenance milestone as a bounded, fail-closed replay
domain. Before replay begins for each loop, enumerate a canonical finite set
`U` of allowed origin, parent-loan, projection-offset, and program-point
identities. Preserve correlations, freeze the set for replay, and reject any
fact not in `U` before state is updated. Keep the existing 128-pass guard as a
defensive backstop during this phase.

Accept the phase only when enumeration is deterministic, repeated lowering
produces identical identities, replay transfers are monotone, and the first
unchanged state is reached within `|U| + 1` passes. Cover nested loops,
predecessor-order variation, out-of-domain rejection, optimized/unoptimized
lowering, and rustc behavioral comparisons. Telemetry supports the evidence but
does not replace the frozen domain or bound.

The next upload gate is zero-failure offline `cargo check`, complete library
and integration suites, optimized release build/version check, focused finite-
universe and rustc-differential tests, recorded universe sizes/convergence
traces, and `git diff --check`. Review and push only after all evidence exists.
## Authoritative phase status — intermediate replay-universe gate
Commit `b642e75` is uploaded and represents an intermediate finite-provenance
phase. The loop-scoped guard seeds its domain from identities known before
replay, permits first-pass discovery, freezes the domain for later passes, and
rejects a later fact outside it. First-unchanged stopping and the defensive
128-pass guard remain.
This does not satisfy finite `U`/`|U|+1` acceptance. A complete canonical
universe is not enumerated before replay; permitted origin, parent-loan,
offset, and program-point combinations are not independently closed; and
convergence is not yet required at `|U|+1`. Diagnostics and stability tests
support only this intermediate gate. The current tree has an uncommitted
`tests/inference.rs` modification, so no additional upload is permitted.
The next upload requires complete finite-U implementation, negative
out-of-domain/contradictory-fact tests, deterministic nested-loop convergence
traces, and the full zero-failure validation gate.
