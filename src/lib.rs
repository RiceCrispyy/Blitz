mod module_constants;
mod float_constants;
mod wide_runtime;
mod wide_constants;
use std::{ffi::OsString, io, process::{Command, ExitStatus}};

/// Transitional compiler boundary. Arguments retain their native OS encoding.
pub trait CompilerBackend {
    fn compile(&self, args: &[OsString]) -> io::Result<ExitStatus>;
}

pub struct RustcBackend;
impl CompilerBackend for RustcBackend {
    fn compile(&self, args: &[OsString]) -> io::Result<ExitStatus> {
        backend::command(&backend::compiler())?
            .args(args).status()
    }
}

/// Cargo owns dependency freshness and rustc owns incremental query reuse for now.
pub fn cargo_command(action: &str, args: &[OsString]) -> io::Result<ExitStatus> {
    Command::new(std::env::var_os("BLITZ_CARGO").unwrap_or_else(|| "cargo".into()))
        .arg(action).args(args).status()
}

pub mod cache;

pub mod discovery;
pub mod graph;

pub mod backend;

pub mod macros;
pub mod frontend;
pub mod mono;
pub mod desugar;

pub mod ir;

pub mod native;
pub mod pe;
pub mod coff;
pub mod macho;
pub mod wasm;
pub mod optimizer;

pub mod arm64;

pub mod arm_codegen;

pub mod friendly;
pub mod package;
pub mod registry;
pub mod project;
pub mod devtools;

pub mod doctor;
