# Blitz engineering handoff

## Exact continuation point

Work from the verified v0.4.47 release on the `development` branch; do not revert to the earlier v0.4.47 development checkpoint. Static storage, wide/aggregate reference lowering and static provenance have been implemented and verified. `AGENTS.md` includes the permanent Mandatory Implementation Execution Gate and must remain intact.

Next highest-priority milestone is 0.4.48: expand reference provenance through richer nested/conditional expressions and improve safe aggregate address/projection handling, with behavioral and regression testing on both backends. Do not claim general Rust lifetime correctness or packed ABI layouts.

## Reproduction (Rust 1.85.1, offline)

```sh
export PATH=/tmp/blitz-toolchain/bin:$PATH
cargo check --offline
cargo test --offline --lib -- --test-threads=1
cargo test --offline --test casts --test cli --test compound --test differential --test graph -- --test-threads=1
cargo test --offline --test inference -- --test-threads=1
cargo test --offline --test ir -- --test-threads=1
cargo test --offline --test native -- --test-threads=1
cargo build --release --offline
target/release/blitz --version
```

Verified 156 tests across separate suites. See `IMPLEMENTATION_STATUS.md` and `verification/0.4.47-*-final.log`. Physical ARM64 hardware remains untested.

## Recovery session 2026-12-03 (unverified working tree)

The only available release archive was 0.4.47; the older 0.4.47 development checkpoint was intentionally not used as baseline. A new implementation change in `src/ir.rs` handles branch-sensitive scalar static-reference returns and adds cross-backend and negative tests in `tests/native.rs` and `tests/inference.rs`. This is a working-source checkpoint, not a verified release, and retains version 0.4.47. It does not contain the reported subsequent 0.4.48/0.4.49 work or wide-reference additions. Install/restore Rust compiler and Cargo before validating this patch; run the existing complete suite in the recorded bounded batches, investigate failures, and only then advance metadata. Restore newer source if it becomes available and reconcile the patch rather than overwriting its work.

## Next exact continuation — recovery continuation checkpoint (2026-12-03)

Use the newest recovery continuation source ZIP or clone its bundled Git `development` branch. The accepted `blitz-v0.4.47-recovery-conditional-static-dev.zip` remains untouched. The package version still reads 0.4.47; neither this branch nor the prior conditional-static recovery patch is validated. Do not fall back to the older release or claim 0.4.49 equivalence.

1. Restore a permitted Rust 1.85.1-compatible toolchain as described in `docs/environment-restoration.md`. Current diagnostics show no installation or offline archive and failed DNS for Debian and Rust distribution hosts; no current Cargo commands can execute.
2. Run `bash scripts/verify-recovery.sh`. This checks the environment and compilation, then both previous recovery targeted tests and `reconstructed_static_conditional_forwarding`, all historical suites in bounded serial commands, the optimized build and the binary version. Repair all failures and rerun. The new static aggregate conditional implementation uses address bundles; verify branch slot selection, return-buffer behavior, and type inference first. Physical ARM64 remains separate.
3. Verify positive static scalar/aggregate/wide forwarding, nested scalar projections and negative lifetime upgrades on all supported backends and against rustc. No tests in this continuation were executed. Preserve verification logs, then create a verified milestone checkpoint only after all acceptance criteria pass.
4. Continue inferred reference bindings, nested subaggregate and record projections, and broader path-sensitive region analysis. Missing original v0.4.48/v0.4.49 source is still a reconciliation issue; the current code is a partial reconstruction. Maintain Git history and checkpoints before major changes and after tested milestones.

## Latest verified continuation point (supersedes unverified recovery notes)
The recovery branch now passes Cargo check, all 159 unique tests, and optimized build with Rust/Cargo 1.85.1. See `verification/cargo-activation/`. No compiler source changes were necessary during activation. Keep package 0.4.47 until next milestone acceptance. Next implement inferred immutable conditional static-reference bindings, nested subaggregate projections and more general provenance analysis. Restore toolchain using `docs/environment-restoration.md`; run `bash scripts/verify-recovery.sh` or the same commands separately if execution time limits apply. Preserve both accepted original checkpoint and this verified branch.

## Verified inferred static conditionals and subarray projections
Starting from accepted 1b98448, `src/ir.rs` infers a static referent type for immutable unannotated conditional bindings only when both arms independently prove shared static origins and agree on referent type/shape. Recursive conditionals, named static references, static-returning calls, fixed scalar projections and constant prefix subarray projections are supported. The new subarray path slices an existing row-major address/offset bundle and reuses the existing static aggregate argument and return convention. Local/heap or mismatched arms are conservatively rejected; ordinary shorter-lived conditional references are not implemented. Record-field projections are scalar only, not recursively nested records. Inferred direct wide-reference borrows and full wide frontend inference remain outstanding.

Verification: Cargo check passed; expanded reconstructed_static_conditional_forwarding passed (11 positive programs and 14 rejection cases, with native x86-64, ARM64 raw VM, ELF, optimized/unoptimized, and rustc comparison for positives). All nine regression suites passed 159/159, optimized release built, executable reports 0.4.47. Logs: verification/inferred-conditional/. Initial fixture missing semicolon corrected; failure log retained. No release promotion; this is reconstructed functionality, not the missing original 0.4.48/0.4.49. Next: integrate statics/aggregate shape into constraint inference, complete wide-reference frontend inference, and implement nested record layout descriptors and safe shorter-lived conditionals. Toolchain activation: export PATH=/mnt/data/blitz-rust-local/bin:$PATH; see docs/environment-restoration.md.

## Latest verified projection/provenance increment
Continue from the newest development commit (parent 6751f4e, descendant of accepted 1b98448), not the older archive. Inferred immutable scalar borrows from static records and multidimensional arrays now preserve static provenance through function returns. Checked subarray size/offset arithmetic and exact static-provenance snapshot restoration accompany nested block reference restoration. The expanded cross-backend harness contains 13 positive programs (78 optimized/unoptimized native/VM/ELF executions and 13 rustc comparisons) and 17 negative cases. Initial fixture failed because direct dereferencing of call results is unsupported; intermediate bindings corrected the fixture. All nine suites passed 159/159, cargo check and optimized build passed; executable 0.4.47. Combined test run timed out; remaining suites rerun separately. Logs: verification/projection-provenance/. No release promotion. Next: wide frontend reference-kind inference from immutable static definitions and conditional arms; recursive nested record layouts and shorter-lived reference joins remain outstanding. Activate existing toolchain with export PATH=/mnt/data/blitz-rust-local/bin:$PATH and run scripts/verify-recovery.sh in bounded batches as needed.

## Latest wide-reference inference development increment (2026-12-03)
Starting at `fdc627e`, wide runtime preprocessing now infers `&i128` / `&u128` and static reference borrows without requiring explicit local annotations, retaining the source's static provenance marker and function `result_lifetime` in the frontend call signature map. Conditional reference arms are unified only when their inferred types match. New x86-64 regression coverage is included in `static_wide_typed_reference_execution`. Offline build commands: `PATH=/mnt/data/blitz-rust-local/bin:$PATH cargo check --locked --offline`, followed by `cargo test --locked --offline --test inference -- --test-threads=1`, `cargo test --locked --offline --test native`, `cargo test --locked --offline --test differential`, and `cargo build --release --locked --offline`. The serial inference mode avoids a preexisting parallel temp-executable collision. Source ZIP and git bundle accompany the checkpoint. Remaining: full v0.4.48 and v0.4.49 requirements; do not promote package version until complete.

## Latest verified incremental milestone: direct call dereference
Developed from `547daa3` without reverting wide-reference inference. `src/frontend.rs` now parses direct `*f(args)` syntax into an internal dereference-call expression, `src/inference.inc.rs` traverses its arguments, and `src/ir.rs` type-checks a proven static scalar-reference return before emitting a call and indirect load. This is narrower than general Rust dereferencing of arbitrary call expressions; it deliberately rejects unproven references. New native x86-64 test uses both optimization settings and a rustc behavioral reference. All nine regression suites pass (160/160), offline Cargo check and release build pass, executable still reports 0.4.47. Detailed logs: `verification/direct-call-deref/`. Next architectural work: support safe non-static reference-return call dereferences with origin tracking, then recursively nested record layouts/projections. Do not promote 0.4.48 yet. Activate `/mnt/data/blitz-rust-local/bin` on PATH.

## Latest verified incremental milestone: immediate borrowed call-result dereference
Continue from the latest `development` branch commit after `e3eab13`. `src/ir.rs` now handles direct `*f(args)` when `f` returns a safe scalar reference whose lifetime originates in its input arguments, retaining the former static-reference case and rejecting raw pointer returns. Each call uses existing argument borrow validation and immediately loads the returned pointee; the returned address is not made available as a storable reference. `tests/inference.rs::direct_borrowed_reference_call_dereference_x86` covers three programs on optimized and unoptimized Linux x86-64 plus rustc, and four negative lifetime/type cases. Run with `PATH=/mnt/data/blitz-rust-local/bin:$PATH`; all nine serial suites passed 161/161; offline Cargo check and optimized release build passed. Logs: `verification/borrowed-call-deref/`. Package/executable remain 0.4.47. Next: incrementally implement recursive record layout descriptors or region-checked conditional reference joins. Windows execution is unverified, ARM64 is maintenance-only.

## Latest verified increment — nested static record leaf layout (2026-12-03)
`src/ir.rs` now recursively flattens record field declarations into dotted scalar leaves at compilation, with explicit recursion/duplicate/slot-limit checks, and projects static aggregate record leaf addresses with accurate slot offsets. `src/frontend.rs` recognizes dotted record projection chains and borrow paths. `tests/inference.rs::nested_static_record_projection_x86` covers nested static record parameters returning a scalar static borrow, optimized and unoptimized Linux-native execution, rustc comparison, and negative cases. All nine serial suites passed 162/162; offline Cargo check and release build passed, binary remains `blitz 0.4.47`. Log directory: `verification/nested-static-record/`. General local nested record construction and nested assignment remain unsupported; next implement a first-class recursive aggregate descriptor and layout/alignment validation instead of relying on dotted flattening. Windows execution has not been tested. Use `PATH=/mnt/data/blitz-rust-local/bin:$PATH` and `cargo test --locked --offline --test inference -- --test-threads=1`.

## Latest verified increment — nested local record literals (2026-12-03)

Continue from the latest `development` branch after `a556097`. In `src/ir.rs`, declared record field-type metadata is retained during lowering to validate recursive nested local record literals and values copied from matching record bindings/calls. The lowered values remain independent scalar slots; this is not yet a general byte-accurate memory layout descriptor. `tests/inference.rs::nested_local_record_literal_x86` covers three-level local construction with inner local forwarding on optimized and unoptimized Linux x86-64, rustc differential behavior, and four negative cases (nominal mismatch, missing/duplicate fields, scalar instead of record). Cargo check, nine serial regression suites (163/163), optimized release and executable version `blitz 0.4.47` passed. Logs `verification/nested-local-record/`. The combined regression command timed out in graph; graph passed on its separate rerun. Next: safely project/mutate nested *local* record values, then introduce alignment-aware recursive byte layouts; do not infer ABI correctness from scalar-slot layout. Windows runtime remains unverified; ARM64 maintenance-only.

## Verified nested local record assignment continuation (2026-12-03)

