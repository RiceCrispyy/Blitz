//! End-to-end tests for Blitz's expanded independent Rust language features:
//! `loop`, `for` ranges, `enum` & `match`, `impl` blocks & methods,
//! `print!`/`println!`/`eprint!`/`eprintln!` native I/O, and multi-file `mod`/`use`.
//! Runs across host native x86-64 (Linux ELF or Windows PE64) AND ARM64 VM.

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
        "blitz-lang-{}-{}-{label}{ext}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

fn run_native_and_arm(source: &str, expected_code: i32, expected_stdout: &str, expected_stderr: &str) {
    let module = ir::compile_source(source).unwrap_or_else(|e| panic!("compile failed: {e}\nsource:\n{source}"));
    for optimized in [false, true] {
        let mut m = module.clone();
        if optimized {
            optimizer::optimize(&mut m);
        }
        // 1. ARM64 ELF VM verification (runs on both Windows and Linux!).
        let arm_elf = arm_codegen::executable(&m).unwrap_or_else(|e| panic!("ARM64 emit failed: {e}"));
        let mut cpu = arm64::Cpu::default();
        let code = cpu.run_elf(&arm_elf, 2_000_000).unwrap_or_else(|e| panic!("ARM64 VM failed: {e}"));
        assert_eq!(code, (expected_code & 0xff) as u64, "ARM64 exit mismatch (opt={optimized})");
        assert_eq!(String::from_utf8_lossy(&cpu.stdout), expected_stdout, "ARM64 stdout mismatch (opt={optimized})");
        assert_eq!(String::from_utf8_lossy(&cpu.stderr), expected_stderr, "ARM64 stderr mismatch (opt={optimized})");

        // 2. Host native x86-64 execution (Windows PE64 or Linux ELF).
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        {
            let bytes = native::pe_executable(&m).unwrap_or_else(|e| panic!("PE64 emit failed: {e}"));
            let exe = temp_path(if optimized { "opt" } else { "dbg" }, ".exe");
            fs::write(&exe, bytes).unwrap();
            let out = Command::new(&exe).output().unwrap();
            let _ = fs::remove_file(&exe);
            assert_eq!(out.status.code(), Some(expected_code), "PE64 exit mismatch (opt={optimized})");
            assert_eq!(String::from_utf8_lossy(&out.stdout), expected_stdout, "PE64 stdout mismatch (opt={optimized})");
            assert_eq!(String::from_utf8_lossy(&out.stderr), expected_stderr, "PE64 stderr mismatch (opt={optimized})");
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
            assert_eq!(out.status.code(), Some(expected_code & 0xff), "ELF exit mismatch (opt={optimized})");
            assert_eq!(String::from_utf8_lossy(&out.stdout), expected_stdout, "ELF stdout mismatch (opt={optimized})");
            assert_eq!(String::from_utf8_lossy(&out.stderr), expected_stderr, "ELF stderr mismatch (opt={optimized})");
        }
    }
}

#[test]
fn loop_and_for_range_execution() {
    // loop with break & continue
    run_native_and_arm(
        r#"
        fn main() -> i32 {
            let mut i = 0;
            let mut sum = 0;
            loop {
                i += 1;
                if i == 3 { continue; }
                if i > 6 { break; }
                sum += i;
            }
            sum
        }
        "#,
        18, "", "",
    );

    // for exclusive and inclusive ranges with continue
    run_native_and_arm(
        r#"
        fn main() -> i32 {
            let mut total = 0;
            for i in 1..10 {
                if i % 2 == 0 { continue; }
                total += i;
            }
            // odd 1..10 = 1+3+5+7+9 = 25
            for j in 1..=5 {
                total += j;
            }
            // + 15 = 40
            // Also verify 0u8..=255u8 terminates cleanly without u8 overflow!
            let mut count: i32 = 0;
            for x in 0u8..=255u8 {
                if x == 255u8 { count += 2; }
            }
            total + count
        }
        "#,
        42, "", "",
    );
}

