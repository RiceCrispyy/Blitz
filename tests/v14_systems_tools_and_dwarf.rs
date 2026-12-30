//! Comprehensive v1.4.0 integration test suite covering:
//! - Step 5: UDP sockets (`UdpSocket::bind_local`, `.send_to_local`, `.recv_string`),
//!           `TcpStream::connect_ipv4`, `fs::append`/`is_file`/`is_dir`/`file_size`,
//!           `env::temp_dir()`, `SystemTime::unix_secs`/`unix_millis`, cryptographic
//!           `os::random_u64()`, and WASI `clock_time_get` + `random_get`.
//! - Step 6: True source line numbers in DWARF v4 `.debug_info`/`.debug_line`,
//!           Levenshtein `did you mean '...'?` typo suggestions, and native static
//!           linter (`blitz lint` / `blitz clippy` with `-D warnings`).
//! - Step 7: Native formatter (`blitz fmt [--check]`), native HTML/Markdown doc
//!           generator (`blitz doc`), native doctest runner (`blitz test --doc`),
//!           multi-binary `[[bin]]` / `--bin` & `--example` / `--examples` discovery,
//!           `blitz update`, and `blitz watch --once`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEST_ID: AtomicUsize = AtomicUsize::new(0);

fn scratch_dir(tag: &str) -> PathBuf {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("blitz_v14_{tag}_{}_{id}", std::process::id()));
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
fn step5_udp_tcp_ipv4_fs_metadata_append_system_time_and_os_entropy() {
    let work = scratch_dir("step5_fs");
    let fpath = work.join("log.txt");
    let work_str = work.to_str().unwrap().replace('\\', "/");
    let fpath_str = fpath.to_str().unwrap().replace('\\', "/");
    let udp_port: u16 = 37000 + ((std::process::id() % 5000) as u16);
    let tcp_port: u16 = udp_port + 1;

    let src = format!(
        r#"
        fn udp_sender(port_arg: i64) -> i64 {{
            thread::sleep_ms(20u64);
            match UdpSocket::bind_local(0u16) {{
                Result::Ok(sock) => {{
                    let n = sock.send_to_local(port_arg as u16, "udp-blitz-ok");
                    return n as i64;
                }}
                Result::Err(_) => {{
                    return -1i64;
                }}
            }}
            -1i64
        }}

        fn tcp_v4_client(port_arg: i64) -> i64 {{
            thread::sleep_ms(20u64);
            match TcpStream::connect_ipv4(127u8, 0u8, 0u8, 1u8, port_arg as u16) {{
                Result::Ok(mut st) => {{
                    let n = st.write_str("ipv4-ok");
                    st.close();
                    return n as i64;
                }}
                Result::Err(_) => {{
                    return -1i64;
                }}
            }}
            -1i64
        }}

        fn main() -> i32 {{
            // 1. fs::write, fs::append, fs::is_file, fs::is_dir, fs::file_size, env::temp_dir
            assert!(fs::is_dir("{work_str}"));
            assert!(!fs::is_file("{work_str}"));
            assert!(fs::write("{fpath_str}", "hello "));
            assert!(fs::append("{fpath_str}", "world!"));
            assert!(fs::is_file("{fpath_str}"));
            assert!(!fs::is_dir("{fpath_str}"));
            assert_eq!(fs::file_size("{fpath_str}"), 12i64);
            let txt = fs::read_to_string("{fpath_str}").unwrap();
            assert!(txt.eq_str("hello world!"));
            assert!(env::temp_dir().len() > 0usize);

            // 2. SystemTime::unix_secs & unix_millis
            let secs = SystemTime::unix_secs();
            let ms = SystemTime::unix_millis();
            assert!(secs > 1700000000u64);
            assert!(ms >= secs * 1000u64);

            // 3. Cryptographic OS entropy (os::random_u64)
            let r1 = os::random_u64();
            let r2 = os::random_u64();
            assert_ne!(r1, r2);

            // 4. Multi-threaded UDP loopback
            let uport = {udp_port}u16;
            match UdpSocket::bind_local(uport) {{
                Result::Ok(srv) => {{
                    let sh = thread::spawn(udp_sender, uport as i64);
                    let msg = srv.recv_string();
                    let sent = sh.join();
                    assert_eq!(sent, 12i64);
                    assert!(msg.eq_str("udp-blitz-ok"));
                }}
                Result::Err(_) => {{
                    eprintln!("udp bind failed");
                    return 2;
                }}
            }}

            // 5. TcpStream::connect_ipv4(127, 0, 0, 1, port)
            let tport = {tcp_port}u16;
            match TcpListener::bind_local(tport) {{
                Result::Ok(lis) => {{
                    let ch = thread::spawn(tcp_v4_client, tport as i64);
                    match lis.accept() {{
                        Result::Ok(conn) => {{
                            let got = conn.read_to_string();
                            assert_eq!(ch.join(), 7i64);
                            assert!(got.eq_str("ipv4-ok"));
                        }}
                        Result::Err(_) => {{
                            let _j = ch.join();
                            return 3;
                        }}
                    }}
                }}
                Result::Err(_) => {{
                    return 4;
                }}
            }}

            println!("step5-ok");
            0
        }}
        "#
    );
    let (code, stdout, stderr) = compile_and_run_native("step5", &src);
    let _ = fs::remove_dir_all(&work);
    assert_eq!(code, 0, "step5 failed: stdout={stdout} stderr={stderr}");
    assert_eq!(stdout.trim(), "step5-ok");
}

