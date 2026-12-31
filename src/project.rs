//! Project scaffolding (`new`/`init`), `Blitz.toml` native project & workspace
//! driver, feature flags, `build.rs` execution, SemVer/lockfile resolution,
//! native incremental SHA-256 build caching, instant `--fast` execution, and
//! compiler benchmarking (`bench`).

use crate::{
    cache::{field, sha256_hex},
    frontend::CompileConfig,
    registry::{DepSpec, ResolvedDep},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::{OsStr, OsString},
    fs, io,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::Instant,
};

#[derive(Debug, Clone)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub edition: String,
    pub entry: PathBuf,
    pub backend: String,
    pub build_script: Option<PathBuf>,
    pub features: BTreeMap<String, Vec<String>>,
    pub dep_specs: Vec<(String, DepSpec)>,
    pub dependencies: Vec<(String, PathBuf)>,
    pub dev_dependencies: Vec<(String, PathBuf)>,
    pub build_dependencies: Vec<(String, PathBuf)>,
    pub workspace_members: Vec<String>,
    pub workspace_deps: BTreeMap<String, DepSpec>,
    pub bins: Vec<(String, PathBuf)>,
    pub is_workspace_only: bool,
    pub is_proc_macro: bool,
}

#[derive(Debug, Clone, Default)]
pub struct BuildFlags {
    pub release: bool,
    pub locked: bool,
    pub offline: bool,
    pub no_default_features: bool,
    pub all_features: bool,
    pub features: Vec<String>,
    pub package: Option<String>,
    pub bin: Option<String>,
    pub example: Option<String>,
    pub examples: bool,
    pub doc: bool,
    pub manifest_path: Option<PathBuf>,
    pub filter: Option<String>,
    pub prog_args: Vec<OsString>,
}

#[derive(Debug, Clone, Default)]
struct BuildScriptOutput {
    cfgs: Vec<String>,
    envs: Vec<(String, String)>,
    link_libs: Vec<String>,
    link_search: Vec<String>,
    rerun_if_changed: Vec<PathBuf>,
}

fn err(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

fn valid_pkg_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().enumerate().all(|(i, b)| {
            b.is_ascii_alphabetic() || b == b'_' || (i > 0 && (b.is_ascii_digit() || b == b'-'))
        })
}

