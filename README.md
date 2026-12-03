# Blitz v0.1.0

Standalone Rust compiler project in the bootstrap stage. Traditional compilation commands still use rustc/Cargo, while `blitz native` independently generates x86-64 ELF machine code for a restricted i32/() subset. Blitz also owns experimental caching, dependency discovery and parallel crate graph infrastructure.

## Build and test
Rust 1.85.1, Linux x86-64, native linker and sha256sum (cached mode).

```sh
cargo build --release --offline
cargo test --offline
cargo install --path . --offline
```

## Usage

```sh
blitz examples/hello.rs -o hello
blitz cached examples/hello.rs -o hello
blitz cached examples/hello.rs -o hello
blitz build --release
```

Cached mode automatically discovers rustc-reported modules and include resources using `--emit=dep-info`. It accepts optional `--input PATH` arguments for additional inputs. It runs discovery on every lookup and again after a successful cache miss; a hit skips code generation and linking, not all compiler processes. Unsupported dependency syntax or missing inputs fail closed; use normal direct compilation instead. No arbitrary rustc flags in cached mode. Cache format v2 invalidates old keys. Cache location defaults to `.blitz-cache` or `BLITZ_CACHE_DIR`. `BLITZ_RUSTC` and `BLITZ_CARGO` select transitional executables.

## Limitations
Experimental opt-in cache for trusted, fixed toolchain, linker, sysroot and system libraries. Clear cache when these change. Do not modify inputs concurrently or share an output path between builds. External inputs not reported by rustc must be explicitly declared. Symlink inputs and ambiguous dependency syntax may be rejected. Cache/output must be outside declared input directories. Corrupt entries require manual removal. Complete executables are cached, not separate crates or functions. Cargo project freshness is still managed by Cargo. Independent experimental frontend and backend exist, but full Rust projects still use the rustc/Cargo transitional integration. License pending.

## Verification
Rust 1.85.1: eight tests passed (two unit, six integration), offline release build succeeded. Small hello-world benchmark, median of five runs per mode: direct 114.3 ms, cold cached 176.7 ms, warm cached 38.7 ms. Not a general compiler performance claim.

## v0.0.4: independent crate graph (experimental)

Run `blitz graph examples/crate_graph/Blitzfile`. Each whitespace-separated line is `lib NAME SOURCE [DEPENDENCY ...]` or `bin NAME SOURCE [DEPENDENCY ...]`. Paths are relative to the manifest; spaces in manifest paths are not supported. All crates use edition 2024. The command prints the cached executable path; run that path to execute it. Artifacts are stored in `.blitz-graph` beside the manifest. Treat that directory as private, trusted and disposable. Remove it after changing the toolchain or external linker inputs. Do not edit sources during builds or run concurrent builds of the same manifest. No Cargo registry resolution, build scripts, proc macros, custom flags or parallel scheduling yet. Dependency discovery still invokes rustc on cache hits; only code generation and linking are skipped. Existing `build` remains Cargo-backed. Linux x86-64 tested only.

## v0.0.5: parallel graph scheduler

`blitz graph Blitzfile --jobs 4` builds dependency-ready crates concurrently. The default is the available CPU parallelism; `--jobs 1` is serial. Only transitive dependencies are passed to each rustc invocation, making search paths independent of completion order. Graph cache keys are version 2, so older graph artifacts are not reused. On failure, no new jobs are launched after the failure is observed; active jobs finish. Executable paths are printed in sorted crate order only on success.

Dependency discovery still invokes rustc on cache hits. SHA-256 still uses the external utility. Concurrent invocations against the same graph directory remain unsupported. Do not edit inputs during builds. External toolchain changes require clearing the cache.

## v0.0.6: backend selection

`blitz --backend llvm backend-probe` compiles a real object to verify availability.
`blitz --backend llvm graph Blitzfile --jobs 4` selects the default rustc backend explicitly.
`blitz --backend cranelift backend-probe` requests the experimental rustc Cranelift backend; it requires a compatible nightly compiler with that component installed. Set `BLITZ_RUSTC` to its compiler executable. The bundled stable 1.85.1 toolchain cannot run this backend. No silent fallback is performed. Backend selection applies to direct, cached and graph builds, not Cargo passthrough commands. `BLITZ_BACKEND` is included in existing environment-based cache fingerprints. Backend binaries and external toolchain inputs still must remain fixed or caches must be cleared. LLVM selection assumes a standard LLVM-default rustc distribution.

## v0.0.7: independent experimental frontend

`blitz lex examples/frontend/sample.rs` prints tokens with byte spans.
`blitz parse examples/frontend/sample.rs` prints an independent AST.
Supports a limited subset: functions, simple named types, parameters, initialized immutable locals, returns, calls, decimal integers and arithmetic. Comments may nest. This is not a Rust syntax validator or semantic checker; unsupported syntax is rejected, and some invalid Rust may parse. Existing compilation commands still use rustc. Cranelift remains unavailable (network DNS failure and missing compatible backend).

## v0.0.8: independent semantic checks and Blitz IR (experimental)

`blitz ir examples/frontend/sample.rs` parses Rust source using Blitz's own lexer and parser, validates a deliberately narrow subset, and prints typed, SSA-like linear instructions. Supported are `i32` function parameters/results, unit-returning functions, immutable integer locals, integer arithmetic, calls to functions defined in the same file (including forward references), explicit `return`, and final expressions. Detection includes unknown variables/functions, duplicate functions/parameters/bindings, unsupported types, mismatched return/argument types, incorrect call arity, out-of-range positive integer literals and unreachable code following a return.

This is **not** an independent native compiler yet: the `ir` command does not emit machine code or run the optimizer, and `blitz file.rs` still delegates code generation to rustc. The IR is linear and lacks control-flow blocks, ownership/lifetime tracking, integer overflow semantics, panic edges, arbitrary type support, and full Rust compatibility. The subset rejects legitimate Rust features including `mut`, block scopes, generics, and most literal types. The v0.0.8 checks should not be used as an authoritative validator for general Rust code.

Cranelift build from the current `rust-lang/rustc_codegen_cranelift` default branch requires nightly-2026-11-30 with rust-src, rustc-dev, llvm-tools, rustfmt. Our local 1.85.1 stable toolchain does not meet those requirements; direct Git clone is blocked by terminal DNS. The optional Cranelift backend is not yet operational.

## v0.0.9: Blitz native x86-64 machine code prototype (new)

This release adds **independent machine code generation** from the narrow Blitz IR subset, with a simple optimizer (checked constant folding and dead-code elimination), an x86-64 instruction encoder, ELF64 relocatable object writer (`.text`, `.rela.text`, `.symtab`, `.strtab`, `.shstrtab`), and standard System V AMD64 function calls with up to six integer parameters.

```sh
# Build Blitz itself using the bootstrap toolchain:
cargo build --release --offline
cargo test --offline

# Compile machine code directly with Blitz (no rustc invocation):
./target/release/blitz native examples/native/arithmetic.rs -o /tmp/blitz-arithmetic
/tmp/blitz-arithmetic
# exit status: 17

# Emit a relocatable ELF64 object without invoking rustc or a linker:
./target/release/blitz native examples/native/arithmetic.rs -o /tmp/blitz-arithmetic.o --emit object
readelf -r /tmp/blitz-arithmetic.o

# Inspect optimized IR:
./target/release/blitz optimize examples/native/arithmetic.rs
```

**Important restrictions:** The native backend only targets Linux x86-64, a linear `i32`/unit subset, and a narrow ABI. `fn main() -> i32` is a Blitz-only executable test convention, not a valid standard Rust main declaration. Code generation itself never calls rustc/LLVM/Cranelift; **executable linking still invokes the external system `cc` driver**, so the backend is not fully standalone. No Rust standard library, heap allocations, strings, control flow, generic types, traits, macros, borrowing, unwinding or external crate linkage is implemented. The optimizer uses checked arithmetic for compile-time folding and deliberately preserves potentially trapping division/modulo instructions. Runtime integer overflow checks and Rust panic behavior are not implemented, and Rust ABI/name mangling compatibility is not guaranteed. The `native` backend is an experimental compiler prototype, not suitable for production Rust code.

`blitz native` and the existing `blitz --backend llvm|cranelift` adapter are separate mechanisms; the latter still uses rustc. Existing cached and graph commands continue to use rustc for code generation. Cranelift remains unavailable in this local stable-toolchain environment.

### Real project: ContainerLabeling

The repository at https://github.com/apimentel-blp/ContainerLabeling was inspected through the GitHub connector. It has a Rust GUI app (`RustLabelApp`) and separate core crate (`RustLabelCore`), with Cargo dependencies, a build script, a bundled native SQLite library and proc macros. The **complete repo was not cloned or built locally** due network access restrictions; current Blitz native frontend does not support it. See [the compatibility audit](docs/containerlabeling-compatibility.md) for the concrete dependency findings and a reproducible future benchmark plan.

## v0.1.0: Direct executable generation

`blitz native SOURCE.rs -o OUTPUT` now writes a static Linux x86-64 ELF executable directly, resolving internal call relocations and emitting a syscall entry stub. No rustc, cc, ld, libc or dynamic loader is needed during this compilation path. `--emit object` still produces relocatable ELF objects. The executable has a fixed load address, no section table, and a non-executable stack. This is a restricted experimental i32/unit language subset, not full Rust; arithmetic overflow and traps do not yet implement full Rust semantics. The existing hybrid build/cache commands remain unchanged. ContainerLabeling remains a future integration target, not a verified build.

### v0.1.1: conditional expressions

The native subset supports `bool`, Boolean literals, Boolean parameters/returns and bindings, integer comparisons (`==`, `!=`, `<`, `<=`, `>`, `>=`), Boolean equality, and `if condition { expression } else { expression }`. Branches are lazy and must have matching types. Branch results use a shared stack slot; the IR is no longer strictly SSA. The linear optimizer is conservatively disabled for procedures containing comparisons or branches. Loops, mutation, logical operators, and statements inside conditional arms remain unsupported. The experimental integer-returning `main` convention is unchanged.

```
blitz native examples/native/conditional.rs -o /tmp/blitz-cond
/tmp/blitz-cond; echo $? # 33
```

### v0.1.2: mutable variables and while loops

