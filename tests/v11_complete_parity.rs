//! Comprehensive v1.1.0 integration test suite covering all 4 post-v1.0.0 waves:
//! - Wave 1: `macro_rules!`, match guards & bindings, labeled loops, `#[derive(Default, Debug)]` + `{:?}`
//! - Wave 2: non-scalar `Vec<T>` (structs & data enums), `&[T]` slices (`as_slice`, `&v[a..b]`),
//!           and functional `Iterator` pipelines (`iter().filter().map().fold()/.sum()/.collect()/.any()/.all()/.count()`)
//! - Wave 3: WASI (`wasm32-wasip1`) stdout/stderr/exit execution, macOS Mach-O 64-bit (`x86_64` & `aarch64`),
//!           and DWARF v4 `.debug_info`/`.debug_line` in Linux ELF64 (verified with `readelf` on Linux)
//! - Wave 4: native OS runtime (`io::read_line`/`read_stdin`, `fs::create_dir_all`/`remove_file`,
//!           `process::exec`/`Command`), native `Cargo.toml` `--fast` builds, and official
//!           `index.crates.io` sparse registry index resolution (`BLITZ_SPARSE_INDEX`).

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static TEST_ID: AtomicUsize = AtomicUsize::new(0);

fn scratch_dir(tag: &str) -> PathBuf {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("blitz_v11_{tag}_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn compile_and_run_native(tag: &str, src: &str, stdin_bytes: Option<&[u8]>) -> (i32, String, String) {
    let dir = scratch_dir(tag);
    let rs = dir.join("main.rs");
    let exe = dir.join(if cfg!(windows) { "app.exe" } else { "app" });
    fs::write(&rs, src).unwrap();

    let status = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .args(["native", rs.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .status()
        .unwrap();
    assert!(status.success(), "blitz native compile failed for {tag}");

    let mut child = Command::new(&exe)
        .stdin(if stdin_bytes.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(input) = stdin_bytes {
        child.stdin.as_mut().unwrap().write_all(input).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let _ = fs::remove_dir_all(&dir);
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn wave1_macros_match_guards_labeled_loops_and_derive_default_debug() {
    let src = r#"
        macro_rules! sum_exprs {
            ($x:expr) => { $x };
            ($first:expr, $($rest:expr),+) => { ($first) + sum_exprs!($($rest),+) };
        }

        macro_rules! define_getter {
            ($fname:ident, $val:expr) => {
                fn $fname() -> i32 { $val }
            };
        }

        define_getter!(base_ten, 10);

        #[derive(Default, Debug, Clone, PartialEq)]
        struct Point {
            x: i32,
            y: i32,
        }

        #[derive(Default, Debug, Clone)]
        enum Event {
            Idle,
            Click(i32, i32),
            Move { dx: i32, dy: i32 },
        }

        fn classify(n: i32) -> i32 {
            match n {
                v if v < 0 => -v,
                0 => 100,
                v if v > 10 && v % 2 == 0 => v * 2,
                other => other + 1,
            }
        }

        fn main() -> i32 {
            // 1. macro_rules! multi-arm + item expansion
            let s = sum_exprs!(base_ten(), 20, 12);
            assert_eq!(s, 42);

            // 2. Match guards + scalar bindings + enum guards
            assert_eq!(classify(-7), 7);
            assert_eq!(classify(0), 100);
            assert_eq!(classify(14), 28);
            assert_eq!(classify(13), 14);

            let ev = Event::Click(3, 9);
            let ev_val = match ev {
                Event::Click(a, b) if a + b == 12 => a * b,
                Event::Click(a, b) => a + b,
                Event::Move { dx, dy } if dx > 0 => dx + dy,
                _ => 0,
            };
            assert_eq!(ev_val, 27);

            // 3. Labeled loops (`break 'outer` & `continue 'outer`)
            let mut hits = 0i32;
            let mut found = 0i32;
            'outer: for i in 1..=5 {
                let mut j = 1i32;
                while j <= 5 {
                    if i == 2 && j == 2 {
                        j += 1;
                        continue 'outer;
                    }
                    if i == 4 && j == 3 {
                        found = i * 10 + j;
                        break 'outer;
                    }
                    hits += 1;
                    j += 1;
                }
            }
            // i=1: 5 hits; i=2: j=1 (1 hit), j=2 -> continue 'outer; i=3: 5 hits; i=4: j=1,2 (2 hits), j=3 -> break 'outer
            assert_eq!(hits, 13);
            assert_eq!(found, 43);

            // 4. #[derive(Default, Debug)] + `{:?}` formatting
            let p0 = Point::default();
            assert_eq!(p0.x, 0);
            assert_eq!(p0.y, 0);
            let p1 = Point { x: 3, y: 4 };
            let ev0 = Event::default();
            let ev1 = Event::Move { dx: 5, dy: -2 };
            println!("p1={:?}", p1);
            println!("ev0={:?} ev1={:?}", ev0, ev1);
            let formatted = format!("debug:{:?}", p1);
            assert!(formatted.eq_str("debug:Point { x: 3, y: 4 }"));
            0
        }
    "#;
    let (code, stdout, stderr) = compile_and_run_native("wave1", src, None);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("p1=Point { x: 3, y: 4 }"), "stdout: {stdout}");
    assert!(stdout.contains("ev0=Idle ev1=Move { dx: 5, dy: -2 }"), "stdout: {stdout}");
}

#[test]
fn wave2_non_scalar_vec_slices_and_functional_iterators() {
    let src = r#"
        #[derive(Clone, PartialEq)]
        struct Point {
            x: i32,
            y: i32,
        }

        enum Shape {
            Empty,
            Circle(i32),
            Rect { w: i32, h: i32 },
        }

        fn sum_slice(s: &[i32]) -> i32 {
            let mut total = 0i32;
            for x in s {
                total += x;
            }
            total
        }

        fn main() -> i32 {
            // 1. Vec<Point> (struct elements, growth past initial cap, index & for-in)
            let mut pts: Vec<Point> = Vec::new();
            let mut k = 1i32;
            while k <= 10 {
                pts.push(Point { x: k, y: k * 2 });
                k += 1;
            }
            assert_eq!(pts.len(), 10usize);
            assert_eq!(pts[0].x, 1);
            assert_eq!(pts[9].y, 20);
            let mut pt_sum = 0i32;
            for p in &pts {
                pt_sum += p.x + p.y;
            }
            assert_eq!(pt_sum, 165); // 3 * (1..=10) = 3 * 55

            // 2. Vec<Shape> (tagged data enum elements)
            let mut shapes: Vec<Shape> = Vec::new();
            shapes.push(Shape::Empty);
            shapes.push(Shape::Circle(5));
            shapes.push(Shape::Rect { w: 4, h: 6 });
            let mut area = 0i32;
            for sh in &shapes {
                match sh {
                    Shape::Empty => {}
                    Shape::Circle(r) => { area += r * r * 3; }
                    Shape::Rect { w, h } => { area += w * h; }
                }
            }
            assert_eq!(area, 99); // 75 + 24

            // 3. First-class &[T] slices: as_slice(), &v[a..b], s[i], subslice, for-in
            let nums = vec![10, 20, 30, 40, 50];
            let all: &[i32] = nums.as_slice();
            assert_eq!(all.len(), 5usize);
            assert_eq!(all[2], 30);
            assert_eq!(sum_slice(all), 150);

            let mid: &[i32] = &nums[1..4];
            assert_eq!(mid.len(), 3usize);
            assert_eq!(mid[0], 20);
            assert_eq!(sum_slice(mid), 90);

            let tail = &nums[3..];
            assert_eq!(sum_slice(tail), 90);

            // 4. Functional Iterator pipelines with inferred closure params & captures
            let factor = 10i32;
            let mapped = vec![1, 2, 3, 4, 5]
                .iter()
                .filter(|x| x > 2)
                .map(|x| x * factor)
                .collect();
            assert_eq!(mapped.len(), 3usize);
            assert_eq!(mapped[0], 30);
            assert_eq!(mapped[1], 40);
            assert_eq!(mapped[2], 50);

            let total = nums.iter().filter(|x| x >= 20).map(|x| x / 10).sum();
            assert_eq!(total, 14); // 2 + 3 + 4 + 5

            let folded = mid.iter().fold(100i32, |acc, x| acc + x);
            assert_eq!(folded, 190);

            assert!(nums.iter().any(|x| x == 40));
            assert!(!nums.iter().any(|x| x == 99));
            assert!(nums.iter().all(|x| x >= 10));
            assert_eq!(nums.iter().filter(|x| x > 25).count(), 3usize);

            // Struct iterator -> map struct to scalar -> sum
            let x_sum = pts.iter().map(|p| p.x).sum();
            assert_eq!(x_sum, 55);
            0
        }
    "#;
    let (code, _stdout, stderr) = compile_and_run_native("wave2", src, None);
    assert_eq!(code, 0, "stderr: {stderr}");
}

#[test]
fn wave3_wasi_macho_and_dwarf_v4_targets() {
    // 1. WASI (`wasm32-wasip1`): compile with stdout/stderr/exit and run in built-in WASI VM
    let wasi_src = r#"
        fn main() -> i32 {
            println!("wasi-hello {}", 42);
            println!("neg={}", -12345);
            eprintln!("wasi-err-ok");
            7
        }
    "#;
    let mut wasi_mod = blitz::ir::compile_source(wasi_src).unwrap();
    blitz::optimizer::optimize(&mut wasi_mod);
    let wasi_bytes = blitz::wasm::compile_wasi_module(&wasi_mod).unwrap();
    assert_eq!(&wasi_bytes[..4], b"\0asm");
    assert!(wasi_bytes.windows(22).any(|w| w == b"wasi_snapshot_preview1"));
    assert!(wasi_bytes.windows(6).any(|w| w == b"_start"));

    let res = blitz::wasm::exec_wasi(&wasi_bytes, 2_000_000).unwrap();
    assert_eq!(res.exit_code, 7);
    assert_eq!(String::from_utf8_lossy(&res.stdout), "wasi-hello 42\nneg=-12345\n");
    assert_eq!(String::from_utf8_lossy(&res.stderr), "wasi-err-ok\n");

    // Also test CLI `blitz wasm --wasi` + `blitz vm-wasm`
    let dir = scratch_dir("wave3");
    let rs = dir.join("wasi_app.rs");
    let wasm_path = dir.join("wasi_app.wasm");
    fs::write(&rs, wasi_src).unwrap();
    let st = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .args(["wasm", "--wasi", rs.to_str().unwrap(), "-o", wasm_path.to_str().unwrap()])
        .status()
        .unwrap();
    assert!(st.success());
    let vm_out = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .args(["vm-wasm", wasm_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(vm_out.status.code(), Some(7));
    assert_eq!(String::from_utf8_lossy(&vm_out.stdout), "wasi-hello 42\nneg=-12345\n");

    // 2. macOS Mach-O 64-bit relocatable objects (x86_64-apple-darwin & aarch64-apple-darwin)
    let obj_src = r#"
        fn add_one(x: i32) -> i32 { x + 1 }
        fn main() -> i32 { add_one(41) }
    "#;
    let obj_rs = dir.join("obj.rs");
    fs::write(&obj_rs, obj_src).unwrap();
    let macho_x64 = dir.join("x64.o");
    let macho_arm = dir.join("arm64.o");
    assert!(Command::new(env!("CARGO_BIN_EXE_blitz"))
        .args(["native", obj_rs.to_str().unwrap(), "-o", macho_x64.to_str().unwrap(), "--emit", "macho"])
        .status()
        .unwrap()
        .success());
    assert!(Command::new(env!("CARGO_BIN_EXE_blitz"))
        .args(["native", obj_rs.to_str().unwrap(), "-o", macho_arm.to_str().unwrap(), "--emit", "macho-arm64"])
        .status()
        .unwrap()
        .success());
    let bx64 = fs::read(&macho_x64).unwrap();
    assert_eq!(u32::from_le_bytes(bx64[0..4].try_into().unwrap()), blitz::macho::MH_MAGIC_64);
    assert_eq!(u32::from_le_bytes(bx64[4..8].try_into().unwrap()), blitz::macho::CPU_TYPE_X86_64);
    assert!(bx64.windows(9).any(|w| w == b"_add_one\0"));
    assert!(bx64.windows(6).any(|w| w == b"_main\0"));

    let barm = fs::read(&macho_arm).unwrap();
    assert_eq!(u32::from_le_bytes(barm[0..4].try_into().unwrap()), blitz::macho::MH_MAGIC_64);
    assert_eq!(u32::from_le_bytes(barm[4..8].try_into().unwrap()), blitz::macho::CPU_TYPE_ARM64);
    assert!(barm.windows(9).any(|w| w == b"_add_one\0"));

    // 3. DWARF v4 debug info in Linux ELF64 object
    let dbg_obj = dir.join("debug.o");
    assert!(Command::new(env!("CARGO_BIN_EXE_blitz"))
        .args(["native", obj_rs.to_str().unwrap(), "-o", dbg_obj.to_str().unwrap(), "--emit", "elf-debug"])
        .status()
        .unwrap()
        .success());
    let bdbg = fs::read(&dbg_obj).unwrap();
    assert_eq!(&bdbg[..4], b"\x7fELF");
    assert!(bdbg.windows(11).any(|w| w == b".debug_info"));
    assert!(bdbg.windows(11).any(|w| w == b".debug_line"));
    assert!(bdbg.windows(13).any(|w| w == b".debug_abbrev"));
    assert!(bdbg.windows(10).any(|w| w == b".debug_str"));

    // On Linux, verify with GNU `readelf --debug-dump=info --debug-dump=decodedline`!
    #[cfg(target_os = "linux")]
    {
        let re = Command::new("readelf")
            .args(["--debug-dump=info", "--debug-dump=decodedline", dbg_obj.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(re.status.success(), "readelf failed: {}", String::from_utf8_lossy(&re.stderr));
        let dump = String::from_utf8_lossy(&re.stdout);
        assert!(dump.contains(concat!("Blitz ", env!("CARGO_PKG_VERSION"))), "missing producer in readelf: {dump}");
        assert!(dump.contains("add_one"), "missing subprogram add_one in readelf: {dump}");
        assert!(dump.contains("obj.rs"), "missing source file in decodedline: {dump}");
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn wave4_native_os_runtime_stdin_fs_and_process_command() {
    let dir = scratch_dir("wave4_os");
    let nested = dir.join("alpha").join("beta");
    let fpath = nested.join("hello.txt");
    let nested_str = nested.to_str().unwrap().replace('\\', "/");
    let fpath_str = fpath.to_str().unwrap().replace('\\', "/");
    let exec_snippet = if cfg!(windows) {
        r#"let rc1 = process::exec("cmd.exe /c exit 0");
           assert_eq!(rc1, 0);
           let rc2 = Command::new("cmd.exe").arg("/c").arg("exit").arg("9").status();
           assert_eq!(rc2, 9);"#
    } else {
        r#"let rc1 = process::exec("true");
           assert_eq!(rc1, 0);
           let rc2 = Command::new("sh").arg("-c").arg("'exit 9'").status();
           assert_eq!(rc2, 9);"#
    };

    let src = format!(
        r#"
        fn main() -> i32 {{
            let line1 = io::read_line();
            let rest = io::read_stdin();
            println!("L1=[{{}}] REST=[{{}}]", line1, rest);
            assert!(line1.eq_str("blitz-input"));
            assert!(rest.eq_str("second-line"));

            assert!(fs::create_dir_all("{nested_str}"));
            assert!(fs::write("{fpath_str}", "native-os-ok"));
            assert!(fs::exists("{fpath_str}"));
            assert!(fs::remove_file("{fpath_str}"));
            assert!(!fs::exists("{fpath_str}"));

            {exec_snippet}
            0
        }}
        "#
    );

    let (code, stdout, stderr) = compile_and_run_native("wave4_os_run", &src, Some(b"blitz-input\nsecond-line"));
    assert_eq!(code, 0, "stdout: {stdout}\nstderr: {stderr}");
    assert!(stdout.contains("L1=[blitz-input] REST=[second-line]"), "stdout: {stdout}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn wave4_native_cargo_toml_and_sparse_registry_index() {
    let dir = scratch_dir("wave4_cargo_sparse");

    // 1. Set up a local sparse index mirror (RFC 2789 paths) + local vendor cache:
    //    `helper` (1.2.0, yanked 1.3.0 skipped!) transitively depends on `base` (^2.0 -> 2.1.0)!
    let sparse_root = dir.join("sparse-index");
    fs::create_dir_all(sparse_root.join("he").join("lp")).unwrap();
    fs::create_dir_all(sparse_root.join("ba").join("se")).unwrap();
    fs::write(
        sparse_root.join("he").join("lp").join("helper"),
        concat!(
            r#"{"name":"helper","vers":"1.2.0","deps":[{"name":"base","req":"^2.0","optional":false,"kind":"normal"}],"cksum":"0000","yanked":false}"#,
            "\n",
            r#"{"name":"helper","vers":"1.3.0","deps":[],"cksum":"1111","yanked":true}"#,
            "\n"
        ),
    ).unwrap();
    fs::write(
        sparse_root.join("ba").join("se").join("base"),
        r#"{"name":"base","vers":"2.1.0","deps":[],"cksum":"2222","yanked":false}"#,
    ).unwrap();

    // Populate local crate cache under `vendor/`
    let reg_root = dir.join("local-reg");
    let helper_src = reg_root.join("helper-1.2.0").join("src");
    let base_src = reg_root.join("base-2.1.0").join("src");
    fs::create_dir_all(&helper_src).unwrap();
    fs::create_dir_all(&base_src).unwrap();
    fs::write(base_src.join("lib.rs"), "pub fn magic() -> i32 { 21 }\n").unwrap();
    fs::write(helper_src.join("lib.rs"), "pub fn doubled() -> i32 { base::magic() * 2 }\n").unwrap();

    // 2. Create a standard Cargo.toml project (NO Blitz.toml!) with Cargo-only sections too!
    let proj = dir.join("cargo_only_app");
    fs::create_dir_all(proj.join("src")).unwrap();
    fs::write(
        proj.join("Cargo.toml"),
        r#"[package]
name = "cargo-only-app"
version = "0.2.0"
edition = "2024"
publish = false
authors = ["Blitz Team"]

[features]
default = ["greet"]
greet = []

[dependencies]
helper = "^1.0"

[profile.release]
opt-level = 3
"#,
    ).unwrap();
    fs::write(
        proj.join("src").join("main.rs"),
        r#"
        fn main() -> i32 {
            let v = helper::doubled();
            if cfg!(feature = "greet") {
                println!("cargo-native={}", v);
            }
            assert_eq!(v, 42);
            0
        }
        "#,
    ).unwrap();

    // 3. Run `blitz --fast run --offline` in the Cargo-only project using BLITZ_SPARSE_INDEX + BLITZ_REGISTRY!
    let run_out = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .current_dir(&proj)
        .env("BLITZ_SPARSE_INDEX", &sparse_root)
        .env("BLITZ_REGISTRY", &reg_root)
        .args(["--fast", "run", "--offline"])
        .output()
        .unwrap();
    assert!(
        run_out.status.success(),
        "blitz --fast run failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run_out.stdout),
        String::from_utf8_lossy(&run_out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&run_out.stdout).contains("cargo-native=42"),
        "stdout: {}",
        String::from_utf8_lossy(&run_out.stdout)
    );

    // 4. Verify `blitz tree --offline` shows transitive sparse-index resolution (skipping yanked 1.3.0!)
    let tree_out = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .current_dir(&proj)
        .env("BLITZ_SPARSE_INDEX", &sparse_root)
        .env("BLITZ_REGISTRY", &reg_root)
        .args(["tree", "--offline"])
        .output()
        .unwrap();
    assert!(tree_out.status.success());
    let tree = String::from_utf8_lossy(&tree_out.stdout);
    assert!(tree.contains("helper v1.2.0"), "tree: {tree}");
    assert!(tree.contains("base v2.1.0"), "tree: {tree}");
    assert!(!tree.contains("1.3.0"), "yanked 1.3.0 should be skipped: {tree}");

    // 5. Verify sparse index path conventions (RFC 2789)
    assert_eq!(blitz::registry::sparse_index_relpath("a"), "1/a");
    assert_eq!(blitz::registry::sparse_index_relpath("cc"), "2/cc");
    assert_eq!(blitz::registry::sparse_index_relpath("syn"), "3/s/syn");
    assert_eq!(blitz::registry::sparse_index_relpath("Serde"), "se/rd/serde");

    let _ = fs::remove_dir_all(&dir);
}
