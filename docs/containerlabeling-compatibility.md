# ContainerLabeling compatibility audit (December 1, 2026)

Repository: https://github.com/apimentel-blp/ContainerLabeling (default branch `master`).

## What was inspected

The GitHub connector successfully provided the repository's top-level directory listing, the lists of files in `RustLabelApp/` and `RustLabelCore/`, and the actual contents of `RustLabelApp/Cargo.toml`, `RustLabelCore/Cargo.toml`, and `RustLabelApp/build.rs`. Attempts to retrieve some nested `src/*.rs` files returned HTTP 404. The complete repository was **not** cloned or compiled locally because the terminal lacks outbound GitHub DNS/network access. No complete-project build or benchmark is claimed here.

## Observed project structure

- `RustLabelApp` is an edition-2021 GUI executable package (version 2.0.0). Its dependencies include eframe/egui, serde/serde_json, fontdue, qrcode, printpdf, barcoders, image and tokio, as well as a path dependency on `../RustLabelCore`.
- `RustLabelCore` is an edition-2021 library package (version 0.1.0). Its dependencies include bundled SQLite via rusqlite, serde/serde_json, tokio, tokio-util, tiberius, thiserror and chrono; `tempfile` is a dev dependency.
- `RustLabelApp/build.rs` prints `cargo:rerun-if-changed` directives and, for Windows, generates an `.ico` from `assets/app-icon.png`, then uses `winres` to embed it.
- Both Rust package directories contain Cargo.lock files and Bazel BUILD.bazel files. The repository also includes a Visual Studio solution and a separate `ContainerLabeling/` directory.

## What is actually supported

`blitz build`, `blitz run`, `blitz check`, and `blitz test` currently delegate to Cargo. On a machine with the project checked out and its dependencies available, this is the only current route that is even intended to build the full application.

`blitz graph` has an experimental, independent build graph, but *does not support* Cargo.toml registry dependency resolution, procedural-macro compilation, or build scripts. It cannot build the real project on its own.

`blitz native` and `blitz ir` support only Blitz's small `i32` function subset. This codebase requires far more extensive Rust language support: modules, structs, enums, traits, generics, closures, async/await, attribute/procedural macros, borrowing, strings, FFI, build scripts and platform-specific dependencies. These features are **not** supported by the independent frontend/backend.

## Recommended benchmark protocol when sources and dependencies are available

1. Baseline: run `cargo build --release --locked` and `cargo test --locked` in `RustLabelCore` and `RustLabelApp`, recording Rust/toolchain versions and failure reasons.
2. Repeat builds unchanged; modify one `RustLabelCore` source file, then one `RustLabelApp` source file; capture which crates compile (Cargo `-vv` or build logs).
3. Execute the corresponding `blitz build` commands. Right now those are Cargo passthroughs; any claimed improvement from them would be misleading.
4. Once native Cargo support and Blitz-owned incremental caching cover this dependency graph, compare like-for-like compiler flags, target triples, debug/release modes, build caches and source revisions. Test cross-platform builds and Windows icon resource behavior separately.

This audit is based on **inspected repository manifests and build script**, not a successful full-project test.
