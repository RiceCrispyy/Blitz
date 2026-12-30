//! Native zero-dependency developer tools for Blitz:
//! - Static linter (`cmd_lint` / `blitz clippy` on `.rs` & `Blitz.toml`)
//! - Deterministic Rust source formatter (`cmd_fmt` / `blitz fmt [--check]`)
//! - HTML & Markdown API doc generator (`cmd_doc` / `blitz doc`)
//! - Native doctest extractor & zero-linker runner (`run_doctests` / `blitz test --doc`)
//! - Polling incremental file watcher (`cmd_watch` / `blitz watch <action> [--once]`)

use crate::{
    cache::sha256_hex,
    frontend::{self, CompileConfig, Expr, Stmt},
};
use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::{Duration, Instant},
};

fn err(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    if !dir.is_dir() { return Ok(()); }
    for entry in fs::read_dir(dir)? {
        let p = entry?.path();
        if p.is_dir() {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !matches!(name, "target" | ".git" | ".blitz" | ".blitz-cache" | ".blitz-graph" | "dist") {
                collect_rs_files(&p, out)?;
            }
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
    out.sort();
    Ok(())
}

// ===========================================================================
// 1. Native Static Linter (`blitz lint` / native `blitz clippy`)
// ===========================================================================

#[derive(Debug, Clone)]
pub struct LintWarning {
    pub lint: &'static str,
    pub function: String,
    pub line: u32,
    pub message: String,
}

fn expr_reads(e: &Expr, reads: &mut HashSet<String>) {
    match e {
        Expr::Name(n) | Expr::Deref(n) => { reads.insert(n.clone()); }
        Expr::Borrow(n, _) => {
            let root = n.split(['.', '[']).next().unwrap_or(n).trim_start_matches("$raw$").trim_start_matches("$box_deref$");
            reads.insert(root.to_string());
        }
        Expr::Field(n, _) => { reads.insert(n.clone()); }
        Expr::Index(n, idxs) => {
            reads.insert(n.clone());
            for x in idxs { expr_reads(x, reads); }
        }
        Expr::Call(n, args) => {
            reads.insert(n.clone());
            for a in args { expr_reads(a, reads); }
        }
        Expr::MethodCall(r, _, args) => {
            expr_reads(r, reads);
            for a in args { expr_reads(a, reads); }
        }
        Expr::Record(_, fs) => { for (_, v) in fs { expr_reads(v, reads); } }
        Expr::Array(xs) => { for x in xs { expr_reads(x, reads); } }
        Expr::Repeat(a, _) | Expr::Cast(a, _) | Expr::Neg(a) | Expr::Not(a) | Expr::BorrowTemp(a, _) | Expr::Try(a) => {
            expr_reads(a, reads);
        }
        Expr::Format(_, args) => { for a in args { expr_reads(a, reads); } }
        Expr::Binary(_, a, b) | Expr::Compare(_, a, b) | Expr::Logical(_, a, b) => {
            expr_reads(a, reads);
            expr_reads(b, reads);
        }
        Expr::If(c, a, b) => {
            expr_reads(c, reads);
            expr_reads(a, reads);
            expr_reads(b, reads);
        }
        Expr::Match(s, arms) => {
            expr_reads(s, reads);
            for (_, b) in arms { expr_reads(b, reads); }
        }
        Expr::Block(stmts, tail) => {
            stmts_reads(stmts, reads);
            if let Some(t) = tail { expr_reads(t, reads); }
        }
        Expr::Closure { statements, tail, .. } => {
            stmts_reads(statements, reads);
            if let Some(t) = tail { expr_reads(t, reads); }
        }
        _ => {}
    }
}

fn stmts_reads(stmts: &[Stmt], reads: &mut HashSet<String>) {
    for st in stmts {
        match st {
            Stmt::Let(_, _, e) | Stmt::LetMut(_, _, e) | Stmt::Expr(e) | Stmt::Return(Some(e)) => {
                expr_reads(e, reads);
            }
            Stmt::Assign(n, e) | Stmt::DerefAssign(n, e) | Stmt::FieldAssign(n, _, e) => {
                reads.insert(n.clone());
                expr_reads(e, reads);
            }
            Stmt::Compound(p, _, e) => { expr_reads(p, reads); expr_reads(e, reads); }
            Stmt::IndexAssign(n, idxs, e) => {
                reads.insert(n.clone());
                for x in idxs { expr_reads(x, reads); }
                expr_reads(e, reads);
            }
            Stmt::While(c, b) | Stmt::LabeledWhile(_, c, b) => {
                expr_reads(c, reads);
                stmts_reads(b, reads);
            }
            Stmt::ForIn(_, it, b) => {
                expr_reads(it, reads);
                stmts_reads(b, reads);
            }
            Stmt::If(c, a, b) => {
                expr_reads(c, reads);
                stmts_reads(a, reads);
                stmts_reads(b, reads);
            }
            Stmt::Match(s, arms) => {
                expr_reads(s, reads);
                for (_, b) in arms { stmts_reads(b, reads); }
            }
            Stmt::Print { args, .. } => { for a in args { expr_reads(a, reads); } }
            _ => {}
        }
    }
}

fn lint_expr(e: &Expr, fname: &str, line: u32, out: &mut Vec<LintWarning>) {
    match e {
        Expr::Compare(op, a, b) if matches!(op.as_str(), "==" | "!=") => {
            if matches!(a.as_ref(), Expr::Bool(_)) || matches!(b.as_ref(), Expr::Bool(_)) {
                out.push(LintWarning {
                    lint: "bool_comparison",
                    function: fname.to_string(),
                    line,
                    message: format!("redundant boolean comparison with `{op}`; simplify the boolean expression directly"),
                });
            }
            lint_expr(a, fname, line, out);
            lint_expr(b, fname, line, out);
        }
        Expr::Binary(_, a, b) | Expr::Compare(_, a, b) | Expr::Logical(_, a, b) => {
            lint_expr(a, fname, line, out);
            lint_expr(b, fname, line, out);
        }
        Expr::If(c, a, b) => {
            lint_expr(c, fname, line, out);
            lint_expr(a, fname, line, out);
            lint_expr(b, fname, line, out);
        }
        Expr::Match(s, arms) => {
            lint_expr(s, fname, line, out);
            for (_, b) in arms { lint_expr(b, fname, line, out); }
        }
        Expr::Block(stmts, tail) => {
            lint_stmts(stmts, tail.as_deref(), fname, line, out);
        }
        Expr::Call(_, args) | Expr::Format(_, args) | Expr::Array(args) | Expr::Index(_, args) => {
            for a in args { lint_expr(a, fname, line, out); }
        }
        Expr::MethodCall(r, _, args) => {
            lint_expr(r, fname, line, out);
            for a in args { lint_expr(a, fname, line, out); }
        }
        Expr::Neg(a) | Expr::Not(a) | Expr::Cast(a, _) | Expr::Repeat(a, _) | Expr::BorrowTemp(a, _) | Expr::Try(a) => {
            lint_expr(a, fname, line, out);
        }
        _ => {}
    }
}

fn lint_stmts(stmts: &[Stmt], tail: Option<&Expr>, fname: &str, line: u32, out: &mut Vec<LintWarning>) {
    let mut terminated = false;
    let mut reported_unreachable = false;
    for (idx, st) in stmts.iter().enumerate() {
        if terminated && !reported_unreachable {
            reported_unreachable = true;
            out.push(LintWarning {
                lint: "unreachable_code",
                function: fname.to_string(),
                line,
                message: "unreachable statement after `return`, `break`, or `continue`".into(),
            });
        }
        match st {
            Stmt::Let(n, _, e) | Stmt::LetMut(n, _, e) => {
                lint_expr(e, fname, line, out);
                if !n.starts_with('_') && !n.starts_with('$') {
                    let mut reads = HashSet::new();
                    stmts_reads(&stmts[idx + 1..], &mut reads);
                    if let Some(t) = tail { expr_reads(t, &mut reads); }
                    if !reads.contains(n) {
                        out.push(LintWarning {
                            lint: "unused_variable",
                            function: fname.to_string(),
                            line,
                            message: format!("unused variable `{n}` (prefix with `_{n}` to silence)"),
                        });
                    }
                }
            }
            Stmt::Assign(_, e) | Stmt::DerefAssign(_, e) | Stmt::FieldAssign(_, _, e) | Stmt::Expr(e) => {
                lint_expr(e, fname, line, out);
            }
            Stmt::Compound(p, _, e) => { lint_expr(p, fname, line, out); lint_expr(e, fname, line, out); }
            Stmt::IndexAssign(_, idxs, e) => {
                for x in idxs { lint_expr(x, fname, line, out); }
                lint_expr(e, fname, line, out);
            }
            Stmt::If(c, a, b) => {
                lint_expr(c, fname, line, out);
                if a.is_empty() && b.is_empty() && !matches!(c, Expr::Bool(false)) {
                    out.push(LintWarning {
                        lint: "empty_if",
                        function: fname.to_string(),
                        line,
                        message: "empty `if` block has no effect".into(),
                    });
                }
                lint_stmts(a, None, fname, line, out);
                lint_stmts(b, None, fname, line, out);
            }
            Stmt::While(c, body) | Stmt::LabeledWhile(_, c, body) => {
                lint_expr(c, fname, line, out);
                lint_stmts(body, None, fname, line, out);
            }
            Stmt::ForIn(_, it, body) => {
                lint_expr(it, fname, line, out);
                lint_stmts(body, None, fname, line, out);
            }
            Stmt::Match(s, arms) => {
                lint_expr(s, fname, line, out);
                for (_, body) in arms { lint_stmts(body, None, fname, line, out); }
            }
            Stmt::Print { args, .. } => { for a in args { lint_expr(a, fname, line, out); } }
            Stmt::Return(Some(e)) => { lint_expr(e, fname, line, out); terminated = true; }
            Stmt::Return(None) | Stmt::Break | Stmt::BreakLabel(_) | Stmt::Continue | Stmt::ContinueLabel(_) => {
                terminated = true;
            }
        }
    }
    if let Some(t) = tail {
        if terminated && !reported_unreachable {
            out.push(LintWarning {
                lint: "unreachable_code",
                function: fname.to_string(),
                line,
                message: "unreachable tail expression after terminating statement".into(),
            });
        }
        lint_expr(t, fname, line, out);
    }
}

pub fn lint_source(src: &str, is_lib: bool) -> Result<Vec<LintWarning>, String> {
    let prog = frontend::parse_program(src)?;
    let mut warnings = Vec::new();
    let mut all_reads = HashSet::new();
    for f in &prog.functions {
        stmts_reads(&f.statements, &mut all_reads);
        if let Some(ref t) = f.tail { expr_reads(t, &mut all_reads); }
    }
    for f in &prog.functions {
        if f.name.starts_with('$') { continue; }
        lint_stmts(&f.statements, f.tail.as_ref(), &f.name, f.source_line, &mut warnings);
        if !is_lib
            && f.name != "main"
            && !f.is_test
            && !f.is_extern_c
            && !f.name.contains("::")
            && !f.name.starts_with('_')
            && !all_reads.contains(&f.name)
        {
            warnings.push(LintWarning {
                lint: "unused_function",
                function: f.name.clone(),
                line: f.source_line,
                message: format!("function `{}` is never called", f.name),
            });
        }
    }
    Ok(warnings)
}

pub fn cmd_lint(args: &[OsString]) -> io::Result<ExitCode> {
    let mut deny_warnings = false;
    let mut files = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].to_str() {
            Some("--deny-warnings") => { deny_warnings = true; i += 1; }
            Some("-D") if args.get(i + 1).and_then(|s| s.to_str()) == Some("warnings") => {
                deny_warnings = true;
                i += 2;
            }
            Some(s) if !s.starts_with('-') => { files.push(PathBuf::from(s)); i += 1; }
            _ => { i += 1; }
        }
    }
    if files.is_empty() {
        if Path::new("Blitz.toml").is_file() {
            let m = crate::project::parse_manifest(Path::new("Blitz.toml"))?;
            files.push(m.entry);
        } else if Path::new("src").is_dir() {
            collect_rs_files(Path::new("src"), &mut files)?;
        } else {
            return Err(err("usage: blitz lint [FILE.rs ...] [--deny-warnings | -D warnings]"));
        }
    }
    let mut total_warnings = 0usize;
    for path in &files {
        let src = fs::read_to_string(path)?;
        let is_lib = path.file_name().is_some_and(|n| n == "lib.rs");
        let ws = lint_source(&src, is_lib).map_err(err)?;
        for w in &ws {
            eprintln!(
                "warning[{}]: {}:{}: in `{}`: {}",
                w.lint,
                path.display(),
                w.line,
                w.function,
                w.message
            );
        }
        total_warnings += ws.len();
    }
    if total_warnings == 0 {
        eprintln!("blitz lint: 0 warnings across {} file(s)", files.len());
        Ok(ExitCode::SUCCESS)
    } else {
        eprintln!("blitz lint: {total_warnings} warning(s) emitted");
        Ok(if deny_warnings { ExitCode::FAILURE } else { ExitCode::SUCCESS })
    }
}

