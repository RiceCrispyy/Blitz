# Blockers

No confirmed external dependency blocks compiler development.

- Physical ARM64 hardware is unavailable in this environment; ARM64 VM and ELF virtual execution are covered, but hardware behavior remains unverified.
- The recovered repository had no original Git history or remote; a local development branch and commits preserve changes going forward.
- Long combined test commands can hit execution limits. The complete v0.4.47 suite passed in bounded separate runs.

The outstanding v0.4.48 tasks are implementation work, not environmental blockers.

## Recovery-specific blockers (2026-12-03)

- Current container has neither `cargo` nor `rustc`; `cargo check --offline` exits with command not found. Newly changed source is unverified.
- Latest Library/Project source artifacts exposed to this session are v0.4.47. The reported v0.4.48/0.4.49 source and v0.4.49 checkpoint were not recoverable. This does not negate the user's previous verification; it only limits this execution environment.

## Actual toolchain recovery diagnostics — 2026-12-03 continuation

- Linux x86-64, root UID in this isolated container; PATH lacks a Rust location. `command -v cargo`, `rustc`, `rustup` found nothing. The historical `/tmp/blitz-toolchain`, home and system Rust installation directories do not exist. Root-filesystem search (`find / -xdev ...`) found no matching executable or offline Rust archive.
- `apt-cache policy rustc cargo` produced no package entries; `/var/cache/apt/archives` has no package files. `apt-get update` reported temporary failure resolving `deb.debian.org` on all configured Debian repositories; `apt-get install --simulate rustc cargo` reported unable to locate both packages.
- Official Rust distribution probe `curl -IL ... https://static.rust-lang.org/dist/channel-rust-stable.toml` failed with exit 6 (could not resolve host). Supported public retrieval of the pinned official channel manifest was inaccessible. No network restriction bypass attempted; no packages or toolchain binaries installed.
- All new Cargo commands were blocked by `cargo: command not found`; `rustc --version` also failed. The verification script exits 127 at its Cargo version check. This blocks compilation and runtime acceptance, not source editing. Supply an authorized offline toolchain or use a Rust-enabled Linux x86-64 environment to continue. Exact command output is in `verification/recovery-toolchain-2026-12-03.log` and `verification/recovery-script-attempt.log`.

## Offline activation update
The missing Rust toolchain blocker is resolved: user-supplied components installed successfully and all 159 tests passed. Official checksum authentication remains unavailable; calculated hashes are recorded. Original later archives and physical ARM64 hardware remain unavailable. Long combined commands can time out; separate suite invocations succeeded.

## Conditional inference increment
No new external build blocker. Offline Rust 1.85.1 remains operational. Remaining nested record, wide frontend and shorter-lived reference inference work is an implementation limitation, not an external blocker. Official archive checksum authentication and physical ARM64 remain outstanding.

## Projection/provenance increment
No new external blocker. Direct dereferencing of function call results remains unsupported by frontend; test fixtures use explicit intermediate bindings. Combined regression execution timed out and remaining suites were completed separately. Original later archives, official archive checksum authentication and physical ARM64 execution remain outstanding.

## 2026-12-03 validation notes
No blocker for Linux offline compilation. The umbrella `cargo test` command timed out in this environment and the parallel inference run encountered an OS `ETXTBSY` race when launching a generated test binary. Serial inference succeeded (71/71); native, differential, and IR suites passed individually. Windows execution remains unavailable and unverified.

## Direct call dereference boundary (2026-12-03)
`*f(args)` is supported only when `f` has a proven immutable `'static` scalar-reference return. General returned-reference lifetime constraints and wide aggregate dereference need explicit region/memory representation before enabling. Windows native runtime validation remains unavailable; this incremental acceptance uses Linux x86-64 and rustc differential execution. ARM64 is in preservation-only mode per owner directive. No toolchain blocker remains.

## Immediate borrowed call-result dereference boundary
Safe scalar reference-return calls with identifiable parameter provenance are supported only as immediate dereference expressions. Arbitrary reference return values, nested record layouts, and general escape/region joins require further development. Raw pointers are deliberately excluded from safe direct-call dereference. No external toolchain blocker; Windows native execution remains unavailable.

## Nested record follow-up (2026-12-03)
Static record references now support nested scalar projections. General nested local record values, writable nested projections, and ABI-accurate nested struct alignment still need architectural work; current eight-byte leaf slots are a restricted calling convention, not arbitrary Rust struct layout. Windows-native runtime verification requires an actual Windows environment. No Rust toolchain blocker remains in this session.

