//! Comprehensive v1.2.0 integration test suite covering all 5 steps:
//! - Step 1: Range patterns (`0..=9`, `'a'..='z'`), struct destructuring in `let` & `match`,
//!           `FnMut` mutable-capture closures (`move` + non-`move` scalar stack ref), and
//!           function items passed as values (`v.iter().map(double)` / `apply(double, 21)`).
//! - Step 2: Rich `String` stdlib methods, `const fn` compile-time evaluation,
//!           operator overloading (`Add`/`Sub`/`Mul`/`Div`), and `#[derive(PartialOrd)]`.
//! - Step 3: Native `Command::output()` stdout pipe capture, `fs::rename`/`remove_dir`,
//!           `env::current_dir()`, `thread::sleep_ms()`, and zero-linker TCP sockets.
//! - Step 4: Hardware x86-64 `AtomicI64` (`load`/`store`/`fetch_add`/`compare_exchange`)
//!           and native OS threads (`thread::spawn` + `JoinHandle::join`) with concurrent
//!           atomics and multi-threaded loopback TCP server/client communication.
//! - Step 5: Cargo ecosystem parity: `blitz add` / `blitz remove`, native `tests/*.rs`
//!           integration test auto-discovery in `blitz test`, and `[workspace.dependencies]`
//!           inheritance (`dep = { workspace = true }`).

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEST_ID: AtomicUsize = AtomicUsize::new(0);

