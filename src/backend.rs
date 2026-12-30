//! Explicit backend selection for the transitional rustc adapter.
use std::{ffi::{OsStr, OsString}, io, process::Command};

pub fn command(compiler: &OsStr) -> io::Result<Command> {
    let mut cmd = Command::new(compiler);
    match std::env::var("BLITZ_BACKEND").as_deref() {
        Err(std::env::VarError::NotPresent) | Ok("llvm" | "auto") => {},
        Ok("cranelift") => { cmd.arg("-Zcodegen-backend=cranelift"); },
        _ => return Err(io::Error::other("BLITZ_BACKEND must be auto, llvm or cranelift")),
    }
    Ok(cmd)
}

/// Compile a real object, rather than merely checking whether a flag parses.
pub fn probe(compiler: &OsStr) -> io::Result<()> {
    let dir = std::env::temp_dir().join(format!("blitz-probe-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
    std::fs::create_dir(&dir)?;
    let result = (|| {
        let source = dir.join("probe.rs");
        let object = dir.join("probe.o");
        std::fs::write(&source, "pub fn probe(x: u64) -> u64 { x.wrapping_add(1) }")?;
        let status = command(compiler)?.arg(&source).args(["--crate-type=lib", "--emit=obj", "-o"]).arg(&object).status()?;
        if !status.success() || !object.is_file() { return Err(io::Error::other("selected backend unavailable or object generation failed")); }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(dir);
    result
}
pub fn compiler() -> OsString { std::env::var_os("BLITZ_RUSTC").unwrap_or_else(|| "rustc".into()) }

/// Cargo manages its own backend; automatic mode leaves that choice intact.
pub fn cargo_allowed() -> bool {
    matches!(std::env::var("BLITZ_BACKEND").as_deref(), Err(std::env::VarError::NotPresent) | Ok("auto"))
}

pub fn host_native() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") | ("windows", "x86_64") => Some("x86-64"),
        ("linux", "aarch64") => Some("ARM64"),
        _ => None,
    }
}

pub fn report() -> io::Result<()> {
    command(&compiler())?;
    println!("Host: {} / {}", std::env::consts::OS, std::env::consts::ARCH);
    let requested = std::env::var("BLITZ_BACKEND").unwrap_or_else(|_| "auto".into());
    println!("Requested backend: {requested}");
    println!("Standalone compatibility backend: {}", if requested == "cranelift" { "Cranelift (explicit; availability not verified)" } else { "rustc default (normally LLVM)" });
    println!("Cargo: {}", if cargo_allowed() { "project-managed backend" } else { "explicit backend override unsupported" });
    println!("Independent host backend: {}", host_native().unwrap_or("unsupported"));
    println!("Independent compilation is opt-in; use native-host. Run doctor to verify compatibility tools.");
    Ok(())
}
