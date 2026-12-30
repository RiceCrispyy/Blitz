//! Native Windows x86-64 PE32+ executable tests — zero rustc, zero linker!
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use blitz::{ir, native, optimizer};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_exe(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "blitz-win-pe-{}-{}-{label}.exe",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

fn run_pe(source: &str, expected: i32) {
    let module = ir::compile_source(source).unwrap_or_else(|e| panic!("compile failed for {source}: {e}"));
    for optimized in [false, true] {
        let mut m = module.clone();
        if optimized {
            optimizer::optimize(&mut m);
        }
        let bytes = native::pe_executable(&m).unwrap_or_else(|e| panic!("PE emit failed: {e}"));
        assert_eq!(&bytes[0..2], b"MZ");
        assert_eq!(&bytes[0x40..0x44], b"PE\0\0");
        let exe = temp_exe(if optimized { "opt" } else { "dbg" });
        fs::write(&exe, bytes).unwrap();
        let status = Command::new(&exe).status().unwrap();
        let _ = fs::remove_file(&exe);
        assert_eq!(
            status.code(),
            Some(expected),
            "PE exit mismatch (optimized={optimized}) for {source}"
        );
    }
}

#[test]
fn windows_pe64_arithmetic_calls_and_loops() {
    run_pe("fn twice(x:i32)->i32{x*2} fn main()->i32{twice(19)+4}", 42);
    run_pe("fn sum(n:i32)->i32{let mut s=0;let mut i=1;while i<=n{s+=i;i+=1;}s} fn main()->i32{sum(10)}", 55);
    run_pe("fn f(a:i32,b:i32,c:i32,d:i32,e:i32,f:i32,g:i32,h:i32)->i32{a+b+c+d+e+f+g+h} fn main()->i32{f(1,2,3,4,5,6,7,8)}", 36);
    run_pe("fn fact(n:i32)->i32{if n<=1{1}else{n*fact(n-1)}} fn main()->i32{fact(5)}", 120);
}

#[test]
fn windows_pe64_wide_floats_and_aggregates() {
    run_pe("fn main()->i32{let a:i64=100_000_000_000i64; let b:i64=99_999_999_958i64; (a-b) as i32}", 42);
    run_pe("fn main()->i32{let x:f64=21.5; let y:f64=20.5; (x+y) as i32}", 42);
    run_pe("fn main()->i32{let a:i128=1_000_000_000_000_000_000_000i128; let b:i128=a-42i128; (a-b) as i32}", 42);
    run_pe("struct Pair{a:i32,b:i32} fn main()->i32{let mut p=Pair{a:19,b:23}; let mut xs=[1,2,3,4]; xs[0]=10; p.a+p.b+xs[0]-10}", 42);
}

#[test]
fn windows_pe64_statics_references_and_heap_box() {
    run_pe("static BASE:i32=30; fn get()->&'static i32{&BASE} fn main()->i32{*get()+12}", 42);
    run_pe("fn add_to(r:&mut i32, delta:i32){*r+=delta;} fn main()->i32{let mut x=19; add_to(&mut x, 23); x}", 42);
    run_pe("fn main()->i32{let mut b=Box::new(19i32); *b+=23; let out=*b; drop(b); out}", 42);
    run_pe(
        "#[repr(C)] struct Inner{small:u16,large:u32} #[repr(C)] struct Outer{tag:u8,inner:Inner} fn main()->i32{let mut o=Box::new(Outer{tag:2u8,inner:Inner{small:15u16,large:25u32}}); o.inner.small+=5u16; (o.tag as i32)+(o.inner.small as i32)+(o.inner.large as i32)-5}",
        42,
    );
    run_pe(
        "fn run(limit:i32)->i32{let mut b=Box::new(19i32);let mut n=0;let mut sum=0;while n<limit{b=Box::new(14i32);sum+=*b;drop(b);n+=1;}b=Box::new(0i32);sum+*b} fn main()->i32{run(3)}",
        42,
    );
}

#[test]
fn windows_cli_native_without_rustc() {
    let dir = std::env::temp_dir().join(format!("blitz-win-cli-native-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("calc.rs");
    let exe = dir.join("calc.exe");
    fs::write(&src, "fn main()->i32{let b=Box::new(42i32); *b}").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .args(["native"])
        .arg(&src)
        .args(["-o"])
        .arg(&exe)
        .env("RUSTC", "C:\\does\\not\\exist\\rustc.exe")
        .output()
        .unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let run = Command::new(&exe).status().unwrap();
    assert_eq!(run.code(), Some(42));
    let _ = fs::remove_dir_all(&dir);
}
