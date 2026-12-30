use blitz::{CompilerBackend, RustcBackend, cargo_command};
use std::{ffi::OsStr, process::ExitCode};

fn main() -> ExitCode {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    let mut fast_mode = std::env::var_os("BLITZ_FAST").is_some();
    let sep = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let mut i = 0usize;
    let mut limit = sep;
    while i < limit {
        if args[i] == "--fast" {
            fast_mode = true;
            args.remove(i);
            limit -= 1;
        } else {
            i += 1;
        }
    }
    if args.first().is_some_and(|a| a == "--backend") {
        if args.len() < 3 || !matches!(args[1].to_str(), Some("auto" | "llvm" | "cranelift")) {
            eprintln!("blitz: usage: blitz --backend auto|llvm|cranelift COMMAND"); return ExitCode::from(2);
        }
        // Set before any worker threads are created.
        unsafe { std::env::set_var("BLITZ_BACKEND", &args[1]); }
        args.drain(..2);
    }
    // Windows defaults to a 1 MB main-thread stack (vs. 8 MB on Linux); match rustc's driver stack size.
    std::thread::Builder::new()
        .name("blitz-main".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || run_cli(args, fast_mode))
        .expect("spawn blitz driver thread")
        .join()
        .unwrap_or(ExitCode::FAILURE)
}

