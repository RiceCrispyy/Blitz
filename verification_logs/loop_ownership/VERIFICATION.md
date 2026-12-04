# Loop-local conditional Box ownership verification

Base: 277418c399e70d0f81de090bd1cb6b1268a7e3f6 (Blitz 0.4.47, 331 tests).

## Production changes

- `src/ir.rs`: conditional lowering now restores the incoming Box bindings
  before lowering the else branch, as it already restores scalar/aggregate
  binding scope. This prevents ownership consumed in the first arm from
  incorrectly contaminating the second arm.
- Runtime drop flags already initialized at lexical Box declarations are now
  used to merge conditional consumption of *loop-local* owners. The exact
  allocation slot remains separate from the finite ownership may-state.
- Loop-entry owners remain conservatively protected: their conditional
  consumption still needs a dedicated loop-header ownership join.
- Loop-local conditional-uncertainty keys are pruned at lexical scope exit;
  outer binding uncertainty is retained.
- Access through a conditionally consumed Box now yields a specific error.
- `src/ir.rs` library regression verifies acceptance of valid loop-local
  conditional drop and rejection of read-after-potential-drop.
- `tests/inference.rs` executes zero/one/three iterations and normal,
  continue, and break control-flow paths under both native modes and rustc.
  Negative checks cover potentially destroyed owners and active borrows.

## Executed verification

- Baseline targeted regression: failed (compiler rejected valid program with
  `conditional Box destruction across loop unsupported`). Captured in baseline.log.
- Corrected targeted regression: passed.
- Library: 119/119.
- Inference: 161/161 across 5 exact-match batches (40,40,40,40,1); the
  earlier full command timed out after 138 completed tests and the remaining
  23 were executed individually. Final batches reflect the final production
  source, after the diagnostic improvement.
- Native: 22/22; CLI: 16/16; differential: 7/7; casts, compound, graph,
  IR: 2/2 each. Total: 333/333.
- `cargo check --locked --offline`: passed.
- `cargo build --locked --offline --release`: passed. Executable version:
  `blitz 0.4.47`.

## Native syscall accounting

Test-only `native_syscall_trace.py` uses Linux x86-64 `ptrace(PTRACE_SYSCALL)`
with `PTRACE_O_TRACESYSGOOD` to observe *executed* `mmap` (syscall 9) and
`munmap` (syscall 11) calls. Registers are read at syscall entry and exit;
allocation addresses are correlated with successful unmaps. This checks
concrete addresses, not only process exit values or lowered-IR operations.
It does not alter Blitz native code generation or the test binary's behavior.

- Zero loop iterations: 0 allocations / 0 frees.
- One iteration with two independent owners: 2 allocations / 2 frees.
- Three iterations with two independent owners: 6 allocations / 6 frees.
- Three iterations with early continue and break: 3 allocations / 3 frees.
- Three iterations with conditional destruction and replacement allocation:
  6 allocations / 6 frees.
- Every traced execution returned 42, without an unrecognized free, repeated
  unmap of a still-freed instance, or remaining live allocation.
- Actual OS address reuse after successful unmap is expected and is tracked as
  a new concrete allocation generation.

Limitations: trace observes syscall events only for the traced executable,
not external Rust destructor side effects or non-mmap allocators. It requires
Linux ptrace access; not a general memory-safety proof. The standalone trace
script initially encountered `OSError: [Errno 14] Bad address` because the
`ctypes` ptrace argument types defaulted to 32-bit integers. Correcting the
`argtypes` enabled successful native syscall verification.

## Outstanding

Loop-entry Box consumption/transfer across backedges, conditional ownership
joins across break/continue involving outer owners, complete path-sensitive
ownership-state dataflow, recursive parent-loan bounds, and complete finite
heap-instance abstraction remain unproven or unsupported. The 128-pass
convergence safeguard remains unchanged. Windows and physical ARM64 execution
were not verified in this increment.

The loop-only provenance snapshot has no live reference/parent loan facts; do
not use it as evidence of nontrivial parent ancestry convergence.
