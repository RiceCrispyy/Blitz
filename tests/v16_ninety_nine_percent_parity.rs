use std::path::{Path, PathBuf};
use std::process::Command;

struct TempDir(PathBuf);
impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("blitz_v16_{tag}_{}_{}", std::process::id(), id));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn blitz_bin() -> &'static str {
    env!("CARGO_BIN_EXE_blitz")
}

fn compile_and_run(dir: &Path, name: &str, src: &str) -> String {
    let rs_path = dir.join(format!("{name}.rs"));
    let exe_path = dir.join(if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    });
    std::fs::write(&rs_path, src).expect("write test source");
    let out = Command::new(blitz_bin())
        .args(["native", rs_path.to_str().unwrap(), "-o", exe_path.to_str().unwrap()])
        .output()
        .expect("invoke blitz native");
    assert!(
        out.status.success(),
        "blitz native failed for {name}:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&exe_path).output().expect("run compiled binary");
    assert!(
        run.status.success(),
        "compiled binary {name} failed (status {:?}):\nstdout:\n{}\nstderr:\n{}",
        run.status.code(),
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    String::from_utf8_lossy(&run.stdout).into_owned()
}

#[test]
fn v16_fmt_display_debug_write_and_error_trait() {
    let tmp = TempDir::new("fmt");
    let src = r#"
use std::error::Error;
use std::fmt::{self, Display, Formatter};

#[derive(Debug, PartialEq)]
enum ParseErr {
    Empty,
    Overflow(i32),
}

impl Display for ParseErr {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            ParseErr::Empty => write!(f, "empty input"),
            ParseErr::Overflow(v) => write!(f, "overflow: {}", v),
        }
    }
}

impl Error for ParseErr {}

fn check_unit(ok: bool) -> Result<(), ParseErr> {
    if ok {
        Ok(())
    } else {
        Err(ParseErr::Overflow(99))
    }
}

fn main() {
    let e1 = ParseErr::Empty;
    let e2 = ParseErr::Overflow(42);
    println!("{} | {}", e1, e2);
    let mut s = String::new();
    let _ = writeln!(s, "err={}", e2);
    print!("{}", s);
    println!("ok={} err={}", check_unit(true).is_ok(), check_unit(false).is_err());
}
"#;
    let out = compile_and_run(tmp.path(), "fmt_err", src);
    assert_eq!(out.trim(), "empty input | overflow: 42\nerr=overflow: 42\nok=true err=true");
}

#[test]
fn v16_nested_tuple_ref_patterns_and_closures() {
    let tmp = TempDir::new("fmt");
    let src = r#"
fn eval_nested(x: Option<(i32, Option<i32>)>) -> i32 {
    match x {
        Some((a, Some(b))) => a + b,
        Some((a, None)) => a,
        None => 0,
    }
}

fn add_mut(mut acc: i32, delta: i32) -> i32 {
    acc += delta;
    acc
}

fn main() {
    let r: Result<i32, i32> = Ok(7);
    if let Ok(z) = r {
        println!("z={}", z);
    }
    println!(
        "{} {} {}",
        eval_nested(Some((4, Some(6)))),
        eval_nested(Some((4, None))),
        eval_nested(None)
    );
    let pairs = vec![(1, 2), (3, 4), (5, 6)];
    let sums: Vec<i32> = pairs.iter().map(|(a, b)| a + b).collect();
    let mut total = 0;
    for &x in sums.iter() {
        total = add_mut(total, x);
    }
    println!("total={}", total);
}
"#;
    let out = compile_and_run(tmp.path(), "nested_pats", src);
    assert_eq!(out.trim(), "z=7\n10 4 0\ntotal=21");
}

#[test]
fn v16_lifetimes_where_clauses_and_assoc_type_generics() {
    let tmp = TempDir::new("fmt");
    let src = r#"
struct StringWrapper<'a>(&'a str);

impl<'b> IntoIterator for &StringWrapper<'b> {
    type Item = char;
    type IntoIter = std::str::Chars<'b>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.chars()
    }
}

pub fn count_matches<Iter1, Iter2, Elem1, Elem2>(a: Iter1, b: Iter2) -> usize
where
    Iter1: IntoIterator<Item = Elem1>,
    Iter2: IntoIterator<Item = Elem2>,
    Elem1: PartialEq<Elem2>,
{
    let (mut ita, mut itb) = (a.into_iter(), b.into_iter());
    let mut matches = 0usize;
    loop {
        match (ita.next(), itb.next()) {
            (Some(x), Some(y)) => {
                if x == y {
                    matches += 1;
                }
            }
            (None, None) => return matches,
            _ => return matches,
        }
    }
}

