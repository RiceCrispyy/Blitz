//! End-to-end tests for Blitz v0.8.0 Tier 1 features:
//! - Line:column source diagnostics with caret pointers
//! - `?` error propagation operator on `Option<T>` and `Result<T, E>`
//! - `#[derive(Clone, Copy, PartialEq, Eq)]` + struct `==`/`!=`
//! - Automatic `Drop` / RAII (LIFO order, early return, loop iterations, auto-freed `Vec`/`String`)
//! - `Vec<T>` indexing (`v[i]`, `v[i] = x`), `for x in &v` / `for x in arr`, `format!`, and `HashMap<K, V>`
//! - Native zero-linker OS file I/O (`fs::write`, `fs::exists`, `fs::read_to_string`) & CLI args (`env::arg_count`, `env::arg`)

use blitz::{arm64, arm_codegen, ir, native, optimizer};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
static EXEC_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn temp_path(label: &str, ext: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "blitz-v08-{}-{}-{label}{ext}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

fn run_native_and_arm(source: &str, expected_code: i32, expected_stdout: &str) {
    let module = ir::compile_source(source)
        .unwrap_or_else(|e| panic!("compile failed: {e}\nsource:\n{source}"));
    for optimized in [false, true] {
        let mut m = module.clone();
        if optimized {
            optimizer::optimize(&mut m);
        }
        let arm_elf =
            arm_codegen::executable(&m).unwrap_or_else(|e| panic!("ARM64 emit failed: {e}"));
        let mut cpu = arm64::Cpu::default();
        let code = cpu
            .run_elf(&arm_elf, 5_000_000)
            .unwrap_or_else(|e| panic!("ARM64 VM failed: {e}"));
        assert_eq!(
            code,
            (expected_code & 0xff) as u64,
            "ARM64 exit mismatch (opt={optimized})"
        );
        assert_eq!(
            String::from_utf8_lossy(&cpu.stdout),
            expected_stdout,
            "ARM64 stdout mismatch (opt={optimized})"
        );

        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        {
            let bytes =
                native::pe_executable(&m).unwrap_or_else(|e| panic!("PE64 emit failed: {e}"));
            let exe = temp_path(if optimized { "opt" } else { "dbg" }, ".exe");
            fs::write(&exe, bytes).unwrap();
            let out = Command::new(&exe).output().unwrap();
            let _ = fs::remove_file(&exe);
            assert_eq!(
                out.status.code(),
                Some(expected_code),
                "PE64 exit mismatch (opt={optimized})"
            );
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                expected_stdout,
                "PE64 stdout mismatch (opt={optimized})"
            );
        }
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            use std::os::unix::fs::PermissionsExt;
            let _guard = EXEC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let bytes = native::executable(&m).unwrap_or_else(|e| panic!("ELF emit failed: {e}"));
            let exe = temp_path(if optimized { "opt" } else { "dbg" }, "");
            fs::write(&exe, bytes).unwrap();
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
            let out = Command::new(&exe).output().unwrap();
            let _ = fs::remove_file(&exe);
            assert_eq!(
                out.status.code(),
                Some(expected_code & 0xff),
                "ELF exit mismatch (opt={optimized})"
            );
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                expected_stdout,
                "ELF stdout mismatch (opt={optimized})"
            );
        }
    }
}

