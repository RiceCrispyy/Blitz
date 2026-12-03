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
