# Loop break-edge Box ownership verification

Accepted baseline: `010a610` (Blitz v0.4.47, 335 verified tests).

The new `loop_break_consumed_outer_box_exit_x86` regression initially failed at the production `Stmt::Break` check with `loop control edge carries consumed Box owner`. This was an overly conservative backedge requirement applied to a break edge. The test used the existing production compiler and compares accepted code with rustc on Linux x86-64. The corrected test passes for direct and conditional break-after-drop, zero-iteration reinitialization, independent owners, and nested loop exits. Two invalid use-after-move and destruction-while-borrowed programs are rejected by both compilers.

Production `src/ir.rs` now records owner states and uncertainty on explicit loop control edges. Continue edges still require definitely available loop-entry owners. Break edges feed a distinct exit join. The zero-iteration entry remains reachable, so any owner potentially consumed on a break is marked unavailable to static reads after the loop unless reinitialized. Its exact original storage slot remains associated with its runtime initialized-owner flag, enabling guarded cleanup without duplicate destruction. No runtime Box layout or owner-flag format changed.

The older `owned_box_lexical_scope_and_loop_cleanup` regression previously asserted that `drop(a); break; 42` must be rejected; that assertion was replaced with a genuinely invalid `drop(a); break; *a`. Its other ownership, scope and loop cleanup checks remain unchanged.

Full applicable regression results: 119 library, 164 inference (138 completed in initial timed-out run plus 26 independently executed tests), 22 native, 16 CLI, 7 differential, and 2 each for casts, compound, graph and IR = **336 passed**. Offline Cargo check and optimized release build passed; release executable reports `blitz 0.4.47`. No preexisting tests were skipped or suppressed.

Native Linux x86-64 `ptrace` syscall tracing (test-only script `verification_logs/loop_ownership/native_syscall_trace.py`) observed successful `mmap` and `munmap` pairs for the new break-drop case (1/1), zero-iteration reinitialization (2/2) and nested independent-owner case (2/2), with no invalid frees, double frees or outstanding traced allocations. These are concrete syscall observations, not a universal heap-safety proof.

Limitations: loop-entry owners on continue and ordinary backedges must still be definitely restored. The compiler conservatively rejects reads after a loop whenever a potentially consuming break can be taken, even if a literal runtime condition makes that branch unreachable. General path-sensitive loop exit reasoning, interprocedural consuming calls and fully finite combined provenance/ownership termination remain open. The 128-pass safeguard is retained. No ARM64 or Windows validation is claimed for this increment.
