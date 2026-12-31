# Blitz

Blitz is a zero-dependency Rust compiler and build tool targeting instant zero-linker native compilation on **Linux x86-64 (ELF + DWARF v4)**, **Windows x86-64 (PE64 / COFF)**, **macOS (`x86_64` & `aarch64` Mach-O 64-bit)**, **Linux ARM64 (ELF + built-in ARM64 VM)**, and **WebAssembly / WASI (`wasm32` & `wasm32-wasip1` + built-in Wasm/WASI VM)**, alongside a native `Cargo.toml`/`Blitz.toml` build & sparse-registry layer with built-in SHA-256 caching, parallel crate graphs, project scaffolding, and onefile/onedir packaging.

## Highlights (v2.0.0)

- **CTFE, `core` Primitives & Proc-Macro Groups**:
  - **Const Evaluation & Attributes**: `eval_const_usize` supports bitwise ops (`<<`, `>>`, `&`, `|`, `^`), `.ilog10()`, `u8::MAX`–`i32::MAX` bounds, casts, `size_of::<T>()`, and folding `const NAME: usize`; added `#[repr(transparent)]` and local `trait`/`impl` items inside functions.
  - **`core` / `no_std` Primitives & I/O**: `MaybeUninit<T>`, `ManuallyDrop<T>`, `NonNull<T>`, `core::hint::unreachable_unchecked()`, `std::mem::forget()`, `Seek` trait, and `Cursor::seek()`.
  - **Proc-Macro & Build Scripts**: `Group::new(Delimiter, TokenStream)`, `Span::join()`, and `cargo::rustc-link-lib` / `cargo::rustc-link-search` directive parsing in `build.rs`.

## Highlights (v1.9.0)

- **Macros, Stdlib & Cargo Workspace Parity**:
  - **Built-in Macros & Hygiene**: `concat!`, `stringify!`, `option_env!`, `line!`, `column!`, `file!`, `module_path!`, and hygienic `let` renaming inside `macro_rules!` expansions.
  - **Stdlib**: `Cow<T>`, `Cursor`, `ToString` / `Read` / `Write` / `BufRead` traits, and `VecIter::inspect`.
  - **Cargo Workspaces**: `[dev-dependencies]`, `[build-dependencies]` (passed natively into `build.rs`), and `[workspace.package]` inheritance (`version.workspace = true`, `edition.workspace = true`).

## Highlights (v1.8.0)

- **Language, Proc-Macro, Stdlib & Cargo Parity Expansion**:
  - **Language & Type System**: blanket trait implementations (`impl<T: Bound> Trait for T`), `union` types, explicit discriminants on data-carrying enum variants, nested OR-pattern bindings (`A(Some(x)) | B(Some(x))`), `&'static mut` bindings, and `join2` / `select2` async Future combinators.
  - **Proc-Macros & `macro_rules!`**: structured `TokenTree`, `Ident`, `Punct`, `Literal`, `Span::call_site()`, `Delimiter`, `Spacing`, `TokenStream::into_trees()` / `extend()`, and `$crate::` path resolution in `macro_rules!`.
  - **Stdlib**: `Duration`, `Instant::elapsed()`, `BufReader`, `BufWriter`, `Barrier`, `Condvar`, `Vec::sort_by`, and `HashMap::get_or_insert`.
  - **Memory & TLS**: `thread_local! { static ... }` expansion and `std::mem::align_of::<T>()` + `16`-byte `size_of::<i128>()`.
  - **Cargo**: `[target.'cfg(...)'.dependencies]` evaluation and `build.rs` `cargo::rustc-cfg` / `cargo::rustc-env` / `[features]` unification.

## Highlights (v1.7.0)

- **100% Pure-Rust Parity Milestone (Zero-Dependency Native Backend)**:
  - **Async/Await & Futures**: `async fn`, `async { ... }` / `async move { ... }` blocks, `.await`, `Poll<T>`, `Context`, `Future`, and `block_on`.
  - **Procedural Macros & `TokenStream`**: `[lib] proc-macro = true` native host-runner compilation and expansion for `#[proc_macro]`, `#[proc_macro_derive(Name)]`, and `#[proc_macro_attribute]`, with `proc_macro::TokenStream` and `quote! { ... }`.
  - **Generics, Collections, Sync & Paths**: HRTBs (`for<'a>`), GATs (`type Item<'a>`), `Pin<P>`, `BinaryHeap<T>`, `LinkedList<T>`, `OnceLock<T>`, `RwLock<T>`, `mpsc::channel` (`Sender<T>` / `Receiver<T>`), `PathBuf` / `Path`, `FromStr`, and struct-key `HashMap<K, V>`.
  - **Mach-O 64-bit Executables**: `emit_macho64_executable` (`MH_EXECUTE`, `__PAGEZERO`, `__TEXT,__text`, `LC_MAIN`) for `x86_64` and `aarch64` via `--emit macho-exe`.
  - **Real-world Pure-Rust Crates**: native compilation and testing of `hex` encode/decode, `base64` encode, and `itoa`-style integer formatting.

