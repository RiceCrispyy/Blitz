# Inferred aggregate reference lexical identities

Baseline (dfc0bdf) targeted regression failed: equivalent two-record borrow sites produced Address (id,base) tuples [(18,2),(19,3),(20,5),(21,6)] vs [(22,2),(23,3),(24,5),(25,6)] after unrelated temporary allocation. Eight distinct pointer IDs appeared across the two lowerings, although four semantic borrow leaves existed.

Production implementation: infer widths of unannotated aggregate borrows from preceding lexical declarations, scope conditionals/loops independently, and use existing aggregate_borrow_slots. After correction equivalent lowerings reuse four identities. The second regression covers two arrays (including a shadowed declaration) and a record; six lexical borrow leaf IDs remain distinct and identical across both lowering orders (six rather than twelve observed pointer IDs).

Verification: cargo check --locked --offline passed; library 93/93, inference 145/145 (127 in timed-out initial batch, 18 reexecuted individually with --exact), native 22/22, cli 16/16, differential 7/7, casts 2/2, compound 2/2, graph 2/2, ir 2/2: 291/291. Cargo optimized release passed and target/release/blitz --version reports blitz 0.4.47.

BLITZ_PROVENANCE_DIAGNOSTICS=1 on canonical_nested_projected_loop_edges_x86: inner loop example has storage=2, reference=2, parent=0, join=3, facts=3; new facts across inner passes 2,1,0; outer passes 3,0. These are per-state counts in the existing implementation, not cumulative unique allocations. The regression exercises three scenarios; diagnostic output contains repeated measurements. They do not prove complete finite convergence. Existing 128-pass safeguard retained.

Scope: inferred aggregate borrows of lexically known named record/array declarations; dynamic projection and call-site temporary identity stability remain separate milestones. Existing ABI, lifetime and ownership behavior preserved by regression evidence.
