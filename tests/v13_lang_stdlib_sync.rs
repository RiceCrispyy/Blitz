//! Comprehensive v1.3.0 integration test suite covering:
//! - Step 1: Block expressions (`{ ... }`, multi-statement `if`/`match` arms with diverging arms),
//!           tuple structs (`struct Meters(i32);`, generic `struct Pair<T>(T, T);`),
//!           struct update syntax (`Point { x: 99, ..base }`), raw & byte string literals
//!           (`r"..."`, `r#"..."#`, `b"..."`), trait associated types (`type Item;`, `Self::Item`),
//!           remaining operator traits (`Neg`, `Rem`, `BitAnd`, `BitOr`, `BitXor`, `Shl`, `Shr`),
//!           and `Display` (`fmt_str` via `{}` in `format!` & `println!`).
//! - Step 2: Rich stdlib methods on `Option<T>`, `Result<T, E>`, `Vec<T>` (`.sort()`, `.reverse()`,
//!           `.insert()`, `.remove()`, `.contains()`, `.extend()`, `.clone()`), `VecIter<T>`
//!           (`.skip()`, `.take()`, `.min()`, `.max()`, `.find()`, `.position()`), `HashMap`
//!           (`.keys()`, `.values()`), `VecDeque<T>` ring buffer, and `String` (`.pop()`, `.repeat()`,
//!           `.lines_count()`, `.line_nth()`).
//! - Step 3: Native hardware `AtomicBool` and multi-threaded `Mutex<T>` + RAII `MutexGuard<T>`
//!           protecting both scalars and structs across concurrent OS threads.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEST_ID: AtomicUsize = AtomicUsize::new(0);

fn scratch_dir(tag: &str) -> PathBuf {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("blitz_v13_{tag}_{}_{id}", std::process::id()));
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
fn step1_blocks_tuple_structs_update_raw_strings_assoc_types_ops_and_display() {
    let src = r##"
        #[derive(Clone, PartialEq)]
        struct Meters(i32);

        struct Pair<T>(T, T);

        struct Config {
            host_id: i32,
            port: i32,
            tls: bool,
        }

        trait Sequence {
            type Item;
            fn head(&self) -> Self::Item;
        }

        struct FixedSeq {
            first: i32,
        }

        impl Sequence for FixedSeq {
            type Item = i32;
            fn head(&self) -> Self::Item {
                self.first
            }
        }

        #[derive(PartialEq)]
        struct Bits {
            v: i32,
        }

        impl Neg for Bits {
            fn neg(self) -> Bits { Bits { v: -self.v } }
        }
        impl Rem for Bits {
            fn rem(self, rhs: Bits) -> Bits { Bits { v: self.v % rhs.v } }
        }
        impl BitAnd for Bits {
            fn bitand(self, rhs: Bits) -> Bits { Bits { v: self.v & rhs.v } }
        }
        impl BitOr for Bits {
            fn bitor(self, rhs: Bits) -> Bits { Bits { v: self.v | rhs.v } }
        }
        impl BitXor for Bits {
            fn bitxor(self, rhs: Bits) -> Bits { Bits { v: self.v ^ rhs.v } }
        }
        impl Shl for Bits {
            fn shl(self, rhs: Bits) -> Bits { Bits { v: self.v << rhs.v } }
        }
        impl Shr for Bits {
            fn shr(self, rhs: Bits) -> Bits { Bits { v: self.v >> rhs.v } }
        }
        impl Display for Bits {
            fn fmt_str(&self) -> String {
                format!("Bits({})", self.v)
            }
        }

        fn unwrap_or_bail(r: Result<i32, i32>) -> i32 {
            let val = match r {
                Result::Ok(n) => {
                    let doubled = n * 2;
                    doubled + 1
                }
                Result::Err(_) => {
                    return -99;
                }
            };
            val
        }

        fn main() -> i32 {
            // 1. Block expressions + multi-statement if/match expression arms
            let blk = {
                let a = 12;
                let b = a * 3;
                b + 6
            };
            assert_eq!(blk, 42);

            let chosen = if blk > 40 {
                let tmp = blk - 2;
                tmp / 2
            } else {
                0
            };
            assert_eq!(chosen, 20);
            assert_eq!(unwrap_or_bail(Result::<i32, i32>::Ok(10)), 21);
            assert_eq!(unwrap_or_bail(Result::<i32, i32>::Err(5)), -99);

            // 2. Tuple structs (concrete & generic)
            let m = Meters(75);
            assert_eq!(m.0, 75);
            let m2 = m.clone();
            assert!(m == m2);

            let pr = Pair(11i64, 29i64);
            assert_eq!(pr.0 + pr.1, 40i64);

            // 3. Struct update syntax (`..base`)
            let base = Config { host_id: 1, port: 8080, tls: true };
            let updated = Config { port: 9090, ..base };
            assert_eq!(updated.host_id, 1);
            assert_eq!(updated.port, 9090);
            assert!(updated.tls);

            // 4. Raw strings & byte strings
            let path = r"C:\blitz\v13";
            assert_eq!(path.len(), 12usize);
            let quoted = r#"say "hi"!"#;
            assert_eq!(quoted.len(), 9usize);
            let bs = b"AB\x43";
            assert_eq!(bs.len(), 3usize);
            assert!(bs == "ABC");

            // 5. Associated types on traits (`Self::Item` & `FixedSeq::Item`)
            let seq = FixedSeq { first: 123 };
            let h: FixedSeq::Item = seq.head();
            assert_eq!(h, 123);

            // 6. Operator overloading (`Neg`, `Rem`, `BitAnd`, `BitOr`, `BitXor`, `Shl`, `Shr`) + `Display`
            let b1 = Bits { v: 14 };
            let b2 = Bits { v: 5 };
            assert_eq!((-b1).v, -14);
            assert_eq!((Bits { v: 17 } % b2).v, 2);
            assert_eq!((Bits { v: 0b1100 } & Bits { v: 0b1010 }).v, 0b1000);
            assert_eq!((Bits { v: 0b1100 } | Bits { v: 0b0011 }).v, 0b1111);
            assert_eq!((Bits { v: 0b1100 } ^ Bits { v: 0b1010 }).v, 0b0110);
            assert_eq!((Bits { v: 3 } << Bits { v: 2 }).v, 12);
            assert_eq!((Bits { v: 24 } >> Bits { v: 2 }).v, 6);

            let disp = format!("val={}", Bits { v: 77 });
            assert!(disp.eq_str("val=Bits(77)"));
            println!("step1-ok {}", Bits { v: 7 });
            0
        }
    "##;
    let (code, stdout, stderr) = compile_and_run_native("step1", src);
    assert_eq!(code, 0, "step1 failed: stdout={stdout} stderr={stderr}");
    assert_eq!(stdout.trim(), "step1-ok Bits(7)");
}