## Nested local records (2026-12-03)
Nested local construction from nested literals and matching named record values is implemented and verified on Linux x86-64. The record leaf layout remains eight-byte scalar slots with lexically sorted fields, not the Rust ABI representation. General nested sub-record assignment, aligned layout descriptors and Windows native execution remain open. The original 0.4.48/0.4.49 archives remain unrecovered.

## Nested local sub-record assignment follow-up (2026-12-03)

Implemented and verified nested local record assignment, including multi-level destinations, snapshot-safe self-assignment and nominal type checks. Remaining architecture work: general alignment-aware aggregate memory descriptors, by-reference sub-record mutation, and ABI-compatible nested record passing. Windows execution has not been tested. No Rust toolchain blocker.

- Recursive record storage descriptors currently use 8-byte internal slots; natural scalar alignment, `repr(C)` padding, Rust target ABI guarantees and by-reference general local records are not implemented. No native Windows verification is available. Preserve the internal representation until a tested ABI migration is implemented.

## ABI-aware aggregate continuation

Natural field-width/padding descriptors are implemented but presently validated
only; the record frontend loses source field declaration order and repr
information, so their canonical alphabetical offsets are **not** Rust ABI offsets.
Do not emit those byte offsets in ELF/COFF or FFI code until source ordering,
repr semantics, and end-to-end native behavioral verification are implemented.
The current eight-byte-slot representation remains verified and unchanged.

## Declaration-order layout follow-up

Source-order natural-byte layout is now validated in compilation but is not yet emitted as a runtime representation. `repr(C)` parsing, target ABI selection, byte-addressed struct loads/stores, and verified ELF/COFF interop remain outstanding. Internal scalar-slot lowering intentionally remains unchanged; no Windows native testing was performed. Parallel test execution occasionally produces `ETXTBSY` from concurrently written test executables; serial inference passed.

## Representation metadata versus binary ABI
`#[repr(C)]` is now parsed and propagated into source-ordered byte-layout
validation; it does not yet select the native aggregate memory representation.
By-value record operations still use Blitz's internal 8-byte-per-leaf slots.
Passing records through C interfaces, deriving field pointers using byte
layout, or exposing them to external code would be unsound without an explicit
byte-addressed lowering path and verified calling convention. Unsupported
representation attributes are rejected rather than ignored.

## Remaining native repr(C) memory/ABI limitations (2026-12-03)

Byte-addressed boxed repr(C) scalar fields now execute on Linux x86-64, but the generic aggregate-reference ABI still exposes bundles of addresses with scalar-slot stores. The compiler conservatively rejects whole-record references to packed boxed repr(C) values and mutable packed-field arguments to functions to avoid eight-byte writes into neighboring byte fields. General by-value repr(C) calls, external C symbols, real alignment guarantees for all Rust representations, static byte-addressed aggregates and native Windows execution are not yet implemented. The next actionable task is a typed indirect store/reference ABI so checked narrow-field mutation can cross function boundaries safely.

## Narrow scalar-reference call stores resolved (2026-12-03)

The previous `repr(C)` packed mutable scalar field-call restriction was lifted
after changing indirect scalar writes to typed-width `HeapStore`. Regression
coverage demonstrates no collateral writes to neighboring fields. Packed
whole-record references remain blocked pending a typed aggregate reference ABI.
Windows native behavior and full C ABI interoperability remain unverified.


## Whole boxed repr(C) aggregate borrow restriction lifted (2026-12-03)

The earlier whole-record boxed repr(C) restriction is resolved **for the
internal typed leaf-address bundle ABI** by using byte offsets with scalar
types and typed indirect stores. External repr(C) by-value passing, C FFI,
Windows execution and general region-sensitive aggregate reference returns
remain unfinished. Existing ABI restrictions outside boxed aggregates remain.

2026-12-03: Named aggregate reference-return binding is guarded against conflicting active reborrows, but region-sensitive return provenance remains limited; dynamic/conditional aggregate projections and precise disjoint-field lifetime tracking need further implementation. Physical Windows native validation and full external C ABI are not established.

## Conditional reference return follow-up (2026-12-03)
Non-static `if` reference returns now validate their arms independently, but general `if` reference-valued *bindings*, precise NLL region joins, and alias-conflict propagation through arbitrary nested branches remain incomplete. Static conditional returns must continue to use their ownership-move protection. Native Windows validation remains unavailable.