The independent frontend accepts initialized `let mut` bindings, simple assignments,
and `while` statements (including nested loops and explicit returns). Conditions must
be Boolean; assignments must target a mutable local of the same type. Loop-local
bindings are scoped to the body, and may shadow outer bindings. Mutable reads are
copied into temporary values so later assignments cannot change earlier snapshots.
The existing native branch encoder handles backward jumps. Optimization is disabled
for procedures with copies or control flow until a suitable data-flow pass exists.

```sh
cargo build --release --offline
./target/release/blitz native examples/native/loops.rs -o /tmp/blitz-loops
/tmp/blitz-loops
 echo $? # 55
```

Still unsupported: `break`, `continue`, `loop`, `for`, mutable parameters, same-scope
shadowing, arbitrary statement blocks in `if` expressions, and full Rust semantics.
The integer-returning `main` is a Blitz-specific experimental convention.
Native output is Linux x86-64 only. ContainerLabeling has not been built.

### v0.1.3: conservative register allocation

Straight-line leaf functions now use linear-scan allocation of r10d/r11d for
non-overlapping IR value lifetimes. Values that do not fit retain stack slots.
Functions containing calls, mutable copies or branches retain the previous stack
backend. The two registers are caller-saved and separate from arithmetic scratch
and argument registers. Stack slots are not yet compacted.

Measured on Linux x86-64 with the same source and CLI optimization settings:
`fn calc(a:i32,b:i32)->i32{let x=a+b;let y=a-b;x*y+3} fn main()->i32{calc(9,4)}`.
The v0.1.2 executable was 4303 bytes; v0.1.3 was 4273 bytes (both include the
4096-byte ELF prefix). The new executable returned 68. No runtime speed claim
is made. All 33 automated tests passed offline, including register pressure,
six-argument ABI, division/remainder, comparisons and call fallback.

### v0.1.4: scalarized local aggregates

`blitz native examples/native/aggregates.rs -o /tmp/blitz-aggregate` produces an executable returning 72. Immutable local named structs with scalar i32/bool fields and nonempty homogeneous inferred array literals are supported. Access is by named field or decimal literal index. Fields are evaluated in source order and checked for completeness, uniqueness and type. Arrays are checked for bounds at compilation. Aggregates are scalarized into existing IR values; no contiguous memory layout, aggregate ABI, dynamic indexing, mutable aggregates, nesting, or references are implemented. `parse` CLI now displays a Program containing records and functions. The legacy library `parse` function returns functions only; use `parse_program` for declarations.

### v0.1.5: stack-backed arrays and mutable scalar fields

Arrays use consecutive eight-byte stack slots, with four-byte scalar payloads.
Runtime i32 indices use an unsigned bounds check and indexed x86-64 load;
negative or oversized indices trap via UD2, not Rust panic handling. Literal
indices retain compile-time checking. Mutable scalar struct fields use dedicated
slots and reads snapshot the value. Struct fields do not have a Rust-compatible
addressable layout. Mutable arrays, references, usize and aggregate ABI remain
unsupported. Optimization and register allocation are conservatively disabled
for functions with indexed loads or copies. This is an experimental subset.

### v0.1.6: mutable array elements

Mutable local scalar arrays support literal and runtime indexed assignments.
The RHS is evaluated before the index, and constant-index reads capture a
snapshot so later writes cannot change earlier values. Dynamic writes use
unsigned bounds checks before a native indexed store; invalid indices trap.
The optimizer and register allocator conservatively skip indexed stores.
Run `blitz native examples/native/array_writes.rs -o /tmp/blitz-writes`;
the resulting executable exits with 200. Indices still use i32, array slots
still have an eight-byte stride, and Rust-compatible struct layouts, usize,
references and standard panic behavior remain unimplemented.

### v0.1.7: compact scalar stack layout

The native backend now uses four-byte aligned scalar stack slots rather than
eight-byte slots. Indexed loads and stores use a scale of four, preserving
bounds checks and the existing descending slot order. Stack frames remain
rounded to 16 bytes for the System V ABI. This halves raw scalar slot storage,
not necessarily the rounded frame size. Boolean slots remain four bytes;
this is not yet a Rust-compatible aggregate ABI. `usize`, address generation,
references and full struct layout remain pending. All 40 tests passed offline.

### v0.1.8: ascending array addresses

Array backing slots are assigned in reverse ID order after evaluating all
initializers in source order. Because stack slot offsets descend with ID,
logical array elements now occupy ascending addresses at four-byte intervals.
Indexed loads and stores no longer negate the index; bounds checks are retained.
This is a prerequisite for future address generation, not full Rust layout or
usize support. Boolean slots remain four bytes. Linux x86-64 only.
Verified offline: 41 tests passed; release build succeeded.

### v0.1.9: short-circuit Boolean logic

The independent frontend supports `!`, `&&` and `||` with Rust operator
precedence. Both operands are type checked, but the right operand of `&&`
or `||` is evaluated only when needed. Lowering reuses existing branch and
copy IR; no external compiler is required. Try
`blitz native examples/native/logical.rs -o /tmp/blitz-logic` (exit 42).
This release prioritizes Boolean compatibility; 64-bit integers, usize,
references and full aggregate layouts remain pending. Linux x86-64 only.

### v0.2.0: loop transfers

Unlabelled `break;` and `continue;` statements are supported inside `while` loops, including nested loops. They target the innermost loop and lower to existing native jumps. Transfers outside loops are rejected. Statements after unconditional transfers remain rejected by the existing unreachable-code policy. Conditional statement blocks, labelled transfers, loop expressions and 64-bit integer types remain unsupported.

### v0.2.1: conditional statement blocks

Standalone `if`, `else`, and `else if` statement blocks support assignments,
branch-local bindings, conditional loop transfers and early returns. Branches
reuse the existing IR and native jumps. Expression-valued `if` remains
supported separately; mixed statement/value blocks and general unit-valued
block expressions remain unsupported. The parser attempts statement form
before falling back to expression form, which can reduce diagnostic precision.
Try `blitz native examples/native/conditional.rs -o /tmp/blitz-conditional`
(exit 12). Offline verification: 44 tests passed; release build succeeded.
64-bit integers, usize, references and Windows native output remain pending.

### v0.2.2 — Differential testing and signed integer boundary

The native frontend accepts the decimal minimum i32 literal `-2147483648`.
The new Linux x86-64 differential integration test compares ten shared Rust
function bodies against rustc, using separate entry-point wrappers and process
exit codes. Rustc is required for this test only; Blitz native compilation is
run with an invalid PATH and RUSTC. Reference overflow checks are disabled to
match the prototype's wrapping arithmetic. Exit codes expose only eight bits;
this is not a full semantic equivalence test. Wide integers and usize remain
unsupported. Run `cargo test --offline` with rustc available on PATH.

### v0.2.3 — Full-width differential testing

Ten additional cases compare complete signed i32 return values against rustc, including integer boundaries, wrapping addition, signed division and remainder, branches, constant-index array mutation and loops. Blitz emits ELF objects with external compiler paths disabled; a test-only C harness links those objects and prints their return values. The harness requires `cc` (or `CC`) and rustc; neither is required by the independent native executable generator. Reference overflow checks are disabled. Dynamic indexing remains a known compatibility gap (Blitz accepts i32, Rust requires usize). This release does not add 64-bit types.

### v0.2.4 — BlitzVM AArch64 foundation

`blitz vm-arm64 RAW_CODE` executes little-endian AArch64 instruction bytes and prints the full unsigned X0 result. The initial subset includes MOVZ/MOVK, unshifted ADD/SUB, MUL, B, CBZ/CBNZ, NOP and leaf RET X30, with W/X register semantics and a bounded instruction budget. No external dependencies are needed for execution. `examples/arm64/countdown.s` is an independent assembler example; assemble with `clang --target=aarch64-linux-gnu -c` and extract its `.text` section (e.g. with llvm-objcopy). Expected result: 4294967338. This is not an ELF loader or a full CPU: memory, flags, calls, OS interfaces and the Blitz ARM64 compiler backend are not implemented yet. The existing x86-64 pipeline is unchanged.

### v0.2.5 — Independent ARM64 leaf backend

`blitz arm64 examples/native/arm64_leaf.rs -o arm.bin` emits raw little-endian AArch64 instructions directly from Blitz IR. `blitz vm-arm64 arm.bin` executes them (example result: 42). No external assembler or compiler is invoked by these commands. The backend accepts a parameterless `main` returning i32, constants, copies, negation, addition, subtraction and multiplication. It uses W1–W15 for up to 15 IR value IDs and W0 for the result; no spilling, calls, branches, division, dynamic indexing, ELF or OS ABI entry point yet. VM output is the unsigned zero-extended 32-bit result. Unsupported IR is rejected. Three new tests cover arithmetic, rejection and fixed instruction bytes. Physical ARM hardware validation remains pending.

### v0.2.6 — ARM64 stack and calls

BlitzVM now has 64 KiB of bounds-checked data memory, SP-relative 32/64-bit LDR/STR, immediate ADD/SUB for stack adjustment, BL and nested RET. The ARM64 backend preserves the compact leaf path and uses aligned stack frames for larger routines and calls, with up to eight scalar parameters and saved link registers. Try `blitz arm64 examples/native/arm64_calls.rs -o arm.bin` followed by `blitz vm-arm64 arm.bin` (42). Frames are limited to 4080 bytes each; the VM has a finite stack and instruction budget. No OS emulation, ARM ELF, division, comparisons or general branches in the backend yet. Physical hardware validation remains pending.

### v0.2.7 — ARM64 control flow

The stack backend now emits signed i32 comparisons, conditional and unconditional branches, loops, short-circuit logic, division and remainder. BlitzVM decodes CMP, B.cond, SDIV, MSUB and BRK in the required forms. Division by zero and signed minimum divided by -1 trap explicitly. This is not full Rust panic handling. ARM64 still emits raw code; dynamic indexing, wide Rust types and hardware validation remain pending.

`blitz arm64 examples/native/arm64_control.rs -o arm.bin` followed by `blitz vm-arm64 arm.bin` returns 18.