#[test]
fn line_col_diagnostics_and_try_operator() {
    let err = ir::compile_source("fn main() -> i32 {\n    let x = 1\n    x\n}").unwrap_err();
    assert!(err.contains("line 3:"), "expected line:col diagnostic, got:\n{err}");
    assert!(err.contains('^'), "expected caret pointer in diagnostic, got:\n{err}");

    // `?` inside non-Option/Result function must be rejected.
    let bad_try = ir::compile_source(
        r#"
        fn get() -> Option<i32> { Option::Some(1) }
        fn main() -> i32 { get()? }
        "#,
    );
    assert!(bad_try.is_err(), "'?' in i32-returning fn must fail");

    run_native_and_arm(
        r#"
        fn safe_div(a: i32, b: i32) -> Option<i32> {
            if b == 0 { Option::<i32>::None } else { Option::Some(a / b) }
        }

        fn chain_opt(a: i32, b: i32, c: i32) -> Option<i64> {
            let x = safe_div(a, b)?;
            let y = safe_div(x, c)?;
            Option::Some((y as i64) * 10i64)
        }

        fn parse_pos(x: i32) -> Result<i32, i32> {
            if x > 0 { Result::<i32, i32>::Ok(x) } else { Result::<i32, i32>::Err(-9) }
        }

        fn sum_pos(a: i32, b: i32) -> Result<i32, i32> {
            let x = parse_pos(a)?;
            let y = parse_pos(b)?;
            Result::<i32, i32>::Ok(x + y)
        }

        fn main() -> i32 {
            let o1 = chain_opt(24, 3, 2).unwrap_or(0i64) as i32; // 40
            let o2 = chain_opt(24, 0, 2).unwrap_or(5i64) as i32; // 5
            let r1 = sum_pos(3, 4).unwrap_or(0);                 // 7
            let r2 = match sum_pos(3, -1) {
                Result::Ok(v) => v,
                Result::Err(e) => -e,                            // 9
            };
            let ans = o1 + o2 + r1 + r2;
            println!("ans={}", ans);
            ans
        }
        "#,
        61,
        "ans=61\n",
    );
}

#[test]
fn derive_clone_copy_and_partial_eq() {
    run_native_and_arm(
        r#"
        #[derive(Clone, Copy, PartialEq, Eq)]
        struct Vec2 {
            x: i32,
            y: i32,
        }

        #[derive(Clone, Copy, PartialEq)]
        enum Mode {
            Fast,
            Safe,
        }

        fn same_clone<T: Clone + PartialEq>(a: &T, b: &T) -> bool {
            let c = a.clone();
            c.eq(b)
        }

        fn main() -> i32 {
            let a = Vec2 { x: 3, y: 4 };
            let b = a.clone();
            let c = Vec2 { x: 3, y: 5 };
            assert_eq!(a, b);
            assert_ne!(a, c);
            assert!(same_clone(&a, &b));
            assert!(!same_clone(&a, &c));
            let m = Mode::Fast;
            let m2 = m.clone();
            assert_eq!(m, m2);
            println!("ok=1");
            1
        }
        "#,
        1,
        "ok=1\n",
    );
}

#[test]
fn automatic_drop_raii_lifo_and_early_return() {
    run_native_and_arm(
        r#"
        struct Guard { id: i32 }
        impl Drop for Guard {
            fn drop(&mut self) {
                println!("drop:{}", self.id);
            }
        }

        fn make_guard(id: i32) -> Guard {
            Guard { id }
        }

        fn early_return_test(stop: bool) -> i32 {
            let g1 = Guard { id: 10 };
            let g2 = Guard { id: 20 };
            if stop {
                return 7;
            }
            let _keep = g1.id + g2.id;
            0
        }

        fn main() -> i32 {
            let a = make_guard(1);
            let b = Guard { id: 2 };
            let r = early_return_test(true);
            for k in 0..2 {
                let loop_g = Guard { id: 100 + k };
                let _v = loop_g.id;
            }
            // Vec and String auto-drop without manual `.free()`
            let v = vec![10i32, 20i32, 30i32];
            let s = format!("vlen={} r={}", v.len(), r);
            println!("done {} a={} b={}", s, a.id, b.id);
            r
        }
        "#,
        7,
        "drop:20\ndrop:10\ndrop:100\ndrop:101\ndone vlen=3 r=7 a=1 b=2\ndrop:2\ndrop:1\n",
    );
}

