# Implementation status

## Verified milestone: 0.4.47 — persistent statics and static lifetimes

Source implements module-level constants (including float and 128-bit), persistent read-only scalar/128-bit/aggregate statics, 16-byte-aligned wide objects, established internal record/array layout, and typed scalar/wide/aggregate static reference returns and parameter forwarding. Static provenance is proven from actual static origins, never assigned to ordinary stack or heap references by a lifetime annotation. Static memory is emitted in executable read-only mappings on x86-64 and ARM64.

Tests execute generated native x86-64 and ARM64 VM/ELF binaries in optimized and unoptimized modes, compare valid cases with rustc, verify actual dereferencing, repeated address identity and distinct static objects, wide low/high words, array/record access, parameter and return forwarding, and memory write-protection. Illegal lifetime upgrades and invalid initializers are rejected.

### Verified regression suites (bounded serial executions)

| Suite | Passed |
|---|---:|
| Library unit | 35 |
| casts | 2 |
| CLI | 16 |
| compound | 2 |
| differential | 7 |
| graph | 2 |
| inference | 69 |
| IR | 2 |
| native | 21 |
| **Total** | **156** |

`cargo check --offline`, `cargo build --release --offline`, and release executable version were verified. Full batch logs are in `verification/0.4.47-*-final.log` (native suite in `0.4.47-native-final.log`). An initially combined backend command timed out, but the native suite was re-run independently and passed 21/21.

### Known limits

Blitz's array/record storage is eight-byte-per-leaf internal layout, not Rust external ABI or packed storage. Full Rust reference lifetime/region analysis, mutable statics, general arbitrary static expressions and physical ARM64 hardware verification are not claimed.

## Recovery development checkpoint (2026-12-03; NOT a verified release)

Only the archived v0.4.47 release and an older 0.4.47 development checkpoint could be recovered. Reported v0.4.48 and v0.4.49 archives and the newer wide-reference changes are absent from available Project/Library files. The actual restored source retains Cargo.toml version 0.4.47.

New, UNVERIFIED implementation: `src/ir.rs` now lowers `if` expressions returning scalar `&'static` references with conditional control-flow and a common result pointer. Each branch is checked against a proven immutable static origin (static object, a static-returning call, or a previously proven static reference); an ordinary stack/heap source is rejected even when it lies in the untaken branch. `tests/native.rs` and `tests/inference.rs` add positive/negative and x86-64/ARM64 VM/ELF tests.

Verification attempt: `cargo check --offline` could not start (`cargo: command not found`). No Rust toolchain was found in the container. Tests, binary compilation, and rustc differential comparison are NOT verified for this patch. Do not promote to 0.4.48/0.4.49 on this evidence. See verification/recovery-2026-12-03.log.

## Recovery continuation — 2026-12-03 (uncompiled, not release-ready)

The accepted recovery ZIP is unchanged (SHA-256 in `verification/recovery-baseline-sha256.log`). The local `development` Git branch starts with a commit of that exact extracted source. Changes in this pass are a reconstruction from available v0.4.47 source and handoff, not the recovered original 0.4.48/0.4.49 code.

Production lowering in `src/ir.rs` now attempts recursive conditional scalar and aggregate static-reference values. The aggregate path selects complete bundles of immutable addresses, preserving sorted record-field order and existing flattened array order. It is used for static parameters, typed static bindings, conditional returns, and nested forwarding calls. Scalar static arguments and typed bindings use the existing recovered scalar conditional-return helper. The scalar path accepts checked fixed scalar projections from direct static records/multidimensional arrays and proven static aggregate parameters, rejects local/heap/non-static origins and excludes exposing the private wide-word representation through the new projection path. Conditional arms use the existing conservative outer-Box move protection. Inference recognizes explicitly annotated static record/wide-reference bindings with conditional initializers. Existing direct static-aggregate forwarding retains its caller-owned result buffer convention.

`tests/inference.rs::reconstructed_static_conditional_forwarding` adds six positive programs with intended native x86-64, ARM64 raw VM, ARM64 ELF, optimized/unoptimized and rustc comparisons, and nine rejection cases. Earlier recovery tests remain. These are authored tests, NOT executed tests. No new compiler test passed or failed at runtime because no Rust toolchain is available. Full arbitrary lifetime/region analysis, unannotated conditional reference inference, nested records/subaggregate reference slices, and general Rust layout compatibility remain unfinished.

Current checks: `git diff --check` passed, `bash -n scripts/verify-recovery.sh` passed. Actual build/test attempts and failed package/download discovery are in `verification/recovery-toolchain-2026-12-03.log`. The verification script executed and stopped at `cargo --version` with status 127. Historical 156/156 results remain solely the v0.4.47 baseline. The package version is deliberately unchanged and no new release is promoted.

## Offline recovery acceptance (2026-12-03)
User-supplied Rust 1.85.1 rustc, rust-std and Cargo components installed in `/mnt/data/blitz-rust-local`. SHA-256 of supplied bytes recorded in `verification/cargo-activation/toolchain-sha256.log`; no independent official checksum supplied. `cargo check --locked --offline`, all three targeted recovery tests, all nine regression suites (159 unique tests, zero failures), optimized release build and version check passed. The first serial script invocation timed out during compound tests; compound, differential, graph, inference, IR and native were independently rerun to completion. The reconstructed tests cover optimized/unoptimized native x86-64, ARM64 raw VM and ELF, rustc comparisons and invalid provenance rejection. No source repair was needed. Package remains 0.4.47; this is a verified recovery branch, not original 0.4.48/0.4.49. Physical ARM64 untested.

## Verified conditional reference inference increment
Production lowering now recognizes unannotated shared static conditionals, unifies branch referent types and array shapes, and supports constant static subarray address-bundle projections and scalar field/array leaf inference. Both arms are validated even for constant conditions. Expanded cross-backend test adds five positive and five rejected programs. All 159 regression test functions pass; release build and version check pass. Package remains 0.4.47. Full shorter-lived conditional references, nested records and unannotated direct wide borrows remain unfinished. See HANDOFF.md and verification/inferred-conditional/.

## Verified projection/provenance increment
Extended actual lowering in src/ir.rs for unannotated static scalar leaf projections and nested block provenance restoration; checked subarray offsets. Added two positive and three negative programs to the existing harness, including three-dimensional static subarray forwarding and scalar record-field forwarding. Cargo check passed; 159/159 regression functions passed, including expanded cross-backend/rustc tests; optimized build passed (0.4.47). Logs in verification/projection-provenance/. Full nested record representation and wide frontend inference remain unfinished.

## Development checkpoint: unannotated wide-reference inference (2026-12-03)
- `src/wide_runtime.rs` infers wide referent types for unannotated borrows of local and static `i128`/`u128` values, and retains static return provenance when inferring conditional references from static-returning calls.
- Conditional inference only unifies identical inferred types; the frontend no longer arbitrarily chooses the first arm's type. Existing IR provenance checks reject stack-to-static upgrades and incompatible wide reference types.
- `tests/inference.rs::static_wide_typed_reference_execution` includes additional local/static, conditional and mixed-origin positive/negative programs with native x86-64, ARM virtual backend and rustc comparison coverage.
- Verified: Cargo check offline; targeted test; 71 inference tests (serial); 22 native tests; 7 differential tests; 2 IR tests; optimized offline release build. The full `cargo test` umbrella invocation timed out; a parallel inference run independently failed with `ETXTBSY` on a shared generated test executable, then succeeded serially. No Windows native execution performed. Package remains v0.4.47 pending full milestone acceptance.

## Verified direct static-reference call dereference increment (2026-12-03)
Atop `547daa3`, the frontend accepts `*function(args)` for functions proven to return a shared static scalar reference. The parser uses an internal `$deref_call$` expression form; IR emits the actual call, then a typed indirect load. Inference traverses and constrains call arguments. Calls without proven static scalar reference returns are conservatively rejected, including ordinary scalar returns and invalid/missing functions. Arbitrary shorter-lived reference-return calls and wide aggregate reference dereferences are not yet supported.

The new `direct_static_reference_call_dereference_x86` test verifies optimized and unoptimized native x86-64 execution, compares against rustc and exercises invalid examples. `cargo check --locked --offline`, all nine suites (160 tests, 0 failed), and `cargo build --release --locked --offline` passed. The combined final command timed out after finishing the regression suites; the release was rerun separately and passed. See `verification/direct-call-deref/`. Package/binary remain 0.4.47; this increment is not release promotion.

## 2026-12-03 — Immediate non-static call-result dereference (verified increment)
Direct `*callee(args)` now accepts an immutable or mutable safe scalar reference returned with a validated input-origin lifetime, as well as previously supported proven static returns. It performs call argument borrow validation followed immediately by `IndirectLoad`, so the returned pointer does not escape this expression. Raw-pointer returns are excluded. Added three positive native x86-64 cases, optimized/unoptimized execution and rustc behavioral comparisons, plus four invalid input/lifetime cases. All nine regression suites passed 161/161 total; `cargo check --locked --offline`, optimized release build and executable version `blitz 0.4.47` passed. See `verification/borrowed-call-deref/`. This does NOT establish general region inference, safe returned-reference storage or nested record layouts; Windows runtime remains unverified.

## 2026-12-03 — Recursive static record leaf projections (verified increment)
Nested record field schemas are recursively flattened into lexicographically ordered eight-byte scalar slots in the IR metadata, consistent with module_constants::static_words. Dotted field access and immutable borrow parsing permit e.g. `DATA.head.a` and `&x.head.a` for static aggregates, including forwarding a `&'static Outer` across a function boundary. Cyclic record definitions, duplicate fields, oversized layouts, and missing projected fields are rejected. This is **not** general nested local-record construction, mutation or full Rust struct ABI layout; those require recursive first-class aggregate descriptors and proper target ABI alignment.

Linux x86-64 test `nested_static_record_projection_x86` covers unoptimized and optimized execution, rustc behavioral comparison, borrowed static record parameter forwarding, and three negative cases. `cargo check --locked --offline` and all nine serial test suites passed (162/162). `cargo build --release --locked --offline` passed and executable reports `blitz 0.4.47`. Logs: `verification/nested-static-record/`. Windows native execution unverified. ARM64 code remains maintenance-only.

## Verified nested local record construction increment (2026-12-03)

`src/ir.rs` now preserves declared immediate record field types alongside flattened leaf types during lowering. Nested local record literals recursively expand into existing independent scalar slots, including nested fields initialized from matching record locals or function results. Nominal nested record types, complete field coverage, and duplicate field rejection are enforced. This is not an ABI-aligned struct memory layout and does not implement generic nested aggregate mutation or cross-target ABI layout descriptors.

Linux x86-64 behavioral test `nested_local_record_literal_x86` passed optimized/unoptimized execution, rustc comparison and four invalid constructions. Cargo check, release build and nine serial regression suites passed (163/163). Executable remains `blitz 0.4.47`; no release promotion. Logs: `verification/nested-local-record/`.

## Verified nested local record assignment increment (2026-12-03)

Frontend assignment parsing accepts multi-component dotted destinations. IR lowering resolves the declared nominal type for nested local-record assignments, snapshots the entire RHS before updating destination scalar slots (including self-assignment), validates each leaf type and rejects writes through immutable local record bindings. `record_snapshot` supports nested record projections as values. This remains a scalar-slot representation rather than a target-ABI-aligned struct layout, and does not implement general by-reference aggregate mutations. Added `nested_local_record_assignment_x86` (positive optimized/unoptimized native x86-64, rustc differential, four negative inputs). Offline Cargo check and all nine serial suites passed (164/164). Optimized release build and executable version `blitz 0.4.47` passed. Logs: `verification/nested-local-assignment/`.

## Recursive internal record storage descriptor (2026-12-03)

The development branch introduces `RecordStorageNode` and `RecordStorageLayout` in `src/ir.rs`. It builds a recursively nested, deterministic field tree from the previously flattened record declarations; computes checked internal scalar-slot offsets, total storage size and alignment; and rejects malformed or conflicting field paths. Both static-record reference layout and boxed-record layout use the same checked descriptor rather than independent offset rules. This internal storage convention remains **8 bytes per scalar slot**, and is **not** yet the Rust ABI or a general byte-accurate `repr(C)` layout. The next step is to represent natural scalar widths, padding and target ABI rules while preserving the existing slot-based call convention during migration. Unit and targeted nested-record tests cover the new descriptor. Verification logs are in `verification/recursive-storage-layout/`.

## Natural-byte aggregate descriptor increment (2026-12-03)

The production record leaf-layout boundary now also validates a separate recursive
byte-addressed descriptor. `RecordByteLayout` in `src/ir.rs` computes natural
scalar sizes/alignments (1/2/4/8 bytes), recursively aligned nested records,
and checked field offsets and tail padding. It does **not** change the existing
8-byte-per-scalar-slot runtime representation, and cannot be used as a Rust ABI
layout: declaration order and repr attributes are not retained in the current
frontend. Follow-up work must preserve source field order, support repr attributes,
and migrate loads/stores/calls only alongside corresponding ABI tests.

Verification: `cargo check --locked --offline`, targeted four layout tests,
nine regression suites (168/168), `cargo build --release --locked --offline`,
and executable version `blitz 0.4.47` passed. Logs:
`verification/byte-layout-descriptor/`. The combined regression invocation
timed out during graph; graph and remaining suites passed independently.

