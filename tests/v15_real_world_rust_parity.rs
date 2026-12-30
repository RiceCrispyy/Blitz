use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEST_ID: AtomicUsize = AtomicUsize::new(0);

fn scratch_dir(tag: &str) -> PathBuf {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("blitz_v15rw_{tag}_{}_{id}", std::process::id()));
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
fn v15_inner_outer_attrs_and_use_trees() {
    let src = r#"
#![allow(dead_code, unused_variables)]
#![cfg_attr(not(feature = "std"), no_std)]

use std::collections::{HashMap, BTreeMap};
use std::rc::Rc;
use std::cell::RefCell;

mod util {
    #[inline]
    pub fn add(a: i32, b: i32) -> i32 { a + b }
    #[inline(always)]
    pub fn mul(a: i32, b: i32) -> i32 { a * b }
    #[derive(Clone, PartialEq, Eq, Hash, Debug)]
    pub struct Num {
        pub v: i32,
    }
}

use util::{add, mul as multiply, Num};

#[must_use]
fn compute(x: i32) -> i32 {
    #[allow(unused_variables)]
    let unused = 99;
    let n = Num { v: x };
    add(n.v, multiply(2, 3))
}

fn main() {
    let _ = Rc::new(RefCell::new(0i32));
    let mut hm: HashMap<i32, i32> = HashMap::new();
    hm.insert(1, compute(10));
    let mut bm: BTreeMap<i32, i32> = BTreeMap::new();
    bm.insert(2, 20);
    println!("hm={} bm={}", hm.get(1).unwrap(), bm.get(2).unwrap());
}
"#;
    let (code, stdout, _stderr) = compile_and_run_native("attrs_use", src);
    assert_eq!(code, 0);
    assert_eq!(stdout.trim(), "hm=16 bm=20");
}

#[test]
fn v15_nested_macro_rules_utf8_escapes_and_sci_floats() {
    let src = r#"
mod inner {
    #[macro_export]
    macro_rules! approx_eq {
        ($a:expr, $b:expr) => {
            approx_eq!($a, $b, 1e-5)
        };
        ($a:expr, $b:expr, $eps:expr) => {
            (($a) - ($b)).abs() < ($eps)
        };
    }

    pub fn check() -> bool {
        let ch = 'ä';
        let esc_hex = '\x41';
        let esc_u = '\u{00E9}';
        let s = "hi\x21\u{0021}";
        approx_eq!(1.0 + 1e-6, 1.0) && ch == 'ä' && esc_hex == 'A' && esc_u == 'é' && s.len() == 4usize
    }
}

fn main() {
    println!("ok={}", inner::check());
}
"#;
    let (code, stdout, _stderr) = compile_and_run_native("macros_utf8_sci", src);
    assert_eq!(code, 0);
    assert_eq!(stdout.trim(), "ok=true");
}

#[test]
fn v15_tuples_for_destructure_turbofish_and_custom_iterator() {
    let src = r#"
struct Counter {
    cur: i32,
    max: i32,
}

impl Counter {
    fn new(max: i32) -> Counter { Counter { cur: 0, max: max } }
    fn next(&mut self) -> Option<i32> {
        if self.cur >= self.max {
            return Option::<i32>::None;
        }
        let v = self.cur;
        self.cur = self.cur + 1;
        Option::Some(v)
    }
}

fn main() {
    let mut sum = 0;
    for x in Counter::new(5) {
        sum += x;
    }
    let text = "a\nb\nc";
    let mut idx_sum = 0usize;
    let mut line_count = 0usize;
    for (i, _line) in text.lines().enumerate() {
        idx_sum += i;
        line_count += 1usize;
    }
    let parsed = "42".parse::<i32>().unwrap();
    let v = vec![10, 20, 30];
    let elem = v[1];
    println!("sum={} idx_sum={} lines={} parsed={} elem={}", sum, idx_sum, line_count, parsed, elem);
}
"#;
    let (code, stdout, _stderr) = compile_and_run_native("iter_tup_turbo", src);
    assert_eq!(code, 0);
    assert_eq!(stdout.trim(), "sum=10 idx_sum=3 lines=3 parsed=42 elem=20");
}

#[test]
fn v15_deref_coercions_string_eq_and_box_dyn() {
    let src = r#"
trait Val {
    fn value(&self) -> i32;
}

struct A { x: i32 }
struct B { y: i32 }

impl Val for A { fn value(&self) -> i32 { self.x } }
impl Val for B { fn value(&self) -> i32 { self.y * 10 } }

fn sum_slice(xs: &[i32]) -> i32 {
    let mut acc = 0;
    for x in xs { acc += x; }
    acc
}

fn greet(s: &str) -> bool {
    s == "hello"
}

fn eval_box(v: Box<dyn Val>) -> i32 {
    v.value()
}

fn main() {
    let v = vec![1, 2, 3, 4];
    let s = String::from("hello");
    let eq_ok = (s == "hello") && ("hello" == s);
    let b1: Box<dyn Val> = Box::new(A { x: 7 });
    let b2: Box<dyn Val> = Box::new(B { y: 3 });
    println!(
        "sum={} greet={} eq={} b1={} b2={}",
        sum_slice(&v),
        greet(&s),
        eq_ok,
        eval_box(b1),
        eval_box(b2)
    );
}
"#;
    let (code, stdout, _stderr) = compile_and_run_native("deref_dyn", src);
    assert_eq!(code, 0);
    assert_eq!(stdout.trim(), "sum=10 greet=true eq=true b1=7 b2=30");
}

