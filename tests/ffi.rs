//! End-to-end C ABI and FFI interop tests for Blitz:
//! - `extern "C" { fn ...; }` declarations + mandatory `unsafe` enforcement
//! - `#[no_mangle] pub extern "C" fn ...` exports
//! - ELF64 `SHN_UNDEF` relocations linked bidirectionally with `gcc` on Linux x86-64
//! - Zero-linker Windows x86-64 PE64 dynamic DLL IAT FFI (`#[link(name = "KERNEL32.dll")]`)

use blitz::{ir, native, optimizer};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_path(label: &str, ext: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "blitz-ffi-{}-{}-{label}{ext}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

#[test]
fn ffi_safety_and_elf_undef_relocations() {
    // Calling extern "C" without unsafe must fail.
    let missing_unsafe = ir::compile_source(
        r#"
        extern "C" {
            fn ext_add(a: i32, b: i32) -> i32;
        }
        fn main() -> i32 {
            ext_add(1, 2)
        }
        "#,
    );
    assert!(missing_unsafe.is_err(), "calling extern C outside unsafe must fail");

    // Unsupported ABI and misplaced attributes must fail.
    assert!(ir::compile_source(r#"extern "stdcall" { fn f(); } fn main() -> i32 { 0 }"#).is_err());
    assert!(ir::compile_source(r#"#[link(name = "foo")] fn main() -> i32 { 0 }"#).is_err());
    assert!(ir::compile_source(r#"#[no_mangle] struct S { x: i32 } fn main() -> i32 { 0 }"#).is_err());

    // Valid extern "C" object emission includes both exported and SHN_UNDEF symbols.
    let m = ir::compile_source(
        r#"
        extern "C" {
            fn c_helper(a: i32, b: i32) -> i32;
        }
        #[no_mangle]
        pub extern "C" fn blitz_entry(x: i32) -> i32 {
            unsafe { c_helper(x, 10) }
        }
        "#,
    )
    .expect("valid FFI module should compile to IR");
    let obj = native::object(&m).expect("ELF64 object with declared externs should emit");
    assert_eq!(&obj[..4], b"\x7fELF");
    assert!(obj.windows(8).any(|w| w == b"c_helper"));
    assert!(obj.windows(11).any(|w| w == b"blitz_entry"));
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
#[test]
fn windows_pe64_zero_linker_win32_dll_ffi() {
    let source = r#"
        #[link(name = "KERNEL32.dll")]
        extern "C" {
            fn GetCurrentProcessId() -> u32;
            fn MulDiv(n_number: i32, n_numerator: i32, n_denominator: i32) -> i32;
        }

        fn main() -> i32 {
            let pid = unsafe { GetCurrentProcessId() };
            let scaled = unsafe { MulDiv(21, 6, 3) };
            let pid_ok = if pid > 0u32 { 1 } else { 0 };
            println!("scaled={} pid_ok={}", scaled, pid_ok);
            scaled + pid_ok
        }
    "#;
    let module = ir::compile_source(source).expect("compile Win32 FFI source");
    for optimized in [false, true] {
        let mut m = module.clone();
        if optimized {
            optimizer::optimize(&mut m);
        }
        let bytes = native::pe_executable(&m).expect("emit PE64 with dynamic KERNEL32 FFI");
        let exe = temp_path(if optimized { "winffi_opt" } else { "winffi_dbg" }, ".exe");
        fs::write(&exe, bytes).unwrap();
        let out = Command::new(&exe).output().expect("execute PE64 FFI binary");
        let _ = fs::remove_file(&exe);
        assert_eq!(out.status.code(), Some(43), "exit code mismatch (opt={optimized})");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "scaled=42 pid_ok=1\n",
            "stdout mismatch (opt={optimized})"
        );
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn linux_elf64_bidirectional_c_ffi_with_gcc() {
    let blitz_src = r#"
        extern "C" {
            fn c_combine(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32, g: i32) -> i32;
        }

        #[no_mangle]
        pub extern "C" fn blitz_compute(x: i32, y: i32) -> i32 {
            let sum = unsafe { c_combine(x, y, 3, 4, 5, 6, 7) };
            sum * 2
        }
    "#;
    let c_src = r#"
        #include <stdio.h>
        #include <stdint.h>

        extern int32_t blitz_compute(int32_t x, int32_t y);

        int32_t c_combine(int32_t a, int32_t b, int32_t c, int32_t d, int32_t e, int32_t f, int32_t g) {
            return a + b + c + d + e + f + g;
        }

        int main(void) {
            int32_t res = blitz_compute(10, 20);
            printf("res=%d\n", res);
            return res;
        }
    "#;

    let module = ir::compile_source(blitz_src).expect("compile Blitz FFI module");
    for optimized in [false, true] {
        let mut m = module.clone();
        if optimized {
            optimizer::optimize(&mut m);
        }
        let obj_bytes = native::object(&m).expect("emit Blitz ELF64 object");
        let obj_path = temp_path(if optimized { "ffi_opt" } else { "ffi_dbg" }, ".o");
        let c_path = temp_path(if optimized { "ffi_opt" } else { "ffi_dbg" }, ".c");
        let bin_path = temp_path(if optimized { "ffi_opt" } else { "ffi_dbg" }, "");
        fs::write(&obj_path, obj_bytes).unwrap();
        fs::write(&c_path, c_src).unwrap();

        let status = Command::new("gcc")
            .args([c_path.to_str().unwrap(), obj_path.to_str().unwrap(), "-o", bin_path.to_str().unwrap()])
            .output()
            .expect("invoke gcc to link Blitz .o with C");
        assert!(
            status.status.success(),
            "gcc link failed:\n{}",
            String::from_utf8_lossy(&status.stderr)
        );

        let out = Command::new(&bin_path).output().expect("run linked C+Blitz binary");
        let _ = fs::remove_file(&obj_path);
        let _ = fs::remove_file(&c_path);
        let _ = fs::remove_file(&bin_path);

        // (10 + 20 + 3 + 4 + 5 + 6 + 7) * 2 = 55 * 2 = 110
        assert_eq!(out.status.code(), Some(110), "exit code mismatch (opt={optimized})");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "res=110\n",
            "stdout mismatch (opt={optimized})"
        );
    }
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
#[test]
fn windows_pe64_multi_dll_float_ffi() {
    let source = r#"
        #[link(name = "ucrtbase.dll")]
        extern "C" {
            fn sqrt(x: f64) -> f64;
            fn pow(base: f64, exp: f64) -> f64;
            fn fabs(x: f64) -> f64;
        }

        fn main() -> i32 {
            let a = unsafe { sqrt(144.0) };
            let b = unsafe { pow(2.0, 5.0) };
            let c = unsafe { fabs(-6.0) };
            let total = (a + b + c) as i32;
            println!("total={}", total);
            total
        }
    "#;
    let module = ir::compile_source(source).expect("compile Win64 float FFI");
    for optimized in [false, true] {
        let mut m = module.clone();
        if optimized {
            optimizer::optimize(&mut m);
        }
        let bytes = native::pe_executable(&m).expect("emit multi-DLL PE64");
        let exe = temp_path(if optimized { "winflt_opt" } else { "winflt_dbg" }, ".exe");
        fs::write(&exe, bytes).unwrap();
        let out = Command::new(&exe).output().expect("run multi-DLL PE64");
        let _ = fs::remove_file(&exe);
        // 12 + 32 + 6 = 50
        assert_eq!(out.status.code(), Some(50), "exit code mismatch (opt={optimized})");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "total=50\n",
            "stdout mismatch (opt={optimized})"
        );
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn linux_elf64_bidirectional_float_ffi_with_gcc() {
    let blitz_src = r#"
        extern "C" {
            fn c_weighted(k: i32, a: f64, b: f32, c: f64) -> f64;
        }

        #[no_mangle]
        pub extern "C" fn blitz_fma(a: f64, b: f64, c: f64) -> f64 {
            let w = unsafe { c_weighted(2, a, 1.5f32, b) };
            w + c
        }
    "#;
    let c_src = r#"
        #include <stdio.h>
        #include <stdint.h>

        extern double blitz_fma(double a, double b, double c);

        double c_weighted(int32_t k, double a, float b, double c) {
            return (double)k * a + (double)b * c;
        }

        int main(void) {
            // c_weighted(2, 10.0, 1.5f, 4.0) = 20.0 + 6.0 = 26.0; + 16.0 = 42.0
            double r = blitz_fma(10.0, 4.0, 16.0);
            int code = (int)r;
            printf("r=%d\n", code);
            return code;
        }
    "#;

    let module = ir::compile_source(blitz_src).expect("compile Blitz float FFI");
    for optimized in [false, true] {
        let mut m = module.clone();
        if optimized {
            optimizer::optimize(&mut m);
        }
        let obj_bytes = native::object(&m).expect("emit ELF64 float FFI object");
        let obj_path = temp_path(if optimized { "fflt_opt" } else { "fflt_dbg" }, ".o");
        let c_path = temp_path(if optimized { "fflt_opt" } else { "fflt_dbg" }, ".c");
        let bin_path = temp_path(if optimized { "fflt_opt" } else { "fflt_dbg" }, "");
        fs::write(&obj_path, obj_bytes).unwrap();
        fs::write(&c_path, c_src).unwrap();

        let status = Command::new("gcc")
            .args([c_path.to_str().unwrap(), obj_path.to_str().unwrap(), "-o", bin_path.to_str().unwrap()])
            .output()
            .expect("gcc link float FFI");
        assert!(status.status.success(), "gcc link failed:\n{}", String::from_utf8_lossy(&status.stderr));

        let out = Command::new(&bin_path).output().expect("run float FFI binary");
        let _ = fs::remove_file(&obj_path);
        let _ = fs::remove_file(&c_path);
        let _ = fs::remove_file(&bin_path);

        assert_eq!(out.status.code(), Some(42), "exit code mismatch (opt={optimized})");
        assert_eq!(String::from_utf8_lossy(&out.stdout), "r=42\n", "stdout mismatch (opt={optimized})");
    }
}