Continue from the latest committed development branch, preserving earlier source and Git history. Nested local sub-record field assignment (`r.middle = m`, `r.middle.leaf = Leaf {...}`) now resolves nominal record identity through the declared record tree and snapshots RHS record values before copying leaf slots. The parser recognizes multi-component dotted assignment destinations; nested field expressions can serve as record-valued sources. Immutable record writes, different nominal record types, missing nested fields and scalar-to-record assignments are rejected. New test `nested_local_record_assignment_x86` passed native x86-64 optimized/unoptimized and rustc comparison. All nine regression test suites passed (164/164), offline check and release build passed; executable is still `blitz 0.4.47`. Logs in `verification/nested-local-assignment/`. Next actionable target: alignment-aware recursive aggregate layout descriptors; keep Linux as primary verification and Windows architectural compatibility in view. ARM64 is maintenance-only per owner directive.

## Recursive internal aggregate storage descriptor continuation (2026-12-03)

Starting from `0b2babc`, `src/ir.rs` now creates a recursive record storage tree and checked aligned offsets for scalar leaves, reusing the descriptor in `record_leaf_layout` and `box_layout`. This is an internal 8-byte-per-leaf convention, not external Rust ABI correctness. Newly added unit tests assert deterministic offsets, 8-byte alignment, consistency with boxed record layout, and rejection of malformed/conflicting nested paths. Targeted Linux x86-64 nested record construction, assignment and static projection tests pass. See `verification/recursive-storage-layout/` for suite results. Continue by introducing distinct ABI byte layout descriptors and replacing aggregate `HeapStore` allocation sizes without disturbing the existing slot convention.

## Byte-addressed layout descriptor continuation (2026-12-03)

The recursive storage layout still backs actual local/static/boxed scalar slots.
Its production validation path additionally builds a separate checked natural-byte
layout (`record_byte_layout`) with recursive alignment and tail padding.
The new descriptor is *not* an externally observable Rust ABI layout and must not
replace runtime offsets until declaration order, repr and ABI codegen are handled.
Both representations are tested; see `verification/byte-layout-descriptor/`.
All nine suites passed 168/168, offline Cargo check and optimized release passed;
reported version remains `blitz 0.4.47`. Continue by recording declaration-order
field metadata (not alphabetic BTreeMap order) and then verified byte-addressed
record loads/stores on native Linux x86-64. Windows remains unverified.
Activate PATH=/mnt/data/blitz-rust-local/bin:$PATH in this container.

## Verified declaration-order byte descriptor (2026-12-03)

Continue after the latest development commit. `declared_record_byte_layout` in `src/ir.rs` walks the frontend record declarations in source order, maintaining nested natural field widths, checked alignment/padding and explicit cycle detection. `compile_source` now validates this descriptor for every record before lowering. Runtime scalar slots remain alphabetic and unchanged, so do **not** use the new descriptor's byte offsets for native memory access or FFI yet. The next actionable milestone is representation attributes and a distinct tested byte-addressed aggregate load/store path; Linux x86-64 first, Windows unverified, ARM64 maintenance-only. Run `PATH=/mnt/data/blitz-rust-local/bin:$PATH cargo check --locked --offline`; run all nine test suites separately with `--test-threads=1` for inference if generated binaries collide. Logs: `verification/declaration-order-byte-layout/`. Full regression: 171/171, release build passed, version 0.4.47.

## Verified representation metadata continuation (2026-12-03)

Continue from the latest development commit. `frontend::Record` retains an
explicit `RecordRepr::{Rust,C}` attribute; only `#[repr(C)]` is accepted, and
unsupported attributes are rejected. `compile_source` carries the representation
metadata into the validated declaration-ordered `RecordByteLayout`; internal
scalar-slot lowering remains unchanged. Native Linux x86-64 optimized and
unoptimized execution of nested repr(C) records and rustc behavior matched.
All nine serial suites passed 175/175; offline Cargo check and optimized build
passed, executable is `blitz 0.4.47`. Logs: `verification/repr-c-metadata/`.
**Do not claim actual C ABI or Rust struct layout compatibility:** the next
milestone is separately verified byte-addressed native field loads/stores with
representation-specific alignment and calling convention checks. Windows has
not been executed; ARM64 remains maintenance-only.

## Verified boxed repr(C) native byte field lowering (2026-12-03)

Continue from the new development commit after `59d7b6c`. The declaration-ordered `RecordByteLayout` now selects byte offsets for `Box<repr(C) Record>` allocation, field stores, loads and forwarding across `Box` calls. Existing non-boxed aggregates and Rust-repr Box records retain scalar slots. Direct packed-field compound updates and direct scalar mutable field borrows now use width-aware heap stores; potentially unsafe whole packed aggregate borrows and mutable field-reference calls are rejected. No C ABI for by-value struct arguments/returns is claimed. The new regression test `repr_c_boxed_record_byte_addressed_x86` verifies optimized/unoptimized Linux native results against rustc, including negative safety tests; the library offset test is `natural_offsets_match_packed_heap_field_storage`. Nine test suites pass 177/177, offline check and release build pass. See `verification/repr-c-boxed-byte/`. Run `PATH=/mnt/data/blitz-rust-local/bin:$PATH cargo check --locked --offline` and serial inference tests. Next: carry typed pointer storage width across function parameters/references, then byte-accurate static records and C ABI object/linking. Windows runtime remains unverified, ARM64 maintenance-only; version is still `0.4.47`.

## Verified width-aware mutable scalar references across calls (2026-12-03)

Starting from `7fae62c`, scalar `*reference = value` lowering now emits typed
`HeapStore` for both stack and heap pointers; scalar projected-reference writes
use the same typed store. Previously `ReturnStore` wrote an unconditional eight
bytes, corrupting neighboring fields of byte-addressed boxed repr(C) records.
The compiler now admits mutable scalar field-reference parameters from boxed
repr(C) records, including direct arguments and named reborrows. Whole-record
references remain rejected because aggregate address bundles retain a separate
scalar-slot convention. No external C ABI compatibility is claimed.

Test `repr_c_packed_scalar_mutable_call_stores_x86` validates `u8` and `u16`
mutations across calls, unchanged adjacent `u32` bytes, optimized/unoptimized
native x86-64 behavior and differential rustc result (42). Existing negative
borrow-conflict and whole-record checks remain. All nine serial regression
suites passed **178/178** (46 library, 2 casts, 16 CLI, 2 compound, 7
 differential, 2 graph, 79 inference, 2 IR, 22 native). Offline Cargo check
and release build passed; executable reports `blitz 0.4.47`. Logs:
`verification/packed-call-20261203/`. Run these suites serially because
parallel generated-executable tests can race. Next: validate borrowed scalar
reference provenance across more complex control flow and implement typed
aggregate reference bundles before relaxing whole-record restrictions.

## Verified milestone — whole boxed repr(C) record reference bundles (2026-12-03)

Allowed whole-record borrows of boxed `#[repr(C)]` aggregates in `src/ir.rs`
by constructing bundles of byte-addressed field pointers paired with their
scalar leaf types. Existing typed indirect stores preserve narrow widths
across mutable aggregate parameters. Both direct calls and named mutable
reborrows are exercised by `repr_c_boxed_whole_record_reference_bundle_x86`.
The Linux native debug/optimized executions and rustc each exit 42, while
three negative cases reject immutable mutable-borrow, use-after-drop and
conflicting shared/mutable borrows. Previous negative tests for whole packed
record borrows were updated to valid acceptance checks.

`cargo check --locked --offline` succeeded, all nine serial test suites passed
**179/179** (46 library, 2 casts, 16 CLI, 2 compound, 7 differential,
2 graph, 80 inference, 2 IR, 22 native); optimized release build succeeded
and `blitz --version` remains `0.4.47`. Logs: `verification/whole-record-bundle/`.
This only supports Blitz's internal aggregate-reference calling convention;
it is **not** an external C ABI or general by-value record ABI.
Next: verify narrow field references *returned* through aggregate projections
and model conflicts across aggregate aliases and nested control flow.

## Latest verified nested-return-region continuation

After `d0216d9`, named aggregate references passed to a reference-returning call now check existing reborrows before the call in `src/ir.rs`. New test `repr_c_nested_returned_field_region_x86` confirms nested `repr(C)` boxed narrow field reference return and mutation across calls without corrupting a neighboring `u32`, against optimized/unoptimized native Linux x86-64 and rustc. Invalid lifetime and live conflict cases rejected. Nine regression suites pass **180/180**; release builds and reports `blitz 0.4.47`. Logs: `verification/nested-return-region/`. Continue with conditional region-origin joins and aliasing guards, preserving current behavior; Windows native execution unverified, ARM64 maintenance-only. Set PATH to `/mnt/data/blitz-rust-local/bin` before running offline Cargo.

## Verified conditional non-static reference returns (2026-12-03)

From `b9b8d5f`, `src/ir.rs::emit_return` independently lowers and validates each arm of a conditional return when the function returns a non-static reference or aggregate reference. A returned reference can therefore be selected from multiple eligible named input regions or from nested `repr(C)` aggregate field projections, without discarding origin checks. Static-reference conditional returns deliberately retain the existing static-specific guarded lowering: the initial change mistakenly permitted a conditional Box move, caught by `reconstructed_static_conditional_forwarding` and repaired before acceptance.

`tests/inference.rs::conditional_reference_return_regions_x86` exercises two-input lifetime joins, nested projected `&mut u16` returns from boxed records, optimized/unoptimized Linux x86-64, rustc comparisons, and invalid return origins/conditions. Regression suites in `verification/conditional-return-region/` pass 181/181 (library 46, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 82, IR 2, native 22). Cargo check, optimized release and `blitz 0.4.47` version passed. This does not implement general NLL path-sensitive region inference or Windows runtime validation. Next prioritize safe conditional reference *binding* joins and finer-grained alias conflicts.

## Verified conditional local reference binding join (2026-12-03)

`src/ir.rs` now lowers `let selected = if condition { left } else { right };`
when `left` and `right` are named, compatible local references. It emits a
runtime pointer selection, checks both named sources for borrow access,
retains a loan edge for **each** possible parent reference and preserves
both underlying scalar origins for conflict validation. This is deliberately
restricted to named scalar references; direct borrow expressions in the arms,
aggregate reference bundles, and general path-sensitive lifetime joins remain
unimplemented. Static-specific guarded lowering remains unchanged.

`tests/inference.rs::conditional_local_reference_origin_union_x86` covers
both selected arms on optimized/unoptimized native Linux x86-64, a rustc
comparison, and incompatible type/mutability rejection. All nine suites passed
in serial/bounded batches: library 46, casts 2, CLI 16, compound 2,
differential 7 (individually), graph 2, inference 83, IR 2, native 22 =
**182 passed, 0 failed**. The combined differential invocation exceeded its
execution limit, then every test passed when run individually. Offline Cargo
check and optimized release build passed; version remains 0.4.47. Logs are in
`verification/conditional-bindings/`. Continue with safe direct-borrow arms
and alias-origin retention, without weakening borrow restrictions.

## 2026-12-03 — Conditional direct-borrow bindings checkpoint

Production source `src/ir.rs` now supports selecting a reference from direct borrows of two scalar locals, or between a named reference and direct borrow, retaining both origin slots. Targeted test `conditional_direct_borrow_origins_x86` in `tests/inference.rs` checks optimized and unoptimized native x86-64, rustc comparison and invalid cases. All nine regression suites passed (183 tests total); differential was run individually after a combined-run command timeout. Offline Cargo check and release build pass. See `verification/conditional-direct-borrows/` for logs. Next: lifetime-sensitive projected direct borrows, path-sensitive region joins, and general NLL support. Maintain existing scalar-slot/byte-layout separation.