#[test]
fn v15_str_char_numeric_rc_refcell_arc_mutex_and_btree() {
    let src = r#"
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::cell::{Cell, RefCell};
use std::sync::{Arc, Mutex};

fn main() {
    let parts = "alpha,beta,gamma".split(',').collect();
    let ws = "  one   two\tthree  ".split_whitespace().count();
    let c = 'Z';
    let ch_ok = c.is_alphabetic() && c.to_ascii_lowercase() == 'z';
    let n = -12;
    let f = 9.0;
    let num_ok = n.abs() == 12 && n.clamp(-5, 5) == -5 && !f.is_nan();

    let rc = Rc::new(RefCell::new(10));
    let rc2 = Rc::clone(&rc);
    {
        let mut g = rc2.borrow_mut();
        let gv = g.get();
        g.set(gv + 32);
    }
    let rc_val = rc.borrow().get();

    let cell = Cell::new(5);
    let old = cell.replace(9);

    let arc = Arc::new(Mutex::new(100));
    {
        let mut m = arc.lock();
        let mv = m.get();
        m.set(mv + 23);
    }
    let arc_val = arc.lock().get();

    let mut bm: BTreeMap<i32, i32> = BTreeMap::new();
    bm.insert(30, 3);
    bm.insert(10, 1);
    bm.insert(20, 2);
    let mut bs: BTreeSet<i32> = BTreeSet::new();
    bs.insert(5);
    bs.insert(5);
    bs.insert(2);

    println!(
        "parts={} ws={} ch={} num={} rc={} cell={}->{} arc={} bm={} bs={}",
        parts.len(),
        ws,
        ch_ok,
        num_ok,
        rc_val,
        old,
        cell.get(),
        arc_val,
        bm.get(20).unwrap(),
        bs.len()
    );
}
"#;
    let (code, stdout, _stderr) = compile_and_run_native("stdlib_containers", src);
    assert_eq!(code, 0);
    assert_eq!(
        stdout.trim(),
        "parts=3 ws=3 ch=true num=true rc=42 cell=5->9 arc=123 bm=2 bs=2"
    );
}

#[test]
fn v15_cli_manifest_path_fast_and_test_attrs() {
    let dir = scratch_dir("cli_fast");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("src").join("main.rs"),
        r#"
fn main() {
    println!("hello from fast manifest");
}

#[test]
fn passes() {
    assert_eq!(2 + 2, 4);
}

#[test]
#[should_panic]
fn panics_as_expected() {
    assert!(false);
}

#[test]
#[ignore]
fn skipped_test() {
    assert!(false);
}
"#,
    )
    .unwrap();

    let manifest = dir.join("Cargo.toml");
    let build = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .arg("build")
        .arg("--manifest-path")
        .arg(&manifest)
        .arg("--fast")
        .output()
        .expect("blitz build --manifest-path --fast");
    assert!(
        build.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );

    let test = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .arg("test")
        .arg("--manifest-path")
        .arg(&manifest)
        .arg("--fast")
        .output()
        .expect("blitz test --manifest-path --fast");
    let t_stdout = String::from_utf8_lossy(&test.stdout);
    let t_stderr = String::from_utf8_lossy(&test.stderr);
    assert!(test.status.success(), "test failed:\n{t_stdout}\n{t_stderr}");
    assert!(t_stdout.contains("2 passed; 0 failed; 1 ignored"), "unexpected test output:\n{t_stdout}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v15_btreemap_keys_generic_slice_math_char_and_mem_swap() {
    let src = r#"
use std::collections::BTreeMap;
use std::mem::swap;

fn first_item<T>(xs: &[T]) -> Option<T> {
    xs.first()
}

fn main() {
    let mut bm: BTreeMap<i32, i32> = BTreeMap::new();
    bm.insert(30, 3);
    bm.insert(10, 1);
    bm.insert(20, 2);
    let ks = bm.keys();

    let v = vec![99, 88, 77];
    let first = first_item(&v).unwrap();

    let sq = 9.0.sqrt();
    let fl = 3.7.floor();
    let rd = 3.6.round();
    let ssub = 5usize.saturating_sub(10usize);
    let pw = 2i32.pow(10u32);
    let td = 'f'.to_digit(16u32).unwrap();

    let mut a = 1;
    let mut b = 2;
    swap(&mut a, &mut b);

    println!(
        "keys={},{},{} first={} sq={:.1} fl={:.1} rd={:.1} ssub={} pw={} td={} ab={}:{}",
        ks[0], ks[1], ks[2], first, sq, fl, rd, ssub, pw, td, a, b
    );
}
"#;
    let (code, stdout, _stderr) = compile_and_run_native("expanded_helpers", src);
    assert_eq!(code, 0);
    assert_eq!(
        stdout.trim(),
        "keys=10,20,30 first=99 sq=3.0 fl=3.0 rd=4.0 ssub=0 pw=1024 td=15 ab=2:1"
    );
}