fn parse_string_array(val: &str) -> io::Result<Vec<String>> {
    let inner = val
        .trim()
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or_else(|| err(format!("expected TOML array [...], got: {val}")))?;
    let mut items = Vec::new();
    for part in inner.split(',') {
        let p = part.trim();
        if p.is_empty() { continue; }
        let s = p
            .strip_prefix('"')
            .and_then(|x| x.strip_suffix('"'))
            .or_else(|| p.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')))
            .ok_or_else(|| err(format!("expected quoted string in TOML array: {p}")))?;
        items.push(s.to_string());
    }
    Ok(items)
}

fn split_inline_table(inner: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut bracket_depth = 0usize;
    let mut in_str = false;
    let bytes = inner.as_bytes();
    for i in 0..bytes.len() {
        match bytes[i] {
            b'"' => in_str = !in_str,
            b'[' if !in_str => bracket_depth += 1,
            b']' if !in_str => bracket_depth = bracket_depth.saturating_sub(1),
            b',' if !in_str && bracket_depth == 0 => {
                parts.push(inner[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    let tail = inner[start..].trim();
    if !tail.is_empty() { parts.push(tail); }
    parts
}

fn parse_dep_spec_value(
    base_dir: &Path,
    path: &Path,
    key: &str,
    val: &str,
    allow_workspace: bool,
) -> io::Result<DepSpec> {
    if let Some(s) = val.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        if s.starts_with('.') || s.contains('/') || s.contains('\\') || base_dir.join(s).exists() {
            Ok(DepSpec::Path { path: PathBuf::from(s), features: vec![] })
        } else {
            Ok(DepSpec::Registry { req: s.to_string(), features: vec![] })
        }
    } else if let Some(inner) = val.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        let mut dep_path: Option<String> = None;
        let mut dep_ver: Option<String> = None;
        let mut dep_git: Option<String> = None;
        let mut dep_rev: Option<String> = None;
        let mut dep_feats: Vec<String> = Vec::new();
        let mut is_workspace = false;
        for part in split_inline_table(inner) {
            if let Some((ik, iv)) = part.split_once('=') {
                let ik = ik.trim();
                let iv = iv.trim();
                match ik {
                    "path" => dep_path = iv.strip_prefix('"').and_then(|s| s.strip_suffix('"')).map(str::to_string),
                    "version" => dep_ver = iv.strip_prefix('"').and_then(|s| s.strip_suffix('"')).map(str::to_string),
                    "git" => dep_git = iv.strip_prefix('"').and_then(|s| s.strip_suffix('"')).map(str::to_string),
                    "rev" | "tag" | "branch" => dep_rev = iv.strip_prefix('"').and_then(|s| s.strip_suffix('"')).map(str::to_string),
                    "features" => dep_feats = parse_string_array(iv)?,
                    "workspace" if iv == "true" => is_workspace = true,
                    _ => {}
                }
            }
        }
        if is_workspace {
            if !allow_workspace {
                return Err(err(format!(
                    "dependency '{key}' in [workspace.dependencies] cannot set workspace = true"
                )));
            }
            return resolve_workspace_dep(base_dir, key, dep_feats);
        }
        if let Some(p) = dep_path {
            Ok(DepSpec::Path { path: PathBuf::from(p), features: dep_feats })
        } else if let Some(g) = dep_git {
            Ok(DepSpec::Git { url: g, rev: dep_rev, features: dep_feats })
        } else if let Some(ver) = dep_ver {
            Ok(DepSpec::Registry { req: ver, features: dep_feats })
        } else {
            Err(err(format!(
                "dependency '{key}' in {} requires path = \"...\", version = \"...\", git = \"...\", or workspace = true",
                path.display()
            )))
        }
    } else {
        Err(err(format!("invalid dependency specification for '{key}'")))
    }
}

fn resolve_workspace_dep(base_dir: &Path, key: &str, extra_feats: Vec<String>) -> io::Result<DepSpec> {
    let abs_start = fs::canonicalize(base_dir).unwrap_or_else(|_| base_dir.to_path_buf());
    let mut cur = abs_start.parent();
    while let Some(dir) = cur {
        for fname in ["Blitz.toml", "Cargo.toml"] {
            let candidate = dir.join(fname);
            if candidate.is_file() {
                if let Ok(ws_manifest) = parse_manifest(&candidate) {
                    if let Some(spec) = ws_manifest.workspace_deps.get(key) {
                        let merge_feats = |base: &[String]| {
                            let mut out = base.to_vec();
                            for f in &extra_feats {
                                if !out.contains(f) {
                                    out.push(f.clone());
                                }
                            }
                            out
                        };
                        return Ok(match spec {
                            DepSpec::Path { path, features } => DepSpec::Path {
                                path: dir.join(path),
                                features: merge_feats(features),
                            },
                            DepSpec::Registry { req, features } => DepSpec::Registry {
                                req: req.clone(),
                                features: merge_feats(features),
                            },
                            DepSpec::Git { url, rev, features } => DepSpec::Git {
                                url: url.clone(),
                                rev: rev.clone(),
                                features: merge_feats(features),
                            },
                        });
                    }
                }
            }
        }
        cur = dir.parent();
    }
    Err(err(format!(
        "workspace dependency '{key}' not found in any parent [workspace.dependencies]"
    )))
}

fn target_deps_active(section: &str) -> bool {
    let Some(rest) = section.strip_prefix("target.") else { return false; };
    let Some(spec) = rest.strip_suffix(".dependencies") else { return false; };
    let s = spec.trim().trim_matches('\'').trim_matches('"');
    if let Some(cfg_inner) = s.strip_prefix("cfg(").and_then(|x| x.strip_suffix(')')) {
        let c = cfg_inner.trim();
        if let Some(inner) = c.strip_prefix("not(").and_then(|x| x.strip_suffix(')')) {
            return !target_deps_active(&format!("target.'cfg({})'.dependencies", inner.trim()));
        }
        return match c {
            "unix" => cfg!(unix),
            "windows" => cfg!(windows),
            _ if c.contains("target_os") && c.contains("windows") => cfg!(windows),
            _ if c.contains("target_os") && c.contains("linux") => cfg!(target_os = "linux"),
            _ if c.contains("target_os") && c.contains("macos") => cfg!(target_os = "macos"),
            _ if c.contains("target_arch") && c.contains("x86_64") => cfg!(target_arch = "x86_64"),
            _ if c.contains("target_arch") && c.contains("aarch64") => cfg!(target_arch = "aarch64"),
            _ => false,
        };
    }
    if s.contains("windows") { return cfg!(windows); }
    if s.contains("linux") { return cfg!(target_os = "linux"); }
    if s.contains("apple") || s.contains("darwin") { return cfg!(target_os = "macos"); }
    false
}

fn lookup_workspace_pkg_field(start_dir: &Path, target_key: &str) -> Option<String> {
    let mut cur = Some(start_dir);
    while let Some(dir) = cur {
        for fname in ["Blitz.toml", "Cargo.toml"] {
            let p = dir.join(fname);
            if p.is_file() {
                if let Ok(text) = fs::read_to_string(&p) {
                    let mut in_ws_pkg = false;
                    for raw in text.lines() {
                        let t = raw.split('#').next().unwrap_or("").trim();
                        if t.starts_with('[') && t.ends_with(']') {
                            in_ws_pkg = t[1..t.len() - 1].trim() == "workspace.package";
                            continue;
                        }
                        if in_ws_pkg {
                            if let Some((k, v)) = t.split_once('=') {
                                if k.trim() == target_key {
                                    if let Some(uq) = v.trim().strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                                        return Some(uq.to_string());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        cur = dir.parent();
    }
    None
}

pub fn parse_manifest(path: &Path) -> io::Result<Manifest> {
    let text = fs::read_to_string(path)?;
    let mut name = None;
    let mut version = "0.1.0".to_string();
    let mut edition = "2024".to_string();
    let mut dev_dependencies = Vec::<(String, PathBuf)>::new();
    let mut build_dependencies = Vec::<(String, PathBuf)>::new();
    let mut entry: Option<PathBuf> = None;
    let mut backend = "auto".to_string();
    let mut build_script: Option<PathBuf> = None;
    let mut features = BTreeMap::<String, Vec<String>>::new();
    let mut dep_specs = Vec::<(String, DepSpec)>::new();
    let mut dependencies = Vec::<(String, PathBuf)>::new();
    let mut workspace_members = Vec::<String>::new();
    let mut workspace_deps = BTreeMap::<String, DepSpec>::new();
    let mut bins = Vec::<(String, PathBuf)>::new();
    let mut is_proc_macro = false;
    let mut cur_bin_name: Option<String> = None;
    let mut cur_bin_path: Option<PathBuf> = None;
    let mut section = String::new();
    let base_dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));

    // Join multi-line `[...]` array declarations (common in Cargo.toml workspaces & features).
    let mut logical_lines: Vec<String> = Vec::new();
    let mut pending = String::new();
    let mut bracket_depth: i32 = 0;
    let mut in_ml_str = false;
    for raw in text.lines() {
        if in_ml_str {
            if raw.contains("\"\"\"") { in_ml_str = false; }
            continue;
        }
        if raw.contains("\"\"\"") {
            let count = raw.matches("\"\"\"").count();
            if count % 2 == 1 { in_ml_str = true; }
            continue;
        }
        let mut clean = String::new();
        let mut in_str = false;
        for ch in raw.chars() {
            if ch == '"' { in_str = !in_str; }
            if ch == '#' && !in_str { break; }
            clean.push(ch);
        }
        let trimmed = clean.trim();
        if trimmed.is_empty() { continue; }
        if bracket_depth > 0 {
            pending.push(' ');
            pending.push_str(trimmed);
            for ch in trimmed.chars() {
                if ch == '"' { in_str = !in_str; }
                else if !in_str && ch == '[' { bracket_depth += 1; }
                else if !in_str && ch == ']' { bracket_depth -= 1; }
            }
            if bracket_depth <= 0 {
                bracket_depth = 0;
                logical_lines.push(std::mem::take(&mut pending));
            }
            continue;
        }
        if !(trimmed.starts_with('[') && trimmed.ends_with(']')) && trimmed.contains('=') {
            let mut d = 0i32;
            let mut s = false;
            for ch in trimmed.chars() {
                if ch == '"' { s = !s; }
                else if !s && ch == '[' { d += 1; }
                else if !s && ch == ']' { d -= 1; }
            }
            if d > 0 {
                bracket_depth = d;
                pending = trimmed.to_string();
                continue;
            }
        }
        logical_lines.push(trimmed.to_string());
    }
    if !pending.is_empty() {
        logical_lines.push(pending);
    }

    for line in &logical_lines {
        if line.starts_with("[[") && line.ends_with("]]") {
            if section == "[bin]" {
                if let (Some(bn), Some(bp)) = (cur_bin_name.take(), cur_bin_path.take()) {
                    bins.push((bn, bp));
                }
            }
            section = format!("[{}]", line[2..line.len() - 2].trim());
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if section == "[bin]" {
                if let (Some(bn), Some(bp)) = (cur_bin_name.take(), cur_bin_path.take()) {
                    bins.push((bn, bp));
                }
            }
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(err(format!("invalid manifest line in {}: {line}", path.display())));
        };
        let key = k.trim();
        let val = v.trim();
        if section == "package" {
            if let Some(unquoted) = val.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                match key {
                    "name" => name = Some(unquoted.to_string()),
                    "version" => version = unquoted.to_string(),
                    "edition" => edition = unquoted.to_string(),
                    "entry" => entry = Some(PathBuf::from(unquoted)),
                    "backend" => backend = unquoted.to_string(),
                    "build" => build_script = Some(PathBuf::from(unquoted)),
                    _ => {}
                }
            } else if matches!(key, "name" | "version" | "edition" | "entry" | "backend") {
                return Err(err(format!("manifest value for '{key}' must be a quoted string")));
            }
        } else if section == "[bin]" {
            if let Some(unquoted) = val.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                if key == "name" {
                    cur_bin_name = Some(unquoted.to_string());
                } else if key == "path" {
                    cur_bin_path = Some(PathBuf::from(unquoted));
                    if entry.is_none() {
                        entry = Some(PathBuf::from(unquoted));
                    }
                }
            }
        } else if section == "lib" {
            if key == "path" {
                if let Some(unquoted) = val.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                    if entry.is_none() {
                        entry = Some(PathBuf::from(unquoted));
                    }
                }
            } else if key == "proc-macro" && val == "true" {
                is_proc_macro = true;
            } else if key == "version.workspace" && val == "true" {
                if let Some(v) = lookup_workspace_pkg_field(base_dir, "version") {
                    version = v;
                }
            } else if key == "edition.workspace" && val == "true" {
                if let Some(ed) = lookup_workspace_pkg_field(base_dir, "edition") {
                    edition = ed;
                }
            }
        } else if section == "workspace" || section == "workspace.package" {
            if section == "workspace" && key == "members" {
                workspace_members = parse_string_array(val)?;
            }
        } else if section == "workspace.dependencies" {
            if !valid_pkg_name(key) {
                return Err(err(format!("invalid workspace dependency name '{key}' in {}", path.display())));
            }
            let spec = parse_dep_spec_value(base_dir, path, key, val, false)?;
            workspace_deps.insert(key.to_string(), spec);
        } else if section == "features" {
            features.insert(key.to_string(), parse_string_array(val)?);
        } else if section == "dev-dependencies" || section == "build-dependencies" {
            if !valid_pkg_name(key) {
                return Err(err(format!("invalid dependency name '{key}' in {}", path.display())));
            }
            let spec = parse_dep_spec_value(base_dir, path, key, val, false)?;
            if let DepSpec::Path { ref path, .. } = spec {
                let dep_path = base_dir.join(path);
                let dep_manifest = if dep_path.join("Blitz.toml").is_file() {
                    Some(dep_path.join("Blitz.toml"))
                } else if dep_path.join("Cargo.toml").is_file() {
                    Some(dep_path.join("Cargo.toml"))
                } else {
                    None
                };
                let dep_entry = if dep_path.is_file() {
                    dep_path
                } else if let Some(dm_path) = dep_manifest {
                    let dm = parse_manifest(&dm_path)?;
                    dep_path.join(dm.entry)
                } else {
                    dep_path.join("src").join("lib.rs")
                };
                let target_vec = if section == "dev-dependencies" { &mut dev_dependencies } else { &mut build_dependencies };
                if !target_vec.iter().any(|(n, _)| n == key) {
                    target_vec.push((key.to_string(), dep_entry));
                }
            }
        } else if section == "dependencies" || target_deps_active(&section) {
            if !valid_pkg_name(key) {
                return Err(err(format!("invalid dependency name '{key}' in {}", path.display())));
            }
            if val.starts_with('{') && val.contains("optional") && val.contains("true") {
                continue;
            }
            let spec = parse_dep_spec_value(base_dir, path, key, val, true)?;

            if let DepSpec::Path { ref path, .. } = spec {
                let dep_path = base_dir.join(path);
                let dep_manifest = if dep_path.join("Blitz.toml").is_file() {
                    Some(dep_path.join("Blitz.toml"))
                } else if dep_path.join("Cargo.toml").is_file() {
                    Some(dep_path.join("Cargo.toml"))
                } else {
                    None
                };
                let dep_entry = if dep_path.is_file() {
                    dep_path
                } else if let Some(dm_path) = dep_manifest {
                    let dm = parse_manifest(&dm_path)?;
                    for (tname, tpath) in dm.dependencies {
                        if !dependencies.iter().any(|(n, _)| n == &tname) {
                            dependencies.push((tname, tpath));
                        }
                    }
                    dep_path.join(dm.entry)
                } else {
                    dep_path.join("src").join("lib.rs")
                };
                let crate_ident = key.replace('-', "_");
                if !dependencies.iter().any(|(n, _)| n == &crate_ident) {
                    dependencies.push((crate_ident, dep_entry));
                }
            }
            dep_specs.push((key.to_string(), spec));
        }
    }

    let entry = entry.unwrap_or_else(|| {
        if base_dir.join("src").join("main.rs").is_file() {
            PathBuf::from("src/main.rs")
        } else if base_dir.join("src").join("lib.rs").is_file() {
            PathBuf::from("src/lib.rs")
        } else {
            PathBuf::from("src/main.rs")
        }
    });

    let is_workspace_only = name.is_none() && !workspace_members.is_empty();
    let name = if is_workspace_only {
        base_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("workspace")
            .to_string()
    } else {
        let n = name.ok_or_else(|| err("manifest missing [package] name (or [workspace] members)"))?;
        if !valid_pkg_name(&n) {
            return Err(err(format!("invalid package name '{n}'")));
        }
        n
    };
    if build_script.is_none() && !is_workspace_only && base_dir.join("build.rs").is_file() {
        build_script = Some(PathBuf::from("build.rs"));
    }
    if section == "[bin]" {
        if let (Some(bn), Some(bp)) = (cur_bin_name.take(), cur_bin_path.take()) {
            bins.push((bn, bp));
        }
    }
    Ok(Manifest {
        name,
        version,
        edition,
        entry,
        backend,
        build_script,
        features,
        dep_specs,
        dependencies,
        dev_dependencies,
        build_dependencies,
        workspace_members,
        workspace_deps,
        bins,
        is_workspace_only,
        is_proc_macro,
    })
}

pub fn parse_build_flags(args: &[OsString]) -> io::Result<BuildFlags> {
    let mut f = BuildFlags::default();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--" {
            f.prog_args = args[i + 1..].to_vec();
            break;
        }
        match args[i].to_str() {
            Some("--release") => f.release = true,
            Some("--locked") => f.locked = true,
            Some("--offline") => f.offline = true,
            Some("--no-default-features") => f.no_default_features = true,
            Some("--all-features") => f.all_features = true,
            Some("--features") => {
                if i + 1 >= args.len() { return Err(err("--features requires a comma-separated feature list")); }
                for feat in args[i + 1].to_string_lossy().split([',', ' ']) {
                    let t = feat.trim();
                    if !t.is_empty() { f.features.push(t.to_string()); }
                }
                i += 1;
            }
            Some("-p" | "--package") => {
                if i + 1 >= args.len() { return Err(err("-p/--package requires a package name")); }
                f.package = Some(args[i + 1].to_string_lossy().to_string());
                i += 1;
            }
            Some("--bin") => {
                if i + 1 >= args.len() { return Err(err("--bin requires a binary name")); }
                f.bin = Some(args[i + 1].to_string_lossy().to_string());
                i += 1;
            }
            Some("--example") => {
                if i + 1 >= args.len() { return Err(err("--example requires an example name")); }
                f.example = Some(args[i + 1].to_string_lossy().to_string());
                i += 1;
            }
            Some("--examples") => f.examples = true,
            Some("--doc") => f.doc = true,
            Some("--manifest-path") => {
                if i + 1 >= args.len() { return Err(err("--manifest-path requires a path")); }
                f.manifest_path = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            Some(s) if s.starts_with("--manifest-path=") => {
                f.manifest_path = Some(PathBuf::from(&s["--manifest-path=".len()..]));
            }
            Some(s) if !s.starts_with('-') && f.filter.is_none() => {
                f.filter = Some(s.to_string());
            }
            _ => {}
        }
        i += 1;
    }
    Ok(f)
}

/// Resolve active feature set from `[features]` + CLI flags (including transitive feature dependencies).
pub fn resolve_features(manifest: &Manifest, flags: &BuildFlags) -> io::Result<HashSet<String>> {
    let mut active = HashSet::new();
    let mut queue = Vec::new();
    if flags.all_features {
        for k in manifest.features.keys() { queue.push(k.clone()); }
    } else {
        if !flags.no_default_features && manifest.features.contains_key("default") {
            queue.push("default".into());
        }
        for feat in &flags.features {
            if !manifest.features.contains_key(feat) {
                return Err(err(format!(
                    "package `{}` does not define feature `{feat}` in Blitz.toml",
                    manifest.name
                )));
            }
            queue.push(feat.clone());
        }
    }
    while let Some(f) = queue.pop() {
        if active.insert(f.clone()) {
            if let Some(implies) = manifest.features.get(&f) {
                for imp in implies {
                    if !active.contains(imp) {
                        queue.push(imp.clone());
                    }
                }
            }
        }
    }
    Ok(active)
}

/// Execute `build.rs` (compiling natively with Blitz first, falling back to `rustc`)
/// and parse standard Cargo `cargo:rustc-cfg`, `cargo:rustc-env`, and `cargo:rerun-if-changed` directives.
fn run_build_script(
    pkg_dir: &Path,
    manifest: &Manifest,
    script_rel: &Path,
    target_root: &Path,
) -> io::Result<(PathBuf, BuildScriptOutput)> {
    let script_path = pkg_dir.join(script_rel);
    if !script_path.is_file() {
        return Err(err(format!("build script not found: {}", script_path.display())));
    }
    let out_dir = target_root.join("build").join(&manifest.name).join("out");
    fs::create_dir_all(&out_dir)?;
    let bin = target_root
        .join("build")
        .join(&manifest.name)
        .join(format!("build_script{}", std::env::consts::EXE_SUFFIX));

    // Cache build script binary by SHA-256 of build.rs bytes.
    let script_bytes = fs::read(&script_path)?;
    let script_hash = sha256_hex(&script_bytes);
    let stamp_path = target_root.join("build").join(&manifest.name).join("build_script.sha256");
    let need_compile = !bin.is_file() || fs::read_to_string(&stamp_path).ok().as_deref() != Some(&script_hash);

    if need_compile {
        if compile_independent_native_with_deps(&script_path, &manifest.build_dependencies, &bin, true).is_err() {
            let status = crate::backend::command(&crate::backend::compiler())?
                .arg(&script_path)
                .args(["-o"])
                .arg(&bin)
                .status()?;
            if !status.success() {
                return Err(err(format!("failed to compile build script {}", script_path.display())));
            }
        }
        let _ = fs::write(&stamp_path, &script_hash);
    }

    let abs_manifest_dir = fs::canonicalize(pkg_dir).unwrap_or_else(|_| pkg_dir.to_path_buf());
    let abs_out_dir = fs::canonicalize(&out_dir).unwrap_or_else(|_| out_dir.clone());
    let output = Command::new(&bin)
        .current_dir(&abs_manifest_dir)
        .env("OUT_DIR", &abs_out_dir)
        .env("CARGO_MANIFEST_DIR", &abs_manifest_dir)
        .env("CARGO_PKG_NAME", &manifest.name)
        .env("CARGO_PKG_VERSION", &manifest.version)
        .output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(err(format!("build script `{}` failed: {}", script_path.display(), stderr.trim())));
    }

    let mut parsed = BuildScriptOutput::default();
    parsed.rerun_if_changed.push(fs::canonicalize(&script_path).unwrap_or(script_path));
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let trimmed = line.trim();
        let directive = trimmed
            .strip_prefix("cargo::")
            .or_else(|| trimmed.strip_prefix("cargo:"));
        if let Some(d) = directive {
            if let Some(cfg) = d.strip_prefix("rustc-cfg=") {
                parsed.cfgs.push(cfg.trim().to_string());
            } else if let Some(kv) = d.strip_prefix("rustc-env=") {
                if let Some((k, v)) = kv.split_once('=') {
                    parsed.envs.push((k.trim().to_string(), v.to_string()));
                }
            } else if let Some(lib) = d.strip_prefix("rustc-link-lib=") {
                parsed.link_libs.push(lib.trim().to_string());
            } else if let Some(search) = d.strip_prefix("rustc-link-search=") {
                parsed.link_search.push(search.trim().to_string());
            } else if let Some(p) = d.strip_prefix("rerun-if-changed=") {
                let full = pkg_dir.join(p.trim());
                parsed.rerun_if_changed.push(fs::canonicalize(&full).unwrap_or(full));
            }
        }
    }
    Ok((abs_out_dir, parsed))
}

fn populate_cargo_pkg_env(cfg: &mut CompileConfig, name: &str, version: &str, pkg_dir: &Path) {
    cfg.env_vars.insert("CARGO_PKG_NAME".into(), name.to_string());
    cfg.env_vars.insert("CARGO_PKG_VERSION".into(), version.to_string());
    let base_ver = version.split('-').next().unwrap_or(version);
    let pre = version.split_once('-').map(|(_, p)| p).unwrap_or("");
    let mut parts = base_ver.split('.');
    let major = parts.next().unwrap_or("0");
    let minor = parts.next().unwrap_or("0");
    let patch = parts.next().unwrap_or("0");
    cfg.env_vars.insert("CARGO_PKG_VERSION_MAJOR".into(), major.to_string());
    cfg.env_vars.insert("CARGO_PKG_VERSION_MINOR".into(), minor.to_string());
    cfg.env_vars.insert("CARGO_PKG_VERSION_PATCH".into(), patch.to_string());
    cfg.env_vars.insert("CARGO_PKG_VERSION_PRE".into(), pre.to_string());
    let abs_dir = fs::canonicalize(pkg_dir).unwrap_or_else(|_| pkg_dir.to_path_buf());
    cfg.env_vars.insert("CARGO_MANIFEST_DIR".into(), abs_dir.to_string_lossy().to_string());
}

/// Build a `CompileConfig` for a package (features + build.rs outputs + standard `CARGO_PKG_*` env vars).
fn prepare_compile_config(
    pkg_dir: &Path,
    manifest: &Manifest,
    flags: &BuildFlags,
    resolved_deps: &[ResolvedDep],
    target_root: &Path,
    is_test: bool,
) -> io::Result<(CompileConfig, Vec<PathBuf>)> {
    let mut cfg = CompileConfig::host_default();
    cfg.features = resolve_features(manifest, flags)?;
    for d in resolved_deps {
        for f in &d.features {
            cfg.features.insert(f.clone());
        }
    }
    if is_test {
        cfg.cfgs.insert("test".into());
    }
    populate_cargo_pkg_env(&mut cfg, &manifest.name, &manifest.version, pkg_dir);

    let mut extra_inputs = Vec::new();
    let manifest_file = pkg_dir.join("Blitz.toml");
    if manifest_file.is_file() {
        extra_inputs.push(fs::canonicalize(&manifest_file).unwrap_or(manifest_file));
    }
    if let Some(ref script) = manifest.build_script {
        let (out_dir, bso) = run_build_script(pkg_dir, manifest, script, target_root)?;
        cfg.env_vars.insert("OUT_DIR".into(), out_dir.to_string_lossy().to_string());
        for c in bso.cfgs { cfg.cfgs.insert(c); }
        for (k, v) in bso.envs { cfg.env_vars.insert(k, v); }
        extra_inputs.extend(bso.rerun_if_changed);
    }
    Ok((cfg, extra_inputs))
}

// ---------------------------------------------------------------------------
// Native Incremental Content-Addressed SHA-256 Build Cache
// ---------------------------------------------------------------------------

fn native_config_key(
    source: &Path,
    deps: &[(String, PathBuf)],
    config: &CompileConfig,
    optimize: bool,
) -> String {
    let mut buf = Vec::new();
    field(&mut buf, b"blitz-native-cache-v1");
    field(&mut buf, env!("CARGO_PKG_VERSION").as_bytes());
    field(&mut buf, config.target_os.as_bytes());
    field(&mut buf, config.target_arch.as_bytes());
    field(&mut buf, if optimize { b"opt1" } else { b"opt0" });
    let src_key = fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf());
    field(&mut buf, src_key.to_string_lossy().as_bytes());
    for (dn, dp) in deps {
        field(&mut buf, dn.as_bytes());
        let cp = fs::canonicalize(dp).unwrap_or_else(|_| dp.clone());
        field(&mut buf, cp.to_string_lossy().as_bytes());
    }
    let mut feats: Vec<&String> = config.features.iter().collect();
    feats.sort();
    for f in feats { field(&mut buf, b"feat"); field(&mut buf, f.as_bytes()); }
    let mut cfgs: Vec<&String> = config.cfgs.iter().collect();
    cfgs.sort();
    for c in cfgs { field(&mut buf, b"cfg"); field(&mut buf, c.as_bytes()); }
    let mut envs: Vec<(&String, &String)> = config.env_vars.iter().collect();
    envs.sort();
    for (k, v) in envs {
        field(&mut buf, b"env");
        field(&mut buf, k.as_bytes());
        field(&mut buf, v.as_bytes());
    }
    sha256_hex(&buf)
}

fn try_native_cache_hit(cache_dir: &Path, cfg_key: &str, output: &Path) -> bool {
    let meta_path = cache_dir.join(format!("{cfg_key}.meta"));
    let Ok(meta_text) = fs::read_to_string(&meta_path) else { return false; };
    let mut lines = meta_text.lines();
    let Some(artifact_hash) = lines.next().and_then(|l| l.strip_prefix("artifact=")) else { return false; };
    let artifact_path = cache_dir.join(format!("{artifact_hash}.bin"));
    if !artifact_path.is_file() { return false; }

    // Verify every recorded source/include/manifest/build-script input still matches its SHA-256.
    let mut checked = 0usize;
    for line in lines {
        let Some((expected_hash, path_str)) = line.split_once('\t') else { return false; };
        let Ok(bytes) = fs::read(path_str) else { return false; };
        if sha256_hex(&bytes) != expected_hash { return false; }
        checked += 1;
    }
    if checked == 0 { return false; }

    let Ok(bytes) = fs::read(&artifact_path) else { return false; };
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        if fs::create_dir_all(parent).is_err() { return false; }
    }
    write_executable_atomic(output, &bytes).is_ok()
}

fn store_native_cache(
    cache_dir: &Path,
    cfg_key: &str,
    loaded_files: &[PathBuf],
    extra_inputs: &[PathBuf],
    bytes: &[u8],
) {
    if fs::create_dir_all(cache_dir).is_err() { return; }
    let artifact_hash = sha256_hex(bytes);
    let artifact_path = cache_dir.join(format!("{artifact_hash}.bin"));
    if !artifact_path.is_file() {
        let _ = fs::write(&artifact_path, bytes);
    }
    let mut all_paths: Vec<PathBuf> = loaded_files.iter().chain(extra_inputs.iter()).cloned().collect();
    all_paths.sort();
    all_paths.dedup();
    let mut meta = format!("artifact={artifact_hash}\n");
    for p in all_paths {
        if let Ok(data) = fs::read(&p) {
            meta.push_str(&format!("{}\t{}\n", sha256_hex(&data), p.to_string_lossy()));
        }
    }
    let _ = fs::write(cache_dir.join(format!("{cfg_key}.meta")), meta);
}

/// Compile a Rust source file with Blitz's independent zero-linker native backend
/// into a host executable (`PE64` on Windows x86-64, `ELF` on Linux x86-64/ARM64).
pub fn compile_independent_native(source: &Path, output: &Path, optimize: bool) -> Result<(), String> {
    compile_independent_native_with_deps(source, &[], output, optimize)
}

pub fn compile_independent_native_with_deps(
    source: &Path,
    deps: &[(String, PathBuf)],
    output: &Path,
    optimize: bool,
) -> Result<(), String> {
    let _ = compile_independent_native_cached(
        source,
        deps,
        &CompileConfig::host_default(),
        &[],
        output,
        optimize,
        None,
    )?;
    Ok(())
}

/// Compile natively with full `CompileConfig` and optional incremental SHA-256 cache.
/// Returns `Ok(true)` on cache hit, `Ok(false)` on fresh native compile.
pub fn compile_independent_native_cached(
    source: &Path,
    deps: &[(String, PathBuf)],
    config: &CompileConfig,
    extra_inputs: &[PathBuf],
    output: &Path,
    optimize: bool,
    cache_dir: Option<&Path>,
) -> Result<bool, String> {
    let cfg_key = cache_dir.map(|_| native_config_key(source, deps, config, optimize));
    if let (Some(cdir), Some(key)) = (cache_dir, cfg_key.as_deref()) {
        if try_native_cache_hit(cdir, key, output) {
            return Ok(true);
        }
    }

    let (mut module, loaded_files) = crate::ir::compile_file_with_config(source, deps, config)?;
    if optimize {
        crate::optimizer::optimize(&mut module);
    }
    let bytes = if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        crate::native::pe_executable(&module)?
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        crate::native::executable(&module)?
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        crate::arm_codegen::executable(&module)?
    } else {
        return Err("independent native executable backend unavailable on this host".into());
    };
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    write_executable_atomic(output, &bytes)?;

    if let (Some(cdir), Some(key)) = (cache_dir, cfg_key.as_deref()) {
        store_native_cache(cdir, key, &loaded_files, extra_inputs, &bytes);
    }
    Ok(false)
}