### v0.2.8 — Three-way differential testing
The full-width differential suite now compares native x86-64 ELF object execution, ARM64 raw machine code executed by BlitzVM, and rustc for 14 cases. ARM64 uses a no-argument entry wrapper calling the shared function with the same input; the VM's unsigned W0 output is interpreted as signed i32. Four additional cases cover extreme signed comparisons, short-circuit division avoidance, and loop transfers. Both Blitz compilation paths disable external compiler discovery via PATH and RUSTC. Reference overflow checks remain disabled. The C compiler and rustc are test-only dependencies. This validates the tested subset, not physical ARM64 execution or full Rust compatibility. Dynamic array indexing, ARM64 ELF output and expanded integer types remain pending.

### v0.2.9 — ARM64 dynamic arrays

The ARM64 stack backend now lowers indexed loads and stores using existing AArch64 instructions. Array slots descend by IR ID, so the address is SP + 4 * base - 4 * index. An unsigned comparison rejects negative and oversized i32 indices before memory access, using BRK. This retains the experimental i32 index convention; standard Rust usize indexing remains unsupported. The example `examples/native/arm64_arrays.rs` returns 42 on both backends. Regression tests cover reads, writes, loop mutation and invalid indices. ARM64 output is still raw code and hardware validation remains pending.

### v0.3.0: ARM64 ELF objects

`blitz arm64 source.rs -o output.o --emit object` emits little-endian ELF64 ET_REL (EM_AARCH64), global function symbols and R_AARCH64_CALL26 relocations with zero addends. Objects may contain functions without main. Raw output remains the default (`--emit raw`). Object mode uses stack frames even for small leaf routines. Internal calls are resolved by a linker in object mode; external declarations are not yet supported. Verified with readelf and ld.lld; linking alone does not establish Linux startup or physical CPU execution. No standalone ARM64 executable generator yet. Existing experimental i32 indexing and scalar type limitations remain.

### v0.3.1 — ARM64 static Linux executables

`blitz arm64 SOURCE.rs -o OUTPUT --emit exe` emits a static AArch64 ELF64 executable with a BL entry stub and Linux exit syscall 93. The existing raw and object modes remain available. The shared ELF executable writer is used by both backends.

`blitz vm-arm64 OUTPUT` detects ELF magic and loads the restricted Blitz executable layout (fixed entry, one RX load segment, non-executable stack declaration). It emulates only exit(2), returning the low eight bits as printed output; raw mode still returns the complete X0 value. No host syscall is forwarded. This is not a general ELF loader or Linux process emulator: virtual addresses, initial process stack contents, dynamic linking and other syscalls are not implemented. The compiler still requires experimental `fn main() -> i32` for ARM64 executables. Physical ARM64/QEMU execution is unverified.

### v0.3.2 — ARM64 virtual addresses

BlitzVM loads one file-backed RX PT_LOAD segment at its declared virtual address, with a validated entry point and program-header table. ELF mode uses a 64 KiB stack at 0x7fff0000–0x80000000, with a minimal zero-filled initial process stack. BL stores virtual return addresses; raw mode retains its original addressing. The instruction fetch PC remains a segment-relative offset. Only stack data accesses are supported; multiple load segments, BSS, dynamic linking, full auxiliary vectors and additional syscalls remain unsupported. A regression test relocates an ELF to 0x600000 and verifies the full link-register address. All 59 tests passed offline.

### v0.3.3 — ARM64 ELF data segments
BlitzVM loads one RX segment and multiple R/RW PT_LOAD segments, zero-fills memory beyond file-backed data, and translates scalar loads/stores into mapped regions. Writes to R/RX segments, overlapping segments, and mappings beyond the stack base are rejected. Aggregate ELF segment memory is capped at 16 MiB; stack remains 64 KiB. No dynamic linking or additional syscalls. The instruction fetch path still uses one RX segment. Regression tests cover initialized data, BSS, writable data, read-only protection and overlap rejection. All 60 tests passed offline; release build succeeded. Physical ARM64 validation remains pending.

### v0.3.4 — Guest output and externally assembled ARM64
BlitzVM emulates Linux write (64) for stdout/stderr, capturing bytes separately with a combined 1 MiB cap. Invalid descriptors return -EBADF, invalid buffers -EFAULT, and output exceeding the cap -ENOSPC. Buffers must fit within one mapped region. CLI replays captured output after execution and prints the existing numeric result. No host syscall forwarding. ADR supports PC-relative addresses; PT_PHDR metadata is ignored. External assembly example: `clang --target=aarch64-linux-gnu -c examples/arm64/hello.s -o hello.o && ld.lld -m aarch64elf --no-rosegment -static hello.o -o hello && blitz vm-arm64 hello`. This is a restricted static assembly example, not general C/Rust executable compatibility. Output ordering between streams is not preserved.

### v0.3.5 — Simple commands

`blitz main.rs` compiles and runs a standalone Rust file using the rustc compatibility backend. Pass program arguments after `--`, e.g. `blitz main.rs -- hello`. Temporary executable files are removed on normal completion, and the program exit status is propagated. This mode recompiles each time; automatic caching is not yet enabled. `blitz compile main.rs` explicitly compiles without running; existing `.rs -o OUTPUT` invocations still work.

`blitz release` invokes `cargo build --release` with any additional Cargo flags. Cargo discovers the enclosing project and handles dependency reuse. Release artifacts remain in Cargo's configured target directory (normally `target/release`). The compatibility commands require an installed Rust toolchain; independent `native` and `arm64` commands remain unchanged. No installer or automatic distribution packaging is included yet.

### v0.3.6: Unified file and project commands

`blitz build demo.rs` writes `target/debug/demo` (with the host executable suffix).
`blitz release demo.rs` writes `target/release/demo` using rustc `-O`.
Both accept `-o OUTPUT`. `blitz run demo.rs -- arguments` runs a temporary executable.
Without a source-file argument, these commands retain Cargo project behavior.
File mode is selected by a first positional `.rs` argument; it uses rustc, not the independent backend, and does not cache builds yet.

### v0.3.7: Basic distribution packaging

`blitz release main.rs --onefile` and `blitz release --onefile` build an optimized executable and copy it to `dist/`. Use `--onedir` to place it inside a named subdirectory instead. Cargo packaging reads compiler-artifact messages to locate the executable; select one with `--bin NAME` if necessary. Existing destinations are not overwritten: remove or move the old distribution before rebuilding. On Unix, the two modes may have conflicting output names. Standalone packaging accepts only the source and mode; Cargo mode accepts build flags such as `--offline`. Explicit cross-target packaging is not supported. Cargo configuration can still affect the target. External assets and dynamic libraries are not collected; this is not a guarantee of a self-contained executable. Tested on Linux x86-64 using the compatibility toolchain. Windows and macOS remain untested.

### v0.3.8: explicit distribution resources

`blitz release --onedir --add-data assets:. --add-binary library.so:lib`

Both options are repeatable and accept `SOURCE:DESTINATION_DIRECTORY`. The source
basename is preserved; directories are copied recursively. Destination directories
must be relative, with no parent traversal. Symlinks and special files are rejected.
Resources are staged before publishing, and existing distributions are not overwritten.
Onefile with resources is rejected until embedding is implemented. Binary inclusion
copies explicitly named files; it does not discover dependencies or configure the
platform dynamic loader. Linux tested; Windows and macOS not yet validated.

### v0.3.9 — Custom distribution names and paths

Use `blitz release --onefile --name MyApp` or `blitz release --onedir --name MyApp --distpath releases`. Both Cargo projects and standalone `.rs` files are supported. Names must use ASCII letters, digits, hyphens or underscores, excluding reserved Windows device names; omit executable extensions. The host suffix is appended automatically. Distribution paths may be absolute or relative and contain spaces. Existing outputs are not overwritten. Resources remain onedir-only; automatic library collection and Windows/macOS validation remain pending.

### v0.3.10: stripped release packages

`blitz release --onefile --strip` (or `--onedir`) requests symbol stripping via the Rust compatibility toolchain. Standalone files use `-C strip=symbols`; Cargo builds use `CARGO_PROFILE_RELEASE_STRIP=symbols`. This does not strip explicitly added libraries or guarantee static linking. Windows icons and console settings are not yet supported and are explicitly rejected in packaging mode.

### v0.3.11: local diagnostics

Run `blitz doctor` to report the host OS and architecture, Rust and Cargo versions,
and verify actual object generation with the selected compatibility backend.
It respects `BLITZ_RUSTC`, `BLITZ_CARGO`, and `BLITZ_BACKEND`. Missing tools or
failed probes return status 1 with suggested fixes; unexpected arguments return 2.
No network access or installation changes are made. The probe uses temporary files.
This is not a full linker, project build, native backend or VM self-test.

### v0.3.12: automatic backend configuration and host dispatch

`blitz backend-info` reports host architecture and configured backend without
probing availability. `--backend auto` (also `BLITZ_BACKEND=auto`) uses rustc's
default backend for standalone compilation and leaves Cargo in control of project
builds. Explicit LLVM/Cranelift overrides retain their previous restrictions.
`blitz native-host SOURCE.rs -o OUTPUT` selects the independent Linux x86-64 or
ARM64 executable generator based on the host, rejecting unsupported platforms.
Independent compilation is opt-in because its Rust subset and runtime semantics
are not yet equivalent to rustc. No automatic Cranelift probing or retry on
compilation failure is performed. Linux x86-64 execution tested; physical ARM64
host dispatch, Windows and macOS remain untested.

### v0.3.13 — Automatic standalone run cache

`blitz main.rs` and `blitz run main.rs -- arguments` now reuse cached executables
when the source, rustc-discovered inputs, compiler version, backend and environment
fingerprint match. Runtime arguments are not part of the build key. Executables
are copied into a fresh temporary run directory and checked against a SHA-256
checksum. Cache errors fall back to ordinary compilation. Set `BLITZ_NO_CACHE=1`
to disable automatic caching, or `BLITZ_CACHE_DIR` to choose a trusted cache
location (default `.blitz-cache` in the working directory).

This uses the existing compatibility cache and requires `sha256sum` for cache
operation. Warm runs still invoke rustc dependency discovery and version checks.
Only use trusted source and cache directories; checksums are not authentication.
Changes to external linker inputs or toolchain components not reflected in the
compiler version or discovered files may require disabling or clearing the cache.
Cargo builds retain Cargo's own freshness logic; standalone build/release and
packaging are unchanged. No cross-platform or performance guarantees are made.

### v0.4.0 — Independent integer literal syntax

