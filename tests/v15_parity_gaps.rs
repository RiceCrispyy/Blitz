use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEST_ID: AtomicUsize = AtomicUsize::new(0);

fn scratch_dir(tag: &str) -> PathBuf {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("blitz_v15_{tag}_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn compile_and_run_native(tag: &str, src: &str) -> (i32, String, String) {
    let dir = scratch_dir(tag);
    let src_path = dir.join("main.rs");
    let exe_path = dir.join(if cfg!(windows) { "app.exe" } else { "app" });
    fs::write(&src_path, src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .arg("native")
        .arg(&src_path)
        .arg("-o")
        .arg(&exe_path)
        .output()
        .expect("run blitz native");
    assert!(
        out.status.success(),
        "blitz native failed for {tag}:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&exe_path).output().expect("run compiled binary");
    let code = run.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&run.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    let _ = fs::remove_dir_all(&dir);
    (code, stdout, stderr)
}

#[test]
fn v15_inline_mod_pub_crate_and_wildcard_let() {
    let src = r#"
mod outer {
    pub(crate) mod inner {
        pub(super) struct Pair {
            pub(crate) a: i32,
            pub(in crate::outer) b: i32,
        }
        pub(crate) fn sum_pair(p: Pair) -> i32 {
            p.a + p.b
        }
    }
    pub(crate) fn run() -> i32 {
        let p = inner::Pair { a: 19, b: 23 };
        inner::sum_pair(p)
    }
}

use outer::run;

fn side_effect(x: &mut i32) -> i32 {
    *x += 5;
    *x
}

fn main() {
    let mut counter = 10;
    let _ = side_effect(&mut counter);
    let _: i32 = side_effect(&mut counter);
    let _ = run();
    println!("counter={} run={}", counter, run());
}
"#;
    let (code, stdout, _stderr) = compile_and_run_native("inline_mod", src);
    assert_eq!(code, 0);
    assert_eq!(stdout.trim(), "counter=20 run=42");
}

#[test]
fn v15_impl_trait_return_types() {
    let src = r#"
trait Summary {
    fn summarize(&self) -> i32;
}

struct Metric {
    val: i32,
}

impl Summary for Metric {
    fn summarize(&self) -> i32 {
        self.val * 2
    }
}

fn make_metric(v: i32) -> impl Summary {
    Metric { val: v }
}

fn make_adder(x: i32) -> impl Fn(i32) -> i32 {
    move |y: i32| x + y
}

fn main() {
    let m = make_metric(21);
    let add = make_adder(10);
    println!("m={} add={}", m.summarize(), add(5));
}
"#;
    let (code, stdout, _stderr) = compile_and_run_native("impl_ret", src);
    assert_eq!(code, 0);
    assert_eq!(stdout.trim(), "m=42 add=15");
}

#[test]
fn v15_format_specifiers_width_precision_radix_and_pretty_debug() {
    let src = r#"
#[derive(Debug)]
struct Point {
    x: i32,
    y: i32,
}

fn main() {
    let p = Point { x: 3, y: 4 };
    let a = format!("{:>5}|{:<5}|{:^5}|{:05}|{:05}", 42, "hi", "x", 7, -7);
    let b = format!("{:.2}|{:.0}|{:>6.2}", 3.14159, 9.6, 2.5);
    let c = format!("{:x}|{:X}|{:b}|{:o}|{:04x}", 255, 255, 10, 64, 26);
    let d = format!("{:#?}", p);
    println!("{} ## {} ## {} ## {}", a, b, c, d);
}
"#;
    let (code, stdout, _stderr) = compile_and_run_native("fmt_specs", src);
    assert_eq!(code, 0);
    let line = stdout.trim_end();
    assert!(line.starts_with("   42|hi   |  x  |00007|-0007 ## 3.14|10|  2.50 ## ff|FF|1010|100|001a ## "), "got: {line}");
    assert!(line.contains("Point { x: 3, y: 4 }"), "got: {line}");
}