fn write_executable_atomic(output: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut temp = output.to_path_buf();
    temp.set_extension(format!(
        "blitz-{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o755)
            .open(&temp)
            .map_err(|e| e.to_string())?;
        let res = f.write_all(bytes).and_then(|_| {
            drop(f);
            fs::rename(&temp, output)
        });
        if res.is_err() { let _ = fs::remove_file(&temp); }
        res.map_err(|e| e.to_string())
    }
    #[cfg(not(unix))]
    {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|e| e.to_string())?;
        let res = f.write_all(bytes).and_then(|_| {
            drop(f);
            if output.exists() { let _ = fs::remove_file(output); }
            fs::rename(&temp, output)
        });
        if res.is_err() { let _ = fs::remove_file(&temp); }
        res.map_err(|e| e.to_string())
    }
}

/// Instant native-first single-file runner: compiles in milliseconds via Blitz's
/// independent backend, falling back seamlessly to cached `rustc` when needed.
pub fn run_file_fast(source: &OsStr, args: &[OsString]) -> io::Result<u8> {
    let src_path = Path::new(source);
    let scratch_dir = std::env::temp_dir().join(format!(
        "blitz-fast-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir_all(&scratch_dir)?;
    let exe = scratch_dir.join(format!("program{}", std::env::consts::EXE_SUFFIX));
    let started = Instant::now();
    match compile_independent_native(src_path, &exe, true) {
        Ok(()) => {
            let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
            eprintln!("blitz: compiled natively in {elapsed_ms:.2} ms (independent backend)");
            let status = Command::new(&exe).args(args).status();
            let _ = fs::remove_dir_all(&scratch_dir);
            let status = status?;
            Ok(status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1))
        }
        Err(_) => {
            let _ = fs::remove_dir_all(&scratch_dir);
            eprintln!("blitz: falling back to cached rustc compatibility backend");
            crate::friendly::run_file(source, args)
        }
    }
}

/// Instant native-first single-file builder with automatic `rustc` fallback.
pub fn build_file_fast(source: &OsStr, args: &[OsString], release: bool) -> io::Result<ExitCode> {
    let src_path = Path::new(source);
    let output = match args {
        [] => {
            let stem = src_path.file_stem().ok_or_else(|| err("source has no file name"))?;
            let dir = PathBuf::from("target").join(if release { "release" } else { "debug" });
            fs::create_dir_all(&dir)?;
            let mut name = stem.to_owned();
            name.push(std::env::consts::EXE_SUFFIX);
            dir.join(name)
        }
        [flag, out] if flag == "-o" => PathBuf::from(out),
        _ => return Err(err("usage: blitz [--fast] build|release FILE.rs [-o OUTPUT]")),
    };
    let started = Instant::now();
    match compile_independent_native(src_path, &output, release) {
        Ok(()) => {
            let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
            eprintln!(
                "blitz: built {} in {elapsed_ms:.2} ms (independent native backend)",
                output.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        Err(_) => {
            eprintln!("blitz: falling back to rustc compatibility backend");
            let status = crate::friendly::build_file(source, args, release)?;
            Ok(ExitCode::from(status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1)))
        }
    }
}

/// Scaffold a new Blitz + Cargo compatible project (`blitz new <name> [--lib] [--blitz-only]`).
pub fn cmd_new(args: &[OsString]) -> io::Result<()> {
    let mut name: Option<String> = None;
    let mut is_lib = false;
    let mut blitz_only = false;
    for a in args {
        match a.to_str() {
            Some("--lib") => is_lib = true,
            Some("--bin") => is_lib = false,
            Some("--blitz-only") => blitz_only = true,
            Some(s) if !s.starts_with('-') && name.is_none() => name = Some(s.to_string()),
            _ => return Err(err("usage: blitz new <name> [--bin|--lib] [--blitz-only]")),
        }
    }
    let dir_str = name.ok_or_else(|| err("usage: blitz new <name> [--bin|--lib] [--blitz-only]"))?;
    let dir = PathBuf::from(&dir_str);
    let pkg_name = dir
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| err("invalid project directory name"))?
        .to_string();
    if !valid_pkg_name(&pkg_name) {
        return Err(err(format!("invalid package name '{pkg_name}'")));
    }
    if dir.exists() && fs::read_dir(&dir)?.next().is_some() {
        return Err(err(format!("destination '{}' already exists and is not empty", dir.display())));
    }
    scaffold_project(&dir, &pkg_name, is_lib, blitz_only)?;
    println!("blitz: created {} package `{pkg_name}` at {}", if is_lib { "library" } else { "binary" }, dir.display());
    Ok(())
}

/// Initialize a Blitz project in the current directory (`blitz init [--lib] [--blitz-only]`).
pub fn cmd_init(args: &[OsString]) -> io::Result<()> {
    let mut is_lib = false;
    let mut blitz_only = false;
    for a in args {
        match a.to_str() {
            Some("--lib") => is_lib = true,
            Some("--bin") => is_lib = false,
            Some("--blitz-only") => blitz_only = true,
            _ => return Err(err("usage: blitz init [--bin|--lib] [--blitz-only]")),
        }
    }
    let dir = std::env::current_dir()?;
    let pkg_name = dir
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| valid_pkg_name(s))
        .unwrap_or("blitz_app")
        .to_string();
    if dir.join("Blitz.toml").exists() {
        return Err(err("Blitz.toml already exists in this directory"));
    }
    scaffold_project(&dir, &pkg_name, is_lib, blitz_only)?;
    println!("blitz: initialized {} package `{pkg_name}`", if is_lib { "library" } else { "binary" });
    Ok(())
}