#[test]
fn enums_and_match_execution_and_safety() {
    run_native_and_arm(
        r#"
        enum Color {
            Red,
            Green = 10,
            Blue,
        }

        fn score(c: Color) -> i32 {
            match c {
                Color::Red => 5,
                Color::Green | Color::Blue => 20,
            }
        }

        fn classify(n: i32) -> i32 {
            let mut out = 0;
            match n {
                -1 => { out = 1; }
                0 | 1 | 2 => { out = 7; }
                _ => { out = 17; }
            }
            out
        }

        fn main() -> i32 {
            let a = Color::Red;
            let b = Color::Blue;
            let same = if a == Color::Red { 0 } else { 99 };
            // score(Red)=5, score(Blue)=20, classify(2)=7, classify(99)=17 -> 49 - 7 = 42
            let flag = match true { true => 0, false => 100 };
            score(a) + score(b) + classify(99) + same + flag
        }
        "#,
        42, "", "",
    );

    // Negative safety checks: non-exhaustive match, mixed enum comparison, raw int vs enum.
    for bad in [
        "enum E { A, B } fn f(x: E) -> i32 { match x { E::A => 1 } }",
        "enum A { X } enum B { Y } fn f() -> bool { A::X == B::Y }",
        "enum A { X } fn f() -> bool { A::X == 0 }",
        "fn f(x: i32) -> i32 { match x { 0 => 1, 1 => 2 } }",
    ] {
        assert!(ir::compile_source(bad).is_err(), "should reject: {bad}");
    }
}

#[test]
fn impl_blocks_and_methods() {
    run_native_and_arm(
        r#"
        pub struct Vec2 {
            pub x: i32,
            pub y: i32,
        }

        impl Vec2 {
            pub fn new(x: i32, y: i32) -> Self {
                Self { x: x, y: y }
            }
            pub fn dot(&self, other: &Self) -> i32 {
                self.x * other.x + self.y * other.y
            }
            pub fn scale(&mut self, factor: i32) {
                self.x *= factor;
                self.y *= factor;
            }
            pub fn sum(self) -> i32 {
                self.x + self.y
            }
        }

        pub fn main() -> i32 {
            let mut v = Vec2::new(3, 4);
            v.scale(2); // (6, 8)
            let u = Vec2::new(2, 1);
            let d = v.dot(&u); // 12 + 8 = 20
            let b = Box::new(Vec2::new(10, 12));
            let bd = b.dot(&Vec2::new(1, 1)); // 22
            let chain = Vec2::new(1, 2).sum(); // 3
            d + bd + chain - 3
        }
        "#,
        42, "", "",
    );

    // Calling &mut self on an immutable local must be rejected by the borrow checker.
    let bad = r#"
        struct Counter { n: i32 }
        impl Counter { fn inc(&mut self) { self.n += 1; } }
        fn main() -> i32 { let c = Counter { n: 0 }; c.inc(); c.n }
    "#;
    assert!(ir::compile_source(bad).is_err(), "immutable &mut self call must fail");
}

#[test]
fn native_print_println_eprintln_io() {
    run_native_and_arm(
        r#"
        fn main() -> i32 {
            print!("Hello, {}! ", "Blitz");
            println!("v={} neg={} zero={} ok={} no={} {{braces}}", 42, -12345, 0u64, true, false);
            eprintln!("err={}", 99u32);
            0
        }
        "#,
        0,
        "Hello, Blitz! v=42 neg=-12345 zero=0 ok=true no=false {braces}\n",
        "err=99\n",
    );
}