## Declaration-order natural-byte validation (2026-12-03)

`src/ir.rs` now derives an additional natural-byte record descriptor from the frontend's **ordered** record field declarations, recursively preserving nested declaration order, natural scalar alignment, and trailing padding. The descriptor is checked in the production `compile_source` record-validation path alongside the established lexical scalar-slot representation. Three new library tests cover nonalphabetical declaration order, nested padding, recursive and duplicate record rejection, and successful source compilation through the production path.

This increment **does not change runtime record loads/stores, scalar-slot ordering, representation attributes or external ABI**. It is preparation for an explicitly tested byte-addressed lowering migration, not `repr(C)` support. Offline Cargo check passed, all nine regression suites passed (171/171, including a serial rerun of inference after an unrelated generated-executable ETXTBSY collision), and optimized release build passed. Executable still reports `blitz 0.4.47`. Logs: `verification/declaration-order-byte-layout/`.

## 2026-12-03 — Explicit C representation metadata (verified incremental frontend/layout feature)

`src/frontend.rs` accepts a single `#[repr(C)]` before a record declaration,
retains `RecordRepr::{Rust,C}` alongside the ordered field declarations, and
rejects unsupported record attributes (`packed`, `align`, `Rust`, stacked or
misplaced attributes) rather than silently ignoring them. The record-validation
path in `src/ir.rs` carries the declared representation into `RecordByteLayout`
and computes nested source-order natural-byte offsets and padding. The existing
register-slot storage/calling convention remains unchanged: **this is not C ABI
interop** and cannot yet be used for pointer-based native struct loads/stores.

Tests: three new unit tests and one Linux native x86-64 behavior/rustc differential
test. Offline check and optimized release build passed. Nine test suites pass
175/175 (45 lib, 2 casts, 16 CLI, 2 compound, 7 differential, 2 graph,
77 inference, 2 IR, 22 native), graph run separately after the aggregate test
command timed out. See `verification/repr-c-metadata/` for logs. Binary
still reports `blitz 0.4.47`. Next implement byte-addressed record field
loads/stores on Linux behind a representation-aware codegen boundary; verify
actual ABI layout and pointer semantics separately before permitting FFI.

## Verified incremental milestone — native byte-addressed boxed repr(C) records (2026-12-03)

Starting at `59d7b6c`, native boxed `#[repr(C)]` records now derive actual heap field offsets from the declaration-ordered recursive byte layout rather than eight-byte scalar slots. Nested fields retain natural widths, alignment and padding; `Box::new` uses the matching offsets for each typed heap store, and Box-returning functions/parameters recover the same layout. Direct field assignment and compound operations use width-aware `HeapStore` rather than the eight-byte `ReturnStore` operation, preventing neighboring packed fields from being overwritten. Linux native `bool` heap loads/stores are byte-width; ARM64 type selection was kept consistent without introducing an ARM64 feature requirement.

A new Linux x86-64 regression covers nested `u8`, `u16`, `u32` and `bool` fields, return-through-function, compound assignment and mutable direct field reborrowing, optimized/unoptimized native execution and rustc behavioral comparison. A unit test checks actual byte offsets and alignment; negative tests reject alias conflicts and whole-aggregate or mutable packed-reference call paths that still use scalar-slot writes. Nine existing regression suites pass **177/177** (46 library, 2 casts, 16 CLI, 2 compound, 7 differential, 2 graph, 78 inference, 2 IR, 22 native). `cargo check --locked --offline` and optimized release build pass; executable version remains 0.4.47. Results are in `verification/repr-c-boxed-byte/`.

**Scope limitation:** This is a native heap field access increment, not a general C ABI implementation. By-value records, static records, Rust-repr records and aggregate reference bundles retain their prior scalar-slot lowering. Packed whole-record references and mutable packed-field calls are rejected until byte width metadata can be propagated through reference parameter IR. No native Windows execution was performed.

## Verified incremental milestone — typed indirect scalar stores across calls (2026-12-03)

The production IR lowerer emits typed `HeapStore` for scalar dereference writes
and projected scalar reference writes, replacing unchecked eight-byte
`ReturnStore` on those paths. Mutable narrow-field references into byte-layout
boxed repr(C) records may now be passed through function arguments safely,
subject to existing mutability/borrow checks. Native optimized and unoptimized
x86-64 execution and rustc differential result passed for `u8`/`u16` writes
next to a `u32` field. Whole packed aggregate borrows still rejected. Nine
serial regression suites **178/178 passed**; offline check and optimized
release build passed; version remains `0.4.47`. Evidence in
`verification/packed-call-20261203/`.


## Verified increment — boxed repr(C) whole-record reference bundles

Whole boxed record borrows now lower to typed leaf-address bundles, enabling
checked cross-function mutation of nested narrow fields in the internal ABI.
Targeted Linux x86-64 optimized/unoptimized execution and rustc comparison
passed; negative borrow and lifetime cases rejected. All nine serial suites
passed 179/179; offline Cargo check and optimized build passed. No Windows
behavioral verification or C ABI interoperability is claimed. See
`verification/whole-record-bundle/`.

## Nested projected-return provenance increment (2026-12-03)

Extended `src/ir.rs` to check active parent reborrows when binding a scalar reference returned from a function whose selected lifetime originates in a *named aggregate reference*. This prevents unvalidated parent reuse during projected-reference return binding; this is a conservative local-region guard, not full path-sensitive lifetime inference. `tests/inference.rs::repr_c_nested_returned_field_region_x86` validates returned mutable `u16` through a nested boxed `repr(C)` record, typed mutation in a second call, adjacent `u32` preservation, unoptimized and optimized Linux native behavior, a rustc comparison, and negative cases (shared-to-mutable lifetime, returning a local, and conflicting live mutable reborrow).

Validation: Rust/Cargo 1.85.1, offline `cargo check`, nine suites in bounded invocations: library 46, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 81, IR 2, native 22 = **180 passed, 0 failed**. The initial combined invocation timed out during differential; differential separately passed 7/7. An initial negative fixture was incorrectly expected to fail despite unused reborrow ending under Rust NLL; the fixture was repaired to retain a live conflict. Release build passed, executable `blitz 0.4.47`. Logs in `verification/nested-return-region/`.

Remaining: region-sensitive return provenance through conditional function calls and nested aggregate aliases, general byte-aligned aggregate references, C ABI and native Windows verification. No release promotion.

## 2026-12-03 — Conditional non-static reference returns
Verified increment after b9b8d5f: both conditional return arms are separately checked through existing scalar/aggregate reference return provenance rules, including two-input lifetime joins and nested boxed repr(C) projections. The static-return path remains guarded against conditional owned-value moves. Tests: `verification/conditional-return-region/`, 181/181 suite pass, Cargo offline check and optimized release pass; executable still 0.4.47. Windows untested; no general path-sensitive borrow checker claimed.

## Conditional local reference binding join — verified 2026-12-03

A narrow production path in `src/ir.rs` handles conditionals selecting between
named compatible scalar references, retaining each source loan and both scalar
origins. Added positive/negative native x86-64 and rustc regression coverage.
`cargo check --locked --offline` and optimized release build passed; all nine
suites passed 182/182 (individual differential reruns after a combined timeout).
This is not general Rust NLL inference. See `verification/conditional-bindings/`.

## 2026-12-03 — Conditional direct-borrow local bindings (verified development increment)

- Local bindings can select between direct scalar borrows (`if flag { &left } else { &right }`) or mix named scalar references with direct borrows. Lowering selects addresses at runtime and records both possible storage origins for conservative access checks.
- Mixed pointee types, mutability mismatch, non-boolean conditions and mutable reference-binding declarations are rejected. Heap/nested projected direct borrows are not covered by this increment.
- `cargo check --locked --offline`, `cargo build --locked --offline --release`, and the targeted native x86-64/rustc comparison passed. Regression suites: library 46, casts 2, CLI 16, compound 2, differential 7 (run individually following combined-command timeout), graph 2, inference 84, IR 2, native 22: **183/183 passed**.
- Package version remains 0.4.47; no Windows native behavioral verification is claimed.

## 2026-12-03 — Conditional boxed nested-field borrow joins (verified increment)

`src/ir.rs` now permits a conditional local scalar reference to select a direct borrow of a nested field in either boxed `#[repr(C)]` record. Each arm carries its physical byte address, referent type, allocation origin, mutability, and field offset into the conditional alias set. A selected reference and a synthetic alternative loan retain both possible field/origin pairs for conservative conflict checks, and named-reference arms retain their existing parent-loan edges. This remains a restricted reference-join implementation, not general path-sensitive/NLL analysis.

`tests/inference.rs::conditional_boxed_nested_field_borrow_x86` exercises both branches, optimized and unoptimized native x86-64, rustc differential behavior, neighboring-field preservation after a mutable `u16` write, and four negative type/mutability/conflicting-alias cases. Offline Cargo check and optimized release compilation passed. Regression suites: library 46, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 85 (six serial chunks), IR 2, native 22 = **184/184 passed**. Package version remains 0.4.47; no Windows execution claimed. Logs: `verification/conditional-boxed-field-join/`.

## Nested conditional named aggregate-field origin union (verified 2026-12-03)
- `src/ir.rs`: recursively carries alternate heap-field origins when a named conditional reference is reselected in an outer conditional; retains field-specific width/offset metadata for borrow conflict tracking.
- `tests/inference.rs`: three positive native x86-64 branch choices (each optimized/unoptimized and compared against rustc) plus four negative type/mutability/alias conflicts.
- Verification: Cargo check passed; nine regression suites 185/185 passed; release build passed; executable `blitz 0.4.47`; logs in `verification/nested-alias-union/`.
- Limitations: conservative lexical/statement loan handling rather than full NLL; no Windows native execution; no release version update.

## 2026-12-03 — Conditional-arm last-use loan expiration (verified increment)
- `src/ir.rs`: statement lowering now propagates enclosing-scope continuation uses into nested conditional arms. An outer reference is held live through a branch only when its enclosing continuation or remaining statements may use it; loans are otherwise expired after the arm's final use. Loops continue to hold outside references conservatively across iterations.
- `tests/inference.rs::conditional_outer_loans_expire_after_last_branch_use_x86`: positive conditional/nested conditional cases executed in optimized and unoptimized Linux x86-64, with rustc comparisons; negative cases retain conflicting loans when later uses require them.
- Verification: `cargo check --locked --offline`, all nine regression suites (186/186), optimized release build and version (`blitz 0.4.47`) passed. Logs: `verification/branch-loan-20261203/`.
- Limitations: statement-scoped approximation, not complete non-lexical region analysis. Windows native execution remains unverified. Version unchanged.

## 2026-12-03 — Nested conditional alias lifetime metadata (verified)
- `src/ir.rs`: deduplicate inherited projected alias origins at conditional joins; expire synthetic heap field metadata when associated phantom reference loans expire.
- `tests/inference.rs`: new positive x86-64 optimized/unoptimized and rustc differential cases; negative overlapping mutable alias cases.
- Verification: Cargo check; library 46, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 88, IR 2, native 22; total 187/187 passed; optimized release build and version `blitz 0.4.47` passed.
- Scope: metadata retention and expiration for currently supported conditional scalar projected aliases; no claim of general NLL or Windows execution.

## 2026-12-03 — Width-aware overlapping projected loan checks (verified)
- `src/ir.rs`: heap field access now compares the actual byte intervals of projected loans (`scalar_byte_layout`) rather than only their starting offsets. Checked arithmetic rejects overflowing ranges; whole-object loans continue to conflict conservatively. Independent fields with disjoint ranges remain borrowable.
- `tests/inference.rs::byte_ranged_projected_field_loans_x86`: native Linux x86-64 debug/release execution and rustc reference agree for independent `u16` and `u32` mutable field loans; overlapping second loans are rejected.
- Offline Cargo check, all nine regression suites (188/188, inference executed as 89 individually bounded tests), release build and executable version `blitz 0.4.47` passed. Logs in `verification/byte-ranged-alias/`. No release version promotion.
- Scope: conservative byte-range checks on supported boxed-record field loans, not general place-projection overlap or complete non-lexical lifetime analysis. Windows unverified; ARM64 maintenance-only.

## 2026-12-03 — Conditional projected range verification (verified)
- `src/ir.rs`: common checked half-open byte-range overlap validation for projected boxed-field loans.
- Tests: one library boundary/overflow test and one end-to-end conditional nested-field alias test covering both native Linux x86-64 optimization modes, rustc comparisons, disjoint guard borrows and rejection of overlapping candidate-origin borrows.
- Verification: offline Cargo check; library 47, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 90, IR 2, native 22 = 190/190; optimized release version `blitz 0.4.47`. Evidence: `verification/byte-range-conditional/`.
- Scope: no general NLL/path-sensitive ownership solver or Windows native execution; version unchanged.

## Verified conditional projected-origin deduplication — 2026-12-03

`src/ir.rs` filters repeated inherited conditional alias origins against both primary arms before emitting phantom loans. Cross-function references and field offsets still use the existing conservative lifetime checks. New targeted inference regression passes both native x86-64 optimization modes and rustc for two choices, plus negative overlap cases. Offline cargo check, release build, and nine regression suites passed: library 47, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 91, IR 2, native 22: **191/191**. Logs: `verification_logs/conditional-origin-dedup/`. Version deliberately remains 0.4.47; this is a verified development increment, not release promotion. Windows native execution unverified.

