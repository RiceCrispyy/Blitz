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