fn find_manifest_in_cwd() -> io::Result<PathBuf> {
    let blitz = PathBuf::from("Blitz.toml");
    if blitz.is_file() {
        return Ok(blitz);
    }
    let cargo = PathBuf::from("Cargo.toml");
    if cargo.is_file() {
        return Ok(cargo);
    }
    Err(err("no Blitz.toml or Cargo.toml found in current directory"))
}

/// Add or update a dependency in `[dependencies]` of `Blitz.toml` or `Cargo.toml`.
/// Usage: `blitz add <crate[@ver]> [--path <p>] [--git <url>] [--rev <r>] [--features f1,f2] [--workspace]`
pub fn cmd_add(args: &[OsString]) -> io::Result<()> {
    let mut spec_arg: Option<String> = None;
    let mut path_arg: Option<String> = None;
    let mut git_arg: Option<String> = None;
    let mut rev_arg: Option<String> = None;
    let mut ver_arg: Option<String> = None;
    let mut features: Vec<String> = Vec::new();
    let mut workspace = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].to_str() {
            Some("--path") if i + 1 < args.len() => {
                path_arg = Some(args[i + 1].to_string_lossy().into_owned());
                i += 2;
            }
            Some("--git") if i + 1 < args.len() => {
                git_arg = Some(args[i + 1].to_string_lossy().into_owned());
                i += 2;
            }
            Some("--rev" | "--tag" | "--branch") if i + 1 < args.len() => {
                rev_arg = Some(args[i + 1].to_string_lossy().into_owned());
                i += 2;
            }
            Some("--version") if i + 1 < args.len() => {
                ver_arg = Some(args[i + 1].to_string_lossy().into_owned());
                i += 2;
            }
            Some("--features" | "-F") if i + 1 < args.len() => {
                for f in args[i + 1].to_string_lossy().split([',', ' ']) {
                    let t = f.trim();
                    if !t.is_empty() {
                        features.push(t.to_string());
                    }
                }
                i += 2;
            }
            Some("--workspace") => {
                workspace = true;
                i += 1;
            }
            Some(s) if !s.starts_with('-') && spec_arg.is_none() => {
                spec_arg = Some(s.to_string());
                i += 1;
            }
            _ => {
                return Err(err(
                    "usage: blitz add <crate[@ver]> [--path <p>] [--git <url>] [--rev <r>] [--features f1,f2] [--workspace]",
                ));
            }
        }
    }
    let raw_spec = spec_arg.ok_or_else(|| {
        err("usage: blitz add <crate[@ver]> [--path <p>] [--git <url>] [--rev <r>] [--features f1,f2] [--workspace]")
    })?;
    let (pkg_name, at_ver) = match raw_spec.split_once('@') {
        Some((n, v)) => (n.to_string(), Some(v.to_string())),
        None => (raw_spec, None),
    };
    if !valid_pkg_name(&pkg_name) {
        return Err(err(format!("invalid crate name '{pkg_name}'")));
    }
    let version = ver_arg.or(at_ver);
    let feat_str = if features.is_empty() {
        None
    } else {
        let quoted: Vec<String> = features.iter().map(|f| format!("\"{f}\"")).collect();
        Some(format!("features = [{}]", quoted.join(", ")))
    };

    let entry_line = if workspace {
        let mut fields = vec!["workspace = true".to_string()];
        if let Some(fs) = feat_str {
            fields.push(fs);
        }
        format!("{pkg_name} = {{ {} }}", fields.join(", "))
    } else if let Some(p) = path_arg {
        let norm = p.replace('\\', "/");
        let mut fields = vec![format!("path = \"{norm}\"")];
        if let Some(fs) = feat_str {
            fields.push(fs);
        }
        format!("{pkg_name} = {{ {} }}", fields.join(", "))
    } else if let Some(g) = git_arg {
        let mut fields = vec![format!("git = \"{g}\"")];
        if let Some(r) = rev_arg {
            fields.push(format!("rev = \"{r}\""));
        }
        if let Some(fs) = feat_str {
            fields.push(fs);
        }
        format!("{pkg_name} = {{ {} }}", fields.join(", "))
    } else {
        let ver = version.unwrap_or_else(|| "*".to_string());
        if let Some(fs) = feat_str {
            format!("{pkg_name} = {{ version = \"{ver}\", {fs} }}")
        } else {
            format!("{pkg_name} = \"{ver}\"")
        }
    };

    let manifest_path = find_manifest_in_cwd()?;
    let text = fs::read_to_string(&manifest_path)?;
    let had_crlf = text.contains("\r\n");
    let nl = if had_crlf { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();

    let mut dep_sec_start: Option<usize> = None;
    let mut dep_sec_end: usize = lines.len();
    let mut existing_idx: Option<usize> = None;
    let mut section = String::new();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let sec = if trimmed.starts_with("[[") && trimmed.ends_with("]]") {
                format!("[{}]", trimmed[2..trimmed.len() - 2].trim())
            } else {
                trimmed[1..trimmed.len() - 1].trim().to_string()
            };
            if section == "dependencies" && dep_sec_end == lines.len() {
                dep_sec_end = idx;
            }
            section = sec;
            if section == "dependencies" && dep_sec_start.is_none() {
                dep_sec_start = Some(idx);
            }
            continue;
        }
        if section == "dependencies" {
            if let Some((k, _)) = trimmed.split_once('=') {
                if k.trim() == pkg_name {
                    existing_idx = Some(idx);
                }
            }
        }
    }

    if let Some(idx) = existing_idx {
        lines[idx] = entry_line;
    } else if let Some(start) = dep_sec_start {
        let mut insert_at = dep_sec_end;
        while insert_at > start + 1 && lines[insert_at - 1].trim().is_empty() {
            insert_at -= 1;
        }
        lines.insert(insert_at, entry_line);
    } else {
        if !lines.is_empty() && !lines.last().unwrap().trim().is_empty() {
            lines.push(String::new());
        }
        lines.push("[dependencies]".to_string());
        lines.push(entry_line);
    }

    let mut out = lines.join(nl);
    out.push_str(nl);
    fs::write(&manifest_path, out)?;
    println!("blitz: added dependency `{pkg_name}` to {}", manifest_path.display());
    Ok(())
}

