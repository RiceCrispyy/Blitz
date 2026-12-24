//! Integration tests: execute REAL x86-64 binaries generated without rustc.
#![cfg(all(target_os="linux",target_arch="x86_64"))]
use std::{fs,process::Command,path::PathBuf,sync::atomic::{AtomicUsize,Ordering}};
static COUNTER:AtomicUsize=AtomicUsize::new(0);
fn temp(name:&str)->PathBuf {std::env::temp_dir().join(format!("blitz-native-{}-{}-{name}",std::process::id(),COUNTER.fetch_add(1,Ordering::Relaxed)))}
fn cmd(source:&str,emit:&str)->(std::process::Output,PathBuf){
    let input=temp("input.rs");let output=temp(if emit=="object"{"out.o"}else{"out"});
    fs::write(&input,source).unwrap();
    let result=Command::new(env!("CARGO_BIN_EXE_blitz")).arg("native").arg(&input)
        .arg("-o").arg(&output).arg("--emit").arg(emit)
        .env("RUSTC","/this/does/not/exist/rustc")
        .env("PATH", "/this/does/not/exist")
        .output().unwrap();
    fs::remove_file(input).unwrap();
    (result,output)
}
fn check(source:&str,expected:i32){
    let (res,path)=cmd(source,"exe");
    assert!(res.status.success(),"stderr: {}",String::from_utf8_lossy(&res.stderr));
    let run=Command::new(&path).output().unwrap();
    assert_eq!(run.status.code(),Some(expected),"program exit mismatch for {source}");
    fs::remove_file(path).unwrap();
}
#[test] fn independent_machine_code_execution(){
    check("fn twice(x:i32)->i32{x*2} fn main()->i32{twice(7)+3}",17);
    check("fn main()->i32{100/5+11%4}",23);
    check("fn f(a:i32,b:i32,c:i32,d:i32,e:i32,f:i32)->i32{a+b+c+d+e+f} fn main()->i32{f(1,2,3,4,5,6)}",21);
    check("fn main(){let x:i32=3*5;}",0);
    check("fn main()->i32{let x=10;let y=3;x-y*2}",4);
}
#[test] fn native_real_elf_and_relocation(){
    let (r,p)=cmd("fn double(x:i32)->i32{x*2} fn main()->i32{double(9)}","object");
    assert!(r.status.success(),"{}",String::from_utf8_lossy(&r.stderr));
    let bytes=fs::read(&p).unwrap();
    assert_eq!(&bytes[..4],b"\x7fELF");
    let status=Command::new("readelf").arg("--relocs").arg(&p).output().unwrap();
    assert!(String::from_utf8_lossy(&status.stdout).contains("R_X86_64_PLT32"));
    fs::remove_file(p).unwrap();
}
#[test] fn invalid_source_is_rejected(){
    for src in ["fn main()->i32{unknown}","fn main()->i32{missing(1)}", "fn main(){let x=10/0;}"] {
        let (r,p)=cmd(src,"object");
        if src.contains("10/0") { // code generation intentionally preserves potential trap
            assert!(r.status.success());fs::remove_file(p).unwrap();
        } else {assert!(!r.status.success());}
    }
}
#[test] fn no_main_rejected_for_executable(){
    let (r,_) = cmd("fn just_a_function()->i32{8}","exe");
    assert!(!r.status.success());
}
#[test] fn static_executable_without_external_tools(){
    let (r,p)=cmd("fn main()->i32{later(6)} fn later(x:i32)->i32{earlier(x)+1} fn earlier(x:i32)->i32{x*3}","exe");
    assert!(r.status.success(),"{}",String::from_utf8_lossy(&r.stderr));
    let b=fs::read(&p).unwrap();
    assert_eq!(u16::from_le_bytes(b[16..18].try_into().unwrap()),2);
    let headers=Command::new("readelf").args(["-l"]).arg(&p).output().unwrap();
    let headers=String::from_utf8_lossy(&headers.stdout);
    assert!(headers.contains("GNU_STACK"));assert!(!headers.contains("INTERP"));
    assert_eq!(Command::new(&p).status().unwrap().code(),Some(19));
    fs::remove_file(p).unwrap();
}
#[test] fn conditional_execution_and_boolean_calls(){
    check("fn choose(x:i32)->i32{if x<0 {11} else {22}} fn main()->i32{choose(-1)+choose(1)}",33);
    check("fn pred(x:i32)->bool{x>=3} fn main()->i32{let b:bool=pred(4);if b==true {if 2+3*4!=14 {99} else {17}} else {0}}",17);
    check("fn main()->i32{if false {1/0} else {42}}",42);
    check("fn main()->i32{if true {43} else {1/0}}",43);
    check("fn main()->i32{if -3<=-3 {if 4>3 {9} else {0}} else {0}}",9);
}
#[test] fn conditional_type_errors(){
    for src in ["fn main()->i32{if 1 {2} else {3}}","fn main()->i32{if true {1} else {false}}","fn main()->i32{true+1}","fn main()->i32{if true<false {1} else {2}}"]{let (r,_)=cmd(src,"exe");assert!(!r.status.success(),"{src}");}
}
#[test] fn mutable_loops_and_scope(){
    check("fn sum(n:i32)->i32{let mut total=0;let mut i=1;while i<=n {total=total+i;i=i+1;}total} fn main()->i32{sum(10)}",55);
    check("fn main()->i32{let mut x=3;let y=x;x=9;y+x}",12);
    check("fn main()->i32{let mut x=0;let mut i=0;while i<3 {let mut j=0;while j<4 {x=x+1;j=j+1;}i=i+1;}x}",12);
    check("fn main()->i32{let mut x=7;while false {x=1/0;}x}",7);
    check("fn main()->i32{let mut x=1;let mut go=true;while go {let x=9;go=false;}x}",1);
    check("fn main()->i32{while true {return 42;}0}",42);
    check("fn main()->i32{let mut x=1;let mut y=x;x=5;y=y+2;x+y}",8);
}
#[test] fn mutable_loop_errors(){
    for src in ["fn main(){let x=1;x=2;}","fn main(){let mut x=1;x=false;}","fn main(){while 1 {}}","fn main(){while false {let x=1;}x;}","fn main(){x=1;}","fn main(){while false {let x=1;let x=2;}}"] {let (r,_)=cmd(src,"exe");assert!(!r.status.success(),"{src}");}
}
#[test] fn register_allocation_pressure_and_abi(){
    check("fn calc(a:i32,b:i32)->i32{let x=a+b;let y=a-b;x*y+3} fn main()->i32{calc(9,4)}",68);
    check("fn f(a:i32,b:i32,c:i32,d:i32,e:i32,f:i32)->i32{(e-f)*(a+b)+c+d} fn main()->i32{f(1,2,3,4,9,5)}",19);
    check("fn f(a:i32,b:i32)->i32{a/b+a%b} fn main()->i32{f(23,5)}",7);
    check("fn f(a:i32,b:i32)->bool{a<b} fn main()->i32{if f(2,3){7}else{9}}",7);
    check("fn f(a:i32)->i32{a+1} fn g(a:i32)->i32{let x=a*2;f(a)+x} fn main()->i32{g(8)}",25);
}
#[test] fn scalarized_aggregates(){
    check("struct Label {width:i32,height:i32,quantity:i32} fn main()->i32{let label=Label{quantity:3,width:4,height:6};label.width*label.height*label.quantity}",72);
    check("fn main()->i32{let mut x=4;let a=[x,2,3];x=9;a[0]+a[2]}",7);
    check("struct S{b:bool} fn main()->i32{let s=S{b:true};if s.b {7}else{0}}",7);
    check("fn main()->i32{let a=[4];let mut go=true;while go{let a=2;go=false;}a[0]}",4);
}
#[test] fn aggregate_errors(){
    for src in ["struct S{x:i32} fn main(){let s=S{x:true};}","struct S{x:i32,y:i32} fn main(){let s=S{x:1};}","struct S{x:i32} fn main(){let s=S{x:1,x:2};}","fn main()->i32{let a=[1,2];a[2]}","fn main(){let a=[1,true];}","fn main(){let a=[1];while false{let a=2;a[0];}}"]{let (r,_)=cmd(src,"exe");assert!(!r.status.success(),"{src}");}
}
#[test] fn memory_backed_arrays_and_mutable_fields(){
    check("struct Label{width:i32,height:i32,quantity:i32} fn main()->i32{let mut label=Label{width:4,height:6,quantity:3};label.quantity=5;let values=[10,20,30,40];let mut i=0;let mut total=0;while i<4{total=total+values[i];i=i+1;}label.width*label.height*label.quantity+total}",220);
    check("struct S{x:i32} fn main()->i32{let mut s=S{x:2};let old=s.x;s.x=7;old+s.x}",9);
    check("fn main()->i32{let a=[false,true];let i=1;if a[i]{42}else{0}}",42);
    check("fn f(i:i32)->i32{let a=[10,20,30];a[i+1]} fn main()->i32{f(1)}",30);
}
#[test] fn indexed_bounds_and_field_errors(){
    use std::os::unix::process::ExitStatusExt;
    for index in ["-1","3"] {let (r,p)=cmd(&format!("fn main()->i32{{let a=[1,2,3];let i={index};a[i]}}"),"exe");assert!(r.status.success());assert_eq!(Command::new(&p).status().unwrap().signal(),Some(4));fs::remove_file(p).unwrap();}
    for src in ["struct S{x:i32} fn main(){let s=S{x:1};s.x=2;}","struct S{x:i32} fn main(){let mut s=S{x:1};s.x=true;}","fn main()->i32{let a=[1];a[true]}"] {let (r,_)=cmd(src,"exe");assert!(!r.status.success(),"{src}");}
}

