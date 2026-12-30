//! End-to-end tests for Blitz's v0.6.0 Rust language features:
//! - Built-in `Option<T>` and `Result<T, E>` prelude
//! - Generics & demand-driven monomorphization (structs, enums, impls, functions, turbofish)
//! - Traits, default methods, and bounded static dispatch
//! - Capturing closures and higher-order generic functions
//! Runs across host native x86-64 (Windows PE64 or Linux ELF) AND ARM64 VM.

use blitz::{arm64, arm_codegen, ir, native, optimizer};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
static EXEC_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn temp_path(label: &str, ext: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "blitz-adv-{}-{}-{label}{ext}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

fn run_native_and_arm(source: &str, expected_code: i32, expected_stdout: &str) {
    let module = ir::compile_source(source)
        .unwrap_or_else(|e| panic!("compile failed: {e}\nsource:\n{source}"));
    for optimized in [false, true] {
        let mut m = module.clone();
        if optimized {
            optimizer::optimize(&mut m);
        }
        let arm_elf =
            arm_codegen::executable(&m).unwrap_or_else(|e| panic!("ARM64 emit failed: {e}"));
        let mut cpu = arm64::Cpu::default();
        let code = cpu
            .run_elf(&arm_elf, 2_000_000)
            .unwrap_or_else(|e| panic!("ARM64 VM failed: {e}"));
        assert_eq!(
            code,
            (expected_code & 0xff) as u64,
            "ARM64 exit mismatch (opt={optimized})"
        );
        assert_eq!(
            String::from_utf8_lossy(&cpu.stdout),
            expected_stdout,
            "ARM64 stdout mismatch (opt={optimized})"
        );

        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        {
            let bytes =
                native::pe_executable(&m).unwrap_or_else(|e| panic!("PE64 emit failed: {e}"));
            let exe = temp_path(if optimized { "opt" } else { "dbg" }, ".exe");
            fs::write(&exe, bytes).unwrap();
            let out = Command::new(&exe).output().unwrap();
            let _ = fs::remove_file(&exe);
            assert_eq!(
                out.status.code(),
                Some(expected_code),
                "PE64 exit mismatch (opt={optimized})"
            );
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                expected_stdout,
                "PE64 stdout mismatch (opt={optimized})"
            );
        }
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            use std::os::unix::fs::PermissionsExt;
            let _guard = EXEC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let bytes = native::executable(&m).unwrap_or_else(|e| panic!("ELF emit failed: {e}"));
            let exe = temp_path(if optimized { "opt" } else { "dbg" }, "");
            fs::write(&exe, bytes).unwrap();
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
            let out = Command::new(&exe).output().unwrap();
            let _ = fs::remove_file(&exe);
            assert_eq!(
                out.status.code(),
                Some(expected_code & 0xff),
                "ELF exit mismatch (opt={optimized})"
            );
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                expected_stdout,
                "ELF stdout mismatch (opt={optimized})"
            );
        }
    }
}

#[test]
fn builtin_option_and_result_prelude() {
    run_native_and_arm(
        r#"
        fn checked_div(a: i32, b: i32) -> Option<i32> {
            if b == 0 {
                Option::<i32>::None
            } else {
                Option::Some(a / b)
            }
        }

        fn parse_positive(x: i32) -> Result<i32, i32> {
            if x > 0 {
                Result::<i32, i32>::Ok(x * 2)
            } else {
                Result::<i32, i32>::Err(-1)
            }
        }

        fn main() -> i32 {
            let a = checked_div(20, 4);
            let b = checked_div(20, 0);
            let mut total = 0;
            if a.is_some() {
                total += a.unwrap_or(0);
            }
            if b.is_none() {
                total += b.unwrap_or(7);
            }
            if let Option::Some(v) = checked_div(18, 3) {
                total += v;
            }
            let r1 = parse_positive(5);
            let r2 = parse_positive(-3);
            if r1.is_ok() {
                total += r1.unwrap_or(0);
            }
            if r2.is_err() {
                match r2 {
                    Result::Ok(_) => {},
                    Result::Err(code) => { total += -code; }
                }
            }
            println!("total={}", total);
            total
        }
        "#,
        29,
        "total=29\n",
    );
}