#[test]
fn step2_option_result_vec_iter_hashmap_vecdeque_and_string_stdlib() {
    let src = r#"
        fn main() -> i32 {
            // 1. Option combinators
            let o1 = Option::Some(10i32);
            assert_eq!(o1.map(|x| x * 3).unwrap(), 30);
            let o2 = Option::Some(5i32).and_then(|x| if x > 0 { Option::Some(x + 7) } else { Option::<i32>::None });
            assert_eq!(o2.expect("should be some"), 12);
            let o3 = Option::<i32>::None.unwrap_or_else(|| 88);
            assert_eq!(o3, 88);
            let r_from_o = Option::Some(9i32).ok_or(-1i32);
            assert_eq!(r_from_o.unwrap(), 9);
            let r_err = Option::<i32>::None.ok_or(-7i32);
            assert_eq!(r_err.unwrap_err(), -7);

            // 2. Result combinators
            let r1: Result<i32, i32> = Result::Ok(4);
            assert_eq!(r1.map(|x| x + 6).unwrap(), 10);
            let r2: Result<i32, i32> = Result::Err(3);
            assert_eq!(r2.map_err(|e| e * 10).unwrap_err(), 30);
            let r3: Result<i32, i32> = Result::Ok(8);
            assert_eq!(r3.and_then(|x| Result::<i32, i32>::Ok(x * 2)).ok().unwrap(), 16);

            // 3. Vec rich methods (sort, reverse, swap, insert, remove, contains, clone, extend)
            let mut v = vec![50, 10, 40, 20, 30];
            v.sort();
            assert_eq!(v.first().unwrap(), 10);
            assert_eq!(v.last().unwrap(), 50);
            assert_eq!(v[2], 30);
            assert!(v.contains(40));
            assert!(!v.contains(99));

            v.reverse();
            assert_eq!(v[0], 50);
            assert_eq!(v[4], 10);

            let removed = v.remove(1usize);
            assert_eq!(removed, 40);
            assert_eq!(v.len(), 4usize);
            v.insert(1usize, 45);
            assert_eq!(v[1], 45);
            let v_copy = v.clone();
            v.extend(&v_copy);
            assert_eq!(v.len(), 10usize);

            // 4. VecIter combinators (skip, take, min, max, find, position)
            let nums = vec![5, 12, 3, 25, 18, 9];
            let mid_sum = nums.iter().skip(1usize).take(3usize).sum(); // 12 + 3 + 25 = 40
            assert_eq!(mid_sum, 40);
            assert_eq!(nums.iter().min().unwrap(), 3);
            assert_eq!(nums.iter().max().unwrap(), 25);
            assert_eq!(nums.iter().find(|x| x > 15).unwrap(), 25);
            assert_eq!(nums.iter().position(|x| x == 18).unwrap(), 4usize);

            // 5. HashMap::keys() & HashMap::values()
            let mut hm: HashMap<i32, i32> = HashMap::new();
            hm.insert(1, 100);
            hm.insert(2, 200);
            hm.insert(3, 300);
            assert_eq!(hm.keys().iter().sum(), 6);
            assert_eq!(hm.values().iter().sum(), 600);

            // 6. VecDeque<i32> ring buffer (push_front/push_back/pop_front/pop_back + growth past 8)
            let mut dq: VecDeque<i32> = VecDeque::new();
            dq.push_back(10);
            dq.push_back(20);
            dq.push_front(5);
            dq.push_front(1);
            assert_eq!(dq.front().unwrap(), 1);
            assert_eq!(dq.back().unwrap(), 20);
            assert_eq!(dq.pop_front().unwrap(), 1);
            assert_eq!(dq.pop_back().unwrap(), 20);
            let mut k = 0i32;
            while k < 12 {
                dq.push_back(100 + k);
                k = k + 1;
            }
            assert_eq!(dq.len(), 14usize);
            assert_eq!(dq.at(0usize), 5);
            assert_eq!(dq.at(1usize), 10);
            assert_eq!(dq.at(13usize), 111);

            // 7. String::pop, repeat, lines_count, line_nth
            let mut s = String::from("abc");
            assert_eq!(s.pop().unwrap(), 99u8);
            assert!(s.eq_str("ab"));
            assert!(s.repeat(3usize).eq_str("ababab"));

            let doc = String::from("first\r\nsecond\nthird");
            assert_eq!(doc.lines_count(), 3usize);
            assert!(doc.line_nth(0usize).eq_str("first"));
            assert!(doc.line_nth(1usize).eq_str("second"));
            assert!(doc.line_nth(2usize).eq_str("third"));

            println!("step2-ok");
            0
        }
    "#;
    let (code, stdout, stderr) = compile_and_run_native("step2", src);
    assert_eq!(code, 0, "step2 failed: stdout={stdout} stderr={stderr}");
    assert_eq!(stdout.trim(), "step2-ok");

    // Verify Option::None.unwrap() panics with Rust exit code 101!
    let panic_src = r#"
        fn main() -> i32 {
            let x: Option<i32> = Option::<i32>::None;
            x.unwrap()
        }
    "#;
    let (pcode, _, perr) = compile_and_run_native("step2_panic", panic_src);
    assert_eq!(pcode, 101, "expected panic exit 101, got {pcode} stderr={perr}");
    assert!(perr.contains("Option::unwrap()"), "stderr={perr}");
}