## 2026-12-03 — Conditional boxed nested-field borrowing checkpoint

From `4d35787`, `src/ir.rs` now lowers conditional local references to boxed `repr(C)` nested scalar fields using byte-addressed pointers and unioned field-loan metadata. `tests/inference.rs::conditional_boxed_nested_field_borrow_x86` verifies both selections on optimized/unoptimized Linux x86-64, rustc equivalence, adjacent-field safety, and rejection of mismatched types, immutable mutation, and borrow conflicts on either potential referent. All nine suites passed **184/184**, with inference in six bounded serial chunks; offline Cargo check and release build succeeded. See `verification/conditional-boxed-field-join/`.

Continue by testing conditional joins involving named projected reborrows and dynamic aggregate aliases, then advance region analysis. Do not infer Windows behavior, C FFI or general NLL support from this increment. Retain the existing offline Rust 1.85.1 toolchain and `AGENTS.md`.

## Verified continuation — nested conditional named projected aliases (2026-12-03)
Starting from `b302975`, `src/ir.rs` now retains secondary origins from an earlier conditional reference binding when that binding is selected by a second conditional join. Synthetic `$aggregate$<binding>$inheritedN` loans carry allocation identity and heap-field offset so subsequent conflicting access checks conservatively cover every possible branch. This does not establish a general Rust NLL/region solver; it is a scoped fix for named scalar projected references and direct borrows, primarily boxed `repr(C)` fields. `tests/inference.rs::nested_conditional_named_projected_borrow_x86` covers three branch combinations, optimized/unoptimized native x86-64, rustc differential behavior, guard-field preservation and four negative cases. Offline Rust 1.85.1/Cargo 1.85.1 was restored from supplied archives into `/mnt/data/rust-prefix` for this session; activate with `export PATH=/mnt/data/rust-prefix/bin:$PATH`. All nine test suites passed serially (185/185), Cargo check and release build passed and executable reports `blitz 0.4.47`. Logs: `verification/nested-alias-union/`. Next: stricter aggregate alias conflict/loan expiration handling and path-sensitive joins. Windows native execution unverified; ARM64 remains maintenance-only. No release promotion.

## 2026-12-03 — Verified conditional-arm loan expiration
Starting from `9c18216`, nested `if` lowering now receives the actual enclosing continuation's loan uses rather than pinning every outer reference alive throughout both arms. Local last-use tracking remains active within each arm; nested conditionals propagate the same continuation recursively. The previous conservative rule is retained for loops, where later iterations may need the reference. Added `conditional_outer_loans_expire_after_last_branch_use_x86` with native Linux x86-64 optimized/unoptimized, rustc comparisons and negative late-use conflicts. All nine suites passed serially (186/186), offline Cargo check and optimized build passed; version is still `blitz 0.4.47`. Logs in `verification/branch-loan-20261203/`. Next: path-sensitive origins across conditional nested aggregate reborrows, including consistent alias validation at joins. Do not claim general NLL completeness or Windows native behavior.

## 2026-12-03 — Nested projected conditional alias expiration and deduplication
Starting at `a975f1a`, the conditional alias join now eliminates duplicate inherited (type, mutability, allocation origin, field offset) logical loans. `expire_reference_loans` removes phantom heap-field metadata once its corresponding conditional alias reference expires, instead of preserving every `$`-prefixed key indefinitely. The metadata cleanup follows live reference membership and does not relax conflicting-borrow rejection. New regression `nested_projected_conditional_alias_expires_after_last_use_x86` exercises three branch outcomes, optimized/unoptimized native Linux x86-64, rustc comparisons, post-scope narrow field mutation, and three negative conflicts while a joined alias is live. Offline Cargo check, all nine regression suites (187/187), and optimized release build passed. Executable remains `blitz 0.4.47`. Logs: `verification/alias-expiry-20261203/`. Still not full path-sensitive NLL; Windows native execution unverified, ARM64 maintenance-only. Next: strengthen alias conflict handling for projected field paths and conditional joins, then borrow-region inference.

## 2026-12-03 — Verified projected byte-range loan checks
Continue from the newest development commit. `check_heap_field_access` in `src/ir.rs` now detects intersecting byte intervals using the borrowed scalar's actual width, with checked end offsets, instead of comparing only equal starting offsets. Whole-object loans still block field access. Added `byte_ranged_projected_field_loans_x86`; two native Linux x86-64 optimization modes and rustc returned 42 and conflicting mutable borrows were rejected. `PATH=/mnt/data/rust-prefix/bin:$PATH cargo check --locked --offline` passed, all nine suites passed (188/188; inference 89/89 run individually with `--exact` to avoid combined-run timeout), and optimized build reports `blitz 0.4.47`. Logs: `verification/byte-ranged-alias/`. The next task is deeper path-sensitive loan expiry for overlapping aggregate projections through conditional joins. Windows native not tested.

## 2026-12-03 — Conditional projected byte-range joins (verified increment)
From `d616b7a`, `src/ir.rs` consolidates checked half-open byte-range overlap validation in `Lowerer::loan_byte_ranges_overlap`, used in live heap-field conflict checks. Adjacent projected fields remain independent, intersecting spans conflict, and overflow in either end address is rejected. A new unit test checks boundary and overflow cases. `tests/inference.rs::conditional_projected_byte_ranges_remain_disjoint_x86` exercises both outcomes of a conditional mutable nested-field borrow while a disjoint guard-field borrow is also live, against native Linux x86-64 in optimized/unoptimized modes and rustc. Borrow conflicts against either candidate origin are rejected. `cargo check --locked --offline` passed, all nine suites passed (190/190, including 47 library and 90 inference), and optimized release build reports `blitz 0.4.47`. Logs in `verification/byte-range-conditional/`. This is bounded validation of overlapping alias regions, not a general NLL solver; Windows native execution remains unverified, ARM64 maintenance-only.

## 2026-12-03 — repeated conditional projected origin deduplication (verified)

Starting at 749ee78, `src/ir.rs` now removes inherited phantom origins already represented by the primary selected conditional branches when a named projected reference is joined repeatedly. Distinct allocation/byte-offset origins remain represented, so conflict checks still reject live mutable overlap. This is a scoped precision improvement, not a complete path-sensitive non-lexical lifetime solver.

`tests/inference.rs::repeatedly_joined_projected_aliases_keep_unique_origins_x86` checks both choices, optimized/unoptimized Linux x86-64 execution, rustc comparisons, and invalid live overlapping mutable borrows. Run `PATH=/mnt/data/rust-prefix/bin:$PATH cargo check --locked --offline` and serial `cargo test --locked --offline --test inference -- --test-threads=1`; recorded results in `verification_logs/conditional-origin-dedup/`. All nine suites passed (191 tests), offline check and optimized release passed (`blitz 0.4.47`). Next: precisely expire nested projected loans following their last use across branch continuations; preserve protections for all potential origins.

## 2026-12-03 — Conditional projected-region key expiration
From verified `5971c08`, `Lowerer::expire_reference_loans` now expires synthetic `$region$<owner>$<index>` references when their owning conditional binding has no remaining uses. Previously, a broad dollar-prefixed internal-key exemption retained these synthetic references indefinitely after the associated reborrow had expired, allowing stale field-loan metadata to affect later access. The change preserves the separate `$aggregate$` owner-based retention rule, non-region internal keys, and existing conflict rejection for live aliases. `tests/inference.rs::conditional_projected_region_keys_expire_at_last_use_x86` exercises both branch selections, optimized and unoptimized Linux x86-64, rustc comparison, adjacent-width preservation and an invalid simultaneous mutable borrow. `cargo check --locked --offline`, all nine serial test suites (192/192: library 47, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 92, IR 2, native 22), and optimized release build passed. Executable remains `blitz 0.4.47`; logs at `verification/region-expiry/`. This is a scoped loan-metadata lifetime correction, not complete NLL or dynamic path-sensitive region analysis. Windows native execution remains unverified and ARM64 remains maintenance-only. Next investigate loan generation/kill sets for conditional branches and alias reuse after last use.

## 2026-12-03 — Conditional reborrows of named scalar references
From verified `022b651`, conditional reference lowering in `src/ir.rs` now accepts `if condition { &mut *a } else { &mut *b }` where `a` and `b` are named compatible scalar references. The selected reference retains parent loan dependencies and boxed-field offset metadata rather than being treated as a new independent borrow. Aggregate-reference projections also route through the existing projected reborrow validator. Test `conditional_reborrow_of_named_scalar_references_x86` covers both branch outcomes, unoptimized/optimized Linux x86-64 execution, rustc comparisons and a conflicting live mutable reborrow. Offline Cargo check passed, all nine regression suites passed in bounded runs (193/193: library 47, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 93, IR 2, native 22), and the optimized release reports `blitz 0.4.47`. Logs: `verification_logs/conditional_reborrow/`. The first standalone inference test attempt lacked rustc on PATH and failed; rerun with the offline toolchain on PATH passed all tests. This is not a complete NLL implementation; Windows native remains unverified and ARM64 in maintenance-only mode. Next: branch-local generation and killing of reborrow loans with nested projected aliases.

## 2026-12-03 — Terminal conditional branch loan liveness (verified)
From `f730fec`, the lowering path in `src/ir.rs` recognizes arms whose final statement unconditionally terminates (`return`, `break`, `continue`, or a nested `if` with both arms terminating). Such an arm does not inherit enclosing continuation loan uses, because that path cannot reach the continuation. Uses within the terminating arm still count, and loop liveness remains conservative. Regression `terminated_conditional_branch_does_not_inherit_continuation_loans_x86` checks both branch outcomes against rustc and optimized/unoptimized native Linux x86-64, and rejects mutation on a path where the reference remains live. `cargo check --locked --offline`, all nine regression suites (194/194), and optimized release build passed. Executable reports `blitz 0.4.47`. Logs: `verification_logs/terminal-branch-loans/`. This is a scoped path-sensitive lifetime improvement, not full Rust NLL. Windows native execution remains unverified and ARM64 is maintenance-only. Next: verify branch-local projected-reference loans across terminating nested branches and continue expanding non-lexical lifetime precision.

## 2026-12-03 — Nested terminating aggregate borrow liveness
From verified `de34089`, `src/ir.rs::loan_stmt` no longer treats the declared name in `let`/`let mut` as a read of an existing loan. The initializer still contributes every referenced origin, including nested aggregate projections. This avoids phantom prior uses when collecting liveness within conditional arms. `tests/inference.rs::nested_terminating_aggregate_borrow_paths_x86` validates three nested branch paths, native Linux x86-64 optimized/unoptimized execution, rustc behavioral equivalence, and rejection of mutation on a continuing path with a live shared reference. A library unit test covers the distinction between declaration and borrow-origin uses. Offline cargo check, all nine serial test suites (196/196: library 48, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 95, IR 2, native 22), and optimized release build passed. Executable remains `blitz 0.4.47`; logs: `verification/2026-12-03-branch-aggregate/`. This is an incremental liveness correctness change, not general NLL or Windows verification. Next: more precise region generation/kill sets in conditional joins and post-join aggregate aliases.

## 2026-12-03 continuation checkpoint — synthetic aggregate loan ownership