## Highlights (v1.6.0)

- **99% Pure-Rust Language & Stdlib Parity (Zero-Dependency Native Backend)**:
  - **Pattern Matching & Closures**: nested/tuple/`&`/`ref`/`mut` patterns in `match`, `if let`, `while let`, `let`, and `for` (`Some(&v)`, `(&a, &b)`, `(Some(x), Some(y))`), bare `Some`/`Ok`/`Err`/`None` expressions & patterns, and immutable `&T` deref capture in closures.
  - **Traits, Generics & Lifetimes**: `where` clauses on functions/structs/enums/traits/impls, lifetimes after `&` (`&'a T`, `&'_ mut T`) and `'_`, `const N: T` generic parameters, associated-type bounds (`Iterator<Item = Elem>`), `?Sized`, `Fn(...) -> Ret` bounds, `impl Trait for &T`/`()`/`[T]`/`(A,B)` (including `IntoIterator`, `From`, `TryFrom`, `Display`, `Debug`, `Error`, `Hash`), and `()` unit type/expression.
  - **Formatting, `macro_rules!`, Control Flow & Stdlib**: `std::fmt::Formatter`/`Result`/`Error`, `write!`/`writeln!`, `debug_assert*!`, `:meta`/`:path`/`:item`/`:vis`/`:lifetime` & `$(...)?` in `macro_rules!`, `loop` expressions, `if` without `else`, nested `fn` items, `async fn`/`unsafe trait`/`unsafe impl`, range/slice indexing (`s[..end]`, `s[start..]`, `s[start..end]`), `VecIter` combinators (`map`, `filter`, `take_while`, `skip_while`, `peekable`, `eq`), `Option` combinators (`as_ref`, `as_mut`, `map_or`, `map_or_else`, `is_some_and`), `mem::replace`/`size_of`, `HashMap::with_capacity` + `&scalar` keys, and real-world pure-Rust `strsim` algorithms (`generic_hamming`, `generic_levenshtein`, `generic_damerau_levenshtein`) compiled & tested natively.

## Highlights (v1.5.0)

- **Real-world Rust language & stdlib parity (native backend)**:
  - **Attributes & visibility**: inner crate/module attributes (`#![...]`), `#[cfg_attr(...)]`, tolerated lint/opt attrs (`#[allow]`, `#[warn]`, `#[deny]`, `#[forbid]`, `#[inline]`, `#[must_use]`, `#[doc]`, etc.) across items, struct/enum fields, traits, `impl` blocks, and statements, `#[derive(Hash)]`, `pub(crate)` / `pub(super)` / `pub(self)` / `pub(in ...)`, `let _ = expr;`, inline `mod name { ... }`, and `impl Trait` / `impl Fn(...) -> ...` return types (RPIT).
  - **Rich `use` trees & `std::` mapping**: brace-grouped imports (`use a::{b, c as d, self};`), globs (`use m::*;`, `use super::*;`), `extern crate`, and built-in `std::`/`core::`/`alloc::` mapping (`HashMap`, `BTreeMap`, `BTreeSet`, `Rc`, `Arc`, `Cell`, `RefCell`, `Mutex`, `cmp::min`/`max`, `mem::swap`/`replace`).
  - **Lexer & `macro_rules!`**: recursive extraction inside `mod tests`/blocks, `(...)`/`[...]`/`{...}` bodies, `#[macro_export]`, `br"..."` raw byte strings, `\xNN` / `\u{...}` / line-continuation escapes, multibyte UTF-8 char literals, and scientific-notation float literals (`1e-5`).
  - **Types, iterators & coercions**: polymorphic tuples (`(A, B)` with any element types, `Vec<(A, B)>`), `for (a, b) in ...` / `for _ in ...` / `for mut x in ...`, method turbofish (`.parse::<i32>()`), chained postfix indexing (`expr[i]`), universal `Iterator` `for..in` (any type with `fn next(&mut self) -> Option<T>`), `VecIter` combinators (`nth`, `last`, `rev`, `cloned`, `copied`, `enumerate`, `zip`, `chain`), Deref coercions (`&Vec<T> -> &[T]`, `&String -> &str`, including generic functions), `String == &str`, and `Box<dyn Trait>`.
  - **Extended formatting & stdlib**: `format!`/`println!`/`eprintln!` specifiers (`{:#?}`, `{:>W}`, `{:<W}`, `{:^W}`, `{:0W}`, `{:.P}`, `{:x}`, `{:X}`, `{:b}`, `{:o}`), rich `String`/`&str` methods (`lines`, `split`, `split_whitespace`, `chars`, `bytes`, `as_bytes`, `strip_prefix`/`suffix`, `trim_start`/`end`, `parse::<T>`), `char`/integer/float methods (`is_alphabetic`, `to_digit`, `sqrt`, `floor`, `ceil`, `round`, `trunc`, `abs`, `clamp`, `pow`, `saturating_sub`, `abs_diff`, `is_power_of_two`), and `Rc<T>`, `Arc<T>`, `Cell<T>`, `RefCell<T>`, `BTreeMap<K, V>`, `BTreeSet<T>`.
  - **CLI & testing**: `--fast` accepted anywhere before `--`, `--manifest-path <PATH>` (and `=<PATH>`) honored natively, `#[ignore]` and `#[should_panic]` supported in `blitz test --fast`.