#[test] fn mutable_array_writes(){
 check("fn main()->i32{let mut a=[10,20,30,40];let mut i=0;while i<4{a[i]=a[i]*2;i=i+1;}a[0]+a[1]+a[2]+a[3]}",200);
 check("fn main()->i32{let mut a=[3,4];let old=a[0];a[0]=9;old+a[0]}",12);
 check("fn main()->i32{let mut a=[false,true];let i=0;a[i]=true;if a[0]{42}else{0}}",42);
}
#[test] fn indexed_write_errors(){
 use std::os::unix::process::ExitStatusExt;
 for index in ["-1","2"] {let (r,p)=cmd(&format!("fn main(){{let mut a=[1,2];let i={index};a[i]=9;}}"),"exe");assert!(r.status.success());assert_eq!(Command::new(&p).status().unwrap().signal(),Some(4));fs::remove_file(p).unwrap();}
 for src in ["fn main(){let a=[1];a[0]=2;}","fn main(){let mut a=[1];a[0]=true;}","fn main(){let mut a=[1];a[1]=2;}","fn main(){let mut a=[1];a[true]=2;}"]{let(r,_)=cmd(src,"exe");assert!(!r.status.success(),"{src}");}
}

#[test] fn compact_stack_slots_and_indexed_access(){
 check("fn f(i:i32)->i32{let mut a=[11,22,33];let mut b=[44,55,66];a[i]=77;b[i]=88;a[0]+a[1]+a[2]+b[0]+b[1]+b[2]} fn main()->i32{f(1)-100}",219);
 check("fn f(i:i32)->i32{let a=[10,20,30];a[i]} fn main()->i32{f(0)+f(2)}",40);
 let (r,p)=cmd("fn f(i:i32)->i32{let mut a=[1,2,3];a[i]=9;a[i]} fn main()->i32{f(1)}","object");
 assert!(r.status.success());let b=fs::read(&p).unwrap();
 assert!(b.windows(3).any(|w|w==[0x89,0x8c,0x85]));
 assert!(b.windows(3).any(|w|w==[0x8b,0x84,0x85]));
 fs::remove_file(p).unwrap();
}

