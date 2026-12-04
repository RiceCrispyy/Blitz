# Loop-entry Box ownership increment — Linux x86-64

Verified against live baseline `9c309d8` and the offline Rust 1.85.1 toolchain.

The baseline `loop_entry_box_conditional_replacement_x86` failed with
`conditional Box destruction of loop-entry owner unsupported`. The first
production correction failed with `conditional reinitialization of moved Box
unsupported`. The final correction permits loop-entry Box destruction only
when every supported loop backedge retains definite ownership in the original
slot; `continue` and `break` edges reject outstanding moved owners. Incoming
ownership is included as a zero-iteration predecessor. The finite ownership
status join remains distinct from exact owner-slot equality.

Two new inference tests cover zero/one/three iterations, conditional
reinitialization, continue and break, independent owners, and negative
borrow/use-after-move cases. Valid and invalid sources are compared with rustc.

All 119 library tests passed. The complete 163-test inference inventory
passed in seven batches of 25, 25, 25, 25, 25, 25 and 13 tests. Other seven
integration suites passed independently (53 tests), totaling 335 passing
regressions. Offline Cargo check passed. The release executable reports
`blitz 0.4.47`.

`native_syscall_trace.py` (from verification_logs/loop_ownership/) traced
actual Linux mmap/munmap calls. The native zero-iteration executable allocated
and freed one Box. The continue/break executable allocated and freed two.
Two-owner three-iteration executables compiled with debug and optimized Blitz
both allocated and freed four Boxes, matching individual live allocation
addresses including reuse after deallocation. Successful native syscall
accounting is not a general memory-safety proof.

Supported: loop-entry Box destruction followed by definite same-slot
reinitialization before normal backedges and supported control-flow exits.
Conservative limitation: movement of loop-entry owners without definite
restoration, conditional move paths needing generalized loop-exit ownership
states, and interprocedural consuming calls remain restricted. Complete
loop ownership/provenance convergence is not proved and the 128-pass
safeguard remains unchanged. Windows/ARM64 not newly verified.