Continue from this Git commit on the current branch. `src/ir.rs` now uses `synthetic_loan_owner` in both the liveness-closure loop and the reborrow-retention filter, so aggregate synthetic reborrow keys expire with their owning binding, matching region synthetic keys. Added a unit test. Regression evidence lives in `verification/current-session/`; all nine suites passed (197 tests), release build passed. Rust 1.85.1 is available under `/mnt/data/blitz-local/bin` only for this environment; restore from the three supplied offline distribution archives if needed, using `./install.sh --prefix=<writable-dir> --disable-ldconfig` and add `bin` to PATH. Next: extend control-flow-sensitive loan generation/expiration for projected aliases and build targeted tests for conditionally retained and expired owners. Do not claim complete NLL analysis or Windows execution.

## 2026-12-03 — Reachability-aware nested branch loan effects

Continue from this verified development commit. `src/ir.rs` replaces a final-statement-only branch termination predicate with `LoanBranchEffects { reads, reaches_continuation }`, stops collecting reads beyond unconditional termination, and uses each arm's reachability when forwarding continuation loan liveness. Existing borrow-conflict checks and reference provenance are unchanged. Added a unit test and native/rustc aggregate-branch integration test; all 199 tests passed in bounded batches (inference 95 individually + 1 targeted), offline Cargo check and release build passed, version still `blitz 0.4.47`. Verification logs: `verification/branch-effects-20261203/`. Next: refine loop backedge liveness and joined aggregate alias regions without prematurely expiring live loans. Windows native execution not verified; ARM64 feature expansion remains deferred.

## 2026-12-03 — Verified loop backedge liveness continuation
Start from the latest Git commit. `Lowerer::statements` passes a loop-header-visible reference read set (condition + reachable body + post-loop continuation) into each loop iteration, instead of retaining every outer reference merely because the lowering is inside a loop. Local reference bindings created in an iteration can now expire after their last use in nested conditional arms; loop-carried reference origins still block mutations that would invalidate a later use. New `tests/inference.rs::loop_local_projected_borrow_expires_before_next_iteration_x86` covers a narrow boxed `repr(C)` field on both Linux x86-64 optimization paths, rustc comparison, and rejection of invalid loop-carried scalar and projected loans. Nine test suites passed 200/200, offline Cargo check and optimized release passed (`blitz 0.4.47`). Logs in `verification/loop-backedge-20261203/`. Next: evaluate `continue`/`break` edge-specific liveness and loop-carried alias joins; avoid claiming complete Rust NLL, C FFI or Windows execution.

## 2026-12-03 — Loop terminal-edge loan reads (verified)
From `c82b84d`, `src/ir.rs` now computes loop-body reference uses with explicit fallthrough, `continue`, and `break`/`return` edge states, merging equal-edge states to avoid enumerating exponentially many paths. Unreachable statements after a terminal edge do not contribute false uses; return expressions still contribute reads. Importantly, outer loans read only on a break path remain protected at the loop header: a first attempted relaxation was rejected by rustc (`E0506`), so the final implementation conservatively retains those reads. `tests/inference.rs::break_only_projected_loan_remains_protected_x86` checks permitted disjoint `repr(C)` boxed-field writes, unoptimized/optimized native x86-64 and rustc equivalence, and rejection of overlapping mutation by both compilers. A unit test exercises edge classification and unreachable reads. Offline Cargo check, all nine suites (202/202, including 51 library and 98 inference) and release build passed. Logs: `verification/loop-edges-20261203/`. Version remains `blitz 0.4.47`. Next: explicit loop-carried region state and precision for nested projected borrows; do not allow break-only reads to be discarded indiscriminately.

## 2026-12-03 — Explicit loop edge loan states (verified)
From a70d5a5, `src/ir.rs` now represents loop-reference reads as `LoopLoanEdges` with independent fallthrough, continue and exit sets. The production loop-lowering path uses their conservative `header_reads()` union, deliberately keeping break/return-only outer origins protected to preserve rustc-compatible loan rejection. A unit test checks edge isolation, unreachable statements after terminal edges, and the union. Existing loop-local projected borrow and break-only projected borrow x86-64/rustc integration tests passed. Offline Cargo check, all nine test suites (203/203: library 52, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 98, IR 2, native 22), optimized release and executable version (`blitz 0.4.47`) passed. Logs: `verification/loop-edge-state/`. This is explicit control-flow metadata, not a non-lexical fixed-point solver; Windows execution remains unverified. Next investigate loop-carried reference value joins and safe kill sets without relaxing exit-path conflict checks.

## Verified loop-edge binding identity increment (2026-12-03)
Continue from the latest `master` commit following `b4b847a`. `loan_loop_edges` now carries path-specific shadow sets through loop statements. A `let` initializer reads the binding before shadowing, while subsequent uses of the newly declared binding are not misclassified as reads of the same-named loop-header loan. Conditional branch-local shadowing does not leak across joins, and paths are merged only when both exit kind and shadow set match. This improves loop-edge liveness analysis without relaxing existing safety checks for outer references on `continue`, `break`, or `return` edges. The frontend still rejects shadowing owned/reference bindings; the two analyzer unit tests cover shadow identity directly, and `loop_path_reference_origin_x86` checks supported loop-local references and preservation of the outer loan against rustc. Rust 1.85.1 offline: Cargo check passed, all nine serial suites passed (206 tests), release build passed, `blitz --version` is 0.4.47. Logs: `verification/loop-shadow-paths/`. Next: precise fixed-point tracking of surviving reference values across loops and generalized conditional joins. Windows native execution remains unverified; ARM64 is maintenance-only.

## 2026-12-03 — Verified loop-carried origin-set joins
Continue from the current Git HEAD. `loan_loop_edges` in `src/ir.rs` now
propagates path-local alias origins through conditional expressions, loop-local
binding chains and assignments. Branch join states retain the union of
possible predecessor origins without leaking branch-local bindings. The
production loop-header loan set additionally closes `reborrows` relationships
to a fixed point, including synthetic `$region$` keys owned by joined aliases.
`tests/inference.rs::loop_carried_conditional_reference_origins_x86` compares
unoptimized and optimized Linux native execution against rustc and rejects
conflicting mutation through a live loop-carried reference. Three analyzer unit
tests exercise origin chains, reassignment and reborrow cycles. Offline Cargo
check, all nine regression suites (210/210), optimized release build, and
version `blitz 0.4.47` passed; logs are under
`verification/loop-origin-joins/`. This change is not a full CFG fixed-point
solver; next implement monotone predecessor-state joins for reference
reassignments across loop backedges and extend native negative cases without
weakening live-loan conflict protection. Windows native execution unverified.

## 2026-12-03 — Loop-header reassignment origin transfer (scoped, verified)
Starting from `f6231b8`, `loan_loop_edges` now records predecessor origins for assignments to header-visible aliases, preserves the previous origin, and propagates reassigned origins through conditional joins while excluding branch-local declarations. `src/ir.rs` has a new unit test for both conditional predecessor origins. `tests/inference.rs::loop_carried_reference_reassignment_frontend_boundary_x86` records the current frontend limitation: `let mut carried=&left` is rejected by Blitz, although rustc accepts and executes the reference-reassignment loop (exit 42). Do not claim runtime support for mutable reference-binding reassignment or a complete CFG fixed-point solver. Rust 1.85.1 offline Cargo check, all nine serial regression suites (212/212), and optimized release build passed; version remains 0.4.47. Logs: `verification/loop-reassignment-20261203/`. Next: implement mutable reference-binding declaration/assignment in the frontend and lowering, then activate the predecessor-origin transfer with a positive x86-64/rustc integration test, preserving alias conflicts.

## 2026-12-03 — Mutable scalar reference bindings (straight-line scope)
Continue from the current `master` HEAD. `src/ir.rs` now lowers `let mut r=&place` into a mutable *binding* of an existing scalar reference without changing the reference's pointee permission. Straight-line `r=&other` and `r=existing_reference` update its stable runtime pointer slot and conservatively retain origin candidates for loan checks. Rebinding an immutable reference, changing referent type or mutability, or assigning with a live child reborrow is rejected. Crucially, assignments inside `if` or `while` bodies still fail explicitly: CFG predecessor-region joins are needed to avoid losing borrow provenance. The new `mutable_shared_reference_binding_reassignment_x86` regression runs both native optimization modes, compares against rustc and checks negative cases. Offline Cargo check, nine suites (213/213), and optimized build passed; binary is still 0.4.47. Logs: `verification/mutable-reference-rebinding`. Next: implement predecessor-specific reference-origin join and backedge transfer for mutable binding reassignments with rustc lifetime tests before lifting nested-block restriction.

## Conditional mutable reference binding joins — development checkpoint
Starting at `d22aa90`, `src/ir.rs` now lowers straight-line mutable scalar-reference binding reassignments inside non-loop `if` arms, records each arm's resulting reference origins, and joins reachable provenance under synthetic loans owned by the outer reference binding. Runtime pointer writes retain the existing stable reference slot; terminal arms do not contribute origins to the join. Differing projected offsets lose range-specific precision rather than taking an arbitrary branch's offset. Assignments in loops remain rejected until backedge reference-value transfer and region convergence are implemented. This is a scoped improvement, not full Rust NLL or broad mutable aggregate-reference reassignment. Regression `conditional_mutable_reference_binding_joins_x86` checks both arms in optimized/unoptimized Linux x86-64 against rustc and rejects conflicting mutation after a join; the prior negative fixture now exercises unsupported loop reassignment. Keep v0.4.47 until release criteria are met. See `verification_logs/conditional_rebinding/` for actual suite outputs.

## 2026-12-03 — loop mutable-reference value joins (`loop_rebinding`)

Production `src/ir.rs` now lowers loop-local and conditional-loop scalar mutable reference reassignments. At a while-loop join it retains both the incoming/preheader reference origins and the body-exit origins under owner-scoped synthetic loans, preserving stable runtime pointer slots, parent reborrows, and only a universally shared projected-field offset. The conservative join accommodates zero iterations and repeated backedges; this is not a full path-sensitive fixed-point solver. Additional native x86-64 optimized/unoptimized rustc comparisons cover straight-line and conditional loop transfers, including the existing prior frontend-boundary fixture now converted to a positive test. An invalid mutation conflicting with the possible preheader origin is rejected. The full nine-suite regression passes 217/217; optimized build and executable version `blitz 0.4.47` pass. Logs: `verification_logs/loop_rebinding/`.

Remaining work: fine-grained edge-specific reachability for `break`/`continue` and complete NLL alias expiration; projected aggregate reference rebinding and Windows native execution remain unverified. Retain release metadata at 0.4.47 until its broader release criteria pass.

## 2026-12-03 — Verified terminal loop-edge reference snapshots
From `66245e7`, `src/ir.rs` records mutable-reference provenance snapshots when
`break` and `continue` transfer control, before nested scopes restore their
reference state. The loop join now considers those edge origins in addition to
the zero-iteration preheader and reachable body fallthrough; a fully terminal
body does not add an invented fallthrough predecessor. Runtime pointer slots
remain stable, and all candidate origins are kept conservatively. New
`loop_terminal_reference_rebinding_edges_x86` checks both optimization modes,
rustc equivalence, and rustc-compatible negative loan conflicts on both edges.
Nine regression suites pass 216/216 (including 105 inference tests run in bounded
batches and seven differential tests rerun individually), with offline Cargo
check, release build and `blitz 0.4.47` verification. Logs:
`verification_logs/loop_terminal_reference_edges/`. This is not complete NLL
or edge-specific fixed-point region expiration. Next: reachable exit-only
origin precision and nested projected reference safety, keeping exit-path
conflict checks conservative. Windows native execution unverified.

