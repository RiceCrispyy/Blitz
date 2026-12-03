//! Explicit-input artifact cache. Only use for builds whose external inputs are fixed.
use std::{env, fs, io::{self, Write}, path::{Path, PathBuf}, process::{Command, Stdio}, ffi::OsString};
use crate::{CompilerBackend, RustcBackend};
pub(crate) fn digest(bytes: &[u8]) -> io::Result<String> {
    let mut child = Command::new("sha256sum").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    child.stdin.take().unwrap().write_all(bytes)?;
    let out = child.wait_with_output()?;
    if !out.status.success() { return Err(io::Error::other("sha256sum failed")); }
    Ok(String::from_utf8_lossy(&out.stdout).split_whitespace().next().ok_or_else(|| io::Error::other("missing digest"))?.to_owned())
}
pub(crate) fn field(buf: &mut Vec<u8>, value: &[u8]) { buf.extend_from_slice(&(value.len() as u64).to_le_bytes()); buf.extend_from_slice(value); }
pub(crate) fn tree(path: &Path, buf: &mut Vec<u8>) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() { return Err(io::Error::other("symlink in declared inputs")); }
    field(buf, path.as_os_str().as_encoded_bytes());
    if meta.is_dir() {
        field(buf,b"dir");
        let mut entries = fs::read_dir(path)?.collect::<Result<Vec<_>,_>>()?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries { tree(&entry.path(),buf)?; }
    } else if meta.is_file() { field(buf,b"file"); field(buf,digest(&fs::read(path)?)?.as_bytes()); }
    else { return Err(io::Error::other("unsupported input type")); }
    Ok(())
}
/// Syntax: cached SOURCE -o OUTPUT [--input PATH]... . External toolchain and
/// undeclared inputs must remain fixed; caller explicitly opts into this contract.
pub fn run(args: &[OsString]) -> io::Result<u8> {
    run_inner(args, false)
}

/// Automatic runs use a stable logical output identity, not the temporary executable path.
pub(crate) fn run_temporary(args: &[OsString]) -> io::Result<u8> { run_inner(args, true) }

fn run_inner(args: &[OsString], temporary: bool) -> io::Result<u8> {
    if args.len()<3 || args[1]!="-o" { return Err(io::Error::other("usage: blitz cached SOURCE -o OUTPUT [--input PATH]...")); }
    let source=PathBuf::from(&args[0]);
    let output=PathBuf::from(&args[2]);
    let mut inputs=vec![source.clone()];
    for pair in args[3..].chunks(2) {
        if pair.len()!=2 || pair[0]!="--input" { return Err(io::Error::other("only --input PATH is supported")); }
        inputs.push(PathBuf::from(&pair[1]));
    }
    inputs.sort(); inputs.dedup();
    let root=env::var_os("BLITZ_CACHE_DIR").map(PathBuf::from).unwrap_or(env::current_dir()?.join(".blitz-cache"));
    fs::create_dir_all(&root)?;
    let root=fs::canonicalize(root)?;
    let out_abs=fs::canonicalize(output.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")))?.join(output.file_name().ok_or_else(||io::Error::other("invalid output"))?);
    if inputs.iter().any(|p| fs::canonicalize(p).map(|p| root.starts_with(&p) || out_abs.starts_with(&p)).unwrap_or(true)) { return Err(io::Error::other("cache and output must be outside declared inputs")); }
    let compiler=env::var_os("BLITZ_RUSTC").unwrap_or_else(||"rustc".into());
    let version=crate::backend::command(&compiler)?.arg("-vV").output()?;
    if !version.status.success() { return Err(io::Error::other("compiler version query failed")); }
    let fingerprint=|discovered: &[PathBuf]| -> io::Result<String> {
        let mut buf=Vec::new();
        field(&mut buf,b"blitz-cache-v2"); field(&mut buf,&version.stdout);
        field(&mut buf,compiler.as_encoded_bytes()); field(&mut buf,source.as_os_str().as_encoded_bytes());
        field(&mut buf,env::current_dir()?.as_os_str().as_encoded_bytes());
        if temporary { field(&mut buf,b"blitz-temporary-run-v1"); } else { field(&mut buf,out_abs.as_os_str().as_encoded_bytes()); }
        let mut vars:Vec<_>=env::vars_os().collect(); vars.sort();
        for (k,v) in vars { field(&mut buf,k.as_encoded_bytes()); field(&mut buf,v.as_encoded_bytes()); }
        for path in &inputs { tree(path,&mut buf)?; }
        for path in discovered { tree(path,&mut buf)?; field(&mut buf,fs::canonicalize(path)?.as_os_str().as_encoded_bytes()); }
        digest(&buf)
    };
    let discovered=crate::discovery::discover(&compiler,&args[0],&root)?;
    let key=fingerprint(&discovered)?;
    let entry=root.join(&key);
    let artifact=entry.join("program");
    if let (Ok(bytes),Ok(expected))=(fs::read(&artifact),fs::read_to_string(entry.join("sha256"))) {
        if digest(&bytes)?==expected { fs::copy(&artifact,&output)?; eprintln!("blitz: cache hit"); return Ok(0); }
    }
    eprintln!("blitz: cache miss");
    let status=RustcBackend.compile(&[args[0].clone(),"-o".into(),args[2].clone()])?;
    if !status.success() { return Ok(status.code().and_then(|c|u8::try_from(c).ok()).unwrap_or(1)); }
    if fingerprint(&crate::discovery::discover(&compiler,&args[0],&root)?)? != key { eprintln!("blitz: inputs changed; not caching"); return Ok(0); }
    let temp=root.join(format!(".tmp-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
    fs::create_dir(&temp)?;
    let result=(|| -> io::Result<()> { fs::copy(&output,temp.join("program"))?; fs::write(temp.join("sha256"),digest(&fs::read(&output)?)?)?; if !entry.exists() { match fs::rename(&temp,&entry) { Ok(())=>{}, Err(_) if entry.exists()=>{}, Err(e)=>return Err(e) } } Ok(()) })();
    let _=fs::remove_dir_all(&temp); result?;
    Ok(0)
}