The independent frontend now accepts hexadecimal (`0x2a`), octal (`0o52`), binary (`0b101010`), digit separators (`1_000`), and explicit `i32` suffixes. Constant array indices accept unsuffixed literals or `usize` suffixes. Signed minimum i32 literals work in all supported bases. Unsupported suffixes, malformed digits and out-of-range i32 values are rejected. Both existing native backends consume the same lowered i32 constants; no compatibility compiler is needed for code generation. Full-width differential tests cover the new spellings on x86-64, virtual ARM64 and rustc. General usize variables and 64-bit arithmetic remain unsupported in independent mode.

### v0.4.1 — signed 64-bit IR foundation

`blitz ir` accepts explicitly suffixed `i64` literals, including the signed minimum,
`i64` function signatures, matching-type arithmetic and comparisons. Unsuffixed
literals still default to i32; contextual integer inference is not implemented.
Wide constants retain all 64 bits. Both independent native backends reject wide
modules before emission, and the optimizer leaves them unchanged until width-aware
optimization is implemented. Compatibility compilation remains available.

### v0.4.2 — independent x86-64 signed wide integers

Native ELF object and executable generation now supports signed i64 constants,
scalar arithmetic, comparisons, copies, branches and mixed-width internal calls
(up to six arguments). Wide modules use eight-byte stack slots without register
allocation; narrow modules retain the original generator. Dynamic array indexing
in wide modules is rejected. ARM64 wide generation and wide optimization remain
unsupported. Arithmetic wraps except hardware division traps; explicit i64
literal suffixes remain necessary. Executable main still returns i32 or unit.
The new C-harness differential test compares seven full-width results with rustc
using overflow checks disabled. Linux x86-64 tested; other hosts unverified.

### v0.4.3 — ARM64 signed wide integers

The ARM64 generator now handles i64 constants, arithmetic, comparisons, calls and returns using eight-byte stack slots in wide modules. Narrow arithmetic still uses W instructions. The VM supports X-register CMP, SDIV and MSUB. Division by zero and signed MIN/-1 division or remainder trap. Seven differential cases compare native x86-64 and rustc output and check the full-width expected result in the ARM64 VM. Dynamic indexing in wide modules remains rejected; wide optimization, physical ARM64 validation and general unsigned integers remain pending.

### v0.4.4 — Width-aware optimization

Straight-line procedures now fold signed i64 constants using checked arithmetic,
retain their width, and remove unused pure operations. Calls and potentially
trapping division/remainder remain live. Control-flow, mutable-copy, comparison
and dynamic-index procedures still bypass this local pass. ARM64 CLI emission
now invokes the same optimizer as x86-64 CLI emission. No new register allocator
or performance benchmark is included.

### v0.4.5 — Unsigned integer IR

The independent frontend accepts `u32` and `u64` signatures, explicitly suffixed literals (including hexadecimal, octal and binary), matching-type arithmetic and comparisons. `UnsignedConstant` retains the complete unsigned magnitude and type. Out-of-range literals, mixed integer types and unsigned unary negation are rejected. Contextual literal inference remains unsupported. Both native backends reject modules containing unsigned values before emission, and the optimizer leaves such modules unchanged until unsigned semantics are implemented. Use `blitz ir source.rs` to inspect the new representation; use the rustc compatibility path for executable unsigned Rust code.

### v0.4.6 — x86-64 unsigned integers

The independent Linux x86-64 backend now emits u32/u64 constants, arithmetic, unsigned DIV (zero-extended dividend), unsigned comparisons, calls and returns. Unsigned modules use the existing eight-byte-slot typed backend; narrow signed-only modules retain their existing path. ARM64 and optimization of unsigned modules remain pending. Dynamic indexing in typed wide/unsigned modules remains unsupported. Arithmetic wraps except division by zero traps; full Rust panic semantics are not implemented. Differential tests compare eight inputs per unsigned width against rustc with overflow checks disabled. All 77 tests passed and the offline release build succeeded.

### v0.4.7 — ARM64 unsigned integers

The independent ARM64 backend supports u32/u64 constants, arithmetic, comparisons and calls. The VM decodes UDIV in both widths; generated division and remainder trap on zero. Unsigned modules use eight-byte stack slots and bypass optimization. Dynamic indexing in wide modules remains unsupported. The 16 unsigned differential cases now compare native x86-64, rustc and full-width equality in the ARM64 VM. Additional tests cover zero divisors and static ARM64 ELF execution. Physical ARM64 hardware has not been tested.

### v0.4.8 — Unsigned arithmetic optimization

The shared straight-line optimizer now folds checked u32/u64 addition,
subtraction, multiplication, division and remainder, retaining unsigned width.
Unused pure operations are removed; calls and potentially trapping division
and remainder are retained. Overflowing constant expressions remain unfurled
and follow existing backend runtime semantics. Procedures with control flow,
comparisons, mutable copies or dynamic indexing still bypass the pass.
Regression coverage includes full-width constants, overflow/underflow,
zero divisors and optimization idempotence. All 79 tests passed; the offline
release build and a full-width optimized result check on native x86-64 and
virtual ARM64 succeeded. No performance benchmark or physical ARM64 test.

### v0.4.9 — pointer-sized integers

The independent frontend, x86-64 and ARM64 backends, and optimizer support explicit `usize` literals, parameters, returns, arithmetic and comparisons. Both supported targets use unsigned 64-bit pointer-sized integers; `usize` remains distinct from `u64`. Dynamic `usize` array indexing, contextual literal inference and 32-bit targets remain unsupported. The differential suite now checks eight additional `usize` inputs against rustc and the ARM64 VM. All 80 automated tests passed; offline release build succeeded. Physical ARM64 hardware and other operating systems were not tested.

### v0.4.10 — Dynamic usize array indexing

Both independent backends now support dynamic `usize` indices for local scalar arrays, including reads and writes of i32, u32, i64, u64 and usize elements. Wide modules use eight-byte array slots; narrow modules retain four-byte slots. Bounds checks compare the full index before scaling; legacy i32 indices remain supported and negative indices trap. Out-of-bounds access traps rather than implementing Rust panic/unwinding. The differential suite checks 15 valid cases against rustc and 10 invalid read/write cases on native x86-64 and the ARM64 VM. Dynamic indexing still bypasses the optimizer. Physical ARM64 execution is not verified.

### v0.4.11 — Integer bitwise operations

Independent x86-64 and ARM64 backends support integer `&`, `|`, `^`, and unary `!` for i32, i64, u32, u64 and usize. Unary integer complement lowers to XOR with an all-ones constant; Boolean logical NOT is unchanged. Rust operator precedence is preserved for these operators. The shared optimizer folds constant bitwise expressions. Differential tests cover boundary values, runtime operations and constant expressions on both backends against rustc. Boolean binary bitwise operations, shifts and compound assignments are not yet supported.

### v0.4.12 — checked integer shifts

The independent frontend, x86-64 and ARM64 backends, ARM64 CPU and optimizer support `<<` and `>>` for matching integer operand types (`i32`, `i64`, `u32`, `u64`, `usize`). Right shifts are arithmetic for signed types and logical for unsigned types. Counts outside 0..width trap, even when the result is unused. Constant folding preserves invalid shifts. Mixed-type shift operands and compound shift assignments are not yet supported. The checked-count policy differs from rustc with overflow checks disabled. ARM64 is verified in the virtual CPU, not on physical hardware.

### v0.4.13 — integer casts

The independent frontend accepts `as` between i32, u32, i64, u64 and usize.
Both native backends implement truncation, sign extension and zero extension;
constant casts can be folded by the optimizer. The ARM64 VM supports SXTW.
`usize` remains 64-bit on supported targets. Boolean, floating-point and pointer
casts are outside this milestone. Tests compare all 25 integer type pairs against
rustc on boundary values, using native x86-64 and the ARM64 VM.

### v0.4.14 — Compound assignment

