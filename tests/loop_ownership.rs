#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use blitz::{arm64, arm_codegen, ir, native, optimizer};
use std::{fs, os::unix::fs::PermissionsExt, path::{Path, PathBuf}, process::Command};

struct Scratch(PathBuf);
impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("blitz-{label}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn reference(dir: &Path, body: &str, count: i32) -> std::process::Output {
    let source = dir.join("reference.rs");
    fs::write(&source, format!("fn run(limit:i32)->i32{{{body}}} fn main(){{std::process::exit(run({count}));}}")).unwrap();
    Command::new("rustc").args(["--edition=2024", "-Awarnings"]).arg(&source)
        .arg("-o").arg(dir.join("reference")).output().unwrap()
}

#[test]
fn loop_carried_consumption_and_reinitialization() {
    let dir = Scratch::new("owner-backedges");
    let cases = [
        // Only continue predecessors; the next iteration must initialize b.
        "let mut b=Box::new(19i32);let mut n=0;let mut sum=0;while n<limit{b=Box::new(42i32);sum+=*b;drop(b);n+=1;continue;}b=Box::new(42i32);if sum==42*limit{*b}else{1}",
        // Mix a consumed continue predecessor and an available normal edge.
        "let mut b=Box::new(19i32);let mut n=0;let mut sum=0;while n<limit{b=Box::new(42i32);n+=1;sum+=*b;if n==1{drop(b);continue;}}b=Box::new(42i32);if sum==42*limit{*b}else{1}",
        // A consumed normal predecessor is also a header alternative.
        "let mut b=Box::new(19i32);let mut n=0;let mut sum=0;while n<limit{b=Box::new(42i32);sum+=*b;drop(b);n+=1;}b=Box::new(42i32);if sum==42*limit{*b}else{1}",
        // Both arms restore an inherited maybe-moved binding before use.
        "let mut b=Box::new(19i32);let mut n=0;let mut sum=0;while n<limit{if n==0{b=Box::new(42i32);}else{b=Box::new(42i32);}sum+=*b;drop(b);n+=1;continue;}if sum==42*limit{42}else{1}",
        // Independent owners and an inner consuming break.
        "let mut a=Box::new(19i32);let mut b=Box::new(23i32);let mut n=0;let mut sum=0;while n<limit{a=Box::new(19i32);b=Box::new(23i32);while true{drop(a);break;}a=Box::new(19i32);sum+=*a+*b;drop(b);n+=1;continue;}if sum==42*limit{42}else{1}",
        // Conditional consumption on a reaching normal edge; cleanup uses the flag.
        "let mut b=Box::new(19i32);let mut n=0;while n<limit{b=Box::new(42i32);n+=1;if n==1{drop(b);}else{}}42",
        // A consumed entry is not a live owner on the zero-iteration path.
        "let mut b=Box::new(19i32);drop(b);let mut n=0;while n<limit{b=Box::new(42i32);n+=1;continue;}b=Box::new(42i32);*b",
        // The exact former conservative rejection in owned_box_balanced_conditional_moves.
        "let mut a=Box::new(1);while true{if true{drop(a);}else{drop(a);}break;}42",
        // Nested continue edges are independent; reinitialization restores access.
        "let mut a=Box::new(19i32);let mut b=Box::new(23i32);let mut n=0;let mut sum=0;while n<limit{a=Box::new(19i32);let mut j=0;while j<2{b=Box::new(23i32);sum+=*a+*b;drop(b);j+=1;continue;}drop(a);n+=1;continue;}if sum==84*limit{42}else{1}",
    ];
    for (case, body) in cases.iter().enumerate() {
        for count in [0, 1, 3] {
            let output = reference(&dir.0, body, count);
            assert!(output.status.success(), "rustc case {case}: {}", String::from_utf8_lossy(&output.stderr));
            assert_eq!(Command::new(dir.0.join("reference")).status().unwrap().code(), Some(42));
            let source = format!("fn run(limit:i32)->i32{{{body}}} fn main()->i32{{run({count})}}");
            let module = ir::compile_source(&source).unwrap_or_else(|e| panic!("case {case}, count {count}: {e}"));
            for optimized in [false, true] {
                let mut m = module.clone();
                if optimized { optimizer::optimize(&mut m); }
                assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(), 100_000), Ok(42), "ARM64 raw case {case}, count {count}, optimized {optimized}");
                assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(), 100_000), Ok(42), "ARM64 ELF case {case}, count {count}, optimized {optimized}");
                let exe = dir.0.join("native");
                fs::write(&exe, native::executable(&m).unwrap()).unwrap();
                fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
                assert_eq!(Command::new(&exe).status().unwrap().code(), Some(42), "case {case}, count {count}, optimized {optimized}");
                // Optional additional verification using the existing ptrace
                // harness, on Linux hosts that allow tracing child processes.
                if std::env::var("BLITZ_TRACE_LOOP_OWNERSHIP").is_ok_and(|selection|
                    selection == "all" || selection.split(',').any(|part| part.parse::<usize>() == Ok(case))) {
                    let tracer = Path::new(env!("CARGO_MANIFEST_DIR")).join("verification_logs/loop_ownership/native_syscall_trace.py");
                    let output = Command::new("python3").arg(tracer).arg(&exe).output().unwrap();
                    assert!(output.status.success(), "trace case {case}, count {count}, optimized {optimized}: {}", String::from_utf8_lossy(&output.stderr));
                    let expected = match case {
                        0 | 1 | 2 | 6 => count + 2,
                        3 | 5 => count + 1,
                        4 | 8 => 3 * count + 2,
                        7 => 1,
                        _ => unreachable!(),
                    };
                    let trace = String::from_utf8(output.stdout).unwrap();
                    assert!(trace.contains(&format!("PASS allocations={expected} frees={expected} remaining=0 exit=42")), "{trace}");
                    println!("case={case} count={count} optimized={optimized} {trace}");
                }
            }
        }
    }
}