- **v1.4.0 systems & dev tools**: `UdpSocket`, `SystemTime`, `os::random_u64`, WASI clock/random, true source line numbers in DWARF v4 `.debug_line`, Levenshtein `did you mean` diagnostics, `blitz fmt`, `blitz lint`/`clippy`, `blitz doc`, `blitz test --doc`, `blitz watch`, `[[bin]]`/`--bin`/`--example` discovery, and `blitz update`.

## Highlights (v1.2.0)

- **Zero-linker native & portable backends**:
  - Standalone executables in milliseconds: static ELF64 on Linux x86-64, PE32+ (`.exe` with least-privilege multi-DLL dynamic IAT imports: `KERNEL32.dll`, `WS2_32.dll`, `ucrtbase.dll`) on Windows x86-64, ELF64 + virtual CPU execution on ARM64, and **WebAssembly 1.0 (`wasm32`) & WASI (`wasm32-wasip1`)** modules with real stdout/stderr/`proc_exit` (`blitz wasm [--wasi]`, `blitz vm-wasm`, `--emit wasm|wasi`).
  - Relocatable objects, debug symbols & static libraries: Linux **ELF64 `.o`** with **DWARF v4** (`.debug_info`, `.debug_abbrev`, `.debug_str`, `.debug_line`, `--emit elf-debug` / `-g`), Windows **PE/COFF `.obj`** (`--emit coff`), **macOS Mach-O 64-bit `.o`** (`--emit macho` for `x86_64-apple-darwin`, `--emit macho-arm64` for `aarch64-apple-darwin`), and standard `ar` static archives **`.a` / `.lib`** (`--emit archive`, `--emit lib`) with `/` symbol index.
  - **Linear-scan x86-64 register allocation** (loop-weighted callee-saved `r12..r15` allocation) and an optimizing CFG pipeline (**leaf function inlining, basic-block copy propagation, constant/comparison/branch folding, fallthrough jump elimination, intra-block CSE, loop-invariant code motion (LICM), and fixed-point DCE**).