## Latest verified increment — synthetic parents across loop joins (2026-12-03)
Continue from the committed `loop_synthetic_parent` checkpoint. `src/ir.rs` now collects loop predecessor reference alternatives through a common helper, preserving the matching `$region$` parent for each `$aggregate$` alternative. Previously the loop join discarded that parent, which could lose nested reborrow relations. Exact duplicate alternatives across predecessors are coalesced; type/mutability disagreements are rejected. A new library test covers matching synthetic parent origins, duplicate alternatives and negative mutability. All 217 regression tests pass across nine suites; offline Cargo check, optimized release and `blitz 0.4.47` version check pass. Verification logs: `verification_logs/loop_synthetic_parent/`. Conservative loop joins remain; a full reference-value fixed-point solver and Windows x86-64 validation are outstanding.

## Latest verified loop-edge partition increment (2026-12-03)
Continued from ed471b9: `src/ir.rs` now computes separate reference-origin joins for loop header and post-loop exit, keeping break-only origins off the next-iteration header and conservatively propagating header origins to the exit through false-condition termination. Unit regression checks break/continue/fallthrough partitions. `cargo check --locked --offline`, 218 tests across nine suites, and optimized release build passed; executable version stays 0.4.47. Logs: `verification_logs/loop_edge_split/`. This is still a conservative finite summary of loop values, not an exact iterative borrow dataflow engine. Next: path-sensitive aggregate projection regions and stronger fixed-point convergence with negative rustc checks. Preserve `AGENTS.md`.

## Latest verified increment — conditional-source parent loans across loop reassignment
Starting from `a4a1de8`, mutable reference reassignment now forwards synthetic alternatives *with* their matching region parents, and saves the previous binding's region parent alongside its former origin. This prevents nested conditional source provenance from losing parent relationships before loop joins. `loop_reassignment_preserves_conditional_source_origins_x86` passed optimized/unoptimized Linux x86-64 against rustc and includes negative shared-loan rejection. Nine suites passed 219/219; Cargo check and optimized release passed, executable version 0.4.47. Logs: `verification/loop-reassignment-parent/`. Next: true edge-specific data-flow transfer convergence and precise loan expiry for nested projected aggregate references. This increment is not a complete Rust NLL implementation or a 0.4.48 release promotion.

## Verified loop reference predecessor slot and projection validation (2026-12-03)
Continue from the newest commit after `b97b3ef`. `src/ir.rs` now rejects loop reference predecessors whose stored pointer-slot IDs differ from the incoming binding, including synthetic aggregate alternatives, and keeps projected alternative offsets when collecting loop origins. New unit coverage in `loop_loan_edge_tests` checks slot mismatch rejection and offset retention. Offline check, all nine regression suites (220/220), and optimized release build passed with `/mnt/data/blitz-local/bin` on PATH. Logs: `verification/loop-slot-join/`; optimized executable reports `blitz 0.4.47`. This is not a full fixed-point path-sensitive solver; keep release version unchanged. Next: model edge-specific reference replacements and parent-ranges without conservatively extending every origin after the loop.

### 2026-12-03 — missing loop-edge binding guard (unverified)
Production `src/ir.rs` now rejects a reachable loop predecessor that lacks an expected header-visible mutable reference binding rather than dropping that predecessor's loan origins. A unit regression covers preheader, fallthrough, continue and break states. `git diff --check` passed. The attempt to run `cargo test --locked --offline --lib loop_join_rejects_missing_carried_binding_on_each_reachable_edge` failed with `cargo: command not found` (exit 127). Full regressions and release compilation are pending; do not promote the compiler version or call this release verified.

## 2026-12-03 — Nested loop projected-offset transfer and terminal-edge repair

From `fe0f9cb`, `src/ir.rs` now reifies loop-join `$aggregate$` and `$region$` alternatives with their original byte offsets, not just origin IDs and reborrow parents. A new unit test verifies nested join transfer of differing/unknown projected offsets. Full inference testing exposed an existing regression in the unverified `fe0f9cb` missing-binding guard: nested `break`/`continue` arms had discarded loop-carried outer references before edge snapshots. Retaining the enclosing loop continuation for those terminal arms restores valid lowering while keeping the missing-binding guard intact. Rust/Cargo 1.85.1 toolchain was restored from local archives. Offline check, nine regression suites (222/222), optimized build and executable version `blitz 0.4.47` all pass; logs: `verification/loop-offset-transfer/`. Still not a complete NLL fixed-point implementation; next implement edge-specific replacement/expiration, with native differential memory-safety regression coverage. Windows x86-64 unverified. Preserve `AGENTS.md`.

## Verified loop projected-offset consistency increment (2026-12-03)

Building on `e4360da`, `src/ir.rs::loop_predecessor_origins` now rejects contradictory byte-offset metadata when the synthetic `$aggregate$` alternative and corresponding `$region$` alias describe the same projected reference. Previously it silently preferred one entry, risking an incorrect borrow-range check. New unit test `loop_join_rejects_conflicting_projected_offsets` covers rejection, matching offsets, and region-only metadata. All nine regression suites passed 223/223 (library 64, casts 2, CLI 16, compound 2, differential 7, graph 2, inference 106, IR 2, native 22). The inference suite was verified in six bounded batches. Offline check and optimized release build passed; executable remains `blitz 0.4.47`. Verification logs: `verification_logs/loop_offset_consistency/`. This is a safety validation increment, not a complete fixed-point borrow solver. Next: represent branch-sensitive loop reference transfers and expiration without losing projected-parent and byte-range provenance.

## Verified loop predecessor canonicalization (2026-12-03)
Starting at `f06b062`, `src/ir.rs::loop_predecessor_origins` now visits `$aggregate$` alternatives in sorted suffix order, while keeping the primary binding first. This prevents randomized `HashMap` traversal from selecting a different representative reference origin in nested loop joins. The regression `loop_predecessor_origins_have_stable_canonical_order` checks reverse insertion order and projected offsets. All nine test suites pass (224/224), offline check and optimized release pass; executable remains `blitz 0.4.47`. Logs in `verification_logs/loop_canonical/`. Next: perform genuine edge-sensitive reference replacement/expiration fixed-point convergence, rather than only conservative origin union.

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

## Verified projected ancestor-chain safety increment (2026-12-03)

Continue from baseline `e928105`. In `src/ir.rs`, mutable reference predecessor origins now validate every recorded parent-loan edge, not only the immediate edge, including projected synthetic alternatives. The ancestry walker terminates on cycles. A new unit test checks rejection of a shared grandparent, acceptance of mutable chains, shared child references, and cyclic metadata. All nine suites passed 233/233; offline Cargo check, optimized release, and executable version `blitz 0.4.47` passed. Evidence: `verification_logs/projected_ancestor_chain/`. Next: implement true origin-specific projected-reference metadata transfer and convergence across loop iterations, with end-to-end rustc safety comparisons.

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
Reference creation identity checkpoint: from 837d88e, a baseline unit test demonstrated that unrelated preceding expression temporaries changed direct lexical reference Op::Address id pairs [(9,1),(11,3)] to [(13,1),(15,3)]. Production lowering now uses reserved declaration slots for ordinary stack reference creation; two targeted library regressions confirm stable pointer IDs and distinct shadowed branch identities. cargo check passed; all 283 tests passed (inference 122+22 bounded); optimized release passed, version 0.4.47. Native/rustc valid 42 and invalid mutable-borrow rejection agree. Next: stabilize conditional-arm reference creation and synthetic parent-reborrow program-point identities without conflating dynamic instances.

## Conditional-arm reference identity increment (2026-12-04)
Continued from commit 21dd770. Added baseline regressions showing changing conditional reference selected pointer IDs (6 vs 10) and direct arm Address IDs ((9,10) vs (13,14)) under unrelated temporary expression expansion. Production implementation enables lexical slot pre-reservation for Borrow nested inside conditional initializers, uses the declaration slot for selected binding, and gives each conditional stack Borrow arm its own reserved slot. Additional shared nested reborrow test preserves distinct sites. All targeted tests, Linux x86-64 optimized/unoptimized and rustc valid/invalid differential test passed; cargo check and 287/287 full regression cases passed (inference 134+11 bounded); release optimized build and --version v0.4.47 passed. Preserve ProvenanceFacts, JoinLoanIdentities, native array layout and 128-pass limit. Next verify stable projection and parent-loan creation sites without conflating independent dynamic instances. Evidence in verification_logs/conditional_identity/.

## Projected aggregate reference identity checkpoint (2026-12-04)

Production `src/ir.rs` now reserves stable lexical pointer IDs per leaf for annotated record/array reference declarations, preventing unrelated temporaries from changing aggregate parent-pointer identities. Original targeted regression failed on (11,12) vs (15,16) and passed after correction. A second regression verifies six distinct stable pointer identities for two records and one array. Opt-in `BLITZ_PROVENANCE_DIAGNOSTICS` reports bounded loop replay identity/fact counts and new facts per pass without changing analysis. Offline check, optimized release and nine test suites passed (289/289); logs in `verification_logs/projected_reference_identity/`. Version is still 0.4.47. `ProvenanceFacts`, `JoinLoanIdentities`, and 128-pass guard remain. Unannotated/dynamic aggregate borrows are not yet covered by stable lexical leaf reservations; full finite-height convergence is unproven.

### Inferred aggregate borrow lexical IDs (2026-12-04)
Verified inferred record/array borrow leaf reservation, including branch shadowing and temporary-order identity stability. 291/291 regression tests passed; release version remains 0.4.47. See verification_logs/inferred_aggregate/RESULTS.md. General dynamic projected/call-site identities and full dataflow convergence remain open; 128-pass safeguard retained.

### Supported runtime-indexed reference projection identity (2026-12-04)
Implemented stable lexical selected-pointer IDs for existing runtime `r[i]` aggregate-reference reads (not for unsupported `&array[i]` scalar borrows). Baseline observed selected pointer IDs 22 vs 26 under unrelated temporaries; corrected repeated projections preserve site IDs, independent sites remain distinct. Optional diagnostics now distinguish current join-state facts, cumulative observed IDs/facts, unique SSA IDs and repeated SSA allocation events. Six native Linux x86-64 / rustc comparison variants passed; all nine suites passed (296/296); offline Cargo check and optimized release version 0.4.47 passed. See `verification_logs/dynamic_projection/RESULTS.md` for bounded batch evidence and measurements. `ProvenanceFacts`, `JoinLoanIdentities`, native array layout and 128-pass limit retained. Runtime-indexed borrow syntax, dynamic mutable aliases, call-site temporary loan identities and complete finite convergence remain outstanding.

### Runtime-indexed scalar borrow checkpoint (2026-12-04)
Production changes in `src/frontend.rs` and `src/ir.rs` permit `&a[i]` / `&mut a[i]` only for supported one-dimensional local scalar arrays with a local index name. Checked `Op::IndexedLoad` selects an address from a transient address table; the resulting binding uses the existing stable lexical slot. Each potential array element remains a separately reserved backing storage origin for its lifetime; two lexical borrow identities do not imply disjointness. Native x86-64 and rustc valid/invalid differential regressions include shared/mutable overlap, loops, conditional indices, reborrows, out-of-bounds trapping and invalid static escape. All 299 regression tests, offline check, release 0.4.47 passed. Logs in `verification_logs/runtime_scalar_borrow/`. No changes to `AGENTS.md`, ProvenanceFacts, JoinLoanIdentities, array layout or 128-pass safeguard. Next: dynamic borrowed projections through aggregate-reference parents and call-site temporary loan identities.