/// Remove a dependency from `[dependencies]` of `Blitz.toml` or `Cargo.toml`.
/// Usage: `blitz remove <crate>`
pub fn cmd_remove(args: &[OsString]) -> io::Result<()> {
    if args.len() != 1 {
        return Err(err("usage: blitz remove <crate>"));
    }
    let pkg_name = args[0].to_string_lossy().into_owned();
    if !valid_pkg_name(&pkg_name) {
        return Err(err(format!("invalid crate name '{pkg_name}'")));
    }
    let manifest_path = find_manifest_in_cwd()?;
    let text = fs::read_to_string(&manifest_path)?;
    let had_crlf = text.contains("\r\n");
    let nl = if had_crlf { "\r\n" } else { "\n" };

    let mut section = String::new();
    let mut removed = false;
    let mut new_lines = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = if trimmed.starts_with("[[") && trimmed.ends_with("]]") {
                format!("[{}]", trimmed[2..trimmed.len() - 2].trim())
            } else {
                trimmed[1..trimmed.len() - 1].trim().to_string()
            };
            new_lines.push(line.to_string());
            continue;
        }
        if section == "dependencies" {
            if let Some((k, _)) = trimmed.split_once('=') {
                if k.trim() == pkg_name {
                    removed = true;
                    continue;
                }
            }
        }
        new_lines.push(line.to_string());
    }
    if !removed {
        return Err(err(format!(
            "dependency `{pkg_name}` not found in {}",
            manifest_path.display()
        )));
    }
    let mut out = new_lines.join(nl);
    out.push_str(nl);
    fs::write(&manifest_path, out)?;
    println!("blitz: removed dependency `{pkg_name}` from {}", manifest_path.display());
    Ok(())
}

fn scaffold_project(dir: &Path, pkg_name: &str, is_lib: bool, blitz_only: bool) -> io::Result<()> {
    fs::create_dir_all(dir.join("src"))?;
    let entry = if is_lib { "src/lib.rs" } else { "src/main.rs" };
    let blitz_toml = format!(
        "[package]\nname = \"{pkg_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\nentry = \"{entry}\"\nbackend = \"auto\"\n"
    );
    fs::write(dir.join("Blitz.toml"), blitz_toml)?;
    if !blitz_only && !dir.join("Cargo.toml").exists() {
        let cargo_toml = format!(
            "[package]\nname = \"{pkg_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n"
        );
        fs::write(dir.join("Cargo.toml"), cargo_toml)?;
    }
    if !dir.join(".gitignore").exists() {
        fs::write(dir.join(".gitignore"), "/target\n/.blitz-cache\n/.blitz-graph\n/dist\n")?;
    }
    let src_file = dir.join(entry);
    if !src_file.exists() {
        if is_lib {
            fs::write(&src_file, "pub fn add(left: i32, right: i32) -> i32 {\n    left + right\n}\n")?;
        } else {
            fs::write(
                &src_file,
                "fn main() {\n    println!(\"Hello, {}!\", \"Blitz\");\n}\n",
            )?;
        }
    }
    Ok(())
}

fn is_dep_proc_macro(dep_entry: &Path) -> bool {
    let Some(dir) = dep_entry.parent().and_then(|p| p.parent()) else { return false; };
    for name in ["Cargo.toml", "Blitz.toml"] {
        let mp = dir.join(name);
        if mp.is_file() {
            if let Ok(m) = parse_manifest(&mp) {
                return m.is_proc_macro;
            }
        }
    }
    false
}

fn build_proc_macro_runner(
    dep_entry: &Path,
    crate_name: &str,
    target_root: &Path,
) -> io::Result<(PathBuf, Vec<crate::frontend::ProcMacroDecl>)> {
    let mut pm_cfg = CompileConfig::host_default();
    pm_cfg.base_dir = dep_entry.parent().map(Path::to_path_buf);
    let pkg_dir = dep_entry.parent().and_then(|p| if p.ends_with("src") { p.parent() } else { Some(p) }).unwrap_or(Path::new("."));
    let pm_manifest = pkg_dir.join("Cargo.toml");
    let (pm_name, pm_ver) = if pm_manifest.is_file() {
        parse_manifest(&pm_manifest).map(|m| (m.name, m.version)).unwrap_or_else(|_| (crate_name.to_string(), "0.0.0".to_string()))
    } else {
        (crate_name.to_string(), "0.0.0".to_string())
    };
    populate_cargo_pkg_env(&mut pm_cfg, &pm_name, &pm_ver, pkg_dir);
    let src = fs::read_to_string(dep_entry)?;
    let prog = crate::frontend::parse_program_with_config(&src, &pm_cfg).map_err(err)?;
    let pm_dir = target_root.join("blitz").join("proc_macros");
    fs::create_dir_all(&pm_dir)?;
    let runner_src = pm_dir.join(format!("{crate_name}_runner.rs"));
    let runner_exe = pm_dir.join(format!("{crate_name}{}", std::env::consts::EXE_SUFFIX));

    let mut dispatch = String::new();
    for decl in &prog.proc_macros {
        let key = match &decl.kind {
            crate::frontend::ProcMacroKind::Func => decl.fn_name.clone(),
            crate::frontend::ProcMacroKind::Derive(d) => format!("derive:{d}"),
            crate::frontend::ProcMacroKind::Attribute => format!("attr:{}", decl.fn_name),
        };
        let call = match &decl.kind {
            crate::frontend::ProcMacroKind::Attribute => {
                format!("{}(TokenStream::from_str(\"\").unwrap(), TokenStream::from_str(inp.as_str()).unwrap())", decl.fn_name)
            }
            _ => format!("{}(TokenStream::from_str(inp.as_str()).unwrap())", decl.fn_name),
        };
        dispatch.push_str(&format!(
            "    if kind == \"{key}\" {{ let out = {call}; print!(\"{{}}\", out.to_string()); return; }}\n"
        ));
    }
    let full_src = format!(
        "{src}\nfn main() {{\n    let kind = env::arg(1usize).unwrap();\n    let path = env::arg(2usize).unwrap();\n    let inp = fs::read_to_string(path.as_str()).unwrap();\n{dispatch}}}\n"
    );
    fs::write(&runner_src, &full_src)?;
    let _ = compile_independent_native_cached(&runner_src, &[], &pm_cfg, &[], &runner_exe, false, None).map_err(err)?;
    Ok((runner_exe, prog.proc_macros))
}

fn invoke_proc_macro(runner: &Path, key: &str, input: &str, tmp_dir: &Path, idx: usize) -> io::Result<String> {
    let inp_file = tmp_dir.join(format!("pm_in_{idx}.rs"));
    fs::write(&inp_file, input)?;
    let out = Command::new(runner).arg(key).arg(&inp_file).output()?;
    if !out.status.success() {
        return Err(err(format!("proc-macro `{key}` failed: {}", String::from_utf8_lossy(&out.stderr))));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn find_matching_delim(s: &str, open_idx: usize, open: u8, close: u8) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = open_idx;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' { i += 2; continue; }
                if bytes[i] == b'"' { i += 1; break; }
                i += 1;
            }
            continue;
        }
        if bytes[i] == open { depth += 1; }
        else if bytes[i] == close {
            depth -= 1;
            if depth == 0 { return Some(i); }
        }
        i += 1;
    }
    None
}

