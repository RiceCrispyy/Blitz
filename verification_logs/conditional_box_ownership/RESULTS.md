# Conditional Box ownership: execution evidence

Starting HEAD: `5e18801117574dee48c965b21280f53772e7c1df` (Blitz 0.4.47).

## Baseline (test first)

`cargo test --locked --offline --lib conditional_box_drop_preserves_path_specific_ownership` returned exit code 101 on the unchanged lowering path. A valid one-arm `drop(b)` conditional was rejected. The original trace appears in `baseline.log`.

## Production change

`src/ir.rs` now records a runtime initialized-owner bit for locally declared Boxes. Explicit destruction and moving an owner clear the bit; initialization/reassignment sets it. Scope cleanup emits a conditional `HeapFree`. The existing finite may-ownership domain detects a conditional available/moved join, and subsequent access to the potentially consumed binding is rejected. Exact storage slots remain independent. A fresh assignment after a may-move uses conditional cleanup before reinitializing. Branch-local owner state is not allowed to leak into the mutually exclusive sibling's analysis.

The new IR trace test interprets **actual emitted ownership operations** and independently verifies allocations and exactly-once frees for single-arm drops, nested conditionals, independently live owners, both-arm drops, early returns and conditional reassignments. This is IR-level destruction accounting, **not** a native kernel syscall or valgrind trace.

## Verified regression suites

| Suite | Actual result |
|---|---:|
| Library | 118/118 |
| Inference (eight individual exact-match batches) | 160/160 |
| Native | 22/22 |
| CLI | 16/16 |
| Differential | 7/7 |
| Casts | 2/2 |
| Compound | 2/2 |
| Graph | 2/2 |
| IR | 2/2 |
| **Total** | **331/331** |

`cargo check --locked --offline`: passed. `cargo build --locked --offline --release`: passed in 13.59 seconds; `target/release/blitz --version` reports `blitz 0.4.47`. Linux x86-64 native optimized/unoptimized executions and rustc differential comparisons passed for conditional drop, reassignment, branch-local move, call consumption, early return, and negative borrow/move cases. The first combined inference command timed out after 136 passing tests; all 160 tests were then executed in eight predetermined batches of 20. No timeout was counted as a passing test.

Three older assertions that treated valid one-arm Box consumption as unsupported were changed to *positive* assertions while keeping negative use-after-move and double-drop checks in those same tests. Test functions were preserved.

## Limits and correctness decisions

Conditional Box consumption via supported statement branches is enabled. Loop-carried conditional Box destruction involving protected outer bindings remains conservatively rejected pending explicit loop ownership joins. Branch-dependent Box consumption in expression-level conditions, especially where outer owned values are protected, remains restricted. Runtime state is tracked per owner binding, not as a complete finite heap-instance abstraction. Box parameter bindings without runtime owner bits remain conservatively unsupported for mixed conditional ownership. No complete combined provenance/ownership termination argument has been established; the existing 128-pass replay safeguard remains active. No native syscall-counting memory tool was run. Windows and physical ARM64 execution were not verified.