The independent frontend and IR support `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, and `>>=` on mutable integer locals, record fields and array elements. Dynamic indices are evaluated once. Existing typed binary and copy/indexed-store operations are reused by both backends. Operands must have matching integer types; mixed-type shifts, Boolean compound assignment, and general Rust type inference are not yet supported. Existing overflow behavior is unchanged.

Verified on Linux x86-64: 87 tests passed sequentially, including 200 new differential cases against rustc, native x86-64 and virtual ARM64, with and without optimization. Physical ARM64 hardware was not tested.

### v0.4.15 — Contextual integer inference
Unsuffixed integer literals inherit integer types from annotations, return types,
function arguments, assignments, compound assignments, record fields, array
siblings, comparisons and arithmetic/conditional expression siblings. Explicit
suffixes remain authoritative and mismatches are rejected. Unconstrained literals
still default to i32. Cast operands do not inherit the cast destination type.
This is local contextual inference, not Rust's whole-function constraint solver;
later uses do not retroactively infer earlier bindings. Mixed-type shifts remain
unsupported. Existing native and ARM64 backends consume the same typed IR.
Regression: 89 tests passed on Linux x86-64, including five-type differential
execution against rustc and the ARM64 VM, with and without optimization.

### v0.4.16 — backward scalar type inference
A pre-lowering equality-constraint pass propagates scalar types from later assignments, calls, comparisons and returns through local bindings, including nested scopes. Unconstrained literals retain the existing i32 default. Aggregate element/field constraints and mixed-type shifts are not fully inferred. The existing compound rejection test now explicitly annotates i32, since an unannotated local may correctly infer u64 from a later assignment.

### v0.4.17 — Aggregate type inference

Array element constraints now propagate through reads, writes and compound assignments, including later scalar uses. Record field reads and writes constrain scalar locals using declared field types. Aggregate bindings are tracked separately across lexical scopes. Dynamic indices retain the existing usize/legacy i32 behavior; automatic index-only usize inference is deferred. Nested aggregate types and explicit array type annotations remain unsupported.

### v0.4.18 — Local array declarations and repetition

Local scalar arrays accept `[T; N]` annotations and `[expression; N]` initialization. The repeat expression is evaluated once and copied into independent slots. Decimal lengths (including separators and optional `usize` suffix) must be 1–256 for these new forms; backend frame limits still apply. Annotation lengths and element types are checked. Unconstrained index locals default to `usize`; explicitly constrained legacy `i32` indices and signed negation remain supported. Zero-length arrays, nested aggregates, constant-expression lengths and array parameters/results are not supported.

### v0.4.19: multidimensional local arrays

Rectangular nested literals and repeated initializers, nested local type annotations,
and fully indexed scalar reads, writes and compound assignments are supported.
Arrays are flattened in row-major order, with each dimension checked independently
before computing the linear index. Existing one-dimensional indexing retains its
original code path. The existing scalar type constraint solver infers leaf types.
Nested arrays are limited to 256 scalar elements and annotation depth 32; backend
stack limits still apply. Partial indexing, subarray values and aggregate parameters
are not supported. Dynamic multidimensional checks reuse checked loads, which may
add redundant memory reads. Physical ARM64 hardware has not been tested.

### v0.4.20 — Array values

Local arrays and partially indexed subarrays can be copied into new bindings or assigned to mutable arrays of matching shape and element type. Copies snapshot scalar values before destination writes; dynamic prefix expressions are evaluated once. Existing checked indexing is reused on both backends. Array-valued function parameters/returns and array-valued elements inside new literals remain unsupported. Large dynamic subarray copies can exceed ARM64 stack-frame limits. Regression suites: 94 tests passed (separate runs after graph-suite timeout); offline release build passed.

### v0.4.21 — Array function parameters

Independent functions accept fixed-size array parameters by value, including nested shapes. The compiler flattens array arguments into scalar ABI slots, validates shape and element type, and reconstructs immutable parameter arrays. This is an internal Blitz calling convention, not a Rust or C aggregate ABI. Existing backend argument limits apply (six scalar slots on x86-64, eight on ARM64). Array return values and mutable parameter declarations are not implemented in this release. The new differential test covers all five integer types on native x86-64, the ARM64 VM and rustc, with optimized and unoptimized Blitz execution.

### v0.4.22 — Array function returns

Fixed-size array returns use caller-owned stack storage and a hidden trailing pointer argument in Blitz's internal ABI. Nested arrays, explicit returns, forwarding calls, local initialization, assignment and array arguments accept returned arrays. Return shapes and element types are checked. Both x86-64 and ARM64 lower the return buffer operations; the optimizer conservatively preserves affected procedures. Existing register argument limits include the hidden pointer (six x86-64, eight ARM64); the ARM64 frame limit still applies. This is not a Rust external aggregate ABI. Array-valued conditional expressions and direct indexing of call expressions are not supported.

### v0.4.23 — Stack arguments

Integer and flattened aggregate arguments beyond the six x86-64 or eight ARM64 argument registers are passed in eight-byte stack slots. Outgoing areas are aligned to 16 bytes and released after each call. Hidden array-return pointers use the same argument placement rules. Existing ARM64 frame and immediate-offset limits remain; this is an internal flattened aggregate convention, not a general external Rust/C aggregate ABI.

### v0.4.24 — Local structure copying and assignment

Named scalar-field structures now support independent local copies, typed copy declarations, and whole-value assignment to mutable bindings from literals or other records. Fields are snapshotted before destination writes; nominal structure names must match. This uses the existing scalar IR on both backends. Blitz currently treats these local structures as copyable without Rust's `Copy` trait; ownership, move checking, nested structure fields and structure function signatures remain unsupported.

### v0.4.25 — Structure function parameters and returns

Scalar-field named structures can be passed by value and returned from functions, including forwarding calls and assignment from returned records. Fields are flattened in sorted name order into the existing register/stack argument convention; returns use caller-owned storage and a hidden trailing pointer. Nominal types must match. Both backends reuse existing aggregate return operations. Nested fields, ownership/move checking, aggregate conditional expressions and external Rust/C aggregate ABI compatibility remain unsupported.

### 0.4.26: initial scalar tuples

Flat tuples support positional fields, copying, mutable field assignment, function parameters and returns, and `let` destructuring with mutable bindings and `_` placeholders. Tuple types are lowered to compiler-private structural records using the existing aggregate ABI. Tuple literals currently default nonliteral expressions and unsuffixed integers to i32; explicit integer suffixes and Boolean literals select their respective types. Contextual tuple inference, nested tuples, unit tuples, and destructuring assignment are not yet supported.

### v0.4.27

Adds distinct signed pointer-sized `isize` integers (64-bit on both supported targets), including literals, inference, arithmetic, comparisons, casts, aggregate fields and function calls. Narrow and 128-bit integer types remain pending.

### v0.4.28

Adds `i8`, `u8`, `i16`, and `u16` literals, contextual inference, arithmetic, comparisons, bitwise operations, shifts, casts, aggregate elements and function calls. Both backends normalize narrow values to signed or unsigned 32-bit representations in internal scalar slots. Division by zero, signed minimum divided by minus one, and out-of-range shifts trap. Addition, subtraction and multiplication retain the existing wrapping runtime arithmetic policy. Narrow constant folding is conservatively deferred to code generation. Packed memory layout, external narrow-integer ABI interoperability and 128-bit integers remain pending.

### 0.4.29: runtime wide integers

`i128` and `u128` scalar locals, assignments, function parameters and returns use compiler-private two-word records. Supported operations include wrapping addition, subtraction, multiplication, bitwise operations, negation, signed and unsigned comparisons, shifts, division, remainder and integer conversions. Runtime division and invalid shifts trap. Existing x86-64 and ARM64 aggregate calling conventions carry the two words; this is not an external Rust ABI guarantee. Runtime wide arrays, record fields, conditional expressions returning wide values, and complete contextual inference are not supported yet. Explicit annotations or suffixes are recommended. Compile-time wide expressions remain supported.

## v0.4.30: runtime floating-point arithmetic

Blitz supports scalar `f32` and `f64` literals (including decimal and scientific
notation), locals, mutable assignments, function parameters and returns,
addition, subtraction, multiplication, division, remainder, negation and
comparisons. Unsuffixed decimal literals are inferred from scalar constraints
or default to `f64`. Arithmetic uses the declared IEEE 754 precision.

Runtime casts between `f32`, `f64` and the supported 8-, 16-, 32- and 64-bit
integers (including pointer-sized integers) use nearest-even integer-to-float
rounding and Rust-style saturating, truncating float-to-integer conversion;
NaN converts to zero. Aggregate return slot transfers remain raw bit copies.
The x86-64 backend uses SSE and the ARM64 backend emits floating-point and
conversion instructions supported by the virtual CPU. Remainder uses an
internal power-of-two scaling/subtraction routine on both architectures,
without linking libm. It preserves the dividend's sign on zero results.

```rust
fn remainder(a: f64, b: f64) -> f64 { a % b }
fn main() -> i32 { (remainder(46.5, 44.0) * 17.0) as i32 }
```

Limitations: external floating-point ABI interoperability, conversions to/from
128-bit integers, float library methods and complete Rust inference are not
implemented. ARM64 execution is verified in Blitz's VM, not on physical ARM64
hardware. Floating-point remainder may take more instructions than a native
library implementation. No external floating-point runtime is required.

Verification: 109 tests passed across the unit and integration suites, run in
separate batches after the combined serial run exceeded the execution limit.
The inference suite includes 22 tests, with native x86-64, ARM64 VM, optimized
and unoptimized execution, and rustc differential checks of the new features.

## v0.4.31 — Initial local scalar references

Blitz now lowers local `&x` and `&mut x` reference bindings to actual stack addresses, with typed indirect loads and stores on the x86-64 and ARM64 backends. Local annotations such as `let r: &mut i32 = &mut x;`, `*r`, `*r = value`, and numeric compound assignments through `*r` are supported. For example:

```rust
fn main() -> i32 {
    let mut x = 10i32;
    let r: &mut i32 = &mut x;
    *r += 32;
    *r
}
```

This is an initial restricted reference implementation, not a complete Rust borrow checker. Borrows conservatively remain active until the function ends. Only immutable reference bindings in the outer function body pointing to scalar local storage are supported; multiple shared borrows are allowed, conflicting borrows and writes to borrowed storage are rejected. Reference copying, reassignment, escaping, nested reference declarations, aggregate references, raw pointers, unsafe blocks, and reference-valued function parameters/returns are not supported yet. The optimizer skips procedures containing address/indirect-memory operations to preserve aliasing semantics. Stack slots use the existing internal eight-byte representation, not Rust's external ABI.

## v0.4.32 development preview — Scalar reference parameters

Functions can accept scalar `&T` and `&mut T` parameters using the existing internal pointer-sized argument convention. Named references can be forwarded or temporarily shared, and direct `&x` / `&mut x` call arguments are supported. Direct argument borrows end after the call; named local borrows remain conservatively active until function exit. Conflicting exclusive arguments, mismatched pointee types, and writes through shared references are rejected.

```rust
fn increment(x: &mut i32) { *x += 2; }
fn read(x: &i32) -> i32 { *x }
fn main() -> i32 {
    let mut x = 40i32;
    increment(&mut x);
    read(&x)
}
```

Reference returns, aggregate references, raw pointers, unsafe syntax and general lifetime analysis remain unsupported. This preview retains the 0.4.31 package version until the extended-reference milestone is complete.

### v0.4.32 preview 2 — Scalar reference returns

Functions with exactly one reference parameter may return that parameter with matching pointee type and mutability. The returned pointer uses the internal pointer-sized result convention. A caller may bind the result of a direct local borrow, or forward an existing shared reference. Returned borrows remain active until the caller exits. For example:

```rust
fn update(r: &mut i32) -> &mut i32 { *r += 2; r }
fn main() -> i32 {
    let mut x = 38i32;
    let r = update(&mut x);
    *r += 2;
    *r
}
```

Returning callee-local references, ambiguous input lifetimes, and reborrowing named mutable references into returned bindings are rejected. Raw pointers, aggregate references, explicit lifetimes and general lifetime analysis remain unsupported. The package version is still 0.4.31 pending completion of the milestone.

### v0.4.32 preview 3 — Projected scalar borrows

Scalar fields of structures and tuples, and constant-index scalar elements of multidimensional arrays, may be borrowed with `&` or `&mut`, including direct function arguments and returned reference bindings. The compiler resolves these projections to stable stack slots and rejects conflicting reads, writes, and whole-aggregate copies. Dynamic array accesses are conservatively checked against all potentially borrowed elements. Dynamic borrow indices, whole-aggregate references, raw pointers, and general lifetime analysis remain unsupported. The package version remains 0.4.31.

### v0.4.32 preview 4 — Scalar raw pointers

Local `*const T` and `*mut T` bindings, `&raw const` and `&raw mut` address creation, unsafe scalar dereferencing, indirect assignment, and scalar raw-pointer function parameters and returns are supported. Pointer-returning functions must return a matching input pointer; callee-local pointer escapes are rejected. Returned mutable pointers must originate from a direct raw-address argument rather than a named mutable pointer. Raw pointers retain conservative borrow restrictions, and overlapping call arguments are checked by local storage origin. Whole-aggregate references, general pointer arithmetic, explicit lifetimes and full lifetime analysis remain unsupported. Package metadata remains 0.4.31 pending completion of the milestone.


## v0.4.32 — Extended references and raw pointers

This release consolidates the preview implementations and adds whole-aggregate local references, aggregate reference parameters and returns, lexical borrow scopes, raw-pointer identity comparisons and pointer-to-`usize` casts, and bounded raw-pointer offsets. Aggregate references represent bundles of addresses to scalar fields/elements; callers allocate return storage for returned address bundles. A returning function must name its sole matching aggregate reference parameter, and the receiving binding must be initialized by a direct borrow of caller storage. The lowerer rejects local escapes, incompatible aggregate shapes, mismatched mutability, and conflicting storage accesses.

```rust
struct Pair { a: i32, b: i32 }
fn update(p: &mut Pair) -> &mut Pair { p.a += 2; p }
fn main() -> i32 {
    let mut p = Pair { a: 38, b: 0 };
    let r = update(&mut p);
    r.a += 2;
    r.a
}
```

Raw-pointer `add`, `sub`, and `offset` accept constant offsets in an explicit `unsafe` context, for named pointers with known local one-dimensional 64-bit scalar-array provenance. The destination must remain within the array; the compiler resolves its storage slot and preserves conservative borrow tracking. ARM64 wide stack slots now descend with IR slot IDs, matching x86-64 element address order. Indexed operations, aggregate return storage and outgoing argument loads use the revised layout.

```rust
fn main() -> i32 {
    let mut values = [10u64, 20, 30];
    let p = &raw mut values[0];
    let q = unsafe { p.add(2) };
    unsafe { *q += 2; }
    unsafe { (*p + *q) as i32 }
}
```

Verification: 119 unit and integration tests across serial test-suite batches, including 34 inference tests. New regression coverage checks native x86-64, ARM64 VM and rustc differential execution with optimization enabled and disabled, and rejected dangling aggregate reference returns, conflicting borrows, invalid offsets and unsafe-context violations.

Scope: this is a restricted experimental memory-access milestone, not a complete Rust ownership or lifetime system. Dynamic pointer offsets, one-past pointers, packed narrow-element pointer arithmetic, general pointer casts, arbitrary raw-pointer provenance, aggregate reference dynamic indexing, forwarding aggregate reference returns from named references, explicit lifetime syntax and non-lexical lifetime analysis remain future work. External Rust ABI compatibility and physical ARM64 hardware validation remain unverified. Preview descriptions above are historical, superseded where applicable by this release.

## v0.4.33 — Memory allocation foundations

Blitz now provides an initial explicit heap-allocation interface for Linux x86-64 and AArch64, including the ARM64 interpreter. The compiler-private intrinsics are available only inside `unsafe` contexts:

| Intrinsic | Signature | Behavior |
|---|---|---|
| `blitz_alloc()` | `() -> usize` | Allocate a zero-filled 4096-byte, at least 4096-byte-aligned mapping; trap on allocation failure. |
| `blitz_free(address)` | `(usize) -> ()` | Release the original allocation base; trap on a reported system-call error. |
| `blitz_load_u64(address)` | `(usize) -> u64` | Read an aligned 64-bit value from a live allocation. |
| `blitz_store_u64(address, value)` | `(usize, u64) -> ()` | Write an aligned 64-bit value to a live allocation. |

```rust
fn main() -> i32 {
    let p = unsafe { blitz_alloc() };
    unsafe {
        blitz_store_u64(p, 19u64);
        blitz_store_u64(p + 8usize, 23u64);
    }
    let answer = unsafe { blitz_load_u64(p) + blitz_load_u64(p + 8usize) };
    unsafe { blitz_free(p); }
    answer as i32
}
```

The IR models allocation and release as side-effecting operations; the optimizer conservatively skips procedures containing them. Native code invokes Linux `mmap`/`munmap` directly without a C library or Rust allocator dependency. The ARM64 VM implements the restricted mapping calls using isolated guest memory, capped at 4096 simultaneously live mappings (16 MiB); it never forwards allocation syscalls to the host. Guest mappings are zeroed on allocation and removed on release, and VM accesses to unmapped memory fail. Both raw ARM64 code and static ARM64 ELF execution are covered.

Safety contract: these are Blitz-specific unsafe intrinsics, not Rust standard-library functions. The caller must use live allocation addresses, aligned in-bounds eight-byte accesses, and release each original allocation base exactly once. Native execution relies on Linux mapping semantics and does not enforce allocation provenance, bounds, or double-free checks; erroneous addresses can corrupt memory or unmap unrelated memory. VM checks do not establish full Rust pointer safety either. The current fixed-size mapping strategy is intentionally foundational: general size/alignment layouts, suballocation, typed heap pointers, automatic destruction, `Box`, `Vec`, allocator traits and ownership analysis remain future work. Physical ARM64 hardware and non-Linux platforms are not verified.

Verification: 122 unit and integration tests passed across separate runs (35 inference tests). The heap regression checks zero initialization, alignment, independent allocations, reads/writes at allocation boundaries, explicit release, unsafe-context/type/arity diagnostics, VM rejection of unmapped access and double release, optimized and unoptimized execution on native x86-64, raw ARM64 and ARM64 ELF VM execution, and an equivalent Rust `std::alloc` adapter compiled by rustc. The optimized offline release build passed. A transient parallel executable-file-busy error in the existing differential suite was resolved by a successful serial rerun.

### v0.4.34 — Sized allocations and packed scalar heap storage

The unsafe Blitz-specific heap interface now includes `blitz_alloc_bytes(size: usize) -> usize` and `blitz_free_bytes(address: usize, size: usize)`. Sizes may be computed at runtime. Allocations are zero-filled, page-aligned and rounded up to the operating system's page size (4096 bytes in the ARM64 VM). Pass the original base and size to the corresponding free operation. The original fixed-page `blitz_alloc()` and `blitz_free(address)` remain supported.

`blitz_load_T(address: usize) -> T` and `blitz_store_T(address: usize, value: T)` are available for `i8`, `u8`, `i16`, `u16`, `i32`, `u32`, `i64`, `u64`, `isize`, `usize`, `f32`, and `f64`, with the type name substituted for `T`. They access exactly 1, 2, 4 or 8 bytes in little-endian order, including unaligned addresses. Signed narrow loads are sign-extended into the compiler's normalized representation. These operations use dedicated IR stores and width-specific machine instructions rather than the eight-byte aggregate slot stores.

```rust
fn main() -> i32 {
    let size = 8193usize;
    let p = unsafe { blitz_alloc_bytes(size) };
    unsafe {
        blitz_store_u8(p, 19u8);
        blitz_store_u16(p + 1usize, 23u16);
    }
    let result = unsafe { (blitz_load_u8(p) as i32) + (blitz_load_u16(p + 1usize) as i32) };
    unsafe { blitz_free_bytes(p, size); }
    result
}
```

Allocation failures trap. The ARM64 VM permits up to 64 MiB of live mapped heap and 4096 live mappings; its unmap operation requires the original base and matching page-rounded length. Native Linux follows mmap/munmap behavior and does not enforce those VM resource limits or allocation provenance. The caller must ensure accesses remain within the requested allocation size and free each allocation exactly once. The VM validates mapped ranges, not individual requested byte lengths. Typed access intrinsics do not constitute Rust typed pointer values, ownership, automatic destruction, realloc, or a general-purpose allocator. Packed aggregate layouts and safe heap-owned values remain future work.

### v0.4.35 — Scalar heap-owned values and ownership foundations

Blitz supports initial local `Box<T>` values for the existing non-unit scalar types (including booleans and floating-point values). `Box::new(value)` evaluates its initializer once, allocates a zero-filled 4096-byte mapping and writes the typed scalar. Explicit `Box<T>` annotations and contextual scalar inference are supported. Dereferencing loads the value; mutable bindings permit dereference assignment and compound assignment. A new local binding initialized from an existing Box transfers ownership without allocating or copying the pointee. The former binding cannot be used, moved or dropped again.

```rust
fn main() -> i32 {
    let a: Box<i32> = Box::new(19);
    let mut b = a;
    *b += 23;
    let answer = *b;
    drop(b);
    answer
}
```

The compiler emits deallocation on explicit `drop`, normal lexical scope exit, function returns (after evaluating the return value), and loop `break`/`continue` for the scopes exited. No runtime ownership bookkeeping or external Rust allocator is required. The optimizer preserves allocation, memory access and deallocation operations. Moves and explicit drops of outer bindings from nested control-flow scopes are conservatively rejected rather than merging ownership states. Box shadowing is rejected. User-defined functions named `drop` retain their ordinary function semantics.

This milestone is a restricted scalar ownership foundation, not full `std::boxed::Box`: ownership across function boundaries, borrowing boxed pointees, Box reassignment, aggregate and 128-bit pointees, generic types, custom allocators, destructor traits, panic unwinding and path-sensitive move analysis are not implemented. Each Box currently consumes one memory mapping; physical ARM64 hardware is not verified. Explicit unsafe heap intrinsics retain their earlier safety contract.

Verification: 125 unit and integration tests passed across separate runs (38 inference tests). Two new regressions exercise moves, mutable dereferencing, type annotations, bool/float/narrow scalars, explicit drop, invalid ownership operations, early returns, normal lexical exits, break/continue and repeated allocation beyond the VM live-mapping limit. Both tests run native x86-64, raw ARM64 VM and ARM64 ELF VM execution in optimized and unoptimized modes and compare with rustc. The combined serial run hit its time limit; a transient executable-file-busy failure in parallel inference testing passed on a separate serial rerun. Optimized offline release build passed.

### v0.4.36 — Extended scalar ownership and move semantics

Scalar `Box<T>` values can now cross function boundaries by value. An owned argument consumes the caller binding and the callee becomes responsible for destruction; an owned return transfers that responsibility back to the caller. Forwarding calls and temporary owned arguments are supported. Discarded Box constructors and owned function results are automatically freed. Shared and mutable pointee borrows (`&*b`, `&mut *b`) can be passed to scalar reference parameters. Moving or destroying a borrowed Box is rejected, including while evaluating later arguments of the same call. Nested argument evaluation preserves distinct temporary borrow identities.

```rust
fn create(value: i32) -> Box<i32> { Box::new(value) }
fn consume(value: Box<i32>) -> i32 { *value }
fn main() -> i32 { let b = create(42); consume(b) }
```

The release retains conservative lexical borrowing and rejects conditional moves of outer owned bindings. Box reassignment, aggregate and wide pointees, destructor traits, panic unwinding, and general path-sensitive ownership remain unsupported. Each scalar Box still uses a 4096-byte mapping. Verification targets Linux x86-64 and the ARM64 virtual CPU (raw code and ELF), not physical ARM64 hardware.

### v0.4.37 — Aggregate heap values and advanced ownership

Local `Box<T>` values now support scalar arrays (including multidimensional arrays), scalar-field structures and tuples. Construction evaluates the aggregate before allocating its heap storage. Scalar projections use eight-byte internal slots and typed loads; constant array indices are bounds checked. Fields and elements of mutable owned values can be assigned or compound-assigned. Aggregate ownership moves and explicit drops transfer or release the single mapping, rather than copying its contents.

Mutable owned bindings have stable pointer slots. Reassignment evaluates the right-hand side before releasing the old allocation, and a moved mutable binding can be reinitialized. Moving a value back into its own binding does not release it. Replacing an actively borrowed scalar Box is rejected. Repeated replacements within loops do not leak allocations.

```rust
struct Pair { a: i32, b: i32 }
fn main() -> i32 {
    let mut p: Box<Pair> = Box::new(Pair { a: 19, b: 20 });
    p.b += 3;
    let q = p;
    q.a + q.b
}
```

Statement `if` branches outside loops may move outer owned bindings when all continuing branches agree on their resulting live/moved states. A terminating branch need not agree with a continuing branch. Conditional expressions and loops still conservatively prohibit moving outer owned bindings; unmatched branch states are rejected. Scope cleanup uses the merged state.

Limitations: aggregate Boxes are currently local-only, with constant-index scalar projections, at most 256 scalar elements and one 4096-byte mapping. Whole-pointee dereference, aggregate Box borrowing, aggregate Box function parameters and returns, nested owned fields, runtime array indexing, packed aggregate layouts, generalized conditional drop flags, custom destructors and panic unwinding remain unsupported. Physical ARM64 hardware has not been tested.

### v0.4.38 — Extended aggregate ownership and borrowing

Aggregate `Box<T>` values can now cross function boundaries as owned parameters and returns. Shared and mutable whole-pointee borrows can be passed to aggregate reference parameters. Direct boxed array projections accept runtime `i32` and `usize` indices, checking each dimension before accessing the heap. Projected assignments evaluate the right-hand side first and revalidate ownership after evaluating dynamic indices, rejecting moves that would leave a stale heap address.

The representation remains eight-byte scalar slots in a single 4096-byte allocation, with up to 256 scalar elements. Dynamic indexing through aggregate reference aliases, nested owned fields, general path-sensitive ownership, packed layouts, custom destructors and panic unwinding remain unsupported. ARM64 verification uses the virtual CPU, including ELF execution, not physical hardware.

### v0.4.39 — Advanced borrowing foundations

Borrowed multidimensional arrays support runtime `i32` and `usize` indexing, including writes and compound assignments through mutable references. The lowerer builds a table of scalar addresses and checks each dimension before selecting the original storage address. Negative signed indices, out-of-range indices and oversized 64-bit indices trap on both supported backends.

Scalar references may be reborrowed using `let child = &*parent` or `let child = &mut *parent`. A mutable child suspends reads and writes through its parent; a shared child prevents writes but permits shared reads. Lexical scope exit restores access to the parent. Named reference arguments temporarily reserve their parent during evaluation of later arguments. Conflicting access and mutable reborrowing of shared references are rejected. Reference-binding shadowing is conservatively rejected to preserve loan identity. Existing independent structure-field borrows are regression tested together with reborrowing.

```rust
fn main() -> i32 {
    let mut x = 40i32;
    let r = &mut x;
    if true {
        let child = &mut *r;
        *child = *child + 2;
    }
    *r
}
```

This is a lexical scalar reborrowing foundation, not a full Rust lifetime checker. Aggregate reborrows, direct reborrow expressions as arguments, general dynamic projected borrows, disjoint heap-field loan tracking, explicit lifetime parameters and non-lexical last-use analysis remain future work. Existing internal aggregate layouts and raw-pointer restrictions are unchanged. ARM64 execution is verified in the virtual CPU, not on physical hardware.

Verification: 136 passing unit and integration tests in separate runs, including 49 inference tests. New execution tests cover optimized and unoptimized native x86-64, raw ARM64 VM and ARM64 ELF, with rustc comparison for valid programs and explicit bounds-trap checks for invalid indices. The combined serial suite timed out; all outstanding suites passed separately. The optimized compiler reports version 0.4.39.

### v0.4.40 — Scalar last-use lifetime analysis

Ordinary scalar reference loans now expire before the next statement after their final syntactic use, including references created inside nested blocks and loop bodies. A block-level last-use scan covers all expression and statement variants, including assignment destinations, projections, call arguments, explicit returns and the function tail. Branches and loops are conservatively treated as indivisible statements at their enclosing level; incoming loans remain active inside nested control flow. Live child reborrows keep their ancestors reserved until the child expires. Raw-pointer and whole-aggregate loans retain their previous lexical restrictions.

```rust
fn main() -> i32 {
    let mut x = 19;
    let r = &mut x;
    *r += 2;
    let s = &mut x;
    *s += 21;
    x
}
```

This is an initial non-lexical scalar lifetime implementation, not a full control-flow-graph borrow checker. Aggregate reborrowing, explicit lifetime syntax, branch-specific expiration of incoming loans, expression-level last-use analysis, and disjoint heap-field loans remain future work. Physical ARM64 execution remains unverified.

Verification: 137 passing unit and integration tests across separate runs, including 50 inference tests. The new regression exercises eight valid programs on native x86-64, raw ARM64 VM and ARM64 ELF in optimized and unoptimized modes, compares with rustc, and rejects six invalid loan/ownership programs. An older negative test was corrected to keep its conflicting borrow live. The combined serial suite timed out during differential testing; that suite and the outstanding integration suites passed in separate runs.

### v0.4.41 — Aggregate reborrowing and last-use lifetimes

Whole-aggregate references now participate in statement-level last-use analysis. Their underlying storage loans expire when the last use of the alias and all its descendant reborrows has passed. Shared and mutable reborrows of borrowed structures, tuples and arrays reuse the original address bundle, including heap-backed arrays. Mutable children suspend conflicting access to the parent; shared children suspend writes. Named aggregate arguments and explicit `&*r` / `&mut *r` aggregate call arguments reserve the parent for the entire argument evaluation and call. Shared parents cannot be reborrowed mutably. An incoming reference remains conservatively live inside nested control flow, including loop bodies.

```rust
struct Pair { a: i32, b: i32 }
fn bump(p: &mut Pair) { p.a += 2; }
fn main() -> i32 {
    let mut p = Pair { a: 19, b: 19 };
    let r = &mut p;
    let child = &mut *r;
    bump(child);
    r.b += 2;
    p.a + p.b
}
```

The aggregate lifetime regression covers nested reborrows, explicit call reborrows, heap cleanup after the last loan, loops, mutability and type mismatches, conflicting arguments and attempted deallocation of live borrowed storage. The tests exercise optimized and unoptimized native x86-64, raw ARM64 VM and ARM64 ELF execution and compare valid programs against rustc. Explicit lifetime syntax, projected reborrowing through aggregate references, disjoint heap-field loans, branch-sensitive expiration of incoming loans and complete control-flow-graph lifetime analysis remain unsupported. Physical ARM64 hardware remains untested. Raw-pointer lifetime restrictions are unchanged.

### v0.4.42 — Projected borrowing and disjoint field loans

Scalar fields of borrowed structures and tuples can be reborrowed independently. A projected child loan reserves its original scalar address; conflicting operations through the parent are rejected, while unrelated fields remain accessible. Whole-reference uses still conflict with live exclusive children. Direct field borrows of heap-owned records track the allocation owner and field offset: distinct fields can be borrowed simultaneously, but moving, replacing or freeing the whole allocation remains forbidden while a field loan is active. Temporary projected call arguments remain protected throughout argument evaluation, and named shared-reference returns retain their originating loan. All projected reference bindings participate in statement-level last-use expiration.

```rust
struct Pair { a: i32, b: i32 }
fn bump(a: &mut i32, b: &mut i32) { *a += 2; *b += 2; }
fn main() -> i32 {
    let mut p = Box::new(Pair { a: 19, b: 19 });
    let a = &mut p.a;
    let b = &mut p.b;
    bump(a, b);
    p.a + p.b
}
```

Array element reborrowing through an existing array reference accepts constant indices only, and conservatively reserves the entire reference for conflicts, matching the ordinary Rust array borrowing restriction. Runtime indexing remains supported for reads and writes when no conflicting child loan exists. Arbitrary nested projections, explicit lifetime parameters, direct projected-reference returns from aggregate parameters, and complete control-flow-graph lifetime analysis remain unsupported. Physical ARM64 hardware has not been tested.

Verification: 139 unit and integration tests passed across separate runs, including 52 inference tests. The projected loan regression verifies 13 valid programs against rustc and both machine-code backends (optimized and unoptimized), and rejects 13 invalid programs. The combined serial run exceeded its time limit; transient executable-file-busy errors in parallel tests passed on individual reruns.

### v0.4.43 — Explicit function lifetimes and reference provenance

The frontend accepts named lifetime parameters on function signatures, including independent input lifetimes, shared references and mutable references. Lifetime names remain in frontend metadata, while the existing scalar-pointer and aggregate-address calling conventions are unchanged. The return lifetime must select exactly one input reference. Elided reference returns require exactly one safe reference input, including aggregate inputs. Undeclared and duplicate lifetime parameters are rejected.

```rust
struct Pair { a: i32, b: i32 }
fn select<'a, 'b>(x: &'a i32, y: &'b i32) -> &'a i32 { x }
fn field<'a>(p: &'a mut Pair) -> &'a mut i32 { &mut p.b }
fn main() -> i32 {
    let mut p = Pair { a: 20, b: 20 };
    let r = field(&mut p);
    *r += 2;
    p.a + p.b
}
```

Scalar reference returns validate the physical identity of the selected input pointer instead of accepting any reference with the input-origin sentinel. Aggregate identity returns retain the selected input's provenance. Scalar projections may be returned directly from a matching aggregate input, including record/tuple fields and constant-index array elements, and may be selected by explicit return statements in branches. Callers conservatively reserve the entire source aggregate until the last use of a projected return. This includes local aggregates, borrowed aggregate aliases and heap-backed aggregates. Shared returned aliases retain their parent loan chains, and direct returned heap-field borrows retain their field origins. This prevents a subsequent return or reborrow from prematurely releasing the original source loan.

The regression exercises 15 valid programs on optimized and unoptimized native x86-64, raw ARM64 VM and ARM64 ELF execution, compared against rustc, and 21 invalid or intentionally unsupported programs. It checks independent input lifetimes, invalid return origins, undeclared/duplicate lifetime names, elision ambiguity, conditional projected returns, last-use expiration, overlapping accesses, and heap destruction while a projected loan is active.

Scope and limitations: this is a restricted explicit-lifetime foundation, not a full Rust region solver. Multiple input references with the same returned lifetime are conservatively rejected. Lifetime bounds/outlives constraints, `'static`, lifetime annotations on local bindings and types, arbitrary nested or dynamic returned projections, mutable-to-shared return coercion, general returned-reference forwarding and complete control-flow-graph lifetime analysis remain unsupported. Aggregate projected returns intentionally borrow the entire source across the call. Physical ARM64 hardware remains untested.

