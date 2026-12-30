//! Integration tests for Blitz's Cargo-competitor CLI & project tooling:
//! `blitz new`, `blitz init`, `Blitz.toml` native-first projects, `--fast` mode
//! with automatic `rustc` fallback, `blitz bench`, and enhanced `blitz doctor`.

use std::{fs, path::PathBuf, process::Command, sync::atomic::{AtomicUsize, Ordering}};

const BLITZ: &str = env!("CARGO_BIN_EXE_blitz");
static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn scratch(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "blitz-proj-{}-{}-{label}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn blitz_new_and_native_manifest_workflow() {
    let root = scratch("new-app");
    let app_dir = root.join("hello_blitz");

    // 1. Scaffold a Blitz-only project (no Cargo.toml needed!).
    let new_out = Command::new(BLITZ)
        .current_dir(&root)
        .args(["new", "hello_blitz", "--blitz-only"])
        .output()
        .unwrap();
    assert!(new_out.status.success(), "stderr: {}", String::from_utf8_lossy(&new_out.stderr));
    assert!(app_dir.join("Blitz.toml").is_file());
    assert!(!app_dir.join("Cargo.toml").exists());
    assert!(app_dir.join("src/main.rs").is_file());

    // 2. Check, build, run, and clean WITHOUT rustc!
    let check = Command::new(BLITZ)
        .current_dir(&app_dir)
        .env("BLITZ_RUSTC", "/nonexistent/rustc")
        .arg("check")
        .output()
        .unwrap();
    assert!(check.status.success(), "check stderr: {}", String::from_utf8_lossy(&check.stderr));

    let build = Command::new(BLITZ)
        .current_dir(&app_dir)
        .env("BLITZ_RUSTC", "/nonexistent/rustc")
        .args(["build", "--release"])
        .output()
        .unwrap();
    assert!(build.status.success(), "build stderr: {}", String::from_utf8_lossy(&build.stderr));
    assert!(app_dir.join(format!("target/release/hello_blitz{}", std::env::consts::EXE_SUFFIX)).is_file());

    let run = Command::new(BLITZ)
        .current_dir(&app_dir)
        .env("BLITZ_RUSTC", "/nonexistent/rustc")
        .arg("run")
        .output()
        .unwrap();
    assert!(run.status.success(), "run stderr: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "Hello, Blitz!\n");

    let clean = Command::new(BLITZ)
        .current_dir(&app_dir)
        .arg("clean")
        .output()
        .unwrap();
    assert!(clean.status.success());
    assert!(!app_dir.join("target").exists());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn blitz_init_and_lib_scaffolding() {
    let root = scratch("init-lib");
    let lib_dir = root.join("my_math");

    let out = Command::new(BLITZ)
        .current_dir(&root)
        .args(["new", "my_math", "--lib"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(lib_dir.join("Blitz.toml").is_file());
    assert!(lib_dir.join("Cargo.toml").is_file());
    assert!(lib_dir.join("src/lib.rs").is_file());

    let init_dir = root.join("init_demo");
    fs::create_dir_all(&init_dir).unwrap();
    let init = Command::new(BLITZ)
        .current_dir(&init_dir)
        .arg("init")
        .output()
        .unwrap();
    assert!(init.status.success(), "{}", String::from_utf8_lossy(&init.stderr));
    assert!(init_dir.join("Blitz.toml").is_file());
    assert!(init_dir.join("Cargo.toml").is_file());
    assert!(init_dir.join("src/main.rs").is_file());
    // Second init must refuse to overwrite existing Blitz.toml.
    assert!(!Command::new(BLITZ).current_dir(&init_dir).arg("init").status().unwrap().success());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn fast_mode_runs_natively_and_falls_back_to_rustc() {
    let dir = scratch("fast-mode");

    // 1. Pure Blitz program runs natively in milliseconds without rustc.
    let native_rs = dir.join("native_demo.rs");
    fs::write(
        &native_rs,
        "fn main() { let mut s = 0; for i in 1..=6 { s += i; } println!(\"sum={}\", s); }\n",
    ).unwrap();
    let fast_native = Command::new(BLITZ)
        .current_dir(&dir)
        .env("BLITZ_RUSTC", "/nonexistent/rustc")
        .args(["--fast"])
        .arg(&native_rs)
        .output()
        .unwrap();
    assert!(fast_native.status.success(), "stderr: {}", String::from_utf8_lossy(&fast_native.stderr));
    assert_eq!(String::from_utf8_lossy(&fast_native.stdout), "sum=21\n");
    assert!(String::from_utf8_lossy(&fast_native.stderr).contains("independent backend"));

    // 2. Program using std::collections::BTreeMap automatically falls back to cached rustc.
    let std_rs = dir.join("std_demo.rs");
    fs::write(
        &std_rs,
        "use std::collections::BTreeMap; fn main() { let mut m = BTreeMap::new(); m.insert(\"k\", 42); println!(\"{}\", m[\"k\"]); }\n",
    ).unwrap();
    let fast_fallback = Command::new(BLITZ)
        .current_dir(&dir)
        .env("BLITZ_CACHE_DIR", dir.join("cache"))
        .args(["--fast"])
        .arg(&std_rs)
        .output()
        .unwrap();
    assert!(fast_fallback.status.success(), "stderr: {}", String::from_utf8_lossy(&fast_fallback.stderr));
    assert_eq!(String::from_utf8_lossy(&fast_fallback.stdout).trim(), "42");
    assert!(String::from_utf8_lossy(&fast_fallback.stderr).contains("falling back"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn blitz_bench_and_doctor_self_tests() {
    let dir = scratch("bench");
    let src = dir.join("demo.rs");
    fs::write(&src, "fn main() { let mut s = 0; for i in 0..10 { s += i; } println!(\"{}\", s); }\n").unwrap();

    let bench = Command::new(BLITZ).arg("bench").arg(&src).output().unwrap();
    assert!(bench.status.success(), "bench stderr: {}", String::from_utf8_lossy(&bench.stderr));
    let stdout = String::from_utf8_lossy(&bench.stdout);
    assert!(stdout.contains("Blitz native (zero-linker)"), "{stdout}");
    assert!(stdout.contains("rustc -O (uncached)"), "{stdout}");
    assert!(stdout.contains("Speedup"), "{stdout}");

    let doc = Command::new(BLITZ).arg("doctor").output().unwrap();
    assert!(doc.status.success(), "doctor stderr: {}", String::from_utf8_lossy(&doc.stderr));
    let doc_out = String::from_utf8_lossy(&doc.stdout);
    assert!(doc_out.contains("[OK] Independent native backend"), "{doc_out}");
    assert!(doc_out.contains("[OK] ARM64 virtual CPU: self-test verified"), "{doc_out}");
    assert!(doc_out.contains("[OK] Content-addressed cache: built-in pure-Rust SHA-256"), "{doc_out}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn blitz_native_test_runner_and_assert_macros() {
    let dir = scratch("native_tests");
    let src = dir.join("unit.rs");
    fs::write(
        &src,
        r#"
        fn add(a: i32, b: i32) -> i32 { a + b }

        #[test]
        fn test_math() {
            assert!(add(2, 3) == 5);
            assert_eq!(add(10, 32), 42);
            assert_ne!(add(1, 1), 3);
        }

        #[test]
        fn test_strings() {
            let s = "blitz";
            assert_eq!(s, "blitz");
            assert_ne!(s, "other");
            assert_eq!(s.len(), 5usize);
        }

        fn main() -> i32 { 0 }
        "#,
    )
    .unwrap();

    // Run all #[test] functions natively.
    let pass = Command::new(BLITZ).arg("test").arg(&src).output().unwrap();
    assert!(pass.status.success(), "stderr: {}", String::from_utf8_lossy(&pass.stderr));
    let out = String::from_utf8_lossy(&pass.stdout);
    assert!(out.contains("running 2 tests"), "{out}");
    assert!(out.contains("test test_math ... ok"), "{out}");
    assert!(out.contains("test test_strings ... ok"), "{out}");
    assert!(out.contains("test result: ok. 2 passed; 0 failed"), "{out}");

    // Filter by substring.
    let filtered = Command::new(BLITZ).arg("test").arg(&src).arg("strings").output().unwrap();
    assert!(filtered.status.success());
    let fout = String::from_utf8_lossy(&filtered.stdout);
    assert!(fout.contains("running 1 test"), "{fout}");
    assert!(fout.contains("test test_strings ... ok"), "{fout}");
    assert!(!fout.contains("test_math"), "{fout}");

    // Failing assert_eq! exits 101 with diagnostic on stderr.
    let fail_src = dir.join("fail.rs");
    fs::write(
        &fail_src,
        r#"
        #[test]
        fn test_boom() {
            assert_eq!(2 + 2, 5, "math broke");
        }
        "#,
    )
    .unwrap();
    let fail = Command::new(BLITZ).arg("test").arg(&fail_src).output().unwrap();
    assert_eq!(fail.status.code(), Some(101), "panic/assert failure must exit 101");
    let ferr = String::from_utf8_lossy(&fail.stderr);
    assert!(ferr.contains("panicked: math broke"), "{ferr}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn blitz_multi_crate_path_dependencies_and_tests() {
    let root = scratch("workspace");
    let lib_dir = root.join("mathlib");
    let app_dir = root.join("app");
    fs::create_dir_all(lib_dir.join("src")).unwrap();
    fs::create_dir_all(app_dir.join("src")).unwrap();

    fs::write(
        lib_dir.join("Blitz.toml"),
        "[package]\nname = \"mathlib\"\nversion = \"0.1.0\"\nentry = \"src/lib.rs\"\nbackend = \"native\"\n",
    )
    .unwrap();
    fs::write(
        lib_dir.join("src/lib.rs"),
        r#"
        pub struct Vec2 { pub x: i32, pub y: i32 }
        impl Vec2 {
            pub fn new(x: i32, y: i32) -> Vec2 { Vec2 { x, y } }
            pub fn norm_sq(&self) -> i32 { self.x * self.x + self.y * self.y }
        }
        pub fn dot(a: &Vec2, b: &Vec2) -> i32 {
            a.x * b.x + a.y * b.y
        }
        "#,
    )
    .unwrap();

    fs::write(
        app_dir.join("Blitz.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nentry = \"src/main.rs\"\nbackend = \"native\"\n\n[dependencies]\nmathlib = { path = \"../mathlib\" }\n",
    )
    .unwrap();
    fs::write(
        app_dir.join("src/main.rs"),
        r#"
        use mathlib::Vec2;
        use mathlib::dot;

        #[test]
        fn test_dep_dot() {
            let a = Vec2::new(3, 4);
            let b = Vec2::new(2, 5);
            assert_eq!(a.norm_sq(), 25);
            assert_eq!(dot(&a, &b), 26);
        }

        fn main() -> i32 {
            let a = Vec2::new(3, 4);
            let b = Vec2::new(2, 5);
            let d = dot(&a, &b);
            println!("dot={} norm={}", d, a.norm_sq());
            d
        }
        "#,
    )
    .unwrap();

    let chk = Command::new(BLITZ).current_dir(&app_dir).arg("check").output().unwrap();
    assert!(chk.status.success(), "check stderr: {}", String::from_utf8_lossy(&chk.stderr));

    let run = Command::new(BLITZ).current_dir(&app_dir).arg("run").output().unwrap();
    assert_eq!(run.status.code(), Some(26), "run stderr: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "dot=26 norm=25\n");

    let tst = Command::new(BLITZ).current_dir(&app_dir).arg("test").output().unwrap();
    assert!(tst.status.success(), "test stderr: {}", String::from_utf8_lossy(&tst.stderr));
    let tout = String::from_utf8_lossy(&tst.stdout);
    assert!(tout.contains("test test_dep_dot ... ok"), "{tout}");
    assert!(tout.contains("test result: ok. 1 passed; 0 failed"), "{tout}");

    let _ = fs::remove_dir_all(&root);
}