### 2026-12-03 — Synthetic conditional region loan expiration
Implemented owner-sensitive expiration of `$region$` reference entries in `src/ir.rs`, alongside their heap-field loan metadata. Added targeted Linux x86-64 / rustc positive and negative inference regression. Offline check, 192/192 nine-suite regression tests, and optimized release build passed. No version promotion; continued development at 0.4.47. Evidence: `verification/region-expiry/`.

### Verified conditional scalar reborrow joins — 2026-12-03
`src/ir.rs` preserves parent and projected-reference provenance for conditional `&mut *reference` (and shared) arms. Added one integration test with two Linux x86-64 optimization modes and rustc differential executions, plus a conflicting borrow rejection. `cargo check --locked --offline` and release build passed. Nine regression suites total **193/193** (47 + 2 + 16 + 2 + 7 + 2 + 93 + 2 + 22); evidence `verification_logs/conditional_reborrow/`. Compiler version unchanged at 0.4.47; Windows native unverified.

## 2026-12-03 — Terminal-branch lifetime precision
Verified: branch-sensitive continuation liveness for syntactically terminating conditional arms. Actual lowering in `src/ir.rs` is exercised by a new Linux x86-64 behavioral/differential test, including a negative continuing-path case. Cargo check, optimized release, and 194/194 regression tests pass. Version remains 0.4.47, with no release promotion. Full NLL/region inference and Windows native runtime remain outstanding.

## 2026-12-03 — Conditional aggregate declaration liveness (verified development)
Corrected `loan_stmt` to count only initializer uses of new `let`/`let mut` bindings, not the declaration target as a preexisting borrowed reference. Nested branch aggregate test covers three paths and rustc comparisons; library test checks liveness collection. Offline cargo check, optimized release (`blitz 0.4.47`), and 196/196 regression tests passed. Evidence: `verification/2026-12-03-branch-aggregate/`. No release promotion; full NLL and Windows native behavior remain unverified.

## 2026-12-03 — Synthetic projected reborrow expiration (verified development increment)

Commit following cc7244b: the lowerer now resolves both `$aggregate$owner$...` and `$region$owner$...` synthetic loan owners for liveness propagation and reborrow-map retention. Previously synthetic aggregate reborrow keys were retained solely because of their `$` prefix, even after their source binding died; this could preserve stale alias relationships across conditional blocks. Production change in `src/ir.rs` with an ownership unit test. Existing nested conditional projected-borrow integration test also passed. Offline Rust 1.85.1 toolchain installed locally from supplied component archives. Nine test suites passed individually: library 49, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 95, IR 2, native 22 = 197/197. Optimized release build passed, executable reports `blitz 0.4.47`. No new version promotion; no native Windows testing.

## 2026-12-03 — Reachability-aware conditional loan effects (verified development increment)

`src/ir.rs` now computes branch loan effects as reachable binding reads plus a continuation-reachability flag. Conditional lowering derives each branch's inherited continuation liveness from those effects; nested terminating conditionals no longer transmit unrelated continuation loans, while any arm that can fall through retains the downstream loans. The collection of outer statement uses now excludes syntactically unreachable statements after unconditional termination within a nested arm. This remains conservative branch analysis, not complete Rust NLL.

Tests: new `ir::branch_loan_effect_tests::nested_termination_keeps_only_reachable_branch_origins` and `tests/inference.rs::branch_effects_nested_aggregate_continuation_x86`. The integration test covers three paths, native unoptimized/optimized Linux x86-64, rustc comparisons, and rejection of mutation with a live projected borrow. Offline Cargo check passed; library 50/50, casts 2/2, CLI 16/16, compound 2/2, differential 7/7, graph 2/2, inference 96/96 (95 individually in 5 batches and new test separately), IR 2/2, native 22/22: 199/199 tests. Release build passed; executable remains `blitz 0.4.47`. Logs in `verification/branch-effects-20261203`.

## 2026-12-03 — Loop-backedge projected-reference loan liveness
From `339018f`, `src/ir.rs` no longer treats *every* reference in a loop as live across all its nested branches. Each loop passes a conservative backedge set consisting of references visible at loop entry and read in its condition/body, together with continuation requirements. References first declared inside the body remain governed by ordinary intra-iteration last-use analysis, so a nested conditional may mutate a boxed `#[repr(C)]` field after its last local shared-borrow use. Loop-header loans used on later iterations remain protected. Added `loop_local_projected_borrow_expires_before_next_iteration_x86` with optimized/unoptimized Linux x86-64 and rustc execution plus scalar and nested projected-field invalid lifetime cases. Offline Cargo check, nine regression suites (200/200: library 50, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 97, IR 2, native 22), and optimized release build passed. Version remains 0.4.47. Evidence: `verification/loop-backedge-20261203/`. This is a restricted loop-liveness refinement, not a complete NLL fixed-point or Windows verification.

### 2026-12-03 loop terminal-edge liveness — verified
`src/ir.rs` now merges reachable reference uses by loop control-flow edge and ignores unreachable post-terminal uses. Outside-loop borrows read on a break branch stay protected (confirmed against rustc E0506). Added one unit and one native/rustc integration test; full offline check, 202/202 regression tests, and optimized release pass. Source version remains 0.4.47. See `verification/loop-edges-20261203/`.

### 2026-12-03 — Loop loan edge states (verified development)
`src/ir.rs`: `LoopLoanEdges` separates fallthrough, continue and exit reads, and the actual loop lowering uses an intentionally conservative union to retain outer borrow protections. Added an edge-isolation unit test. Offline Cargo check and optimized release passed; full regression 203/203 (library 52, inference 98); executable `blitz 0.4.47`. Evidence: `verification/loop-edge-state/`. No package-version change or native Windows verification.

### 2026-12-03: loop-edge binding identity (verified incremental development)
- Production `src/ir.rs`: per-path lexical shadow sets for loop-edge read collection; initializer reads old bindings; state merges respect declaration visibility.
- Tests: two new library cases for header shadow and branch-local shadow, one new Linux x86-64 native optimized/unoptimized + rustc comparison with a negative outer-loan conflict case.
- `cargo check --locked --offline`, nine regression suites (206/206), `cargo build --locked --offline --release`, version `blitz 0.4.47`: all passed. Logs under `verification/loop-shadow-paths/`.
- Limitation: frontend owned/reference shadowing remains unsupported; liveness improvement is not a full fixed-point lifetime or region solver.

## 2026-12-03 — Loop-carried conditional reference origins (verified development increment)
`src/ir.rs` now tracks loop-local alias origin sets on reachable fallthrough,
continue, and exit paths. A conditional alias retains origins from both arms;
assigning a loop-local alias conservatively retains possible earlier origins.
Branch-local declarations do not escape the join. The production loop-header
loan calculation now closes reborrow-parent relationships to a finite fixed
point before limiting the result to header-visible references. This avoids
losing an inherited origin through several named/synthetic reborrow edges.
Three unit tests and an x86-64 native/rustc integration test cover chains,
branch joins, reassignment, termination and invalid live-borrow mutation.
Offline `cargo check --locked --offline`, nine serial regression suites
(210/210: library 57, casts 2, CLI 16, compound 2, differential 7,
graph 2, inference 100, IR 2, native 22), optimized release build and
`blitz --version` (0.4.47) passed. Logs in `verification/loop-origin-joins/`.
This is a conservative, finite origin closure rather than a general CFG
fixed-point solver for mutable reference values or complete Rust NLL.

### 2026-12-03 — Verified loop-edge assignment transfer increment
Loop-edge analysis records conservative predecessor-origin unions for header-visible reference assignments and carries them through conditional joins without leaking branch-local declarations. This is integrated into the production loop-edge liveness analysis. A unit test covers both predecessors, and an x86-64/rustc boundary test documents unsupported mutable reference bindings. All nine regression suites passed (212/212), offline Cargo check and optimized release passed. Runtime mutable reference reassignment and general fixed-point CFG regions remain unimplemented.

### Verified increment: straight-line mutable scalar reference bindings (2026-12-03)
Production IR lowering accepts `let mut` scalar references and subsequent matching, straight-line reference assignments, preserving conservative origin metadata and stable pointer storage. This does not yet support reassignments inside conditional or loop blocks; those require path-sensitive region-value joins. Targeted x86-64/rustc and negative tests passed; all nine test suites 213/213, offline Cargo check and optimized release passed; executable 0.4.47. Evidence: `verification/mutable-reference-rebinding/`.

## Conditional mutable reference binding joins — development checkpoint
Starting at `d22aa90`, `src/ir.rs` now lowers straight-line mutable scalar-reference binding reassignments inside non-loop `if` arms, records each arm's resulting reference origins, and joins reachable provenance under synthetic loans owned by the outer reference binding. Runtime pointer writes retain the existing stable reference slot; terminal arms do not contribute origins to the join. Differing projected offsets lose range-specific precision rather than taking an arbitrary branch's offset. Assignments in loops remain rejected until backedge reference-value transfer and region convergence are implemented. This is a scoped improvement, not full Rust NLL or broad mutable aggregate-reference reassignment. Regression `conditional_mutable_reference_binding_joins_x86` checks both arms in optimized/unoptimized Linux x86-64 against rustc and rejects conflicting mutation after a join; the prior negative fixture now exercises unsupported loop reassignment. Keep v0.4.47 until release criteria are met. See `verification_logs/conditional_rebinding/` for actual suite outputs.

## 2026-12-03 — loop mutable-reference value joins (`loop_rebinding`)

Production `src/ir.rs` now lowers loop-local and conditional-loop scalar mutable reference reassignments. At a while-loop join it retains both the incoming/preheader reference origins and the body-exit origins under owner-scoped synthetic loans, preserving stable runtime pointer slots, parent reborrows, and only a universally shared projected-field offset. The conservative join accommodates zero iterations and repeated backedges; this is not a full path-sensitive fixed-point solver. Additional native x86-64 optimized/unoptimized rustc comparisons cover straight-line and conditional loop transfers, including the existing prior frontend-boundary fixture now converted to a positive test. An invalid mutation conflicting with the possible preheader origin is rejected. The full nine-suite regression passes 217/217; optimized build and executable version `blitz 0.4.47` pass. Logs: `verification_logs/loop_rebinding/`.

Remaining work: fine-grained edge-specific reachability for `break`/`continue` and complete NLL alias expiration; projected aggregate reference rebinding and Windows native execution remain unverified. Retain release metadata at 0.4.47 until its broader release criteria pass.

### Terminal loop-edge reference provenance (2026-12-03)
Implemented explicit reference-state capture on reachable `break` and `continue`
transfers in production lowering, preserving candidate origins when scopes
restore after an early exit. Joined with the preheader and reachable fallthrough
without inventing a fallthrough from a wholly terminal body. New x86-64/rustc
positive and negative integration coverage; nine suites 216/216, offline check
and optimized release pass. See `verification_logs/loop_terminal_reference_edges/`.
Compiler version remains 0.4.47; generic NLL fixed-point analysis incomplete.

## Verified loop synthetic-parent provenance increment (2026-12-03)
Production: `src/ir.rs` loop predecessor origin gathering retains parent region metadata for synthetic aggregate alternatives and deduplicates identical origin triples. Safety: incompatible type/mutability is rejected. Regression: 59 library, 2 casts, 16 CLI, 2 compound, 7 differential, 2 graph, 105 inference, 2 IR, 22 native = 217 passing. Offline Cargo check and optimized release passed, binary version 0.4.47. Logs: `verification_logs/loop_synthetic_parent/`. Not a v0.4.48 release promotion.

### Loop-header versus loop-exit reference origins (2026-12-03)
Production `src/ir.rs` separates incoming/fallthrough/continue provenance (header) from break-only provenance (post-loop exit), while retaining all header origins at exit because the condition may become false. New unit test covers edge distinctions. Offline Cargo check, optimized release and all 218 regression tests passed; see `verification_logs/loop_edge_split/`. Package version remains 0.4.47; no general lifetime correctness claim.

### Named conditional source alternatives across loop reassignment (2026-12-03)
`src/ir.rs` now carries the corresponding `$region$` reborrow parent when a mutable reference binding inherits `$aggregate$` alternatives from a named source. It also preserves the previous binding's reborrow parent when saving the old origin before reassignment, and rejects type/mutability mismatches in forwarded alternatives. This closes a parent-provenance bookkeeping gap feeding the loop-header/exit join, not a complete control-flow fixed-point solver. `tests/inference.rs::loop_reassignment_preserves_conditional_source_origins_x86` checks zero/two/three-iteration conditional-source transfers on optimized/unoptimized native Linux x86-64 against rustc, plus a negative live-loan conflict rejected by both compilers. Offline Cargo check, release build, version and nine suites (219/219; inference tested in six bounded batches) passed. Evidence: `verification/loop-reassignment-parent/`. Version stays 0.4.47.