## Conditional local reference bindings — partial restriction resolved

Conditional bindings selecting between two **named** scalar references now
preserve both possible origins and the input reborrows. Conditional arms that
create new borrows, dynamic aggregate reference bundles, and general lexical
or path-sensitive region analysis remain unsupported. This is a verified
subset, not a general borrowing implementation; Windows native execution
remains unverified.

## Conditional direct-borrow reference bindings

Supported for ordinary scalar locals, including named/direct mixed arms, with conservative union-of-origins access checks. Direct borrows of heap/nested aggregate projections are not handled by this path and require their own type-width, lifetime and parent-loan descriptors. General non-lexical lifetime analysis is not implemented. Windows native execution remains unverified.

## Conditional boxed-field join limits (2026-12-03)

Narrow direct projected borrows are supported for named boxed `repr(C)` record fields with known byte offsets and scalar types. General dynamic indexed heap field projections, whole aggregate conditional bundles, and precise path-sensitive NLL joins are still unsupported. Windows native execution and C ABI interoperability remain unverified. No blocker prevents continuing Linux-first implementation.

## Nested conditional alias provenance remaining limitations (2026-12-03)
The verified join now preserves inherited alternate allocation/offset loans through another named conditional scalar reference. Region analysis still uses conservative loan expiration, does not solve general non-lexical regions and does not permit arbitrary nested aggregate by-value aliasing. Windows behavioral execution is unavailable; native x86-64 Linux testing passed. No blocker for continuing incremental development.

## Conditional-arm region analysis scope (2026-12-03)
The current last-use expiration recognizes enclosing continuation references in nested `if` arms. Loops conservatively preserve enclosing reference loans because iterations repeat; precise loop liveness and general NLL/region solving remain open. No blocker prevents further Linux-first compiler implementation.

## Projected conditional alias expiration (2026-12-03)
No external blocker for Linux implementation. The deduplicated phantom origins and synchronized field-metadata expiration are tested, but borrow checking still uses a conservative statement-scoped approximation; general path-sensitive NLL, arbitrary aggregate aliases, Windows native execution and external C ABI interoperability remain unverified.

## Remaining aggregate alias-analysis limitations (2026-12-03)
Byte-range conflict checking now accounts for scalar widths for direct boxed field projections, but nested place paths, by-value aggregate aliases, dynamic indices and control-flow-sensitive exclusion remain incomplete. The existing conditional-join loan model is conservative and is not a general Rust NLL engine. No Windows runtime validation is available.

## Byte-range conditional alias follow-up (2026-12-03)
Checked byte-span conflict handling and representative conditional nested-field tests are verified, but dynamic aggregate indices, generalized place-region reasoning and full non-lexical borrow lifetimes remain incomplete. Windows native execution remains unverified. Rust 1.85.1/Cargo 1.85.1 offline toolchain is active via `/mnt/data/rust-prefix/bin` in this environment.

## Conditional loan analysis scope (2026-12-03)

Repeated inherited phantom loans are deduplicated against primary conditional arm origins, but general NLL region solving and dynamically indexed overlapping projections remain incomplete. This is a language-capability limitation, not a Rust toolchain blocker. Windows native runtime verification is still unavailable.

2026-12-03 region-expiry increment: No compilation blocker. Conditional region-key lifetime cleanup is verified, but general non-lexical lifetime/region solving and full Windows execution are still outstanding. Linux x86-64 primary verification only; ARM64 feature expansion remains deferred.

### Conditional reborrow join limitation — 2026-12-03
Conditional `&mut *named_ref` arms now retain their parent loan and pass Linux x86-64/rustc behavior checks. Arbitrary expression-valued reborrow chains and general non-lexical region solving are not implemented. Windows native behavioral validation remains unavailable; ARM64 is maintenance-only. The combined inference command timed out; all 93 tests passed in bounded exact-name runs with offline rustc on PATH.

## Terminal-branch liveness increment
No compiler or regression blocker for this increment: all nine suites (194/194) and optimized release passed on Linux x86-64. Scope remains incomplete for general non-lexical lifetime inference, dynamic overlapping projections and Windows native execution. `cargo fmt` is not required for validation in the offline installation.

