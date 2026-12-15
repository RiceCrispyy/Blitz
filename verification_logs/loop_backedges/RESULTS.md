# Generalized loop-backedge Box ownership — 2026-12-15

Baseline: sanitized main `f7713edaaa51c47b6672cf72bad9a9e55567132c`, Rust/Cargo 1.85.1, Blitz 0.4.47. The sanitized checkpoint represents the recovered 336-test lineage, not the unavailable 344/346-test checkpoints.

## Production changes

Join explicit continue and normal backedges into the finite loop-header ownership domain; replay from the same allocation state and materialize the converged owner states before evaluating the condition. The condition-false and break edges feed the exit. Each reachable predecessor must match the lexical owner slot. A mixed available/moved state retains the pointer slot and requires an initialized-owner flag, but source reads, borrows and moves require definite availability. Reinitialization clears uncertainty. Conditional statement joins now use reachable predecessor uncertainty, rather than inferring availability solely from physical slot presence. Existing reference provenance joins, borrow checks and the 128-pass safeguard remain unchanged. Generalized protected consuming calls are outside this increment.

## Regression-first verification

The final new integration test file on the unmodified baseline failed `loop_carried_consumption_and_reinitialization` with `loop control edge carries consumed Box owner`; the negative test passed. The corrected implementation passes both tests. Nine valid programs at counts 0, 1 and 3 match rustc with exit 42, and execute on optimized/unoptimized native Linux x86-64 plus ARM64 raw and ELF VM. Seven invalid programs are rejected by Blitz and rustc with Rust ownership diagnostics (E0382 or E0505). The old balanced conditional drop followed by break case is valid Rust and returned 42 with rustc; that exact program is now positive coverage, and the historical negative test checks an invalid post-break dereference instead.

The optional existing ptrace harness verified 54 distinct native executions: 186 successful allocations, 186 matching frees, no outstanding addresses, no invalid/double frees. An initial all-cases trace command timed out; the three complete bounded trace batches passed.

## Full verification

| Suite | Passed |
|---|---:|
| lib | 119 |
| inference (six distinct batches) | 164 |
| native | 22 |
| cli | 16 |
| differential | 7 |
| casts | 2 |
| compound | 2 |
| graph | 2 |
| ir | 2 |
| loop_ownership | 2 |
| **Total** | **338** |

All 336 original test identities remain; two new distinct tests were added. One legacy acceptance expectation was corrected as documented above, with its valid program preserved. Offline check and optimized release passed; executable reports `blitz 0.4.47`. Physical ARM64 hardware and Windows are unverified.

Reproduce from the repository root with Rust 1.85.1:

```sh
cargo check --locked --offline
cargo test --locked --offline -- --list
cargo test --locked --offline -- --test-threads=1
for cases in 0,1,2 3,4,5 6,7,8; do
  BLITZ_TRACE_LOOP_OWNERSHIP=$cases cargo test --locked --offline --test loop_ownership -- --test-threads=1 --nocapture
done
cargo build --locked --release --offline
target/release/blitz --version
```

If a combined test command exceeds execution limits, enumerate tests and run the same distinct identities in bounded batches.
