use blitz::{arm64, arm_codegen, ir, native, optimizer, wasm};
use std::{fs, path::PathBuf, process::Command};

fn temp_dir(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "blitz-v10-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

fn blitz_exe() -> &'static str {
    env!("CARGO_BIN_EXE_blitz")
}

#[test]
fn cfg_attributes_features_env_and_include_str() {
    let dir = temp_dir("cfg_feat");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("Blitz.toml"),
        r#"[package]
name = "feat_demo"
version = "1.0.0"
edition = "2024"
entry = "src/main.rs"
backend = "native"

[features]
default = ["base"]
base = []
extra = ["base"]
"#,
    ).unwrap();
    fs::write(dir.join("src/greeting.txt"), "hi-from-file").unwrap();
    fs::write(
        dir.join("src/main.rs"),
        r#"
#[cfg(feature = "base")]
fn base_bonus() -> i32 { 10 }

#[cfg(not(feature = "base"))]
fn base_bonus() -> i32 { 1 }

#[cfg(all(feature = "base", feature = "extra"))]
fn extra_bonus() -> i32 { 30 }

#[cfg(not(feature = "extra"))]
fn extra_bonus() -> i32 { 0 }

fn main() -> i32 {
    let mut total = base_bonus() + extra_bonus();
    #[cfg(feature = "extra")]
    { total += 2; }
    if cfg!(any(target_os = "windows", target_os = "linux")) {
        total += 5;
    }
    let pkg = env!("CARGO_PKG_NAME");
    let txt = include_str!("greeting.txt");
    if pkg == "feat_demo" && txt == "hi-from-file" {
        total += 100;
    }
    total
}
"#,
    ).unwrap();

    // 1. Default features (`base`): 10 + 0 + 5 + 100 = 115
    let r1 = Command::new(blitz_exe()).current_dir(&dir).args(["run"]).output().unwrap();
    assert_eq!(r1.status.code(), Some(115), "stderr: {}", String::from_utf8_lossy(&r1.stderr));

    // 2. `--no-default-features`: 1 + 0 + 5 + 100 = 106
    let r2 = Command::new(blitz_exe()).current_dir(&dir).args(["run", "--no-default-features"]).output().unwrap();
    assert_eq!(r2.status.code(), Some(106), "stderr: {}", String::from_utf8_lossy(&r2.stderr));

    // 3. `--features extra` (transitively enables `base`!): 10 + 30 + 2 + 5 + 100 = 147
    let r3 = Command::new(blitz_exe()).current_dir(&dir).args(["run", "--no-default-features", "--features", "extra"]).output().unwrap();
    assert_eq!(r3.status.code(), Some(147), "stderr: {}", String::from_utf8_lossy(&r3.stderr));

    // 4. `--all-features`: 147
    let r4 = Command::new(blitz_exe()).current_dir(&dir).args(["run", "--all-features"]).output().unwrap();
    assert_eq!(r4.status.code(), Some(147), "stderr: {}", String::from_utf8_lossy(&r4.stderr));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn build_script_cfg_env_and_out_dir_generation() {
    let dir = temp_dir("build_rs");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("Blitz.toml"),
        r#"[package]
name = "scripted_app"
version = "0.2.0"
edition = "2024"
entry = "src/main.rs"
backend = "native"
"#,
    ).unwrap();
    // Native Blitz build.rs (compiled with zero linker!)
    fs::write(
        dir.join("build.rs"),
        r#"
fn main() -> i32 {
    let out_dir = env::var("OUT_DIR").unwrap_or(String::new());
    let sep = if cfg!(target_os = "windows") { "\\" } else { "/" };
    let path = format!("{}{}banner.txt", out_dir, sep);
    assert!(fs::write(path.as_str(), "generated-by-blitz-build-rs"));
    println!("cargo:rustc-cfg=generated_ready");
    println!("cargo:rustc-env=BUILD_TAG=v1-native");
    println!("cargo:rerun-if-changed=build.rs");
    0
}
"#,
    ).unwrap();
    fs::write(
        dir.join("src/main.rs"),
        r#"
#[cfg(generated_ready)]
fn tag_ok() -> i32 {
    let t = env!("BUILD_TAG");
    let b = include_str!("$OUT_DIR/banner.txt");
    if t == "v1-native" && b == "generated-by-blitz-build-rs" { 77 } else { 1 }
}

fn main() -> i32 {
    tag_ok()
}
"#,
    ).unwrap();

    let out = Command::new(blitz_exe()).current_dir(&dir).args(["run"]).output().unwrap();
    assert_eq!(out.status.code(), Some(77), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn workspace_multi_member_build_test_and_package_select() {
    let dir = temp_dir("workspace");
    fs::create_dir_all(dir.join("corelib/src")).unwrap();
    fs::create_dir_all(dir.join("app/src")).unwrap();

    // Intentionally list `app` before `corelib` to verify topological member ordering!
    fs::write(
        dir.join("Blitz.toml"),
        "[workspace]\nmembers = [\"app\", \"corelib\"]\n",
    ).unwrap();

    fs::write(
        dir.join("corelib/Blitz.toml"),
        r#"[package]
name = "corelib"
version = "0.5.0"
entry = "src/lib.rs"
backend = "native"
"#,
    ).unwrap();
    fs::write(
        dir.join("corelib/src/lib.rs"),
        r#"
pub fn triple_plus(x: i32) -> i32 { x * 3 + 1 }

#[test]
fn test_corelib_math() {
    assert_eq!(triple_plus(10), 31);
}
"#,
    ).unwrap();

    fs::write(
        dir.join("app/Blitz.toml"),
        r#"[package]
name = "app"
version = "0.5.0"
entry = "src/main.rs"
backend = "native"

[dependencies]
corelib = { path = "../corelib" }
"#,
    ).unwrap();
    fs::write(
        dir.join("app/src/main.rs"),
        r#"
use corelib::triple_plus;

#[test]
fn test_app_integration() {
    assert_eq!(triple_plus(14), 43);
}

fn main() -> i32 {
    triple_plus(14)
}
"#,
    ).unwrap();

    // 1. `blitz build` builds both corelib static archive and app executable
    let build = Command::new(blitz_exe()).current_dir(&dir).args(["build"]).output().unwrap();
    assert!(build.status.success(), "workspace build failed: {}", String::from_utf8_lossy(&build.stderr));
    let ar_ext = if cfg!(target_os = "windows") { "lib" } else { "a" };
    assert!(dir.join(format!("target/debug/libcorelib.{ar_ext}")).is_file());
    assert!(dir.join(format!("target/debug/app{}", std::env::consts::EXE_SUFFIX)).is_file());

    // 2. `blitz test` runs tests across all workspace members
    let test = Command::new(blitz_exe()).current_dir(&dir).args(["test"]).output().unwrap();
    assert!(test.status.success(), "workspace test failed: {}", String::from_utf8_lossy(&test.stderr));
    let stdout = String::from_utf8_lossy(&test.stdout);
    assert!(stdout.contains("test_corelib_math ... ok"), "stdout: {stdout}");
    assert!(stdout.contains("test_app_integration ... ok"), "stdout: {stdout}");

    // 3. `blitz run -p app` executes selected workspace binary
    let run = Command::new(blitz_exe()).current_dir(&dir).args(["run", "-p", "app"]).output().unwrap();
    assert_eq!(run.status.code(), Some(43));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn semver_registry_lockfile_checksum_and_locked_enforcement() {
    let dir = temp_dir("registry");
    let reg = dir.join("local_reg");
    let proj = dir.join("consumer");
    fs::create_dir_all(reg.join("mathkit-1.1.0/src")).unwrap();
    fs::create_dir_all(reg.join("mathkit-1.3.2/src")).unwrap();
    fs::create_dir_all(reg.join("mathkit-2.0.0/src")).unwrap();
    fs::create_dir_all(proj.join("src")).unwrap();

    for (ver, val) in [("1.1.0", 11), ("1.3.2", 32), ("2.0.0", 200)] {
        let cdir = reg.join(format!("mathkit-{ver}"));
        fs::write(
            cdir.join("Blitz.toml"),
            format!("[package]\nname = \"mathkit\"\nversion = \"{ver}\"\nentry = \"src/lib.rs\"\n"),
        ).unwrap();
        fs::write(cdir.join("src/lib.rs"), format!("pub fn code() -> i32 {{ {val} }}\n")).unwrap();
    }

    fs::write(
        proj.join("Blitz.toml"),
        r#"[package]
name = "consumer"
version = "0.1.0"
entry = "src/main.rs"
backend = "native"

[dependencies]
mathkit = "^1.1"
"#,
    ).unwrap();
    fs::write(
        proj.join("src/main.rs"),
        "use mathkit::code;\nfn main() -> i32 { code() }\n",
    ).unwrap();

    // 1. Resolves ^1.1 -> 1.3.2 (not 2.0.0!) and writes Blitz.lock
    let r1 = Command::new(blitz_exe())
        .current_dir(&proj)
        .env("BLITZ_REGISTRY", &reg)
        .args(["run", "--offline"])
        .output()
        .unwrap();
    assert_eq!(r1.status.code(), Some(32), "stderr: {}", String::from_utf8_lossy(&r1.stderr));
    let lock = fs::read_to_string(proj.join("Blitz.lock")).unwrap();
    assert!(lock.contains("name = \"mathkit\""));
    assert!(lock.contains("version = \"1.3.2\""));
    assert!(lock.contains("checksum = \""));

    // 2. `blitz tree --locked --offline` displays resolved tree
    let tree = Command::new(blitz_exe())
        .current_dir(&proj)
        .env("BLITZ_REGISTRY", &reg)
        .args(["tree", "--locked", "--offline"])
        .output()
        .unwrap();
    assert!(tree.status.success(), "stderr: {}", String::from_utf8_lossy(&tree.stderr));
    let tree_out = String::from_utf8_lossy(&tree.stdout);
    assert!(tree_out.contains("mathkit v1.3.2 (registry+local"), "tree: {tree_out}");

    // 3. `blitz run --locked --offline` passes with valid checksum
    let r2 = Command::new(blitz_exe())
        .current_dir(&proj)
        .env("BLITZ_REGISTRY", &reg)
        .args(["run", "--locked", "--offline"])
        .output()
        .unwrap();
    assert_eq!(r2.status.code(), Some(32));

    // 4. Tamper with crate source -> `--locked` MUST reject checksum mismatch!
    fs::write(reg.join("mathkit-1.3.2/src/lib.rs"), "pub fn code() -> i32 { 99 }\n").unwrap();
    let r3 = Command::new(blitz_exe())
        .current_dir(&proj)
        .env("BLITZ_REGISTRY", &reg)
        .args(["run", "--locked", "--offline"])
        .output()
        .unwrap();
    assert!(!r3.status.success(), "expected --locked to reject tampered crate");
    assert!(
        String::from_utf8_lossy(&r3.stderr).contains("checksum mismatch"),
        "expected checksum mismatch error, got: {}",
        String::from_utf8_lossy(&r3.stderr)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn native_incremental_sha256_build_cache_hit_and_invalidation() {
    let dir = temp_dir("inc_cache");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("Blitz.toml"),
        "[package]\nname = \"cached_app\"\nversion = \"0.1.0\"\nentry = \"src/main.rs\"\nbackend = \"native\"\n",
    ).unwrap();
    fs::write(dir.join("src/helper.rs"), "pub fn answer() -> i32 { 41 }\n").unwrap();
    fs::write(
        dir.join("src/main.rs"),
        "mod helper;\nfn main() -> i32 { helper::answer() }\n",
    ).unwrap();

    // 1. Cold build -> miss
    let b1 = Command::new(blitz_exe()).current_dir(&dir).args(["build"]).output().unwrap();
    assert!(b1.status.success(), "b1 stderr: {}", String::from_utf8_lossy(&b1.stderr));
    let s1 = String::from_utf8_lossy(&b1.stderr);
    assert!(s1.contains("independent native backend"), "expected cold miss: {s1}");

    // 2. Warm rebuild -> instant SHA-256 cache hit!
    let b2 = Command::new(blitz_exe()).current_dir(&dir).args(["build"]).output().unwrap();
    assert!(b2.status.success(), "b2 stderr: {}", String::from_utf8_lossy(&b2.stderr));
    let s2 = String::from_utf8_lossy(&b2.stderr);
    assert!(s2.contains("cached native hit"), "expected warm hit: {s2}");

    // 3. Edit transitive module `src/helper.rs` -> automatic cache invalidation!
    fs::write(dir.join("src/helper.rs"), "pub fn answer() -> i32 { 88 }\n").unwrap();
    let b3 = Command::new(blitz_exe()).current_dir(&dir).args(["run"]).output().unwrap();
    assert_eq!(b3.status.code(), Some(88));
    let s3 = String::from_utf8_lossy(&b3.stderr);
    assert!(!s3.contains("cached native hit"), "expected invalidation after module edit: {s3}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn hashset_native_env_var_and_instant_timer() {
    // 1. Cross-backend HashSet<i32> & HashSet<&str> (x86-64 PE64/ELF64 + ARM64 VM + Wasm32)
    let set_src = r#"
        fn main() -> i32 {
            let mut nums: HashSet<i32> = HashSet::new();
            assert!(nums.insert(10));
            assert!(nums.insert(20));
            assert!(!nums.insert(10)); // duplicate returns false
            assert_eq!(nums.len(), 2usize);
            assert!(nums.contains(20));
            assert!(nums.remove(10));
            assert!(!nums.contains(10));

            let mut words: HashSet<&str> = HashSet::new();
            assert!(words.insert("blitz"));
            assert!(words.insert("rust"));
            assert!(!words.insert("blitz"));
            assert!(words.contains("rust"));
            assert_eq!(words.len(), 2usize);
            (nums.len() + words.len()) as i32 // 1 + 2 = 3
        }
    "#;
    let mut m = ir::compile_source(set_src).unwrap();
    optimizer::optimize(&mut m);
    let arm_elf = arm_codegen::executable(&m).unwrap();
    assert_eq!(arm64::Cpu::default().run_elf(&arm_elf, 2_000_000), Ok(3));
    let wasm_bytes = wasm::compile_module(&m).unwrap();
    assert_eq!(wasm::exec_wasm(&wasm_bytes, "main", &[], 2_000_000), Ok(Some(wasm::WasmVal::I32(3))));

    // 2. Host-native OS env::var + Instant::now() monotonic timer (zero linker!)
    let os_src = r#"
        fn main() -> i32 {
            let start = Instant::now();
            let mut acc: u64 = 0u64;
            let mut i: u64 = 0u64;
            while i < 1000u64 {
                acc = acc + i;
                i = i + 1u64;
            }
            let elapsed_ns = start.elapsed_ns();
            let elapsed_ms = start.elapsed_ms();
            assert!(elapsed_ns < 60000000000u64);
            assert!(elapsed_ms < 60000u64);

            let v = env::var("BLITZ_V10_TOKEN");
            let missing = env::var("BLITZ_DEFINITELY_UNSET_XYZ_999");
            assert!(missing.is_none());
            if let Option::Some(s) = v {
                if s.as_str() == "tier3-ok" && acc == 499500u64 {
                    return 55;
                }
            }
            1
        }
    "#;
    let mut om = ir::compile_source(os_src).unwrap();
    optimizer::optimize(&mut om);
    let dir = temp_dir("env_timer");
    #[cfg(target_os = "windows")]
    let bin = {
        let p = dir.join("os_prog.exe");
        fs::write(&p, native::pe_executable(&om).unwrap()).unwrap();
        p
    };
    #[cfg(target_os = "linux")]
    let bin = {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join("os_prog");
        fs::write(&p, native::executable(&om).unwrap()).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p
    };
    let out = Command::new(&bin)
        .env("BLITZ_V10_TOKEN", "tier3-ok")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(55), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let _ = fs::remove_dir_all(&dir);
}