## 2026-12-03 conditional aggregate liveness status
No toolchain blocker: offline Rust/Cargo 1.85.1 build and tests pass. The new declaration-site liveness correction and nested terminating aggregate test pass (196/196). Remaining limitation: conservative branch-sensitive region solving, especially aliases that survive conditional joins; no claim of complete Rust NLL. Native Windows not yet executed. ARM64 feature expansion deferred by platform directive.

## Synthetic aggregate reborrow ownership follow-up (2026-12-03)

The scope of the verified change is metadata expiration for synthetic aggregate and region reborrow keys. This does not implement a full path-sensitive lifetime solver; branch-specific alias sets, dynamic projected offsets, and loop-carried loans remain conservative. No verified Windows execution.

## 2026-12-03 reachability-aware branch analysis

No external implementation blocker for this increment. General loop path-sensitive region analysis, Rust-compatible non-lexical lifetime solving, and Windows native runtime verification remain incomplete. The new branch-effects model deliberately does not claim to solve these.

## 2026-12-03 — Loop-backedge liveness limitations
No build blocker for the scoped loop-backedge refinement: offline Cargo, 200 regression tests and optimized release pass. It does not solve general loop fixed-point region inference, dynamic aliasing, precise edge-specific `break`/`continue` loans, or Windows native behavior. ARM64 remains maintenance-only per platform directive.

### 2026-12-03 loop-edge verification
No toolchain blocker. An attempted relaxation that excluded break-only outer loans was unsound relative to rustc (E0506); it was repaired before verification. Loop-edge analysis now excludes unreachable reads only, while preserving outer break-only loans. Full nine-suite regression passed (202/202) and offline release build succeeded. No Windows native execution validation.

### 2026-12-03 loop loan edge state limitation
No compilation blocker: Rust 1.85.1/Cargo offline tools run successfully. Edge-specific read sets are now represented independently, but loop-carried reference value state and branch-specific kill sets are not yet solved. Exit-edge reads remain part of conservative header lifetime checks; dropping them was previously found incompatible with rustc E0506. Native Windows testing is unavailable.

### Loop reference-value joins remain incomplete (2026-12-03)
Loop-edge read analysis now distinguishes lexical binding identity across declarations and branch-local shadows, but it does not yet compute fixed-point reference values at each backedge. Owned/reference binding shadowing is still rejected by the frontend. Do not claim that the analyzer's shadow-specific unit cases imply frontend shadowing support. Windows runtime remains untested.

## 2026-12-03 — Loop-carried origin closure scope
No external blocker for the verified increment. Loop-local named/conditional
reference origins are conservatively joined, and synthetic reborrow parents
are closed to a fixed point at the loop header. General mutable reference
reassignment across loop iterations, dynamic field indices and complete
non-lexical lifetime/region inference remain unsupported or conservative.
Windows native runtime verification has not been performed.

- Mutable reference-binding declarations and reassignment (`let mut r = &x; r = &y`) are still rejected by Blitz. The loop-edge origin transfer analyzer now preserves possible predecessors, but runtime lowering support is required before the capability can be claimed. A rustc differential boundary test records this limitation.

### Remaining reference-binding control-flow limitation (2026-12-03)
Straight-line mutable scalar reference-binding declarations and assignments now work; `r = &other` in a nested `if`/`while` body is deliberately rejected (`reference reassignment inside branches or loops requires region-value joins`) pending predecessor/backedge provenance handling. Conditional mutable-reference declaration, non-scalar mutable aggregate rebinding, and full Rust NLL remain incomplete. Linux native tested; Windows execution unverified.

## Conditional mutable reference binding joins — development checkpoint
Starting at `d22aa90`, `src/ir.rs` now lowers straight-line mutable scalar-reference binding reassignments inside non-loop `if` arms, records each arm's resulting reference origins, and joins reachable provenance under synthetic loans owned by the outer reference binding. Runtime pointer writes retain the existing stable reference slot; terminal arms do not contribute origins to the join. Differing projected offsets lose range-specific precision rather than taking an arbitrary branch's offset. Assignments in loops remain rejected until backedge reference-value transfer and region convergence are implemented. This is a scoped improvement, not full Rust NLL or broad mutable aggregate-reference reassignment. Regression `conditional_mutable_reference_binding_joins_x86` checks both arms in optimized/unoptimized Linux x86-64 against rustc and rejects conflicting mutation after a join; the prior negative fixture now exercises unsupported loop reassignment. Keep v0.4.47 until release criteria are met. See `verification_logs/conditional_rebinding/` for actual suite outputs.