## Call-site temporary loan identity checkpoint (2026-12-04)
`src/ir.rs` now reserves lexical `(pointer ID, loan ID)` pairs for AST call arguments, preserving stable direct scalar call reference identities independent of unrelated temporary evaluation; independent arguments remain distinct. Function tail expressions are scanned as well. Per-leaf aggregate direct-borrow pointers continue to receive separate IDs to avoid conflation. Added three library tests and one inference native/rustc differential test. Total 303/303 verified across nine suites (inference completed 136 + 12 individually after command timeout), optimized release `blitz 0.4.47` passed. See `verification_logs/call_temporary/RESULTS.md` for exact evidence and limitations. Preserve `ProvenanceFacts`, `JoinLoanIdentities`, scalar/aggregate lexical reservations and the 128-pass guard. Next: audit call-site temporary loan survival across reference-return lifetime boundaries and stabilize aggregate call leaf sites without conflating dynamic instances. Windows unverified.

### 2026-12-04 — multi-leaf aggregate call lexical identities
Verified source increment from `f3f73d6`: reserve each directly borrowed record/array call-argument ABI leaf identity at the lexical call site rather than allocating during expression lowering. The original production regression showed pointer IDs `(11,12)` vs `(15,16)` for identical semantic leaves; corrected tests pass, along with distinct multi-site leaf identity and Linux x86-64/rustc tests of returned projection lifetime protection and overlapping mutable-call rejection. Nested aggregate-call loops also execute correctly. All 307 tests passed (104 lib, 150 inference, 22 native, 16 CLI, 7 differential, 2 casts, 2 compound, 2 graph, 2 IR), plus offline check and optimized release build; version stays 0.4.47. Diagnostics include nonzero parent-loan relationships, canonical facts, new facts per pass, cumulative SSA identities and physical allocation events. Full audit and exact logs in `verification_logs/aggregate_call_leaves/IDENTITY_AUDIT.md`. Remaining limitations: dynamic boxed aggregate leaf call paths and parent fact universe are not proven bounded; 128-pass limit remains; Windows/physical ARM64 not verified. AGENTS.md unchanged.

## Verified boxed aggregate call-leaf identity continuation (2026-12-04)

From d058335, boxed direct whole-aggregate function argument leaves use pre-reserved lexical call-site pointer identities rather than heap-offset computation SSA IDs. This preserves separate leaf pointer IDs, original storage origins and conservative heap lifetime reservations, including returned-projection signature loans. Baseline ID drift [14,16] vs [18,20] corrected. New optimized/unoptimized Linux x86-64 + rustc positive and negative regressions passed. All 310/310 tests passed in bounded batches; offline check and release build passed, executable remains blitz 0.4.47. Logs and concrete identity audit: verification_logs/boxed_aggregate_call/. Full finite-domain proof incomplete; keep 128-pass safeguard, no Windows runtime verification. Next prioritize boxed/nested synthesized temporary paths and a complete bounded parent-loan abstract universe before convergence replacement.

## 2026-12-04 — Stable reference reassignment provenance checkpoint

From `bbd0d34`, the compiler now reserves `(pointer-address, transfer-site)` identities for lexical reference assignment statements. Direct scalar reborrow pointer creation reuses the reserved address; synthetic `previous` and `source` loans incorporate the stable transfer-site token and `JoinLoanIdentities`' complete `(origin,parent,offset)` semantic token rather than `self.assign()` and alternative enumeration. The baseline `reassignment_temporary_identity_ignores_unrelated_allocations` failed with address IDs `[3,7]` vs `[3,11]`, and passed following correction. New `reassignment_semantic_transfer_cross_backend_x86` checks loop backedges and rustc positive/negative behavior. All 312 tests passed; release compiled and reports `blitz 0.4.47`. See `verification_logs/reassignment_stable/` for evidence. `AGENTS.md` unchanged. Continue finite-universe and parent-ancestry investigations; do not remove the 128-pass safeguard.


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
Loop-exit break-edge ownership: added explicit owner snapshots on break/continue, preserving zero-iteration ownership and marking potentially consumed outer Boxes unavailable after break. New native + rustc regression passes; ptrace confirms exact mmap/munmap pairs on three paths. 336/336 complete tests. 128-pass safeguard retained.


### 2026-12-15 — Verified ownership continuation

Continue from the sanitized main lineage and the verified generalized normal/continue backedge implementation. Baseline `f7713ed` rejected the new valid continue regression; corrected source passed all 338 tests, including the 336 historical test identities. Native cleanup, rustc differential checks, offline check and optimized release passed. Keep version 0.4.47 and the 128-pass safeguard. Next target: consuming function-call ownership in protected loop/control-flow paths, with caller and callee cleanup verification. See `verification_logs/loop_backedges/RESULTS.md` for reproduction and limitations.

## 2026-12-15 — Verified loop function-call Box ownership

Outer `Box` bindings may now be consumed as arguments to an ownership-taking
function call from within a loop, provided the binding is restored before the
path reaches the next loop iteration or exits through `continue`/`break`.
Caller ownership state and callee destruction are propagated together;
use-after-consume remains rejected. Focused normal, `continue`, `break`,
repeated-iteration, and negative-use regressions pass, along with offline Cargo
checking.

This is a scoped interprocedural transfer increment, not generalized ownership
summary inference: paths that leave an outer owner consumed, dynamic heap
ownership, arbitrary conditional-expression transfers, and Windows runtime
verification remain outstanding. Keep the finite ownership-state join and
128-pass safeguard; do not claim complete Rust ownership/NLL analysis.

## Next bounded milestone — conditional consuming calls across loop edges

Extend the verified loop call-transfer path to a simple conditional call. An
outer `Box` may be passed to an ownership-taking callee from one or both arms
of a conditional in a loop, provided every reachable normal, `continue`,
`break`, and zero-iteration edge restores the caller binding before that edge.
The caller's ownership state and the callee's destruction result must agree;
otherwise compilation remains rejected.

Acceptance requires positive debug/optimized Linux x86-64 and rustc-differential
coverage for one-arm, both-arm, restored, `continue`, `break`, and
zero/one/multiple-iteration cases; negative coverage for use-after-consume,
missing restoration, slot disagreement, and mismatched callee ownership; and
focused tests, offline checking, and native allocation/free accounting.

Limitations: do not generalize interprocedural summaries, dynamic heap
identity, Rust NLL, Windows runtime support, or arbitrary nested conditional
transfers. Unsupported nested joins remain conservatively rejected.

## 2026-12-15 — Nested conditional ownership status

Concrete, type- and mutability-compatible `Box` values reinitialized on every
reachable nested branch are canonicalized to the lexical owner slot. This
supports nested conditional consumption inside loops when every normal,
`continue`, `break`, and exit edge restores the owner. Verified coverage
includes balanced branches, repeated iterations, zero-iteration entry, loop
control edges, and rejection of missing restoration or use after consumption.

Still unsupported: an unrestored consuming arm, mismatched caller/callee slots
or ownership summaries, dynamic heap ownership, arbitrary conditional
transfers, complete interprocedural/NLL analysis, and Windows runtime
verification. The finite ownership join and 128-pass safeguard remain.

Next acceptance gate: one- and two-arm consuming calls guarded by a simple
conditional, with positive debug/optimized and rustc-differential coverage
across normal exit, `continue`, `break`, and zero/one/multiple iterations;
negative mismatch, missing-restoration, and use-after-consume cases; offline
checking; and exactly-once allocation/free accounting.

## Current verified boundary and provenance milestone

Verified ownership currently includes lexical `Box` slots, type/mutability
checked consumption, guarded destruction, loop-entry/backedge ownership,
normal/`continue`/`break` edge transfer, ownership-taking calls, and nested
conditional reinitialization when every reachable edge restores the owner.
Branch-local identities are accepted only when they canonicalize to the
matching lexical owner; cross-owner convergence remains rejected. The finite
ownership-state join and fail-closed 128-pass replay safeguard remain active.

The unsupported nested cleanup boundary is a conditional consuming call whose
arms or nested control-flow joins leave different caller ownership states,
especially when only one nested branch restores an outer owner before
`break`, `continue`, loop exit, or scope cleanup. Such cases must remain
rejected: cleanup must not be inferred from a possibly consumed owner, and no
relaxation is valid without caller/callee destruction agreement and
exactly-once free evidence.

Next provenance milestone: establish a finite, preallocated semantic fact
universe for each function and loop before replay. Reserve and canonicalize
all permitted storage origins, parent-loan relations, projected byte offsets,
and program-point identities; reject any replay-generated fact outside that
universe. Replace the arbitrary 128-pass success condition with fixed-point
convergence over this finite domain, retaining the cap only as a defensive
assertion. Acceptance requires monotone transfer checks, nested-loop
backedge/exit cases with repeated conditional reborrows and projected parent
offsets, and debug/optimized rustc-differential regressions proving that
origin-specific correlations and cleanup guards are preserved.

### Monotonic identity invariant for replacing the 128-pass safeguard

For each function and loop component, the canonical semantic identity set is
append-only during replay: `I_n ⊆ I_(n+1)`. Once a pass reaches a fixed point,
later replay passes must have the same identity and fact sets. Replay may only
canonicalize requests into the preallocated universe `U`; it may not allocate,
remove, rename, or cross-associate semantic origin/parent/offset identities.

Replace the 128-pass safeguard only after `U` is fixed before replay, every
transfer is monotone and inflationary, each loop reaches its first unchanged
fixed point within `|U| + 1` passes, and the final observations show zero
identity and fact growth. Out-of-domain identities, non-monotone transfer,
post-convergence growth, or failure to meet the bound must reject before code
generation.
## Next finite-provenance acceptance gate — measurable replay convergence

The next gate is accepted only when provenance replay is bounded by a
preallocated semantic universe, rather than merely surviving the current
128-pass guard. For each function, including every nested loop, report the
universe size `U` before replay and canonical identity count after each pass.

Acceptance requires:

- Every origin, parent-loan edge, projected offset, and program-point identity
  is in `U`, or causes deterministic fail-closed rejection. Replay may not
  enlarge `U`.
- Each loop component reaches its first unchanged fixed point within `U + 1`
  passes and before pass 128. The final pass reports zero new identities and
  zero fact growth; traces record `U`, pass count, and per-pass growth.
- A nested-loop corpus has an outer and inner loop, conditional reborrows,
  projected parent offsets, normal exit, `continue`, `break`, and an outer
  backedge. Debug/optimized lowering and predecessor-order variation produce
  identical canonical identity sets and correlations.
- Origin/parent/offset tuples are checked individually so joins cannot flatten
  or cross-associate provenance alternatives.
- Out-of-domain facts, non-monotone transfers, post-fixed-point growth, and
  pass-128 exhaustion fail deterministically with loop/program-point and count
  diagnostics, emitting no executable output or partial cleanup.
- Existing ownership and cleanup regressions remain passing; this gate does
  not relax conditional consuming-call or dynamic-heap rejection boundaries.

