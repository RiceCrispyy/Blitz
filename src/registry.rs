//! Zero-dependency SemVer resolver, local/remote/git package registry,
//! SHA-256 integrity verification, and deterministic `Blitz.lock` lockfile.

use crate::cache::{field, sha256_hex};
use std::{
    collections::{BTreeMap, HashSet},
    fmt, fs, io,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    pub fn parse(s: &str) -> Result<Self, String> {
        let s = s.trim();
        let core = s.split(['-', '+']).next().unwrap_or(s);
        let mut parts = core.split('.');
        let major = parts
            .next()
            .ok_or_else(|| format!("invalid version '{s}'"))?
            .parse::<u64>()
            .map_err(|_| format!("invalid major version in '{s}'"))?;
        let minor = match parts.next() {
            Some(p) => p.parse::<u64>().map_err(|_| format!("invalid minor version in '{s}'"))?,
            None => 0,
        };
        let patch = match parts.next() {
            Some(p) => p.parse::<u64>().map_err(|_| format!("invalid patch version in '{s}'"))?,
            None => 0,
        };
        if parts.next().is_some() {
            return Err(format!("too many version components in '{s}'"));
        }
        Ok(Self { major, minor, patch })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Caret,
    Tilde,
    Exact,
    Gt,
    Ge,
    Lt,
    Le,
    Wild,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Comparator {
    op: Op,
    major: u64,
    minor: Option<u64>,
    patch: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionReq {
    comparators: Vec<Comparator>,
}

impl VersionReq {
    pub fn parse(s: &str) -> Result<Self, String> {
        let s = s.trim();
        if s.is_empty() || s == "*" {
            return Ok(Self { comparators: vec![Comparator { op: Op::Wild, major: 0, minor: None, patch: None }] });
        }
        let mut comparators = Vec::new();
        for part in s.split(',') {
            let p = part.trim();
            if p.is_empty() { continue; }
            if p == "*" {
                comparators.push(Comparator { op: Op::Wild, major: 0, minor: None, patch: None });
                continue;
            }
            let (op, rest) = if let Some(r) = p.strip_prefix(">=") { (Op::Ge, r) }
            else if let Some(r) = p.strip_prefix("<=") { (Op::Le, r) }
            else if let Some(r) = p.strip_prefix('>') { (Op::Gt, r) }
            else if let Some(r) = p.strip_prefix('<') { (Op::Lt, r) }
            else if let Some(r) = p.strip_prefix('=') { (Op::Exact, r) }
            else if let Some(r) = p.strip_prefix('~') { (Op::Tilde, r) }
            else if let Some(r) = p.strip_prefix('^') { (Op::Caret, r) }
            else { (Op::Caret, p) };
            let rest = rest.trim();
            let segs: Vec<&str> = rest.split('.').collect();
            if segs.is_empty() || segs.len() > 3 {
                return Err(format!("invalid version requirement '{s}'"));
            }
            let major = segs[0].parse::<u64>().map_err(|_| format!("invalid version requirement '{s}'"))?;
            let minor = if segs.len() >= 2 && segs[1] != "*" {
                Some(segs[1].parse::<u64>().map_err(|_| format!("invalid version requirement '{s}'"))?)
            } else { None };
            let patch = if segs.len() == 3 && segs[2] != "*" {
                Some(segs[2].parse::<u64>().map_err(|_| format!("invalid version requirement '{s}'"))?)
            } else { None };
            comparators.push(Comparator { op, major, minor, patch });
        }
        if comparators.is_empty() {
            return Err(format!("empty version requirement '{s}'"));
        }
        Ok(Self { comparators })
    }

    pub fn matches(&self, v: &Version) -> bool {
        self.comparators.iter().all(|c| match c.op {
            Op::Wild => true,
            Op::Exact => {
                v.major == c.major
                    && c.minor.is_none_or(|m| v.minor == m)
                    && c.patch.is_none_or(|p| v.patch == p)
            }
            Op::Gt => *v > Version { major: c.major, minor: c.minor.unwrap_or(0), patch: c.patch.unwrap_or(0) },
            Op::Ge => *v >= Version { major: c.major, minor: c.minor.unwrap_or(0), patch: c.patch.unwrap_or(0) },
            Op::Lt => *v < Version { major: c.major, minor: c.minor.unwrap_or(0), patch: c.patch.unwrap_or(0) },
            Op::Le => *v <= Version { major: c.major, minor: c.minor.unwrap_or(0), patch: c.patch.unwrap_or(0) },
            Op::Tilde => {
                let lo = Version { major: c.major, minor: c.minor.unwrap_or(0), patch: c.patch.unwrap_or(0) };
                let hi = match c.minor {
                    Some(m) => Version { major: c.major, minor: m + 1, patch: 0 },
                    None => Version { major: c.major + 1, minor: 0, patch: 0 },
                };
                *v >= lo && *v < hi
            }
            Op::Caret => {
                let lo = Version { major: c.major, minor: c.minor.unwrap_or(0), patch: c.patch.unwrap_or(0) };
                let hi = if c.major > 0 {
                    Version { major: c.major + 1, minor: 0, patch: 0 }
                } else if let Some(m) = c.minor {
                    if m > 0 {
                        Version { major: 0, minor: m + 1, patch: 0 }
                    } else if let Some(p) = c.patch {
                        Version { major: 0, minor: 0, patch: p + 1 }
                    } else {
                        Version { major: 0, minor: 1, patch: 0 }
                    }
                } else {
                    Version { major: 1, minor: 0, patch: 0 }
                };
                *v >= lo && *v < hi
            }
        })
    }

    pub fn pick_best(&self, versions: &[Version]) -> Option<Version> {
        versions.iter().copied().filter(|v| self.matches(v)).max()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DepSpec {
    Path {
        path: PathBuf,
        features: Vec<String>,
    },
    Registry {
        req: String,
        features: Vec<String>,
    },
    Git {
        url: String,
        rev: Option<String>,
        features: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedPackage {
    pub name: String,
    pub version: String,
    pub source: String,
    pub checksum: String,
    pub entry: String,
    pub dependencies: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lockfile {
    pub packages: Vec<LockedPackage>,
}

#[derive(Debug, Clone)]
pub struct ResolvedDep {
    pub crate_name: String,
    pub pkg_name: String,
    pub version: String,
    pub source: String,
    pub checksum: String,
    pub entry: PathBuf,
    pub features: Vec<String>,
}

/// Deterministic SHA-256 fingerprint over all `.rs` files and `Blitz.toml` inside a crate directory.
pub fn hash_crate_dir(dir: &Path) -> io::Result<String> {
    let mut files = Vec::new();
    collect_crate_files(dir, dir, &mut files)?;
    files.sort();
    let mut buf = Vec::new();
    field(&mut buf, b"blitz-crate-v1");
    for rel in files {
        let full = dir.join(&rel);
        let bytes = fs::read(&full)?;
        let norm = rel.to_string_lossy().replace('\\', "/");
        field(&mut buf, norm.as_bytes());
        field(&mut buf, &bytes);
    }
    Ok(sha256_hex(&buf))
}

fn collect_crate_files(root: &Path, cur: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    if !cur.exists() { return Ok(()); }
    for entry in fs::read_dir(cur)? {
        let entry = entry?;
        let p = entry.path();
        let name = entry.file_name();
        let nstr = name.to_string_lossy();
        if matches!(nstr.as_ref(), "target" | ".git" | ".blitz" | ".blitz-cache" | ".blitz-graph") {
            continue;
        }
        let meta = entry.metadata()?;
        if meta.is_dir() {
            collect_crate_files(root, &p, out)?;
        } else if meta.is_file()
            && (nstr == "Blitz.toml"
                || p.extension().is_some_and(|e| e == "rs"))
        {
            if let Ok(rel) = p.strip_prefix(root) {
                out.push(rel.to_path_buf());
            }
        }
    }
    Ok(())
}

pub fn parse_lockfile(path: &Path) -> io::Result<Lockfile> {
    let text = fs::read_to_string(path)?;
    let mut packages = Vec::new();
    let mut cur: Option<LockedPackage> = None;
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() { continue; }
        if line == "[[package]]" {
            if let Some(pkg) = cur.take() { packages.push(pkg); }
            cur = Some(LockedPackage {
                name: String::new(),
                version: String::new(),
                source: String::new(),
                checksum: String::new(),
                entry: "src/lib.rs".into(),
                dependencies: Vec::new(),
            });
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            if let Some(pkg) = cur.as_mut() {
                if key == "dependencies" {
                    if let Some(inner) = val.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                        pkg.dependencies = inner
                            .split(',')
                            .filter_map(|x| x.trim().strip_prefix('"').and_then(|s| s.strip_suffix('"')).map(str::to_string))
                            .collect();
                    }
                } else if let Some(s) = val.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                    match key {
                        "name" => pkg.name = s.to_string(),
                        "version" => pkg.version = s.to_string(),
                        "source" => pkg.source = s.to_string(),
                        "checksum" => pkg.checksum = s.to_string(),
                        "entry" => pkg.entry = s.to_string(),
                        _ => {}
                    }
                }
            }
        }
    }
    if let Some(pkg) = cur.take() { packages.push(pkg); }
    Ok(Lockfile { packages })
}

pub fn format_lockfile(lock: &Lockfile) -> String {
    let mut pkgs = lock.packages.clone();
    pkgs.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.version.cmp(&b.version)));
    let mut out = String::from("# Automatically generated by Blitz. Do not edit by hand.\nversion = 1\n");
    for p in pkgs {
        out.push_str("\n[[package]]\n");
        out.push_str(&format!("name = \"{}\"\n", p.name));
        out.push_str(&format!("version = \"{}\"\n", p.version));
        out.push_str(&format!("source = \"{}\"\n", p.source));
        if !p.checksum.is_empty() {
            out.push_str(&format!("checksum = \"{}\"\n", p.checksum));
        }
        out.push_str(&format!("entry = \"{}\"\n", p.entry.replace('\\', "/")));
        if !p.dependencies.is_empty() {
            let deps: Vec<String> = p.dependencies.iter().map(|d| format!("\"{d}\"")).collect();
            out.push_str(&format!("dependencies = [{}]\n", deps.join(", ")));
        }
    }
    out
}

/// Find candidate local registry roots: `BLITZ_REGISTRY`, `<project>/.blitz/registry`, `<project>/vendor`.
fn registry_roots(project_dir: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(env_reg) = std::env::var_os("BLITZ_REGISTRY") {
        let p = PathBuf::from(env_reg);
        if p.is_dir() { roots.push(p); }
    }
    for rel in [".blitz/registry", "vendor"] {
        let p = project_dir.join(rel);
        if p.is_dir() { roots.push(p); }
    }
    roots
}

/// Scan local registry directories for `<name>-<version>` or `<name>/<version>` entries.
fn find_in_local_registries(project_dir: &Path, name: &str, req: &VersionReq) -> Option<(Version, PathBuf)> {
    let mut candidates: BTreeMap<Version, PathBuf> = BTreeMap::new();
    let prefix = format!("{name}-");
    for root in registry_roots(project_dir) {
        if let Ok(entries) = fs::read_dir(&root) {
            for e in entries.flatten() {
                let fname = e.file_name();
                let s = fname.to_string_lossy();
                if let Some(ver_str) = s.strip_prefix(&prefix) {
                    if e.path().is_dir() {
                        if let Ok(v) = Version::parse(ver_str) {
                            candidates.entry(v).or_insert_with(|| e.path());
                        }
                    }
                }
            }
        }
        let nested = root.join(name);
        if nested.is_dir() {
            if let Ok(entries) = fs::read_dir(&nested) {
                for e in entries.flatten() {
                    if e.path().is_dir() {
                        if let Ok(v) = Version::parse(&e.file_name().to_string_lossy()) {
                            candidates.entry(v).or_insert_with(|| e.path());
                        }
                    }
                }
            }
        }
    }
    let versions: Vec<Version> = candidates.keys().copied().collect();
    let best = req.pick_best(&versions)?;
    Some((best, candidates[&best].clone()))
}

/// Official Cargo sparse registry index relative path (RFC 2789).
pub fn sparse_index_relpath(crate_name: &str) -> String {
    let lower = crate_name.to_ascii_lowercase();
    match lower.len() {
        0 => String::new(),
        1 => format!("1/{lower}"),
        2 => format!("2/{lower}"),
        3 => format!("3/{}/{lower}", &lower[..1]),
        _ => format!("{}/{}/{lower}", &lower[..2], &lower[2..4]),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SparseIndexDep {
    pub name: String,
    pub req: String,
    pub optional: bool,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SparseIndexEntry {
    pub name: String,
    pub vers: Version,
    pub deps: Vec<SparseIndexDep>,
    pub cksum: String,
    pub yanked: bool,
}

fn json_extract_string(obj: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let mut pos = 0usize;
    let bytes = obj.as_bytes();
    let mut depth = 0usize;
    let mut in_str = false;
    while pos < bytes.len() {
        let b = bytes[pos];
        if in_str {
            if b == b'\\' { pos += 2; continue; }
            if b == b'"' { in_str = false; }
            pos += 1;
            continue;
        }
        match b {
            b'{' | b'[' => { depth += 1; pos += 1; }
            b'}' | b']' => { depth = depth.saturating_sub(1); pos += 1; }
            b'"' => {
                if depth == 1 && obj[pos..].starts_with(&pat) {
                    let mut j = pos + pat.len();
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() { j += 1; }
                    if bytes.get(j) == Some(&b':') {
                        j += 1;
                        while j < bytes.len() && bytes[j].is_ascii_whitespace() { j += 1; }
                        if bytes.get(j) == Some(&b'"') {
                            j += 1;
                            let mut out = String::new();
                            while j < bytes.len() && bytes[j] != b'"' {
                                if bytes[j] == b'\\' && j + 1 < bytes.len() {
                                    out.push(bytes[j + 1] as char);
                                    j += 2;
                                } else {
                                    let ch = obj[j..].chars().next().unwrap();
                                    out.push(ch);
                                    j += ch.len_utf8();
                                }
                            }
                            return Some(out);
                        }
                    }
                }
                in_str = true;
                pos += 1;
            }
            _ => pos += 1,
        }
    }
    None
}

fn json_extract_bool(obj: &str, key: &str) -> Option<bool> {
    let pat = format!("\"{key}\"");
    let mut pos = 0usize;
    let bytes = obj.as_bytes();
    let mut depth = 0usize;
    let mut in_str = false;
    while pos < bytes.len() {
        let b = bytes[pos];
        if in_str {
            if b == b'\\' { pos += 2; continue; }
            if b == b'"' { in_str = false; }
            pos += 1;
            continue;
        }
        match b {
            b'{' | b'[' => { depth += 1; pos += 1; }
            b'}' | b']' => { depth = depth.saturating_sub(1); pos += 1; }
            b'"' => {
                if depth == 1 && obj[pos..].starts_with(&pat) {
                    let mut j = pos + pat.len();
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() { j += 1; }
                    if bytes.get(j) == Some(&b':') {
                        j += 1;
                        while j < bytes.len() && bytes[j].is_ascii_whitespace() { j += 1; }
                        if obj[j..].starts_with("true") { return Some(true); }
                        if obj[j..].starts_with("false") { return Some(false); }
                    }
                }
                in_str = true;
                pos += 1;
            }
            _ => pos += 1,
        }
    }
    None
}

fn json_extract_array_objects(obj: &str, key: &str) -> Vec<String> {
    let pat = format!("\"{key}\"");
    let bytes = obj.as_bytes();
    let mut pos = 0usize;
    let mut depth = 0usize;
    let mut in_str = false;
    let mut arr_start = None;
    while pos < bytes.len() {
        let b = bytes[pos];
        if in_str {
            if b == b'\\' { pos += 2; continue; }
            if b == b'"' { in_str = false; }
            pos += 1;
            continue;
        }
        match b {
            b'{' | b'[' => { depth += 1; pos += 1; }
            b'}' | b']' => { depth = depth.saturating_sub(1); pos += 1; }
            b'"' => {
                if depth == 1 && obj[pos..].starts_with(&pat) {
                    let mut j = pos + pat.len();
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() { j += 1; }
                    if bytes.get(j) == Some(&b':') {
                        j += 1;
                        while j < bytes.len() && bytes[j].is_ascii_whitespace() { j += 1; }
                        if bytes.get(j) == Some(&b'[') {
                            arr_start = Some(j + 1);
                            break;
                        }
                    }
                }
                in_str = true;
                pos += 1;
            }
            _ => pos += 1,
        }
    }
    let Some(mut p) = arr_start else { return Vec::new(); };
    let mut objs = Vec::new();
    let mut cur_depth = 0usize;
    let mut obj_start = None;
    let mut s_in = false;
    while p < bytes.len() {
        let b = bytes[p];
        if s_in {
            if b == b'\\' { p += 2; continue; }
            if b == b'"' { s_in = false; }
            p += 1;
            continue;
        }
        match b {
            b'"' => { s_in = true; p += 1; }
            b'{' => {
                if cur_depth == 0 { obj_start = Some(p); }
                cur_depth += 1;
                p += 1;
            }
            b'}' => {
                cur_depth = cur_depth.saturating_sub(1);
                p += 1;
                if cur_depth == 0 {
                    if let Some(st) = obj_start.take() {
                        objs.push(obj[st..p].to_string());
                    }
                }
            }
            b']' if cur_depth == 0 => break,
            _ => p += 1,
        }
    }
    objs
}

/// Parse an official crates.io sparse-index NDJSON file into version entries.
pub fn parse_sparse_index_ndjson(ndjson: &str) -> Vec<SparseIndexEntry> {
    let mut entries = Vec::new();
    for line in ndjson.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') { continue; }
        let Some(name) = json_extract_string(trimmed, "name") else { continue; };
        let Some(vers_str) = json_extract_string(trimmed, "vers") else { continue; };
        let Ok(vers) = Version::parse(&vers_str) else { continue; };
        let cksum = json_extract_string(trimmed, "cksum").unwrap_or_default();
        let yanked = json_extract_bool(trimmed, "yanked").unwrap_or(false);
        let mut deps = Vec::new();
        for dep_obj in json_extract_array_objects(trimmed, "deps") {
            let Some(dname) = json_extract_string(&dep_obj, "name") else { continue; };
            let dreq = json_extract_string(&dep_obj, "req").unwrap_or_else(|| "*".into());
            let optional = json_extract_bool(&dep_obj, "optional").unwrap_or(false);
            let kind = json_extract_string(&dep_obj, "kind").unwrap_or_else(|| "normal".into());
            deps.push(SparseIndexDep { name: dname, req: dreq, optional, kind });
        }
        entries.push(SparseIndexEntry { name, vers, deps, cksum, yanked });
    }
    entries
}

/// Query local sparse index mirrors (`BLITZ_SPARSE_INDEX`, `.blitz/sparse-index`, `sparse-index`)
/// or live `https://index.crates.io/` (when online) for the best non-yanked version matching `req`.
pub fn query_sparse_index(
    root_dir: &Path,
    name: &str,
    req: &VersionReq,
    offline: bool,
) -> io::Result<Option<SparseIndexEntry>> {
    let rel = sparse_index_relpath(name);
    let mut search_roots = Vec::new();
    if let Ok(env_idx) = std::env::var("BLITZ_SPARSE_INDEX") {
        if !env_idx.trim().is_empty() {
            search_roots.push(PathBuf::from(env_idx));
        }
    }
    search_roots.push(root_dir.join("sparse-index"));
    search_roots.push(root_dir.join(".blitz").join("sparse-index"));

    let mut content: Option<String> = None;
    for root in search_roots {
        let p = root.join(&rel);
        if p.is_file() {
            content = Some(fs::read_to_string(&p)?);
            break;
        }
    }
    if content.is_none() && !offline {
        let url = format!("https://index.crates.io/{rel}");
        let cache_path = root_dir.join(".blitz").join("sparse-index").join(&rel);
        if let Some(parent) = cache_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(out) = Command::new("curl").args(["-fsSL", &url]).output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout).into_owned();
                let _ = fs::write(&cache_path, &text);
                content = Some(text);
            }
        }
    }
    let Some(ndjson) = content else { return Ok(None); };
    let entries = parse_sparse_index_ndjson(&ndjson);
    let mut matching: Vec<SparseIndexEntry> = entries
        .into_iter()
        .filter(|e| !e.yanked && req.matches(&e.vers))
        .collect();
    matching.sort_by_key(|e| e.vers);
    Ok(matching.pop())
}

/// Optionally fetch an exact version from crates.io when online (disabled under `--offline`),
/// verifying its SHA-256 checksum when `expected_cksum` is supplied from the sparse index.
fn fetch_from_crates_io(
    project_dir: &Path,
    name: &str,
    version_str: &str,
    expected_cksum: Option<&str>,
) -> io::Result<(Version, PathBuf)> {
    let ver = Version::parse(version_str).map_err(io::Error::other)?;
    let reg_dir = project_dir.join(".blitz").join("registry");
    fs::create_dir_all(&reg_dir)?;
    let dest = reg_dir.join(format!("{name}-{ver}"));
    if dest.is_dir() {
        return Ok((ver, dest));
    }
    let url = format!("https://static.crates.io/crates/{name}/{name}-{ver}.crate");
    let archive = reg_dir.join(format!("{name}-{ver}.crate"));
    let curl = Command::new("curl")
        .args(["-fsSL", &url, "-o"])
        .arg(&archive)
        .status()?;
    if !curl.success() {
        let _ = fs::remove_file(&archive);
        return Err(io::Error::other(format!("failed to download crate '{name}' {ver} from crates.io")));
    }
    if let Some(exp) = expected_cksum.filter(|s| !s.is_empty()) {
        let actual = sha256_hex(&fs::read(&archive)?);
        if !actual.eq_ignore_ascii_case(exp) {
            let _ = fs::remove_file(&archive);
            return Err(io::Error::other(format!(
                "sparse index checksum mismatch for '{name}' {ver} (expected {exp}, got {actual})"
            )));
        }
    }
    let tar = Command::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(&reg_dir)
        .status()?;
    let _ = fs::remove_file(&archive);
    if !tar.success() || !dest.is_dir() {
        return Err(io::Error::other(format!("failed to extract crate '{name}' {ver}")));
    }
    Ok((ver, dest))
}

fn fetch_git_dep(project_dir: &Path, name: &str, url: &str, rev: Option<&str>, offline: bool) -> io::Result<(String, PathBuf)> {
    let git_dir = project_dir.join(".blitz").join("git");
    fs::create_dir_all(&git_dir)?;
    let tag = rev.unwrap_or("HEAD");
    let key = sha256_hex(format!("{url}@{tag}").as_bytes());
    let dest = git_dir.join(format!("{name}-{}", &key[..12]));
    if !dest.is_dir() {
        if offline && !Path::new(url).exists() && !url.starts_with("file://") {
            return Err(io::Error::other(format!("cannot clone remote git dependency '{name}' in --offline mode")));
        }
        let st = Command::new("git")
            .args(["clone", "--quiet", url])
            .arg(&dest)
            .status()?;
        if !st.success() {
            return Err(io::Error::other(format!("git clone failed for dependency '{name}' ({url})")));
        }
        if let Some(r) = rev {
            let co = Command::new("git")
                .current_dir(&dest)
                .args(["checkout", "--quiet", r])
                .status()?;
            if !co.success() {
                return Err(io::Error::other(format!("git checkout '{r}' failed for dependency '{name}'")));
            }
        }
    }
    let out = Command::new("git")
        .current_dir(&dest)
        .args(["rev-parse", "HEAD"])
        .output()?;
    let resolved_rev = if out.status.success() {
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    } else {
        tag.to_string()
    };
    Ok((resolved_rev, dest))
}

/// Resolve a package's declared dependencies (path, SemVer registry, or git),
/// verifying/updating `Blitz.lock` according to `locked` / `offline`.
pub fn resolve_project_deps(
    project_dir: &Path,
    root_name: &str,
    root_version: &str,
    specs: &[(String, DepSpec)],
    locked: bool,
    offline: bool,
) -> io::Result<(Vec<ResolvedDep>, Lockfile)> {
    let lock_path = project_dir.join("Blitz.lock");
    let existing_lock = if lock_path.is_file() {
        Some(parse_lockfile(&lock_path)?)
    } else {
        if locked && !specs.is_empty() {
            return Err(io::Error::other("Blitz.lock is missing (--locked requires an up-to-date Blitz.lock)"));
        }
        None
    };

    let mut resolved = Vec::<ResolvedDep>::new();
    let mut locked_pkgs = Vec::<LockedPackage>::new();
    let mut visited = HashSet::<String>::new();

    resolve_recursive(
        project_dir,
        project_dir,
        specs,
        &existing_lock,
        locked,
        offline,
        &mut visited,
        &mut resolved,
        &mut locked_pkgs,
    )?;

    let root_dep_names: Vec<String> = specs.iter().map(|(k, _)| k.clone()).collect();
    locked_pkgs.push(LockedPackage {
        name: root_name.to_string(),
        version: root_version.to_string(),
        source: "path+.".into(),
        checksum: String::new(),
        entry: "src/main.rs".into(),
        dependencies: root_dep_names,
    });

    let new_lock = Lockfile { packages: locked_pkgs };
    if locked {
        if let Some(ref old) = existing_lock {
            for np in &new_lock.packages {
                if np.name == root_name { continue; }
                let Some(op) = old.packages.iter().find(|p| p.name == np.name) else {
                    return Err(io::Error::other(format!(
                        "Blitz.lock is out of date: package '{}' is not locked",
                        np.name
                    )));
                };
                if op.version != np.version {
                    return Err(io::Error::other(format!(
                        "Blitz.lock mismatch for '{}': locked {} vs resolved {}",
                        np.name, op.version, np.version
                    )));
                }
                if !op.checksum.is_empty() && op.checksum != np.checksum {
                    return Err(io::Error::other(format!(
                        "Blitz.lock checksum mismatch for '{}' (expected {}, got {})",
                        np.name, op.checksum, np.checksum
                    )));
                }
            }
        }
    } else if !specs.is_empty() {
        let formatted = format_lockfile(&new_lock);
        let should_write = fs::read_to_string(&lock_path).ok().as_deref() != Some(&formatted);
        if should_write {
            fs::write(&lock_path, formatted)?;
        }
    }

    Ok((resolved, new_lock))
}

#[allow(clippy::too_many_arguments)]
fn resolve_recursive(
    root_dir: &Path,
    cur_dir: &Path,
    specs: &[(String, DepSpec)],
    existing_lock: &Option<Lockfile>,
    locked: bool,
    offline: bool,
    visited: &mut HashSet<String>,
    resolved: &mut Vec<ResolvedDep>,
    locked_pkgs: &mut Vec<LockedPackage>,
) -> io::Result<()> {
    for (pkg_name, spec) in specs {
        let crate_ident = pkg_name.replace('-', "_");
        if !visited.insert(crate_ident.clone()) {
            continue;
        }
        let mut index_deps: Vec<(String, DepSpec)> = Vec::new();
        let (dep_dir, version, source, features) = match spec {
            DepSpec::Path { path, features } => {
                let abs = cur_dir.join(path);
                let rel_src = format!("path+{}", path.to_string_lossy().replace('\\', "/"));
                let mpath = if abs.join("Blitz.toml").is_file() {
                    Some(abs.join("Blitz.toml"))
                } else if abs.join("Cargo.toml").is_file() {
                    Some(abs.join("Cargo.toml"))
                } else {
                    None
                };
                let ver = mpath
                    .and_then(|p| crate::project::parse_manifest(&p).ok().map(|m| m.version))
                    .unwrap_or_else(|| "0.1.0".into());
                (abs, ver, rel_src, features.clone())
            }
            DepSpec::Registry { req, features } => {
                let vreq = VersionReq::parse(req).map_err(io::Error::other)?;
                // Prefer locked version if it satisfies the manifest requirement.
                let locked_ver = existing_lock
                    .as_ref()
                    .and_then(|l| l.packages.iter().find(|p| p.name == *pkg_name))
                    .and_then(|p| Version::parse(&p.version).ok())
                    .filter(|v| vreq.matches(v));
                let exact_req = locked_ver
                    .map(|v| VersionReq::parse(&format!("={v}")).unwrap())
                    .unwrap_or(vreq);
                let sparse_entry = query_sparse_index(root_dir, pkg_name, &exact_req, offline)?;
                if let Some(ref entry) = sparse_entry {
                    for d in &entry.deps {
                        if !d.optional && d.kind == "normal" {
                            index_deps.push((
                                d.name.clone(),
                                DepSpec::Registry { req: d.req.clone(), features: vec![] },
                            ));
                        }
                    }
                    let pinned_req = VersionReq::parse(&format!("={}", entry.vers)).unwrap();
                    if let Some((ver, dir)) = find_in_local_registries(root_dir, pkg_name, &pinned_req) {
                        (dir, ver.to_string(), "registry+sparse".into(), features.clone())
                    } else if !offline {
                        let (ver, dir) = fetch_from_crates_io(
                            root_dir,
                            pkg_name,
                            &entry.vers.to_string(),
                            Some(&entry.cksum),
                        )?;
                        (dir, ver.to_string(), "registry+https://index.crates.io/".into(), features.clone())
                    } else {
                        return Err(io::Error::other(format!(
                            "sparse index resolved '{pkg_name}' {} but crate archive is not cached locally",
                            entry.vers
                        )));
                    }
                } else if let Some((ver, dir)) = find_in_local_registries(root_dir, pkg_name, &exact_req) {
                    (dir, ver.to_string(), "registry+local".into(), features.clone())
                } else if !offline {
                    let fetch_ver = locked_ver
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| req.trim_start_matches(['^', '~', '=']).to_string());
                    let (ver, dir) = fetch_from_crates_io(root_dir, pkg_name, &fetch_ver, None)?;
                    (dir, ver.to_string(), "registry+crates.io".into(), features.clone())
                } else {
                    return Err(io::Error::other(format!(
                        "registry dependency '{pkg_name}' ({req}) not found in local registry or sparse index (set BLITZ_REGISTRY, BLITZ_SPARSE_INDEX, or vendor/)"
                    )));
                }
            }
            DepSpec::Git { url, rev, features } => {
                let (commit, dir) = fetch_git_dep(root_dir, pkg_name, url, rev.as_deref(), offline)?;
                let ver = if dir.join("Blitz.toml").is_file() {
                    crate::project::parse_manifest(&dir.join("Blitz.toml"))
                        .map(|m| m.version)
                        .unwrap_or_else(|_| "0.1.0".into())
                } else if dir.join("Cargo.toml").is_file() {
                    crate::project::parse_manifest(&dir.join("Cargo.toml"))
                        .map(|m| m.version)
                        .unwrap_or_else(|_| "0.1.0".into())
                } else {
                    "0.1.0".into()
                };
                (dir, ver, format!("git+{url}#{commit}"), features.clone())
            }
        };

        let (entry_rel, entry_path, mut sub_deps) = if dep_dir.is_file() {
            (
                dep_dir.file_name().unwrap_or_default().to_string_lossy().to_string(),
                dep_dir.clone(),
                Vec::new(),
            )
        } else if dep_dir.join("Blitz.toml").is_file() {
            let dm = crate::project::parse_manifest(&dep_dir.join("Blitz.toml"))?;
            let rel = dm.entry.to_string_lossy().to_string();
            let full = dep_dir.join(&dm.entry);
            (rel, full, dm.dep_specs)
        } else if dep_dir.join("Cargo.toml").is_file() {
            let dm = crate::project::parse_manifest(&dep_dir.join("Cargo.toml"))?;
            let rel = dm.entry.to_string_lossy().to_string();
            let full = dep_dir.join(&dm.entry);
            (rel, full, dm.dep_specs)
        } else {
            let full = dep_dir.join("src").join("lib.rs");
            ("src/lib.rs".into(), full, Vec::new())
        };
        for (iname, ispec) in index_deps {
            if !sub_deps.iter().any(|(k, _)| k == &iname) {
                sub_deps.push((iname, ispec));
            }
        }

        if !entry_path.is_file() {
            return Err(io::Error::other(format!(
                "dependency '{pkg_name}' entry file not found: {}",
                entry_path.display()
            )));
        }
        let checksum = if dep_dir.is_dir() {
            hash_crate_dir(&dep_dir)?
        } else {
            sha256_hex(&fs::read(&entry_path)?)
        };

        let sub_names: Vec<String> = sub_deps.iter().map(|(k, _)| k.clone()).collect();
        if !sub_deps.is_empty() {
            let sub_base = if dep_dir.is_dir() { dep_dir.as_path() } else { dep_dir.parent().unwrap_or(cur_dir) };
            resolve_recursive(
                root_dir,
                sub_base,
                &sub_deps,
                existing_lock,
                locked,
                offline,
                visited,
                resolved,
                locked_pkgs,
            )?;
        }

        locked_pkgs.push(LockedPackage {
            name: pkg_name.clone(),
            version: version.clone(),
            source: source.clone(),
            checksum: checksum.clone(),
            entry: entry_rel,
            dependencies: sub_names,
        });
        resolved.push(ResolvedDep {
            crate_name: crate_ident,
            pkg_name: pkg_name.clone(),
            version,
            source,
            checksum,
            entry: entry_path,
            features,
        });
    }
    Ok(())
}

/// Render a Cargo-style dependency tree (`blitz tree`).
pub fn format_dep_tree(root_name: &str, root_version: &str, deps: &[ResolvedDep]) -> String {
    let mut out = format!("{root_name} v{root_version}\n");
    for (i, d) in deps.iter().enumerate() {
        let branch = if i + 1 == deps.len() { "└──" } else { "├──" };
        let feat_str = if d.features.is_empty() {
            String::new()
        } else {
            format!(" [features: {}]", d.features.join(", "))
        };
        let short_sum = if d.checksum.len() >= 8 { &d.checksum[..8] } else { &d.checksum };
        out.push_str(&format!(
            "{branch} {} v{} ({}, sha256:{short_sum}){feat_str}\n",
            d.pkg_name, d.version, d.source
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_caret_tilde_and_range_matching() {
        let versions = vec![
            Version::parse("0.1.9").unwrap(),
            Version::parse("0.2.0").unwrap(),
            Version::parse("0.2.5").unwrap(),
            Version::parse("1.0.0").unwrap(),
            Version::parse("1.2.3").unwrap(),
            Version::parse("1.4.0").unwrap(),
            Version::parse("2.0.0").unwrap(),
        ];
        assert_eq!(VersionReq::parse("^1.2").unwrap().pick_best(&versions), Some(Version { major: 1, minor: 4, patch: 0 }));
        assert_eq!(VersionReq::parse("~1.2.0").unwrap().pick_best(&versions), Some(Version { major: 1, minor: 2, patch: 3 }));
        assert_eq!(VersionReq::parse("^0.2.0").unwrap().pick_best(&versions), Some(Version { major: 0, minor: 2, patch: 5 }));
        assert_eq!(VersionReq::parse(">=1.0.0, <1.4.0").unwrap().pick_best(&versions), Some(Version { major: 1, minor: 2, patch: 3 }));
        assert_eq!(VersionReq::parse("=1.0.0").unwrap().pick_best(&versions), Some(Version { major: 1, minor: 0, patch: 0 }));
        assert_eq!(VersionReq::parse("*").unwrap().pick_best(&versions), Some(Version { major: 2, minor: 0, patch: 0 }));
    }

    #[test]
    fn lockfile_roundtrip_is_deterministic() {
        let lock = Lockfile {
            packages: vec![
                LockedPackage {
                    name: "zeta".into(),
                    version: "1.2.0".into(),
                    source: "registry+local".into(),
                    checksum: "deadbeef".into(),
                    entry: "src/lib.rs".into(),
                    dependencies: vec![],
                },
                LockedPackage {
                    name: "alpha".into(),
                    version: "0.3.1".into(),
                    source: "path+../alpha".into(),
                    checksum: "cafebabe".into(),
                    entry: "src/lib.rs".into(),
                    dependencies: vec!["zeta".into()],
                },
            ],
        };
        let txt = format_lockfile(&lock);
        assert!(txt.find("name = \"alpha\"").unwrap() < txt.find("name = \"zeta\"").unwrap());
        let dir = std::env::temp_dir().join(format!("blitz-lock-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let p = dir.join("Blitz.lock");
        fs::write(&p, &txt).unwrap();
        let parsed = parse_lockfile(&p).unwrap();
        assert_eq!(format_lockfile(&parsed), txt);
        let _ = fs::remove_dir_all(&dir);
    }
}