#[test] fn ascending_array_layout(){
 use blitz::ir::{compile_source,Op};
 let m=compile_source("fn f(i:i32)->i32{let mut a=[11,22,33];a[i]=44;a[i]+a[0]}").unwrap();
 let ops=&m.procedures[0].operations;
 let base=ops.iter().find_map(|o|if let Op::IndexedStore{base,..}=o{Some(*base)}else{None}).unwrap();
 let copies:Vec<_>=ops.iter().filter_map(|o|if let Op::Copy{id,..}=o{Some(*id)}else{None}).collect();
 assert_eq!(&copies[..3],&[base-2,base-1,base]);
 check("fn f(i:i32)->i32{let mut a=[11,22,33];a[i]=44;a[0]+a[1]+a[2]} fn main()->i32{f(0)+f(2)}",176);
}

#[test] fn short_circuit_logic(){
 check("fn main()->i32{if false && (1/0==0) || true {42}else{0}}",42);
 check("fn main()->i32{if true || (1/0==0) {43}else{0}}",43);
 check("fn main()->i32{if !false && 2+3*4==14 && !true==false {44}else{0}}",44);
 check("fn main()->i32{if true || false && false {45}else{0}}",45);
 check("fn main()->i32{let mut i=0;while i<5 && !(i==3){i=i+1;}i}",3);
 for src in ["fn main(){let x=1&true;}","fn main(){let x=false && 1;}","fn main(){let x=true || 1;}"]{let(r,_)=cmd(src,"exe");assert!(!r.status.success(),"{src}");}
}