// ===========================================================================
// 2. Native Deterministic Rust Source Formatter (`blitz fmt [--check]`)
// ===========================================================================

fn brace_delta_for_line(trimmed: &str) -> (usize, usize) {
    // Returns (leading_close_braces, net_open_after_leading).
    let bytes = trimmed.as_bytes();
    let mut i = 0usize;
    let mut leading_close = 0usize;
    while i < bytes.len() && bytes[i] == b'}' {
        leading_close += 1;
        i += 1;
    }
    let mut open = 0isize;
    let mut in_str = false;
    while i < bytes.len() {
        if !in_str && bytes[i..].starts_with(b"//") { break; }
        if bytes[i] == b'"' {
            let escaped = i > 0 && bytes[i - 1] == b'\\';
            if !escaped { in_str = !in_str; }
        } else if !in_str && bytes[i] == b'\'' {
            if bytes.get(i + 1) == Some(&b'\\') && bytes.get(i + 3) == Some(&b'\'') {
                i += 4; continue;
            } else if bytes.get(i + 2) == Some(&b'\'') {
                i += 3; continue;
            }
        } else if !in_str {
            if bytes[i] == b'{' { open += 1; }
            else if bytes[i] == b'}' { open -= 1; }
        }
        i += 1;
    }
    (leading_close, open.max(0) as usize)
}

