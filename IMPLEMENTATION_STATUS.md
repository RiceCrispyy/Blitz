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
