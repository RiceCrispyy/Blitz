# Blitz dynamic-storage and parent-loan audit — local increment

## Verified implementation boundary

`Lowerer::owned_value` and `Lowerer::aggregate_box_value` emit `Op::HeapAlloc` for supported `Box::new` calls. Previously the instruction ID was taken from `Lowerer::assign` after evaluating the initializer, making it dependent on unrelated preceding SSA temporaries. `heap_allocation_slots` now reserves a lexical instruction ID for direct `Box::new` local declarations, using `visit_local_declarations` and the existing function-wide `next_id` reservation space. `heap_allocation_identity` consumes that reserved ID and falls back to fresh SSA ID for call sites without reservations. This is *not* an allocation-site heap-alias abstraction: each dynamic execution still runs `Op::HeapAlloc` and obtains a fresh runtime address. The compiler continues tracking owned Box values by owning slots and existing move/drop logic.

Baseline executable regression: two independent heap-allocating declarations emitted IDs `[2,5]` versus `[6,9]` when an unrelated initializer changed. Corrected regression passes; the distinct instruction sites remain distinguishable. Native x86-64 optimized/unoptimized and rustc return 42 for independently live objects. The same lexical `Box::new` instruction executes on two loop iterations and remains a distinct dynamic allocation at runtime. Both compilers reject dropping a borrowed object.

`JoinLoanIdentities::identity` interns `LoanFact = (storage origin, optional opaque parent name/mutability, optional projection byte offset)` into a shared `BTreeMap`. An executable transfer-level test repeats three distinct facts (including cyclic-named metadata) 512 times in reverse order and observes a constant table of three tokens. This establishes stability for an identical finite input set, not a proof that recursive production transfers always produce a finite set of parent names. Production ancestry/cycle validation remains unchanged.

## Abstract-domain obligations and unresolved paths

| Component | Construction, order and transfer | Unresolved bound |
|---|---|---|
| Lexically reserved local, aggregate, borrow, call and direct heap-allocation instruction IDs | Finite AST sites, immutable lookup IDs; equality of numbers reserved per function; control-flow replay shares reservations | Dynamic object *instances* cannot be identified solely by instruction ID |
| Physical heap addresses | `Op::HeapAlloc` at runtime; mutable ownership and frees tracked separately | Runtime allocations at a lexical site can be simultaneously live; a finite alias abstraction needs ownership-aware recency or conservative may-alias grouping |
| `ProvenanceFacts` | Ordered set of complete loan tuples, ordered by subset inclusion, join by union | Fact universe depends on bounded parent identities, storage origins, and projection possibilities |
| `JoinLoanIdentities` | Equality on complete `LoanFact`; insertion into function-scoped deterministic map; stable on identical repeated facts | Parent names may reference previously generated identities, so an independently bounded finite set of semantic parent sites is not yet proven |
| Lifetime reservations | Existing origin-specific parent/offset maps, and unknown ranges treated conservatively | Needs an independent complete finite range/lifetime domain and transfer monotonicity proof |
| Reassignment/loop/control-flow | Join + kill/replace transfers and replay until canonical state equality | Whole analysis transfer monotonicity and finite domain height remain unproven; 128-pass rejection remains active |

No abstract identities have been collapsed based on source site alone; no new dynamic Box ownership behavior or overlap acceptance has been introduced. The change stabilizes **instruction identity** and leaves concrete heap allocation semantics untouched. Existing Box assignment, boxed return expressions, and synthesized heap allocation expressions outside direct lexical declaration remain separate audit targets.

## Measured diagnostics

`loop_distinct_signature_parents_x86` recorded three equivalent runs with two passes each: current storage 5, reference 3, parent relationships 14, join identities 5, complete facts 7, new facts 4 then 0, cumulative unique SSA 12 then 12, SSA allocation events 12 then 20. `heap_allocation_site_repeats_distinct_dynamic_instances_x86` recorded one pass, no parent relationships in that snapshot; cumulative SSA 17 and 17 allocation events. These are separate example measurements, not global convergence bounds.

## Verification

`cargo check --locked --offline`: passed. `cargo build --release --locked --offline`: passed. Nine regression suites: library 108, inference 155, native 22, CLI 16, differential 7, casts/compound/graph/IR 2 each = 316. The final inference combined command timed out after 136 reported passing tests; the remaining 19 were run individually with `--exact` and passed. The optimized release executable reports `blitz 0.4.47`. Target platform for new execution tests: Linux x86-64; no new ARM64 or BlitzVM backend work. Existing 128-pass safeguard unchanged.
