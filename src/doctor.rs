//! Local toolchain diagnostics; no network access or installation changes.
use std::{ffi::OsStr, process::Command};

fn version(label: &str, executable: &OsStr) -> bool {
    match Command::new(executable).arg("--version").output() {
        Ok(out) if out.status.success() => {
            println!("[OK] {label}: {}", String::from_utf8_lossy(&out.stdout).trim());
            true
        }
        Ok(out) => { println!("[FAIL] {label}: {:?} exited with {}", executable, out.status); false }
        Err(e) => { println!("[FAIL] {label}: {:?}: {e}", executable); false }
    }
}

pub fn run() -> bool {
    println!("Blitz {} diagnostics", env!("CARGO_PKG_VERSION"));
    println!("Host: {} / {}", std::env::consts::OS, std::env::consts::ARCH);
    let compiler = crate::backend::compiler();
    let cargo = std::env::var_os("BLITZ_CARGO").unwrap_or_else(|| "cargo".into());
    let rust_ok = version("Rust compiler", &compiler);
    let cargo_ok = version("Cargo", &cargo);
    let backend_ok = if rust_ok {
        match crate::backend::probe(&compiler) {
            Ok(()) => { println!("[OK] Compatibility backend: object generation verified"); true }
            Err(e) => { println!("[FAIL] Compatibility backend: {e}"); false }
        }
    } else { println!("[SKIP] Compatibility backend: compiler unavailable"); false };
    let host_native_ok = match crate::backend::host_native() {
        Some(arch) => {
            let self_test = crate::ir::compile_source("fn main() -> i32 { 42 }").and_then(|mut m| {
                crate::optimizer::optimize(&mut m);
                if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
                    crate::native::pe_executable(&m)
                } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
                    crate::native::executable(&m)
                } else {
                    crate::arm_codegen::executable(&m)
                }
            });
            match self_test {
                Ok(bytes) => {
                    println!("[OK] Independent native backend: {arch} ({}, {} bytes self-test)", std::env::consts::OS, bytes.len());
                    true
                }
                Err(e) => {
                    println!("[FAIL] Independent native backend ({arch}): {e}");
                    false
                }
            }
        }
        None => {
            println!("[INFO] Independent native backend: experimental Linux/Windows x86-64 and Linux ARM64 targets");
            true
        }
    };
    let arm_ok = crate::ir::compile_source("fn main() -> i32 { 42 }")
        .and_then(|m| crate::arm_codegen::executable(&m))
        .and_then(|elf| crate::arm64::Cpu::default().run_elf(&elf, 10_000))
        == Ok(42);
    println!("[{}] ARM64 virtual CPU: {}", if arm_ok { "OK" } else { "FAIL" }, if arm_ok { "self-test verified" } else { "self-test failed" });
    let wasm_ok = crate::ir::compile_source("fn main() -> i32 { 42 }")
        .and_then(|m| crate::wasm::compile_module(&m))
        .and_then(|w| crate::wasm::exec_wasm(&w, "main", &[], 10_000))
        == Ok(Some(crate::wasm::WasmVal::I32(42)));
    println!("[{}] WebAssembly (wasm32): {}", if wasm_ok { "OK" } else { "FAIL" }, if wasm_ok { "self-test verified" } else { "self-test failed" });
    println!("[OK] Content-addressed cache: built-in pure-Rust SHA-256");
    if !rust_ok { println!("Fix: install Rust or set BLITZ_RUSTC to the compiler executable."); }
    if !cargo_ok { println!("Fix: install Cargo or set BLITZ_CARGO to the Cargo executable."); }
    if rust_ok && !backend_ok { println!("Fix: check BLITZ_BACKEND and compiler configuration; try the default LLVM backend."); }
    let ready = rust_ok && cargo_ok && backend_ok && host_native_ok && arm_ok && wasm_ok;
    println!("{}", if ready { "Compatibility toolchain checks passed." } else { "Compatibility toolchain needs attention." });
    ready
}