Required evidence is offline checking, focused nested-loop tests,
optimized/unoptimized rustc differential results, `git diff --check`, and
replay traces containing `U`, pass count, identity growth, fixed-point status,
and failure reason. No release promotion follows from diagnostics alone.

### Staged implementation sequence and invariants

1. **Inventory:** before replay, enumerate the complete per-function universe
   `U = (O, P, X, Q)` of origins, parent-loan edges, projected byte ranges,
   and program points. Replay may not allocate semantic identities.
2. **Canonical transfer:** every transfer maps facts in `U` to facts in `U`.
   Preserve `(origin, parent, offset)` as one correlated tuple; reject malformed,
   mismatched, or out-of-universe tuples before joins.
3. **Lattice checks:** assert subset ordering, idempotent joins, inflationary
   transfers, monotonicity, and zero growth after a fixed point. Removal,
   cross-owner merging, or post-fixed-point growth is a hard failure.
4. **Convergence:** iterate each loop component to the first unchanged state;
   require convergence by `|U| + 1` passes. Retain pass 128 only as a
   defensive assertion, never as successful convergence.
5. **Acceptance corpus:** cover nested loops, conditional reborrows, projected
   offsets, normal/`continue`/`break`, zero iterations, repeated backedges,
   and predecessor-order permutations in debug, optimized, and rustc runs.

Any invariant failure reports function, loop, program point, universe size,
pass, and offending tuple, then rejects before code generation with no partial
executable or cleanup plan. This does not broaden ownership, dynamic-heap,
interprocedural, NLL, Windows, or ABI support.

### Current implementation boundary

Opt-in `BLITZ_PROVENANCE_DIAGNOSTICS` telemetry and nested-loop regressions now
cover replay-pass counts, join-identity maxima, limit hits, and observed
monotonicity/convergence behavior. These checks are diagnostic only: replay
still uses the existing 128-pass fail-closed guard, and a complete preallocated
finite universe has not yet been implemented or proven.

### Documentation review checkpoint — next milestone

The current source confirms first-unchanged loop stopping and opt-in replay
telemetry, while still using `for replay_pass in 0..128`. Identity tables can
therefore grow during lowering rather than being checked against a pre-replay
universe. Next, precompute and validate `U` (origins, parent loans, offsets,
and program points), then prove the `|U| + 1` bound with nested-loop traces.
Until that evidence exists, retain the defensive 128-pass rejection and the
current conservative ownership and cleanup boundaries.

### Documentation review — current validation boundary

The current source provides opt-in `BLITZ_PROVENANCE_DIAGNOSTICS` telemetry
and first-unchanged replay stopping, while retaining the fail-closed `0..128`
guard. Focused nested-loop tests cover telemetry, stable replay identities, and
projected-loan/ownership regressions; they do not prove a preallocated finite
`U`. The next milestone is canonical pre-replay enumeration of origins,
parent-loan edges, projected offsets, and program points, with out-of-domain
rejection and an enforced `|U| + 1` bound.
### Finite-provenance milestone — current evidence

`src/ir.rs` currently provides opt-in replay telemetry, first-unchanged
stopping, and the defensive `0..128` replay bound. `tests/inference.rs`
exercises nested-loop replay stability and projected-loan ownership joins.
The next implementation slice remains pre-replay enumeration of canonical
origins, parent-loan edges, projected offsets, and program points, followed by
out-of-domain rejection and an enforced `|U| + 1` convergence bound. Current
validation is limited to offline Cargo checking, focused regressions, and
`git diff --check`; these results do not establish the finite-universe gate.

### Current handoff validation note

Recent parallel changes remain diagnostics-only or regression-test additions.
`cargo check --locked --offline`, focused nested-loop/provenance tests, and
`git diff --check` pass. The finite preallocated `U`, out-of-domain rejection,
and enforced `|U| + 1` convergence bound remain unimplemented; retain the
128-pass fail-closed guard and do not treat this checkpoint as release-ready.

### GitHub upload boundary — finite-provenance milestone

The repository has a configured `origin` at `RiceCrispyy/Blitz`, but this
working-tree checkpoint has not been uploaded. Current evidence covers opt-in
replay growth/convergence telemetry and nested-loop projected-loan/ownership
regressions. The implementation still uses the defensive `0..128` replay
bound; it does not yet freeze a complete `U`, reject every out-of-domain fact,
or enforce `|U| + 1` convergence.

Before upload, implement and validate that finite-universe gate, rerun the
offline check and focused/full regression evidence, inspect the final diff,
and record verification artifacts. Only then should the milestone be committed
and pushed to `origin`; no release promotion is implied by this checkpoint.

### Current blocker-resolution phase — upload is blocked

The working tree is in blocker resolution, not milestone packaging. The latest
validation review identified three issues that must be resolved before any
commit or GitHub upload: `loop_entry_box_conditional_replacement_x86` accepts
an invalid use-after-move; `nested_loop_projected_borrow_box_transfer_continue_break_x86`
has an incorrect expected result (`62` is produced by both Blitz and rustc,
not `63`); and
`ir::loop_loan_edge_tests::conditional_box_ownership_status_preserves_moved_alternative`
loses the expected `Moved` alternative. Do not weaken these checks or describe
the branch as release-ready while they remain unresolved.

### Exact validation gate before GitHub upload

Upload is permitted only after all three blockers are fixed or the test
expectation is corrected with evidence, and the following gate passes from a
cleanly reviewed diff: `cargo check --locked --offline`; the complete library,
integration, and inference suites (including `casts`, `cli`, `compound`,
`differential`, `graph`, `inference`, `ir`, and `native`) with zero failures;
`cargo build --release --locked --offline`; the resulting binary version check;
optimized/unoptimized rustc differential checks for the affected regressions;
and `git diff --check`. Record the commands and results in verification
artifacts, inspect the final diff, then create the milestone commit and push it
to `origin`. A failed test, missing artifact, or unresolved blocker means no
GitHub upload.
### Finite-universe phase — next milestone

The next implementation phase is to replace dynamically discovered replay
identities with a finite, canonical provenance universe `U` constructed before
loop replay. `U` must cover permitted origins, parent-loan edges, projected
offsets, and program points, with correlations preserved. Replay may retain
only facts in `U`; an out-of-domain or contradictory fact must fail closed
before mutating compiler state. Keep the defensive 128-pass limit until this
bounded implementation is proven.

Acceptance requires deterministic enumeration of `U`, stable identities across
repeated lowering and predecessor-order variation, monotone replay transfers,
first-fixed-point detection, and convergence within `|U| + 1` passes. Add
nested-loop traces plus optimized/unoptimized and rustc-differential tests, and
record the universe size and pass bound. Telemetry alone does not satisfy this
phase.

Before the next GitHub upload, run the full offline check and all library and
integration suites, the optimized release build and version check, focused
finite-universe/out-of-domain tests in both lowering modes, rustc comparisons,
and `git diff --check`. Record results and review the complete diff; push only
a clean, zero-failure milestone commit.
### Authoritative finite-U status — current phase
The uploaded `b642e75` milestone implements an intermediate loop-scoped
fail-closed replay gate. `JoinLoanIdentities` seeds its provenance domain from
identities known before replay, permits the first replay pass to discover
facts, freezes the discovered domain before later passes, and rejects a later
fact that escapes that frozen domain. The existing defensive `0..128` replay
bound and first-unchanged stopping remain in force. This is not yet the full
finite-`U` implementation.
The compiler does not yet exhaustively pre-enumerate `U` before replay, prove
that all permitted origin/parent/offset/program-point combinations are
represented, or enforce convergence at `|U| + 1` passes. The intermediate
escape rejection must not be described as that proof. The current working
tree also contains an uncommitted `tests/inference.rs` change; no new upload
is authorized until it and the complete validation gate pass.
### Upload gate for the complete finite-U phase
Require deterministic pre-replay `U` enumeration, correlated canonical
identities, fail-closed out-of-domain and contradictory-fact handling,
monotone transfer evidence, and traces showing the first unchanged state no
later than `|U| + 1` passes. Then run the full offline check, all library and
integration suites, optimized release build/version check, focused nested-loop
and out-of-domain tests in both modes with rustc comparisons, and
`git diff --check`. Review artifacts and push to `origin` only after every
check is zero-failure.

### v0.5.0 Local Verified Checkpoint (2026-12-29 — ready for review)
Version bumped to `0.5.0` with all local changes left uncommitted for review:
- Fixed the `be5c17a` loop convergence regression (`tests/loop_ownership.rs`) with a nested RAII-guarded loop universe stack, fail-closed `identity_checked`, and product-lattice bound; added `.note.GNU-stack` to ELF objects and cleared all warnings.
- Added pure-Rust SHA-256 (`src/cache.rs`), Windows dep-info support (`src/discovery.rs`), and a zero-linker Windows x86-64 PE32+ executable backend (`src/pe.rs`).
- Added `loop`, `for` ranges, `enum`/`match`, `impl`/methods, temporary borrows `&expr`, `pub`, multi-file `mod`/`use`, and native `print!`/`println!`/`eprint!`/`eprintln!` I/O across Windows PE64, Linux ELF, and ARM64 ELF/VM.
- Upgraded `src/optimizer.rs` to CFG-aware basic-block folding, algebraic simplification, and fixed-point DCE.
- Added `src/project.rs` (`blitz new`, `blitz init`, `Blitz.toml`, `--fast`, `blitz bench`) and self-testing `blitz doctor`.
- Verified 374/374 tests on Linux x86-64 (WSL2) and 156/156 tests on Windows x86-64, release builds on both platforms, and live benchmarks (48x–81x faster compile than `rustc -O`).

### v0.6.0 Local Verified Checkpoint (2026-12-29 — ready for review)
Version bumped to `0.6.0` with all local changes left uncommitted for review:
- Added tagged data enums (tuple & struct variants), destructuring `match`, `if let`, `while let`, and expression `else if`.
- Added `src/mono.rs`: built-in `Option<T>` / `Result<T, E>` prelude, demand-driven monomorphization for generic structs/enums/impls/functions (with inference & turbofish), `trait` declarations + default methods + `impl Trait for Type` + bounded static dispatch, and capturing closures (`[move] |x: T| ...`) with higher-order generic calls.
- Added first-class `&str`/`&'static str` slices (`.len()`, `.is_empty()`, `.as_ptr()`, `Op::StaticBytes`, `Op::WriteSlice`) and runtime string printing across Windows PE64, Linux ELF, and ARM64 VM.
- Added C ABI / FFI interop (`extern "C"`, `#[no_mangle]`, `#[link(name = "...")]`, mandatory `unsafe`), ELF64 `SHN_UNDEF` relocations verified bidirectionally with `gcc` on Linux x86-64, and zero-linker Windows PE64 multi-DLL Win64 IAT FFI (`KERNEL32.dll!GetCurrentProcessId` & `MulDiv`).
- Verified 382/382 tests on Linux x86-64 (WSL2) and 164/164 tests on Windows x86-64 (zero warnings, zero failures), release builds `blitz 0.6.0` on both platforms, and live benchmarks (60.2x–86.2x faster compile than `rustc -O`).

