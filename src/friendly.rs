//! Simple single-file execution using the compatibility toolchain.
use std::{ffi::{OsStr, OsString}, fs, io, path::PathBuf, process::{Command, ExitStatus}};
use crate::{CompilerBackend, RustcBackend};
struct Scratch(PathBuf);
impl Drop for Scratch { fn drop(&mut self) { let _=fs::remove_dir_all(&self.0); } }
pub fn run_file(source: &OsStr, args: &[OsString]) -> io::Result<u8> {
    let root=std::env::temp_dir();
    let scratch=(0..100).find_map(|i| {
        let path=root.join(format!("blitz-run-{}-{i}",std::process::id()));
        match fs::create_dir(&path) { Ok(())=>Some(Ok(Scratch(path))), Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>None, Err(e)=>Some(Err(e)) }
    }).ok_or_else(||io::Error::other("could not allocate temporary build directory"))??;
    let output=scratch.0.join(format!("program{}",std::env::consts::EXE_SUFFIX));
    let flags=[source.to_owned(),"-o".into(),output.clone().into_os_string()];
    let code=|status: ExitStatus| status.code().and_then(|c|u8::try_from(c).ok()).unwrap_or(1);
    if std::env::var_os("BLITZ_NO_CACHE").is_none() {
        match crate::cache::run_temporary(&flags) {
            Ok(0)=>{},
            Ok(n)=>return Ok(n),
            Err(e)=>{
                eprintln!("blitz: cache unavailable; compiling normally: {e}");
                let status=RustcBackend.compile(&flags)?;
                if !status.success() { return Ok(code(status)); }
            }
        }
    } else {
        eprintln!("blitz: cache disabled; compiling normally");
        let status=RustcBackend.compile(&flags)?;
        if !status.success() { return Ok(code(status)); }
    }
    Ok(code(Command::new(output).args(args).status()?))
}

/// Build a standalone source file without requiring a Cargo manifest.
pub fn build_file(source: &OsStr, args: &[OsString], release: bool) -> io::Result<ExitStatus> {
    let path=std::path::Path::new(source);
    let output=match args {
        [] => {
            let stem=path.file_stem().ok_or_else(||io::Error::other("source has no file name"))?;
            let dir=PathBuf::from("target").join(if release {"release"} else {"debug"});
            fs::create_dir_all(&dir)?;
            let mut name=stem.to_owned(); name.push(std::env::consts::EXE_SUFFIX); dir.join(name)
        },
        [flag,output] if flag=="-o" => PathBuf::from(output),
        _ => return Err(io::Error::other("usage: blitz build|release FILE.rs [-o OUTPUT]")),
    };
    if output==path || (output.exists() && fs::canonicalize(&output)?==fs::canonicalize(path)?) {
        return Err(io::Error::other("output would overwrite source file"));
    }
    let mut flags=vec![source.to_owned(),"-o".into(),output.clone().into_os_string()];
    if release { flags.push("-O".into()); } else { flags.push("-g".into()); }
    eprintln!("blitz: building with rustc compatibility backend");
    let status=RustcBackend.compile(&flags)?;
    if status.success() { eprintln!("blitz: built {}",output.display()); }
    Ok(status)
}