- **Independent Rust-subset compiler**: Custom declarative `macro_rules!` expander (`src/macros.rs`), lexer/parser with `line:col` caret diagnostics, demand-driven monomorphizer (`src/mono.rs`), desugaring & RAII pass (`src/desugar.rs`), constraint type inference, SSA IR, CFG-aware optimizer, and ownership/borrow/provenance checker supporting:
  - Declarative **`macro_rules!`** with multi-arm matching, `$x:expr|ident|ty|lit|stmt|block|tt`, `$( ... ),*` / `$( ... ),+` repetitions, and recursive expansion
  - Full integer widths (`i8`–`i128`, `u8`–`u128`, `isize`, `usize`), `f32`/`f64`, `bool`, `char`/byte literals (`'A'`, `b'A'`), `type` aliases, and first-class `&str` / `&'static str` slices (`.len()`, `.is_empty()`, `.as_ptr()`, `==`/`!=`, `match` on strings, runtime string I/O)
  - Automatic **`Drop` / RAII** scope-exit, early-return, and loop cleanup (LIFO order) for user `impl Drop` types as well as built-in heap collections
  - Dynamic heap collections, slices, iterators, rich `String` stdlib & formatting: built-in generic `Vec<T>` for **both scalars AND arbitrary structs/tuples/unit & tagged data enums** (`v[i]`, `v[i] = x`, `for x in &v`, `vec![...]` / `vec![v; n]`), first-class **`&[T]` slices** (`v.as_slice()`, `&v[a..b]`, `s[i]`, `for x in s`, `.len()`, `.get()`, `.first()`, `.last()`), functional **`Iterator` pipelines** (`v.iter().filter(|x| ...).map(|x| ...).for_each(...) / .fold(...) / .sum() / .collect() / .any() / .all() / .count()` with inferred closure parameters & function items as values), `HashMap<K, V>` & `HashSet<T>` (integer, `bool`, and FNV-1a `&str` keys), owned `String` (`.trim()`, `.starts_with()`, `.ends_with()`, `.contains()`, `.find()`, `.substr()`, `.replace()`, `.to_uppercase()`, `.to_lowercase()`, `.parse_i64()`, `.parse_i32()`, `.split_count()`, `.split_nth()`, `.clone()`, `.eq()`, `.byte_at()`), and `format!("...", args...)` with `{}` and `{:?}`
  - `struct` (including field shorthand `Point { x, y }`, **struct destructuring in `let` and `match`** `Point { x, y: b, .. }`, chained `.field` access `pts[0].x`, nested, generic & `#[repr(C)]`), `#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Debug)]`, **operator overloading via traits (`Add`/`Sub`/`Mul`/`Div`) and `PartialOrd` (`<`/`<=`/`>`/`>=`)**, fixed multidimensional arrays (`for x in arr`), tuples with destructuring, unit & tagged data `enum`s, exhaustive destructuring `match` with **range patterns (`0..=9`, `10..20`)**, **match guards (`n if cond => ...`) & bindings**, `if let`, `while let`, and **labeled loops** (`'outer: loop/while/for`, `break 'outer`, `continue 'outer`)
  - **`const fn` compile-time evaluation** (`const fn fact(n: i32) -> i32`, recursive & loop `const fn` evaluated at compile time in `const` initializers)
  - Built-in `Option<T>` and `Result<T, E>` prelude with `?` error propagation, generic structs/enums/impls/functions with type inference & turbofish (`foo::<T>(...)`)
  - `trait` declarations, default methods, `impl Trait for Type`, `impl Trait` parameters (`&impl Area`), bounded generic static dispatch (`T: TraitA + TraitB`), and dynamic dispatch **trait objects (`&dyn Trait`)** across x86-64, ARM64, and WebAssembly
  - Capturing closures (`[move] |x: T| ...`), **`FnMut` mutable-capture closures** (`move` `&mut self` + non-`move` scalar stack references), **function items passed as values** (`nums.iter().map(double)` / `apply(double, 21)`), and higher-order generic functions
  - `impl` blocks, inherent methods (`&self`, `&mut self`, `self`, `Self`), associated functions, and `Box<T>` auto-deref
  - **Native OS systems stdlib, hardware atomics, OS threads & zero-linker TCP networking** (zero libc / zero pthreads / zero linker on Linux & Windows):
    - `io::read_line`, `io::read_stdin`, `fs::write`, `fs::read_to_string`, `fs::exists`, `fs::remove_file`, `fs::remove_dir`, `fs::rename`, `fs::create_dir`, `fs::create_dir_all`, `env::arg_count`, `env::arg`, `env::var`, `env::current_dir`, `Instant::now()` / `.elapsed_ns()` / `.elapsed_ms()`, `thread::sleep_ms`
    - Subprocess execution & live stdout capture: `process::exec`, `Command::new(...).arg(...).status()`, and **`Command::new(...).arg(...).output() -> Output { status, stdout }`** (native pipes via `pipe2`/`fork`/`dup2` on Linux and `CreatePipe`/`CreateProcessA` on Windows)
    - **Hardware x86-64 atomics & native OS threads**: `AtomicI64` (`new`, `load`, `store`, `fetch_add`, `compare_exchange`, `as_ptr`, `load_ptr`, `fetch_add_ptr` emitting `lfence`/`xchg`/`lock xadd`/`lock cmpxchg`) and **`thread::spawn(worker, arg) -> JoinHandle` / `handle.join() -> i64`** (Linux `mmap` + `SYS_clone` + `SYS_futex` + `munmap`; Windows `CreateThread` + `WaitForSingleObject`)
    - **Zero-linker TCP networking**: `TcpListener::bind_local`, `.accept`, `TcpStream::connect_local`, `.write_str`, `.read_to_string`, `.close` with RAII `Drop` (raw Linux socket syscalls / on-demand Windows `WS2_32.dll`)
  - Conditional compilation & compile-time macros: `#[cfg(...)]` (on items & statements, supporting `feature`, `target_os`, `target_arch`, `test`, `not`, `all`, `any`), `cfg!(...)`, `env!("...")`, and `include_str!("...")` (including `$OUT_DIR/...`)
  - Safe references, reborrows, lifetime bounds, `static`/`const`, `Box<T>` heap ownership with drop flags, and `unsafe` raw pointers
  - Standard macros & native testing: `assert!`, `assert_eq!`, `assert_ne!`, `panic!`, `todo!`, `unreachable!`, `print!`/`println!`/`eprint!`/`eprintln!` (with `{}` and `{:?}`), plus `#[test]` native unit-test execution via `blitz test [FILE.rs | filter]`
  - Full C ABI / FFI interop (integers, pointers, `f32`/`f64` floats, and **`#[repr(C)]` struct-by-value** up to 8 bytes): `extern "C" { fn ...; }` with mandatory `unsafe`, `#[no_mangle] pub extern "C" fn ...` exports, ELF64 `SHN_UNDEF` & COFF `.obj`/`.a`/`.lib` relocations for `gcc`/`ld` linking (SysV AMD64 & Win64 ABI), and zero-linker Windows PE64 multi-DLL FFI (`KERNEL32.dll`, `ucrtbase.dll`)
  - Multi-file `mod`/`use` resolution, **native `Cargo.toml` & `Blitz.toml` parsing**, `[workspace]` multi-member topological orchestration (`-p <pkg>`) with **`[workspace.dependencies]` inheritance (`dep = { workspace = true }`)**, **`blitz add` / `blitz remove`**, **native `tests/*.rs` integration test auto-discovery** in `blitz test`, `[features]` (`--features`, `--no-default-features`, `--all-features`), native-first `build.rs` scripts (`cargo:rustc-cfg`, `cargo:rustc-env`, `cargo:rerun-if-changed`, `OUT_DIR`), SemVer dependency resolver + official **crates.io Sparse Registry Index** client (`index.crates.io` NDJSON + `BLITZ_SPARSE_INDEX` mirror + transitive resolution + tarball SHA-256 `cksum` verification) + **`Blitz.lock`** (`--locked`, `--offline`, `blitz tree`, `blitz lock`), and a **native incremental SHA-256 build cache** (`target/blitz/cache/`)
