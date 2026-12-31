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
fn v19_builtin_macros_and_macro_rules_hygiene() {
    let src = r#"
macro_rules! bump_hygienic {
    ($out:ident, $val:expr) => {
        let tmp = $val + 10;
        $out = $out + tmp;
    };
}

fn main() {
    let c = concat!("blitz", "-", 19, "-", true);
    assert_eq!(c, "blitz-19-true");

    let s = stringify!(1 + 2 * 3);
    assert_eq!(s, "1 + 2 * 3");

    let ln = line!();
    assert!(ln > 0u32);
    let col = column!();
    assert_eq!(col, 1u32);
    let mp = module_path!();
    assert_eq!(mp, "crate");

    let missing_env = option_env!("BLITZ_NONEXISTENT_VAR_V19");
    assert!(missing_env.is_none());

    let tmp = 5;
    let mut acc = 0;
    bump_hygienic!(acc, 2);
    bump_hygienic!(acc, 3);
    assert_eq!(tmp, 5);
    assert_eq!(acc, 25);
    println!("v19_macros_ok");
}
"#;
    let stdout = run_blitz_native(src, "blitz_v19_macros");
    assert_eq!(stdout.trim(), "v19_macros_ok");
}

#[test]
fn v19_cow_cursor_vec_iter_inspect_and_io_traits() {
    let src = r#"
struct BufSpec { _u: i32 }
impl BufSpec {
    const LEN: usize = (2usize as usize) + 2usize;
}
struct Wrapper {
    val: i32,
}
impl ToString for Wrapper {
    fn to_string(&self) -> String {
        format!("W({})", self.val)
    }
}

fn main() {
    let c1: Cow<i32> = Cow::Borrowed(10);
    let c2: Cow<i32> = Cow::Owned(32);
    assert!(c1.is_borrowed());
    assert!(c2.is_owned());
    assert_eq!(c1.into_owned() + c2.into_owned(), 42);

    let w = Wrapper { val: 7 };
    assert_eq!(w.to_string(), "W(7)");

    let mut cur = Cursor::new(vec![65u8, 66u8, 67u8]);
    assert_eq!(cur.remaining(), 3usize);
    assert_eq!(cur.read_byte().unwrap(), 65u8);
    assert_eq!(cur.position(), 1usize);
    assert_eq!(cur.remaining(), 2usize);

    let nums = vec![1, 2, 3, 4, 5];
    let mut inspected = 0;
    let sum: i32 = nums.iter().skip(1usize).take(3usize).inspect(|x| {
        inspected = inspected + x;
    }).sum();
    assert_eq!(sum, 9);
    assert_eq!(inspected, 9);

    let opt = Option::Some(42);
    let Some(extracted) = opt else { return; };
    assert_eq!(extracted, 42);

    let mut uninit_u64: u64;
    uninit_u64 = 99u64;
    assert_eq!(uninit_u64, 99u64);

    mod local_kw {
        pub const X: i32 = 1;
    }
    let arr: [i32; BufSpec::LEN] = [10, 20, 30, 40];
    assert_eq!(arr[0] + arr[3], 50);
    println!("v19_stdlib_ok");
}
"#;
    let stdout = run_blitz_native(src, "blitz_v19_stdlib");
    assert_eq!(stdout.trim(), "v19_stdlib_ok");
}

#[test]
fn v19_cargo_workspace_package_dev_deps_and_build_deps() {
    let dir = TempDir::new("blitz_v19_cargo");
    let root = dir.path();
    let bdep = root.join("build_helper");
    let tdep = root.join("test_helper");
    let app = root.join("app");
    fs::create_dir_all(bdep.join("src")).unwrap();
    fs::create_dir_all(tdep.join("src")).unwrap();
    fs::create_dir_all(app.join("src")).unwrap();

    fs::write(
        root.join("Cargo.toml"),
        r#"[workspace]
members = ["app"]

[workspace.package]
version = "2.3.4"
edition = "2024"
"#,
    )
    .unwrap();

    fs::write(
        bdep.join("Cargo.toml"),
        "[package]\nname = \"build_helper\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    fs::write(bdep.join("src/lib.rs"), "pub fn magic() -> i32 { 77 }\n").unwrap();

    fs::write(
        tdep.join("Cargo.toml"),
        "[package]\nname = \"test_helper\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    fs::write(tdep.join("src/lib.rs"), "pub fn expected_sum() -> i32 { 77 }\n").unwrap();

    fs::write(
        app.join("Cargo.toml"),
        r#"[package]
name = "app"
version.workspace = true
edition.workspace = true

[build-dependencies]
build_helper = { path = "../build_helper" }

[dev-dependencies]
test_helper = { path = "../test_helper" }
"#,
    )
    .unwrap();
    fs::write(
        app.join("build.rs"),
        r#"fn main() {
    println!("cargo::rustc-env=V19_BUILD_MAGIC={}", build_helper::magic());
}
"#,
    )
    .unwrap();
    fs::write(
        app.join("src/main.rs"),
        r#"fn main() {
    assert_eq!(env!("CARGO_PKG_VERSION"), "2.3.4");
    assert_eq!(env!("V19_BUILD_MAGIC"), "77");
}

#[test]
fn test_with_dev_dep() {
    assert_eq!(test_helper::expected_sum(), 77);
}
"#,
    )
    .unwrap();

    let out = Command::new(blitz_exe())
        .current_dir(&app)
        .args(["test"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "blitz test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