fn maybe_expand_proc_macros(
    entry_path: &Path,
    resolved_deps: &[ResolvedDep],
    target_root: &Path,
) -> io::Result<Option<PathBuf>> {
    let pm_deps: Vec<&ResolvedDep> = resolved_deps.iter().filter(|d| is_dep_proc_macro(&d.entry)).collect();
    if pm_deps.is_empty() {
        return Ok(None);
    }
    let pm_crate_names: Vec<String> = pm_deps.iter().map(|d| d.crate_name.clone()).collect();
    let mut runners = Vec::new();
    for d in pm_deps {
        runners.push(build_proc_macro_runner(&d.entry, &d.crate_name, target_root)?);
    }
    let mut src = fs::read_to_string(entry_path)?;
    for cname in &pm_crate_names {
        let prefix = format!("use {cname}");
        let mut filtered = String::with_capacity(src.len());
        for line in src.lines() {
            let t = line.trim_start();
            if t.starts_with(&prefix) && t[prefix.len()..].starts_with([':', ';', ' ']) {
                continue;
            }
            filtered.push_str(line);
            filtered.push('\n');
        }
        src = filtered;
    }
    let pm_dir = target_root.join("blitz").join("proc_macros");
    fs::create_dir_all(&pm_dir)?;
    let mut counter = 0usize;

    // 1. Expand #[derive(CustomDerive)]
    for (runner, decls) in &runners {
        for decl in decls {
            if let crate::frontend::ProcMacroKind::Derive(dname) = &decl.kind {
                let pat = format!("#[derive({dname})]");
                while let Some(pos) = src.find(&pat) {
                    let after = &src[pos + pat.len()..];
                    if let Some(brace_rel) = after.find('{') {
                        let brace_abs = pos + pat.len() + brace_rel;
                        if let Some(end_brace) = find_matching_delim(&src, brace_abs, b'{', b'}') {
                            let item = &src[pos + pat.len()..=end_brace];
                            counter += 1;
                            let generated = invoke_proc_macro(runner, &format!("derive:{dname}"), item.trim(), &pm_dir, counter)?;
                            let mut next = String::with_capacity(src.len() + generated.len());
                            next.push_str(&src[..pos]);
                            next.push_str(item);
                            next.push('\n');
                            next.push_str(&generated);
                            next.push_str(&src[end_brace + 1..]);
                            src = next;
                            continue;
                        }
                    }
                    break;
                }
            }
        }
    }

    // 2. Expand #[attr_macro]
    for (runner, decls) in &runners {
        for decl in decls {
            if matches!(decl.kind, crate::frontend::ProcMacroKind::Attribute) {
                let pat = format!("#[{}]", decl.fn_name);
                while let Some(pos) = src.find(&pat) {
                    let after = &src[pos + pat.len()..];
                    if let Some(brace_rel) = after.find('{') {
                        let brace_abs = pos + pat.len() + brace_rel;
                        if let Some(end_brace) = find_matching_delim(&src, brace_abs, b'{', b'}') {
                            let item = &src[pos + pat.len()..=end_brace];
                            counter += 1;
                            let generated = invoke_proc_macro(runner, &format!("attr:{}", decl.fn_name), item.trim(), &pm_dir, counter)?;
                            let mut next = String::with_capacity(src.len() + generated.len());
                            next.push_str(&src[..pos]);
                            next.push_str(&generated);
                            next.push_str(&src[end_brace + 1..]);
                            src = next;
                            continue;
                        }
                    }
                    break;
                }
            }
        }
    }

    // 3. Expand func_macro!(...) / func_macro! { ... }
    for (runner, decls) in &runners {
        for decl in decls {
            if matches!(decl.kind, crate::frontend::ProcMacroKind::Func) {
                for (open, close, _suffix) in [('(', ')', ");"), ('(', ')', ")"), ('{', '}', "}")] {
                    let pat = format!("{}!{open}", decl.fn_name);
                    while let Some(pos) = src.find(&pat) {
                        let open_abs = pos + decl.fn_name.len() + 1;
                        if let Some(close_abs) = find_matching_delim(&src, open_abs, open as u8, close as u8) {
                            let inner = &src[open_abs + 1..close_abs];
                            counter += 1;
                            let generated = invoke_proc_macro(runner, &decl.fn_name, inner.trim(), &pm_dir, counter)?;
                            let trimmed_gen = generated.trim_end();
                            let eat_semi = (trimmed_gen.ends_with('}') || trimmed_gen.ends_with(';'))
                                && src[close_abs + 1..].starts_with(';');
                            let end_eat = if eat_semi {
                                close_abs + 2
                            } else {
                                close_abs + 1
                            };
                            let mut next = String::with_capacity(src.len() + generated.len());
                            next.push_str(&src[..pos]);
                            next.push_str(&generated);
                            next.push_str(&src[end_eat..]);
                            src = next;
                            continue;
                        }
                        break;
                    }
                }
            }
        }
    }

    let expanded_path = pm_dir.join(
        entry_path.file_name().unwrap_or_else(|| OsStr::new("expanded.rs")),
    );
    fs::write(&expanded_path, src)?;
    Ok(Some(expanded_path))
}

