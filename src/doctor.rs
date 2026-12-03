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
    println!("[INFO] Independent native backend: experimental Linux x86-64 and ARM64 targets");
    println!("[INFO] ARM64 virtual CPU: included (not exercised by doctor)");
    if !rust_ok { println!("Fix: install Rust or set BLITZ_RUSTC to the compiler executable."); }
    if !cargo_ok { println!("Fix: install Cargo or set BLITZ_CARGO to the Cargo executable."); }
    if rust_ok && !backend_ok { println!("Fix: check BLITZ_BACKEND and compiler configuration; try the default LLVM backend."); }
    let ready = rust_ok && cargo_ok && backend_ok;
    println!("{}", if ready { "Compatibility toolchain checks passed." } else { "Compatibility toolchain needs attention." });
    ready
}