### v0.4.44 — Shared lifetime regions and outlives constraints

Named scalar reference returns may select among multiple input references with the same lifetime. The compiler computes the transitive closure of named outlives bounds, including inline bounds and `where` clauses. Returned references must originate from an eligible input pointer; unrelated input and local-storage returns remain rejected. The caller conservatively keeps every candidate storage location borrowed until the returned reference's last use, including when a shared result is forwarded through a single-origin function.

```rust
fn choose<'a>(x: &'a i32, y: &'a i32, first: bool) -> &'a i32 {
    if first { return x; }
    y
}
fn main() -> i32 {
    let x = 1i32;
    let y = 42i32;
    let r = choose(&x, &y, false);
    *r
}
```

The initial region-union implementation requires matching scalar input and output pointee types and mutability, and direct local borrows at multi-origin call sites. It reserves all possible sources rather than predicting the selected return branch. Multi-origin aggregate returns, named or projected argument sources for multi-origin calls, general reference-return expression forwarding, mutable-to-shared return coercion, static lifetimes and complete control-flow-graph region inference remain unsupported. Bounds may reference declared lifetime parameters only. The regression tests cover shared and mutable origin selection, last-use release, shared forwarding, inline and transitive where-clause bounds, and rejection of conflicting loans, invalid origins and undeclared bounds. Native x86-64, ARM64 VM and ARM64 ELF execution are compared with rustc for valid scenarios. Physical ARM64 hardware remains untested.