## 2026-12-03 — loop mutable-reference value joins (`loop_rebinding`)

Production `src/ir.rs` now lowers loop-local and conditional-loop scalar mutable reference reassignments. At a while-loop join it retains both the incoming/preheader reference origins and the body-exit origins under owner-scoped synthetic loans, preserving stable runtime pointer slots, parent reborrows, and only a universally shared projected-field offset. The conservative join accommodates zero iterations and repeated backedges; this is not a full path-sensitive fixed-point solver. Additional native x86-64 optimized/unoptimized rustc comparisons cover straight-line and conditional loop transfers, including the existing prior frontend-boundary fixture now converted to a positive test. An invalid mutation conflicting with the possible preheader origin is rejected. The full nine-suite regression passes 217/217; optimized build and executable version `blitz 0.4.47` pass. Logs: `verification_logs/loop_rebinding/`.

Remaining work: fine-grained edge-specific reachability for `break`/`continue` and complete NLL alias expiration; projected aggregate reference rebinding and Windows native execution remain unverified. Retain release metadata at 0.4.47 until its broader release criteria pass.

### Remaining after terminal loop-edge snapshot implementation (2026-12-03)
Both `break` and `continue` reference origins are preserved at loop joins, but
they are conservatively unioned with preheader and reachable fallthrough.
Precise exit/backedge fixed-point convergence and general Rust NLL are not yet
implemented. Windows native execution remains unverified.

## Outstanding after synthetic-parent loop join (2026-12-03)
The loop join still conservatively combines zero-iteration, fallthrough, continue and break origins; preserving synthetic parent region relationships does not constitute a complete fixed-point loop value/lifetime solver. Windows native execution is unverified. Release metadata stays at 0.4.47 pending broader acceptance.

### Remaining after loop-edge partition (2026-12-03)
Loop-origin partitions avoid injecting break-only origins into a subsequent iteration's header summary, but cannot yet compute precise per-iteration reference-value kills/gens or full non-lexical lifetime convergence. Windows native execution still unverified; Linux x86-64 tested. No release promotion.

### Remaining after conditional-source parent transfer (2026-12-03)
The loop-join implementation preserves additional parent provenance for named conditional alternatives but still uses conservative origin unions; no complete fixed-point iteration-value solver or Rust NLL claim is justified. Projected aggregate reference rebinding and Windows execution remain insufficiently verified. Keep release 0.4.47.

### Loop reference convergence remains incomplete (2026-12-03)
Storage-slot consistency and projected alternative offsets are verified at joins, but the compiler still conservatively unions loop-header and exit provenance rather than solving fully path-sensitive reference definitions/replacements to convergence. This is a correctness/precision development limitation, not a toolchain blocker. The offline Rust/Cargo 1.85.1 toolchain is available at `/mnt/data/blitz-local/bin`. Windows native execution remains unverified.

### 2026-12-03 — missing loop-edge binding guard (unverified)
Production `src/ir.rs` now rejects a reachable loop predecessor that lacks an expected header-visible mutable reference binding rather than dropping that predecessor's loan origins. A unit regression covers preheader, fallthrough, continue and break states. `git diff --check` passed. The attempt to run `cargo test --locked --offline --lib loop_join_rejects_missing_carried_binding_on_each_reachable_edge` failed with `cargo: command not found` (exit 127). Full regressions and release compilation are pending; do not promote the compiler version or call this release verified.

## Loop reference analysis (latest checkpoint)

The previously unverified `fe0f9cb` missing-predecessor guard caused a valid terminal `break`/`continue` reference-rebinding test to fail. This is now repaired without weakening that guard, and the full regression suite passes. The locally archived toolchain can be restored from Rust/Cargo 1.85.1 installer tarballs; toolchain absence is no longer a blocker in this environment. Exact path-sensitive fixed-point loan expiration and Windows native execution are still unverified.

## Verified loop projected-offset consistency increment (2026-12-03)