fn run_cli(mut args: Vec<std::ffi::OsString>, fast_mode: bool) -> ExitCode {
    if args.first().is_some_and(|a| a == "native-host") {
        if args.len()!=4 || args[2]!="-o" || !blitz::backend::cargo_allowed() {
            eprintln!("usage: blitz native-host SOURCE.rs -o OUTPUT (no explicit compatibility backend)"); return ExitCode::from(2);
        }
        match blitz::backend::host_native() {
            Some("x86-64") => { args[0]="native".into(); },
            Some("ARM64") => { args[0]="arm64".into(); args.extend(["--emit".into(),"exe".into()]); },
            _ => { eprintln!("blitz: independent host backend unavailable; use blitz build FILE.rs for compatibility"); return ExitCode::FAILURE; }
        }
        if std::fs::canonicalize(&args[1]).ok().is_some_and(|p| std::fs::canonicalize(&args[3]).ok()==Some(p)) {
            eprintln!("blitz: output would overwrite source"); return ExitCode::FAILURE;
        }
    }
    let first = args.first().and_then(|a| a.to_str());
    let result = match first {
        None | Some("--help" | "-h" | "help") => {
            println!("Blitz {}\nUsage: blitz [--fast] [--backend auto|llvm|cranelift] <COMMAND>\n       blitz new <NAME> [--bin|--lib] [--blitz-only]\n       blitz init [--bin|--lib] [--blitz-only]\n       blitz add <CRATE[@VER]> [--path PATH] [--git URL] [--rev REV] [--features F1,F2] [--workspace]\n       blitz remove <CRATE>\n       blitz update | tree | lock\n       blitz fmt [--check] [FILE.rs ...]\n       blitz lint [FILE.rs ...] [--deny-warnings | -D warnings]\n       blitz doc [FILE.rs ...] [--out DIR]\n       blitz watch <check|build|run|test> [--once]\n       blitz bench SOURCE.rs\n       blitz native SOURCE.rs -o OUTPUT [--emit object|coff|elf-obj|archive|lib|exe|pe|elf|elf-debug|macho|macho-arm64|wasm|wasi]\n       blitz native-host SOURCE.rs -o OUTPUT\n       blitz wasm [--wasi] SOURCE.rs -o OUTPUT.wasm\n       blitz vm-wasm MODULE.wasm [EXPORT]\n       blitz arm64 SOURCE.rs -o OUTPUT [--emit raw|object|exe]\n       blitz vm-arm64 RAW_CODE_OR_ELF\n       blitz lex|parse|ir|optimize SOURCE\n       blitz graph MANIFEST [--jobs N]\n       blitz cached SOURCE -o OUTPUT [--input PATH]...\n       blitz <file.rs> [-- program arguments] (compile and run)\n       blitz compile <file.rs> [rustc flags]\n       blitz build|release FILE.rs [-o OUTPUT]\n       blitz run FILE.rs [-- program arguments]\n       blitz release [FILE.rs] --onefile|--onedir [--add-data SOURCE:DIR] [--add-binary SOURCE:DIR] [--name NAME] [--distpath DIR] [--strip]\n       blitz <build|run|release|test|check|clean|tree|lock|update|fmt|clippy|doc> [--bin NAME] [--example NAME|--examples] [--doc] [flags]\n       blitz backend-info | backend-probe | doctor | --version", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Some("new") => return match blitz::project::cmd_new(&args[1..]) { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE } },
        Some("init") => return match blitz::project::cmd_init(&args[1..]) { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE } },
        Some("add") => return match blitz::project::cmd_add(&args[1..]) { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE } },
        Some("remove") => return match blitz::project::cmd_remove(&args[1..]) { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE } },
        Some("lint") => return match blitz::devtools::cmd_lint(&args[1..]) { Ok(c) => c, Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE } },
        Some("watch") => return match blitz::devtools::cmd_watch(&args[1..]) { Ok(c) => c, Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE } },
        Some("bench") => return match blitz::project::cmd_bench(&args[1..]) { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE } },
        Some("lex" | "parse" | "ir" | "optimize") => {
            if args.len()!=2 { eprintln!("usage: blitz lex|parse|ir|optimize SOURCE"); return ExitCode::from(2); }
            let path=std::path::Path::new(&args[1]);
            let result=if first==Some("lex") {std::fs::read_to_string(path).map_err(|e|e.to_string()).and_then(|s|blitz::frontend::lex(&s).map(|v|format!("{v:#?}")))}
                else if first==Some("parse") {blitz::frontend::parse_file(path).map(|v|format!("{v:#?}"))}
                else if first==Some("optimize") {blitz::ir::compile_file(path).map(|mut v|{blitz::optimizer::optimize(&mut v);format!("{v:#?}")})}
                else {blitz::ir::compile_file(path).map(|v|format!("{v:#?}"))};
            return match result {Ok(v)=>{println!("{v}");ExitCode::SUCCESS},Err(e)=>{eprintln!("blitz: {e}");ExitCode::FAILURE}};
        }
        Some("wasm") => {
            let mut wasi = false;
            let mut src_arg = None;
            let mut out_arg = None;
            let mut idx = 1usize;
            while idx < args.len() {
                match args[idx].to_str() {
                    Some("--wasi") => { wasi = true; idx += 1; }
                    Some("-o") if idx + 1 < args.len() => { out_arg = Some(args[idx + 1].clone()); idx += 2; }
                    _ if src_arg.is_none() => { src_arg = Some(args[idx].clone()); idx += 1; }
                    _ => { eprintln!("usage: blitz wasm [--wasi] SOURCE.rs -o OUTPUT.wasm"); return ExitCode::from(2); }
                }
            }
            let (Some(src), Some(out)) = (src_arg, out_arg) else {
                eprintln!("usage: blitz wasm [--wasi] SOURCE.rs -o OUTPUT.wasm");
                return ExitCode::from(2);
            };
            return match blitz::ir::compile_file(std::path::Path::new(&src))
                .and_then(|mut m| {
                    blitz::optimizer::optimize(&mut m);
                    if wasi { blitz::wasm::compile_wasi_module(&m) } else { blitz::wasm::compile_module(&m) }
                })
                .and_then(|bytes| std::fs::write(&out, bytes).map_err(|e| e.to_string()))
            {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE }
            };
        }
        Some("vm-wasm") => {
            if !(args.len() == 2 || args.len() == 3) {
                eprintln!("usage: blitz vm-wasm MODULE.wasm [EXPORT]");
                return ExitCode::from(2);
            }
            let bytes = match std::fs::read(&args[1]) {
                Ok(b) => b,
                Err(e) => { eprintln!("blitz: {e}"); return ExitCode::FAILURE; }
            };
            if args.len() == 2 && bytes.windows(6).any(|w| w == b"_start") {
                return match blitz::wasm::exec_wasi(&bytes, 2_000_000) {
                    Ok(res) => {
                        use std::io::Write;
                        let _ = std::io::stdout().write_all(&res.stdout);
                        let _ = std::io::stderr().write_all(&res.stderr);
                        ExitCode::from((res.exit_code & 0xff) as u8)
                    }
                    Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE }
                };
            }
            let export = args.get(2).and_then(|s| s.to_str()).unwrap_or("main");
            return match blitz::wasm::exec_wasm(&bytes, export, &[], 2_000_000) {
                Ok(Some(blitz::wasm::WasmVal::I32(v))) => { println!("{v}"); ExitCode::SUCCESS }
                Ok(Some(blitz::wasm::WasmVal::I64(v))) => { println!("{v}"); ExitCode::SUCCESS }
                Ok(Some(blitz::wasm::WasmVal::F32(v))) => { println!("{v}"); ExitCode::SUCCESS }
                Ok(Some(blitz::wasm::WasmVal::F64(v))) => { println!("{v}"); ExitCode::SUCCESS }
                Ok(None) => ExitCode::SUCCESS,
                Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE }
            };
        }
        Some("arm64") => {
            if !(args.len()==4 || (args.len()==6 && args[4]=="--emit" && (args[5]=="raw" || args[5]=="object" || args[5]=="exe"))) || args[2]!="-o" { eprintln!("usage: blitz arm64 SOURCE.rs -o OUTPUT [--emit raw|object|exe]"); return ExitCode::from(2); }
            return match blitz::ir::compile_file(std::path::Path::new(&args[1])).and_then(|mut m|{blitz::optimizer::optimize(&mut m);Ok(m)}).and_then(|m|if args.get(5).is_some_and(|s|s=="object") {blitz::arm_codegen::object(&m)} else if args.get(5).is_some_and(|s|s=="exe") {blitz::arm_codegen::executable(&m)} else {blitz::arm_codegen::compile(&m)}).and_then(|code|{std::fs::write(&args[3],code).map_err(|e|e.to_string())?; #[cfg(unix)] if args.get(5).is_some_and(|s|s=="exe") { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(&args[3],std::fs::Permissions::from_mode(0o755)).map_err(|e|e.to_string())?; } Ok(())}) { Ok(())=>ExitCode::SUCCESS, Err(e)=>{eprintln!("blitz: {e}");ExitCode::FAILURE} };
        }
        Some("vm-arm64") => {
            if args.len()!=2 { eprintln!("usage: blitz vm-arm64 RAW_CODE_OR_ELF"); return ExitCode::from(2); }
            use std::io::Write;
            let mut cpu=blitz::arm64::Cpu::default();
            let result=std::fs::read(&args[1]).map_err(|e|e.to_string()).and_then(|code|if code.starts_with(b"\x7fELF") {cpu.run_elf(&code,1_000_000)} else {cpu.run(&code,1_000_000)});
            if let Err(e)=std::io::stdout().write_all(&cpu.stdout).and_then(|_|std::io::stderr().write_all(&cpu.stderr)){eprintln!("blitz: {e}");return ExitCode::FAILURE;}
            return match result { Ok(v)=>{println!("{v}");ExitCode::SUCCESS}, Err(e)=>{eprintln!("blitz: {e}");ExitCode::FAILURE} };
        }
        Some("native") => return match blitz::native::run(&args[1..]) { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE } },
        Some("backend-info") => {
            if args.len()!=1 { return ExitCode::from(2); }
            return match blitz::backend::report() { Ok(())=>ExitCode::SUCCESS, Err(e)=>{eprintln!("blitz: {e}");ExitCode::FAILURE} };
        }
        Some("doctor") => {
            if args.len()!=1 { eprintln!("usage: blitz doctor"); return ExitCode::from(2); }
            return if blitz::doctor::run() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        }
        Some("backend-probe") => return match blitz::backend::probe(&blitz::backend::compiler()) { Ok(()) => { println!("blitz: backend object generation verified"); ExitCode::SUCCESS }, Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE } },
        Some("graph") => return match blitz::graph::run(&args[1..]) { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE } },
        Some("cached") => return match blitz::cache::run(&args[1..]) { Ok(code) => ExitCode::from(code), Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE } },
        Some("--version" | "-V") => {
            println!("blitz {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Some("release") if args.iter().any(|a|a=="--onefile"||a=="--onedir") => return match blitz::package::run(&args[1..]) {Ok(())=>ExitCode::SUCCESS,Err(e)=>{eprintln!("blitz: {e}");ExitCode::FAILURE}},
        Some(action @ ("build" | "run" | "release")) if args.get(1).is_some_and(|a| std::path::Path::new(a).extension()==Some(OsStr::new("rs"))) => {
            if action=="run" {
                if args.len()>2 && args[2]!="--" { eprintln!("usage: blitz run FILE.rs [-- program arguments]"); return ExitCode::from(2); }
                return if fast_mode {
                    match blitz::project::run_file_fast(&args[1], args.get(3..).unwrap_or_default()) { Ok(c) => ExitCode::from(c), Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE } }
                } else {
                    run_single(&args[1], args.get(3..).unwrap_or_default())
                };
            } else if fast_mode {
                return match blitz::project::build_file_fast(&args[1], &args[2..], action=="release") { Ok(c) => c, Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE } };
            } else {
                blitz::friendly::build_file(&args[1], &args[2..], action=="release")
            }
        },
        Some("release") => {
            if let Ok(Some(code)) = blitz::project::run_manifest_action("release", &args[1..], fast_mode) { return code; }
            if !blitz::backend::cargo_allowed() { eprintln!("blitz: backend selection is not supported for Cargo commands"); return ExitCode::from(2); }
            let mut flags=vec!["--release".into()]; flags.extend_from_slice(&args[1..]);
            eprintln!("blitz: building optimized release with Cargo");
            cargo_command("build", &flags)
        },
        Some("compile") => RustcBackend.compile(&args[1..]),
        Some(action @ ("build" | "run" | "test" | "check" | "clean" | "tree" | "lock" | "update" | "fmt" | "clippy" | "doc")) => {
            let has_rs_arg = args[1..].iter().any(|a| std::path::Path::new(a).extension() == Some(OsStr::new("rs")));
            let native_manifest_only = std::path::Path::new("Blitz.toml").is_file()
                && (!std::path::Path::new("Cargo.toml").is_file() || fast_mode);
            if action == "fmt" && (has_rs_arg || native_manifest_only) {
                return match blitz::devtools::cmd_fmt(&args[1..]) {
                    Ok(c) => c,
                    Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE }
                };
            }
            if action == "doc" && (has_rs_arg || native_manifest_only) {
                return match blitz::devtools::cmd_doc(&args[1..]) {
                    Ok(c) => c,
                    Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE }
                };
            }
            if action == "clippy" && (has_rs_arg || native_manifest_only) {
                return match blitz::devtools::cmd_lint(&args[1..]) {
                    Ok(c) => c,
                    Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE }
                };
            }
            if action == "test" {
                if args.get(1).is_some_and(|a| a == "--doc") {
                    if let Some(f) = args.get(2) {
                        if std::path::Path::new(f).extension() == Some(OsStr::new("rs")) {
                            let cfg = blitz::frontend::CompileConfig::host_default();
                            return match blitz::devtools::run_doctests(&[std::path::PathBuf::from(f)], &[], &cfg) {
                                Ok(c) => c,
                                Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE }
                            };
                        }
                    }
                }
                if let Some(first) = args.get(1) {
                    if std::path::Path::new(first).extension() == Some(OsStr::new("rs")) {
                        let filter = args.get(2).and_then(|a| a.to_str());
                        return match blitz::project::run_native_tests(std::path::Path::new(first), filter) {
                            Ok(code) => code,
                            Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE }
                        };
                    }
                }
            }
            if matches!(action, "build" | "run" | "test" | "check" | "clean" | "tree" | "lock" | "update") {
                match blitz::project::run_manifest_action(action, &args[1..], fast_mode) {
                    Ok(Some(code)) => return code,
                    Ok(None) => {}
                    Err(e) => { eprintln!("blitz: {e}"); return ExitCode::FAILURE; }
                }
            }
            if !blitz::backend::cargo_allowed() { eprintln!("blitz: backend selection is not supported for Cargo commands"); return ExitCode::from(2); }
            cargo_command(action, &args[1..])
        },
        _ if std::path::Path::new(&args[0]).extension() == Some(OsStr::new("rs")) => {
            if args.len()==1 || args.get(1).is_some_and(|a|a=="--") {
                return if fast_mode {
                    match blitz::project::run_file_fast(&args[0], args.get(2..).unwrap_or_default()) { Ok(c) => ExitCode::from(c), Err(e) => { eprintln!("blitz: {e}"); ExitCode::FAILURE } }
                } else {
                    run_single(&args[0], args.get(2..).unwrap_or_default())
                };
            } else { RustcBackend.compile(&args) }
        },
        _ => { eprintln!("blitz: unknown command; see --help"); return ExitCode::from(2); }
    };
    match result {
        Ok(status) => ExitCode::from(status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1)),
        Err(error) => { eprintln!("blitz: could not launch toolchain: {error}"); ExitCode::FAILURE }
    }
}

fn run_single(source: &OsStr, args: &[std::ffi::OsString]) -> ExitCode {
    match blitz::friendly::run_file(source,args) { Ok(code)=>ExitCode::from(code), Err(e)=>{eprintln!("blitz: {e}");ExitCode::FAILURE} }
}
