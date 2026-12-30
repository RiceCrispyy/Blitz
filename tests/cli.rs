use std::{process::Command, fs};
const BLITZ: &str = env!("CARGO_BIN_EXE_blitz");
#[test]
fn version() {
    let out = Command::new(BLITZ).arg("--version").output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), concat!("blitz ", env!("CARGO_PKG_VERSION")));
}
#[test]
fn rejects_unknown_command() {
    assert_eq!(Command::new(BLITZ).arg("unknown").status().unwrap().code(), Some(2));
}
#[test]
fn compiles_native_program() {
    let dir = std::env::temp_dir().join(format!("blitz-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let source = dir.join("hello.rs");
    let binary = dir.join(format!("hello{}", std::env::consts::EXE_SUFFIX));
    fs::write(&source, "fn main() { println!(\"hello blitz\"); }").unwrap();
    assert!(Command::new(BLITZ).arg(&source).arg("-o").arg(&binary).status().unwrap().success());
    let out = Command::new(&binary).output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "hello blitz");
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn explicit_cache_reuses_and_invalidates() {
    let dir=std::env::temp_dir().join(format!("blitz-cache-test-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src=dir.join("main.rs"); let dep=dir.join("message.txt"); let bin=dir.join("app");
    fs::write(&src,"fn main(){print!(\"{}\",include_str!(\"message.txt\"));}").unwrap();
    fs::write(&dep,"first").unwrap();
    let run=|| Command::new(BLITZ).current_dir(&dir).env("BLITZ_CACHE_DIR",dir.join("cache")).arg("cached").arg(&src).arg("-o").arg(&bin).arg("--input").arg(&dep).output().unwrap();
    let a=run(); assert!(a.status.success(),"{:?}",a); assert!(String::from_utf8_lossy(&a.stderr).contains("cache miss"));
    fs::remove_file(&bin).unwrap(); let b=run(); assert!(b.status.success()); assert!(String::from_utf8_lossy(&b.stderr).contains("cache hit"));
    assert_eq!(Command::new(&bin).output().unwrap().stdout,b"first");
    fs::write(&dep,"second").unwrap(); let c=run(); assert!(c.status.success()); assert!(String::from_utf8_lossy(&c.stderr).contains("cache miss"));
    assert_eq!(Command::new(&bin).output().unwrap().stdout,b"second");
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn automatic_dependencies_and_path_changes() {
    let dir=std::env::temp_dir().join(format!("blitz-auto-test-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.rs"),"mod nested; fn main(){print!(\"{}\",nested::MSG);}").unwrap();
    fs::write(dir.join("nested.rs"),"#[path=\"nested/other.rs\"] mod other; pub use self::other::MSG;").unwrap();
    fs::create_dir_all(dir.join("nested")).unwrap();
    fs::write(dir.join("nested/other.rs"),"pub const MSG:&str=include_str!(\"a b.txt\");").unwrap();
    fs::write(dir.join("nested/a b.txt"),"one").unwrap();
    let run=|| Command::new(BLITZ).current_dir(&dir).env("BLITZ_CACHE_DIR",dir.join("cache")).args(["cached","main.rs","-o","app"]).output().unwrap();
    let check=|expected:&str, message:&[u8]| { let r=run(); assert!(r.status.success(),"{}",String::from_utf8_lossy(&r.stderr)); assert!(String::from_utf8_lossy(&r.stderr).contains(expected)); assert_eq!(Command::new(dir.join("app")).output().unwrap().stdout,message); };
    check("cache miss",b"one"); check("cache hit",b"one");
    fs::write(dir.join("nested/a b.txt"),"two").unwrap(); check("cache miss",b"two");
    fs::remove_file(dir.join("nested/a b.txt")).unwrap(); assert!(!run().status.success());
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn included_source_and_bytes() {
    let dir=std::env::temp_dir().join(format!("blitz-include-test-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.rs"),"include!(\"code.rs\"); fn main(){print!(\"{}{}\",value(),include_bytes!(\"data.bin\")[0]);}").unwrap();
    fs::write(dir.join("code.rs"),"fn value()->u8{1}").unwrap(); fs::write(dir.join("data.bin"),[2]).unwrap();
    let run=|| Command::new(BLITZ).current_dir(&dir).env("BLITZ_CACHE_DIR",dir.join("cache")).args(["cached","main.rs","-o","app"]).output().unwrap();
    for (i, expected) in [b"12",b"12",b"32",b"34"].iter().enumerate() {
        if i==2 {fs::write(dir.join("code.rs"),"fn value()->u8{3}").unwrap();}
        if i==3 {fs::write(dir.join("data.bin"),[4]).unwrap();}
        let r=run(); assert!(r.status.success(),"{}",String::from_utf8_lossy(&r.stderr)); assert!(String::from_utf8_lossy(&r.stderr).contains(if i==1 {"cache hit"} else {"cache miss"})); assert_eq!(&Command::new(dir.join("app")).output().unwrap().stdout, *expected);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn backend_selection_and_probe() {
    let blitz = env!("CARGO_BIN_EXE_blitz");
    let run = |args: &[&str]| std::process::Command::new(blitz).env_remove("BLITZ_BACKEND").args(args).output().unwrap();
    assert!(run(&["--backend", "llvm", "backend-probe"]).status.success());
    assert!(!run(&["--backend", "unknown", "backend-probe"]).status.success());
    assert!(!run(&["--backend", "llvm", "build"]).status.success());
}

#[test]
fn friendly_run_and_release() {
    let dir=std::env::temp_dir().join(format!("blitz-friendly-{}",std::process::id()));
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/main.rs"),"fn main(){println!(\"{}\",std::env::args().nth(1).unwrap_or_default());}").unwrap();
    fs::write(dir.join("Cargo.toml"),"[package]\nname=\"friendly_demo\"\nversion=\"0.1.0\"\nedition=\"2021\"\n").unwrap();
    let run=|args:&[&str]|Command::new(BLITZ).current_dir(&dir).args(args).output().unwrap();
    let out=run(&["src/main.rs","--","hello world"]);
    assert!(out.status.success(),"{:?}",out); assert_eq!(out.stdout,b"hello world\n");
    assert!(run(&["src/main.rs"]).status.success());
    let out=run(&["release","--offline"]); assert!(out.status.success(),"{:?}",out);
    assert!(dir.join("target/release").join(format!("friendly_demo{}",std::env::consts::EXE_SUFFIX)).is_file());
    fs::write(dir.join("bad.rs"),"invalid rust").unwrap(); assert!(!run(&["bad.rs"]).status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn friendly_file_build_modes() {
    let dir=std::env::temp_dir().join(format!("blitz-file-modes-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("demo.rs"),"fn main(){println!(\"{}\",std::env::args().nth(1).unwrap_or_default());}").unwrap();
    let run=|args:&[&str]|Command::new(BLITZ).current_dir(&dir).args(args).output().unwrap();
    for (action,profile) in [("build","debug"),("release","release")] {
        let out=run(&[action,"demo.rs"]); assert!(out.status.success(),"{:?}",out);
        let bin=dir.join("target").join(profile).join(format!("demo{}",std::env::consts::EXE_SUFFIX));
        assert_eq!(Command::new(bin).arg("42").output().unwrap().stdout,b"42\n");
    }
    assert_eq!(run(&["run","demo.rs","--","hello world"]).stdout,b"hello world\n");
    let custom=format!("custom{}",std::env::consts::EXE_SUFFIX);
    assert!(run(&["release","demo.rs","-o",&custom]).status.success());
    assert!(dir.join(custom).is_file());
    assert!(!run(&["build","demo.rs","-o","demo.rs"]).status.success());
    assert!(!run(&["run","demo.rs","unexpected"]).status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn release_packaging() {
    let dir=std::env::temp_dir().join(format!("blitz-package-test-{}",std::process::id()));
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("demo.rs"),"fn main(){print!(\"42\");}").unwrap();
    fs::copy(dir.join("demo.rs"),dir.join("src/main.rs")).unwrap();
    fs::write(dir.join("Cargo.toml"),"[package]\nname=\"package_demo\"\nversion=\"0.1.0\"\nedition=\"2021\"\n").unwrap();
    let run=|args:&[&str]|Command::new(BLITZ).current_dir(&dir).args(args).output().unwrap();
    for (args,path) in [(vec!["release","demo.rs","--onefile"],"dist/demo"),(vec!["release","demo.rs","--onedir"],"dist/demo/demo"),(vec!["release","--onefile","--offline"],"dist/package_demo"),(vec!["release","--onedir","--offline"],"dist/package_demo/package_demo")] {
        // On Unix the file and directory names collide; remove previous output between modes.
        let _=fs::remove_dir_all(dir.join("dist"));
        let out=run(&args);assert!(out.status.success(),"{:?}",out);
        let bin=dir.join(format!("{path}{}",std::env::consts::EXE_SUFFIX));assert_eq!(Command::new(bin).output().unwrap().stdout,b"42");
        assert!(!run(&args).status.success());
    }
    assert!(!run(&["release","demo.rs","--onefile","--onedir"]).status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn package_resources() {
    let dir=std::env::temp_dir().join(format!("blitz-resources-{}",std::process::id()));
    fs::create_dir_all(dir.join("assets/nested")).unwrap();
    fs::write(dir.join("assets/nested/message.txt"),"hello").unwrap();
    fs::write(dir.join("library.bin"),[1,2,3]).unwrap();
    fs::write(dir.join("demo.rs"),"fn main(){let p=std::env::current_exe().unwrap();print!(\"{}\",std::fs::read_to_string(p.parent().unwrap().join(\"assets/nested/message.txt\")).unwrap());}").unwrap();
    let run=|args:&[&str]|Command::new(BLITZ).current_dir(&dir).args(args).output().unwrap();
    for spec in ["assets:../escape","missing:.","library.bin:."] {
        let mut args=vec!["release","demo.rs","--onedir","--add-data",spec];
        if spec=="library.bin:." {args.extend(["--add-binary",spec]);}
        assert!(!run(&args).status.success());assert!(!dir.join("dist/demo").exists());
    }
    assert!(!run(&["release","demo.rs","--onefile","--add-data","assets:."]).status.success());
    let out=run(&["release","demo.rs","--onedir","--add-data","assets:.","--add-binary","library.bin:lib"]);assert!(out.status.success(),"{:?}",out);
    assert_eq!(fs::read(dir.join("dist/demo/lib/library.bin")).unwrap(),[1,2,3]);
    assert_eq!(Command::new(dir.join(format!("dist/demo/demo{}",std::env::consts::EXE_SUFFIX))).output().unwrap().stdout,b"hello");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn package_custom_names() {
    let dir=std::env::temp_dir().join(format!("blitz-custom-package-{}",std::process::id()));
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("demo.rs"),"fn main(){print!(\"42\");}").unwrap();
    fs::copy(dir.join("demo.rs"),dir.join("src/main.rs")).unwrap();
    fs::write(dir.join("Cargo.toml"),"[package]\nname=\"custom_demo\"\nversion=\"0.1.0\"\nedition=\"2021\"\n").unwrap();
    let run=|args:&[&str]|Command::new(BLITZ).current_dir(&dir).args(args).output().unwrap();
    for (args,path) in [(vec!["release","demo.rs","--onefile","--name","MyApp","--distpath","release files"],"release files/MyApp"),(vec!["release","--onedir","--offline","--name","MyApp","--distpath","other"],"other/MyApp/MyApp")] {
        let out=run(&args);assert!(out.status.success(),"{:?}",out);
        assert_eq!(Command::new(dir.join(format!("{path}{}",std::env::consts::EXE_SUFFIX))).output().unwrap().stdout,b"42");
        assert!(!run(&args).status.success());
    }
    for name in ["../escape","a/b","CON","","a.exe"] {assert!(!run(&["release","demo.rs","--onefile","--name",name]).status.success());}
    assert!(!run(&["release","demo.rs","--onefile","--distpath"]).status.success());
    assert!(!run(&["release","demo.rs","--onefile","--name","A","--name","B"]).status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn package_strip() {
    let dir=std::env::temp_dir().join(format!("blitz-strip-{}",std::process::id()));
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("demo.rs"),"fn main(){print!(\"42\");}").unwrap();
    fs::copy(dir.join("demo.rs"),dir.join("src/main.rs")).unwrap();
    fs::write(dir.join("Cargo.toml"),"[package]\nname=\"strip_demo\"\nversion=\"0.1.0\"\nedition=\"2021\"\n").unwrap();
    let run=|args:&[&str]|Command::new(BLITZ).current_dir(&dir).args(args).output().unwrap();
    for (source,base) in [(vec!["demo.rs"],"file"),(vec!["--offline"],"cargo")] {
        let mut sizes=Vec::new();
        for stripped in [false,true] {
            let name=format!("{base}_{}",if stripped{"small"}else{"normal"});
            let mut args=vec!["release"];args.extend(source.iter().copied());args.extend(["--onefile","--name",&name]);if stripped{args.push("--strip");}
            let out=run(&args);assert!(out.status.success(),"{:?}",out);
            let bin=dir.join(format!("dist/{name}{}",std::env::consts::EXE_SUFFIX));
            assert_eq!(Command::new(&bin).output().unwrap().stdout,b"42");sizes.push(fs::metadata(bin).unwrap().len());
        }
        #[cfg(target_os="linux")]
        assert!(sizes[1]<sizes[0],"{sizes:?}");
        eprintln!("{base}: {sizes:?}");
    }
    for flag in ["--icon","--noconsole"] {assert!(!run(&["release","demo.rs","--onefile",flag]).status.success());}
    assert!(!run(&["release","demo.rs","--onefile","--strip","--strip"]).status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn doctor_reports_healthy_and_missing_tools() {
    let out = Command::new(BLITZ).arg("doctor").env_remove("BLITZ_BACKEND").output().unwrap();
    assert!(out.status.success(), "{:?}", out);
    assert!(String::from_utf8_lossy(&out.stdout).contains("object generation verified"));
    let missing = std::env::temp_dir().join(format!("blitz-nonexistent-tool-{}", std::process::id()));
    let out = Command::new(BLITZ).arg("doctor").env("BLITZ_RUSTC", &missing).env("BLITZ_CARGO", &missing).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let report = String::from_utf8_lossy(&out.stdout);
    assert!(report.contains("[FAIL] Rust compiler") && report.contains("[FAIL] Cargo") && report.contains("[SKIP]"));
    assert_eq!(Command::new(BLITZ).args(["doctor", "unexpected"]).status().unwrap().code(), Some(2));
    let out = Command::new(BLITZ).arg("doctor").env("BLITZ_BACKEND", "invalid").output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stdout).contains("[FAIL] Compatibility backend"));
}

#[test]
fn automatic_backend_and_host_dispatch() {
    let run=|args:&[&str]| Command::new(BLITZ).env_remove("BLITZ_BACKEND").args(args).output().unwrap();
    let info=run(&["--backend","auto","backend-info"]);
    assert!(info.status.success());
    assert!(String::from_utf8_lossy(&info.stdout).contains("rustc default"));
    assert!(run(&["--backend","auto","backend-probe"]).status.success());
    assert!(!run(&["--backend","invalid","backend-info"]).status.success());
    let dir=std::env::temp_dir().join(format!("blitz-host-test-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src=dir.join("main.rs"); let bin=dir.join(format!("app{}",std::env::consts::EXE_SUFFIX));
    fs::write(&src,"fn main()->i32{42}").unwrap();
    let s=src.to_str().unwrap(); let b=bin.to_str().unwrap();
    let out=run(&["native-host",s,"-o",b]);
    if cfg!(all(any(target_os="linux",target_os="windows"),target_arch="x86_64")) {
        assert!(out.status.success(),"{:?}",out);
        assert_eq!(Command::new(&bin).status().unwrap().code(),Some(42));
        assert!(!run(&["native-host",s,"-o",s]).status.success());
    } else if !cfg!(all(target_os="linux",target_arch="aarch64")) { assert!(!out.status.success()); }
    fs::write(&src,"fn main(){println!(\"compatibility\");}").unwrap();
    assert!(run(&["--backend","auto","build",s,"-o",b]).status.success());
    assert_eq!(Command::new(&bin).output().unwrap().stdout,b"compatibility\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn automatic_run_cache() {
    let dir=std::env::temp_dir().join(format!("blitz-auto-cache-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.rs"),"fn main(){println!(\"{} {}\",include_str!(\"data.txt\"),std::env::args().nth(1).unwrap());}").unwrap();
    fs::write(dir.join("data.txt"),"first").unwrap();
    let run=|arg:&str,disabled:bool| {let mut c=Command::new(BLITZ); c.current_dir(&dir).env("BLITZ_CACHE_DIR",dir.join("cache")).env_remove("BLITZ_NO_CACHE").args(["main.rs","--",arg]); if disabled {c.env("BLITZ_NO_CACHE","1");} c.output().unwrap()};
    for (arg,expected,hit) in [("a","first a\n","cache miss"),("b","first b\n","cache hit")] {
        let r=run(arg,false); assert!(r.status.success(),"{:?}",r); assert_eq!(r.stdout,expected.as_bytes()); assert!(String::from_utf8_lossy(&r.stderr).contains(hit));
    }
    fs::write(dir.join("data.txt"),"second").unwrap();
    let r=run("c",false); assert!(r.status.success()); assert_eq!(r.stdout,b"second c\n"); assert!(String::from_utf8_lossy(&r.stderr).contains("cache miss"));
    let r=run("d",true); assert!(r.status.success()); assert_eq!(r.stdout,b"second d\n"); assert!(String::from_utf8_lossy(&r.stderr).contains("cache disabled"));
    fs::remove_dir_all(dir).unwrap();
}
