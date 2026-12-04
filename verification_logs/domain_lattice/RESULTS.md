# Results — Provenance lattice join and production loop transfer

Starting commit: ff5665d, Blitz 0.4.47.

- Targeted original join-law unit test, run before production change: passed.
- Targeted join-law test after production change: passed.
- Targeted monotone loop-transfer test against actual `retain_loop_join_alternatives` / `loop_predecessor_origins`: passed.
- `cargo check --locked --offline`: passed.
- Tests: 113 lib, 157 inference, 22 native, 16 cli, 7 differential, 2 casts, 2 compound, 2 graph, 2 ir = **323 passing**, zero failures.
- The combined inference command timed out after 139 passing tests; 18 identified remaining tests subsequently ran individually and passed. Logs `inference.log` and `inference_remaining.log` preserve evidence.
- `cargo build --locked --offline --release`: passed, 13.62s, 450216 KB peak RSS; `target/release/blitz --version` = `blitz 0.4.47`.
- Parent-heavy diagnostics: 3 executions, 2 passes each; newly introduced facts 4 then 0; 14 live parent relationships; 5 synthetic join tokens; 7 complete facts; 12 unique SSA identities; 12 then 20 allocation events. See `parent_diagnostics.log`.
- Identity universe and complete-analysis monotonicity still unproven. Preserve 128-pass safeguard.
