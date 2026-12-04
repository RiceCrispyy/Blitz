//! Compare the independent backend with rustc on shared scalar Rust syntax.
#![cfg(all(target_os="linux",target_arch="x86_64"))]
use std::{fs,process::Command};
// Serialize executable writes and launches to avoid inherited writable descriptors.
static EXECUTION: std::sync::Mutex<()> = std::sync::Mutex::new(());
#[test]
fn shared_rust_semantics() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let dir=std::env::temp_dir().join(format!("blitz-differential-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let rustc=std::env::var_os("RUSTC").unwrap_or_else(||"rustc".into());
    let cases=[
        "fn answer()->i32{0x2a_i32 + 0b1010 - 0o12}",
        "fn answer()->i32{let a=[1,42];a[0x1usize]}",
        "fn answer()->i32{if -0x8000_0000i32 < 0 {42} else {0}}",
        "fn answer()->i32{ -2147483648 / 16777216 + 128 }",
        "fn answer()->i32{ let x = -17; x / 5 + 10 }",
        "fn answer()->i32{ let x = -17; x % 5 + 10 }",
        "fn answer()->i32{ if -2147483648 < 0 {42} else {1} }",
        "fn f(x:i32)->i32{x*3} fn answer()->i32{f(14)}",
        "fn answer()->i32{let mut i=0;let mut s=0;while i<10 {i=i+1;if i==3 {continue;} if i==6 {break;} s=s+i;} s}",
        "fn answer()->i32{let mut x=1; if true {x=42;} else {x=2;} x}",
        "fn answer()->i32{if false && true || !false {42} else {0}}",
        "fn answer()->i32{let a=[10,20,30];a[1]+22}",
        "fn f(x:i32)->i32{if x<0{return 42;} 0} fn answer()->i32{f(-1)}",
    ];
    for (i,body) in cases.iter().enumerate(){
        let src=dir.join("case.rs");let native=dir.join("native");let reference=dir.join("reference");
        fs::write(&src,format!("{body} fn main()->i32{{answer()}}")).unwrap();
        let out=Command::new(env!("CARGO_BIN_EXE_blitz")).arg("native").arg(&src).arg("-o").arg(&native).env("PATH","/nonexistent").env("RUSTC","/nonexistent").output().unwrap();
        assert!(out.status.success(),"Blitz case {i}: {}",String::from_utf8_lossy(&out.stderr));
        fs::write(&src,format!("{body} fn main(){{std::process::exit(answer());}}")).unwrap();
        let out=Command::new(&rustc).arg("--edition=2024").arg("-C").arg("overflow-checks=off").arg(&src).arg("-o").arg(&reference).output().unwrap();
        assert!(out.status.success(),"rustc case {i}: {}",String::from_utf8_lossy(&out.stderr));
        let a=Command::new(&native).status().unwrap();let b=Command::new(&reference).status().unwrap();
        assert!(a.code().is_some() && b.code().is_some());assert_eq!(a.code(),b.code(),"case {i}: {body}");
    }
    fs::remove_dir_all(dir).unwrap();
}

/// Link a test-only C harness to Blitz's independently emitted ELF object.
#[test]
fn full_width_rust_semantics() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let dir=std::env::temp_dir().join(format!("blitz-full-width-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let rustc=std::env::var_os("RUSTC").unwrap_or_else(||"rustc".into());
    let cc=std::env::var_os("CC").unwrap_or_else(||"cc".into());
    let cases=[
        ("x+0x1234_5678i32", 298), ("let a=[0b1010,0o52];a[1usize]+x", 100000), ("-0x8000_0000i32", 0),
        ("x", 298), ("x", -2147483648), ("x", 2147483647),
        ("x*65536", 32767), ("x+1", 2147483647),
        ("x/5", -123456789), ("x%65537", -123456789),
        ("if x<0 {123456789} else {987654321}", -1),
        ("let mut a=[100000,200000,300000];a[2]=x;a[2]+123456789", 2),
        ("let mut i=0;let mut s=0;while i<x {i=i+1;s=s+100000;} s", 10),
        ("if x<2147483647 {123456789} else {0}", -2147483648),
        ("if x > -2147483648 {987654321} else {0}", 2147483647),
        ("if x==0 || 100/x>1 {123456789} else {0}", 0),
        ("let mut i=0;let mut s=0;while i<x {i=i+1;if i==3 {continue;} if i==7 {break;} s=s+i*100000;} s", 10),
    ];
    let harness=dir.join("harness.c");
    fs::write(&harness,"#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <inttypes.h>\nextern int32_t answer(int32_t);\nint main(int argc,char **argv){if(argc!=2)return 1; printf(\"%\" PRId32 \"\\n\",answer((int32_t)strtoll(argv[1],0,10)));return 0;}\n").unwrap();
    for (i,(body,input)) in cases.iter().enumerate(){
        let src=dir.join("case.rs");let obj=dir.join("case.o");let native=dir.join("native");let reference=dir.join("reference");
        let function=format!("fn answer(x:i32)->i32{{{body}}}");
        fs::write(&src,&function).unwrap();
        let out=Command::new(env!("CARGO_BIN_EXE_blitz")).arg("native").arg(&src).arg("-o").arg(&obj).args(["--emit","object"]).env("PATH","/nonexistent").env("RUSTC","/nonexistent").output().unwrap();
        assert!(out.status.success(),"Blitz case {i}: {}",String::from_utf8_lossy(&out.stderr));
        let out=Command::new(&cc).arg(&harness).arg(&obj).arg("-o").arg(&native).output().unwrap();
        assert!(out.status.success(),"C harness case {i}: {}",String::from_utf8_lossy(&out.stderr));
        fs::write(&src,format!("{function} fn main(){{let x:i32=std::env::args().nth(1).unwrap().parse().unwrap();println!(\"{{}}\",answer(x));}}")).unwrap();
        let out=Command::new(&rustc).args(["--edition=2024","-C","overflow-checks=off"]).arg(&src).arg("-o").arg(&reference).output().unwrap();
        assert!(out.status.success(),"rustc case {i}: {}",String::from_utf8_lossy(&out.stderr));
        let a=Command::new(&native).arg(input.to_string()).output().unwrap();
        let b=Command::new(&reference).arg(input.to_string()).output().unwrap();
        assert!(a.status.success() && b.status.success(),"case {i} execution failed");
        // ARM64 uses a no-argument entry wrapper; preserve the full W0 result.
        let arm=dir.join("arm.bin");
        fs::write(&src,format!("{function} fn main()->i32{{answer({input})}}")).unwrap();
        let out=Command::new(env!("CARGO_BIN_EXE_blitz")).arg("arm64").arg(&src).arg("-o").arg(&arm).env("PATH","/nonexistent").env("RUSTC","/nonexistent").output().unwrap();
        assert!(out.status.success(),"ARM64 case {i}: {}",String::from_utf8_lossy(&out.stderr));
        let vm=Command::new(env!("CARGO_BIN_EXE_blitz")).arg("vm-arm64").arg(&arm).output().unwrap();
        assert!(vm.status.success(),"VM case {i}: {}",String::from_utf8_lossy(&vm.stderr));
        let arm_result=String::from_utf8(vm.stdout).unwrap().trim().parse::<u32>().unwrap() as i32;
        let actual=String::from_utf8(a.stdout).unwrap().trim().parse::<i32>().unwrap();
        let expected=String::from_utf8(b.stdout).unwrap().trim().parse::<i32>().unwrap();
        assert_eq!(actual,expected,"case {i}: {body}, input {input}");
        assert_eq!(arm_result,expected,"ARM64 case {i}: {body}, input {input}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn signed_wide_x86_matches_rustc() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let dir=std::env::temp_dir().join(format!("blitz-i64-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let source="fn helper(a:i64,b:i32,c:i64,d:i32,e:i64,f:i64)->i64{a+c+e+f} fn answer(x:i64)->i64{let mut y=x*4294967296i64; if x<0i64 {y=y/3i64;} else {y=y%99999999999i64;} helper(y,1,-7i64,2,4294967296i64,3i64)}";
    let src=dir.join("case.rs");let obj=dir.join("case.o");let harness=dir.join("h.c");let native=dir.join("native");let reference=dir.join("reference");
    fs::write(&src,source).unwrap();
    assert!(Command::new(env!("CARGO_BIN_EXE_blitz")).args(["native"]).arg(&src).arg("-o").arg(&obj).args(["--emit","object"]).env("PATH","/nonexistent").status().unwrap().success());
    fs::write(&harness,"#include <stdio.h>\n#include <stdlib.h>\nextern long long answer(long long);\nint main(int argc,char **argv){printf(\"%lld\\n\",answer(strtoll(argv[1],0,10)));}\n").unwrap();
    assert!(Command::new("cc").arg(&harness).arg(&obj).arg("-o").arg(&native).status().unwrap().success());
    fs::write(&src,format!("{source} fn main(){{println!(\"{{}}\",answer(std::env::args().nth(1).unwrap().parse().unwrap()));}}")).unwrap();
    assert!(Command::new(std::env::var_os("RUSTC").unwrap_or_else(||"rustc".into())).args(["-C","overflow-checks=off"]).arg(&src).arg("-o").arg(&reference).status().unwrap().success());
    for x in [0i64,1,-1,123456789,-123456789,i64::MAX,i64::MIN] {let a=Command::new(&native).arg(x.to_string()).output().unwrap();let b=Command::new(&reference).arg(x.to_string()).output().unwrap();assert!(a.status.success()&&b.status.success());assert_eq!(a.stdout,b.stdout,"input {x}"); let m=blitz::ir::compile_source(&format!("{source} fn main()->i32{{let v=answer({x}i64); if v=={}i64 {{42}}else{{0}}}}",String::from_utf8_lossy(&b.stdout).trim())).unwrap(); let code=blitz::arm_codegen::compile(&m).unwrap(); assert_eq!(blitz::arm64::Cpu::default().run(&code,10000),Ok(42),"ARM64 input {x}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unsigned_x86_matches_rustc() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let dir=std::env::temp_dir().join(format!("blitz-unsigned-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (ty,cty,max) in [("u32","uint32_t",u32::MAX as u64),("u64","uint64_t",u64::MAX),("usize","size_t",u64::MAX)] {
        let source=format!("fn helper(x:{ty},y:{ty})->{ty}{{x+y}} fn answer(x:{ty})->{ty}{{let mut y=x; if x>7{ty} {{y=x/3{ty}+x%5{ty};}} if x<=7{ty} {{y=x*9{ty};}} if x>=8{ty} && x<{max}{ty} {{y=y-1{ty};}} helper(y,{max}{ty})}}");
        let src=dir.join("case.rs");let obj=dir.join("case.o");let h=dir.join("h.c");let native=dir.join("native");let reference=dir.join("reference");
        fs::write(&src,&source).unwrap();
        assert!(Command::new(env!("CARGO_BIN_EXE_blitz")).arg("native").arg(&src).arg("-o").arg(&obj).args(["--emit","object"]).env("PATH","/nonexistent").status().unwrap().success());
        fs::write(&h,format!("#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\nextern {cty} answer({cty});\nint main(int argc,char **argv){{printf(\"%llu\\n\",(unsigned long long)answer(({cty})strtoull(argv[1],0,10)));}}\n")).unwrap();
        assert!(Command::new("cc").arg(&h).arg(&obj).arg("-o").arg(&native).status().unwrap().success());
        fs::write(&src,format!("{source} fn main(){{println!(\"{{}}\",answer(std::env::args().nth(1).unwrap().parse().unwrap()));}}")).unwrap();
        assert!(Command::new(std::env::var_os("RUSTC").unwrap_or_else(||"rustc".into())).args(["-C","overflow-checks=off"]).arg(&src).arg("-o").arg(&reference).status().unwrap().success());
        for x in [0,1,7,8,max/2,max/2+1,max-1,max] {let a=Command::new(&native).arg(x.to_string()).output().unwrap();let b=Command::new(&reference).arg(x.to_string()).output().unwrap();assert!(a.status.success()&&b.status.success());assert_eq!(a.stdout,b.stdout,"{ty} input {x}");let expected=String::from_utf8_lossy(&b.stdout);let m=blitz::ir::compile_source(&format!("{source} fn main()->i32{{if answer({x}{ty})=={}{ty} {{42}}else{{0}}}}",expected.trim())).unwrap();let code=blitz::arm_codegen::compile(&m).unwrap();assert_eq!(blitz::arm64::Cpu::default().run(&code,10000),Ok(42),"ARM64 {ty} input {x}");}
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dynamic_usize_arrays_match_rustc() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let dir=std::env::temp_dir().join(format!("blitz-index-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src=dir.join("case.rs");let native=dir.join("native");let reference=dir.join("reference");
    for (ty,a,b,c,delta) in [("i32","-10","20","30","7"),("u32","4000000000","20","30","7"),("i64","-4294967296","8589934592","30","7"),("u64","9223372036854775808","8589934592","30","7"),("usize","9223372036854775808","8589934592","30","7")] {
        let function=format!("fn answer(i:usize)->{ty}{{let mut a=[{a}{ty},{b}{ty},{c}{ty}];a[i]=a[i]+{delta}{ty};a[i]}} ");
        fs::write(&src,format!("{function} fn main(){{println!(\"{{}}\",answer(std::env::args().nth(1).unwrap().parse().unwrap()));}}")).unwrap();
        assert!(Command::new("rustc").arg(&src).arg("-o").arg(&reference).status().unwrap().success());
        for i in [0u64,1,2] {
            let output=Command::new(&reference).arg(i.to_string()).output().unwrap();assert!(output.status.success());
            let expected=String::from_utf8(output.stdout).unwrap();
            let source=format!("{function} fn main()->i32{{if answer({i}usize)=={}{ty}{{42}}else{{0}}}}",expected.trim());
            let mut m=blitz::ir::compile_source(&source).unwrap();blitz::optimizer::optimize(&mut m);
            if native.exists() { fs::remove_file(&native).unwrap(); }
            fs::write(&native,blitz::native::executable(&m).unwrap()).unwrap();
            use std::os::unix::fs::PermissionsExt;fs::set_permissions(&native,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&native).status().unwrap().code(),Some(42),"{ty} {i}");
            assert_eq!(blitz::arm64::Cpu::default().run(&blitz::arm_codegen::compile(&m).unwrap(),10000),Ok(42),"{ty} {i}");
        }
    }
    for i in ["3usize","4294967296usize","9223372036854775808usize","18446744073709551615usize","-1i32"] {
        for body in ["let v=a[i];0","a[i]=42i64;0"] {
            let source=format!("fn main()->i32{{let mut a=[1i64,2i64,3i64];let i={i};{body}}}");
            let m=blitz::ir::compile_source(&source).unwrap();
            if native.exists() { fs::remove_file(&native).unwrap(); }
            fs::write(&native,blitz::native::executable(&m).unwrap()).unwrap();
            use std::os::unix::fs::PermissionsExt;fs::set_permissions(&native,fs::Permissions::from_mode(0o700)).unwrap();
            use std::os::unix::process::ExitStatusExt;
            assert_eq!(Command::new(&native).status().unwrap().signal(),Some(4),"{source}");
            assert!(blitz::arm64::Cpu::default().run(&blitz::arm_codegen::compile(&m).unwrap(),10000).unwrap_err().contains("trap"),"{source}");
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn bitwise_matches_rustc() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let dir=std::env::temp_dir().join(format!("blitz-bitwise-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src=dir.join("case.rs");let native=dir.join("native");let reference=dir.join("reference");
    for (ty,inputs) in [("i32",["0","-1","-2147483648","2147483647"]),("i64",["0","-1","-9223372036854775808","9223372036854775807"]),("u32",["0","1","2147483648","4294967295"]),("u64",["0","1","9223372036854775808","18446744073709551615"]),("usize",["0","1","9223372036854775808","18446744073709551615"])] {
        let function=format!("fn answer(x:{ty})->{ty}{{!x & 15{ty} | x ^ 3{ty} + 2{ty}}}");
        fs::write(&src,format!("{function} fn main(){{println!(\"{{}}\",answer(std::env::args().nth(1).unwrap().parse().unwrap()));}}")).unwrap();
        assert!(Command::new("rustc").arg(&src).arg("-o").arg(&reference).status().unwrap().success());
        for x in inputs {
            let out=Command::new(&reference).arg(x).output().unwrap();assert!(out.status.success());let expected=String::from_utf8(out.stdout).unwrap();
            for expression in [format!("answer({x}{ty})"),format!("!{x}{ty} & 15{ty} | {x}{ty} ^ 3{ty} + 2{ty}")] {
                let source=format!("{function} fn folded()->{ty}{{{expression}}} fn main()->i32{{if folded()=={}{ty}{{42}}else{{0}}}}",expected.trim());
                let mut m=blitz::ir::compile_source(&source).unwrap();blitz::optimizer::optimize(&mut m);
            if native.exists() { fs::remove_file(&native).unwrap(); }
                fs::write(&native,blitz::native::executable(&m).unwrap()).unwrap();
                use std::os::unix::fs::PermissionsExt;fs::set_permissions(&native,fs::Permissions::from_mode(0o700)).unwrap();
                assert_eq!(Command::new(&native).status().unwrap().code(),Some(42),"{source}");
                assert_eq!(blitz::arm64::Cpu::default().run(&blitz::arm_codegen::compile(&m).unwrap(),10000),Ok(42),"{source}");
            }
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn shifts_match_rustc_and_trap_invalid_counts() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let dir=std::env::temp_dir().join(format!("blitz-shifts-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src=dir.join("case.rs");let native=dir.join("native");let reference=dir.join("reference");
    use std::os::unix::{fs::PermissionsExt,process::ExitStatusExt};
    for (ty,bits,x) in [("i32",32,"-2147483648"),("i64",64,"-9223372036854775808"),("u32",32,"4294967295"),("u64",64,"18446744073709551615"),("usize",64,"18446744073709551615")] {
        let function=format!("fn answer(x:{ty},n:{ty})->{ty}{{(x >> n) ^ (x << n)}}");
        fs::write(&src,format!("{function} fn main(){{println!(\"{{}}\",answer({x}{ty},std::env::args().nth(1).unwrap().parse().unwrap()));}}")).unwrap();
        assert!(Command::new("rustc").arg(&src).arg("-o").arg(&reference).status().unwrap().success());
        for n in [0,1,bits/2,bits-1] {
            let out=Command::new(&reference).arg(n.to_string()).output().unwrap();assert!(out.status.success());let expected=String::from_utf8(out.stdout).unwrap();
            for expression in [format!("answer({x}{ty},{n}{ty})"),format!("({x}{ty} >> {n}{ty}) ^ ({x}{ty} << {n}{ty})")] {
                let source=format!("{function} fn folded()->{ty}{{{expression}}} fn main()->i32{{if folded()=={}{ty}{{42}}else{{0}}}}",expected.trim());
                let mut m=blitz::ir::compile_source(&source).unwrap();blitz::optimizer::optimize(&mut m);
                if native.exists(){fs::remove_file(&native).unwrap();}fs::write(&native,blitz::native::executable(&m).unwrap()).unwrap();fs::set_permissions(&native,fs::Permissions::from_mode(0o700)).unwrap();
                assert_eq!(Command::new(&native).status().unwrap().code(),Some(42),"{source}");
                assert_eq!(blitz::arm64::Cpu::default().run(&blitz::arm_codegen::compile(&m).unwrap(),10000),Ok(42),"{source}");
            }
        }
        for n in [bits.to_string(),if ty.starts_with('i'){"-1".into()}else if bits==32{"4294967295".into()}else{"18446744073709551615".into()}] {
            for op in ["<<",">>"] {
                let source=format!("fn main()->i32{{let unused=1{ty} {op} {n}{ty};42}}");
                let mut m=blitz::ir::compile_source(&source).unwrap();blitz::optimizer::optimize(&mut m);
                if native.exists(){fs::remove_file(&native).unwrap();}fs::write(&native,blitz::native::executable(&m).unwrap()).unwrap();fs::set_permissions(&native,fs::Permissions::from_mode(0o700)).unwrap();
                assert_eq!(Command::new(&native).status().unwrap().signal(),Some(4),"{source}");
                assert!(blitz::arm64::Cpu::default().run(&blitz::arm_codegen::compile(&m).unwrap(),10000).unwrap_err().contains("trap"),"{source}");
            }
        }
    }
    let m=blitz::ir::compile_source("fn main()->i32{1+2<<3+1}").unwrap();
    assert_eq!(blitz::arm64::Cpu::default().run(&blitz::arm_codegen::compile(&m).unwrap(),10000),Ok(48));
    fs::remove_dir_all(dir).unwrap();
}