### Loop predecessor reference-slot invariant (2026-12-03)
Verified production `src/ir.rs` changes ensure loop predecessor reference alternatives use the stable runtime pointer storage slot; conflicting slot/type/mutability is rejected. Synthetic projected alternatives retain their recorded byte offsets. New library regression coverage passes; nine suites total 220/220 pass, offline Cargo check and release build pass. Compiler remains `0.4.47`; full NLL/convergence is not complete. Verification: `verification/loop-slot-join/`.

### 2026-12-03 — missing loop-edge binding guard (unverified)
Production `src/ir.rs` now rejects a reachable loop predecessor that lacks an expected header-visible mutable reference binding rather than dropping that predecessor's loan origins. A unit regression covers preheader, fallthrough, continue and break states. `git diff --check` passed. The attempt to run `cargo test --locked --offline --lib loop_join_rejects_missing_carried_binding_on_each_reachable_edge` failed with `cargo: command not found` (exit 127). Full regressions and release compilation are pending; do not promote the compiler version or call this release verified.

## Latest verified incremental compiler work — loop projected offset and terminal snapshots

`src/ir.rs` now retains byte-range projection offsets when materializing synthetic loop-join alternatives, allowing nested joins to retain per-origin field-offset metadata. Repaired a previously unverified terminal loop-edge regression by preserving loop-carried bindings at `break`/`continue` branch snapshots. A new unit test validates repeated alternative transfer. Restored local Rust 1.85.1; offline Cargo check, 222/222 tests across nine suites, optimized build, and `blitz 0.4.47` passed. See `verification/loop-offset-transfer/summary.md`. General Rust NLL and Windows-native testing remain incomplete.

## Verified loop projected-offset consistency increment (2026-12-03)

Building on `e4360da`, `src/ir.rs::loop_predecessor_origins` now rejects contradictory byte-offset metadata when the synthetic `$aggregate$` alternative and corresponding `$region$` alias describe the same projected reference. Previously it silently preferred one entry, risking an incorrect borrow-range check. New unit test `loop_join_rejects_conflicting_projected_offsets` covers rejection, matching offsets, and region-only metadata. All nine regression suites passed 223/223 (library 64, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 106, IR 2, native 22). The inference suite was verified in six bounded batches. Offline check and optimized release build passed; executable remains `blitz 0.4.47`. Verification logs: `verification_logs/loop_offset_consistency/`. This is a safety validation increment, not a complete fixed-point borrow solver. Next: represent branch-sensitive loop reference transfers and expiration without losing projected-parent and byte-range provenance.

## Verified loop-predecessor canonical ordering (2026-12-03)
`src/ir.rs` orders projected synthetic predecessor origins deterministically by suffix before deduplication and loop joins. Primary binding remains first. New unit coverage verifies identical result across opposite insertion orders and preserves distinct projected byte offsets. Nine regression suites passed 224/224, offline Cargo check and optimized release build passed; executable remains 0.4.47. This does not implement general non-lexical lifetime inference or complete loop-value fixed-point propagation. See `verification_logs/loop_canonical/`.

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

## Projected ancestor-chain borrow validation (verified, 2026-12-03)

Production `src/ir.rs` now verifies transitive parent mutability for mutable predecessor references through nested synthetic region loans. Passed 233/233 regression tests and optimized release compilation; see `verification_logs/projected_ancestor_chain/`. This is a guard against unsafe provenance joins, not completion of metadata fixed-point convergence.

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
Reference creation site production correction implemented in src/ir.rs: direct stack reference declarations reuse lexical reserved slot, independent of temporary allocation order. Two new tests passed; all 283 current tests passed across nine suites. Offline check, release build, executable version and native/rustc valid/negative smoke passed. No claim of general replay-independent identity for dynamic borrow instances.

## Conditional-arm reference identity increment (2026-12-04)
Conditional Expr::If reference bindings now reserve their selection and each direct stack borrow arm independently of unrelated temporary allocations. Three new library regressions and one native/rustc differential regression passed. Full verification: 287/287 tests (89 lib, 145 inference, 22 native, 16 CLI, 7 differential, 2 each casts/compound/graph/IR); cargo check passed; optimized release completed in 14.02s, executable v0.4.47. See verification_logs/conditional_identity/.

## Projected aggregate reference identity checkpoint (2026-12-04)

Production `src/ir.rs` now reserves stable lexical pointer IDs per leaf for annotated record/array reference declarations, preventing unrelated temporaries from changing aggregate parent-pointer identities. Original targeted regression failed on (11,12) vs (15,16) and passed after correction. A second regression verifies six distinct stable pointer identities for two records and one array. Opt-in `BLITZ_PROVENANCE_DIAGNOSTICS` reports bounded loop replay identity/fact counts and new facts per pass without changing analysis. Offline check, optimized release and nine test suites passed (289/289); logs in `verification_logs/projected_reference_identity/`. Version is still 0.4.47. `ProvenanceFacts`, `JoinLoanIdentities`, and 128-pass guard remain. Unannotated/dynamic aggregate borrows are not yet covered by stable lexical leaf reservations; full finite-height convergence is unproven.

### Inferred aggregate borrow lexical IDs (2026-12-04)
Verified inferred record/array borrow leaf reservation, including branch shadowing and temporary-order identity stability. 291/291 regression tests passed; release version remains 0.4.47. See verification_logs/inferred_aggregate/RESULTS.md. General dynamic projected/call-site identities and full dataflow convergence remain open; 128-pass safeguard retained.

### Supported runtime-indexed reference projection identity (2026-12-04)
Implemented stable lexical selected-pointer IDs for existing runtime `r[i]` aggregate-reference reads (not for unsupported `&array[i]` scalar borrows). Baseline observed selected pointer IDs 22 vs 26 under unrelated temporaries; corrected repeated projections preserve site IDs, independent sites remain distinct. Optional diagnostics now distinguish current join-state facts, cumulative observed IDs/facts, unique SSA IDs and repeated SSA allocation events. Six native Linux x86-64 / rustc comparison variants passed; all nine suites passed (296/296); offline Cargo check and optimized release version 0.4.47 passed. See `verification_logs/dynamic_projection/RESULTS.md` for bounded batch evidence and measurements. `ProvenanceFacts`, `JoinLoanIdentities`, native array layout and 128-pass limit retained. Runtime-indexed borrow syntax, dynamic mutable aliases, call-site temporary loan identities and complete finite convergence remain outstanding.

### Runtime-indexed scalar reference creation (2026-12-04)
From 4685fab, the baseline `shared_runtime_indexed_scalar_borrow_matches_supported_reference_semantics` test failed on `borrow index must be constant`. Frontend now accepts a local variable index in direct safe array borrows. IR lowering evaluates the index once, constructs a native checked indexed load of element addresses, uses the reference declaration's stable lexical pointer slot, and reserves every candidate element storage origin without assuming disjointness. Shared and mutable valid cases, conditional index values, loops, scalar reborrows, conflict rejection, out-of-bounds traps, and local-to-static lifetime rejection are compared with rustc on Linux x86-64. The complete suite has 299 passing tests (99 lib, 147 inference, 22 native, 16 CLI, 7 differential, 2 each casts/compound/graph/IR); offline check and release version 0.4.47 passed. See `verification_logs/runtime_scalar_borrow/` for execution logs and per-pass provenance diagnostics. No change to ProvenanceFacts, JoinLoanIdentities, the native array layout or 128-pass guard.

### Stable scalar call-site temporary loan identities (2026-12-04)
From 3e4b482, a test-first regression showed that a direct `take(&x)` call borrowed pointer changed from 4 to 8 under unrelated temporaries. Source-level call arguments now reserve separate lexical pointer and temporary-loan identities, including nested/loop/conditional and tail expressions, while multi-leaf aggregate calls retain distinct ABI leaf IDs. All nine suites passed 303/303 (102 lib, 148 inference, 22 native, 16 CLI, 7 differential, 2 each casts/compound/graph/IR). A timed-out inference command had 136 completed tests; all 12 remaining passed independently. Offline check, optimized release and version `blitz 0.4.47` passed. Diagnostics and rustc/x86-64 differential evidence: `verification_logs/call_temporary/`. The 128-pass safeguard and prior identity/provenance mechanisms remain intact.

### 2026-12-04 — multi-leaf aggregate call lexical identities
Verified source increment from `f3f73d6`: reserve each directly borrowed record/array call-argument ABI leaf identity at the lexical call site rather than allocating during expression lowering. The original production regression showed pointer IDs `(11,12)` vs `(15,16)` for identical semantic leaves; corrected tests pass, along with distinct multi-site leaf identity and Linux x86-64/rustc tests of returned projection lifetime protection and overlapping mutable-call rejection. Nested aggregate-call loops also execute correctly. All 307 tests passed (104 lib, 150 inference, 22 native, 16 CLI, 7 differential, 2 casts, 2 compound, 2 graph, 2 IR), plus offline check and optimized release build; version stays 0.4.47. Diagnostics include nonzero parent-loan relationships, canonical facts, new facts per pass, cumulative SSA identities and physical allocation events. Full audit and exact logs in `verification_logs/aggregate_call_leaves/IDENTITY_AUDIT.md`. Remaining limitations: dynamic boxed aggregate leaf call paths and parent fact universe are not proven bounded; 128-pass limit remains; Windows/physical ARM64 not verified. AGENTS.md unchanged.

## Verified boxed aggregate call-leaf identity continuation (2026-12-04)

From d058335, boxed direct whole-aggregate function argument leaves use pre-reserved lexical call-site pointer identities rather than heap-offset computation SSA IDs. This preserves separate leaf pointer IDs, original storage origins and conservative heap lifetime reservations, including returned-projection signature loans. Baseline ID drift [14,16] vs [18,20] corrected. New optimized/unoptimized Linux x86-64 + rustc positive and negative regressions passed. All 310/310 tests passed in bounded batches; offline check and release build passed, executable remains blitz 0.4.47. Logs and concrete identity audit: verification_logs/boxed_aggregate_call/. Full finite-domain proof incomplete; keep 128-pass safeguard, no Windows runtime verification. Next prioritize boxed/nested synthesized temporary paths and a complete bounded parent-loan abstract universe before convergence replacement.

## 2026-12-04 — Reference reassignment stable identity verification

Production `src/ir.rs`: lexically reserve `(address, transfer-site)` IDs for `Stmt::Assign`, including inside nested `if`/`while` bodies. Use reserved addresses for direct local reborrows and stable interned complete loan facts for previous/source synthetic alternatives. `tests/inference.rs`: loop-reassignment positive/native/rustc and overlapping mutable negative test. Unit baseline failed `[3,7] != [3,11]` before patch, passes afterward. Offline check passed. Full suites: library 106, inference 153 (six batches), native 22, cli 16, differential 7, casts 2, compound 2, graph 2, ir 2 = 312/312. Release compilation 15.49 s; executable `blitz 0.4.47`. Existing array layout and runtime-index checks preserved.

### Parent-heavy replay diagnostic (same production commit)

`BLITZ_PROVENANCE_DIAGNOSTICS=1 cargo test --locked --offline --test inference loop_distinct_signature_parents_x86 -- --nocapture` passed. Three equivalent compilations showed two passes apiece, current storage=5, current references=3, parent relationships=14, join identities=5, complete facts=7; new facts 4 then 0. Cumulative unique SSA identities remained 12 while SSA allocation events rose from 12 to 20. This is evidence for that regression only and does not prove a global finite universe.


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
Verified break-edge Box ownership propagation: distinct break vs continue owner edges, runtime flag guarded cleanup, invalid post-loop reads rejected. 336/336 tests (119 lib, 164 inference, 22 native, 16 CLI, 7 differential, 8 remaining); release 0.4.47 passed.


### 2026-12-15 — Generalized loop-backedge Box ownership

From sanitized main `f7713ed`, normal and continue predecessors now feed the finite owner-header join, replay observes the joined state, and false-condition/break edges feed the exit. Conditional joins retain predecessor uncertainty; exact lexical owner slots and runtime initialized flags remain mandatory. All 338 distinct tests passed (336 recovered historical identities plus two new tests). Valid programs matched rustc in 27 program/iteration combinations, on both optimization modes and ARM64 VM/ELF; seven invalid programs were rejected by both compilers. Native ptrace verified 186 allocations/frees across 54 runs. Offline check and release build passed; version 0.4.47. See `verification_logs/loop_backedges/RESULTS.md`.
## 2026-12-15 — Verified loop function-call Box ownership

Verified the next ownership increment: an outer `Box` can be moved into an
ownership-taking function call from inside a loop and then safely reinitialized
before the normal loop backedge, `continue`, or `break`. Caller ownership state
is propagated through the call and callee destruction, while post-consumption
uses remain rejected. Focused normal/control-edge, repeated-iteration, and
negative use-after-consume regressions pass; offline Cargo checking passes.

Remaining limitations are generalized interprocedural ownership summaries,
paths that leave an outer owner consumed, dynamic heap ownership, arbitrary
conditional-expression transfers, and Windows runtime verification. The finite
ownership-state join and 128-pass safeguard remain in force; this does not
establish complete Rust ownership or NLL analysis.

## Next bounded milestone — conditional consuming calls across loop edges

The next scoped increment is a simple conditional around an ownership-taking
call inside a loop. It must join caller ownership across normal, `continue`,
`break`, and zero-iteration edges, and must model callee destruction in the
caller state. Any reachable edge that leaves the outer `Box` possibly consumed
without reinitialization remains rejected.