#[test]
fn multi_file_module_resolution() {
    let dir = temp_path("modproj", "");
    fs::create_dir_all(dir.join("util")).unwrap();
    fs::write(
        dir.join("math.rs"),
        r#"
        pub const BONUS: i32 = 6;
        pub struct Pair { pub a: i32, pub b: i32 }
        impl Pair {
            pub fn new(a: i32, b: i32) -> Self { Self { a: a, b: b } }
            pub fn total(&self) -> i32 { self.a + self.b }
        }
        pub fn square(x: i32) -> i32 { x * x }
        "#,
    ).unwrap();
    fs::write(
        dir.join("util").join("mod.rs"),
        r#"
        pub fn add_one(x: i32) -> i32 { x + 1 }
        "#,
    ).unwrap();
    let main_rs = dir.join("main.rs");
    fs::write(
        &main_rs,
        r#"
        mod math;
        mod util;
        use math::square;
        use math::Pair;

        pub fn main() -> i32 {
            let p = Pair::new(square(5), 10); // 25 + 10 = 35
            let res = util::add_one(p.total()) + math::BONUS; // 36 + 6 = 42
            println!("res={}", res);
            res
        }
        "#,
    ).unwrap();

    let module = ir::compile_file(&main_rs).unwrap();
    let arm_elf = arm_codegen::executable(&module).unwrap();
    let mut cpu = arm64::Cpu::default();
    assert_eq!(cpu.run_elf(&arm_elf, 200_000), Ok(42));
    assert_eq!(String::from_utf8_lossy(&cpu.stdout), "res=42\n");

    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        let exe = dir.join("app.exe");
        let status = Command::new(env!("CARGO_BIN_EXE_blitz"))
            .args(["native"])
            .arg(&main_rs)
            .args(["-o"])
            .arg(&exe)
            .output()
            .unwrap();
        assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
        let run = Command::new(&exe).output().unwrap();
        assert_eq!(run.status.code(), Some(42));
        assert_eq!(String::from_utf8_lossy(&run.stdout), "res=42\n");
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        let exe = dir.join("app");
        let status = Command::new(env!("CARGO_BIN_EXE_blitz"))
            .args(["native"])
            .arg(&main_rs)
            .args(["-o"])
            .arg(&exe)
            .output()
            .unwrap();
        assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
        let run = Command::new(&exe).output().unwrap();
        assert_eq!(run.status.code(), Some(42));
        assert_eq!(String::from_utf8_lossy(&run.stdout), "res=42\n");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn tagged_data_enums_destructuring_if_let_and_while_let() {
    run_native_and_arm(
        r#"
        struct Point { x: i32, y: i32 }

        enum Shape {
            Empty,
            Circle(i32),
            Rect(i32, i32),
            At { origin: Point, weight: i32 },
        }

        impl Shape {
            fn area(&self) -> i32 {
                match self {
                    Shape::Empty => 0,
                    Shape::Circle(r) => r * r,
                    Shape::Rect(w, h) => w * h,
                    Shape::At { origin, weight } => origin.x + origin.y + weight,
                }
            }
        }

        enum Step {
            More(i32),
            Done,
        }

        fn next_step(n: i32) -> Step {
            if n > 0 { Step::More(n) } else { Step::Done }
        }

        fn main() -> i32 {
            let s1 = Shape::Circle(3); // 9
            let s2 = Shape::Rect(4, 5); // 20
            let s3 = Shape::At { origin: Point { x: 2, y: 3 }, weight: 4 }; // 9
            let s4 = if s1.area() == 9 { Shape::Empty } else { Shape::Circle(100) }; // 0

            let bonus = if let Shape::Circle(r) = s1 { r } else { 0 }; // 3
            let mut acc = 0;
            let mut cur = 2;
            while let Step::More(v) = next_step(cur) {
                acc += v;
                cur -= 1;
            }
            // s1(9) + s2(20) + s3(9) + s4(0) + bonus(3) + acc(2+1=3) - 2 = 42
            let mut extra = 0;
            if let Shape::Rect(w, _) = s2 {
                extra = w - 6; // -2
            }
            s1.area() + s2.area() + s3.area() + s4.area() + bonus + acc + extra
        }
        "#,
        42, "", "",
    );

    for bad in [
        "enum E { A(i32), B } fn f(e: E) -> i32 { match e { E::A(x) => x } }",
        "enum E { A(i32), B } fn f(e: E) -> i32 { match e { E::A(x, y) => x + y, E::B => 0 } }",
        "enum E { A(i32), B } fn f() -> bool { E::A(1) == E::B }",
        "enum E { A(i32), B } fn f() -> E { E::A }",
    ] {
        assert!(ir::compile_source(bad).is_err(), "should reject: {bad}");
    }
}