fn main() {
    let c1 = count_matches("kitten".chars(), "sitting".chars());
    let c2 = count_matches(&[1, 2, 4], &[1, 5, 4]);
    let w = StringWrapper("abc");
    let c3 = w.into_iter().count();
    println!("{} {} {}", c1, c2, c3);
}
"#;
    let out = compile_and_run(tmp.path(), "assoc_where", src);
    assert_eq!(out.trim(), "4 2 3");
}

#[test]
fn v16_ranges_slices_iterators_and_conversions() {
    let tmp = TempDir::new("fmt");
    let src = r#"
use std::mem;

fn main() {
    let s_incl: i32 = (1..=5).sum();
    let chained: Vec<i32> = (1..4).chain(10..12).collect();
    let zipped: Vec<(i32, i32)> = (1..).zip(chained.iter()).collect();
    let txt = "hello_world";
    let head = txt[..5];
    let tail = txt[6..];

    let mut buf = vec![10, 20, 30, 40];
    let (mut left, right) = buf.split_at_mut(2);
    left[0] = 99;

    debug_assert_eq!(usize::from(true), 1usize);
    debug_assert_eq!(u64::from(42u32), 42u64);
    println!(
        "{} {} {} {} {} {} {} {} {}",
        s_incl,
        chained.len(),
        zipped.len(),
        head,
        tail,
        left.at(0),
        right.at(1),
        mem::size_of::<i64>(),
        i32::MAX > 0
    );
}
"#;
    let out = compile_and_run(tmp.path(), "ranges_slices", src);
    assert_eq!(out.trim(), "15 5 5 hello world 99 40 8 true");
}