- **Cargo-compatible project & build tooling**:
  - `blitz new <name>` / `blitz init` (`Blitz.toml` + `Cargo.toml` dual scaffolding or `--blitz-only`)
  - `blitz add <crate[@ver]> [--path <p>] [--git <url>] [--features f1,f2] [--workspace]` & `blitz remove <crate>`
  - `blitz --fast <file.rs>` / `blitz --fast build|run` — compiles natively in milliseconds and falls back seamlessly to cached `rustc` for full `std`/external-crate programs
  - `blitz bench <file.rs>` — compares Blitz zero-linker native compile time against uncached and cached `rustc`
  - `blitz cached`, `blitz graph`, `blitz release --onefile|--onedir`, `blitz doctor`, and Cargo pass-through (`build`, `run`, `test`, `check`, `clean`, `fmt`, `clippy`, `doc`)

## Build and test

```sh
cargo build --release --offline
cargo test --offline
```

## Quick start

```sh
# Check toolchain and run built-in native & ARM64 self-tests
blitz doctor

# Compile and run instantly with the zero-linker native backend
blitz --fast examples/native/showcase.rs

# Benchmark Blitz independent native vs rustc
blitz bench examples/native/showcase.rs

# Scaffold and run a Blitz-native project
blitz new hello_blitz --blitz-only
cd hello_blitz && blitz run
```

See [development status](IMPLEMENTATION_STATUS.md) and [implementation plan](IMPLEMENTATION_PLAN.md) for detailed milestones and verification notes.
