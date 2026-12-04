# Finite ownership-state join — observed verification

Starting commit: f89d67b. Existing suite: 323 tests.

Production changes: `src/ir.rs` adds `OwnerStatus` and `OwnershipState` as a finite powerset domain with explicit subset order, union join and status transfer. `box_ownership_join` integrates into reachable conditional Box predecessor handling; a mixed Available/Moved state is still rejected. Exact predecessor `Box` pointer-slot and type agreement remains mandatory for two live predecessors, so available statuses do not conflate distinct instances. The compiler continues rejecting unsupported branch-dependent Box consumption. The existing provenance lattice, identity interning and 128-pass safeguard remain unchanged.

Domain: four concrete status tags (Uninitialized, Available, Moved, Destroyed) produce 16 sets, including empty/unreachable; maximal strict inclusion chain has five states. A fixed finite set of owner bindings yields a finite product. The production Box map presently records only Available versus Moved (the latter also represents dropped/consumed bindings); finer Uninitialized/Destroyed distinctions are modeled and property-tested but not yet tracked through every production statement. This is not a claim of full finite-domain convergence or path-sensitive drop correctness.

Properties: all 16 ownership subsets, all 16x16 join pairs and 16x16x16 associativity triples, together with monotonicity of Available-to-Moved/Destroyed transfer on every ordered state pair. Additional test proves predecessor-order independence, that both possible outcomes are retained, and that a terminating moved predecessor does not contaminate a live continuation.

Native differential: `finite_ownership_join_native_and_rustc` verifies both reachable paths destroying an owned Box, using optimized and unoptimized native x86-64 execution and rustc (exit 42). Negative Rust programs destroying then accessing an owner, conditionally destroying then accessing it, and destroying while borrowed are rejected by both compilers.

Executed final regression counts: library 115, inference 158 (four batches: 40/40/40/38), native 22, CLI 16, rustc differential 7, casts/compound/graph/IR 2 each = 326 tests, zero failures. `cargo check --locked --offline` passed. Optimized release build and executable version verified (`blitz 0.4.47`).

Provenance diagnostics on `loop_distinct_signature_parents_x86` showed two passes on each of three equivalent compilations. Pass one had 5 storage IDs, 3 reference IDs, 14 parent relationships, 5 synthetic join IDs, 7 complete facts, 4 new facts, 12 unique cumulative SSA IDs and 12 allocation events; pass two retained the same semantic counts, had 0 new facts, 12 cumulative unique SSA IDs and 20 allocation events. These snapshots do not prove the whole solver's termination.

Unresolved: production transfer of fine-grained Destroyed/Uninitialized ownership state, conditional runtime drop flags, summarized dynamic heap instances, complete parent-identity bounds, global transfer monotonicity, conditional Box consumption and Windows verification. Conservatively reject mixed branch availability; retain the 128-pass cap.