#[test]
fn step5_wasi_clock_time_get_and_random_get() {
    let dir = scratch_dir("step5_wasi");
    let rs = dir.join("wasi_sys.rs");
    let wasm = dir.join("wasi_sys.wasm");
    fs::write(
        &rs,
        r#"
        fn main() -> i32 {
            let secs = SystemTime::unix_secs();
            let t0 = Instant::now();
            let r1 = os::random_u64();
            let r2 = os::random_u64();
            assert!(secs > 1700000000u64);
            assert!(t0.elapsed_ns() >= 0u64);
            assert_ne!(r1, r2);
            println!("wasi-sys-ok");
            0
        }
        "#,
    )
    .unwrap();

    let blitz = env!("CARGO_BIN_EXE_blitz");
    let c = Command::new(blitz)
        .args(["wasm", "--wasi", rs.to_str().unwrap(), "-o", wasm.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(c.status.success(), "wasi compile failed: {}", String::from_utf8_lossy(&c.stderr));

    let r = Command::new(blitz)
        .args(["vm-wasm", wasm.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(r.status.success(), "wasi vm failed: {}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(String::from_utf8_lossy(&r.stdout).trim(), "wasi-sys-ok");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn step6_true_dwarf_source_lines_typo_hints_and_static_linter() {
    let dir = scratch_dir("step6_diag");
    let blitz = env!("CARGO_BIN_EXE_blitz");

    // 1. True DWARF v4 source line numbers (helper on line 5, main on line 10)
    let dwarf_rs = dir.join("lines.rs");
    let dwarf_o = dir.join("lines.o");
    fs::write(
        &dwarf_rs,
        "// line 1\n// line 2\n// line 3\n// line 4\nfn helper(x: i32) -> i32 {\n    x + 7\n}\n// line 8\n// line 9\nfn main() -> i32 {\n    helper(35)\n}\n",
    )
    .unwrap();
    let do_out = Command::new(blitz)
        .args(["native", dwarf_rs.to_str().unwrap(), "-o", dwarf_o.to_str().unwrap(), "--emit", "elf-debug"])
        .output()
        .unwrap();
    assert!(do_out.status.success(), "elf-debug failed: {}", String::from_utf8_lossy(&do_out.stderr));

    #[cfg(target_os = "linux")]
    {
        let re = Command::new("readelf")
            .args(["--debug-dump=info", "--debug-dump=decodedline", dwarf_o.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(re.status.success());
        let dump = String::from_utf8_lossy(&re.stdout);
        // helper is on line 5 (0x5), main is on line 10 (0xa)
        assert!(dump.contains("0x5") && dump.contains("0xa"), "expected true source lines 5 and 10 in DWARF:\n{dump}");
        assert!(dump.contains("lines.rs                                   5"), "decodedline missing line 5:\n{dump}");
        assert!(dump.contains("lines.rs                                  10"), "decodedline missing line 10:\n{dump}");
    }

    // 2. Levenshtein typo suggestions (`did you mean '...'?`)
    let err_var = blitz::ir::compile_source("fn main() -> i32 { let counter = 10; countr }").unwrap_err();
    assert!(
        err_var.contains("unresolved variable 'countr'") && err_var.contains("did you mean 'counter'?"),
        "expected typo hint for variable, got: {err_var}"
    );
    let err_meth = blitz::ir::compile_source("fn main() -> i32 { let mut v = Vec::<i32>::new(); v.puhs(1); 0 }").unwrap_err();
    assert!(
        err_meth.contains("no method 'puhs'") && err_meth.contains("did you mean 'push'?"),
        "expected typo hint for method, got: {err_meth}"
    );

    // 3. Native static linter (`blitz lint` / `-D warnings`)
    let lint_rs = dir.join("lint_bad.rs");
    fs::write(
        &lint_rs,
        r#"
        fn dead_helper() -> i32 { 1 }
        fn main() -> i32 {
            let unused_val = 99;
            let flag = true;
            if flag == true {}
            return 0;
            let after = 1;
        }
        "#,
    )
    .unwrap();
    let l_out = Command::new(blitz)
        .args(["lint", lint_rs.to_str().unwrap(), "-D", "warnings"])
        .output()
        .unwrap();
    assert!(!l_out.status.success(), "expected -D warnings to fail on lint_bad.rs");
    let l_err = String::from_utf8_lossy(&l_out.stderr);
    assert!(l_err.contains("warning[unused_variable]"), "missing unused_variable: {l_err}");
    assert!(l_err.contains("warning[bool_comparison]"), "missing bool_comparison: {l_err}");
    assert!(l_err.contains("warning[empty_if]"), "missing empty_if: {l_err}");
    assert!(l_err.contains("warning[unreachable_code]"), "missing unreachable_code: {l_err}");
    assert!(l_err.contains("warning[unused_function]"), "missing unused_function: {l_err}");

    let clean_rs = dir.join("lint_clean.rs");
    fs::write(&clean_rs, "fn main() -> i32 { let x = 42; x }\n").unwrap();
    let lc_out = Command::new(blitz)
        .args(["lint", clean_rs.to_str().unwrap(), "-D", "warnings"])
        .output()
        .unwrap();
    assert!(lc_out.status.success(), "clean file should pass lint: {}", String::from_utf8_lossy(&lc_out.stderr));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn step7_native_fmt_doc_doctests_watch_multi_bin_and_examples() {
    let pkg = scratch_dir("step7_pkg");
    fs::create_dir_all(pkg.join("src").join("bin")).unwrap();
    fs::create_dir_all(pkg.join("examples")).unwrap();

    fs::write(
        pkg.join("Blitz.toml"),
        "[package]\nname = \"mycrate\"\nversion = \"0.1.0\"\nentry = \"src/main.rs\"\nbackend = \"native\"\n\n[[bin]]\nname = \"alt\"\npath = \"src/alt_entry.rs\"\n",
    )
    .unwrap();

    // Library with module docs, item docs, and executable doctest!
    fs::write(
        pkg.join("src/lib.rs"),
        "//! Core math helpers for mycrate.\n\n/// Triples the given integer.\n///\n/// ```rust\n/// assert_eq!(mycrate::triple(14), 42);\n/// ```\npub fn triple(x: i32) -> i32 {\n    x * 3\n}\n",
    )
    .unwrap();

    // Intentionally messy formatting in src/main.rs to test `blitz fmt --check` & `blitz fmt`
    fs::write(
        pkg.join("src/main.rs"),
        "fn main() {\nlet x = 1;\n    if x == 1 {\nprintln!(\"main-ok\");\n}\n\n\n}\n",
    )
    .unwrap();
    fs::write(
        pkg.join("src/bin/tool.rs"),
        "fn main() {\n    println!(\"bin-tool={}\", mycrate::triple(5));\n}\n",
    )
    .unwrap();
    fs::write(
        pkg.join("src/alt_entry.rs"),
        "fn main() {\n    println!(\"bin-alt={}\", mycrate::triple(6));\n}\n",
    )
    .unwrap();
    fs::write(
        pkg.join("examples/demo_ex.rs"),
        "fn main() {\n    println!(\"ex-demo={}\", mycrate::triple(7));\n}\n",
    )
    .unwrap();

    let blitz = env!("CARGO_BIN_EXE_blitz");

    // 1. Native `blitz fmt --check` -> fails before formatting, succeeds after `blitz fmt`
    let fchk1 = Command::new(blitz).current_dir(&pkg).args(["fmt", "--check"]).output().unwrap();
    assert!(!fchk1.status.success(), "expected fmt --check to detect unformatted src/main.rs");
    let fmt_run = Command::new(blitz).current_dir(&pkg).arg("fmt").output().unwrap();
    assert!(fmt_run.status.success(), "blitz fmt failed: {}", String::from_utf8_lossy(&fmt_run.stderr));
    let fchk2 = Command::new(blitz).current_dir(&pkg).args(["fmt", "--check"]).output().unwrap();
    assert!(fchk2.status.success(), "expected fmt --check to pass after fmt: {}", String::from_utf8_lossy(&fchk2.stderr));

    // 2. Native `blitz doc` -> generates HTML + Markdown docs
    let doc_out = Command::new(blitz).current_dir(&pkg).arg("doc").output().unwrap();
    assert!(doc_out.status.success(), "blitz doc failed: {}", String::from_utf8_lossy(&doc_out.stderr));
    let html = fs::read_to_string(pkg.join("target/doc/mycrate/index.html")).unwrap();
    let md = fs::read_to_string(pkg.join("target/doc/mycrate/api.md")).unwrap();
    assert!(html.contains("Triples the given integer") && html.contains("triple"), "html={html}");
    assert!(md.contains("Core math helpers") && md.contains("pub fn triple"), "md={md}");

    // 3. Native `blitz test --doc` -> extracts & runs doctest natively!
    let dt_out = Command::new(blitz).current_dir(&pkg).args(["test", "--doc"]).output().unwrap();
    let dt_stdout = String::from_utf8_lossy(&dt_out.stdout);
    assert!(
        dt_out.status.success(),
        "blitz test --doc failed:\nstdout: {dt_stdout}\nstderr: {}",
        String::from_utf8_lossy(&dt_out.stderr)
    );
    assert!(dt_stdout.contains("running 1 doctest") && dt_stdout.contains("1 passed; 0 failed"), "stdout={dt_stdout}");

    // 4. Multi-binary `--bin tool` (auto-discovered src/bin/tool.rs) & `--bin alt` ([[bin]])
    let r_tool = Command::new(blitz).current_dir(&pkg).args(["run", "--bin", "tool"]).output().unwrap();
    assert!(r_tool.status.success(), "run --bin tool failed: {}", String::from_utf8_lossy(&r_tool.stderr));
    assert_eq!(String::from_utf8_lossy(&r_tool.stdout).trim(), "bin-tool=15");

    let r_alt = Command::new(blitz).current_dir(&pkg).args(["run", "--bin", "alt"]).output().unwrap();
    assert!(r_alt.status.success(), "run --bin alt failed: {}", String::from_utf8_lossy(&r_alt.stderr));
    assert_eq!(String::from_utf8_lossy(&r_alt.stdout).trim(), "bin-alt=18");

    // 5. Examples `--example demo_ex` & `--examples`
    let r_ex = Command::new(blitz).current_dir(&pkg).args(["run", "--example", "demo_ex"]).output().unwrap();
    assert!(r_ex.status.success(), "run --example failed: {}", String::from_utf8_lossy(&r_ex.stderr));
    assert_eq!(String::from_utf8_lossy(&r_ex.stdout).trim(), "ex-demo=21");

    let b_exs = Command::new(blitz).current_dir(&pkg).args(["build", "--examples"]).output().unwrap();
    assert!(b_exs.status.success(), "build --examples failed: {}", String::from_utf8_lossy(&b_exs.stderr));

    // 6. `blitz update` & `blitz watch check --once`
    let upd = Command::new(blitz).current_dir(&pkg).arg("update").output().unwrap();
    assert!(upd.status.success(), "blitz update failed: {}", String::from_utf8_lossy(&upd.stderr));

    let wat = Command::new(blitz).current_dir(&pkg).args(["watch", "check", "--once"]).output().unwrap();
    assert!(wat.status.success(), "blitz watch --once failed: {}", String::from_utf8_lossy(&wat.stderr));

    let _ = fs::remove_dir_all(&pkg);
}
