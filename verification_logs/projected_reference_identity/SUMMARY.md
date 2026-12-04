# Projected aggregate reference identity verification

Base: d59fde94ba28d2b091d531a93624e2bb7fc27a4e
Version: 0.4.47 (not promoted)

Test-first: `projected_reborrow_creation_ids_ignore_unrelated_temporaries` failed before the production change: same storage origins 2 and 3 had address IDs (11,12) versus (15,16) after unrelated temporary allocations. After lexical aggregate leaf pointer reservation, the targeted test passed. `annotated_aggregate_borrow_sites_keep_distinct_stable_leaf_identities` passed for two record reference sites and one array reference site, six distinct pointers and origins.

Final verification: `cargo check --locked --offline` passed; library 91, inference 145 (131 before command timeout, remaining 14 tested individually), native 22, CLI 16, differential 7, casts 2, compound 2, graph 2, IR 2; total 289/289. `cargo build --release --locked --offline` passed, release executable reports `blitz 0.4.47`.

Diagnostic replay (`BLITZ_PROVENANCE_DIAGNOSTICS=1`): nested-loop example executed three independent compilations, each recording six replay passes (including nested), with lowering times 2.778, 1.898 and 1.777 ms. Per-pass data includes unique reference/storage origins, parent relations, interned synthetic join tokens, complete materialized facts and newly joined facts. These metrics do NOT establish a finite replay-wide fact universe.

Design: only statically shaped **annotated** lexical aggregate reference borrows reserve one pointer ID per leaf before expression temporaries. Other aggregate borrow forms continue through existing dynamic identity assignment. Reference metadata, field offsets and interning remain unchanged. The existing 128-pass convergence safeguard is retained. No Windows or physical ARM64 runs are claimed.
