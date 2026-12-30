//! Transitional dependency discovery through rustc's Make-style dep-info.
use std::{ffi::OsString, fs, io, path::{Path, PathBuf}};

fn invalid() -> io::Error { io::Error::other("unsupported rustc dep-info format; use uncached compilation") }

// rustc escapes spaces with a backslash. On Windows, backslashes are also
// path separators and drive letters carry a leading `X:\` colon. Reject other
// ambiguous Make syntax rather than guessing at a filename.
pub(crate) fn parse(text: &str) -> io::Result<Vec<PathBuf>> {
    let first = text.lines().next().ok_or_else(invalid)?;
    let (_, rhs) = first.split_once(": ").ok_or_else(invalid)?;
    let mut paths = Vec::new();
    let mut word = String::new();
    let mut chars = rhs.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if chars.peek() == Some(&' ') {
                    chars.next();
                    word.push(' ');
                } else if cfg!(windows) {
                    if chars.peek().is_none() { return Err(invalid()); }
                    word.push('\\');
                } else {
                    return Err(invalid());
                }
            }
            ' ' => { if !word.is_empty() { paths.push(PathBuf::from(std::mem::take(&mut word))); } }
            ':' if cfg!(windows)
                && ((word.len() == 1 && word.as_bytes()[0].is_ascii_alphabetic())
                    || (word.len() == 5 && word.starts_with(r"\\?\") && word.as_bytes()[4].is_ascii_alphabetic()))
                && matches!(chars.peek(), Some('\\' | '/')) =>
            {
                word.push(':');
            }
            '#' | '$' | ':' | '\t' | '\r' => return Err(invalid()),
            _ => word.push(c),
        }
    }
    if !word.is_empty() { paths.push(word.into()); }
    if paths.is_empty() { return Err(invalid()); }
    // Cross-check against rustc's dummy rules, including paths with spaces.
    let rules: Vec<_> = text.lines().skip(1).filter(|l| !l.is_empty() && !l.starts_with("# env-dep:")).collect();
    if rules.len() != paths.len() || paths.iter().any(|p| !rules.contains(&format!("{}:",p.to_string_lossy().replace(' ',"\\ ")).as_str())) { return Err(invalid()); }
    Ok(paths)
}

struct Scratch(PathBuf);
impl Drop for Scratch { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

pub fn discover(compiler: &OsString, source: &OsString, root: &Path) -> io::Result<Vec<PathBuf>> {
    let scratch = Scratch(root.join(format!(".discover-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos())));
    fs::create_dir(&scratch.0)?;
    let dep = scratch.0.join("inputs.d");
    let mut emit = OsString::from("--emit=dep-info="); emit.push(&dep);
    let result = crate::backend::command(compiler)?.arg(source).arg(emit).output()?;
    if !result.status.success() { return Err(io::Error::other(format!("dependency discovery failed:\n{}",String::from_utf8_lossy(&result.stderr)))); }
    let paths = parse(&fs::read_to_string(dep)?)?;
    // Keep lexical paths so symlink retargeting is not hidden by canonicalization.
    for path in &paths { if !path.is_file() { return Err(invalid()); } }
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn escaped_space() { assert_eq!(parse("out: main.rs a\\ b.txt\n\nmain.rs:\na\\ b.txt:\n").unwrap(),vec![PathBuf::from("main.rs"),PathBuf::from("a b.txt")]); }
    #[test] fn ambiguous_syntax_rejected() { assert!(parse("out: a#b\n\na#b:\n").is_err()); assert!(parse("out: a b\n\na b:\n").is_err()); }
}