#[test]
fn v16_option_combinators_hashmap_ref_keys_and_nested_fn() {
    let tmp = TempDir::new("fmt");
    let src = r#"
use std::collections::HashMap;

macro_rules! make_fn {
    ($(#[$m:meta])* $name:ident, $val:expr $(,)?) => {
        $(#[$m])*
        fn $name() -> i32 {
            $val
        }
    };
}

make_fn!(#[inline] helper_val, 21);

#[expect(unused)]
fn main() {
    fn double(x: i32) -> i32 {
        x * 2
    }
    let a: Option<i32> = Some(10);
    let b: Option<i32> = None;
    let v1 = a.map_or(0, |x| x + 5);
    let v2 = b.map_or_else(|| helper_val(), |x| x);
    let v3 = a.is_some_and(|x| x > 5);

    let r1: Result<i32, i32> = Ok(3);
    let r2: Result<i32, i32> = Ok(3);
    assert_eq!(r1, r2);

    let mut m: HashMap<&u32, usize> = HashMap::with_capacity(8);
    let k: u32 = 97;
    m.insert(&k, 5);
    let got = m.get(&k).unwrap_or(0);
    println!("{} {} {} {} {}", double(helper_val()), v1, v2, v3, got);
}
"#;
    let out = compile_and_run(tmp.path(), "opt_map_nested", src);
    assert_eq!(out.trim(), "42 15 21 true 5");
}

#[test]
fn v16_real_world_strsim_algorithms_native_test() {
    let tmp = TempDir::new("fmt");
    let proj = tmp.path().join("strsim_smoke");
    let src_dir = proj.join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::write(
        proj.join("Cargo.toml"),
        "[package]\nname = \"strsim_smoke\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        src_dir.join("lib.rs"),
        r#"
use std::cmp::{max, min};
use std::collections::HashMap;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::hash::Hash;
use std::str::Chars;

#[derive(Debug, PartialEq)]
pub enum StrSimError {
    DifferentLengthArgs,
}

impl Display for StrSimError {
    fn fmt(&self, fmt: &mut Formatter<'_>) -> Result<(), fmt::Error> {
        let text = match self {
            StrSimError::DifferentLengthArgs => "Differing length arguments provided",
        };
        write!(fmt, "{}", text)
    }
}

impl Error for StrSimError {}

pub type HammingResult = Result<usize, StrSimError>;

pub fn generic_hamming<Iter1, Iter2, Elem1, Elem2>(a: Iter1, b: Iter2) -> HammingResult
where
    Iter1: IntoIterator<Item = Elem1>,
    Iter2: IntoIterator<Item = Elem2>,
    Elem1: PartialEq<Elem2>,
{
    let (mut ita, mut itb) = (a.into_iter(), b.into_iter());
    let mut count = 0;
    loop {
        match (ita.next(), itb.next()) {
            (Some(x), Some(y)) => {
                if x != y {
                    count += 1;
                }
            }
            (None, None) => return Ok(count),
            _ => return Err(StrSimError::DifferentLengthArgs),
        }
    }
}

pub fn hamming(a: &str, b: &str) -> HammingResult {
    generic_hamming(a.chars(), b.chars())
}

struct StringWrapper<'a>(&'a str);
impl<'b> IntoIterator for &StringWrapper<'b> {
    type Item = char;
    type IntoIter = Chars<'b>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.chars()
    }
}

pub fn generic_levenshtein<'a, 'b, Iter1, Iter2, Elem1, Elem2>(a: &'a Iter1, b: &'b Iter2) -> usize
where
    &'a Iter1: IntoIterator<Item = Elem1>,
    &'b Iter2: IntoIterator<Item = Elem2>,
    Elem1: PartialEq<Elem2>,
{
    let b_len = b.into_iter().count();
    let mut cache: Vec<usize> = (1..b_len + 1).collect();
    let mut result = b_len;
    for (i, a_elem) in a.into_iter().enumerate() {
        result = i + 1;
        let mut distance_b = i;
        for (j, b_elem) in b.into_iter().enumerate() {
            let cost = usize::from(a_elem != b_elem);
            let distance_a = distance_b + cost;
            distance_b = cache[j];
            result = min(result + 1, min(distance_a, distance_b + 1));
            cache[j] = result;
        }
    }
    result
}

pub fn levenshtein(a: &str, b: &str) -> usize {
    generic_levenshtein(&StringWrapper(a), &StringWrapper(b))
}

pub fn generic_damerau_levenshtein<Elem>(a_elems: &[Elem], b_elems: &[Elem]) -> usize
where
    Elem: Eq + Hash,
{
    let a_len = a_elems.len();
    let b_len = b_elems.len();
    if a_len == 0 {
        return b_len;
    }
    if b_len == 0 {
        return a_len;
    }
    let width = b_len + 2;
    let mut distances = vec![0; (a_len + 2) * width];
    let max_distance = a_len + b_len;
    distances[0] = max_distance;
    for i in 0..(a_len + 1) {
        distances[(i + 1) * width] = max_distance;
        distances[(i + 1) * width + 1] = i;
    }
    for j in 0..(b_len + 1) {
        distances[j + 1] = max_distance;
        distances[width + j + 1] = j;
    }
    let mut elems: HashMap<&Elem, usize> = HashMap::with_capacity(a_len);
    for i in 1..(a_len + 1) {
        let mut db = 0;
        for j in 1..(b_len + 1) {
            let k = match elems.get(&b_elems[j - 1]) {
                Some(&value) => value,
                None => 0,
            };
            let insertion_cost = distances[i * width + j + 1] + 1;
            let deletion_cost = distances[(i + 1) * width + j] + 1;
            let transposition_cost = distances[k * width + db] + (i - k - 1) + 1 + (j - db - 1);
            let mut substitution_cost = distances[i * width + j] + 1;
            if a_elems[i - 1] == b_elems[j - 1] {
                db = j;
                substitution_cost -= 1;
            }
            distances[(i + 1) * width + j + 1] = min(
                substitution_cost,
                min(insertion_cost, min(deletion_cost, transposition_cost)),
            );
        }
        elems.insert(&a_elems[i - 1], i);
    }
    distances[(a_len + 1) * width + b_len + 1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hamming_works() {
        assert_eq!(Ok(0), hamming("hamming", "hamming"));
        assert_eq!(Ok(3), hamming("hamming", "hammers"));
        assert_eq!(Ok(1), generic_hamming(&[1, 2, 4], &[1, 2, 3]));
        assert_eq!(
            Err(StrSimError::DifferentLengthArgs),
            generic_hamming("ham".chars(), "hamming".chars())
        );
    }

    #[test]
    fn levenshtein_works() {
        assert_eq!(0, levenshtein("", ""));
        assert_eq!(3, levenshtein("kitten", "sitting"));
        assert_eq!(2, levenshtein("öঙ香", "öa"));
    }

    #[test]
    fn generic_damerau_works() {
        let a: Vec<u32> = "ca".chars().collect();
        let b: Vec<u32> = "abc".chars().collect();
        assert_eq!(2, generic_damerau_levenshtein(&a, &b));
        assert_eq!(2, generic_damerau_levenshtein(&[1, 2], &[2, 1, 3]));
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
