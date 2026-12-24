use blitz::{CompilerBackend, RustcBackend, cargo_command};
use std::{ffi::OsStr, process::ExitCode};

fn main() -> ExitCode {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|a| a == "--backend") {
        if args.len() < 3 || !matches!(args[1].to_str(), Some("auto" | "llvm" | "cranelift")) {
            eprintln!("blitz: usage: blitz --backend auto|llvm|cranelift COMMAND"); return ExitCode::from(2);
        }
        // Set before any worker threads are created.
        unsafe { std::env::set_var("BLITZ_BACKEND", &args[1]); }
        args.drain(..2);
    }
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
            println!("Blitz {}\nUsage: blitz [--backend auto|llvm|cranelift] backend-probe\n       blitz native SOURCE.rs -o OUTPUT [--emit object|exe]\n       blitz arm64 SOURCE.rs -o OUTPUT [--emit raw|object|exe]\n       blitz vm-arm64 RAW_CODE_OR_ELF\n       blitz lex|parse|ir|optimize SOURCE\n       blitz graph MANIFEST [--jobs N]\n       blitz cached SOURCE -o OUTPUT [--input PATH]...\n       blitz <file.rs> [-- program arguments] (compile and run)\n       blitz compile <file.rs> [rustc flags]\n       blitz release [Cargo flags]\n       blitz release [FILE.rs] --onefile|--onedir [--add-data SOURCE:DIR] [--add-binary SOURCE:DIR] [--name NAME] [--distpath DIR] [--strip]\n       blitz build|release FILE.rs [-o OUTPUT]\n       blitz run FILE.rs [-- program arguments]\n       blitz <build|run|test|check|clean> [Cargo flags]\n       blitz backend-info\n       blitz native-host SOURCE.rs -o OUTPUT\n       blitz doctor\n       blitz --version", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Some("lex" | "parse" | "ir" | "optimize") => {
            if args.len()!=2 { eprintln!("usage: blitz lex|parse|ir|optimize SOURCE"); return ExitCode::from(2); }
            let result=std::fs::read_to_string(&args[1]).map_err(|e|e.to_string()).and_then(|s| if first==Some("lex") {blitz::frontend::lex(&s).map(|v|format!("{v:#?}"))} else if first==Some("parse") {blitz::frontend::parse_program(&s).map(|v|format!("{v:#?}"))} else if first==Some("optimize") {blitz::ir::compile_source(&s).map(|mut v|{blitz::optimizer::optimize(&mut v);format!("{v:#?}")})} else {blitz::ir::compile_source(&s).map(|v|format!("{v:#?}"))});
            return match result {Ok(v)=>{println!("{v}");ExitCode::SUCCESS},Err(e)=>{eprintln!("blitz: {e}");ExitCode::FAILURE}};
        }
        Some("arm64") => {
            if !(args.len()==4 || (args.len()==6 && args[4]=="--emit" && (args[5]=="raw" || args[5]=="object" || args[5]=="exe"))) || args[2]!="-o" { eprintln!("usage: blitz arm64 SOURCE.rs -o OUTPUT [--emit raw|object|exe]"); return ExitCode::from(2); }
            return match std::fs::read_to_string(&args[1]).map_err(|e|e.to_string()).and_then(|s|blitz::ir::compile_source(&s)).and_then(|mut m|{blitz::optimizer::optimize(&mut m);Ok(m)}).and_then(|m|if args.get(5).is_some_and(|s|s=="object") {blitz::arm_codegen::object(&m)} else if args.get(5).is_some_and(|s|s=="exe") {blitz::arm_codegen::executable(&m)} else {blitz::arm_codegen::compile(&m)}).and_then(|code|{std::fs::write(&args[3],code).map_err(|e|e.to_string())?; #[cfg(unix)] if args.get(5).is_some_and(|s|s=="exe") { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(&args[3],std::fs::Permissions::from_mode(0o755)).map_err(|e|e.to_string())?; } Ok(())}) { Ok(())=>ExitCode::SUCCESS, Err(e)=>{eprintln!("blitz: {e}");ExitCode::FAILURE} };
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
                return run_single(&args[1],args.get(3..).unwrap_or_default());
            } else {
                blitz::friendly::build_file(&args[1], &args[2..], action=="release")
            }
        },
        Some("release") => {
            if !blitz::backend::cargo_allowed() { eprintln!("blitz: backend selection is not supported for Cargo commands"); return ExitCode::from(2); }
            let mut flags=vec!["--release".into()]; flags.extend_from_slice(&args[1..]);
            eprintln!("blitz: building optimized release with Cargo");
            cargo_command("build", &flags)
        },
        Some("compile") => RustcBackend.compile(&args[1..]),
        Some(action @ ("build" | "run" | "test" | "check" | "clean")) => { if !blitz::backend::cargo_allowed() { eprintln!("blitz: backend selection is not supported for Cargo commands"); return ExitCode::from(2); } cargo_command(action, &args[1..]) },
        _ if std::path::Path::new(&args[0]).extension() == Some(OsStr::new("rs")) => {
            if args.len()==1 || args.get(1).is_some_and(|a|a=="--") {
                return run_single(&args[0], args.get(2..).unwrap_or_default());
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
