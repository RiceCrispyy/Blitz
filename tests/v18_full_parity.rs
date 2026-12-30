use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_SEQ: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);
impl TempDir {
    fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("{prefix}_{}_{}_{}", std::process::id(), nanos, seq));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn path(&self) -> &PathBuf {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn blitz_exe() -> &'static str {
    env!("CARGO_BIN_EXE_blitz")
}

fn run_blitz_native(src: &str, prefix: &str) -> String {
    let dir = TempDir::new(prefix);
    let src_path = dir.path().join("main.rs");
    let exe_path = dir.path().join(if cfg!(windows) { "app.exe" } else { "app" });
    fs::write(&src_path, src).unwrap();
    let comp = Command::new(blitz_exe())
        .args(["native-host", src_path.to_str().unwrap(), "-o", exe_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "blitz compile failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&comp.stdout),
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = Command::new(&exe_path).output().unwrap();
    assert!(
        run.status.success(),
        "compiled exe failed ({:?}):\nstdout: {}\nstderr: {}",
        run.status.code(),
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    String::from_utf8_lossy(&run.stdout).into_owned()
}

#[test]
fn v18_language_blanket_impl_union_static_mut_or_bind_discriminant_async_join_select() {
    let src = r#"
trait Label {
    fn label_val(&self) -> i32;
}
trait Describe {
    fn doubled_label(&self) -> i32;
}
impl<T: Label> Describe for T {
    fn doubled_label(&self) -> i32 {
        self.label_val() * 2
    }
}
struct Item {
    v: i32,
}
impl Label for Item {
    fn label_val(&self) -> i32 { self.v }
}

union RawPair {
    a: i32,
    b: u32,
}

static STATIC_SEED: i32 = 7;

enum Packet {
    Data(i32) = 10,
    Flag(bool) = 20,
}

enum EitherOpt {
    Left(Option<i32>),
    Right(Option<i32>),
}

async fn async_num(x: i32) -> i32 {
    x + 5
}

fn take_static_ref(r: &'static i32) -> i32 {
    *r
}

fn main() {
    let it = Item { v: 21 };
    assert_eq!(it.doubled_label(), 42);

    let rp = RawPair { a: 99 };
    let _ = rp;
    let _ = STATIC_SEED;
    assert_eq!(take_static_ref(&STATIC_SEED), 7);

    let pkt = Packet::Data(77);
    let pval = match pkt {
        Packet::Data(v) => v,
        Packet::Flag(_) => 0,
    };
    assert_eq!(pval, 77);

    let e1 = EitherOpt::Left(Option::Some(33));
    let e2 = EitherOpt::Right(Option::Some(44));
    let v1 = match e1 {
        EitherOpt::Left(Some(x)) | EitherOpt::Right(Some(x)) => x,
        _ => 0,
    };
    let v2 = match e2 {
        EitherOpt::Left(Some(x)) | EitherOpt::Right(Some(x)) => x,
        _ => 0,
    };
    assert_eq!(v1 + v2, 77);

    let (ja, jb) = join2(async_num(10), async_num(20));
    assert_eq!(ja + jb, 40);
    let sel = select2(async_num(3), async_num(4));
    assert_eq!(sel.unwrap(), 8);
    println!("v18_lang_ok");
}
"#;
    let stdout = run_blitz_native(src, "blitz_v18_lang");
    assert_eq!(stdout.trim(), "v18_lang_ok");
}

#[test]
fn v18_proc_macro_token_tree_and_macro_crate_hygiene() {
    let src = r#"
fn helper_add(a: i32, b: i32) -> i32 {
    a + b
}

macro_rules! call_helper {
    ($x:expr, $y:expr) => {
        $crate::helper_add($x, $y)
    };
}

fn main() {
    assert_eq!(call_helper!(19, 23), 42);

    let mut ts = TokenStream::from_str("let x = 7;").unwrap();
    let trees = ts.into_trees();
    assert!(trees.len() >= 4usize);

    let sp = Span::call_site();
    let id = Ident::new("alpha", sp);
    assert_eq!(id.to_string(), "alpha");
    let lit = Literal::i32_unsuffixed(123);
    assert_eq!(lit.to_string(), "123");
    let extra = TokenStream::from_str("let y = 8;").unwrap();
    ts.extend(extra);
    assert!(!ts.is_empty());
    println!("v18_macro_ok");
}
"#;
    let stdout = run_blitz_native(src, "blitz_v18_macro");
    assert_eq!(stdout.trim(), "v18_macro_ok");
}

#[test]
fn v18_stdlib_duration_instant_buf_io_barrier_condvar_sort_by_hashmap_entry() {
    let src = r#"
use std::collections::HashMap;

fn cmp_desc(a: i32, b: i32) -> i32 {
    if a > b { -1 } else if a < b { 1 } else { 0 }
}

fn main() {
    let d1 = Duration::from_secs(2u64);
    assert_eq!(d1.as_secs(), 2u64);
    assert_eq!(d1.as_millis(), 2000u64);
    let d2 = Duration::from_millis(50u64);
    assert_eq!(d2.as_nanos(), 50000000u64);

    let now = Instant::now();
    let _el = now.elapsed();

    let mut br = BufReader::new("alpha\nbeta\n");
    let mut l1 = String::new();
    let n1 = br.read_line(&mut l1);
    assert_eq!(n1, 6usize);
    assert_eq!(l1.as_str(), "alpha\n");
    let mut l2 = String::new();
    let n2 = br.read_line(&mut l2);
    assert_eq!(n2, 5usize);
    assert_eq!(l2.as_str(), "beta\n");

    let mut bw = BufWriter::new();
    let wn = bw.write_str("hello").unwrap();
    assert_eq!(wn, 5usize);
    assert_eq!(bw.len(), 5usize);
    let _ = bw.flush().unwrap();

    let bar = Barrier::new(1usize);
    assert!(bar.wait());
    let cv = Condvar::new();
    cv.notify_one();
    assert_eq!(cv.wait_epoch(0usize), 1usize);

    let mut v = vec![3, 1, 4, 2];
    v.sort_by(cmp_desc);
    assert_eq!(v[0], 4);
    assert_eq!(v[3], 1);

    let mut map: HashMap<&str, i32> = HashMap::new();
    assert_eq!(map.get_or_insert("k", 10), 10);
    assert_eq!(map.get_or_insert("k", 99), 10);
    println!("v18_stdlib_ok");
}
"#;
    let stdout = run_blitz_native(src, "blitz_v18_stdlib");
    assert_eq!(stdout.trim(), "v18_stdlib_ok");
}

#[test]
fn v18_thread_local_and_mem_align_of() {
    let src = r#"
use std::cell::Cell;

thread_local! {
    static TLS_NUM: Cell<i32> = Cell::new(42);
}

fn main() {
    let v = TLS_NUM.with(|c| c.get());
    assert_eq!(v, 42);
    assert_eq!(std::mem::size_of::<i128>(), 16usize);
    assert_eq!(std::mem::align_of::<i64>(), 8usize);
    assert_eq!(std::mem::align_of::<i32>(), 4usize);
    assert_eq!(std::mem::align_of::<u8>(), 1usize);
    println!("v18_tls_ok");
}
"#;
    let stdout = run_blitz_native(src, "blitz_v18_tls");
    assert_eq!(stdout.trim(), "v18_tls_ok");
}

#[test]
fn v18_cargo_build_rs_features_and_target_cfg_deps() {
    let dir = TempDir::new("blitz_v18_cargo");
    let root = dir.path();
    let dep_dir = root.join("platform_dep");
    let app_dir = root.join("app");
    fs::create_dir_all(dep_dir.join("src")).unwrap();
    fs::create_dir_all(app_dir.join("src")).unwrap();

    fs::write(
        dep_dir.join("Cargo.toml"),
        "[package]\nname = \"platform_dep\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    fs::write(dep_dir.join("src/lib.rs"), "pub fn dep_val() -> i32 { 88 }\n").unwrap();

    fs::write(
        app_dir.join("Cargo.toml"),
        r#"[package]
name = "app"
version = "0.1.0"
edition = "2024"

[features]
default = ["feat_v18"]
feat_v18 = []

[target.'cfg(windows)'.dependencies]
platform_dep = { path = "../platform_dep" }

[target.'cfg(unix)'.dependencies]
platform_dep = { path = "../platform_dep" }
"#,
    )
    .unwrap();
    fs::write(
        app_dir.join("build.rs"),
        r#"fn main() {
    println!("cargo::rustc-cfg=blitz_v18_enabled");
    println!("cargo::rustc-env=V18_GREETING=hello_v18");
}
"#,
    )
    .unwrap();
    fs::write(
        app_dir.join("src/main.rs"),
        r#"#[cfg(all(feature = "feat_v18", blitz_v18_enabled))]
fn check_ok() -> i32 {
    platform_dep::dep_val()
}

fn main() {
    assert_eq!(check_ok(), 88);
    assert_eq!(env!("V18_GREETING"), "hello_v18");
    println!("v18_cargo_ok");
}
"#,
    )
    .unwrap();

    let out = Command::new(blitz_exe())
        .current_dir(&app_dir)
        .args(["run"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "blitz run failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("v18_cargo_ok"),
        "unexpected stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}
