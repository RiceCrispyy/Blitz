# Blitz

Blitz is an independent Rust-compatible compiler under active development, targeting Linux x86-64 first. It includes its own frontend, intermediate representation, ownership analysis, optimizer and native code generation.

Blitz currently supports a restricted subset of Rust and is not ready for production use.

## Build and test

Requires Rust 1.85.1 and Cargo.

```sh
cargo build --release --offline
cargo test --offline
```

## Usage

```sh
./target/release/blitz native examples/native/arithmetic.rs -o arithmetic
```

This is the recovered December 16, 2026 source-only checkpoint, not the missing December 21 build. Historical logs and private development notes are intentionally excluded. Tests must be rerun before promoting.

The independent Linux x86-64 backend supports `print!`, `println!`, `eprint!`,
and `eprintln!` with cooked or raw UTF-8 string literals. Use doubled braces for
literal braces; runtime formatting and the Rust I/O library are not supported.
For example:

```rust
fn main() {
    println!("hello, Blitz");
}
```

The output goes directly to Linux stdout or stderr. These macros do not
implement Rust's output buffering or panic reporting on write errors.

### Packed byte slice objects (Linux x86-64)

The independent native backend accepts `&[u8]` and `&mut [u8]` parameters in
non-main functions with supported non-reference results. It supports
`.len()`, checked `usize` element indexing, mutable element assignment, and
`for byte in buffer.iter_mut()` when the element is only used by immediate
dereference. The parent cannot be accessed during that loop's exclusive
borrow; normal completion, `break`, and `continue` follow loop semantics.

In an object emitted by `blitz native ... --emit object`, declare each byte
slice in the C caller as two consecutive SysV arguments: a byte pointer and
`size_t` element count. For a mutable byte slice, the caller must be the
exclusive user of that valid writable range during the call; for a shared
slice, the valid range must not be mutated during the call. Empty slices may
use a null pointer. This is a Blitz-specific object interface, **not** a Rust
FFI ABI promise. Invalid metadata and out-of-bounds access trap. Fixed-array
coercions, arbitrary subslices, general iterator traits, and slice forwarding
between Rust source functions are not available yet.