#[test]
fn generic_structs_enums_impls_and_functions() {
    run_native_and_arm(
        r#"
        struct Pair<T, U> {
            first: T,
            second: U,
        }

        impl<T, U> Pair<T, U> {
            fn new(first: T, second: U) -> Self {
                Pair { first: first, second: second }
            }
            fn get_first(&self) -> T {
                self.first
            }
            fn swap(self) -> Pair<U, T> {
                Pair { first: self.second, second: self.first }
            }
        }

        enum Either<L, R> {
            Left(L),
            Right(R),
        }

        fn pick_first<T>(a: T, _b: T) -> T {
            a
        }

        fn id<T>(x: T) -> T {
            x
        }

        fn main() -> i32 {
            let p = Pair::new(10i32, 25i64);
            let sw = p.swap();
            let v1 = sw.get_first() as i32;
            let v2 = sw.second;
            let picked = pick_first(7i32, 99i32);
            let forced = id::<i32>(4);
            let e: Either<i32, i64> = Either::Left(6i32);
            let ev = match e {
                Either::Left(n) => n,
                Either::Right(m) => m as i32,
            };
            let nested: Option<Pair<i32, i32>> = Option::Some(Pair { first: 2, second: 3 });
            let nv = match nested {
                Option::Some(inner) => inner.first + inner.second,
                Option::None => 0,
            };
            let ans = v1 + v2 + picked + forced + ev + nv;
            println!("ans={}", ans);
            ans
        }
        "#,
        57,
        "ans=57\n",
    );
}

#[test]
fn traits_default_methods_and_bounded_generics() {
    run_native_and_arm(
        r#"
        trait Area {
            fn area(&self) -> i32;
            fn double_area(&self) -> i32 {
                self.area() * 2
            }
        }

        trait Scale {
            fn factor(&self) -> i32;
        }

        struct Rect { w: i32, h: i32 }
        struct Square { s: i32 }

        impl Area for Rect {
            fn area(&self) -> i32 { self.w * self.h }
        }
        impl Scale for Rect {
            fn factor(&self) -> i32 { 3 }
        }

        impl Area for Square {
            fn area(&self) -> i32 { self.s * self.s }
            fn double_area(&self) -> i32 { self.s * self.s * 2 + 1 }
        }

        fn measure<T: Area>(shape: &T) -> i32 {
            shape.area() + shape.double_area()
        }

        fn scaled_area<T: Area + Scale>(shape: &T) -> i32 {
            shape.area() * shape.factor()
        }

        fn main() -> i32 {
            let r = Rect { w: 3, h: 4 };
            let s = Square { s: 2 };
            let a = measure(&r);
            let b = measure(&s);
            let c = scaled_area(&r);
            let ans = a + b + c;
            println!("a={} b={} c={}", a, b, c);
            ans
        }
        "#,
        85,
        "a=36 b=13 c=36\n",
    );

    // Negative test: missing required trait method
    let missing = ir::compile_source(
        r#"
        trait Foo { fn bar(&self) -> i32; }
        struct S { x: i32 }
        impl Foo for S {}
        fn main() -> i32 { 0 }
        "#,
    );
    assert!(missing.is_err(), "missing required trait method must be rejected");

    // Negative test: unsatisfied trait bound
    let unbound = ir::compile_source(
        r#"
        trait Foo { fn bar(&self) -> i32; }
        struct S { x: i32 }
        fn call_foo<T: Foo>(v: &T) -> i32 { v.bar() }
        fn main() -> i32 {
            let s = S { x: 1 };
            call_foo(&s)
        }
        "#,
    );
    assert!(unbound.is_err(), "unsatisfied trait bound must be rejected");
}

#[test]
fn closures_capturing_and_higher_order_generics() {
    run_native_and_arm(
        r#"
        fn apply<F>(f: F, x: i32) -> i32 {
            f(x)
        }

        fn apply_twice<F>(f: F, x: i32) -> i32 {
            let a = f(x);
            f(a)
        }

        fn main() -> i32 {
            let zero_arg = || 5i32;
            let mul2 = |x: i32| x * 2;
            let offset = 7i32;
            let scale = 3i32;
            let affine = move |x: i32| {
                let t = x * scale;
                t + offset
            };

            let r0 = zero_arg();
            let r1 = apply(mul2, 6);
            let r2 = apply(affine, 4);
            let r3 = apply(|v: i32| v + offset, 10);
            let r4 = apply_twice(|v: i32| v + 2, 10);
            let ans = r0 + r1 + r2 + r3 + r4;
            println!("r0={} r1={} r2={} r3={} r4={}", r0, r1, r2, r3, r4);
            ans
        }
        "#,
        67,
        "r0=5 r1=12 r2=19 r3=17 r4=14\n",
    );
}