### v0.4.45 — Extended region unions and reference forwarding

Region-union calls now accept named scalar references, direct scalar Box borrows and supported scalar field/element projections. Named aggregate references, direct aggregate borrows and whole aggregate Box borrows can also participate in a returned region union. Matching structure, tuple and array reference inputs can share a returned lifetime. Return storage uses the existing bundle-of-addresses convention; all possible source storage is kept borrowed until the result's final use. Synthetic parent-loan links preserve named reference ancestors, including when a result is passed on to another function. Direct tail-call and explicit-return forwarding of scalar or aggregate references is supported when every eligible callee origin is a matching named input reference in the caller's own returned region.

```rust
struct Pair { a: i32, b: i32 }
fn choose<'a>(x: &'a Pair, y: &'a Pair, first: bool) -> &'a Pair {
    if first { return x; }
    y
}
fn forward<'a>(x: &'a Pair, y: &'a Pair, first: bool) -> &'a Pair {
    choose(x, y, first)
}
fn main() -> i32 {
    let x = Pair { a: 1, b: 2 };
    let y = Pair { a: 20, b: 22 };
    let r = forward(&x, &y, false);
    r.a + r.b
}
```

The compiler conservatively reserves every candidate source, and projected heap origins reserve the owning allocation rather than inferring a field-specific returned region. Candidate aggregate layouts must match, and scalar input and output reference types and mutability must match in the signature. Forwarding requires direct calls with named eligible inputs; arbitrary returned expressions, mixed scalar/aggregate origin groups, general mutable-to-shared return coercion, static lifetimes and full control-flow-graph region inference remain unsupported. Physical ARM64 hardware remains untested. Regression coverage includes named mutable and shared reference selection, projected and heap-backed origins, aggregate return selection and forwarding, last-use release, overlapping loans, invalid return provenance and destruction of borrowed heap allocations. Valid scenarios are run using optimized and unoptimized native x86-64, ARM64 VM and ARM64 ELF, and compared with rustc.