#[test]
fn loop_carried_consumption_requires_definite_initialization() {
    let dir = Scratch::new("owner-backedges-negative");
    for body in [
        "let b=Box::new(19i32);let mut n=0;while n<limit{let v=*b;drop(b);n+=1;continue;}42",
        "let mut b=Box::new(19i32);let mut n=0;while n<limit{if n==0{b=Box::new(42i32);}else{}let v=*b;drop(b);n+=1;continue;}42",
        "let mut b=Box::new(19i32);let mut n=0;while n<limit{b=Box::new(42i32);drop(b);n+=1;continue;}*b",
        "let mut b=Box::new(19i32);let mut n=0;while n<limit{b=Box::new(42i32);let r=&*b;drop(b);let v=*r;n+=1;continue;}42",
        "let mut b=Box::new(19i32);drop(b);let mut n=0;while n<limit{b=Box::new(42i32);n+=1;continue;}*b",
        "let mut b=Box::new(19i32);let mut n=0;while n<limit{b=Box::new(42i32);while true{drop(b);break;}let v=*b;n+=1;continue;}42",
        "let mut a=Box::new(1);while true{if true{drop(a);}else{drop(a);}break;}*a",
    ] {
        let output = reference(&dir.0, body, 3);
        assert!(!output.status.success(), "rustc unexpectedly accepted {body}");
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(errors.contains("E0382") || errors.contains("E0505"), "unexpected rustc error: {errors}");
        let source = format!("fn run(limit:i32)->i32{{{body}}} fn main()->i32{{run(3)}}");
        assert!(ir::compile_source(&source).is_err(), "Blitz accepted {body}");
    }
}

#[test]
fn nested_owner_replay_does_not_freeze_outer_reference_discovery() {
    let dir = Scratch::new("nested-owner-replay");
    let body = "
        let a=1i32;let b=42i32;let mut r=&a;
        let mut i=0;
        while i<limit {
            let mut owner=Box::new(7i32);let mut j=0;
            while j<1 {owner=Box::new(9i32);drop(owner);j+=1;}
            r=&b;
            i+=1;
        }
        *r";
    for count in [0, 1, 3] {
        let result = reference(&dir.0, body, count);
        assert!(result.status.success(), "rustc: {}", String::from_utf8_lossy(&result.stderr));
        let expected = Command::new(dir.0.join("reference")).status().unwrap().code();
        assert_eq!(expected, Some(if count == 0 { 1 } else { 42 }));
        let source = format!("fn run(limit:i32)->i32{{{body}}} fn main()->i32{{run({count})}}");
        let module = ir::compile_source(&source).unwrap();
        for optimized in [false, true] {
            let mut m = module.clone();
            if optimized { optimizer::optimize(&mut m); }
            let exe = dir.0.join(format!("native-{count}-{optimized}"));
            fs::write(&exe, native::executable(&m).unwrap()).unwrap();
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&exe).status().unwrap().code(), expected);
        }
    }
}