#[test]
fn first_class_str_slices_and_runtime_io() {
    run_native_and_arm(
        r#"
        struct Banner {
            title: &str,
            code: i32,
        }

        fn classify(n: i32) -> &'static str {
            if n > 0 {
                "positive"
            } else if n < 0 {
                "negative"
            } else {
                "zero"
            }
        }

        fn describe(opt: Option<&str>) -> &str {
            match opt {
                Option::Some(msg) => msg,
                Option::None => "missing",
            }
        }

        fn greet(who: &str) -> usize {
            println!("Hello, {}! (len={})", who, who.len());
            who.len()
        }

        fn main() -> i32 {
            let empty = "";
            let name: &str = "Blitz";
            let b = Banner { title: "v0.6", code: 6 };
            let n1 = greet(name);
            let tag = classify(5);
            let tag0 = classify(0);
            let o1: Option<&str> = Option::Some("found");
            let o2: Option<&str> = Option::None;
            let d1 = describe(o1);
            let d2 = describe(o2);
            println!("title={} empty={} tag={} tag0={} d1={} d2={}", b.title, empty.is_empty(), tag, tag0, d1, d2);
            (n1 + tag.len() + d1.len() + d2.len()) as i32 + b.code
        }
        "#,
        31,
        "Hello, Blitz! (len=5)\ntitle=v0.6 empty=true tag=positive tag0=zero d1=found d2=missing\n",
    );

    assert!(
        ir::compile_source(r#"fn f() { "hi" }"#).is_err(),
        "returning &str from unit function must be rejected"
    );
}

#[test]
fn ergonomics_type_aliases_chars_str_match_and_impl_trait() {
    run_native_and_arm(
        r#"
        type Byte = u8;
        type OptInt = Option<i32>;

        trait Score {
            fn score(&self) -> i32;
        }

        struct Point { x: i32, y: i32 }

        impl Score for Point {
            fn score(&self) -> i32 { self.x + self.y }
        }

        fn eval_score(s: &impl Score) -> i32 {
            s.score() * 2
        }

        fn parse_cmd(cmd: &str) -> i32 {
            match cmd {
                "start" => 10,
                "stop" | "halt" => 20,
                _ => -1,
            }
        }

        fn main() -> i32 {
            let b: Byte = b'A';
            let ch: char = 'B';
            let x = 3;
            let y = 4;
            let p = Point { x, y };
            let sc = eval_score(&p);
            let c1 = parse_cmd("start");
            let c2 = parse_cmd("halt");
            let c3 = parse_cmd("other");
            let eq = if "blitz" == "blitz" && "a" != "b" { 1 } else { 0 };
            let o: OptInt = Option::Some(5);
            let ov = o.unwrap_or(0);
            let ans = (b as i32 - 65) + (ch as i32 - 65) + sc + c1 + c2 + c3 + eq + ov;
            println!("ans={}", ans);
            ans
        }
        "#,
        50,
        "ans=50\n",
    );
}

#[test]
fn dynamic_vec_and_owned_string_collections() {
    run_native_and_arm(
        r#"
        fn main() -> i32 {
            // Dynamic Vec<i32> with automatic capacity growth (past initial cap=8)
            let mut nums: Vec<i32> = Vec::new();
            for i in 1..=12 {
                nums.push(i);
            }
            assert_eq!(nums.len(), 12usize);
            assert!(nums.capacity() >= 12usize);
            assert_eq!(nums.at(0usize), 1);
            assert_eq!(nums.at(11usize), 12);
            nums.set(0usize, 10);
            let popped = nums.pop().unwrap_or(0);
            assert_eq!(popped, 12);
            assert_eq!(nums.len(), 11usize);
            assert!(nums.get(99usize).is_none());

            let mut sum = 0;
            for i in 0usize..nums.len() {
                sum += nums.get(i).unwrap_or(0);
            }
            nums.free();

            // vec![...] and vec![val; count] macros
            let mut v1 = vec![2i32, 4i32, 6i32];
            let mut v2 = vec![3i32; 4usize];
            let mut macro_sum = 0;
            for i in 0usize..v1.len() { macro_sum += v1.at(i); }
            for i in 0usize..v2.len() { macro_sum += v2.at(i); }
            v1.free();
            v2.free();

            // Owned heap String with push_str, push_byte, growth, as_str, eq_str, println!
            let mut msg = String::from("Blitz");
            msg.push_str(" v0.7");
            msg.push_byte(b'!');
            assert_eq!(msg.len(), 11usize);
            assert!(msg.eq_str("Blitz v0.7!"));
            assert_eq!(msg.as_str(), "Blitz v0.7!");
            println!("msg={} sum={} msum={}", msg, sum, macro_sum);
            msg.free();

            // sum = 10 + (2+3+4+5+6+7+8+9+10+11) = 75; macro_sum = 12 + 12 = 24 -> 99
            sum + macro_sum
        }
        "#,
        99,
        "msg=Blitz v0.7! sum=75 msum=24\n",
    );
}



