# Loop projected-offset transfer and loop terminal-edge liveness

Baseline: `fe0f9cb` (previously unverified); compiler remains `0.4.47`.

## Observed implementation and regression

- `src/ir.rs` reifies each loop-reference join alternative with its own field byte offset on the `$aggregate$` / `$region$` synthetic keys, preserving offsets and parent reborrows across nested joins.
- New unit regression `nested_loop_join_keeps_each_projected_origin_offset` checks repeated provenance transfer and that unknown offset remains unknown.
- Full inference validation exposed a pre-existing failure of `loop_terminal_reference_rebinding_edges_x86` from `fe0f9cb`: `loop-carried reference binding missing from predecessor`. The cause was dropping loop-continuation references when a nested `if` arm terminated via `break` / `continue` before the edge snapshot.
- Corrected terminal-branch liveness: nested `if` arms inside a loop retain the enclosing continuation at their edge snapshots; non-loop terminal arms still omit unreachable continuation liveness. The pre-existing strict missing-binding check is unchanged.

## Verified execution, final corrected source

Toolchain restored locally from bundled Rust/Cargo 1.85.1 archives under `/mnt/data/blitz-toolchain/bin`. `cargo check --locked --offline` passed, all suites passed, and `cargo build --locked --offline --release` passed. `target/release/blitz --version` prints `blitz 0.4.47`.

- library: 63/63
- casts: 2/2
- CLI: 16/16
- compound: 2/2
- rustc differential: 7/7 (bounded individual test executions; combined run timed out)
- graph: 2/2
- inference: 106/106 (six bounded batches of 20/20/20/20/20/6)
- IR: 2/2
- native: 22/22

**Total: 222 passed, zero failed.** The corrected terminal-edge fixture passed explicitly and again within the full inference run. The combined differential run timed out; all seven tests passed in isolated reruns. No Windows native validation or general fixed-point Rust NLL claim.