fn scratch_dir(tag: &str) -> PathBuf {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("blitz_v12_{tag}_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn compile_and_run_native(tag: &str, src: &str) -> (i32, String, String) {
    let dir = scratch_dir(tag);
    let rs = dir.join("main.rs");
    let exe = dir.join(if cfg!(windows) { "app.exe" } else { "app" });
    fs::write(&rs, src).unwrap();

    let comp = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .args(["native", rs.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "blitz native compile failed for {tag}:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&comp.stdout),
        String::from_utf8_lossy(&comp.stderr)
    );

    let out = Command::new(&exe).output().unwrap();
    let _ = fs::remove_dir_all(&dir);
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn step1_range_patterns_struct_destructuring_fnmut_and_fn_values() {
    let src = r#"
        struct Point {
            x: i32,
            y: i32,
            z: i32,
        }

        fn classify_num(n: i32) -> i32 {
            match n {
                0..=9 => 1,
                10..20 => 2,
                20..=30 => 3,
                _ => 9,
            }
        }

        fn is_lower_ascii(c: u8) -> bool {
            match c {
                97u8..=122u8 => true,
                _ => false,
            }
        }

        fn double(x: i32) -> i32 {
            x * 2
        }

        fn apply<F>(f: F, v: i32) -> i32 {
            f(v)
        }

        fn main() -> i32 {
            // 1. Range patterns (inclusive and exclusive)
            assert_eq!(classify_num(0), 1);
            assert_eq!(classify_num(9), 1);
            assert_eq!(classify_num(10), 2);
            assert_eq!(classify_num(19), 2);
            assert_eq!(classify_num(20), 3);
            assert_eq!(classify_num(30), 3);
            assert_eq!(classify_num(31), 9);
            assert!(is_lower_ascii(97u8));
            assert!(is_lower_ascii(122u8));
            assert!(!is_lower_ascii(65u8));

            // 2. Struct destructuring in `let` and `match`
            let p = Point { x: 4, y: 7, z: 11 };
            let Point { x, y: b, .. } = p;
            assert_eq!(x, 4);
            assert_eq!(b, 7);

            let p0 = Point { x: 0, y: 5, z: 9 };
            let m1 = match p0 {
                Point { x: 0, y, .. } => y * 10,
                Point { x, y, .. } => x + y,
            };
            assert_eq!(m1, 50);

            let p2 = Point { x: 3, y: 6, z: 1 };
            let m2 = match p2 {
                Point { x: 0, y, .. } => y * 10,
                Point { x, y, .. } => x + y,
            };
            assert_eq!(m2, 9);

            // 3. `FnMut` stateful `move` closure
            let mut acc_start = 10i32;
            let mut bump = move |d: i32| -> i32 {
                acc_start = acc_start + d;
                acc_start
            };
            assert_eq!(bump(5), 15);
            assert_eq!(bump(7), 22);

            // 4. `FnMut` non-`move` closure mutating outer local via VecIter::for_each
            let mut nums = Vec::<i32>::new();
            nums.push(1);
            nums.push(2);
            nums.push(3);
            nums.push(4);
            let mut total = 0i32;
            nums.iter().for_each(|v| {
                total += v;
            });
            assert_eq!(total, 10);

            // 5. Function items passed directly as values
            let doubled_sum = nums.iter().map(double).sum();
            assert_eq!(doubled_sum, 20);
            assert_eq!(apply(double, 21), 42);

            println!("step1-ok");
            0
        }
    "#;
    let (code, stdout, stderr) = compile_and_run_native("step1", src);
    assert_eq!(code, 0, "step1 failed: stdout={stdout} stderr={stderr}");
    assert_eq!(stdout.trim(), "step1-ok");
}

#[test]
fn step2_string_stdlib_const_fn_operator_overloading_and_partial_ord() {
    let src = r#"
        const fn fact(n: i32) -> i32 {
            if n <= 1 {
                1
            } else {
                n * fact(n - 1)
            }
        }

        const fn sum_to(n: i32) -> i32 {
            let mut i = 1;
            let mut acc = 0;
            while i <= n {
                acc += i;
                i += 1;
            }
            acc
        }

        const FACT5: i32 = fact(5);
        const TRI10: i32 = sum_to(10);

        #[derive(PartialEq, PartialOrd)]
        struct Vec2 {
            x: i32,
            y: i32,
        }

        impl Add for Vec2 {
            fn add(self, rhs: Vec2) -> Vec2 {
                Vec2 { x: self.x + rhs.x, y: self.y + rhs.y }
            }
        }

        impl Sub for Vec2 {
            fn sub(self, rhs: Vec2) -> Vec2 {
                Vec2 { x: self.x - rhs.x, y: self.y - rhs.y }
            }
        }

        fn main() -> i32 {
            // 1. const fn compile-time evaluation
            assert_eq!(FACT5, 120);
            assert_eq!(TRI10, 55);

            // 2. Rich String stdlib methods
            let raw = String::from("  Hello, Blitz-1.2!  ");
            let trimmed = raw.trim();
            assert!(trimmed.starts_with("Hello"));
            assert!(trimmed.ends_with("1.2!"));
            assert!(trimmed.contains("Blitz"));
            assert_eq!(trimmed.find("Blitz").unwrap_or(999usize), 7usize);
            assert!(trimmed.find("Missing").is_none());

            let sub = trimmed.substr(7usize, 12usize);
            assert!(sub.eq_str("Blitz"));
            let sub2 = sub.clone();
            assert!(sub.eq(&sub2));
            assert_eq!(sub.byte_at(0usize), 66u8);

            let rep = trimmed.replace("Blitz", "Rust");
            assert!(rep.eq_str("Hello, Rust-1.2!"));
            assert!(sub.to_uppercase().eq_str("BLITZ"));
            assert!(sub.to_lowercase().eq_str("blitz"));

            let num_s = String::from("  -4209 ");
            assert_eq!(num_s.parse_i64().unwrap_or(0i64), -4209i64);
            assert_eq!(num_s.parse_i32().unwrap_or(0i32), -4209i32);
            assert!(String::from("abc").parse_i32().is_err());

            let csv = String::from("alpha,beta,gamma");
            assert_eq!(csv.split_count(44u8), 3usize);
            assert!(csv.split_nth(44u8, 0usize).eq_str("alpha"));
            assert!(csv.split_nth(44u8, 1usize).eq_str("beta"));
            assert!(csv.split_nth(44u8, 2usize).eq_str("gamma"));

            // 3. Operator overloading + #[derive(PartialOrd)]
            let a = Vec2 { x: 1, y: 5 };
            let b = Vec2 { x: 2, y: 3 };
            let c = a + b;
            assert_eq!(c.x, 3);
            assert_eq!(c.y, 8);
            let d = c - Vec2 { x: 1, y: 2 };
            assert_eq!(d.x, 2);
            assert_eq!(d.y, 6);

            let p1 = Vec2 { x: 1, y: 10 };
            let p2 = Vec2 { x: 2, y: 0 };
            let p3 = Vec2 { x: 2, y: 5 };
            assert!(p1 < p2);
            assert!(p2 < p3);
            assert!(p3 > p1);
            assert!(p2 <= p2);
            assert!(p3 >= p2);

            println!("step2-ok");
            0
        }
    "#;
    let (code, stdout, stderr) = compile_and_run_native("step2", src);
    assert_eq!(code, 0, "step2 failed: stdout={stdout} stderr={stderr}");
    assert_eq!(stdout.trim(), "step2-ok");
}

#[test]
fn step3_command_output_fs_cwd_and_sleep() {
    let work = scratch_dir("step3_fs");
    let dir_a = work.join("sub_a");
    let file_a = dir_a.join("old.txt");
    let file_b = dir_a.join("new.txt");
    let dir_a_str = dir_a.to_str().unwrap().replace('\\', "/");
    let file_a_str = file_a.to_str().unwrap().replace('\\', "/");
    let file_b_str = file_b.to_str().unwrap().replace('\\', "/");

    let src = format!(
        r#"
        fn main() -> i32 {{
            // 1. Command::output() live stdout pipe capture
            let out = if cfg!(target_os = "windows") {{
                Command::new("cmd").arg("/c").arg("echo").arg("cmd-cap-ok").output()
            }} else {{
                Command::new("/bin/echo").arg("cmd-cap-ok").output()
            }};
            assert_eq!(out.status, 0);
            assert!(out.stdout.trim().eq_str("cmd-cap-ok"));

            // 2. fs::create_dir, write, rename, remove_file, remove_dir
            assert!(fs::create_dir("{dir_a_str}"));
            assert!(fs::write("{file_a_str}", "renamed-payload"));
            assert!(fs::rename("{file_a_str}", "{file_b_str}"));
            assert!(!fs::exists("{file_a_str}"));
            assert!(fs::exists("{file_b_str}"));
            let content = fs::read_to_string("{file_b_str}").unwrap_or(String::new());
            assert!(content.eq_str("renamed-payload"));
            assert!(fs::remove_file("{file_b_str}"));
            assert!(fs::remove_dir("{dir_a_str}"));

            // 3. env::current_dir()
            let cwd = env::current_dir();
            assert!(cwd.len() > 0usize);

            // 4. thread::sleep_ms() + Instant::now()
            let t0 = Instant::now();
            thread::sleep_ms(20u64);
            let dt = t0.elapsed_ms();
            assert!(dt >= 10u64);

            println!("step3-ok");
            0
        }}
        "#
    );
    let (code, stdout, stderr) = compile_and_run_native("step3", &src);
    let _ = fs::remove_dir_all(&work);
    assert_eq!(code, 0, "step3 failed: stdout={stdout} stderr={stderr}");
    assert_eq!(stdout.trim(), "step3-ok");
}

#[test]
fn step4_hardware_atomics_os_threads_and_multithreaded_tcp() {
    // Ephemeral loopback port derived from PID to avoid collisions across runs.
    let port: u16 = 34000 + ((std::process::id() % 10000) as u16);

    let src = format!(
        r#"
        fn atomic_worker(ptr_arg: i64) -> i64 {{
            let ptr = ptr_arg as usize;
            let mut i = 0i32;
            while i < 1000 {{
                let _prev = AtomicI64::fetch_add_ptr(ptr, 1i64);
                i = i + 1;
            }}
            42i64
        }}

        fn tcp_client_worker(port_arg: i64) -> i64 {{
            thread::sleep_ms(25u64);
            let res = TcpStream::connect_local(port_arg as u16);
            match res {{
                Result::Ok(mut stream) => {{
                    let written = stream.write_str("hello-blitz-tcp");
                    stream.close();
                    return written as i64;
                }}
                Result::Err(_) => {{
                    return -1i64;
                }}
            }}
            -1i64
        }}

        fn main() -> i32 {{
            // 1. Single-threaded hardware atomic operations
            let counter = AtomicI64::new(0i64);
            assert_eq!(counter.load(), 0i64);
            assert_eq!(counter.fetch_add(10i64), 0i64);
            assert_eq!(counter.load(), 10i64);
            // Successful CAS (10 -> 15) returns previous value 10
            assert_eq!(counter.compare_exchange(10i64, 15i64), 10i64);
            assert_eq!(counter.load(), 15i64);
            // Failed CAS (expected 99, actual 15) leaves 15 unchanged and returns 15
            assert_eq!(counter.compare_exchange(99i64, 200i64), 15i64);
            assert_eq!(counter.load(), 15i64);
            counter.store(0i64);

            // 2. Two real OS threads concurrently incrementing the same AtomicI64 1000x each
            let shared_ptr = counter.as_ptr() as i64;
            let t1 = thread::spawn(atomic_worker, shared_ptr);
            let t2 = thread::spawn(atomic_worker, shared_ptr);
            let r1 = t1.join();
            let r2 = t2.join();
            assert_eq!(r1, 42i64);
            assert_eq!(r2, 42i64);
            assert_eq!(counter.load(), 2000i64);

            // 3. Multi-threaded zero-linker TCP loopback server + client
            let port = {port}u16;
            match TcpListener::bind_local(port) {{
                Result::Ok(listener) => {{
                    let client_handle = thread::spawn(tcp_client_worker, port as i64);
                    match listener.accept() {{
                        Result::Ok(conn) => {{
                            let received = conn.read_to_string();
                            let sent_bytes = client_handle.join();
                            assert_eq!(sent_bytes, 15i64);
                            assert!(received.eq_str("hello-blitz-tcp"));
                        }}
                        Result::Err(_) => {{
                            let _j = client_handle.join();
                            eprintln!("accept failed");
                            return 3;
                        }}
                    }}
                }}
                Result::Err(_) => {{
                    eprintln!("bind_local failed");
                    return 2;
                }}
            }}

            println!("step4-ok");
            0
        }}
        "#
    );
    let (code, stdout, stderr) = compile_and_run_native("step4", &src);
    assert_eq!(code, 0, "step4 failed: stdout={stdout} stderr={stderr}");
    assert_eq!(stdout.trim(), "step4-ok");
}

#[test]
fn step5_cargo_add_remove_integration_tests_and_workspace_deps() {
    let ws = scratch_dir("step5_ws");

    // Create workspace root with `[workspace.dependencies]`
    fs::write(
        ws.join("Blitz.toml"),
        "[workspace]\nmembers = [\"mathlib\", \"app\"]\n\n[workspace.dependencies]\nmathlib = { path = \"mathlib\" }\n",
    )
    .unwrap();

    // Library member: mathlib
    let mathlib = ws.join("mathlib");
    fs::create_dir_all(mathlib.join("src")).unwrap();
    fs::write(
        mathlib.join("Blitz.toml"),
        "[package]\nname = \"mathlib\"\nversion = \"0.1.0\"\nentry = \"src/lib.rs\"\nbackend = \"native\"\n",
    )
    .unwrap();
    fs::write(
        mathlib.join("src/lib.rs"),
        "pub fn square(x: i32) -> i32 { x * x }\n\n#[test]\nfn unit_square() { assert_eq!(square(4), 16); }\n",
    )
    .unwrap();

    // Extra library to test `blitz add --path` and `blitz remove`
    let extra = ws.join("extra");
    fs::create_dir_all(extra.join("src")).unwrap();
    fs::write(
        extra.join("Blitz.toml"),
        "[package]\nname = \"extra\"\nversion = \"0.1.0\"\nentry = \"src/lib.rs\"\nbackend = \"native\"\n",
    )
    .unwrap();
    fs::write(extra.join("src/lib.rs"), "pub fn bonus() -> i32 { 7 }\n").unwrap();

    // Binary + library member `app` inheriting `mathlib = { workspace = true }`
    // AND having `tests/integration.rs` auto-discovered by `blitz test`!
    let app = ws.join("app");
    fs::create_dir_all(app.join("src")).unwrap();
    fs::create_dir_all(app.join("tests")).unwrap();
    fs::write(
        app.join("Blitz.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nentry = \"src/main.rs\"\nbackend = \"native\"\n\n[dependencies]\nmathlib = { workspace = true }\n",
    )
    .unwrap();
    fs::write(
        app.join("src/lib.rs"),
        "pub fn triple_square(x: i32) -> i32 { mathlib::square(x) * 3 }\n",
    )
    .unwrap();
    fs::write(
        app.join("src/main.rs"),
        "fn main() { println!(\"ws-app={}\", mathlib::square(6)); }\n\n#[test]\nfn main_unit() { assert_eq!(mathlib::square(5), 25); }\n",
    )
    .unwrap();
    fs::write(
        app.join("tests/integration.rs"),
        "#[test]\nfn it_uses_crate_and_ws_dep() {\n    assert_eq!(app::triple_square(3), 27);\n    assert_eq!(mathlib::square(7), 49);\n}\n",
    )
    .unwrap();

    let blitz = env!("CARGO_BIN_EXE_blitz");

    // 1. Run `blitz test` at workspace root: tests mathlib unit + app unit + app/tests/integration.rs!
    let ws_test = Command::new(blitz)
        .current_dir(&ws)
        .arg("test")
        .output()
        .unwrap();
    let ws_out = String::from_utf8_lossy(&ws_test.stdout);
    let ws_err = String::from_utf8_lossy(&ws_test.stderr);
    assert!(
        ws_test.status.success(),
        "workspace blitz test failed:\nstdout: {ws_out}\nstderr: {ws_err}"
    );
    assert!(ws_out.contains("test unit_square ... ok"), "missing mathlib unit test: {ws_out}");
    assert!(ws_out.contains("test main_unit ... ok"), "missing app unit test: {ws_out}");
    assert!(
        ws_out.contains("test it_uses_crate_and_ws_dep ... ok"),
        "missing auto-discovered tests/integration.rs test: {ws_out}"
    );

    // 2. Run `blitz run -p app` at workspace root to verify `[workspace.dependencies]` runtime execution
    let ws_run = Command::new(blitz)
        .current_dir(&ws)
        .args(["run", "-p", "app"])
        .output()
        .unwrap();
    assert!(
        ws_run.status.success(),
        "workspace run failed: {}",
        String::from_utf8_lossy(&ws_run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&ws_run.stdout).trim(), "ws-app=36");

    // 3. `blitz add extra --path ../extra` and `blitz add serde@1.0 --features derive`
    let add1 = Command::new(blitz)
        .current_dir(&app)
        .args(["add", "extra", "--path", "../extra"])
        .output()
        .unwrap();
    assert!(add1.status.success(), "blitz add extra failed: {}", String::from_utf8_lossy(&add1.stderr));
    let add2 = Command::new(blitz)
        .current_dir(&app)
        .args(["add", "serde@1.0", "--features", "derive"])
        .output()
        .unwrap();
    assert!(add2.status.success(), "blitz add serde failed: {}", String::from_utf8_lossy(&add2.stderr));

    let manifest_after_add = fs::read_to_string(app.join("Blitz.toml")).unwrap();
    assert!(manifest_after_add.contains("extra = { path = \"../extra\" }"), "got:\n{manifest_after_add}");
    assert!(
        manifest_after_add.contains("serde = { version = \"1.0\", features = [\"derive\"] }"),
        "got:\n{manifest_after_add}"
    );

    // 4. `blitz remove serde` and `blitz remove extra`
    let rm1 = Command::new(blitz)
        .current_dir(&app)
        .args(["remove", "serde"])
        .output()
        .unwrap();
    assert!(rm1.status.success(), "blitz remove serde failed: {}", String::from_utf8_lossy(&rm1.stderr));
    let rm2 = Command::new(blitz)
        .current_dir(&app)
        .args(["remove", "extra"])
        .output()
        .unwrap();
    assert!(rm2.status.success(), "blitz remove extra failed: {}", String::from_utf8_lossy(&rm2.stderr));

    let manifest_after_rm = fs::read_to_string(app.join("Blitz.toml")).unwrap();
    assert!(!manifest_after_rm.contains("serde"), "got:\n{manifest_after_rm}");
    assert!(!manifest_after_rm.contains("extra"), "got:\n{manifest_after_rm}");
    assert!(manifest_after_rm.contains("mathlib = { workspace = true }"), "got:\n{manifest_after_rm}");

    let _ = fs::remove_dir_all(&ws);
}