pub fn format_source(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut indent = 0usize;
    let mut prev_blank = false;
    let mut in_block_comment = false;

    for raw in src.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            if !out.is_empty() && !prev_blank {
                out.push('\n');
                prev_blank = true;
            }
            continue;
        }
        prev_blank = false;
        if in_block_comment {
            out.push_str(&"    ".repeat(indent));
            out.push_str(trimmed);
            out.push('\n');
            if trimmed.contains("*/") { in_block_comment = false; }
            continue;
        }
        if trimmed.starts_with("/*") && !trimmed.contains("*/") {
            in_block_comment = true;
            out.push_str(&"    ".repeat(indent));
            out.push_str(trimmed);
            out.push('\n');
            continue;
        }

        let (lead_close, net_open) = brace_delta_for_line(trimmed);
        indent = indent.saturating_sub(lead_close);
        out.push_str(&"    ".repeat(indent));
        out.push_str(trimmed);
        out.push('\n');
        indent += net_open;
        // Handle inline balanced `{ ... }` where net_open == 0 and extra `}` closed earlier scopes.
        if lead_close == 0 {
            let mut opens = 0usize;
            let mut closes = 0usize;
            let mut in_s = false;
            let b = trimmed.as_bytes();
            let mut k = 0;
            while k < b.len() {
                if !in_s && b[k..].starts_with(b"//") { break; }
                if b[k] == b'"' && !(k > 0 && b[k - 1] == b'\\') { in_s = !in_s; }
                else if !in_s && b[k] == b'{' { opens += 1; }
                else if !in_s && b[k] == b'}' { closes += 1; }
                k += 1;
            }
            if closes > opens {
                indent = indent.saturating_sub(closes - opens);
            }
        }
    }
    while out.ends_with("\n\n") { out.pop(); }
    if !out.is_empty() && !out.ends_with('\n') { out.push('\n'); }
    out
}