#[test] fn loop_transfers(){
 check("fn main()->i32{let mut i=0;while i<5{i=i+1;break;}i}",1);
 check("fn main()->i32{let mut i=0;while i<5{i=i+1;continue;}i}",5);
 check("fn main()->i32{let mut i=0;let mut n=0;while i<4{i=i+1;while true{n=n+2;break;}continue;}n}",8);
 check("fn main()->i32{let mut i=0;while false{break;}i}",0);
 for src in ["fn main(){break;}","fn main(){continue;}"]{let(r,_)=cmd(src,"exe");assert!(!r.status.success(),"{src}");}
}

#[test] fn conditional_statement_blocks(){
 check("fn main()->i32{let mut i=0;let mut total=0;while i<10{i=i+1;if i==3{continue;}if i==6{break;}total=total+i;}total}",12);
 check("fn f(x:i32)->i32{if x==1{return 10;}else if x==2{return 20;}else{return 30;}} fn main()->i32{f(1)+f(2)+f(3)}",60);
 check("fn main()->i32{let mut x=1;if true{let x=9;}else{x=5;}if false{x=8;}x}",1);
 check("fn main()->i32{let mut a=[1,2];if true{a[1]=40;}else{a[0]=9;}a[0]+a[1]}",41);
 for src in ["fn main(){if 1{let x=2;}}","fn main(){if true{break;}}","fn main(){if true{let x=2;}let y=x;}"]{let(r,_)=cmd(src,"exe");assert!(!r.status.success(),"{src}");}
}

#[test] fn conditional_static_reference_provenance(){
    // Both branches must originate in static storage, including when a
    // conditional forwards through a static-returning function.
    check("static LEFT:i32=19; static RIGHT:i32=23; fn pick(flag:bool)->&'static i32{if flag {&LEFT} else {&RIGHT}} fn main()->i32{let a=pick(true);let b=pick(false);*a+*b}",42);
    check("static LEFT:i32=19; static RIGHT:i32=23; fn left()->&'static i32{&LEFT} fn pick(flag:bool)->&'static i32{if flag {left()} else {&RIGHT}} fn main()->i32{let a=pick(true);let b=pick(false);*a+*b}",42);
    for source in [
        "static GOOD:i32=5; fn pick(flag:bool)->&'static i32{let local:i32=7; if flag {&GOOD} else {&local}} fn main()->i32{let r=pick(true);*r}",
        "static GOOD:i32=5; fn pick(flag:bool)->&'static i32{let local:i32=7; if flag {&local} else {&GOOD}} fn main()->i32{let r=pick(false);*r}",
    ]{
        let (result,path)=cmd(source,"exe");
        assert!(!result.status.success(),"invalid lifetime upgrade accepted: {source}");
        let _=fs::remove_file(path);
    }
}

