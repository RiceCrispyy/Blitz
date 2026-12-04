# Runtime-indexed aggregate-reference projection: verified increment

Baseline: `641a9067d6298ce527b1d4834c7334c11bfd7b59`, Blitz 0.4.47.

## Supported-language boundary

`let x = r[i]`, where `r` is a shared aggregate array reference and `i` is a runtime `usize`, is already supported. This is a **value read through a dynamically selected pointer**, not the creation of a long-lived scalar reference loan. The frontend rejects `let x = &array[i]` or `&mut array[i]` for variable `i` with `borrow index must be constant`; this increment preserves that rejection. No dynamic mutable loan aliasing behavior is being claimed.

## Test-first evidence and source changes

- `dynamic_index_projection_site_ignores_temporary_allocation_order`: before the correction, a selected pointer-producing `IndexedLoad` had ID 22 versus 26 when unrelated arithmetic temporaries preceded the same projection. The original implementation failed with exit code 101 (`dynamic_identity_baseline.log`).
- The selected internal pointer ID now comes from a lexically reserved `Stmt::Let` / `Stmt::LetMut` use-site entry (`dynamic_projection_slots`) when a supported runtime `Expr::Index` is lowered. The selection is independent of preceding temporary lowering. The selection's bounds-check operation remains independent, and storage-origin/field-loan policy is not relaxed.
- `distinct_dynamic_projection_sites_keep_distinct_lexical_ids` verifies that two independent dynamic selection sites remain distinguishable under changed temporary order. A further baseline-failing test, `nested_dynamic_projection_uses_distinct_internal_pointer_slots`, exposed a duplicate SSA ID when a dynamic index itself used a dynamic borrowed-array projection (three unique IDs across four indexed-load operations). The production correction suspends the outer reserved identity during nested index evaluation and restores it afterward. Both the test and native differential nested-index case then passed.
- `dynamic_indexed_scalar_borrow_is_explicitly_unsupported` verifies the frontend safety boundary and that constant `&array[1]` borrowing remains supported.
- `dynamic_aggregate_reference_index_native_x86` runs six positive variants (simple runtime selection, conditional index, repeated loop selection, nested 2D projection, two independent shared array references, nested runtime index selection). Optimized/unoptimized Blitz native Linux x86-64 and rustc all return 42. No ARM64/BlitzVM feature expansion.

## Regression verification

- `cargo check --locked --offline`: passed (`check.log`).
- Library: 97/97 (`lib.log`).
- Inference: 146/146, split into four disjoint batches (37,37,37,35); `inference_batch_0.log` through `inference_batch_3.log` confirm successful complete coverage. An earlier combined inference command timed out after 143 passes; its remaining three were separately verified before the final four batches.
- Native: 22/22; CLI: 16/16; differential: 7/7; casts/compound/graph/IR: 2/2 each. Evidence in named `.log` files.
- `bounded_raw_pointer_offsets` and the new targeted native differential test: separately passed.
- Total: **296/296** (97+146+22+16+7+2+2+2+2).
- Optimized `cargo build --locked --offline --release`: passed, executable version `blitz 0.4.47`.

## Provenance diagnostic measurements

Instrumentation enabled by `BLITZ_PROVENANCE_DIAGNOSTICS`; state counts and cumulative observed counts are separate, and the new `cumulative_ssa` / `allocation_events` counters distinguish unique SSA IDs observed from repeated `assign()` events. Pre-reserved lexical slots are not part of the `cumulative_ssa` counter.

- `loop_header_signature_conflicts_x86` produced a two-pass sample with current state `(storage=5, reference=3, parent=14, join=5, facts=7)`, `new_facts=4,0`; cumulative observed counts stayed at `(5,3,14,5,7)`. `cumulative_ssa=16` stayed constant while `allocation_events` increased from 16 to 26. This confirms replay can reissue allocation calls without increasing distinct numeric IDs or facts in that example.
- `canonical_nested_projected_loop_edges_x86` includes inner passes with `new_facts=2,1,0` and outer passes with `new_facts=3,0`; current `(storage=2, reference=2, parent=0, join=3, facts=3)`, cumulative observed facts 3; cumulative SSA count initially 42 and after an outer step 44, while allocation events grow through repeated lowering.

The diagnostic counters describe facts seen at traced loop joins and SSA IDs assigned during the traced compilation. They are not a proof that the complete program-wide fact universe is finite, nor a complete count of all stable lexical reservations. The 128-pass safeguard remains unchanged.

## Execution notes and limitations

The first native test attempt failed because the test source contained only `answer()` and `native::executable` requires a `main()` entry; the test was repaired and passed. The first direct inference test binary batch failed because `rustc` was missing from `PATH`; restoring the existing toolchain path (not reinstalling the toolchain) made all four batches pass. A diagnostic edit script had a Python `SyntaxError` before writing any bytes; the corrected smaller script compiled and passed. No tests were suppressed.

An additional nested dynamic-index native case was added and verified against rustc. The main outstanding work is true runtime-indexed scalar `&array[i]` reborrow support with conservative origin/alias/lifetime tracking, plus separate call-site temporary loan identity work. Native array layout, ownership restrictions, `ProvenanceFacts`, `JoinLoanIdentities` and 128-pass replay safeguard are preserved. Windows native execution remains unverified.