pub fn cmd_fmt(args: &[OsString]) -> io::Result<ExitCode> {
    let mut check_only = false;
    let mut files = Vec::new();
    for a in args {
        match a.to_str() {
            Some("--check") => check_only = true,
            Some(s) if !s.starts_with('-') => files.push(PathBuf::from(s)),
            _ => return Err(err("usage: blitz fmt [--check] [FILE.rs ...]")),
        }
    }
    if files.is_empty() {
        collect_rs_files(Path::new("src"), &mut files)?;
        collect_rs_files(Path::new("tests"), &mut files)?;
        collect_rs_files(Path::new("examples"), &mut files)?;
    }
    if files.is_empty() {
        return Err(err("no .rs files found to format"));
    }
    let mut changed = 0usize;
    for p in &files {
        let orig = fs::read_to_string(p)?;
        let formatted = format_source(&orig);
        let norm_orig = orig.replace("\r\n", "\n");
        if norm_orig != formatted {
            changed += 1;
            if check_only {
                eprintln!("blitz fmt: diff in {}", p.display());
            } else {
                fs::write(p, formatted)?;
            }
        }
    }
    if check_only {
        if changed > 0 {
            return Ok(ExitCode::FAILURE);
        }
        eprintln!("blitz fmt: {} file(s) already formatted", files.len());
    } else {
        eprintln!("blitz fmt: formatted {changed}/{} file(s)", files.len());
    }
    Ok(ExitCode::SUCCESS)
}

