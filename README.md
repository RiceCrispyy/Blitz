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

See [development status](IMPLEMENTATION_STATUS.md) and [implementation plan](IMPLEMENTATION_PLAN.md) for progress and limitations.