#[test]
fn vec_indexing_for_in_format_and_hashmap() {
    run_native_and_arm(
        r#"
        fn check_vec_and_format() -> i32 {
            // Vec indexing v[i], v[i] = x, and for-in iteration
            let mut v = vec![1i32, 2i32, 3i32, 4i32];
            v[1] = 20;
            let mut vsum = 0;
            for x in &v {
                vsum += x;
            }
            assert_eq!(vsum, 28); // 1 + 20 + 3 + 4

            // Array for-in iteration
            let arr: [i32; 3] = [5, 6, 7];
            let mut asum = 0;
            for n in arr {
                asum += n;
            }
            assert_eq!(asum, 18);

            // format! macro
            let label = format!("v={} a={} ok={}", vsum, asum, true);
            assert_eq!(label.as_str(), "v=28 a=18 ok=true");
            println!("{}", label);
            vsum + asum
        }

        fn check_int_hashmap() -> i32 {
            // HashMap<i32, i32> with growth/rehash past initial cap=16
            let mut imap: HashMap<i32, i32> = HashMap::new();
            for i in 1..=20 {
                imap.insert(i, i * 10);
            }
            assert_eq!(imap.len(), 20usize);
            assert_eq!(imap.get(15).unwrap_or(0), 150);
            imap.insert(15, 155);
            assert_eq!(imap.get(15).unwrap_or(0), 155);
            assert_eq!(imap.remove(15).unwrap_or(0), 155);
            assert!(!imap.contains_key(15));
            assert_eq!(imap.len(), 19usize);
            imap.get(20).unwrap_or(0)
        }

        fn check_str_hashmap() -> i32 {
            // HashMap<&str, i32> with FNV-1a string keys
            let mut smap: HashMap<&str, i32> = HashMap::new();
            smap.insert("alpha", 11);
            smap.insert("beta", 22);
            smap.insert("gamma", 33);
            smap.insert("beta", 25);
            assert_eq!(smap.len(), 3usize);
            let ssum = smap.get("alpha").unwrap_or(0)
                + smap.get("beta").unwrap_or(0)
                + smap.get("gamma").unwrap_or(0);
            assert_eq!(ssum, 69);
            assert_eq!(smap.remove("alpha").unwrap_or(0), 11);
            assert!(smap.get("alpha").is_none());
            ssum
        }

        fn main() -> i32 {
            let a = check_vec_and_format();
            let b = check_int_hashmap();
            let c = check_str_hashmap();
            println!("a={} b={} c={}", a, b, c);
            c
        }
        "#,
        69,
        "v=28 a=18 ok=true\na=46 b=200 c=69\n",
    );
}

#[test]
fn native_os_file_io_and_cli_args() {
    let source = r#"
        fn main() -> i32 {
            let argc = env::arg_count();
            assert!(argc >= 4usize);
            let a1 = env::arg(1usize).unwrap_or(String::new());
            let a2 = env::arg(2usize).unwrap_or(String::new());
            let path = env::arg(3usize).unwrap_or(String::new());
            let payload = format!("a1={} a2={} argc={}", a1, a2, argc);
            assert!(fs::write(path.as_str(), payload.as_str()));
            assert!(fs::exists(path.as_str()));
            let read_back = fs::read_to_string(path.as_str()).unwrap_or(String::new());
            assert_eq!(read_back.as_str(), payload.as_str());
            println!("read={}", read_back);
            0
        }
    "#;
    let module = ir::compile_source(source).expect("compile OS I/O & CLI args program");
    let data_file = temp_path("io_data", ".txt");

    for optimized in [false, true] {
        let mut m = module.clone();
        if optimized {
            optimizer::optimize(&mut m);
        }
        let _ = fs::remove_file(&data_file);

        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        let out = {
            let bytes = native::pe_executable(&m).expect("emit PE64");
            let exe = temp_path(if optimized { "os_opt" } else { "os_dbg" }, ".exe");
            fs::write(&exe, bytes).unwrap();
            let o = Command::new(&exe)
                .args(["hello", "two words", data_file.to_str().unwrap()])
                .output()
                .expect("run PE64 OS test");
            let _ = fs::remove_file(&exe);
            o
        };

        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        let out = {
            use std::os::unix::fs::PermissionsExt;
            let _guard = EXEC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let bytes = native::executable(&m).expect("emit ELF64");
            let exe = temp_path(if optimized { "os_opt" } else { "os_dbg" }, "");
            fs::write(&exe, bytes).unwrap();
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
            let o = Command::new(&exe)
                .args(["hello", "two words", data_file.to_str().unwrap()])
                .output()
                .expect("run ELF64 OS test");
            let _ = fs::remove_file(&exe);
            o
        };

        assert!(
            out.status.success(),
            "OS test failed (opt={optimized}): status={:?} stderr={}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "read=a1=hello a2=two words argc=4\n"
        );
        let disk_content = fs::read_to_string(&data_file).expect("file written by Blitz must exist on disk");
        assert_eq!(disk_content, "a1=hello a2=two words argc=4");
        let _ = fs::remove_file(&data_file);
    }
}