#[test]
fn step3_atomic_bool_and_multithreaded_mutex_raii() {
    let src = r#"
        struct Account {
            deposits: i64,
            total: i64,
        }

        fn flag_worker(flag_ptr: i64) -> i64 {
            thread::sleep_ms(10u64);
            AtomicBool::store_ptr(flag_ptr as usize, true);
            1i64
        }

        fn mutex_worker(mtx_ptr: i64) -> i64 {
            let mtx = Mutex::<Account>::from_raw(mtx_ptr as usize);
            let mut i = 0i32;
            while i < 100 {
                let mut guard = mtx.lock();
                let cur = guard.get();
                guard.set(Account { deposits: cur.deposits + 1i64, total: cur.total + 5i64 });
                // guard drops & unlocks automatically at end of each loop iteration!
                i = i + 1;
            }
            100i64
        }

        fn main() -> i32 {
            // 1. Hardware AtomicBool across threads
            let ready = AtomicBool::new(false);
            assert!(!ready.load());
            assert!(!ready.compare_exchange(false, true));
            assert!(ready.load());
            ready.store(false);

            let fw = thread::spawn(flag_worker, ready.as_ptr() as i64);
            while !ready.load() {
                thread::sleep_ms(1u64);
            }
            assert_eq!(fw.join(), 1i64);
            assert!(ready.load());

            // 2. 4 OS threads contending on a single Mutex<Account> with RAII MutexGuard<Account>
            let acct_mtx = Mutex::new(Account { deposits: 0i64, total: 0i64 });
            let ptr = acct_mtx.as_ptr() as i64;
            let t1 = thread::spawn(mutex_worker, ptr);
            let t2 = thread::spawn(mutex_worker, ptr);
            let t3 = thread::spawn(mutex_worker, ptr);
            let t4 = thread::spawn(mutex_worker, ptr);
            assert_eq!(t1.join(), 100i64);
            assert_eq!(t2.join(), 100i64);
            assert_eq!(t3.join(), 100i64);
            assert_eq!(t4.join(), 100i64);

            let final_guard = acct_mtx.lock();
            let final_acct = final_guard.get();
            assert_eq!(final_acct.deposits, 400i64);
            assert_eq!(final_acct.total, 2000i64);

            println!("step3-ok deposits={} total={}", final_acct.deposits, final_acct.total);
            0
        }
    "#;
    let (code, stdout, stderr) = compile_and_run_native("step3", src);
    assert_eq!(code, 0, "step3 failed: stdout={stdout} stderr={stderr}");
    assert_eq!(stdout.trim(), "step3-ok deposits=400 total=2000");
}
