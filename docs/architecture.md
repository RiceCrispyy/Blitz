# Architecture and milestones

Current boundary: CLI -> CompilerBackend -> RustcBackend -> native executable. Cargo project mode is a separate transitional path.

Next: add a build-unit graph and a versioned artifact cache. Keys must cover compiler identity, target, source inputs, dependency artifacts, flags, features, relevant environment and generated inputs. Unknown inputs must cause a cache bypass. Publish artifacts atomically, verify integrity and test concurrent access. Do not assume one .rs file is a compilation unit. Build scripts and procedural macros require special care.

Later: isolate pinned rustc internal APIs in an adapter; introduce owned IR and codegen interfaces, integrate Cranelift, implement frontend and semantic analysis progressively, then native backend and self-hosting. Benchmark against Cargo/rustc using cold, warm, no-change and edited builds; check executable behavior as well as build times.

## v0.0.3
The discovery adapter reads rustc dep-info before cache lookup and after compilation. Its parser accepts escaped spaces and checks dummy rules; unsupported formats fail closed. Cache keys include discovered paths and content. This is conservative but costs a frontend invocation on each hit. Future work: build-unit graph, crate artifacts, and a sound fast-path for discovery.

## Crate graph v1

The graph command validates dependencies and cycles, topologically orders crates, discovers source inputs with rustc dep-info, and fingerprints each crate with its direct dependency keys (which recursively encode transitive dependencies). Immutable rlib artifacts are passed through --extern and dependency search paths. Cache hits verify artifact checksums. The prototype assumes stable external toolchain inputs and a trusted cache, and is sequential.

### Backend adapter (0.0.6)
All transitional rustc commands share backend command construction, including dependency discovery and graph workers. The backend environment setting participates in cache identity. Object-generation probes distinguish an installed backend from a merely recognized CLI option. Cranelift execution is not verified on the stable offline toolchain.

## Independent frontend

The experimental frontend module owns tokenization and AST construction; it is not yet connected to code generation.

### Direct ELF executable output (v0.1.0)
The native backend lays out functions after a Linux entry stub, resolves internal rel32 calls, and emits ET_EXEC with a read/execute PT_LOAD and non-executable PT_GNU_STACK. It publishes executable output by same-directory rename. No external linker is invoked. The object output path is retained. Fixed-address static output is Linux x86-64 only; no external symbols, Rust runtime or full Rust ABI support yet.