// ===========================================================================
// 3. Native HTML & Markdown Documentation Generator (`blitz doc`)
// ===========================================================================

#[derive(Debug, Clone)]
pub struct DocItem {
    pub kind: String,
    pub name: String,
    pub signature: String,
    pub docs: String,
    pub line: usize,
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn extract_doc_items(src: &str) -> (String, Vec<DocItem>) {
    let mut module_doc = Vec::new();
    let mut items = Vec::new();
    let mut pending_docs = Vec::new();

    for (idx, raw) in src.lines().enumerate() {
        let trimmed = raw.trim();
        if let Some(d) = trimmed.strip_prefix("//!") {
            module_doc.push(d.strip_prefix(' ').unwrap_or(d).to_string());
            continue;
        }
        if let Some(d) = trimmed.strip_prefix("///") {
            pending_docs.push(d.strip_prefix(' ').unwrap_or(d).to_string());
            continue;
        }
        if trimmed.starts_with("#[") || trimmed.is_empty() {
            continue;
        }
        let clean = trimmed.strip_prefix("pub ").unwrap_or(trimmed);
        let clean = clean.strip_prefix("const ").unwrap_or(clean);
        let detected = if let Some(rest) = clean.strip_prefix("fn ") {
            Some(("fn", rest))
        } else if let Some(rest) = clean.strip_prefix("struct ") {
            Some(("struct", rest))
        } else if let Some(rest) = clean.strip_prefix("enum ") {
            Some(("enum", rest))
        } else if let Some(rest) = clean.strip_prefix("trait ") {
            Some(("trait", rest))
        } else if let Some(rest) = clean.strip_prefix("type ") {
            Some(("type", rest))
        } else {
            None
        };
        if let Some((kind, rest)) = detected {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            let sig = trimmed.split('{').next().unwrap_or(trimmed).trim().to_string();
            if !name.is_empty() && (!pending_docs.is_empty() || trimmed.starts_with("pub ")) {
                items.push(DocItem {
                    kind: kind.to_string(),
                    name,
                    signature: sig,
                    docs: pending_docs.join("\n"),
                    line: idx + 1,
                });
            }
        }
        pending_docs.clear();
    }
    (module_doc.join("\n"), items)
}

pub fn cmd_doc(args: &[OsString]) -> io::Result<ExitCode> {
    let mut out_dir: Option<PathBuf> = None;
    let mut files = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].to_str() {
            Some("--out" | "-o") if i + 1 < args.len() => {
                out_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            Some(s) if !s.starts_with('-') => { files.push(PathBuf::from(s)); i += 1; }
            _ => { i += 1; }
        }
    }
    let pkg_name = if Path::new("Blitz.toml").is_file() {
        let m = crate::project::parse_manifest(Path::new("Blitz.toml"))?;
        if files.is_empty() {
            collect_rs_files(Path::new("src"), &mut files)?;
        }
        m.name
    } else {
        if files.is_empty() {
            return Err(err("usage: blitz doc [FILE.rs ...] [--out DIR]"));
        }
        files[0]
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("crate")
            .to_string()
    };

    let dest = out_dir.unwrap_or_else(|| PathBuf::from("target").join("doc").join(&pkg_name));
    fs::create_dir_all(&dest)?;

    let mut all_mod_docs = Vec::new();
    let mut all_items = Vec::new();
    for p in &files {
        let src = fs::read_to_string(p)?;
        let (mdoc, items) = extract_doc_items(&src);
        if !mdoc.is_empty() { all_mod_docs.push(mdoc); }
        all_items.extend(items);
    }