### v0.7.0 Local Verified Checkpoint (2026-12-29 — ready for review)
Version bumped to `0.7.0` with all local changes left uncommitted for review:
- Added `type` aliases, `char`/`b'...'` literals, struct field shorthand, `impl Trait` parameters, `&str` `==`/`!=` and `match` on strings, and nested record projection out of `&Record`.
- Added `Op::Exit` (exit `101`), `assert!`/`assert_eq!`/`assert_ne!`/`panic!`/`todo!`/`unreachable!`, `#[test]` parsing, and zero-linker native `blitz test [FILE.rs | filter]`.
- Added dynamic heap `Vec<T>`, `vec![...]` / `vec![v; n]`, and owned `String` across Windows PE64, Linux ELF64, and ARM64 VM.
- Added full `f32`/`f64` C ABI FFI (Linux SysV `xmm0..xmm7` verified bidirectionally with `gcc`; Windows Win64 `xmm0..xmm3` + multi-DLL PE64 verified against `ucrtbase.dll` `sqrt`/`pow`/`fabs`).
- Added multi-crate local `[dependencies]` path resolution in `Blitz.toml` across `check`/`build`/`run`/`release`/`test`, plus `examples/native/full_demo.rs`.
- Verified 387/387 tests on Linux x86-64 (WSL2) and 169/169 tests on Windows x86-64 (zero warnings, zero failures), release builds `blitz 0.7.0` on both platforms, native `full_demo.rs` run & `blitz test` in 3.75–6.02 ms, and `showcase.rs` benchmarks (52.7x–88.8x faster compile than `rustc -O`).

### v0.8.0 Local Verified Checkpoint (2026-12-29 — ready for review)
Version bumped to `0.8.0` with all local changes left uncommitted for review:
- Added `line:col (byte N)` caret (`^`) source diagnostics, `?` propagation on `Option<T>`/`Result<T, E>`, and `#[derive(Clone, Copy, PartialEq, Eq)]` for structs and unit enums.
- Added built-in `Drop` trait and automatic LIFO RAII cleanup on scope exit, early return, `break`, `continue`, and loop iterations for user types and built-in `Vec<T>`, `String`, and `HashMap<K, V>`.
- Added `Vec<T>` indexing (`v[i]`, `v[i] = x`), `for x in &v` / `for x in arr`, `format!("...", args...) -> String`, and built-in generic `HashMap<K, V>` (scalar + FNV-1a `&str` keys, growth/rehash, tombstones, RAII drop).
- Added zero-linker OS file I/O (`fs::write`, `fs::exists`, `fs::read_to_string`) and CLI args (`env::arg_count`, `env::arg`) on Linux x86-64 (syscalls + `/proc/self/cmdline`) and Windows x86-64 PE64 (`KERNEL32.dll` IAT), plus comprehensive cross-platform tests in `tests/v08_stdlib_raii.rs`.
- Verified 392/392 tests on Linux x86-64 (WSL2) and 174/174 tests on Windows x86-64 (zero warnings, zero failures), release builds `blitz 0.8.0` on both platforms, native `full_demo.rs` run (6.88–7.75 ms) & `blitz test` (6.03–6.83 ms, 1/1 passed), and `showcase.rs` benchmarks (38.0x–80.6x faster compile than `rustc -O`).

### v0.9.0 Local Verified Checkpoint (2026-12-29 — Tier 2 complete, ready for review)
Version bumped to `0.9.0` with all local changes left uncommitted for review:
- Upgraded `src/optimizer.rs` with leaf function inlining (`optimize`), intra-procedural `optimize_procedures` for relocatable objects, copy propagation, constant comparison/branch folding, fallthrough jump elimination, intra-block CSE, and LICM.
- Added loop-weighted linear-scan register allocation (`r12..r15`) to `compile_wide` in `src/native.rs`, shrinking generated executables (`showcase.rs`: 2,560 B PE64 / 5,344 B ELF64).
- Added zero-dependency Windows PE/COFF `.obj` and standard `ar` static library `.a`/`.lib` emitters (`src/coff.rs`, `--emit coff|elf-obj|object|archive|lib`), verified live by linking a Blitz `.a` archive into C with `gcc` on Linux x86-64.
- Added zero-dependency WebAssembly 1.0 (`wasm32`) backend + built-in Wasm decoder/interpreter (`src/wasm.rs`, `blitz wasm`, `blitz vm-wasm`, `--emit wasm`, `blitz doctor` self-test).
- Added `&dyn Trait` dynamic dispatch across x86-64, ARM64 VM, and Wasm32, `self.field.method()` parsing, and `#[repr(C)]` <=8-byte struct-by-value C ABI FFI (verified bidirectionally with `gcc` on Linux x86-64).
- Verified 402/402 tests on Linux x86-64 (WSL2) and 184/184 tests on Windows x86-64 (zero warnings, zero failures), release builds `blitz 0.9.0` on both platforms, `blitz doctor`, `blitz wasm`/`vm-wasm`, and `showcase.rs` benchmarks (56.7x–65.9x faster compile than `rustc -O`).

### v1.0.0 Local Verified Checkpoint (2026-12-29 — Tier 3 complete, ready for review)
Version bumped to `1.0.0` with all local changes left uncommitted for review:
- Added `#[cfg(...)]` (items & statements, `#[test]` gated on `cfg(test)`), `cfg!(...)`, `env!("...")`, and `include_str!("...")` (with `$OUT_DIR/` support) in `src/frontend.rs`, plus full CFG reachability BFS in `src/optimizer.rs`.
- Added pure-Rust SemVer resolver, local/remote/git package registry, SHA-256 directory checksums, deterministic `Blitz.lock` with `--locked`/`--offline` tamper detection, and `blitz tree` / `blitz lock` in `src/registry.rs`.
- Added `[workspace]` topological multi-member orchestration (`-p <pkg>`), `[features]` (`--features`, `--no-default-features`, `--all-features`), native-first `build.rs` execution (`OUT_DIR`, `cargo:rustc-cfg`, `cargo:rustc-env`, `cargo:rerun-if-changed`), and a native incremental SHA-256 build cache (`target/blitz/cache/`) in `src/project.rs`.
- Added built-in `HashSet<T>`, native `env::var` (`GetEnvironmentVariableA` / `/proc/self/environ`), and native monotonic `Instant::now()` / `.elapsed_ns()` / `.elapsed_ms()` (`GetTickCount64` / `clock_gettime`).
- Verified 410/410 tests on Linux x86-64 (WSL2) and 192/192 tests on Windows x86-64 (zero warnings, zero failures), release builds `blitz 1.0.0` on both platforms, `blitz doctor` (x86-64 + ARM64 + Wasm32), `full_demo.rs`, `blitz wasm`/`vm-wasm`, and `showcase.rs` benchmarks (51.7x–73.6x faster compile than `rustc -O`).

### v1.1.0 Local Verified Checkpoint (2026-12-30 — all 4 post-v1.0.0 parity waves complete, ready for review)
Version bumped to `1.1.0` with all local changes left uncommitted for review:
- **Wave 1**: Added `src/macros.rs` (declarative `macro_rules!` with multi-arm matching, `$x:expr|ident|ty|lit|stmt|block|tt`, `$(...),*`/`+` repetitions), match guards & scalar bindings (`n if cond => ...`), labeled loops (`'outer: loop/while/for`, `break 'outer`, `continue 'outer` with RAII drops), and `#[derive(Default, Debug)]` + `{:?}` formatting.
- **Wave 2**: Generalized `Vec<T>` to arbitrary structs, tuples, unit enums, and tagged data enums; added chained `.field` access (`pts[0].x`), first-class `&[T]` slices (`as_slice`, `&v[a..b]`, `s[i]`, `for x in s`), and functional `VecIter<T>` pipelines (`iter().filter().map().fold()/.sum()/.collect()/.any()/.all()/.count()` with inferred closure parameters).
- **Wave 3**: Added WASI (`wasm32-wasip1`) compilation & built-in WASI VM execution (`blitz wasm --wasi`, `blitz vm-wasm`, `--emit wasi`), macOS Mach-O 64-bit relocatable object emitter (`src/macho.rs`, `--emit macho` & `--emit macho-arm64`), and DWARF v4 `.debug_info`/`.debug_abbrev`/`.debug_str`/`.debug_line` emission in Linux ELF64 (`--emit elf-debug` / `-g`, verified live with `readelf` on Linux).
- **Wave 4**: Added zero-linker native `io::read_line`/`io::read_stdin`, `fs::remove_file`, `fs::create_dir`/`fs::create_dir_all`, and `process::exec`/`Command::new(...).arg(...).status()` across Linux x86-64 syscalls and Windows PE64 `KERNEL32.dll` IAT; native `Cargo.toml` parsing (`blitz --fast build|run|test|check|tree|lock` without `Blitz.toml`); and official crates.io Sparse Registry Index support (`BLITZ_SPARSE_INDEX` + `index.crates.io` NDJSON + yanked filtering + transitive normal deps + tarball SHA-256 `cksum` verification).
- Verified **417/417 tests** on Linux x86-64 (WSL2) and **199/199 tests** on Windows x86-64 (zero warnings, zero failures), release binaries `blitz 1.1.0` on both platforms, `blitz doctor`, `full_demo.rs`, `test`, and `bench showcase.rs`.

### v1.2.0 Local Verified Checkpoint (2026-12-30 — systems stdlib, atomics, OS threads, TCP, `const fn` & Cargo parity complete, ready for review)
Version bumped to `1.2.0` with all local changes left uncommitted for review:
- **Language A**: Range patterns (`0..=9`, `10..20`), struct destructuring in `let` & `match` (plus `mut` match bindings), `FnMut` closures (`move` + non-`move` stack-ref via `$addr_of` + `VecIter::for_each`), and bare function items passed as values (`v.iter().map(double)`, `apply(double, 21)`).
- **Language B**: 16 rich `String` stdlib methods (`.trim`, `.starts_with`, `.ends_with`, `.contains`, `.find`, `.substr`, `.replace`, `.to_uppercase`, `.to_lowercase`, `.parse_i64`, `.parse_i32`, `.split_count`, `.split_nth`, `.clone`, `.eq`, `.byte_at`), `const fn` compile-time evaluator (`src/module_constants.rs`), trait operator overloading (`Add`/`Sub`/`Mul`/`Div`), and `#[derive(PartialOrd, Ord)]`.
- **Systems Stdlib, Hardware Atomics, OS Threads & TCP**: Unified `Op::SysCallOp` + `Op::FnAddr`, least-privilege PE64 IAT pruning (`src/pe.rs`), `thread::sleep_ms`, `fs::remove_dir`/`rename`, `env::current_dir`, live pipe `Command::output() -> Output { status, stdout }`, hardware x86-64 `AtomicI64` (`lfence`/`xchg`/`lock xadd`/`lock cmpxchg`), zero-libc OS threads (`thread::spawn` + `JoinHandle::join` via Linux `SYS_clone`+`SYS_futex` and Windows `CreateThread`+`WaitForSingleObject`), and zero-linker TCP sockets (`TcpListener`, `TcpStream`, raw Linux sockets / Windows `WS2_32.dll`).
- **Cargo Ecosystem Parity**: `blitz add` / `blitz remove`, native `tests/*.rs` integration test auto-discovery in `blitz test`, and `[workspace.dependencies]` inheritance (`dep = { workspace = true }`).
- Verified **422/422 tests** on Linux x86-64 (WSL2) and **204/204 tests** on Windows x86-64 (zero warnings, zero failures), release binaries `blitz 1.2.0` on both platforms, `blitz doctor`, `full_demo.rs`, `test`, and `bench showcase.rs` (2,560 B PE64 / 5,344 B ELF64).