Building on `e4360da`, `src/ir.rs::loop_predecessor_origins` now rejects contradictory byte-offset metadata when the synthetic `$aggregate$` alternative and corresponding `$region$` alias describe the same projected reference. Previously it silently preferred one entry, risking an incorrect borrow-range check. New unit test `loop_join_rejects_conflicting_projected_offsets` covers rejection, matching offsets, and region-only metadata. All nine regression suites passed 223/223 (library 64, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 106, IR 2, native 22). The inference suite was verified in six bounded batches. Offline check and optimized release build passed; executable remains `blitz 0.4.47`. Verification logs: `verification_logs/loop_offset_consistency/`. This is a safety validation increment, not a complete fixed-point borrow solver. Next: represent branch-sensitive loop reference transfers and expiration without losing projected-parent and byte-range provenance.

## Loop reference precision (2026-12-03)
The verified deterministic loop-predecessor ordering increment does not remove the architectural limitation: loop joins conservatively union possible origins and cannot yet replace/expire references with a complete path-sensitive fixed-point solver. Windows runtime unverified; Linux x86-64 native verified. No toolchain blocker: Rust 1.85.1 available under `/mnt/data/blitz-toolchain/bin`.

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

## Remaining projected-reference convergence scope (2026-12-03)

Transitive parent-loan validation is now implemented and verified, but origin-specific projected-field offset and parent metadata are not yet fully propagated by a general loop-backedge fixed-point solver. Rust NLL completeness and Windows native execution remain unverified. The new validator conservatively stops when ancestor metadata is not present in the current reference state.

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
Reference creation identity limitations: only direct lexical stack reference creation is stabilized by this increment. Conditional-arm direct borrows, call-site temporaries, dynamically instantiated heap borrows and generalized parent-loan site identities remain unproven. Replay-wide fact universe not yet finite; retain 128-pass limit. Windows native and physical ARM64 unverified.

## Conditional-arm reference identity increment (2026-12-04)
Only lexical scalar conditional reference bindings and direct conditional stack-borrow arms are newly stabilized. General projected reborrow creation, conditional aggregate field projection IDs, call-site temporary loans and multiple dynamic instances still require dedicated validation. This does not prove a finite complete fact universe; 128-pass replay safeguard retained. Linux x86-64 verified; Windows not executed, ARM64/BlitzVM expansion deferred.

## Projected aggregate reference identity checkpoint (2026-12-04)

Production `src/ir.rs` now reserves stable lexical pointer IDs per leaf for annotated record/array reference declarations, preventing unrelated temporaries from changing aggregate parent-pointer identities. Original targeted regression failed on (11,12) vs (15,16) and passed after correction. A second regression verifies six distinct stable pointer identities for two records and one array. Opt-in `BLITZ_PROVENANCE_DIAGNOSTICS` reports bounded loop replay identity/fact counts and new facts per pass without changing analysis. Offline check, optimized release and nine test suites passed (289/289); logs in `verification_logs/projected_reference_identity/`. Version is still 0.4.47. `ProvenanceFacts`, `JoinLoanIdentities`, and 128-pass guard remain. Unannotated/dynamic aggregate borrows are not yet covered by stable lexical leaf reservations; full finite-height convergence is unproven.

### Inferred aggregate borrow lexical IDs (2026-12-04)
Verified inferred record/array borrow leaf reservation, including branch shadowing and temporary-order identity stability. 291/291 regression tests passed; release version remains 0.4.47. See verification_logs/inferred_aggregate/RESULTS.md. General dynamic projected/call-site identities and full dataflow convergence remain open; 128-pass safeguard retained.

### Supported runtime-indexed reference projection identity (2026-12-04)
Implemented stable lexical selected-pointer IDs for existing runtime `r[i]` aggregate-reference reads (not for unsupported `&array[i]` scalar borrows). Baseline observed selected pointer IDs 22 vs 26 under unrelated temporaries; corrected repeated projections preserve site IDs, independent sites remain distinct. Optional diagnostics now distinguish current join-state facts, cumulative observed IDs/facts, unique SSA IDs and repeated SSA allocation events. Six native Linux x86-64 / rustc comparison variants passed; all nine suites passed (296/296); offline Cargo check and optimized release version 0.4.47 passed. See `verification_logs/dynamic_projection/RESULTS.md` for bounded batch evidence and measurements. `ProvenanceFacts`, `JoinLoanIdentities`, native array layout and 128-pass limit retained. Runtime-indexed borrow syntax, dynamic mutable aliases, call-site temporary loan identities and complete finite convergence remain outstanding.