Acceptance requires positive debug/optimized Linux x86-64 and rustc-differential
coverage for one-arm, both-arm, restored, `continue`, `break`, and
zero/one/multiple-iteration cases; negative coverage for use-after-consume,
missing restoration, slot disagreement, and mismatched callee ownership; and
focused tests, offline checking, and native allocation/free accounting.

This milestone does not claim generalized interprocedural summaries, dynamic
heap identity, complete Rust NLL analysis, Windows runtime support, or arbitrary
nested conditional transfers. Preserve the finite ownership-state join and
128-pass safeguard; unsupported nested joins remain conservatively rejected.

## 2026-12-15 — Nested conditional ownership joins

The bounded nested-join increment accepts a concrete live `Box` when nested
branches reinitialize it with matching type and mutability; branch-local
identity is canonicalized through the lexical owner slot. This composes with
the verified loop backedge and function-call transfer for normal exit,
`continue`, `break`, and zero-iteration behavior. Focused ownership coverage,
offline checking, and negative missing-restoration/use-after-consume checks are
verified.

Unrestored consuming arms, caller/callee slot or ownership-summary mismatch,
dynamic heap ownership, arbitrary conditional-expression transfers, complete
interprocedural/NLL analysis, and Windows runtime behavior remain unsupported
or unverified. No release promotion is claimed.

Next acceptance gate: conditional consuming calls over mixed loop edges, with
debug/optimized and rustc-differential positives, deterministic negatives for
possible consumption and mismatches, offline checking, and native exactly-once
allocation/free accounting.

## 2026-12-15 — Verified ownership boundary and next provenance convergence

The verified ownership surface now covers lexical `Box` identity and
type/mutability validation, conditional and loop ownership joins,
caller-to-callee consuming calls, guarded cleanup, and restoration across
normal, `continue`, `break`, repeated-iteration, and zero-iteration paths.
Nested branch-local identities are canonicalized only to a matching lexical
owner slot; identities belonging to another owner are rejected. Existing
negative use-after-consume, missing-restoration, and ownership mismatch
diagnostics remain part of the acceptance boundary.

Unsupported nested cleanup boundary: a conditional consuming call with
different nested branch states that reaches cleanup, `break`, `continue`, or
loop exit while an outer owner is only possibly restored. The implementation
must reject this rather than guess a destruction summary. In particular, it
does not yet prove exactly-once cleanup for mixed nested call/control-flow
edges or general dynamic heap instances. No source or test change should
relax this boundary without allocation/free evidence and caller/callee state
agreement.

Precise next milestone — finite provenance convergence: preallocate a
function/loop semantic universe containing every allowed origin, parent-loan
edge, projected byte offset, and program-point identity before replay;
canonicalize facts against that universe and fail closed on an out-of-domain
fact. Prove each transfer inflationary over the finite lattice, then drive
replay to the first unchanged fixed point instead of treating 128 passes as
the termination criterion (retain 128 as a defensive assertion). Add nested
loop backedge and exit regressions with repeated conditional reborrows and
projected parent offsets, verify origin/parent/offset correlation is stable,
and run optimized/unoptimized rustc-differential plus existing cleanup tests.
## Next finite-provenance acceptance gate — measurable replay convergence

Status: planned; the 128-pass safeguard remains the defensive failure limit.
The gate must establish a finite semantic universe before replay for every
function and nested loop. Let `U` be the number of preallocated canonical
origins, parent-loan edges, projected offsets, and program-point identities.

The gate is complete only if:

1. No replay pass increases `U`; each requested identity is canonicalized to
   `U` or rejected fail-closed.
2. Each loop component reaches its first unchanged fixed point within `U + 1`
   passes and before pass 128. Traces record `U`, pass number, identity count,
   new identities, and fact-set growth; the fixed-point pass shows zero growth.
3. A nested-loop corpus contains an outer and inner loop, conditional
   reborrows, projected parent offsets, normal exit, `continue`, `break`, and
   an outer backedge. Debug/optimized lowering and predecessor order produce
   the same semantic identity set and correlations.
4. Each origin/parent/offset tuple is validated, proving joins do not flatten
   or cross-associate provenance alternatives.
5. Out-of-domain facts, non-monotone transfers, post-fixed-point growth, and
   pass-128 exhaustion reject deterministically with loop/program-point and
   count diagnostics. No executable output or partial cleanup is emitted.
6. Existing ownership and cleanup regressions remain passing; this gate does
   not relax conditional consuming-call or dynamic-heap rejection boundaries.

Required evidence: offline check, focused nested-loop tests, optimized and
unoptimized rustc differential runs, `git diff --check`, and replay logs with
`U`, per-pass growth, fixed-point confirmation, and failure reason. This is
not release or Windows acceptance by itself.

### Staged gate execution contract

1. Precompute immutable canonical tables for origins `O`, parent-loan edges
   `P`, projected ranges `X`, and program points `Q`; record exact `U` and
   reject replay-time identity allocation.
2. Route every provenance construction through canonical lookup. Unknown
   identities, invalid owner/parent relations, contradictory offsets, and
   malformed tuples fail closed before fact-state mutation.
3. Assert subset ordering, idempotence, commutativity, associativity,
   inflationarity, monotonicity, and preservation of tuple correlation.
4. Replace pass-count success with first unchanged fixed-point detection per
   loop component; require `passes <= |U| + 1`, retaining 128 only as a
   defensive error path.
5. Validate nested-loop/backedge/exit fixtures in debug and optimized modes,
   including predecessor-order permutations and rustc differential behavior.

Failures identify function, loop/program point, pass, `U`, identity/fact
counts, and the offending fact; lowering aborts before executable emission and
emits no partial cleanup metadata. A post-fixed-point fact, non-monotone
transfer, or pass-limit hit is rejection, not recovery.

### Monotonic identity invariant and replacement criteria

Let `I_n` be the canonical semantic identity set after replay pass `n`. Enforce
`I_n ⊆ I_(n+1)`; identity allocation is append-only, and a converged loop
component must remain unchanged thereafter. Every identity must canonicalize
into the fixed finite universe `U`, preserving each origin/parent-loan/projected
offset correlation. Replay must not delete, rename, or cross-associate facts.

The 128-pass safeguard may be replaced only when `U` is complete before replay,
all transfers are monotone and inflationary, joins are idempotent, and each
loop reaches its first unchanged fixed point within `|U| + 1` passes. The
confirming and next observations must have identical identities and facts with
zero growth. Nested-loop backedge/exit tests must cover conditional reborrows,
projected offsets, normal exit, `continue`, `break`, zero iterations, repeated
backedges, and predecessor-order permutations in debug, optimized, and
rustc-differential runs. Out-of-domain facts, non-monotone transfer,
post-fixed-point growth, or bound exhaustion must fail closed before executable
or partial cleanup emission, with `U`, pass, growth, and offending tuple logged.

### Implemented replay observability (diagnostics only)

The current implementation exposes opt-in `BLITZ_PROVENANCE_DIAGNOSTICS`
telemetry for replay passes, join-identity maxima, cumulative fact counts,
limit hits, and identity monotonicity/convergence observations. Nested-loop
regressions verify that diagnostics do not alter lowering and that repeated
lowerings remain stable. This does not establish a preallocated finite `U`,
replace the 128-pass fail-closed guard, or justify release promotion; those
acceptance criteria remain outstanding.

## Review checkpoint — next concrete milestone

Implement the finite provenance universe `U` and fixed-point replay gate. The
current implementation has only opt-in telemetry and repeated-lowering
stability observations; it does not yet preallocate or reject out-of-domain
identities. Completion requires canonical origin/parent/offset/program-point
facts, first-unchanged fixed-point stopping, and nested-loop evidence of
convergence before the defensive 128-pass limit. Existing ownership rejection
boundaries remain unchanged until this evidence exists.

## Documentation review checkpoint

Current implementation evidence is consistent: `src/ir.rs` captures replay
passes, join-identity maxima, monotonicity observations, and convergence
observations behind `BLITZ_PROVENANCE_DIAGNOSTICS`; nested-loop tests verify
deterministic repeated lowering. The remaining gap is substantive: there is
no pre-replay finite `U`, no out-of-domain identity rejection, and no enforced
`|U| + 1` bound. Update this status only after those mechanisms and their
nested-loop, debug/optimized, and rustc-differential evidence exist. The
defensive 128-pass path and conservative ownership/cleanup boundaries remain.
## Current next milestone — finite provenance convergence (status clarification)

The current implementation has opt-in replay telemetry for pass counts, join
identity growth, convergence, and the retained 128-pass failure guard; nested-
loop identity and projected-loan regressions exercise that telemetry. This
evidence does not yet prove a finite preallocated provenance universe or the
required `|U| + 1` convergence bound. The next implementation milestone is to
enumerate and canonicalize all origin, parent-loan, projected-offset, and
program-point identities before replay, reject out-of-domain facts, and verify
fixed-point convergence without changing the existing ownership boundary.

## Current validation state — finite provenance remains outstanding

The current implementation has diagnostic-only replay measurements for pass
counts, identity growth, convergence observations, and limit hits. Focused
nested-loop tests cover replay telemetry, stable operation identities, and
projected-loan/ownership regressions; offline Cargo checking and `git diff
--check` are passing for the current working tree. This does not establish a
finite preallocated provenance universe or the required `|U| + 1` bound. The
next milestone is to enumerate canonical origins, parent-loan edges, projected
offsets, and program points before replay, reject out-of-domain facts, and add
traces proving fixed-point convergence while preserving the 128-pass guard.
### Evidence boundary for the next milestone

The source currently records replay pass counts, identity growth, convergence
observations, and limit hits only when `BLITZ_PROVENANCE_DIAGNOSTICS` is set;
the tests cover nested-loop stability and projected-loan joins. A finite
preallocated `U`, out-of-domain rejection, and the `|U| + 1` bound are not yet
implemented. The current validation state is offline Cargo checking, focused
provenance/ownership regressions, and `git diff --check`; no finite-universe
acceptance claim should be made until replay traces and nested-loop
debug/optimized rustc comparisons demonstrate that gate.

### Latest validation boundary

Focused nested-loop/provenance and projected-loan ownership regressions pass,
along with `cargo check --locked --offline` and `git diff --check`. The current
evidence remains diagnostic-only: no complete finite `U`, out-of-domain
rejection, or enforced `|U| + 1` convergence bound exists yet. Preserve the
defensive 128-pass guard until those mechanisms and their acceptance traces are
implemented and validated.

### GitHub upload readiness — evidence-based status

The configured GitHub remote is present, but no upload is claimed for this
checkpoint. Current evidence is limited to offline Cargo checking, focused
provenance/ownership regressions, replay stability/telemetry coverage, and
`git diff --check`. These checks show diagnostic and ownership stability only;
they do not establish the finite-provenance milestone.

Remaining blockers before upload are substantive: freeze a complete finite
provenance universe `U`, reject out-of-domain or contradictory facts before
state mutation, prove correlated monotone transfers and joins, and enforce
first-fixed-point convergence within `|U| + 1` while retaining 128 only as a
defensive failure path. Then rerun focused/full optimized and unoptimized
rustc-differential evidence, review the diff, create a milestone commit, and
push that verified commit to GitHub. Do not claim release readiness or a push
before those artifacts exist.

### Current blocker-resolution phase

The branch is not upload-ready. The latest review found three validation
blockers: an invalid use-after-move is accepted by
`loop_entry_box_conditional_replacement_x86`; one nested-loop regression has a
stale expected value (`62`, matching rustc, rather than `63`); and the loop
loan-edge ownership test loses the expected `Moved` alternative. Resolve the
implementation regressions and correct the stale expectation only with an
independent rustc-backed explanation. Preserve fail-closed behavior and do not
paper over failures by weakening assertions.

### Exact validation gate required before GitHub upload

After blocker resolution, require zero failures from `cargo check --locked
--offline`, the complete library and all integration suites (`casts`, `cli`,
`compound`, `differential`, `graph`, `inference`, `ir`, and `native`), and
`cargo build --release --locked --offline`. Verify the release binary version,
rerun optimized and unoptimized rustc differential cases for each affected
regression, run `git diff --check`, record verification artifacts, and review
the final diff. Only then create and push the milestone commit to GitHub
`origin`; until every item passes, no upload or release-readiness claim is
allowed.
### Finite-universe phase — acceptance criteria

The next phase is a pre-replay finite provenance universe `U`. For each loop,
the compiler must canonically enumerate allowed origin, parent-loan,
projected-offset, and program-point identities, freeze that domain before
replay, preserve component correlations, and reject out-of-domain or
contradictory facts before mutating replay state. The current 128-pass guard
remains a defensive backstop until this phase is verified.

Acceptance evidence must show deterministic `U` construction, identical
identity observations across repeated lowering and predecessor-order variation,
monotone replay transfers, first-fixed-point detection, and a pass count no
greater than `|U| + 1`. Require nested-loop traces, focused negative
out-of-domain cases, optimized/unoptimized execution, and rustc comparisons;
diagnostic counters alone do not satisfy the criteria.

### Validation gate for the next GitHub upload

