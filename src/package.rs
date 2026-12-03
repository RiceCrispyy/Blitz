//! Minimal host-native distribution packaging. No dependency bundling yet.
use std::{ffi::OsString, fs, io, path::{Path, PathBuf}, process::Command};
use crate::{CompilerBackend,RustcBackend};
fn err(s:&str)->io::Error {io::Error::other(s)}
// Read a JSON string (including escaped Windows paths and Unicode surrogate pairs).
fn string(s:&str,i:&mut usize)->Option<String>{
    let b=s.as_bytes(); if b.get(*i)!=Some(&b'"'){return None} *i+=1; let mut out=String::new();
    loop {let c=s.get(*i..)?.chars().next()?; *i+=c.len_utf8(); match c {'"'=>return Some(out),'\\'=>{let c=*b.get(*i)?;*i+=1;match c {b'"'=>out.push('"'),b'\\'=>out.push('\\'),b'/'=>out.push('/'),b'n'=>out.push('\n'),b'r'=>out.push('\r'),b't'=>out.push('\t'),b'b'=>out.push('\x08'),b'f'=>out.push('\x0c'),b'u'=>{let mut n=u32::from_str_radix(s.get(*i..*i+4)?,16).ok()?;*i+=4;if (0xd800..=0xdbff).contains(&n){if s.get(*i..*i+2)?!="\\u"{return None}*i+=2;let low=u32::from_str_radix(s.get(*i..*i+4)?,16).ok()?;*i+=4;if !(0xdc00..=0xdfff).contains(&low){return None}n=0x10000+((n-0xd800)<<10)+(low-0xdc00);}out.push(char::from_u32(n)?);},_=>return None}},_=>out.push(c)}}
}
fn field(s:&str,key:&str)->Option<String>{let b=s.as_bytes();let mut i=0;let mut depth=0;while i<b.len(){match b[i]{b'{'|b'['=>{depth+=1;i+=1},b'}'|b']'=>{depth-=1;i+=1},b'"'=>{let v=string(s,&mut i)?;while b.get(i).is_some_and(u8::is_ascii_whitespace){i+=1}if depth==1 && v==key && b.get(i)==Some(&b':'){i+=1;while b.get(i).is_some_and(u8::is_ascii_whitespace){i+=1}return string(s,&mut i)}},_=>i+=1}}None}
struct Scratch(PathBuf);impl Drop for Scratch{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
// Explicit resources only: reject symlinks, special files and destination traversal.
fn copy_resource(src:&Path,dst:&Path)->io::Result<()> {
    let meta=fs::symlink_metadata(src)?;
    if meta.is_dir(){fs::create_dir_all(dst)?;for entry in fs::read_dir(src)?{let entry=entry?;copy_resource(&entry.path(),&dst.join(entry.file_name()))?;}Ok(())}
    else if meta.is_file(){let mut out=fs::OpenOptions::new().write(true).create_new(true).open(dst)?;io::copy(&mut fs::File::open(src)?,&mut out)?;fs::set_permissions(dst,meta.permissions())}
    else {Err(err("resource must be a regular file or directory (no symlinks)"))}
}
fn resource_spec(arg:&OsString)->io::Result<(PathBuf,PathBuf)> {
    let s=arg.to_str().ok_or_else(||err("resource specification must be UTF-8"))?;
    let (src,dst)=s.rsplit_once(':').ok_or_else(||err("resource syntax: SOURCE:DESTINATION_DIRECTORY"))?;
    let dest=PathBuf::from(dst);
    if src.is_empty()||dst.is_empty()||dest.components().any(|c|!matches!(c,std::path::Component::Normal(_)|std::path::Component::CurDir)){return Err(err("resource destination must be a relative directory without parent traversal"))}
    Ok((PathBuf::from(src),dest))
}
pub fn run(args:&[OsString])->io::Result<()> {
    let mut strip=false;let mut mode=None;let mut source=None;let mut flags=Vec::new();
    let mut custom_name=None;let mut dist=PathBuf::from("dist");let mut dist_seen=false;
    let mut resources=Vec::new();let mut iter=args.iter();
    while let Some(a)=iter.next() {if a=="--strip" {if strip{return Err(err("duplicate --strip"))}strip=true;}else if a=="--icon"||a=="--noconsole" {return Err(err("--icon and --noconsole are not supported yet"))}else if a=="--name" {let n=iter.next().ok_or_else(||err("missing application name"))?;let n=n.to_str().ok_or_else(||err("application name must be UTF-8"))?;if n.is_empty()||!n.chars().all(|c|c.is_ascii_alphanumeric()||c=='-'||c=='_')||matches!(n.to_ascii_uppercase().as_str(),"CON"|"PRN"|"AUX"|"NUL"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"|"LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9"){return Err(err("application name must be a portable name using letters, digits, hyphens or underscores"))}if custom_name.replace(n.to_owned()).is_some(){return Err(err("duplicate --name"))}}else if a=="--distpath" {if dist_seen{return Err(err("duplicate --distpath"))}dist_seen=true;dist=PathBuf::from(iter.next().ok_or_else(||err("missing distribution path"))?);if dist.as_os_str().is_empty(){return Err(err("empty distribution path"))}}else if a=="--add-data"||a=="--add-binary"{resources.push(resource_spec(iter.next().ok_or_else(||err("missing resource specification"))?)?);}else if a=="--onefile"||a=="--onedir"{if mode.replace(a=="--onedir").is_some(){return Err(err("choose exactly one packaging mode"))}}else if source.is_none()&&flags.is_empty()&&Path::new(a).extension().is_some_and(|x|x=="rs"){source=Some(a.clone())}else{flags.push(a.clone())}}
    let onedir=mode.ok_or_else(||err("missing packaging mode"))?;
    if !onedir&&!resources.is_empty(){return Err(err("resources currently require --onedir"))}
    let scratch_path=std::env::temp_dir().join(format!("blitz-package-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));fs::create_dir(&scratch_path)?;let scratch=Scratch(scratch_path);
    let binary=if let Some(source)=source {if !flags.is_empty(){return Err(err("standalone packaging accepts only FILE.rs and packaging mode"))}let mut name=Path::new(&source).file_stem().ok_or_else(||err("missing source name"))?.to_owned();name.push(std::env::consts::EXE_SUFFIX);let out=scratch.0.join(&name);eprintln!("blitz: building with rustc compatibility backend");let mut compile_flags=vec![source,"-O".into(),"-o".into(),out.clone().into_os_string()];if strip{compile_flags.extend(["-C".into(),"strip=symbols".into()]);}if !RustcBackend.compile(&compile_flags)?.success(){return Err(err("release compilation failed"))}out} else {
        if !crate::backend::cargo_allowed(){return Err(err("backend selection is not supported for Cargo packaging"))}
        if flags.iter().any(|a|a.to_string_lossy().starts_with("--message-format")||a=="--"||a=="--target"||a.to_string_lossy().starts_with("--target=")||a=="--example"||a=="--examples"||a=="--all-targets"||a=="--tests"||a=="--benches"){return Err(err("packaging supports host binary targets only; use --bin NAME to select one"))}
        eprintln!("blitz: building optimized release with Cargo");let mut command=Command::new(std::env::var_os("BLITZ_CARGO").unwrap_or_else(||"cargo".into()));if strip{command.env("CARGO_PROFILE_RELEASE_STRIP","symbols");}let output=command.args(["build","--release","--message-format=json-render-diagnostics"]).args(flags).output()?;use std::io::Write;io::stderr().write_all(&output.stderr)?;if !output.status.success(){return Err(err("Cargo release failed"))}
        let mut bins=Vec::new();for line in String::from_utf8_lossy(&output.stdout).lines(){if field(line,"reason").as_deref()==Some("compiler-artifact"){if let Some(p)=field(line,"executable"){let p=PathBuf::from(p);if !bins.contains(&p){bins.push(p)}}}}if bins.len()!=1{return Err(err("expected exactly one executable; select a binary with --bin NAME"))}bins.remove(0)
    };
    let stem=custom_name.map(OsString::from).unwrap_or(binary.file_stem().ok_or_else(||err("missing executable stem"))?.to_owned());
    let mut name=stem.clone();name.push(std::env::consts::EXE_SUFFIX);
    fs::create_dir_all(&dist)?;
    if fs::symlink_metadata(&dist)?.file_type().is_symlink(){return Err(err("dist must not be a symlink"))}
    let dest=if onedir {
        let dir=dist.join(&stem);
        // Stage all files before publishing. Refuse sources containing the staging directory.
        let stage=dist.join(format!(".blitz-stage-{}",std::process::id()));fs::create_dir(&stage)?;let stage=Scratch(stage);
        copy_resource(&binary,&stage.0.join(&name))?;
        for (src,relative) in resources {
            let canonical=fs::canonicalize(&src)?;
            if fs::canonicalize(&stage.0)?.starts_with(&canonical){return Err(err("resource contains distribution staging directory"))}
            let target=stage.0.join(relative);fs::create_dir_all(&target)?;
            copy_resource(&src,&target.join(src.file_name().ok_or_else(||err("resource needs a filename"))?))?;
        }
        fs::create_dir(&dir)?;
        let result=(||{for entry in fs::read_dir(&stage.0)?{let entry=entry?;fs::rename(entry.path(),dir.join(entry.file_name()))?;}Ok::<(),io::Error>(())})();
        if result.is_err(){let _=fs::remove_dir_all(&dir);}result?;dir.join(&name)
    }else{let dest=dist.join(&name);copy_resource(&binary,&dest)?;dest};
    eprintln!("blitz: packaged {} (automatic system library collection not supported)",dest.display());Ok(())
}