#[test]
fn native_outputs_do_not_replace_their_source() {
    use std::os::unix::fs::{MetadataExt, symlink};

    let dir = temp("source-aliases");
    fs::create_dir(&dir).unwrap();
    fs::create_dir(dir.join("sub")).unwrap();
    let input = dir.join("main.rs");
    let source = b"fn main()->i32{42}";
    fs::write(&input, source).unwrap();
    fs::hard_link(&input, dir.join("linked.rs")).unwrap();
    symlink("main.rs", dir.join("redirect.rs")).unwrap();
    let inode = input.metadata().unwrap().ino();

    for args in [
        &["native"][..],
        &["native", "--emit", "exe"],
        &["native", "--emit", "object"],
        &["native-host"],
    ] {
        for alias in ["main.rs", "sub/../main.rs", "linked.rs", "redirect.rs"] {
            let result = Command::new(env!("CARGO_BIN_EXE_blitz"))
                .current_dir(&dir)
                .env_remove("BLITZ_BACKEND")
                .arg(args[0]).args(["main.rs", "-o", alias]).args(&args[1..])
                .output().unwrap();
            let error = String::from_utf8_lossy(&result.stderr);
            assert_eq!(result.status.code(), Some(1), "{args:?} {alias}: {error}");
            assert!(error.contains("output would overwrite source"), "{error}");
            assert_eq!(fs::read(&input).unwrap(), source);
            assert_eq!(dir.join(alias).metadata().unwrap().ino(), inode);
            assert!(dir.join("redirect.rs").is_symlink());
        }
    }

    // Distinct files are valid destinations even if their contents are identical.
    for emit in ["exe", "object"] {
        let output = dir.join(emit);
        fs::write(&output, source).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_blitz"))
            .current_dir(&dir)
            .args(["native", "main.rs", "-o", emit, "--emit", emit])
            .output().unwrap();
        assert!(result.status.success(), "{result:?}");
        assert!(fs::read(output).unwrap().starts_with(b"\x7fELF"));
        assert_eq!(fs::read(&input).unwrap(), source);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn native_literal_output_matches_real_rust() {
    let dir = temp("literal-output");
    fs::create_dir(&dir).unwrap();
    let source = r##"
        fn leaf(x: i32) -> i32 {
            let left = x * 3;
            let right = x + 2;
            print!("L\0");
            left + right
        }
        fn wide(x: i64) -> i64 {
            let high = x + 0x1020304050607080i64;
            eprint!("W");
            high
        }
        fn run() {
            println!();
            println!(r#"café \" and {{braces}}"#,);
            println!("\x41 \u{1F4A1} \t \\
                    continuation");
            eprint!("\x42\t");
            eprintln!();
            eprintln!("終");
            let mut index = 0;
            while index < 3 {
                if index == 1 { print!("middle"); }
                else { print!("side"); }
                index += 1;
            }
            if leaf(10) == 42 && wide(10i64) == 0x102030405060708ai64 {
                println!(":ok")
            } else {
                println!(":bad")
            }
        }
        fn main() { run() }
    "##;
    let original = dir.join("main.rs");
    let reference = dir.join("rustc");
    let native_bin = dir.join("native");
    fs::write(&original, source).unwrap();
    let host = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let out = Command::new(host).args(["--edition=2024", "-Awarnings"])
        .arg(&original).arg("-o").arg(&reference).output().unwrap();
    assert!(out.status.success(), "rustc: {}", String::from_utf8_lossy(&out.stderr));
    let expected = Command::new(reference).output().unwrap();
    assert!(expected.status.success());
    assert!(expected.stdout.ends_with(b"sidemiddlesideL\0:ok\n"));
    assert_eq!(expected.stderr, "B\t\n終\nW".as_bytes());

    let out = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .arg("native").arg(&original).arg("-o").arg(&native_bin)
        .env("PATH", "/nonexistent").env("RUSTC", "/nonexistent")
        .env("CARGO", "/nonexistent").output().unwrap();
    assert!(out.status.success(), "Blitz: {}", String::from_utf8_lossy(&out.stderr));
    let actual = Command::new(native_bin).output().unwrap();
    assert!(actual.status.success());
    assert_eq!(actual.stdout, expected.stdout);
    assert_eq!(actual.stderr, expected.stderr);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn native_literal_output_rejects_unsupported_syntax_and_types() {
    for (source, message) in [
        (r#"fn main(){println!("x={}", 42);}"#, "format fields"),
        (r#"fn main(){println!("literal", 42);}"#, "format arguments"),
        (r#"fn main(){println!(42);}"#, "require a string literal"),
        (r#"fn main(){eprint!();}"#, "requires a string literal"),
        (r#"fn main(){unknown!("literal");}"#, "unsupported macro"),
        (r#"fn main(){eprintln!("\x80");}"#, "exceeds ASCII"),
        (r#"fn main(){eprintln!("\u{D800}");}"#, "invalid Unicode scalar"),
        (r#"fn main(){let x=println!("literal");}"#, "unit values cannot be stored"),
        (r#"use std::io; fn main(){println!("literal");}"#, "use imports are not supported"),
    ] {
        let (r, path) = cmd(source,"exe");
        assert_eq!(r.status.code(), Some(1), "{source}");
        assert!(!path.exists(), "{source}");
        let error = String::from_utf8_lossy(&r.stderr);
        assert!(error.contains(message), "{source}: {error}");
    }
}

#[test]
fn native_literal_output_checks_write_errors() {
    use std::process::Stdio;
    let (r, p) = cmd(r#"fn main(){println!("write must succeed");}"#, "exe");
    assert!(r.status.success(), "{r:?}");
    let full = fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
    let status = Command::new(&p).stdout(Stdio::from(full)).status().unwrap();
    assert_eq!(status.code(), Some(1));
    fs::remove_file(p).unwrap();
}