    // Generate Markdown API reference
    let mut md = format!("# `{pkg_name}` API Documentation\n\n");
    if !all_mod_docs.is_empty() {
        md.push_str(&all_mod_docs.join("\n\n"));
        md.push_str("\n\n");
    }
    for it in &all_items {
        md.push_str(&format!("## `{}` `{}`\n\n```rust\n{}\n```\n\n", it.kind, it.name, it.signature));
        if !it.docs.is_empty() {
            md.push_str(&it.docs);
            md.push_str("\n\n");
        }
    }
    fs::write(dest.join("api.md"), &md)?;

    // Generate self-contained dark-mode HTML documentation
    let mut sidebar = String::new();
    let mut sections = String::new();
    for it in &all_items {
        let id = format!("{}-{}", it.kind, it.name);
        sidebar.push_str(&format!(
            "<li><a href=\"#{id}\"><span class=\"tag\">{}</span> {}</a></li>\n",
            html_escape(&it.kind),
            html_escape(&it.name)
        ));
        sections.push_str(&format!(
            "<section id=\"{id}\" class=\"card\"><h2><span class=\"tag\">{}</span> {}</h2><pre><code>{}</code></pre><p>{}</p></section>\n",
            html_escape(&it.kind),
            html_escape(&it.name),
            html_escape(&it.signature),
            html_escape(&it.docs).replace('\n', "<br>")
        ));
    }
    let html = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>{pkg} — Blitz Docs</title>\
        <style>body{{margin:0;font-family:system-ui,sans-serif;background:#0f172a;color:#e2e8f0;display:flex;min-height:100vh}}\
        nav{{width:240px;background:#1e293b;padding:20px;border-right:1px solid #334155}}nav ul{{list-style:none;padding:0}}\
        nav a{{color:#93c5fd;text-decoration:none;display:block;padding:4px 0}}main{{flex:1;padding:32px;max-width:900px}}\
        .card{{background:#1e293b;border:1px solid #334155;border-radius:8px;padding:16px;margin:16px 0}}\
        .tag{{background:#0ea5e9;color:#0f172a;font-size:12px;font-weight:700;padding:2px 6px;border-radius:4px;margin-right:6px}}\
        pre{{background:#020617;padding:12px;border-radius:6px;overflow-x:auto}}</style></head>\
        <body><nav><h3>{pkg}</h3><ul>{sidebar}</ul></nav><main><h1>{pkg}</h1><p>{mod_doc}</p>{sections}</main></body></html>\n",
        pkg = html_escape(&pkg_name),
        mod_doc = html_escape(&all_mod_docs.join("\n")).replace('\n', "<br>"),
    );
    fs::write(dest.join("index.html"), html)?;
    eprintln!(
        "blitz doc: generated {} ({} documented item(s))",
        dest.join("index.html").display(),
        all_items.len()
    );
    Ok(ExitCode::SUCCESS)
}

// ===========================================================================
// 4. Native Doctest Extractor & Zero-Linker Runner (`blitz test --doc`)
// ===========================================================================

#[derive(Debug, Clone)]
pub struct DocTest {
    pub file: PathBuf,
    pub line: usize,
    pub code: String,
}

pub fn extract_doctests(path: &Path, src: &str) -> Vec<DocTest> {
    let mut tests = Vec::new();
    let mut in_fence = false;
    let mut skip_fence = false;
    let mut fence_start_line = 0usize;
    let mut buf = Vec::new();

    for (idx, raw) in src.lines().enumerate() {
        let trimmed = raw.trim();
        let doc_line = trimmed
            .strip_prefix("///")
            .or_else(|| trimmed.strip_prefix("//!"));
        let Some(content) = doc_line else {
            in_fence = false;
            skip_fence = false;
            buf.clear();
            continue;
        };
        let clean = content.strip_prefix(' ').unwrap_or(content);
        if let Some(tag) = clean.trim_start().strip_prefix("```") {
            if !in_fence {
                in_fence = true;
                fence_start_line = idx + 1;
                let t = tag.trim();
                skip_fence = !(t.is_empty() || t == "rust" || t == "rs");
                buf.clear();
            } else {
                if !skip_fence && !buf.is_empty() {
                    tests.push(DocTest {
                        file: path.to_path_buf(),
                        line: fence_start_line,
                        code: buf.join("\n"),
                    });
                }
                in_fence = false;
                skip_fence = false;
                buf.clear();
            }
            continue;
        }
        if in_fence && !skip_fence {
            buf.push(clean.to_string());
        }
    }
    tests
}

pub fn run_doctests(
    files: &[PathBuf],
    deps: &[(String, PathBuf)],
    config: &CompileConfig,
) -> io::Result<ExitCode> {
    let mut all_tests = Vec::new();
    for f in files {
        let src = fs::read_to_string(f)?;
        all_tests.extend(extract_doctests(f, &src));
    }
    let count = all_tests.len();
    println!("\nrunning {count} doctest{}", if count == 1 { "" } else { "s" });
    if count == 0 {
        println!("\ntest result: ok. 0 passed; 0 failed");
        return Ok(ExitCode::SUCCESS);
    }

    let scratch = std::env::temp_dir().join(format!(
        "blitz-doctest-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir_all(&scratch)?;
    let mut passed = 0usize;
    let mut failed = 0usize;

    for (idx, dt) in all_tests.iter().enumerate() {
        let wrapped = if dt.code.contains("fn main") {
            dt.code.clone()
        } else {
            format!("fn main() {{\n{}\n}}\n", dt.code)
        };
        let rs = scratch.join(format!("dt_{idx}.rs"));
        let exe = scratch.join(format!("dt_{idx}{}", std::env::consts::EXE_SUFFIX));
        fs::write(&rs, &wrapped)?;
        let label = format!("{} (line {})", dt.file.display(), dt.line);
        match crate::project::compile_independent_native_cached(&rs, deps, config, &[], &exe, true, None) {
            Ok(_) => {
                let status = Command::new(&exe).status()?;
                if status.success() {
                    println!("test {label} ... ok");
                    passed += 1;
                } else {
                    println!("test {label} ... FAILED");
                    failed += 1;
                }
            }
            Err(e) => {
                println!("test {label} ... FAILED ({e})");
                failed += 1;
            }
        }
    }
    let _ = fs::remove_dir_all(&scratch);
    println!("\ntest result: {}. {passed} passed; {failed} failed", if failed == 0 { "ok" } else { "FAILED" });
    Ok(if failed == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

// ===========================================================================
// 5. Native File Watcher (`blitz watch <action> [--once]`)
// ===========================================================================

fn snapshot_workspace_hashes(root: &Path) -> io::Result<HashMap<PathBuf, String>> {
    let mut files = Vec::new();
    for m in ["Blitz.toml", "Cargo.toml"] {
        let p = root.join(m);
        if p.is_file() { files.push(p); }
    }
    collect_rs_files(&root.join("src"), &mut files)?;
    collect_rs_files(&root.join("tests"), &mut files)?;
    collect_rs_files(&root.join("examples"), &mut files)?;
    let mut map = HashMap::new();
    for f in files {
        if let Ok(bytes) = fs::read(&f) {
            map.insert(f, sha256_hex(&bytes));
        }
    }
    Ok(map)
}

pub fn cmd_watch(args: &[OsString]) -> io::Result<ExitCode> {
    let mut once = false;
    let mut action_args = Vec::new();
    for a in args {
        if a == "--once" {
            once = true;
        } else {
            action_args.push(a.clone());
        }
    }
    let action = action_args
        .first()
        .and_then(|s| s.to_str())
        .unwrap_or("check")
        .to_string();
    let rest: Vec<OsString> = if action_args.is_empty() { vec![] } else { action_args[1..].to_vec() };
    let root = std::env::current_dir()?;
    let mut prev = snapshot_workspace_hashes(&root)?;

    let run_once = || -> io::Result<ExitCode> {
        let t0 = Instant::now();
        let code = match crate::project::run_manifest_action(&action, &rest, true)? {
            Some(c) => c,
            None => return Err(err("blitz watch requires a Blitz.toml or Cargo.toml project in current directory")),
        };
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        eprintln!("blitz watch: `{action}` finished in {ms:.1} ms");
        Ok(code)
    };

    let first_code = run_once()?;
    if once {
        return Ok(first_code);
    }
    eprintln!("blitz watch: watching {} files for changes (Ctrl-C to stop)...", prev.len());
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let cur = snapshot_workspace_hashes(&root)?;
        if cur != prev {
            eprintln!("blitz watch: change detected, re-running `{action}`...");
            let _ = run_once();
            prev = cur;
        }
    }
}
