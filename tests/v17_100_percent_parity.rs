use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEMP_SEQ: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);
impl TempDir {
    fn new(prefix: &str) -> Self {
        let id = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("{prefix}_{}_{}", std::process::id(), id));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn blitz_bin() -> &'static str {
    env!("CARGO_BIN_EXE_blitz")
}

fn run_blitz_native(src: &str, name: &str) -> String {
    let dir = TempDir::new(name);
    let src_path = dir.path().join("main.rs");
    let exe_path = dir.path().join(format!("app{}", std::env::consts::EXE_SUFFIX));
    fs::write(&src_path, src).unwrap();

    let out = Command::new(blitz_bin())
        .args(["native", src_path.to_str().unwrap(), "-o", exe_path.to_str().unwrap()])
        .output()
        .expect("run blitz native");
    assert!(
        out.status.success(),
        "blitz native failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let run = Command::new(&exe_path).output().expect("run compiled exe");
    assert!(
        run.status.success(),
        "compiled exe failed ({:?}):\nstdout:\n{}\nstderr:\n{}",
        run.status.code(),
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    String::from_utf8_lossy(&run.stdout).to_string()
}

#[test]
fn v17_async_await_future_poll_and_block_on() {
    let src = r#"
use std::future::Future;
use std::task::Poll;

struct Countdown {
    rem: i32,
}

impl Future for Countdown {
    type Output = i32;
    fn poll(&mut self) -> Poll<i32> {
        if self.rem > 0 {
            self.rem -= 1;
            Poll::Pending
        } else {
            Poll::Ready(42)
        }
    }
}

async fn add_async(a: i32, b: i32) -> i32 {
    a + b
}

async fn compute(x: i32) -> i32 {
    let s = add_async(x, 10).await;
    let c = Countdown { rem: 3 };
    let base = c.await;
    let blk = async move { s + base };
    blk.await
}

fn main() {
    let v = block_on(compute(8));
    println!("async={}", v);
}
"#;
    let stdout = run_blitz_native(src, "blitz_v17_async");
    assert_eq!(stdout.trim(), "async=60");
}

#[test]
fn v17_proc_macro_derive_attr_and_func_workspace() {
    let dir = TempDir::new("blitz_v17_procmacro");
    let root = dir.path();
    fs::write(
        root.join("Cargo.toml"),
        r#"[workspace]
members = ["my_macros", "app"]
"#,
    )
    .unwrap();

    let pm_dir = root.join("my_macros");
    fs::create_dir_all(pm_dir.join("src")).unwrap();
    fs::write(
        pm_dir.join("Cargo.toml"),
        r#"[package]
name = "my_macros"
version = "0.1.0"
edition = "2024"

[lib]
proc-macro = true
"#,
    )
    .unwrap();
    fs::write(
        pm_dir.join("src").join("lib.rs"),
        r#"
use proc_macro::TokenStream;

#[proc_macro]
pub fn make_forty_two(_input: TokenStream) -> TokenStream {
    let v = 42;
    quote! { #v }
}

#[proc_macro_derive(Describe)]
pub fn derive_describe(input: TokenStream) -> TokenStream {
    let s = input.to_string();
    if s.contains("Widget") {
        return TokenStream::from_str("impl Widget { fn kind_id() -> i32 { 77 } }").unwrap();
    }
    TokenStream::new()
}

#[proc_macro_attribute]
pub fn add_bonus(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let orig = item.as_str();
    let mut out = String::from(orig);
    out.push_str("\nfn bonus_val() -> i32 { 10 }\n");
    TokenStream::from_str(out.as_str()).unwrap()
}
"#,
    )
    .unwrap();

    let app_dir = root.join("app");
    fs::create_dir_all(app_dir.join("src")).unwrap();
    fs::write(
        app_dir.join("Cargo.toml"),
        r#"[package]
name = "app"
version = "0.1.0"
edition = "2024"

[dependencies]
my_macros = { path = "../my_macros" }
"#,
    )
    .unwrap();
    fs::write(
        app_dir.join("src").join("main.rs"),
        r#"
use my_macros::{make_forty_two, Describe, add_bonus};

#[derive(Describe)]
struct Widget {
    id: i32,
}

#[add_bonus]
fn base_fn() -> i32 {
    1
}

fn main() {
    let a = make_forty_two!(ignored);
    let b = Widget::kind_id();
    let c = base_fn() + bonus_val();
    println!("pm={},{},{}", a, b, c);
}
"#,
    )
    .unwrap();

    let out = Command::new(blitz_bin())
        .args(["run", "--manifest-path", app_dir.join("Cargo.toml").to_str().unwrap(), "--fast"])
        .output()
        .expect("run blitz run");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "blitz proc-macro workspace failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert_eq!(stdout.trim(), "pm=42,77,11");
}

#[test]
fn v17_std_collections_sync_path_fromstr_hrtb_gat_and_struct_hashmap() {
    let src = r#"
use std::collections::{BinaryHeap, LinkedList, HashMap};
use std::path::PathBuf;
use std::pin::Pin;
use std::str::FromStr;
use std::sync::{OnceLock, RwLock, mpsc};

#[derive(Clone, Copy, PartialEq, Eq)]
struct KeyPt {
    x: i32,
    y: i32,
}

trait Streaming {
    type Item<'a>;
    fn next_item(&self) -> i32;
}

struct Streamer {
    val: i32,
}

impl Streaming for Streamer {
    type Item<'a> = &'a i32;
    fn next_item(&self) -> i32 {
        self.val
    }
}

fn apply_hrtb<F>(x: &i32, f: F) -> i32
where
    for<'a> F: Fn(&'a i32) -> i32,
{
    f(x)
}

fn main() {
    // BinaryHeap
    let mut heap: BinaryHeap<i32> = BinaryHeap::new();
    heap.push(5);
    heap.push(20);
    heap.push(11);
    assert_eq!(heap.pop().unwrap(), 20);
    assert_eq!(heap.peek().unwrap(), 11);

    // LinkedList
    let mut list: LinkedList<i32> = LinkedList::new();
    list.push_back(2);
    list.push_front(1);
    list.push_back(3);
    assert_eq!(list.pop_front().unwrap(), 1);
    assert_eq!(list.pop_back().unwrap(), 3);
    assert_eq!(list.front().unwrap(), 2);

    // PathBuf
    let mut pb = PathBuf::from("src");
    pb.push("main.rs");
    assert_eq!(pb.file_name().unwrap(), "main.rs");
    assert_eq!(pb.extension().unwrap(), "rs");
    assert_eq!(pb.parent().unwrap().as_str(), "src");

    // OnceLock & RwLock
    let mut lock: OnceLock<i32> = OnceLock::new();
    assert!(lock.get().is_none());
    let _ = lock.set(99);
    assert_eq!(lock.get().unwrap(), 99);

    let rw: RwLock<i32> = RwLock::new(123);
    assert_eq!(rw.read(), 123);

    // mpsc::channel
    let (tx, rx) = mpsc::channel::<i32>();
    let _ = tx.send(7);
    let _ = tx.send(8);
    assert_eq!(rx.recv().unwrap(), 7);
    assert_eq!(rx.try_recv().unwrap(), 8);
    assert!(rx.try_recv().is_err());

    // Pin & FromStr
    let pinned = Pin::new(55);
    assert_eq!(*pinned.get_ref(), 55);
    assert_eq!(i32::from_str("314").unwrap(), 314);
    assert_eq!(bool::from_str("true").unwrap(), true);

    // Struct-key HashMap
    let mut map: HashMap<KeyPt, i32> = HashMap::new();
    map.insert(KeyPt { x: 1, y: 2 }, 100);
    map.insert(KeyPt { x: 3, y: 4 }, 200);
    assert_eq!(map.get(KeyPt { x: 1, y: 2 }).unwrap(), 100);
    assert_eq!(map.get(KeyPt { x: 3, y: 4 }).unwrap(), 200);

    // HRTB + GAT
    let st = Streamer { val: 21 };
    let doubled = apply_hrtb(&st.next_item(), |r: &i32| *r * 2);
    assert_eq!(doubled, 42);
    println!("v17_std_ok");
}
"#;
    let stdout = run_blitz_native(src, "blitz_v17_std");
    assert_eq!(stdout.trim(), "v17_std_ok");
}

#[test]
fn v17_macho_executable_emission_cli() {
    let dir = TempDir::new("blitz_v17_macho_exe");
    let src_path = dir.path().join("main.rs");
    let out_path = dir.path().join("app.macho");
    fs::write(&src_path, "fn main() -> i32 { 42 }").unwrap();

    let out = Command::new(blitz_bin())
        .args([
            "native",
            src_path.to_str().unwrap(),
            "-o",
            out_path.to_str().unwrap(),
            "--emit",
            "macho-exe",
        ])
        .output()
        .expect("run blitz native --emit macho-exe");
    assert!(
        out.status.success(),
        "macho-exe failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bytes = fs::read(&out_path).unwrap();
    assert_eq!(u32::from_le_bytes(bytes[0..4].try_into().unwrap()), 0xfeed_facf);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2); // MH_EXECUTE
    assert!(bytes.windows(10).any(|w| w == b"__PAGEZERO"));
    assert!(bytes.windows(6).any(|w| w == b"__TEXT"));
}

#[test]
fn v17_real_world_pure_rust_crates_hex_base64_itoa_native_test() {
    let dir = TempDir::new("blitz_v17_crates");
    let proj = dir.path();
    fs::create_dir_all(proj.join("src")).unwrap();
    fs::write(
        proj.join("Cargo.toml"),
        r#"[package]
name = "real_crates_smoke"
version = "0.1.0"
edition = "2024"
"#,
    )
    .unwrap();
    fs::write(
        proj.join("src").join("lib.rs"),
        r#"
// 1. hex encode / decode
pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        let hi = (b >> 4) & 0x0f;
        let lo = b & 0x0f;
        out.push(nibble_to_hex(hi));
        out.push(nibble_to_hex(lo));
        i += 1;
    }
    out
}

fn nibble_to_hex(n: u8) -> char {
    if n < 10 {
        char::from_u32((48 + n as u32)).unwrap()
    } else {
        char::from_u32((97 + (n - 10) as u32)).unwrap()
    }
}

fn hex_val(b: u8) -> Option<u8> {
    if b >= b'0' && b <= b'9' {
        Some(b - b'0')
    } else if b >= b'a' && b <= b'f' {
        Some(b - b'a' + 10)
    } else if b >= b'A' && b <= b'F' {
        Some(b - b'A' + 10)
    } else {
        None
    }
}

pub fn hex_decode(s: &str) -> Result<Vec<u8>, i32> {
    let bytes = s.as_bytes();
    if bytes.len() % 2 != 0 {
        return Err(1);
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0usize;
    while i < bytes.len() {
        let hi = match hex_val(bytes[i]) {
            Some(v) => v,
            None => return Err(2),
        };
        let lo = match hex_val(bytes[i + 1]) {
            Some(v) => v,
            None => return Err(2),
        };
        out.push((hi << 4) | lo);
        i += 2;
    }
    Ok(out)
}

// 2. base64 encode
pub fn base64_encode(input: &[u8]) -> String {
    let table = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".as_bytes();
    let mut out = String::new();
    let mut i = 0usize;
    while i < input.len() {
        let b0 = input[i] as u32;
        let has1 = i + 1 < input.len();
        let has2 = i + 2 < input.len();
        let b1 = if has1 { input[i + 1] as u32 } else { 0u32 };
        let b2 = if has2 { input[i + 2] as u32 } else { 0u32 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(char::from_u32(table[((n >> 18) & 63) as usize] as u32).unwrap());
        out.push(char::from_u32(table[((n >> 12) & 63) as usize] as u32).unwrap());
        if has1 {
            out.push(char::from_u32(table[((n >> 6) & 63) as usize] as u32).unwrap());
        } else {
            out.push('=');
        }
        if has2 {
            out.push(char::from_u32(table[(n & 63) as usize] as u32).unwrap());
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

// 3. itoa-style fast integer formatting
pub fn itoa_i64(n: i64) -> String {
    if n == 0 {
        return String::from("0");
    }
    let neg = n < 0;
    let mut v: u64 = if neg { (0 - n) as u64 } else { n as u64 };
    let mut digits = Vec::new();
    while v > 0 {
        digits.push(((v % 10) as u8) + b'0');
        v /= 10;
    }
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    let mut i = digits.len();
    while i > 0 {
        i -= 1;
        out.push(char::from_u32(digits[i] as u32).unwrap());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip() {
        let enc = hex_encode("Hi!".as_bytes());
        assert_eq!(enc.as_str(), "486921");
        let dec = hex_decode("486921").unwrap();
        assert_eq!(dec.len(), 3usize);
        assert_eq!(dec[0], 0x48u8);
        assert_eq!(dec[2], 0x21u8);
        assert!(hex_decode("486").is_err());
    }

    #[test]
    fn base64_vectors() {
        assert_eq!(base64_encode("".as_bytes()).as_str(), "");
        assert_eq!(base64_encode("f".as_bytes()).as_str(), "Zg==");
        assert_eq!(base64_encode("foobar".as_bytes()).as_str(), "Zm9vYmFy");
    }

    #[test]
    fn itoa_formats() {
        assert_eq!(itoa_i64(0).as_str(), "0");
        assert_eq!(itoa_i64(123456).as_str(), "123456");
        assert_eq!(itoa_i64(-98765).as_str(), "-98765");
    }
}
"#,
    )
    .unwrap();

    let out = Command::new(blitz_bin())
        .args(["test", "--manifest-path", proj.join("Cargo.toml").to_str().unwrap(), "--fast"])
        .output()
        .expect("invoke blitz test");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "blitz test failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("3 passed; 0 failed"), "unexpected output:\n{stdout}");
}