fn run_single_package_action(
    pkg_dir: &Path,
    target_root: &Path,
    manifest: &Manifest,
    action: &str,
    flags: &BuildFlags,
) -> io::Result<ExitCode> {
    let (resolved_deps, _lock) = crate::registry::resolve_project_deps(
        pkg_dir,
        &manifest.name,
        &manifest.version,
        &manifest.dep_specs,
        flags.locked,
        flags.offline,
    )?;
    let dep_entries: Vec<(String, PathBuf)> = resolved_deps
        .iter()
        .map(|d| (d.crate_name.clone(), d.entry.clone()))
        .collect();

    match action {
        "tree" => {
            print!("{}", crate::registry::format_dep_tree(&manifest.name, &manifest.version, &resolved_deps));
            Ok(ExitCode::SUCCESS)
        }
        "lock" => {
            eprintln!("blitz: locked `{}` ({} dependencies)", manifest.name, resolved_deps.len());
            Ok(ExitCode::SUCCESS)
        }
        "update" => {
            let (fresh, _) = crate::registry::resolve_project_deps(
                pkg_dir,
                &manifest.name,
                &manifest.version,
                &manifest.dep_specs,
                false,
                flags.offline,
            )?;
            eprintln!("blitz: updated Blitz.lock for `{}` ({} dependencies)", manifest.name, fresh.len());
            Ok(ExitCode::SUCCESS)
        }
        "check" => {
            let started = Instant::now();
            let (cfg, _extra) = prepare_compile_config(pkg_dir, manifest, flags, &resolved_deps, target_root, false)?;
            let entry_path = pkg_dir.join(&manifest.entry);
            match crate::ir::compile_file_with_config(&entry_path, &dep_entries, &cfg) {
                Ok((m, _)) => {
                    let ms = started.elapsed().as_secs_f64() * 1000.0;
                    eprintln!(
                        "blitz: checked `{}` ({} procedures) in {ms:.2} ms (independent frontend)",
                        manifest.name,
                        m.procedures.len()
                    );
                    Ok(ExitCode::SUCCESS)
                }
                Err(e) if manifest.backend == "native" => {
                    eprintln!("blitz: check failed: {e}");
                    Ok(ExitCode::FAILURE)
                }
                Err(_) => {
                    let scratch = std::env::temp_dir().join(format!("blitz-check-{}.rmeta", std::process::id()));
                    let status = crate::backend::command(&crate::backend::compiler())?
                        .arg(&entry_path)
                        .args(["--emit=metadata", "-o"])
                        .arg(&scratch)
                        .status()?;
                    let _ = fs::remove_file(&scratch);
                    Ok(ExitCode::from(status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1)))
                }
            }
        }
        "build" | "release" => {
            let release = action == "release" || flags.release;
            let (cfg, extra_inputs) = prepare_compile_config(pkg_dir, manifest, flags, &resolved_deps, target_root, false)?;
            let out_dir = target_root.join(if release { "release" } else { "debug" });
            let cache_dir = target_root.join("blitz").join("cache");
            let mut target_deps = dep_entries.clone();
            let lib_rs = pkg_dir.join("src").join("lib.rs");
            if lib_rs.is_file() {
                let crate_ident = manifest.name.replace('-', "_");
                if !target_deps.iter().any(|(n, _)| n == &crate_ident) {
                    target_deps.push((crate_ident, lib_rs));
                }
            }
            if flags.examples {
                let ex_dir = pkg_dir.join("examples");
                if !ex_dir.is_dir() {
                    return Err(err("no examples/ directory found in package"));
                }
                let mut ex_files: Vec<PathBuf> = fs::read_dir(&ex_dir)?
                    .filter_map(|e| e.ok().map(|x| x.path()))
                    .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "rs"))
                    .collect();
                ex_files.sort();
                let ex_out = out_dir.join("examples");
                fs::create_dir_all(&ex_out)?;
                for ex in ex_files {
                    let stem = ex.file_stem().and_then(|s| s.to_str()).unwrap_or("example");
                    let bin = ex_out.join(format!("{stem}{}", std::env::consts::EXE_SUFFIX));
                    let started = Instant::now();
                    let hit = compile_independent_native_cached(&ex, &target_deps, &cfg, &extra_inputs, &bin, release, Some(&cache_dir)).map_err(err)?;
                    let ms = started.elapsed().as_secs_f64() * 1000.0;
                    eprintln!("blitz: built example `{stem}` -> {} in {ms:.2} ms ({})", bin.display(), if hit { "cached" } else { "native" });
                }
                return Ok(ExitCode::SUCCESS);
            }
            if let Some(ref ex_name) = flags.example {
                let ex_path = pkg_dir.join("examples").join(format!("{ex_name}.rs"));
                if !ex_path.is_file() {
                    return Err(err(format!("example `{ex_name}` not found at {}", ex_path.display())));
                }
                let ex_out = out_dir.join("examples");
                fs::create_dir_all(&ex_out)?;
                let bin = ex_out.join(format!("{ex_name}{}", std::env::consts::EXE_SUFFIX));
                let started = Instant::now();
                let hit = compile_independent_native_cached(&ex_path, &target_deps, &cfg, &extra_inputs, &bin, release, Some(&cache_dir)).map_err(err)?;
                let ms = started.elapsed().as_secs_f64() * 1000.0;
                eprintln!("blitz: built example `{ex_name}` -> {} in {ms:.2} ms ({})", bin.display(), if hit { "cached" } else { "native" });
                return Ok(ExitCode::SUCCESS);
            }
            let (entry_path, bin_stem, is_lib, use_deps) = if let Some(ref bname) = flags.bin {
                let found = manifest.bins.iter().find(|(n, _)| n == bname).map(|(_, p)| pkg_dir.join(p))
                    .or_else(|| {
                        let p = pkg_dir.join("src").join("bin").join(format!("{bname}.rs"));
                        p.is_file().then_some(p)
                    })
                    .or_else(|| if manifest.name == *bname { Some(pkg_dir.join(&manifest.entry)) } else { None })
                    .ok_or_else(|| err(format!("binary target `{bname}` not found")))?;
                (found, bname.clone(), false, target_deps)
            } else {
                let ep = pkg_dir.join(&manifest.entry);
                let lib = manifest.entry.file_name().is_some_and(|n| n == "lib.rs");
                (ep, manifest.name.clone(), lib, dep_entries.clone())
            };
            if manifest.is_proc_macro {
                let (runner, decls) = build_proc_macro_runner(&entry_path, &manifest.name.replace('-', "_"), target_root)?;
                eprintln!("blitz: built proc-macro `{}` ({} exports) -> {}", manifest.name, decls.len(), runner.display());
                return Ok(ExitCode::SUCCESS);
            }
            let entry_path = maybe_expand_proc_macros(&entry_path, &resolved_deps, target_root)?.unwrap_or(entry_path);
            let use_deps: Vec<(String, PathBuf)> = use_deps.into_iter().filter(|(_, p)| !is_dep_proc_macro(p)).collect();
            if is_lib {
                let started = Instant::now();
                let (mut m, _) = crate::ir::compile_file_with_config(&entry_path, &use_deps, &cfg).map_err(err)?;
                if release { crate::optimizer::optimize(&mut m); }
                fs::create_dir_all(&out_dir)?;
                let ar_ext = if cfg!(target_os = "windows") { "lib" } else { "a" };
                let lib_path = out_dir.join(format!("lib{}.{ar_ext}", manifest.name.replace('-', "_")));
                let ar_bytes = crate::native::static_archive(&m, cfg!(target_os = "windows")).map_err(err)?;
                fs::write(&lib_path, ar_bytes)?;
                let ms = started.elapsed().as_secs_f64() * 1000.0;
                eprintln!(
                    "blitz: built library `{}` -> {} in {ms:.2} ms (independent native backend)",
                    manifest.name,
                    lib_path.display()
                );
                return Ok(ExitCode::SUCCESS);
            }
            fs::create_dir_all(&out_dir)?;
            let bin = out_dir.join(format!("{bin_stem}{}", std::env::consts::EXE_SUFFIX));
            let started = Instant::now();
            if manifest.backend != "rustc" {
                match compile_independent_native_cached(
                    &entry_path,
                    &use_deps,
                    &cfg,
                    &extra_inputs,
                    &bin,
                    release,
                    Some(&cache_dir),
                ) {
                    Ok(hit) => {
                        let ms = started.elapsed().as_secs_f64() * 1000.0;
                        let tag = if hit { "cached native hit" } else { "independent native backend" };
                        eprintln!(
                            "blitz: built `{bin_stem}` -> {} in {ms:.2} ms ({tag})",
                            bin.display()
                        );
                        return Ok(ExitCode::SUCCESS);
                    }
                    Err(e) if manifest.backend == "native" => {
                        eprintln!("blitz: native build failed: {e}");
                        return Ok(ExitCode::FAILURE);
                    }
                    Err(_) => {}
                }
            }
            let status = crate::friendly::build_file(
                entry_path.as_os_str(),
                &["-o".into(), bin.into_os_string()],
                release,
            )?;
            Ok(ExitCode::from(status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1)))
        }
        "run" => {
            let release = flags.release;
            let out_dir = target_root.join(if release { "release" } else { "debug" });
            let cache_dir = target_root.join("blitz").join("cache");
            let (cfg, extra_inputs) = prepare_compile_config(pkg_dir, manifest, flags, &resolved_deps, target_root, false)?;
            let mut target_deps = dep_entries.clone();
            let lib_rs = pkg_dir.join("src").join("lib.rs");
            if lib_rs.is_file() {
                let crate_ident = manifest.name.replace('-', "_");
                if !target_deps.iter().any(|(n, _)| n == &crate_ident) {
                    target_deps.push((crate_ident, lib_rs));
                }
            }
            let (entry_path, bin, use_deps, label) = if let Some(ref ex_name) = flags.example {
                let ep = pkg_dir.join("examples").join(format!("{ex_name}.rs"));
                if !ep.is_file() {
                    return Err(err(format!("example `{ex_name}` not found at {}", ep.display())));
                }
                let ex_out = out_dir.join("examples");
                fs::create_dir_all(&ex_out)?;
                (ep, ex_out.join(format!("{ex_name}{}", std::env::consts::EXE_SUFFIX)), target_deps, ex_name.clone())
            } else if let Some(ref bname) = flags.bin {
                let ep = manifest.bins.iter().find(|(n, _)| n == bname).map(|(_, p)| pkg_dir.join(p))
                    .or_else(|| {
                        let p = pkg_dir.join("src").join("bin").join(format!("{bname}.rs"));
                        p.is_file().then_some(p)
                    })
                    .or_else(|| if manifest.name == *bname { Some(pkg_dir.join(&manifest.entry)) } else { None })
                    .ok_or_else(|| err(format!("binary target `{bname}` not found")))?;
                fs::create_dir_all(&out_dir)?;
                (ep, out_dir.join(format!("{bname}{}", std::env::consts::EXE_SUFFIX)), target_deps, bname.clone())
            } else {
                fs::create_dir_all(&out_dir)?;
                (pkg_dir.join(&manifest.entry), out_dir.join(format!("{}{}", manifest.name, std::env::consts::EXE_SUFFIX)), dep_entries.clone(), manifest.name.clone())
            };
            let entry_path = maybe_expand_proc_macros(&entry_path, &resolved_deps, target_root)?.unwrap_or(entry_path);
            let use_deps: Vec<(String, PathBuf)> = use_deps.into_iter().filter(|(_, p)| !is_dep_proc_macro(p)).collect();
            let started = Instant::now();
            let mut built_natively = false;
            if manifest.backend != "rustc" {
                match compile_independent_native_cached(
                    &entry_path,
                    &use_deps,
                    &cfg,
                    &extra_inputs,
                    &bin,
                    release,
                    Some(&cache_dir),
                ) {
                    Ok(hit) => {
                        let ms = started.elapsed().as_secs_f64() * 1000.0;
                        let tag = if hit { "cached native hit" } else { "natively" };
                        eprintln!("blitz: compiled `{label}` {tag} in {ms:.2} ms");
                        built_natively = true;
                    }
                    Err(err_msg) if manifest.backend == "native" => {
                        eprintln!("blitz: native build failed: {err_msg}");
                        return Ok(ExitCode::FAILURE);
                    }
                    Err(_) => {}
                }
            }
            if !built_natively {
                let status = crate::friendly::build_file(
                    entry_path.as_os_str(),
                    &["-o".into(), bin.clone().into_os_string()],
                    release,
                )?;
                if !status.success() {
                    return Ok(ExitCode::from(status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1)));
                }
            }
            let status = Command::new(&bin).args(&flags.prog_args).status()?;
            Ok(ExitCode::from(status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1)))
        }
        "test" => {
            let entry_path = pkg_dir.join(&manifest.entry);
            let (cfg, _extra) = prepare_compile_config(pkg_dir, manifest, flags, &resolved_deps, target_root, true)?;
            if flags.doc {
                let mut doc_files = Vec::new();
                let src_dir = pkg_dir.join("src");
                if src_dir.is_dir() {
                    for ent in fs::read_dir(&src_dir)? {
                        let p = ent?.path();
                        if p.is_file() && p.extension().is_some_and(|e| e == "rs") {
                            doc_files.push(p);
                        }
                    }
                    doc_files.sort();
                } else if entry_path.is_file() {
                    doc_files.push(entry_path);
                }
                let mut dt_deps = dep_entries.clone();
                let lib_rs = pkg_dir.join("src").join("lib.rs");
                if lib_rs.is_file() {
                    let crate_ident = manifest.name.replace('-', "_");
                    if !dt_deps.iter().any(|(n, _)| n == &crate_ident) {
                        dt_deps.push((crate_ident, lib_rs));
                    }
                }
                return crate::devtools::run_doctests(&doc_files, &dt_deps, &cfg);
            }
            if entry_path.is_file() {
                let test_entry = maybe_expand_proc_macros(&entry_path, &resolved_deps, target_root)?.unwrap_or(entry_path.clone());
                let mut rt_deps: Vec<(String, PathBuf)> = dep_entries.iter().filter(|(_, p)| !is_dep_proc_macro(p)).cloned().collect();
                for (dn, dp) in &manifest.dev_dependencies {
                    if !rt_deps.iter().any(|(n, _)| n == dn) {
                        rt_deps.push((dn.clone(), dp.clone()));
                    }
                }
                let code = run_native_tests_with_config(&test_entry, &rt_deps, &cfg, flags.filter.as_deref())?;
                if code != ExitCode::SUCCESS {
                    return Ok(code);
                }
            }
            let tests_dir = pkg_dir.join("tests");
            if tests_dir.is_dir() {
                let mut integration_files: Vec<PathBuf> = Vec::new();
                for ent in fs::read_dir(&tests_dir)? {
                    let p = ent?.path();
                    if p.is_file() && p.extension().is_some_and(|e| e == "rs") {
                        integration_files.push(p);
                    }
                }
                integration_files.sort();
                let mut it_deps = dep_entries.clone();
                for (dn, dp) in &manifest.dev_dependencies {
                    if !it_deps.iter().any(|(n, _)| n == dn) {
                        it_deps.push((dn.clone(), dp.clone()));
                    }
                }
                let lib_rs = pkg_dir.join("src").join("lib.rs");
                if lib_rs.is_file() {
                    let crate_ident = manifest.name.replace('-', "_");
                    if !it_deps.iter().any(|(n, _)| n == &crate_ident) {
                        it_deps.push((crate_ident, lib_rs));
                    }
                }
                for it_file in integration_files {
                    eprintln!("blitz: running integration test {}", it_file.display());
                    let code = run_native_tests_with_config(&it_file, &it_deps, &cfg, flags.filter.as_deref())?;
                    if code != ExitCode::SUCCESS {
                        return Ok(code);
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        _ => Ok(ExitCode::FAILURE),
    }
}

/// Topologically order workspace members so library dependencies build before binaries.
fn order_workspace_members(ws_dir: &Path, members: &[String]) -> io::Result<Vec<(PathBuf, Manifest)>> {
    let mut loaded = Vec::<(PathBuf, Manifest)>::new();
    let mut name_to_idx = HashMap::<String, usize>::new();
    for mrel in members {
        let mdir = ws_dir.join(mrel);
        let mpath = if mdir.join("Blitz.toml").is_file() {
            mdir.join("Blitz.toml")
        } else {
            mdir.join("Cargo.toml")
        };
        if !mpath.is_file() {
            return Err(err(format!("workspace member manifest not found: {}", mpath.display())));
        }
        let m = parse_manifest(&mpath)?;
        name_to_idx.insert(m.name.clone(), loaded.len());
        loaded.push((mdir, m));
    }

    let n = loaded.len();
    let mut in_deg = vec![0usize; n];
    let mut edges = vec![Vec::<usize>::new(); n];
    for (idx, (_, m)) in loaded.iter().enumerate() {
        for (dep_name, _) in &m.dep_specs {
            if let Some(&dep_idx) = name_to_idx.get(dep_name) {
                if dep_idx != idx {
                    edges[dep_idx].push(idx);
                    in_deg[idx] += 1;
                }
            }
        }
    }
    let mut order = Vec::with_capacity(n);
    let mut ready: Vec<usize> = (0..n).filter(|&i| in_deg[i] == 0).collect();
    while !ready.is_empty() {
        let u = ready.remove(0);
        order.push(u);
        for &v in &edges[u] {
            in_deg[v] -= 1;
            if in_deg[v] == 0 { ready.push(v); }
        }
    }
    if order.len() != n {
        return Err(err("cyclic dependency detected between workspace members"));
    }
    let mut result = Vec::with_capacity(n);
    for idx in order {
        result.push(loaded[idx].clone());
    }
    Ok(result)
}

/// Handle `build`, `run`, `check`, `release`, `test`, `clean`, `tree`, `lock`
/// inside a `Blitz.toml` or `Cargo.toml` package or `[workspace]`.
pub fn run_manifest_action(action: &str, args: &[OsString], force_fast: bool) -> io::Result<Option<ExitCode>> {
    let flags = parse_build_flags(args)?;
    let (manifest_path, root_dir) = if let Some(ref mp) = flags.manifest_path {
        if !mp.is_file() {
            return Err(err(format!("manifest file not found: {}", mp.display())));
        }
        if mp.file_name().is_some_and(|n| n == "Cargo.toml")
            && !force_fast
            && !matches!(action, "tree" | "lock")
        {
            return Ok(None);
        }
        let parent = mp.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf();
        (mp.clone(), parent)
    } else {
        let blitz_path = Path::new("Blitz.toml");
        let cargo_path = Path::new("Cargo.toml");
        let mp = if blitz_path.is_file() {
            // If Cargo.toml also exists and user didn't pass `--fast`, let Cargo handle Cargo projects.
            if cargo_path.is_file() && !force_fast && !matches!(action, "tree" | "lock") {
                return Ok(None);
            }
            blitz_path.to_path_buf()
        } else if cargo_path.is_file() && (force_fast || matches!(action, "tree" | "lock")) {
            // Native Cargo.toml parsing mode!
            cargo_path.to_path_buf()
        } else {
            return Ok(None);
        };
        (mp, PathBuf::from("."))
    };
    let manifest = parse_manifest(&manifest_path)?;

    if action == "clean" {
        for dir in ["target", ".blitz-cache", ".blitz-graph"] {
            let p = root_dir.join(dir);
            if p.exists() {
                fs::remove_dir_all(&p)?;
            }
        }
        eprintln!("blitz: cleaned build and cache directories");
        return Ok(Some(ExitCode::SUCCESS));
    }

    let root_dir = root_dir.as_path();
    let target_root = root_dir.join("target");

    if !manifest.workspace_members.is_empty() {
        let ordered = order_workspace_members(root_dir, &manifest.workspace_members)?;
        let selected: Vec<(PathBuf, Manifest)> = if let Some(ref pkg) = flags.package {
            let found: Vec<_> = ordered.into_iter().filter(|(_, m)| m.name == *pkg).collect();
            if found.is_empty() {
                return Err(err(format!("workspace member `{pkg}` not found")));
            }
            found
        } else if action == "run" {
            let bins: Vec<_> = ordered
                .into_iter()
                .filter(|(_, m)| m.entry.file_name().is_some_and(|n| n != "lib.rs"))
                .collect();
            if bins.len() != 1 {
                return Err(err("workspace `blitz run` requires a single binary member or `-p <package>`"));
            }
            bins
        } else {
            ordered
        };

        for (mdir, m) in selected {
            eprintln!("blitz: [workspace] {action} `{}`", m.name);
            let code = run_single_package_action(&mdir, &target_root, &m, action, &flags)?;
            if code != ExitCode::SUCCESS {
                return Ok(Some(code));
            }
        }
        return Ok(Some(ExitCode::SUCCESS));
    }

    Ok(Some(run_single_package_action(root_dir, &target_root, &manifest, action, &flags)?))
}

/// Compile and run all `#[test]` functions in `source_path` using Blitz's
/// zero-linker native backend (synthesizing a native test harness `main`).
pub fn run_native_tests(source_path: &Path, filter: Option<&str>) -> io::Result<ExitCode> {
    let mut cfg = CompileConfig::host_default();
    cfg.cfgs.insert("test".into());
    run_native_tests_with_config(source_path, &[], &cfg, filter)
}

pub fn run_native_tests_with_deps(
    source_path: &Path,
    deps: &[(String, PathBuf)],
    filter: Option<&str>,
) -> io::Result<ExitCode> {
    let mut cfg = CompileConfig::host_default();
    cfg.cfgs.insert("test".into());
    run_native_tests_with_config(source_path, deps, &cfg, filter)
}

pub fn run_native_tests_with_config(
    source_path: &Path,
    deps: &[(String, PathBuf)],
    config: &CompileConfig,
    filter: Option<&str>,
) -> io::Result<ExitCode> {
    use crate::frontend::{Expr, Function, Stmt};

    let started = Instant::now();
    let (program, _) = crate::frontend::parse_file_with_config(source_path, deps, config).map_err(err)?;
    let matched: Vec<_> = program
        .functions
        .iter()
        .filter(|f| f.is_test && filter.is_none_or(|flt| f.name.contains(flt)))
        .collect();
    for f in &matched {
        if !f.params.is_empty() || f.result.is_some() {
            return Err(err(format!(
                "#[test] function '{}' must take no parameters and return ()",
                f.name
            )));
        }
    }
    if matched.is_empty() {
        println!("\nrunning 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored");
        return Ok(ExitCode::SUCCESS);
    }
    let ignored: Vec<String> = matched.iter().filter(|f| f.test_ignore).map(|f| f.name.clone()).collect();
    let normal: Vec<String> = matched.iter().filter(|f| !f.test_ignore && !f.test_should_panic).map(|f| f.name.clone()).collect();
    let should_panic: Vec<String> = matched.iter().filter(|f| !f.test_ignore && f.test_should_panic).map(|f| f.name.clone()).collect();
    let total = matched.len();
    let mut passed = 0usize;
    let mut failed = 0usize;

    println!("\nrunning {total} test{}", if total == 1 { "" } else { "s" });
    for tname in &ignored {
        println!("test {tname} ... ignored");
    }

    let scratch_dir = std::env::temp_dir().join(format!(
        "blitz-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir_all(&scratch_dir)?;

    let compile_one = |mut prog: crate::frontend::Program, stmts: Vec<Stmt>, exe_name: &str| -> io::Result<PathBuf> {
        prog.functions.retain(|f| f.name != "main");
        prog.functions.push(Function {
            name: "main".into(),
            source_line: 0,
            is_test: false,
            test_ignore: false,
            test_should_panic: false,
            is_extern_c: false,
            is_async: false,
            type_params: vec![],
            lifetime_bounds: vec![],
            param_lifetimes: vec![],
            result_lifetime: None,
            params: vec![],
            result: Some("i32".into()),
            statements: stmts,
            tail: Some(Expr::Integer("0i32".into())),
        });
        let mut module = crate::ir::compile_program(prog).map_err(err)?;
        crate::optimizer::optimize(&mut module);
        let bytes = if cfg!(target_os = "windows") {
            crate::native::pe_executable(&module).map_err(err)?
        } else {
            crate::native::executable(&module).map_err(err)?
        };
        let exe = scratch_dir.join(format!("{exe_name}{}", std::env::consts::EXE_SUFFIX));
        write_executable_atomic(&exe, &bytes).map_err(err)?;
        Ok(exe)
    };

    if !normal.is_empty() {
        let mut stmts = Vec::new();
        for tname in &normal {
            stmts.push(Stmt::Print {
                stderr: false,
                newline: false,
                format: format!("test {tname} ... "),
                args: vec![],
            });
            stmts.push(Stmt::Expr(Expr::Call(tname.clone(), vec![])));
            stmts.push(Stmt::Print {
                stderr: false,
                newline: true,
                format: "ok".into(),
                args: vec![],
            });
        }
        let exe = compile_one(program.clone(), stmts, "test_runner")?;
        let status = Command::new(&exe).status()?;
        if status.success() {
            passed += normal.len();
        } else {
            let _ = fs::remove_dir_all(&scratch_dir);
            return Ok(ExitCode::from(status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1)));
        }
    }

    for (idx, tname) in should_panic.iter().enumerate() {
        let stmts = vec![Stmt::Expr(Expr::Call(tname.clone(), vec![]))];
        let exe = compile_one(program.clone(), stmts, &format!("test_panic_{idx}"))?;
        let out = Command::new(&exe).output()?;
        if !out.status.success() {
            println!("test {tname} - should panic ... ok");
            passed += 1;
        } else {
            println!("test {tname} - should panic ... FAILED (did not panic)");
            failed += 1;
        }
    }

    let _ = fs::remove_dir_all(&scratch_dir);
    let compile_ms = started.elapsed().as_secs_f64() * 1000.0;
    let status_word = if failed == 0 { "ok" } else { "FAILED" };
    println!(
        "\ntest result: {status_word}. {passed} passed; {failed} failed; {} ignored",
        ignored.len()
    );
    eprintln!(
        "blitz: compiled and ran {total} test{} natively in {compile_ms:.2} ms",
        if total == 1 { "" } else { "s" }
    );
    Ok(if failed == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// Built-in compiler benchmark (`blitz bench FILE.rs`): compares Blitz's
/// zero-linker independent native compiler against uncached and cached `rustc`.
pub fn cmd_bench(args: &[OsString]) -> io::Result<()> {
    if args.len() != 1 {
        return Err(err("usage: blitz bench SOURCE.rs"));
    }
    let source = Path::new(&args[0]);
    if !source.is_file() {
        return Err(err(format!("source file not found: {}", source.display())));
    }
    let scratch = std::env::temp_dir().join(format!(
        "blitz-bench-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir_all(&scratch)?;
    let res = (|| -> io::Result<()> {
        println!("Blitz {} compile benchmark: {}", env!("CARGO_PKG_VERSION"), source.display());
        println!("{:-<68}", "");
        println!("{:<32} {:>12} {:>12} {:>8}", "Pipeline", "Compile", "Run", "Size");
        println!("{:-<68}", "");

        // 1. Blitz independent native backend
        let blitz_exe = scratch.join(format!("blitz_bin{}", std::env::consts::EXE_SUFFIX));
        let t0 = Instant::now();
        let blitz_ms = match compile_independent_native(source, &blitz_exe, true) {
            Ok(()) => {
                let c_ms = t0.elapsed().as_secs_f64() * 1000.0;
                let size = fs::metadata(&blitz_exe)?.len();
                let r0 = Instant::now();
                let _ = Command::new(&blitz_exe).output();
                let r_ms = r0.elapsed().as_secs_f64() * 1000.0;
                println!("{:<32} {:>9.2} ms {:>9.2} ms {:>6} B", "Blitz native (zero-linker)", c_ms, r_ms, size);
                Some(c_ms)
            }
            Err(e) => {
                println!("{:<32} {:>12} ({e})", "Blitz native (zero-linker)", "n/a");
                None
            }
        };

        // 2. Uncached rustc (-O)
        let rustc_exe = scratch.join(format!("rustc_bin{}", std::env::consts::EXE_SUFFIX));
        let t1 = Instant::now();
        let status = crate::backend::command(&crate::backend::compiler())?
            .arg(source)
            .args(["-O", "-o"])
            .arg(&rustc_exe)
            .output()?;
        let rustc_ms = if status.status.success() {
            let c_ms = t1.elapsed().as_secs_f64() * 1000.0;
            let size = fs::metadata(&rustc_exe)?.len();
            let r0 = Instant::now();
            let _ = Command::new(&rustc_exe).output();
            let r_ms = r0.elapsed().as_secs_f64() * 1000.0;
            println!("{:<32} {:>9.2} ms {:>9.2} ms {:>6} B", "rustc -O (uncached)", c_ms, r_ms, size);
            Some(c_ms)
        } else {
            println!("{:<32} {:>12}", "rustc -O (uncached)", "failed");
            None
        };

        // 3. Blitz content-addressed cache warm hit (prime then measure)
        let cache_dir = scratch.join("cache");
        let cached_exe = scratch.join(format!("cached_bin{}", std::env::consts::EXE_SUFFIX));
        let prime = Command::new(std::env::current_exe()?)
            .env("BLITZ_CACHE_DIR", &cache_dir)
            .arg("cached")
            .arg(source)
            .arg("-o")
            .arg(&cached_exe)
            .output()?;
        if prime.status.success() {
            let _ = fs::remove_file(&cached_exe);
            let t2 = Instant::now();
            let hit = Command::new(std::env::current_exe()?)
                .env("BLITZ_CACHE_DIR", &cache_dir)
                .arg("cached")
                .arg(source)
                .arg("-o")
                .arg(&cached_exe)
                .output()?;
            if hit.status.success() {
                let c_ms = t2.elapsed().as_secs_f64() * 1000.0;
                let size = fs::metadata(&cached_exe)?.len();
                println!("{:<32} {:>9.2} ms {:>12} {:>6} B", "Blitz cached rustc (warm hit)", c_ms, "-", size);
            }
        }
        println!("{:-<68}", "");
        if let (Some(b), Some(r)) = (blitz_ms, rustc_ms) {
            if b > 0.0 {
                println!("Speedup (Blitz native vs rustc -O): {:.1}x faster compile", r / b);
            }
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&scratch);
    res
}