Do not upload until the finite-universe tests and full offline gate are clean:
`cargo check --locked --offline`; all library and integration suites; optimized
release build and binary version check; focused finite-universe, ownership, and
rustc-differential tests in both lowering modes; recorded convergence traces
and universe sizes; and `git diff --check`. Review the complete diff and
preserve verification artifacts before committing and pushing to `origin`.
Any failed test, missing trace, non-deterministic identity, or unresolved
out-of-domain path blocks upload.
### Exact current implementation status — finite `U` and `|U|+1`

Status: **intermediate fail-closed gate implemented; complete finite-U phase
not implemented or accepted**.

Uploaded commit `b642e75` freezes a loop-scoped replay domain after the first
pass discovers identities and rejects later provenance facts that escape that
domain. It preserves first-unchanged fixed-point behavior and the defensive
128-pass limit, but is not pre-replay enumeration of a complete finite `U`.

Not yet implemented or proven are exhaustive canonical enumeration of
origins, parent-loan edges, projected offsets, and program points; closure and
correlation of permitted tuples; universal rejection of contradictory facts
before state mutation; and an enforced first-fixed-point bound of `|U| + 1`.
The finite-U phase is therefore not accepted, and no new upload should be
made. The working tree has an uncommitted `tests/inference.rs` modification.

### Validation gate before the next GitHub upload

Require zero failures from `cargo check --locked --offline`, all library and
integration suites, `cargo build --release --locked --offline`, the release
binary version check, focused nested-loop/predecessor-order/out-of-domain and
contradictory-fact tests in both modes with rustc comparisons, deterministic
universe-size and `|U|+1` convergence traces, and `git diff --check`. Review
the complete diff and ensure a clean tree before committing and pushing to
GitHub `origin`; any missing trace or unresolved domain escape blocks upload.

## 2026-12-29 — Verified v0.5.0 Cross-Platform Native Compiler & Tooling Release

