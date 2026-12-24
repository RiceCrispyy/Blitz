#![cfg(all(target_os="linux",target_arch="x86_64"))]
use blitz::{ir, native, arm_codegen, arm64, optimizer};
use std::{fs,process::Command,os::unix::fs::PermissionsExt};
#[test]
fn all_integer_casts_against_rustc() {
    let dir=std::env::temp_dir().join(format!("blitz-casts-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let types=[("i32",vec!["0i32","-1i32","-2147483648i32","2147483647i32"]),("u32",vec!["0u32","4294967295u32","2147483648u32","1u32"]),("i64",vec!["0i64","-1i64","-9223372036854775808i64","9223372036854775807i64","4294967296i64"]),("u64",vec!["0u64","18446744073709551615u64","9223372036854775808u64","4294967296u64"]),("usize",vec!["0usize","18446744073709551615usize","4294967296usize","1usize"])];
    let mut reference=String::from("fn main(){\n");let mut cases=Vec::new();
    for (from,values) in &types {for (to,_) in &types {for v in values {
        reference.push_str(&format!("println!(\"{{}}\", ({v} as {to}) as u64);\n"));
        cases.push((*from,*to,*v));
    }}}
    reference.push('}');let src=dir.join("ref.rs");let exe=dir.join("reference");fs::write(&src,reference).unwrap();
    assert!(Command::new(std::env::var_os("RUSTC").unwrap_or_else(||"rustc".into())).arg(&src).arg("-o").arg(&exe).status().unwrap().success());
    let out=Command::new(&exe).output().unwrap();assert!(out.status.success());let expected=String::from_utf8(out.stdout).unwrap();
    for ((from,to,v),expected) in cases.into_iter().zip(expected.lines()) {
        let expected:u64=expected.parse().unwrap();
        let lit=format!("{expected}u64");
        for dynamic in [false,true] {
            let body=if dynamic {format!("fn cast(x:{from})->{to}{{x as {to}}} fn main()->i32{{if cast({v}) as u64 == {lit} {{42}} else {{1}}}}") } else {format!("fn main()->i32{{if ({v} as {to}) as u64 == {lit} {{42}} else {{1}}}}")};
            let mut m=ir::compile_source(&body).unwrap();
            for optimized in [false,true] {
                if optimized {optimizer::optimize(&mut m);}
                let code=arm_codegen::compile(&m).unwrap();assert_eq!(arm64::Cpu::default().run(&code,10000),Ok(42),"ARM {body}");
                let path=dir.join("native");fs::write(&path,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&path,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&path).status().unwrap().code(),Some(42),"x86 {body}");
            }
        }
    }
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn cast_folding_and_precedence(){
    let mut m=ir::compile_source("fn f()->u64{ -1i32 as u64 } fn g()->i32{ 1i32 + 4294967297u64 as i32 * 2i32 }").unwrap();
    optimizer::optimize(&mut m);
    assert!(matches!(m.procedures[0].operations[0],ir::Op::UnsignedConstant{value:u64::MAX,..}));
    assert!(matches!(m.procedures[1].operations[0],ir::Op::Constant{value:3,..}));
    assert!(ir::compile_source("fn f()->bool{1 as bool}").is_err());
}

#[test]
fn boolean_to_integer_casts_match_rustc() {
    let dir = std::env::temp_dir().join(format!("blitz-bool-casts-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let reference = dir.join("reference");
    let source = dir.join("reference.rs");

    for ty in ["i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64", "isize", "usize"] {
        let body = format!(
            "const ENABLED:bool=true; const YES:{ty}=ENABLED as {ty}; const NO:{ty}=(!ENABLED) as {ty};
             fn from_flag(flag:bool)->{ty}{{flag as {ty}}}
             fn run(x:i32)->i32{{
                 let mut values=[1i32,42i32];
                 let at=(x>0) as usize;
                 values[at] = values[at];
                 if from_flag(x>0)==YES && from_flag(x<0)==NO
                     && (true as {ty})==1{ty} && (false as {ty})==0{ty} {{ values[at] }} else {{ 0 }}
             }}"
        );
        fs::write(&source, format!("{body} fn main(){{std::process::exit(run(7));}}")).unwrap();
        let out = Command::new("rustc").args(["--edition=2024", "-Awarnings"])
            .arg(&source).arg("-o").arg(&reference).output().unwrap();
        assert!(out.status.success(), "{ty}: {}", String::from_utf8_lossy(&out.stderr));
        let expected = Command::new(&reference).status().unwrap().code();
        assert_eq!(expected, Some(42));
        let module = ir::compile_source(&format!("{body} fn main()->i32{{run(7)}}")).unwrap();
        for opt in [false, true] {
            let mut compiled = module.clone();
            if opt { optimizer::optimize(&mut compiled); }
            let path = dir.join(format!("{ty}-{opt}"));
            fs::write(&path, native::executable(&compiled).unwrap()).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&path).status().unwrap().code(), expected, "{ty} {opt}");
            assert_eq!(
                arm64::Cpu::default().run(&arm_codegen::compile(&compiled).unwrap(), 10000),
                Ok(42), "{ty} {opt} ARM VM"
            );
        }
    }
    for source in ["fn f()->bool{1 as bool}", "fn f()->f32{true as f32}", "fn f()->f64{true as f64}"] {
        assert!(ir::compile_source(source).is_err(), "{source}");
    }
    fs::remove_dir_all(dir).unwrap();
}
