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
fn v20_large_arrays_4096_const_bitwise_ilog10_and_repr_transparent() {
    let src = r#"
#[repr(transparent)]
struct Wrapper {
    inner: i32,
}

const BIG_N: usize = (1usize << 7usize) + 128usize;
const DIGITS_U8: usize = u8::MAX.ilog10() as usize + 1usize;

fn main() {
    let table: [u64; BIG_N] = [42u64; BIG_N];
    assert_eq!(table[0], 42u64);
    assert_eq!(table[255], 42u64);

    let buf: [u8; DIGITS_U8] = [1u8, 2u8, 3u8];
    assert_eq!(buf[0] + buf[2], 4u8);

    let w = Wrapper { inner: 99 };
    assert_eq!(w.inner, 99);

    trait LocalOnly { fn ok(&self) -> i32; }
    impl LocalOnly for Wrapper { fn ok(&self) -> i32 { 1 } }
    println!("v20_lang_ok");
}
"#;
    let stdout = run_blitz_native(src, "blitz_v20_lang");
    assert_eq!(stdout.trim(), "v20_lang_ok");
}

#[test]
fn v20_maybe_uninit_manually_drop_nonnull_hint_and_seek() {
    let src = r#"
fn main() {
    let mut mu = MaybeUninit::<i32>::uninit();
    mu.write(42);
    assert_eq!(mu.assume_init(), 42);

    let md = ManuallyDrop::new(77);
    assert_eq!(md.into_inner(), 77);

    let nn = NonNull::<u8>::dangling();
    assert!(nn.as_ptr() != 0usize);
    assert!(NonNull::<u8>::new(0usize).is_none());

    if false {
        unsafe { core::hint::unreachable_unchecked(); }
    }
    std::mem::forget(123);

    let mut cur = Cursor::new(vec![10u8, 20u8, 30u8, 40u8]);
    assert_eq!(cur.seek(2usize), 2usize);
    assert_eq!(cur.read_byte().unwrap(), 30u8);
    println!("v20_core_ok");
}
"#;
    let stdout = run_blitz_native(src, "blitz_v20_core");
    assert_eq!(stdout.trim(), "v20_core_ok");
}

#[test]
fn v20_proc_macro_group_span_join_and_build_rs_link_directives() {
    let src = r#"
fn main() {
    let sp = Span::call_site();
    assert!(sp.join(Span::call_site()).is_some());
    let inner = TokenStream::from_str("let a = 1;").unwrap();
    let grp = Group::new(Delimiter::Brace, inner);
    assert_eq!(grp.to_string(), "{let a = 1;}");
    println!("v20_pm_ok");
}
"#;
    let stdout = run_blitz_native(src, "blitz_v20_pm");
    assert_eq!(stdout.trim(), "v20_pm_ok");

    let dir = TempDir::new("blitz_v20_link");
    let root = dir.path();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"link_app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    fs::write(
        root.join("build.rs"),
        "fn main() {\n    println!(\"cargo::rustc-link-search=native=target/lib\");\n    println!(\"cargo::rustc-link-lib=static=dummy\");\n    println!(\"cargo::rustc-cfg=v20_linked\");\n}\n",
    )
    .unwrap();
    fs::write(
        root.join("src/main.rs"),
        "#[cfg(v20_linked)]\nfn ok() -> i32 { 1 }\nfn main() { assert_eq!(ok(), 1); println!(\"v20_build_ok\"); }\n",
    )
    .unwrap();
    let out = Command::new(blitz_exe())
        .current_dir(root)
        .args(["--fast", "run"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "blitz run failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("v20_build_ok"));
}