- **Provenance & ownership convergence (`src/ir.rs`)**: Fixed the `be5c17a` convergence bound regression on `tests/loop_ownership.rs` by bounding the combined `(ProvenanceFacts x OwnershipState)` product lattice, replacing the single `Option<LoopProvenanceUniverse>` with a nested RAII-guarded stack, and enforcing fail-closed `identity_checked` before state mutation. Cleared all `unused_must_use` test warnings and added `.note.GNU-stack` to ELF objects (`src/native.rs`).
- **Windows cross-platform runtime & cache (`src/cache.rs`, `src/discovery.rs`, `src/pe.rs`, `src/native.rs`, `src/backend.rs`)**: Replaced external `sha256sum` with built-in FIPS 180-4 pure-Rust SHA-256; fixed Windows `rustc` dep-info parsing (drive letters, backslashes, `\\?\` UNC prefixes); added a zero-linker Windows x86-64 PE32+ executable emitter (`src/pe.rs`) importing `ExitProcess`, `VirtualAlloc`, `VirtualFree`, `GetStdHandle`, and `WriteFile` from `KERNEL32.dll`, enabling `blitz native` and `blitz native-host` on Windows x86-64.
- **Expanded independent Rust compiler (`src/frontend.rs`, `src/desugar.rs`, `src/ir.rs`, `src/native.rs`, `src/arm_codegen.rs`)**: Added `loop`, `for` exclusive/inclusive ranges, `enum` & exhaustive `match` (with nominal type checks and OR-patterns), `impl` blocks & inherent methods (`Self`, `&self`, `&mut self`, `self`, `Box<T>` auto-deref, temporary borrows `&expr`), `pub` visibility, multi-file `mod`/`use` resolution, and native `print!`/`println!`/`eprint!`/`eprintln!` I/O across Windows PE64, Linux ELF, and ARM64 ELF/VM.
- **CFG-aware IR optimizer (`src/optimizer.rs`)**: Upgraded from straight-line-only optimization to basic-block constant folding, algebraic simplification, and fixed-point global dead-code elimination across control flow while preserving traps, I/O, and pinned slots.
- **Cargo-competitor CLI & project tooling (`src/project.rs`, `src/doctor.rs`, `src/main.rs`)**: Added `blitz new`, `blitz init`, `Blitz.toml` native-first project support (`check`/`build`/`run`/`release`/`clean`), `--fast` instant native-first execution with automatic cached `rustc` fallback, `blitz bench`, `fmt`/`clippy`/`doc` pass-through, and live native + ARM64 VM self-tests in `blitz doctor`.
- **Verified test results (zero warnings, zero failures, `git diff --check` clean)**:
  - **Linux x86-64 (WSL2)**: 374/374 passed (`lib` 123, `casts` 2, `cli` 16, `compound` 2, `differential` 7, `graph` 2, `ir` 2, `language_features` 5, `loop_ownership` 2, `native` 22, `project_tooling` 4, `inference` 187); release binary `blitz 0.5.0`; `examples/native/showcase.rs` benchmark: 3.82 ms (5,557 B) vs 183.46 ms (4.54 MB) `rustc -O` (48.0x faster compile).
  - **Windows x86-64**: 156/156 passed (`lib` 123, `cli` 16, `graph` 2, `ir` 2, `language_features` 5, `project_tooling` 4, `windows_native` 4); release binary `blitz 0.5.0`; `examples/native/showcase.rs` benchmark: 1.56 ms (3,072 B) vs 127.20 ms (130,560 B) `rustc -O` (81.3x faster compile).
  - **Remaining long-term work**: Full Rust language parity (traits/generics, tagged data enums, closures, `std` crate compilation, full Polonius/NLL borrow checker, external C FFI ABI, physical ARM64 hardware).

## 2026-12-29 — Verified v0.6.0 Generics, Traits, Closures, Tagged Enums, `&str`, and C FFI Release

- **Tagged data enums, destructuring `match`, `if let`, `while let` (`src/frontend.rs`, `src/desugar.rs`, `src/ir.rs`, `src/inference.inc.rs`)**: Added tuple and struct enum variants (including nested payloads), synthesized typed `$enum_<Name>` records with `__tag` + variant payload fields, exhaustive destructuring `match`, `if let`, `while let`, and expression `else if`.
- **Generics, Traits, and Capturing Closures (`src/mono.rs`, `src/frontend.rs`, `src/ir.rs`)**: Added demand-driven monomorphization with built-in `Option<T>` and `Result<T, E>` prelude, generic structs/enums/impls/functions with type argument inference and turbofish (`foo::<T>(...)`), `trait` declarations with default methods, `impl Trait for Type`, bounded static dispatch (`T: TraitA + TraitB`), and capturing closures (`[move] |x: T| ...`) lowered to anonymous capture structs + `__call(&self, ...)` for higher-order generic calls.
- **First-class `&str` slices & runtime string I/O (`src/frontend.rs`, `src/mono.rs`, `src/desugar.rs`, `src/ir.rs`, `src/optimizer.rs`, `src/native.rs`, `src/arm_codegen.rs`)**: Lowered `&str`/`&'static str` to a built-in `{ ptr: usize, len: usize }` fat pointer (`$str`) with `.len()`, `.is_empty()`, `.as_ptr()`, `Op::StaticBytes`, and `Op::WriteSlice` supporting runtime `&str` printing and storage in structs, enums (`Option<&str>`), and functions across Windows PE64, Linux ELF, and ARM64 VM.
- **C ABI / FFI interop (`src/frontend.rs`, `src/ir.rs`, `src/native.rs`, `src/pe.rs`)**: Added `extern "C" { fn ...; }` with mandatory `unsafe` enforcement, `#[no_mangle] pub extern "C" fn ...` exports, `#[link(name = "...")]`, ELF64 `SHN_UNDEF` relocations verified with bidirectional `gcc` linking on Linux x86-64, and dynamic multi-DLL Win64 IAT FFI (`emit_pe64_with_imports`) verified against live `KERNEL32.dll` APIs (`GetCurrentProcessId`, `MulDiv`) in zero-linker Windows PE64 executables.
- **Verified test results (zero warnings, zero failures, `git diff --check` clean)**:
  - **Linux x86-64 (WSL2)**: 382/382 passed (`lib` 123, `advanced_rust` 5, `casts` 2, `cli` 16, `compound` 2, `differential` 7, `ffi` 2, `graph` 2, `inference` 187, `ir` 2, `language_features` 6, `loop_ownership` 2, `native` 22, `project_tooling` 4); release binary `blitz 0.6.0`; `examples/native/showcase.rs` benchmark: 2.95 ms (5,557 B) vs 177.77 ms (4.54 MB) `rustc -O` (60.2x faster compile).
  - **Windows x86-64**: 164/164 passed (`lib` 123, `advanced_rust` 5, `cli` 16, `ffi` 2, `graph` 2, `ir` 2, `language_features` 6, `project_tooling` 4, `windows_native` 4); release binary `blitz 0.6.0`; `examples/native/showcase.rs` benchmark: 1.66 ms (3,072 B) vs 142.82 ms (130,560 B) `rustc -O` (86.2x faster compile).
  - **Remaining long-term work**: Dynamic heap collections (`Vec<T>`, `String`), trait objects (`dyn Trait`), float FFI ABI, full `std`/Cargo crate-graph native compilation, full Polonius/NLL borrow checker, and physical ARM64 hardware verification.

## 2026-12-29 — Verified v0.7.0 Dynamic Collections, Native Test Runner, Float FFI & Multi-Crate Dependencies Release

- **Everyday Rust ergonomics (`src/frontend.rs`, `src/mono.rs`, `src/desugar.rs`, `src/ir.rs`)**: Added `type Alias = Target;` aliases (with cycle detection & built-in `char -> u32`), byte & char literals (`b'A'`, `'B'`), struct literal field shorthand (`Point { x, y }`), `impl Trait` parameter syntax (`&impl Score`), `&str` equality (`==`/`!=` via `$str::eq`), `match` on string literals (`match cmd { "start" => ..., _ => ... }`), and nested record projection out of `&Record` (`aggregate_refs`) so `&self` methods can return nested structs/`&str` fields by value.
- **Standard runtime macros & native `#[test]` runner (`src/frontend.rs`, `src/ir.rs`, `src/optimizer.rs`, `src/native.rs`, `src/arm_codegen.rs`, `src/project.rs`, `src/main.rs`)**: Added `Op::Exit` (`SYS_exit` / `ExitProcess` / ARM64 `SVC #93`) with Rust's standard exit code `101`, `assert!`, `assert_eq!`, `assert_ne!`, `panic!`, `todo!`, `unreachable!`, `#[test]` attribute parsing, and zero-linker native `blitz test [FILE.rs | filter]` execution (with Cargo fallback for standard Cargo crates).
- **Dynamic heap collections (`src/mono.rs`, `src/desugar.rs`, `src/frontend.rs`)**: Added built-in generic `Vec<T>` (`Vec::new`, `with_capacity`, `push` with doubling growth, `pop`, `get`, `at`, `set`, `len`, `capacity`, `is_empty`, `clear`, `free`), `vec![...]` and `vec![val; count]` macros, and owned heap `String` (`String::new`, `with_capacity`, `from`, `push_str`, `push_byte`, `len`, `capacity`, `is_empty`, `as_str`, `eq_str`, `clear`, `free`, runtime `println!`) across Windows PE64, Linux ELF64, and ARM64 VM.
- **Full float (`f32`/`f64`) C ABI FFI (`src/frontend.rs`, `src/ir.rs`, `src/native.rs`)**: Implemented System V AMD64 `xmm0..xmm7`/`xmm0` float parameter & return ABI on Linux x86-64 (verified bidirectionally with `gcc` mixing integer, `f64`, and `f32`) and Win64 positional `xmm0..xmm3`/`xmm0` float ABI + multi-DLL `.idata` imports on Windows PE64 (verified calling live `ucrtbase.dll` `sqrt`, `pow`, `fabs` with zero linker).
- **Multi-crate local path dependencies (`src/project.rs`, `src/frontend.rs`, `src/ir.rs`)**: Added `[dependencies]` parsing (`dep = { path = "../dep" }` and shorthand) in `Blitz.toml`, resolving transitive path crates as namespaced modules (`use dep::Item;`) across `blitz check`, `blitz build`, `blitz run`, `blitz release`, and `blitz test`.
- **Verified test results (zero warnings, zero failures, `git diff --check` clean)**:
  - **Linux x86-64 (WSL2)**: 387/387 passed (`lib` 123, `advanced_rust` 7, `casts` 2, `cli` 16, `compound` 2, `differential` 7, `ffi` 3, `graph` 2, `inference` 187, `ir` 2, `language_features` 6, `loop_ownership` 2, `native` 22, `project_tooling` 6); release binary `blitz 0.7.0`; `examples/native/full_demo.rs` native run (6.02 ms) & `blitz test` (5.48 ms) verified; `examples/native/showcase.rs` benchmark: 3.90 ms (5,557 B) vs 205.75 ms (4.54 MB) `rustc -O` (52.7x faster compile).
  - **Windows x86-64**: 169/169 passed (`lib` 123, `advanced_rust` 7, `cli` 16, `ffi` 3, `graph` 2, `ir` 2, `language_features` 6, `project_tooling` 6, `windows_native` 4); release binary `blitz 0.7.0`; `examples/native/full_demo.rs` native run (3.75 ms) & `blitz test` (3.75 ms) verified; `examples/native/showcase.rs` benchmark: 1.57 ms (3,072 B) vs 139.02 ms (130,560 B) `rustc -O` (88.8x faster compile).
  - **Remaining long-term work**: Trait objects (`dyn Trait`), `Drop` RAII trait automation, `HashMap<K, V>` & iterator adapters, `crates.io` registry resolution, full Polonius/NLL borrow checker, and physical ARM64 hardware verification.

## 2026-12-29 — Verified v0.8.0 Diagnostics, `?`, `#[derive]`, Automatic `Drop` RAII, `HashMap`, `format!`, and Native OS I/O Release

- **Source diagnostics, `?` propagation, and `#[derive]` (`src/frontend.rs`, `src/mono.rs`, `src/desugar.rs`, `src/ir.rs`)**: Upgraded parser/lexer diagnostics to `line:col (byte N)` with source line and caret (`^`) pointers; added `?` error propagation on `Option<T>` and `Result<T, E>` (with automatic RAII drops before early return); added `#[derive(Clone, Copy, PartialEq, Eq)]` codegen for structs and unit enums (`==`/`!=` structural dispatch, nested `&str`/struct field projection in struct literals via `Expr::Field`, single-field struct shorthand); outlined large recursive branches in `src/mono.rs` and `src/desugar.rs` with `#[inline(never)]` to keep debug-mode recursion stacks compact.
- **Automatic `Drop` / RAII (`src/mono.rs`, `src/desugar.rs`)**: Added built-in `Drop` trait and automatic LIFO scope-exit, early-return, `break`, `continue`, and loop-iteration drop insertion (with move-tracking) for both user-defined `impl Drop for T` types and built-in heap collections (`Vec<T>`, `String`, `HashMap<K, V>`).
- **Ergonomic collections & string formatting (`src/frontend.rs`, `src/mono.rs`, `src/desugar.rs`)**: Added `Vec<T>` indexing (`v[i]`, `v[i] = x`), `for x in &v` / `for x in arr` loops, `format!("...", args...) -> String` (`String::push_bool`/`push_u64`/`push_i64`), and built-in generic `HashMap<K, V>` (open-addressing linear probing, tombstones, doubling rehash, scalar and FNV-1a `&str` keys, automatic `Drop`).
- **Zero-linker OS file I/O & CLI arguments (`src/ir.rs`, `src/inference.inc.rs`, `src/optimizer.rs`, `src/native.rs`, `src/pe.rs`, `src/arm_codegen.rs`, `src/mono.rs`)**: Added `Op::FileWrite`, `Op::FileRead`, and `Op::GetCmdLine` lowered to native Linux x86-64 syscalls (`openat`/`read`/`write`/`close` + `/proc/self/cmdline`), Windows x86-64 PE64 `KERNEL32.dll` IAT imports (`CreateFileA`, `ReadFile`, `CloseHandle`, `GetCommandLineA`), and sandboxed ARM64 VM stubs, exposed via built-in `fs::write`, `fs::exists`, `fs::read_to_string`, `env::arg_count`, and `env::arg`.
- **Verified test results (zero warnings, zero failures, `git diff --check` clean)**:
  - **Linux x86-64 (WSL2)**: 392/392 passed (`lib` 123, `advanced_rust` 7, `casts` 2, `cli` 16, `compound` 2, `differential` 7, `ffi` 3, `graph` 2, `inference` 187, `ir` 2, `language_features` 6, `loop_ownership` 2, `native` 22, `project_tooling` 6, `v08_stdlib_raii` 5); release binary `blitz 0.8.0`; `examples/native/full_demo.rs` native run (6.88 ms) & `blitz test` (6.83 ms, 1/1 passed) verified; `examples/native/showcase.rs` benchmark: 5.23 ms (5,557 B) vs 198.85 ms (4.54 MB) `rustc -O` (38.0x faster compile).
  - **Windows x86-64**: 174/174 passed (`lib` 123, `advanced_rust` 7, `cli` 16, `ffi` 3, `graph` 2, `ir` 2, `language_features` 6, `project_tooling` 6, `v08_stdlib_raii` 5, `windows_native` 4); release binary `blitz 0.8.0`; `examples/native/full_demo.rs` native run (7.75 ms) & `blitz test` (6.03 ms, 1/1 passed) verified; `examples/native/showcase.rs` benchmark: 1.56 ms (3,072 B) vs 125.84 ms (130,560 B) `rustc -O` (80.6x faster compile).
  - **Remaining long-term work**: Trait objects (`dyn Trait`), iterator combinators & slices (`&[T]`), `std::process`/`std::net` & `crates.io` registry resolution, full Polonius/NLL borrow checker, and physical ARM64 hardware verification.

## 2026-12-29 — Verified v0.9.0 Tier 2: Optimizing Pipeline, Linear-Scan Regalloc, COFF/Archives, WebAssembly, `&dyn Trait`, and `#[repr(C)]` FFI Release

- **CFG Optimizer Upgrades (`src/optimizer.rs`)**: Added leaf function inlining (for executables/Wasm/ARM64 while keeping `optimize_procedures` non-inlining for relocatable `.o`/`.obj` symbol interposition), basic-block copy propagation, constant comparison & branch folding, unreachable block pruning, fallthrough jump elimination, intra-block common subexpression elimination (CSE), and loop-invariant code motion (LICM) with idempotent fixed-point convergence.
- **x86-64 Linear-Scan Register Allocation (`src/native.rs`)**: Added loop-weighted callee-saved register allocation (`r12..r15`) in `compile_wide`, excluding pinned/return-buffer/float/OS-intrinsic slots while keeping hot loop variables in registers across calls, shrinking generated executables (`showcase.rs` dropped from 3,072 B to 2,560 B on Windows PE64 and from 5,557 B to 5,344 B on Linux ELF64).
- **Windows COFF `.obj` & Static Archives (`.a`/`.lib`) (`src/coff.rs`, `src/native.rs`)**: Added zero-dependency Microsoft PE/COFF x86-64 (`0x8664`) object emission (`.text`, `IMAGE_REL_AMD64_REL32`, short/long COFF symbol table, Win64 ABI exports/calls) and standard `!<arch>\n` static archive emission with `/` big-endian symbol index (`--emit coff|elf-obj|object|archive|lib`), verified live by linking a Blitz `.a` library into C with `gcc` on Linux x86-64.
- **WebAssembly (`wasm32`) Backend & Built-in VM (`src/wasm.rs`, `src/main.rs`, `src/doctor.rs`)**: Added a zero-dependency WebAssembly 1.0 `.wasm` compiler (Type, Function, Memory, Global, Export, Code, Data sections; structured `br_table` CFG dispatcher; shadow stack + linear-memory bump allocator supporting structs, arrays, `Vec<T>`, `HashMap<K, V>`, floats, and `&dyn Trait`) plus a built-in `.wasm` decoder/interpreter (`blitz wasm`, `blitz vm-wasm`, `--emit wasm`, and `blitz doctor` self-test).
- **Dynamic Dispatch (`&dyn Trait`) & `#[repr(C)]` Struct-by-Value C ABI (`src/frontend.rs`, `src/mono.rs`)**: Added `&dyn Trait` fat-pointer vtable dispatch (supporting conditional `&dyn Trait`, trait default methods, `&str` fields, and cross-backend execution on x86-64, ARM64 VM, and WebAssembly) plus `self.field.method()` parser support, and `#[repr(C)]` <=8-byte struct-by-value packing/unpacking across `extern "C"` boundaries (verified bidirectionally with `gcc` for `struct Pair` and padded `struct Mixed`).
- **Verified test results (zero warnings, zero failures, `git diff --check` clean)**:
  - **Linux x86-64 (WSL2)**: 402/402 passed (`lib` 127, `advanced_rust` 7, `casts` 2, `cli` 16, `compound` 2, `differential` 7, `ffi` 3, `graph` 2, `inference` 187, `ir` 2, `language_features` 6, `loop_ownership` 2, `native` 22, `project_tooling` 6, `v08_stdlib_raii` 5, `v09_tier2_backend` 6); release binary `blitz 0.9.0`; `blitz doctor` (x86-64 + ARM64 + Wasm32) OK; `examples/native/showcase.rs` benchmark: 3.04 ms (5,344 B) vs 172.32 ms (4.54 MB) `rustc -O` (56.7x faster compile).
  - **Windows x86-64**: 184/184 passed (`lib` 127, `advanced_rust` 7, `cli` 16, `ffi` 3, `graph` 2, `ir` 2, `language_features` 6, `project_tooling` 6, `v08_stdlib_raii` 5, `v09_tier2_backend` 6, `windows_native` 4); release binary `blitz 0.9.0`; `blitz doctor` (x86-64 + ARM64 + Wasm32) OK; `examples/native/showcase.rs` benchmark: 1.86 ms (2,560 B) vs 122.42 ms (130,560 B) `rustc -O` (65.9x faster compile).
  - **Remaining long-term work (Tier 3)**: Package registry (`crates.io`) & `Blitz.lock`, `[workspace]` manifests & `build.rs`, native incremental module caching, DWARF/PDB debug info, macOS Mach-O backend, full Polonius/NLL borrow checker, and real `core`/`alloc`/`std` crate compilation.

## 2026-12-29 — Verified v1.0.0 Tier 3: Workspaces, Features, `#[cfg]`, `build.rs`, SemVer Registry & `Blitz.lock`, Native Incremental Cache, and Expanded OS/Stdlib Release

- **Conditional compilation & compile-time macros (`src/frontend.rs`, `src/ir.rs`, `src/optimizer.rs`)**: Added `CompileConfig`, `CfgPred`, `#[cfg(...)]` filtering on all top-level items and statements (`feature`, `target_os`, `target_arch`, `target_family`, `target_pointer_width`, `test`, `not`, `all`, `any`), `#[test]` gating on `cfg(test)`, `cfg!(...)`, `env!("...")`, and `include_str!("...")` (including `$OUT_DIR/...` and file tracking for cache invalidation). Upgraded `src/optimizer.rs` unreachable pruning to true Basic-Block CFG Reachability BFS from entry block 0 so unreachable branches containing loops are eliminated cleanly.
- **SemVer Resolver, Package Registry & `Blitz.lock` (`src/registry.rs`, `src/project.rs`, `src/main.rs`)**: Added pure-Rust SemVer (`^`, `~`, `=`, `>=`, `<=`, `>`, `<`, `*`, comma ranges), local/vendored/crates.io/git package resolution (`BLITZ_REGISTRY`, `.blitz/registry`, `vendor/`), deterministic directory SHA-256 checksums, `Blitz.lock` generation and `--locked` / `--offline` supply-chain tamper enforcement, plus `blitz tree` and `blitz lock` commands.
- **Workspaces, Feature Flags, `build.rs`, and Native Incremental Build Cache (`src/project.rs`)**: Added `[workspace]` multi-member topological build/check/test/run orchestration (`-p`/`--package`), `[features]` with transitive feature resolution (`--features`, `--no-default-features`, `--all-features`), native-first `build.rs` compilation & execution (`OUT_DIR`, `CARGO_MANIFEST_DIR`, `CARGO_PKG_*`, `cargo:rustc-cfg`, `cargo:rustc-env`, `cargo:rerun-if-changed`), and a content-addressed SHA-256 native incremental build cache (`target/blitz/cache/`) verifying every transitive `.rs`, `include_str!`, manifest, and build-script input.
- **Expanded Built-in Collections & Native OS Runtime (`src/mono.rs`, `src/pe.rs`, `src/native.rs`, `src/ir.rs`, `src/inference.inc.rs`, `src/arm_codegen.rs`, `src/wasm.rs`)**: Added built-in generic `HashSet<T>` (scalar + FNV-1a `&str`, RAII `Drop`), native `env::var` (Windows `KERNEL32.dll!GetEnvironmentVariableA`, Linux `/proc/self/environ`), and native monotonic `Instant::now()` / `.elapsed_ns()` / `.elapsed_ms()` (Windows `KERNEL32.dll!GetTickCount64`, Linux `SYS_clock_gettime(CLOCK_MONOTONIC)`).
- **Verified test results (zero warnings, zero failures, `git diff --check` clean)**:
  - **Linux x86-64 (WSL2)**: 410/410 passed (`lib` 129, `advanced_rust` 7, `casts` 2, `cli` 16, `compound` 2, `differential` 7, `ffi` 3, `graph` 2, `inference` 187, `ir` 2, `language_features` 6, `loop_ownership` 2, `native` 22, `project_tooling` 6, `v08_stdlib_raii` 5, `v09_tier2_backend` 6, `v10_tier3_ecosystem` 6); release binary `blitz 1.0.0`; `blitz doctor` (x86-64 + ARM64 + Wasm32) OK; `examples/native/full_demo.rs` native run (9.85 ms) & `blitz test` (10.00 ms) verified; `examples/native/showcase.rs` benchmark: 3.67 ms (5,344 B) vs 190.03 ms (4.54 MB) `rustc -O` (51.7x faster compile).
  - **Windows x86-64**: 192/192 passed (`lib` 129, `advanced_rust` 7, `cli` 16, `ffi` 3, `graph` 2, `ir` 2, `language_features` 6, `project_tooling` 6, `v08_stdlib_raii` 5, `v09_tier2_backend` 6, `v10_tier3_ecosystem` 6, `windows_native` 4); release binary `blitz 1.0.0`; `blitz doctor` (x86-64 + ARM64 + Wasm32) OK; `examples/native/full_demo.rs` native run (10.41 ms) & `blitz test` (11.63 ms) verified; `examples/native/showcase.rs` benchmark: 1.87 ms (2,560 B) vs 137.71 ms (130,560 B) `rustc -O` (73.6x faster compile).
  - **Future work beyond v1.0.0**: DWARF/CodeView PDB debug info, macOS Mach-O backend, procedural macros (`proc-macro`), full Polonius/NLL borrow checker, native `std::net`/`std::thread` runtime, and unmodified upstream `core`/`alloc`/`std` compilation.

## 2026-12-30 — Verified v1.1.0 Complete Language, Collections, Multi-Target (WASI/Mach-O/DWARF v4), OS Runtime & Sparse Registry Parity Release

- **Wave 1 — Declarative Macros, Match Guards, Labeled Loops & `#[derive(Default, Debug)]` (`src/macros.rs`, `src/frontend.rs`, `src/mono.rs`, `src/desugar.rs`, `src/ir.rs`)**: Added a zero-dependency token-tree `macro_rules!` expander (multi-arm matching, `$x:expr|ident|ty|lit|stmt|block|tt`, `$( ... ),*` / `$( ... ),+` repetitions, recursive expansion up to depth 64), scalar pattern bindings & `if` match guards (`MatchPat::Bind`, `MatchPat::Guard`), labeled loops (`'outer: loop/while/for`, `break 'outer`, `continue 'outer` with RAII drop propagation), and `#[derive(Default, Debug)]` + `{:?}` formatting in `format!` and `print!`/`println!`/`eprintln!`.
- **Wave 2 — Non-Scalar `Vec<T>`, First-Class `&[T]` Slices & Functional `Iterator` Pipelines (`src/frontend.rs`, `src/mono.rs`, `src/desugar.rs`)**: Generalized `Vec<T>` element serialization (`elem_stride_and_codec`) to support arbitrary structs, tuples, unit enums, and tagged data enums (recursively); added chained `.field` access on arbitrary expressions (`pts[0].x`); added first-class `&[T]` slices (`Slice<T>`, `v.as_slice()`, `&v[a..b]`/`&v[..]`/`&v[a..]`, `s[i]`, `for x in s`, `.len()`, `.get()`, `.first()`, `.last()`, `.slice()`); and added lazy on-demand `VecIter<T>` functional combinators (`.iter().filter(...).map(...).fold(...) / .sum() / .collect() / .any() / .all() / .count() / .next()`) with automatic closure parameter type inference and RAII buffer cleanup.
- **Wave 3 — WASI (`wasm32-wasip1`), macOS Mach-O 64-bit & DWARF v4 Debug Symbols (`src/wasm.rs`, `src/macho.rs`, `src/native.rs`, `src/arm_codegen.rs`, `src/main.rs`)**: Added WASI (`wasi_snapshot_preview1::{fd_write, proc_exit}`, `_start`, stdout/stderr/decimal integer formatting, and built-in WASI VM execution via `blitz wasm --wasi` / `blitz vm-wasm` / `--emit wasi`); added zero-dependency Apple Mach-O 64-bit (`MH_OBJECT`) emission for `x86_64-apple-darwin` and `aarch64-apple-darwin` (`--emit macho`, `--emit macho-arm64`) with `__TEXT,__text`, `LC_SEGMENT_64`, `LC_SYMTAB`, `nlist_64`, and leading-underscore symbols; and added DWARF v4 `.debug_info`, `.debug_abbrev`, `.debug_str`, and `.debug_line` emission in Linux ELF64 objects (`--emit elf-debug` / `-g`, verified live with GNU `readelf --debug-dump=info --debug-dump=decodedline` on Linux).
- **Wave 4 — Native OS Runtime, Native `Cargo.toml` Parsing & Official Sparse Registry Index (`src/pe.rs`, `src/native.rs`, `src/ir.rs`, `src/inference.inc.rs`, `src/optimizer.rs`, `src/arm_codegen.rs`, `src/wasm.rs`, `src/mono.rs`, `src/project.rs`, `src/registry.rs`)**: Added `Op::StdinRead`, `Op::FsRemove`, `Op::FsMkdir`, and `Op::ExecCmd` lowered to Linux syscalls (`read(0)`, `unlinkat`, `mkdirat`, `fork`+`execve("/bin/sh", ...)`+`wait4`) and Windows PE64 `KERNEL32.dll` IAT (`GetStdHandle(-10)`+`ReadFile`, `DeleteFileA`, `CreateDirectoryA`, `CreateProcessA`+`WaitForSingleObject`+`GetExitCodeProcess`), exposed via `io::read_line`, `io::read_stdin`, `fs::remove_file`, `fs::create_dir`, `fs::create_dir_all`, `process::exec`, and `Command::new(...).arg(...).status()`; added native `Cargo.toml` parsing (multi-line arrays, `[[bin]]`/`[lib]`, Cargo-only section skipping, `blitz --fast build|run|test|check|tree|lock` without `Blitz.toml`); and added an official RFC 2789 crates.io Sparse Registry Index client (`sparse_index_relpath`, NDJSON parser, yanked-version filtering, `BLITZ_SPARSE_INDEX` mirror + live `https://index.crates.io/`, transitive normal dependency resolution, and archive SHA-256 `cksum` verification).
- **Verified test results (zero warnings, zero failures, `git diff --check` clean)**:
  - **Linux x86-64 (WSL2)**: 417/417 passed (`lib` 131, `advanced_rust` 7, `casts` 2, `cli` 16, `compound` 2, `differential` 7, `ffi` 3, `graph` 2, `inference` 187, `ir` 2, `language_features` 6, `loop_ownership` 2, `native` 22, `project_tooling` 6, `v08_stdlib_raii` 5, `v09_tier2_backend` 6, `v10_tier3_ecosystem` 6, `v11_complete_parity` 5 including live `readelf --debug-dump=info --debug-dump=decodedline`); release binary `blitz 1.1.0`; `blitz doctor` OK; `examples/native/full_demo.rs` native run (9.39 ms) & `blitz test` (10.35 ms) verified; `examples/native/showcase.rs` benchmark: 3.93 ms (5,344 B) vs 50.77 ms (4.54 MB) `rustc -O`.
  - **Windows x86-64**: 199/199 passed (`lib` 131, `advanced_rust` 7, `cli` 16, `ffi` 3, `graph` 2, `ir` 2, `language_features` 6, `project_tooling` 6, `v08_stdlib_raii` 5, `v09_tier2_backend` 6, `v10_tier3_ecosystem` 6, `v11_complete_parity` 5, `windows_native` 4); release binary `blitz 1.1.0`; `blitz doctor` OK; `examples/native/full_demo.rs` native run (13.52 ms) & `blitz test` (14.63 ms) verified; `examples/native/showcase.rs` benchmark: 2.70 ms (3,072 B) vs 170.19 ms (130,560 B) `rustc -O` (62.9x faster compile).

## 2026-12-30 — Verified v1.2.0 Language Parity, `const fn`, Operator Overloading, Systems Stdlib, Hardware Atomics, OS Threads, TCP Networking & Cargo Ecosystem Parity Release

- **Step 1 — Range Patterns, Struct Destructuring, `FnMut` Closures & Function Items as Values (`src/frontend.rs`, `src/inference.inc.rs`, `src/ir.rs`, `src/desugar.rs`, `src/mono.rs`)**: Added inclusive & exclusive range patterns (`0..=9`, `10..20`, `97u8..=122u8`), struct destructuring in `let` (`let Point { x, y: b, .. } = p;`) and `match` (`Point { x: 0, y, .. } => ...`) plus optional `mut` bindings in match patterns, `$addr_of(var) -> Op::Address` stack-address capture powering both `move` (`&mut self`) and non-`move` scalar-mutating `FnMut` closures + `VecIter::for_each`, and automatic wrapping of bare function names passed as values (`nums.iter().map(double).sum()`, `apply(double, 21)`).
- **Step 2 — Rich `String` Stdlib, `const fn` Compile-Time Evaluation, Operator Overloading & `#[derive(PartialOrd)]` (`src/frontend.rs`, `src/module_constants.rs`, `src/mono.rs`, `src/desugar.rs`)**: Added 16 built-in `String` methods (`.byte_at`, `.clone`, `.eq`, `.starts_with`, `.ends_with`, `.contains`, `.find`, `.substr`, `.trim`, `.replace`, `.to_uppercase`, `.to_lowercase`, `.parse_i64`, `.parse_i32`, `.split_count`, `.split_nth`), full `const fn` parsing & compile-time evaluation (supporting recursion, `if`, `while`, `let`, `+=` up to 10,000 steps in `const` initializers), operator overloading via `Add`/`Sub`/`Mul`/`Div` traits (with return-type inference in `desugar.rs::expr_type`), and `#[derive(PartialOrd, Ord)]` (`<`/`<=`/`>`/`>=` via `cmp_order`).
- **Step 3 — Systems Stdlib & Zero-Linker TCP Networking (`src/pe.rs`, `src/ir.rs`, `src/inference.inc.rs`, `src/optimizer.rs`, `src/native.rs`, `src/arm_codegen.rs`, `src/wasm.rs`, `src/mono.rs`)**: Added unified `Op::SysCallOp { id, kind, a, b, c, d }` lowered across Linux x86-64 syscalls and Windows PE64 (`KERNEL32.dll` + on-demand `WS2_32.dll`) with least-privilege PE64 IAT pruning in `src/pe.rs` (only emitting referenced DLL imports, shrinking `showcase.rs` to 2,560 B and `doctor` self-test to 1,536 B). Implemented `thread::sleep_ms`, `fs::remove_dir`, `fs::rename`, `env::current_dir`, `Command::new(...).arg(...).output() -> Output { status, stdout }` (live pipe stdout capture via `pipe2`/`fork`/`dup2` on Linux and `CreatePipe`/`CreateProcessA` on Windows), and zero-linker TCP sockets (`TcpListener::bind_local`, `.accept`, `TcpStream::connect_local`, `.write_str`, `.read_to_string`, `.close`, RAII `Drop`).
- **Step 4 — Hardware x86-64 Atomics & Native OS Threads (`src/ir.rs`, `src/native.rs`, `src/mono.rs`)**: Added `Op::FnAddr { id, name }` (`lea rax, [rip + disp32]` reloc), hardware `AtomicI64` (`new`/`load`/`store`/`fetch_add`/`compare_exchange`/`as_ptr`/`load_ptr`/`fetch_add_ptr` emitting `lfence`/`xchg`/`lock xadd`/`lock cmpxchg`), and zero-libc/zero-pthreads OS threads (`thread::spawn(worker, arg) -> JoinHandle` + `handle.join() -> i64`) using `mmap` + `SYS_clone(0x01250f00)` + `SYS_futex(FUTEX_WAIT)` + `munmap` on Linux x86-64 and `CreateThread` + Win64-to-SysV trampoline + `WaitForSingleObject` on Windows x86-64.
- **Step 5 — Cargo Ecosystem Parity (`src/project.rs`, `src/main.rs`)**: Added `blitz add <crate[@ver]> [--path <p>] [--git <url>] [--rev <r>] [--features f1,f2] [--workspace]` and `blitz remove <crate>`, native `tests/*.rs` integration test auto-discovery in `blitz test` (auto-linking the package's `src/lib.rs` and dependencies), and `[workspace.dependencies]` inheritance (`dep = { workspace = true }`) walking up to parent workspace manifests.
- **Verified test results (`tests/v12_systems_and_lang.rs` 5/5 on both platforms, zero warnings, zero failures, `git diff --check` clean)**:
  - **Linux x86-64 (WSL2)**: 422/422 passed (`lib` 131, `advanced_rust` 7, `casts` 2, `cli` 16, `compound` 2, `differential` 7, `ffi` 3, `graph` 2, `inference` 187, `ir` 2, `language_features` 6, `loop_ownership` 2, `native` 22, `project_tooling` 6, `v08_stdlib_raii` 5, `v09_tier2_backend` 6, `v10_tier3_ecosystem` 6, `v11_complete_parity` 5 including live `readelf` verifying `Blitz 1.2.0`, `v12_systems_and_lang` 5); release binary `blitz 1.2.0`; `blitz doctor` OK; `examples/native/full_demo.rs` native run (14.12 ms) & `blitz test` (14.66 ms) verified; `examples/native/showcase.rs` benchmark: 4.08 ms (5,344 B) vs 52.58 ms (4.54 MB) `rustc -O` (12.9x faster compile).
  - **Windows x86-64**: 204/204 passed (`lib` 131, `advanced_rust` 7, `cli` 16, `ffi` 3, `graph` 2, `ir` 2, `language_features` 6, `project_tooling` 6, `v08_stdlib_raii` 5, `v09_tier2_backend` 6, `v10_tier3_ecosystem` 6, `v11_complete_parity` 5, `v12_systems_and_lang` 5, `windows_native` 4); release binary `blitz 1.2.0`; `blitz doctor` OK (1,536 B self-test); `examples/native/full_demo.rs` native run (24.39 ms) & `blitz test` (17.53 ms) verified; `examples/native/showcase.rs` benchmark: 7.81 ms (2,560 B) vs 160.43 ms (130,560 B) `rustc -O` (20.5x faster compile).