Final verification update: named mutable scalar references can be passed through a single-origin reference-returning function, including when the argument itself carries a region union. The returned loan keeps its parent and all candidate source loans live until last use; conflicting parent access and writes to either possible source are rejected. Named mutable raw-pointer returns retain their existing restriction. The added regression covers three valid programs and three conflicting loan cases, with native x86-64, ARM64 VM/ELF and rustc comparisons. All 143 unit and integration tests passed across separate runs; the combined serial run timed out during inference, which subsequently passed 56/56 in a dedicated run. The optimized compiler reports version 0.4.45.

### v0.4.46 — Mixed region origins and provenance

Scalar reference returns may now select from matching scalar input references and scalar projections of aggregate input references in the same explicit lifetime region. Both direct returns and forwarding calls with named eligible input references are supported. The caller reserves every candidate scalar slot or aggregate allocation, and retains named aggregate and scalar parent loans until the returned reference's last use. This includes stack arrays, structures and boxed aggregates. The callee validates each projected return against the eligible aggregate input names and its pointee type; scalar returns continue to require an eligible input pointer identity.

```rust
struct Pair { a: i32, b: i32 }
fn choose<'a>(x: &'a i32, p: &'a Pair, first: bool) -> &'a i32 {
    if first { return x; }
    &p.b
}
fn main() -> i32 {
    let x = 1;
    let p = Pair { a: 0, b: 42 };
    let r = choose(&x, &p, false);
    *r
}
```

The regression exercises both return origins, mutable selection, named parent loans, forwarding, array projections, heap storage and last-use release, as well as invalid provenance and conflicting accesses. Aggregate candidates are conservatively reserved in full; matching mutability is required, and arbitrary forwarding expressions, static lifetimes and general control-flow region inference remain unsupported. ARM64 execution is verified using the virtual CPU, not physical hardware.

### v0.4.47 development preview — module constants

Module-level `const NAME: TYPE = EXPR;` declarations support Boolean and signed/unsigned integer types up to 64 bits. Integer initializers support checked arithmetic (+, -, *, /, %), bitwise AND/OR/XOR and constant dependencies, including forward declarations. Boolean initializers support literals, names, negation and logical AND/OR. All declarations are evaluated even if unused; duplicate names, cycles, overflow, invalid types and unsupported initializers are rejected. Constants are substituted before local type inference and backend lowering. This is a restricted subset: static storage, static references, float/wide constants, general constant expressions and Rust-compatible constant shadowing rules remain outstanding. Internal package version remains 0.4.46 pending completion of the milestone.

### v0.4.47 development checkpoint — immutable static storage and provenance

Module-level constants support Boolean, integer (including i128/u128), and f32/f64 initializers in the documented restricted subset. Immutable scalar statics (up to 64 bits) have stable, distinct addresses in read-only executable storage. Shared scalar `&'static T` returns, parameters, explicit local annotations, copies and reborrows are supported. Proven static origin tracking is separate from ordinary input/stack/heap loans; passing or assigning an ordinary short-lived loan as `'static` is rejected. Mutable statics, aggregate/wide static storage and general static reference expressions remain unsupported. The current implementation passed 149 unit/integration tests in separate runs and the offline optimized build. See IMPLEMENTATION_STATUS.md and HANDOFF.md for exact scope and verification. Cargo version remains 0.4.46 pending remaining 0.4.47 work.


### v0.4.47 — Persistent immutable static storage and static lifetime references

Module-level `const` declarations support Boolean, integer (including checked i128/u128), and f32/f64 constant evaluation and dependencies. Immutable `static NAME: T = EXPR;` values are persisted in read-only executable storage; repeated borrows use stable addresses and independently declared statics have distinct storage locations. Initializers support scalar and 128-bit integers, floats, records, arrays, multidimensional arrays and array repetition within the existing compiler-supported layout. `i128`/`u128` static values occupy two little-endian words, aligned to 16 bytes. Aggregates use Blitz's existing eight-byte-per-leaf storage order, not Rust's external ABI layout.

Shared `&'static` scalar, wide and aggregate references can be returned, passed as parameters, forwarded by named bindings and borrowed again, including direct static-returning getter calls as arguments. Wide references use Blitz's private two-word lowering. Static reads and dereferences access the persistent memory object rather than replacing the read with a constant. Proven `STATIC_ORIGIN` is distinct from the ordinary unknown-input provenance marker; local and heap reference lifetime upgrades are rejected. Writable statics and mutable static borrows are unsupported.

Verification for the release: 156 unit and integration tests passed in bounded serial batches, including real x86-64 executable execution, ARM64 VM and ELF virtual execution, rustc differential checks, wide signed/unsigned byte layout and alignment, immutable read-only page checks, and both optimized and unoptimized generated programs. Physical ARM64 hardware is not tested. Full Rust lifetime inference, packed/ABI-compatible aggregate layouts and general static expressions remain unsupported.