### Runtime-indexed scalar borrow scope (2026-12-04)
Only one-dimensional local scalar arrays with a local identifier index are supported in new `&array[index]` / `&mut array[index]` syntax. Arbitrary index expressions, nested dynamic borrow projections and dynamic borrowing through whole-aggregate reference or Box parents remain unsupported and fail closed. Unknown runtime indices reserve all possible local array element origins (may reject valid disjoint borrows). Static lifetime escape is rejected. Dynamic borrow identity is a lexical SSA pointer slot, not a proof of disjoint runtime instances. General finite-height replay proof, conditional Box consumption, call-site temporary loans and Windows native execution remain outstanding. 128-pass replay safeguard retained.

### Outstanding after call-site temporary identity increment (2026-12-04)
Stable source-level scalar call argument identities are verified, but general multi-leaf aggregate call temporary identity stabilization, temporary-loan escape precision and complete finite-height analysis remain unproved. The 128-pass safeguard is intentionally retained. Inference full-process execution timed out after 136 passes; remaining 12 test cases were individually run and passed. Windows native runtime not verified; ARM64/BlitzVM expansion deferred. See `verification_logs/call_temporary/RESULTS.md`.

### 2026-12-04 — multi-leaf aggregate call lexical identities
Verified source increment from `f3f73d6`: reserve each directly borrowed record/array call-argument ABI leaf identity at the lexical call site rather than allocating during expression lowering. The original production regression showed pointer IDs `(11,12)` vs `(15,16)` for identical semantic leaves; corrected tests pass, along with distinct multi-site leaf identity and Linux x86-64/rustc tests of returned projection lifetime protection and overlapping mutable-call rejection. Nested aggregate-call loops also execute correctly. All 307 tests passed (104 lib, 150 inference, 22 native, 16 CLI, 7 differential, 2 casts, 2 compound, 2 graph, 2 IR), plus offline check and optimized release build; version stays 0.4.47. Diagnostics include nonzero parent-loan relationships, canonical facts, new facts per pass, cumulative SSA identities and physical allocation events. Full audit and exact logs in `verification_logs/aggregate_call_leaves/IDENTITY_AUDIT.md`. Remaining limitations: dynamic boxed aggregate leaf call paths and parent fact universe are not proven bounded; 128-pass limit remains; Windows/physical ARM64 not verified. AGENTS.md unchanged.

## Verified boxed aggregate call-leaf identity continuation (2026-12-04)

From d058335, boxed direct whole-aggregate function argument leaves use pre-reserved lexical call-site pointer identities rather than heap-offset computation SSA IDs. This preserves separate leaf pointer IDs, original storage origins and conservative heap lifetime reservations, including returned-projection signature loans. Baseline ID drift [14,16] vs [18,20] corrected. New optimized/unoptimized Linux x86-64 + rustc positive and negative regressions passed. All 310/310 tests passed in bounded batches; offline check and release build passed, executable remains blitz 0.4.47. Logs and concrete identity audit: verification_logs/boxed_aggregate_call/. Full finite-domain proof incomplete; keep 128-pass safeguard, no Windows runtime verification. Next prioritize boxed/nested synthesized temporary paths and a complete bounded parent-loan abstract universe before convergence replacement.

## 2026-12-04 — Remaining finite-domain obligations

The reference assignment transfer IDs no longer depend on unrelated temporary SSA allocation or the order of inherited alternatives. This does not imply complete finite-domain convergence: dynamic heap instances, aggregate construction paths, circular parent-loan relationships and globally nonmonotone transfer effects still need sound abstraction or rejection conditions. Representative loop diagnostic: two passes; current storage=2, reference=1, parent=0, synthetic=2, complete facts=2; new facts 1 then 0; cumulative unique SSA IDs 11 on both; SSA allocation events 11 then 19. Keep 128-pass safeguard. Windows native and physical ARM64 execution unverified.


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
Remaining: consume-and-continue without definite reinitialization is rejected; post-loop use of owner with any reachable consuming break is conservatively rejected. No comprehensive heap/parent-loan finite-universe proof; Windows unverified.


### 2026-12-15 — Remaining ownership work

Generalized normal and continue backedge ownership is now verified. Conditional availability is not evidence of a live owner for source access; runtime flags govern cleanup. Generalized consuming calls across protected control-flow paths, complete heap/parent-loan finite-universe proof, physical ARM64 and Windows verification remain outstanding. The unavailable historical 344/346-test checkpoints were not recovered; the current verified inventory is 338 tests on the reconstructed sanitized lineage. Retain the 128-pass safeguard and version 0.4.47.
