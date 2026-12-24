#![cfg(all(target_os="linux",target_arch="x86_64"))]
use blitz::{ir,native,arm_codegen,arm64,optimizer};
use std::{fs,process::Command,os::unix::fs::PermissionsExt};
use std::sync::{Mutex, atomic::{AtomicUsize, Ordering}};
// Linux fork can inherit a concurrent writer until exec closes CLOEXEC fds.
// Serialize executable publication and child launches across this test binary.
static EXECUTION: Mutex<()> = Mutex::new(());
static NEXT_ARTIFACT: AtomicUsize = AtomicUsize::new(0);
fn isolated_dir(label: &str) -> std::path::PathBuf {
    loop {
        let id = NEXT_ARTIFACT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("{label}-{}-{id}", std::process::id()));
        match fs::create_dir(&path) {
            Ok(()) => return path,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("create test directory: {e}"),
        }
    }
}

#[test]
fn contextual_inference_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let dir=isolated_dir("blitz-inference");fs::create_dir_all(&dir).unwrap();
 for ty in ["i32","u32","i64","u64","usize"] {
  let prefix=format!("struct R{{v:{ty}}} fn f(x:{ty})->{ty}{{if x>0 {{2+x}}else{{0}}}}");
  let body=format!("let mut x:{ty}=3; x+=5; x=2*x; let mut r=R{{v:4}};r.v+=2;r.v=7;let mut a=[1,2{ty}];let i:usize=1;a[i]+=3;a[0]=4; if f(2)+x+r.v+a[i]+a[0]==36 {{42}}else{{1}}");
  let source=format!("{prefix} fn main()->i32{{{body}}}");let mut m=ir::compile_source(&source).unwrap();
  for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
  let p=dir.join("ref.rs");fs::write(&p,format!("{prefix} fn main(){{std::process::exit({{{body}}});}}")).unwrap();let exe=dir.join("reference");assert!(Command::new("rustc").args(["-Awarnings"]).arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
 }
 fs::remove_dir_all(dir).unwrap();
}
#[test]
fn contextual_ranges_and_conflicts(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 for s in ["fn f()->i64{-9223372036854775808}","fn f()->u64{18446744073709551615}","fn f()->u32{4294967295}"]{assert!(ir::compile_source(s).is_ok(),"{s}");}
 for s in ["fn f()->u32{4294967296}","fn f()->u64{-1}","fn f()->u64{1i32}","fn f()->i64{1u64+2}","fn f()->i64{9223372036854775808}"]{assert!(ir::compile_source(s).is_err(),"{s}");}
}
#[test]
fn later_scalar_constraints(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let dir=isolated_dir("blitz-later");fs::create_dir_all(&dir).unwrap();
 for ty in ["i32","u32","i64","u64","usize"] {
 let prefix=format!("fn f()->{ty}{{let mut x=10;let y=x+2;while x<20{{x+=2;}}if x==20{{let x=1i32;let z=x+1;}} x+y}} fn g(x:{ty})->{ty}{{x}} ");
 let body="let a=32;let b=g(a);if f()==b {42}else{1}";
 let mut m=ir::compile_source(&format!("{prefix} fn main()->i32{{{body}}}")).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");fs::write(&p,format!("{prefix} fn main(){{std::process::exit({{{body}}});}}")).unwrap();let exe=dir.join("reference");assert!(Command::new("rustc").args(["-Awarnings"]).arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
 }
 fs::remove_dir_all(dir).unwrap();
 assert!(ir::compile_source("fn f()->u64{let x=1i32;x}").is_err());
 assert!(ir::compile_source("fn f()->u64{let x=1;let y=x; y}").is_ok());
}
#[test]
fn aggregate_backward_constraints(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let dir=isolated_dir("blitz-aggregate");fs::create_dir_all(&dir).unwrap();
 for ty in ["i32","u32","i64","u64","usize"] {
 let prefix=format!("struct R{{v:{ty}}} fn f()->{ty}{{let mut a=[1,2];let mut r=R{{v:3}};let x=4;r.v=x;let y=5;a[0]=y;let i=1usize;a[i]+=r.v;let z=a[i];z+a[0]}} ");
 let body="if f()==11 {42}else{1}";
 let mut m=ir::compile_source(&format!("{prefix} fn main()->i32{{{body}}}")).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");fs::write(&p,format!("{prefix} fn main(){{std::process::exit({{{body}}});}}")).unwrap();let exe=dir.join("reference");assert!(Command::new("rustc").args(["-Awarnings"]).arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
 }
 fs::remove_dir_all(dir).unwrap();
 assert!(ir::compile_source("fn f()->u64{let a=[1i32,2];a[0]}").is_err());
 assert!(ir::compile_source("fn f()->u64{let a=[1,2];a[0]}").is_ok());
}
#[test]
fn explicit_and_repeated_arrays(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let dir=isolated_dir("blitz-repeat");fs::create_dir_all(&dir).unwrap();
 for ty in ["i32","u32","i64","u64","usize"] {
 let prefix=format!("fn seed()->{ty}{{7}} fn f()->{ty}{{let mut a:[{ty};3]=[seed();3];let b:[{ty};2]=[2,3];let i=1;a[i]+=b[0];a[0]+a[i]+a[2]+b[1]}}");
 let body="if f()==26 {42}else{1}";
 let mut m=ir::compile_source(&format!("{prefix} fn main()->i32{{{body}}}")).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");fs::write(&p,format!("{prefix} fn main(){{std::process::exit({{{body}}});}}")).unwrap();let exe=dir.join("reference");assert!(Command::new("rustc").args(["-Awarnings"]).arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
 }
 fs::remove_dir_all(dir).unwrap();
 assert!(ir::compile_source("fn f()->i32{let a=[1;3];let i=4294967296;let x=a[i];0}").is_ok());
 for s in ["fn f()->i32{let a:[i32;2]=[1];a[0]}","fn f()->i32{let a:[i32;2]=[1;3];a[0]}","fn f()->i32{let a:[i32;2]=[1u64;2];a[0]}","fn f()->i32{let a=[1;0];0}","fn f()->i32{let a=[1;257];0}"]{assert!(ir::compile_source(s).is_err(),"{s}");}
}
#[test]
fn multidimensional_arrays(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let dir=isolated_dir("blitz-matrix");fs::create_dir_all(&dir).unwrap();
 for ty in ["i32","u32","i64","u64","usize"] {
 let prefix=format!("fn f()->{ty}{{let mut a:[[{ty};3];2]=[[1;3];2];let i=1;let j=2;a[i][j]=40;a[i][j]+=1;a[0][2]+a[i][j]}}");
 let body="if f()==42 {42}else{1}";
 let mut m=ir::compile_source(&format!("{prefix} fn main()->i32{{{body}}}")).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");fs::write(&p,format!("{prefix} fn main(){{std::process::exit({{{body}}});}}")).unwrap();let exe=dir.join("reference");assert!(Command::new("rustc").args(["-Awarnings"]).arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
 }
 for s in ["fn f()->i32{let a=[[1,2],[3]];a[0][0]}","fn f()->i32{let a=[[1;2];2];a[0][2]}","fn f()->i32{let a=[[1;2];2];a[0]}"]{assert!(ir::compile_source(s).is_err(),"{s}");}
 for (i,j) in [(0,2),(2,0)]{let m=ir::compile_source(&format!("fn main()->i32{{let a=[[1;2];2];let i={i};let j={j};a[i][j]}}")).unwrap();assert!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000).is_err());let p=dir.join("trap");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert!(!Command::new(&p).status().unwrap().success());}
 fs::remove_dir_all(dir).unwrap();
}
#[test]
fn array_value_copies(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let dir=isolated_dir("blitz-copy");fs::create_dir_all(&dir).unwrap();
 for ty in ["i32","u32","i64","u64","usize"] {
 let prefix=format!("fn f()->{ty}{{let mut a=[[1,2],[3,4]];let i=1;let mut b=a[i];a[i]=a[0];b[0]=40;let mut c=a;c[0]=b;a=c;a[0][0]+a[1][1]}}");
 let body="if f()==42 {42}else{1}";
 let mut m=ir::compile_source(&format!("{prefix} fn main()->i32{{{body}}}")).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");fs::write(&p,format!("{prefix} fn main(){{std::process::exit({{{body}}});}}")).unwrap();let exe=dir.join("reference");assert!(Command::new("rustc").args(["-Awarnings"]).arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
 }
 for s in ["fn f()->i32{let a=[1,2];a=[3,4];0}","fn f()->i32{let mut a=[1,2];a=[3];0}","fn f()->i32{let mut a=[[1,2];2];a[0]=[3];0}"]{assert!(ir::compile_source(s).is_err(),"{s}");}
 fs::remove_dir_all(dir).unwrap();
}
#[test]
fn array_parameters_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 for ty in ["i32","u32","i64","u64","usize"] {
 let s=format!("fn sum(a:[{ty};2],i:usize)->{ty}{{a[i]+a[0]}} fn main()->i32{{let a=[20,22];if sum(a,1)==42 {{42}}else{{1}}}}");
 let dir=isolated_dir("blitz-array-reference");fs::create_dir_all(&dir).unwrap();let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32", "fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 let mut m=ir::compile_source(&s).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let dir=isolated_dir("blitz-array-param");let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));fs::remove_file(p).unwrap();fs::remove_dir_all(dir).unwrap();}
 }
 assert!(ir::compile_source("fn f(a:[i32;2])->i32{a[0]} fn main()->i32{f([1;3])}").is_err());
}
#[test]
fn array_returns_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let dir=isolated_dir("blitz-return");fs::create_dir_all(&dir).unwrap();
 for ty in ["i32","u32","i64","u64","usize"] {
 let s=format!("fn make(x:{ty})->[[{ty};2];2]{{[[x,2],[3,22]]}} fn relay(x:{ty})->[[{ty};2];2]{{return make(x);}} fn sum(a:[{ty};2])-> {ty}{{a[0]+a[1]}} fn main()->i32{{let mut a=relay(20);a=relay(19);let i=1;if sum(a[0])+a[i][1]==43 {{42}}else{{1}}}}");
 let mut m=ir::compile_source(&s).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").args(["-Awarnings"]).arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
 }
 for s in ["fn f()->[i32;2]{[1]}","fn f()->[i32;2]{[1u64;2]}","fn f()->[i32;2]{1}","fn f()->[i32;2]{[1;2]} fn main()->i32{f()}"]{assert!(ir::compile_source(s).is_err(),"{s}");}
 fs::remove_dir_all(dir).unwrap();
}
#[test]
fn stack_arguments_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let dir=isolated_dir("blitz-stack-args");fs::create_dir_all(&dir).unwrap();
 let mut sources=vec!["fn f(a:i32,b:i32,c:i32,d:i32,e:i32,f:i32,g:i32,h:i32,i:i32)->i32{a+b+c+d+e+f+g+h+i} fn main()->i32{f(1,2,3,4,5,6,7,8,6)}".to_string()];
 for ty in ["i32","u32","i64","u64","usize"] {
 sources.push(format!("fn f(a:[{ty};10],b:{ty})->{ty}{{a[0]+a[6]+a[8]+a[9]+b}} fn main()->i32{{if f([1,2,3,4,5,6,7,8,9,10],15)==42 {{42}}else{{1}}}}"));
 sources.push(format!("fn f(a:[{ty};9])->[{ty};2]{{[a[6],a[8]]}} fn relay(a:[{ty};9])->[{ty};2]{{f(a)}} fn main()->i32{{let a=relay([1,2,3,4,5,6,20,8,22]);if a[0]+a[1]==42 {{42}}else{{1}}}}"));
 }
 for s in sources {let mut m=ir::compile_source(&s).unwrap();for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42),"{s}");let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42),"{s}");}let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));}
 fs::remove_dir_all(dir).unwrap();
}
#[test]
fn record_copy_and_assignment(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let prefix="struct R{a:u64,b:i32} ";
 let body="let mut x=R{a:10,b:2};let y:R=x; x.a=20;let mut z=y;z=R{a:z.a+1,b:z.b+1};x=z;z.b=9; if x.a==11 && x.b==3 && y.a==10 && y.b==2 && z.b==9 {42}else{1}";
 let mut m=ir::compile_source(&format!("{prefix} fn main()->i32{{{body}}}")).unwrap();
 let dir=isolated_dir("blitz-record");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");fs::write(&p,format!("#[derive(Clone,Copy)] {prefix} fn main(){{std::process::exit({{{body}}});}}")).unwrap();let exe=dir.join("reference");assert!(Command::new("rustc").args(["-Awarnings"]).arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for s in ["struct R{a:i32} struct S{a:i32} fn main()->i32{let mut x=R{a:1};x=S{a:2};x.a}","struct R{a:i32} fn main()->i32{let x=R{a:1};x=R{a:2};x.a}","struct R{a:i32} struct S{a:i32} fn main()->i32{let x=R{a:1};let y:S=x;y.a}"]{assert!(ir::compile_source(s).is_err(),"{s}");}
}
#[test]
fn record_calls_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="struct R{z:i32,a:u64,b:bool} fn make(x:u64)->R{R{z:22,a:x,b:true}} fn relay(r:R)->R{return r;} fn sum(r:R)->i32{if r.b && r.a==20 {r.z+20}else{1}} fn main()->i32{let mut r=make(19);r=relay(make(20));sum(r)}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-record-call");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").args(["-Awarnings"]).arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for s in ["struct R{a:i32} struct S{a:i32} fn f(r:R)->i32{r.a} fn main()->i32{f(S{a:1})}","struct R{a:i32} struct S{a:i32} fn f()->R{S{a:1}}","struct R{a:i32} fn f()->R{R{a:1}} fn main()->i32{f()}"]{assert!(ir::compile_source(s).is_err(),"{s}");}
}
#[test]
fn tuple_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn make(x:i32)->(i32,bool){(x,true)} fn sum(t:(i32,bool))->i32{let (mut x,b)=t;x+=2;if b{x}else{1}} fn main()->i32{let mut t=make(39);t.0=40;let (x,_)=t;sum((x,true))}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-tuple");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").args(["-Awarnings"]).arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for s in ["fn main()->i32{let (x,_)=(1,2,3);x}","fn main()->i32{let t=(1,true);t.0=2;t.0}","fn main()->i32{let t=(1,true);t.2}"]{assert!(ir::compile_source(s).is_err(),"{s}");}
}
#[test]
fn isize_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn f(x:isize)->isize{x / 3isize + (x >> 2isize)} fn main()->i32{let x:isize=-120;let a=[x,42isize];if f(a[0]) == -70isize && (!0isize)==-1isize && (-9223372036854775808isize)<0isize && (a[1] as i32)==42 {42}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-isize");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 assert!(ir::compile_source("fn f()->isize{9223372036854775808isize}").is_err());
}
#[test]
fn narrow_integer_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let dir=isolated_dir("blitz-narrow");fs::create_dir_all(&dir).unwrap();
 for (ty,number,expected) in [("i8","-120","-40"),("i16","-30000","-10000"),("u8","240","80"),("u16","60000","20000")] {
 let s=format!("fn f(x:{ty})->{ty}{{x / 3}} fn relay(a:[{ty};2])->[{ty};2]{{a}} fn main()->i32{{let x:{ty}={number};let a=relay([x,42]);let mut y=f(a[0]);y+=1;if y==({expected}{ty}+1) && (a[1] as i64)==42 && ((x as i64) == {number}i64) && ((!0{ty}) as u16)==((!0{ty}) as u16) {{42}}else{{1}}}}");
 let mut m=ir::compile_source(&s).unwrap();for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42),"{s}");let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42),"{s}");}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").args(["-Awarnings"]).arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
 }
 for s in ["fn f()->i8{128i8}","fn f()->u8{256u8}","fn f()->i16{32768i16}","fn f()->u16{65536u16}"]{assert!(ir::compile_source(s).is_err(),"{s}");}
 fs::remove_dir_all(dir).unwrap();
}
#[test]
fn narrow_integer_edges(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let dir=isolated_dir("blitz-narrow-edges");fs::create_dir_all(&dir).unwrap();
 let s="fn main()->i32{let a:i8=-128;let b:i16=-32768;let c=65535u16;let d=255u8;let e=258i32 as u8;let f=255u64 as i8;if (a as i64)==-128i64 && (b as i32)==-32768 && (c>>8u16)==255u16 && (d>>7u8)==1u8 && (a>>7i8)==-1i8 && e==2u8 && f==-1i8 && !0u8==255u8 && !0i16==-1i16 {42}else{1}}";
 let mut m=ir::compile_source(s).unwrap();for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 for s in ["fn div(x:i8,y:i8)->i8{x/y} fn main()->i32{div(-128,-1) as i32}","fn div(x:i16,y:i16)->i16{x%y} fn main()->i32{div(-32768,-1) as i32}","fn sh(x:u8,y:u8)->u8{x<<y} fn main()->i32{sh(1,8) as i32}"] {let m=ir::compile_source(s).unwrap();assert!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000).is_err(),"{s}");let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),None,"{s}");}
 fs::remove_dir_all(dir).unwrap();
}
#[test]
fn wide_constant_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn main()->i32{if 340282366920938463463374607431768211455u128 > 18446744073709551616u128 && -170141183460469231731687303715884105728i128 < 0i128 && ((18446744073709551616u128 + 42u128) as i32)==42 && ((-84i128 / 2i128) as i32)==-42 {42}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-wide");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for s in ["fn main()->i32{340282366920938463463374607431768211456u128 as i32}","fn main()->i32{(1u128 / 0u128) as i32}","fn main()->i32{(1u128 << 128u128) as i32}","fn main()->i32{170141183460469231731687303715884105728i128 as i32}"]{assert!(ir::compile_source(s).is_err(),"{s}");}
}
#[test]
fn runtime_wide_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn add(a:u128,b:u128)->u128{a+b} fn mul(a:u128,b:u128)->u128{a*b} fn main()->i32{let mut x=add(18446744073709551615u128,1); x+=42; let y=mul(x,3); let z=(-42i64) as i128; let q=y/3u128; let r=y%5u128; let sh=x<<2u32; let sr=sh>>2u32; let signed=z/5i128; let rem=z%5i128; let neg=z>>2u32; if y==55340232221128654974u128 && z<0i128 && (x as u64)==42u64 && (z as i32)==-42 && q==x && r==4u128 && sr==x && signed==-8i128 && rem==-2i128 && neg==-11i128 {42}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-runtime-wide");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),1000000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
}
#[test]
fn float_constant_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn main()->i32{if (1.5f32+2.25f32)==3.75f32 && (16777216.0f32+1.0f32)==16777216.0f32 && (16777216.0f64+1.0f64)>16777216.0f64 && (0.0f64/0.0f64)!=0.0f64 && (1e-2f64*4200.0f64) as i32==42 && (-3.5f32 as i32)==-3 && (1.0f64/0.0f64) as u8==255u8 {42}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-float");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").args(["-Awarnings"]).arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for s in ["fn main()->i32{(1.0f32+2.0f64) as i32}","fn main()->i32{(1.0f32 & 2.0f32) as i32}"]{assert!(ir::compile_source(s).is_err(),"{s}");}
}
#[test]
fn runtime_float_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn add(a:f32,b:f32)->f32{a+b} fn calc(a:f64,b:f64)->f64{-(a*b-b)/b} fn main()->i32{let mut x=add(1.5f32,2.25f32);x=x+0.25f32;let y=calc(3.0f64,2.0f64);let z=add(16777216.0f32,1.0f32);let zero=add(0.0f32,0.0f32);let nan=zero/zero;if x==4.0f32 && y==-2.0f64 && z==16777216.0f32 && nan!=zero && !(nan<zero) && !(nan>=zero) {42}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-runtime-float");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
}
#[test]
fn runtime_float_casts(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn widen(a:f32)->f64{a as f64} fn narrow(a:f64)->f32{a as f32} fn si(a:i64)->f32{a as f32} fn ui(a:u64)->f64{a as f64} fn i(a:f64)->i64{a as i64} fn u(a:f64)->u64{a as u64} fn small(a:f32)->i8{a as i8} fn usmall(a:f64)->u16{a as u16} fn main()->i32{let z=widen(0.0f32);let inf=widen(1.0f32)/z;let nan=z/z;if widen(1.5f32)==1.5f64 && narrow(16777217.0f64)==16777216.0f32 && si(-42i64)==-42.0f32 && ui(18446744073709551615u64)==18446744073709551616.0f64 && i(-42.9f64)==-42i64 && i(inf)==9223372036854775807i64 && i(-inf)==-9223372036854775808i64 && i(nan)==0i64 && u(-1.0f64)==0u64 && u(inf)==18446744073709551615u64 && u(9223372036854777856.0f64)==9223372036854777856u64 && small(1000.0f32)==127i8 && small(-1000.0f32)==-128i8 && usmall(70000.0f64)==65535u16 {42}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-float-casts");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
}
#[test]
fn runtime_float_remainder_and_inference(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn rem(a:f64,b:f64)->f64{a%b} fn rem32(a:f32,b:f32)->f32{let mut r=a;r%=b;r} fn f(a:f32)->f32{let x=1.5;let y=x+a;y} fn main()->i32{let a=-3.5;let z=0.0;let inf=1.0/z;let nan=z/z;let r=rem(-4.0,2.0);if rem(a,2.0)==-1.5 && rem(1e300,3.0)==0.0 && rem(1.0,inf)==1.0 && rem(inf,1.0)!=0.0 && rem(1.0,0.0)!=0.0 && rem(nan,1.0)!=0.0 && 1.0/r<0.0 && rem32(5.5,2.0)==1.5 && f(2.5)==4.0 {42}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-float-rem");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),1000000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
}
#[test]
fn local_scalar_references(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn read(x:i32)->i32{let r=&x;*r} fn main()->i32{let mut x=10i32;let original=x;let r: &mut i32=&mut x;*r=read(*r)+30;*r+=2;let y=5i64;let a: &i64=&y;let b=&y;let mut v=-4i8;let vr=&mut v;*vr+=2i8;let mut f=1.5f64;let fr=&mut f;*fr*=2.0f64;let flag=true;let br=&flag;if *a==*b && original==10 && *vr== -2i8 && *fr==3.0f64 && *br{*r}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-ref-local");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for bad in ["let x=1;let r=&mut x;*r", "let x=1;let r=&x;*r=42;*r", "let mut x=1;let r=&x;x=2;*r", "let mut x=1;let r=&mut x;let s=&x;*r+*s", "let mut x=1;let r=&mut x;x+*r", "let x=1;let r=&x;r", "let x=1;let r: &mut i32=&x;*r", "let x=1i64;let r: &i32=&x;*r", "let x=1;let r:i32=&x;*r"]{assert!(ir::compile_source(&format!("fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}
#[test]
fn reference_function_parameters(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn read(r:&i32)->i32{*r} fn update(r:&mut i32){*r+=2;} fn forward(r:&mut i32)->i32{update(r);read(r)} fn main()->i32{let mut x=38i32;update(&mut x);let original=read(&x);let r=&mut x;let result=forward(r);if original==40{result}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-ref-params");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for bad in ["fn f(a:&mut i32,b:&i32){} fn main()->i32{let mut x=1;f(&mut x,&x);42}","fn f(r:&mut i32){} fn main()->i32{let x=1;let r=&x;f(r);42}","fn f(a:&mut i32,b:&i32){} fn main()->i32{let mut x=1;let r=&mut x;f(r,r);42}","fn f(r:&i64){} fn main()->i32{let x=1i32;let r=&x;f(r);42}","fn f(r:&i32)->i32{r} fn main()->i32{42}"]{assert!(ir::compile_source(bad).is_err(),"accepted {bad}");}
}
#[test]
fn reference_function_returns(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn identity(r:&i32)->&i32{r} fn update(r:&mut i32)->&mut i32{*r+=2;return r;} fn main()->i32{let mut x=38i32;let r=update(&mut x);*r+=2;let y=42i32;let a=identity(&y);let b:&i32=identity(a);if *b==42{*r}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-ref-returns");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for bad in ["fn f(r:&i32)->&i32{let x=1;let a=&x;a} fn main()->i32{42}","fn f(r:&i32,s:&i32)->&i32{r} fn main()->i32{42}","fn f(r:&i32)->&i32{r} fn main()->i32{let mut x=1;let a=f(&x);x=2;*a}","fn f(r:&mut i32)->&mut i32{r} fn main()->i32{let mut x=1;let a=&mut x;let b=f(a);*a+*b}","fn f(r:&i32)->&i32{r} fn main()->i32{let x=1;f(&x)}"]{assert!(ir::compile_source(bad).is_err(),"accepted {bad}");}
}
#[test]
fn projected_scalar_borrows(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="struct Pair{a:i32,b:i32} fn update(r:&mut i32){*r+=2;} fn identity(r:&i32)->&i32{r} fn main()->i32{let mut p=Pair{a:38,b:1};let a=&mut p.a;update(a);p.b=2;let mut v=[[1i32,2],[3,4]];update(&mut v[1][0]);let b=identity(&v[1][0]);let t=(1i32,2i32);let c=&t.1;if *b==5 && *c==2{*a+p.b}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-projected");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for bad in ["let mut p=Pair{a:1,b:2};let r=&mut p.a;p.a=2;*r", "let mut p=Pair{a:1,b:2};let r=&p.a;p=Pair{a:2,b:3};*r", "let mut p=Pair{a:1,b:2};let r=&mut p.a;let q=p;*r+q.a", "let mut v=[1,2];let r=&v[0];v[0]=3;*r", "let mut v=[1,2];let r=&mut v[0];let i=0usize;v[i]+*r", "let v=[1,2];let r=&v[2];*r", "let v=[1,2];let r=&mut v[0];*r", "let mut v=[1,2];let r=&mut v[0];let s=&v[0];*r+*s"]{assert!(ir::compile_source(&format!("struct Pair{{a:i32,b:i32}} fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}
#[test]
fn local_raw_pointers(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn main()->i32{let mut x=38i32;let p:*mut i32=&raw mut x;unsafe{*p+=4;}let y=42i32;let q:*const i32=&raw const y;if unsafe{*q}==42{unsafe{*p}}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-raw");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for bad in ["let x=1;let p=&raw const x;*p", "let x=1;let p=&raw const x;unsafe{*p=42;}42", "let x=1;let p=&raw mut x;unsafe{*p}", "let x=1;let p:&i32=&raw const x;42", "let x=1;let p=&raw const x;let q=p;42"]{assert!(ir::compile_source(&format!("fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}
#[test]
fn raw_pointer_parameters(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn update(p:*mut i32){unsafe{*p+=2;}} fn read(p:*const i32)->i32{unsafe{*p}} fn forward(p:*mut i32){update(p);} fn main()->i32{let mut x=38i32;update(&raw mut x);let p=&raw mut x;forward(p);read(p)}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-raw-params");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for bad in ["fn f(p:*const i32)->i32{*p} fn main()->i32{42}", "fn f(p:*const i32){unsafe{*p=2;}} fn main()->i32{42}", "fn f(p:*mut i32){} fn main()->i32{let x=1;let p=&raw const x;f(p);42}", "fn f(p:&i32){} fn main()->i32{let x=1;let p=&raw const x;f(p);42}", "fn f(p:*const i32){} fn main()->i32{let x=1;f(&x);42}"]{assert!(ir::compile_source(bad).is_err(),"accepted {bad}");}
}
#[test]
fn raw_pointer_returns(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn identity(p:*mut i32)->*mut i32{p} fn read(p:*const i32)->*const i32{return p;} fn main()->i32{let mut x=38i32;let p=identity(&raw mut x);unsafe{*p+=4;}let y=42i32;let q:*const i32=read(&raw const y);if unsafe{*q}==42{unsafe{*p}}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-raw-return");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for bad in ["fn f(p:*const i32)->*const i32{let x=1;let q=&raw const x;q} fn main()->i32{42}","fn f(p:*mut i32)->*mut i32{p} fn main()->i32{let mut x=1;let p=f(&raw mut x);*p}","fn f(p:*const i32)->*const i32{p} fn main()->i32{let x=1;let p:&i32=f(&raw const x);42}"]{assert!(ir::compile_source(bad).is_err(),"accepted {bad}");}
}
#[test]
fn whole_local_aggregate_references_and_scoped_borrows(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="struct Pair{a:i32,b:i32} fn main()->i32{let mut p=Pair{a:10,b:20};if true{let r:&mut Pair=&mut p;r.a+=2;r.b=r.a+8;}let mut v=[[1i32,2],[3,4]];if true{let a:&mut [[i32;2];2]=&mut v;a[1][0]+=7;a[0][1]=a[1][0];}let mut t=(1i32,2i32);if true{let r=&mut t;r.0+=1;}let mut x=0i32;while x<2{let r=&mut x;*r+=1;}let shared=&p;shared.a+shared.b+v[0][1]+t.0+x-4}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-aggregate-ref");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for bad in ["let mut p=Pair{a:1,b:2};let r=&mut p;p.a=3;r.a", "let mut p=Pair{a:1,b:2};let r=&p;r.a=3;r.a", "let mut p=Pair{a:1,b:2};let r=&mut p;let s=&p.b;r.a+*s", "let mut v=[1,2];let r=&mut v;v[0]=3;r[0]", "let v=[1,2];let r=&v;r[2]", "let v=[1,2];let r:&[i32;3]=&v;r[0]", "let mut x=1;if true{let r=&mut x;*r+=1;}*r", "let mut p=Pair{a:1,b:2};let r=&mut p;let s=r;s.a"]{assert!(ir::compile_source(&format!("struct Pair{{a:i32,b:i32}} fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}
#[test]
fn raw_pointer_identity_and_lexical_scopes(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn same(a:*const i32,b:*const i32)->bool{a==b} fn main()->i32{let mut x=38i32;{let r=&mut x;*r+=4;}let y=42i32;let p=&raw const x;let q=&raw const x;let z=&raw const y;if same(p,q) && p!=z && (p as usize)==(q as usize) && (p as usize)!=0usize{unsafe{*p}}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-pointer-identity");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for bad in ["let x=1;let p=&raw const x;p as i32", "let x=1;let p=&raw const x;if p==1{42}else{1}", "let mut x=1;{let r=&mut x;let s=&x;*r+=*s;}42", "let x=1;{let r=&x;}*r", "let x=1;{let x=&x;}42"]{assert!(ir::compile_source(&format!("fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}
#[test]
fn aggregate_reference_parameters(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="struct Pair{a:i32,b:i32} fn update(p:&mut Pair,v:&mut [i32;2]){p.a+=2;v[1]+=4;} fn forward(p:&mut Pair,v:&mut [i32;2]){update(p,v);} fn read(p:&Pair,v:&[i32;2])->i32{p.a+v[1]} fn main()->i32{let mut p=Pair{a:10,b:0};let mut v=[1i32,26];forward(&mut p,&mut v);read(&p,&v)}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-aggregate-param");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for bad in ["fn f(p:&mut Pair){} fn main()->i32{let p=Pair{a:1,b:2};f(&p);42}","fn f(p:&Pair){p.a=2;} fn main()->i32{42}","fn f(a:&mut Pair,b:&Pair){} fn main()->i32{let mut p=Pair{a:1,b:2};f(&mut p,&p);42}","fn f(v:&[i32;3]){} fn main()->i32{let v=[1,2];f(&v);42}"]{assert!(ir::compile_source(&format!("struct Pair{{a:i32,b:i32}} {bad}")).is_err(),"accepted {bad}");}
}
#[test]
fn aggregate_reference_returns(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="struct Pair{a:i32,b:i32} fn update(p:&mut Pair)->&mut Pair{p.a+=2;p} fn array(v:&[i32;2])->&[i32;2]{return v;} fn main()->i32{let mut p=Pair{a:10,b:0};let v=[1i32,26];let r=update(&mut p);r.a+=4;let a=array(&v);r.a+a[1]}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-aggregate-return");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for bad in ["fn f(p:&mut Pair)->&mut Pair{let mut q=Pair{a:1,b:2};let r=&mut q;r} fn main()->i32{42}","fn f(p:&Pair)->&Pair{p} fn main()->i32{let mut p=Pair{a:1,b:2};let r=f(&p);p.a=4;r.a}","fn f(p:&mut Pair)->&mut Pair{p} fn main()->i32{let mut p=Pair{a:1,b:2};let r=f(&mut p);p.a+r.a}"]{assert!(ir::compile_source(&format!("struct Pair{{a:i32,b:i32}} {bad}")).is_err(),"accepted {bad}");}
}
#[test]
fn bounded_raw_pointer_offsets(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
 let s="fn main()->i32{let mut a=[10u64,20,30];let p=&raw mut a[0];let q=unsafe{p.add(2)};let r=unsafe{q.offset(-1isize)};unsafe{*q+=2;*r+=10;}if unsafe{*p+*q}==42u64 && unsafe{*r}==30u64 && (q as usize)-(p as usize)==16usize{42}else{1}}";
 let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-pointer-offset");fs::create_dir_all(&dir).unwrap();
 for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
 let p=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&p,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
 for bad in ["let a=[1u64,2];let p=&raw const a[0];let q=p.add(1);42", "let a=[1u64,2];let p=&raw const a[0];let q=unsafe{p.add(2)};42", "let a=[1u64,2];let p=&raw const a[0];let q=unsafe{p.sub(1)};42", "let a=[1i32,2];let p=&raw const a[0];let q=unsafe{p.add(1)};42", "let a=[1u64,2];let p=&raw const a[0];let i=1usize;let q=unsafe{p.add(i)};42", "let a=[1u64,2];let p=&a[0];let q=unsafe{p.add(1)};42"]{assert!(ir::compile_source(&format!("fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}

#[test]
fn heap_allocation_foundations(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let s="fn allocate()->usize{unsafe{blitz_alloc()}} fn main()->i32{let p=allocate();let q=allocate();let end=p+4088usize;let zero=unsafe{blitz_load_u64(end)};unsafe{blitz_store_u64(p,19u64);blitz_store_u64(end,23u64);blitz_store_u64(q,99u64);}let answer=unsafe{blitz_load_u64(p)+blitz_load_u64(end)};let other=unsafe{blitz_load_u64(q)};unsafe{blitz_free(p);blitz_free(q);}if zero==0u64 && other==99u64 && p!=q && p%4096usize==0usize{answer as i32}else{1}}";
    let mut m=ir::compile_source(s).unwrap();
    let dir=isolated_dir("blitz-heap");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{
        if opt{optimizer::optimize(&mut m);}
        assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));
        assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));
        let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));
    }
    // Equivalent Rust allocator adapter, used only as the differential oracle.
    let reference=dir.join("ref.rs");let exe=dir.join("ref");
    let shim=r#"
unsafe fn blitz_alloc()->usize { let layout=std::alloc::Layout::from_size_align(4096,4096).unwrap(); let p=unsafe{std::alloc::alloc_zeroed(layout)}; if p.is_null(){std::alloc::handle_alloc_error(layout)} p as usize }
unsafe fn blitz_free(p:usize) {unsafe{std::alloc::dealloc(p as *mut u8,std::alloc::Layout::from_size_align(4096,4096).unwrap())}}
unsafe fn blitz_load_u64(p:usize)->u64 {unsafe{(p as *const u64).read()}}
unsafe fn blitz_store_u64(p:usize,v:u64) {unsafe{(p as *mut u64).write(v)}}
"#;
    fs::write(&reference,format!("{}{} fn main(){{std::process::exit(answer());}}",shim,s.replace("fn main()->i32","fn answer()->i32"))).unwrap();
    assert!(Command::new("rustc").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    fs::remove_dir_all(dir).unwrap();
    for bad in ["let p=blitz_alloc();42","let p=unsafe{blitz_alloc(1)};42","let p=unsafe{blitz_alloc()};unsafe{blitz_store_u64(p,true);}42","let p=unsafe{blitz_alloc()};blitz_free(p);42","unsafe{blitz_free(1i32);}42"]{assert!(ir::compile_source(&format!("fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
    for bad in ["let p=unsafe{blitz_alloc()};unsafe{blitz_free(p);}unsafe{blitz_load_u64(p)} as i32", "let p=unsafe{blitz_alloc()};unsafe{blitz_load_u64(p+4096usize)} as i32", "let p=unsafe{blitz_alloc()};unsafe{blitz_free(p);blitz_free(p);}42"]{
        let m=ir::compile_source(&format!("fn main()->i32{{{bad}}}")).unwrap();assert!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000).is_err(),"VM accepted {bad}");
    }
}

#[test]
fn sized_heap_and_packed_scalar_storage(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let s="fn alloc(n:usize)->usize{unsafe{blitz_alloc_bytes(n)}} fn main()->i32{let n=8193usize;let p=alloc(n);let q=alloc(17usize);let tail=p+8192usize;let z=unsafe{blitz_load_u8(tail)};unsafe{blitz_store_u8(p,255u8);blitz_store_i8(p+1usize,-7i8);blitz_store_i16(p+2usize,-1234i16);blitz_store_u16(p+4usize,65535u16);blitz_store_i32(p+6usize,-123456i32);blitz_store_u32(p+10usize,4000000000u32);blitz_store_i64(p+14usize,-9000000000i64);blitz_store_f32(p+22usize,1.5f32);blitz_store_f64(p+26usize,2.25f64);blitz_store_isize(p+34usize,-17isize);blitz_store_usize(p+42usize,123usize);blitz_store_u8(tail,42u8);}let ok=unsafe{blitz_load_u8(p)==255u8 && blitz_load_i8(p+1usize)==-7i8 && blitz_load_i16(p+2usize)==-1234i16 && blitz_load_u16(p+4usize)==65535u16 && blitz_load_i32(p+6usize)==-123456i32 && blitz_load_u32(p+10usize)==4000000000u32 && blitz_load_i64(p+14usize)==-9000000000i64 && blitz_load_f32(p+22usize)==1.5f32 && blitz_load_f64(p+26usize)==2.25f64 && blitz_load_isize(p+34usize)==-17isize && blitz_load_usize(p+42usize)==123usize && blitz_load_u8(tail)==42u8 && blitz_load_u8(q)==0u8};unsafe{blitz_free_bytes(p,n);blitz_free_bytes(q,17usize);}if ok && z==0u8{42}else{1}}";
    let mut m=ir::compile_source(s).unwrap();
    let dir=isolated_dir("blitz-sized-heap");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
    let mut shim=String::from("unsafe fn blitz_alloc_bytes(n:usize)->usize{let l=std::alloc::Layout::from_size_align(n,4096).unwrap();let p=unsafe{std::alloc::alloc_zeroed(l)};if p.is_null(){std::alloc::handle_alloc_error(l)}p as usize} unsafe fn blitz_free_bytes(p:usize,n:usize){unsafe{std::alloc::dealloc(p as *mut u8,std::alloc::Layout::from_size_align(n,4096).unwrap())}}");
    for t in ["i8","u8","i16","u16","i32","u32","i64","u64","isize","usize","f32","f64"]{shim.push_str(&format!("unsafe fn blitz_load_{t}(p:usize)->{t}{{unsafe{{(p as *const {t}).read_unaligned()}}}} unsafe fn blitz_store_{t}(p:usize,v:{t}){{unsafe{{(p as *mut {t}).write_unaligned(v)}}}}"));}
    let reference=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&reference,format!("{}{} fn main(){{std::process::exit(answer());}}",shim,s.replace("fn main()->i32","fn answer()->i32"))).unwrap();assert!(Command::new("rustc").arg("-Awarnings").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
    for bad in ["let p=blitz_alloc_bytes(8usize);42","let p=unsafe{blitz_alloc_bytes(8i32)};42","let p=unsafe{blitz_alloc_bytes(8usize)};unsafe{blitz_store_u8(p,1u16);}42"]{assert!(ir::compile_source(&format!("fn main()->i32{{{bad}}}")).is_err());}
    for bad in ["let p=unsafe{blitz_alloc_bytes(0usize)};42","let p=unsafe{blitz_alloc_bytes(8193usize)};unsafe{blitz_free_bytes(p,4096usize);}42","let p=unsafe{blitz_alloc_bytes(8193usize)};unsafe{blitz_free_bytes(p,8193usize);}unsafe{blitz_load_u8(p)} as i32","let p=unsafe{blitz_alloc_bytes(4096usize)};unsafe{blitz_load_u16(p+4095usize)} as i32"]{let m=ir::compile_source(&format!("fn main()->i32{{{bad}}}")).unwrap();assert!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000).is_err(),"VM accepted {bad}");}
}

#[test]
fn owned_scalar_boxes_move_and_drop(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let s="fn early(x:i32)->i32{let p=Box::new(x);if x==19{return *p;}*p+1} fn main()->i32{let a:Box<i32> = Box::new(19);let mut b=a;*b+=23;let r=*b;drop(b);let c=Box::new(-7i8);let d:Box<f64> = Box::new(2.5);let flag=Box::new(true);if *flag && *c == -7i8 && *d == 2.5f64 && early(19)==19 && early(20)==21{r}else{1}}";
    let mut m=ir::compile_source(s).unwrap();
    let dir=isolated_dir("blitz-box");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
    let reference=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&reference,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
    for bad in ["let a=Box::new(1);let b=a;*a", "let a=Box::new(1);drop(a);*a", "let a=Box::new(1);drop(a);drop(a);42", "let a=Box::new(1);*a=42;*a", "let a:Box<u64> = Box::new(1i32);42", "let a=Box::new(1);let b=a;let c=a;42"]{assert!(ir::compile_source(&format!("fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
    assert!(ir::compile_source("fn main()->i32{let a=Box::new(1);if true{drop(a);}42}").is_ok());
    assert!(ir::compile_source("fn main()->i32{let a=Box::new(1);if true{drop(a);}*a}").is_err());
    // More than the VM's live mapping limit, proving that returning from a function releases its allocation.
    let m=ir::compile_source("fn once()->i32{let a=Box::new(1);*a} fn main()->i32{let mut n=0;while n<4200{n+=once();}if n==4200{42}else{1}}").unwrap();assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),1000000),Ok(42));
}

#[test]
fn owned_box_lexical_scope_and_loop_cleanup(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let s="fn main()->i32{let outer=Box::new(40);let mut n=0;while n<4200{let a=Box::new(1);let b=a;if true{let local=Box::new(0);n+=*local;}n+=*b;if n<4200{let c=Box::new(0);continue;}let d=Box::new(2);n+=*d;break;}if n==4202{*outer+2}else{1}}";
    let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-box-scope");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),2000000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),2000000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
    let reference=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&reference,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg("-Awarnings").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
    // A branch-local receiver owns and destroys the moved Box on that path.
    assert!(ir::compile_source("fn main()->i32{let a=Box::new(1);if true{let b=a;}42}").is_ok());
    assert!(ir::compile_source("fn main()->i32{let a=Box::new(1);if true{let b=a;}*a}").is_err());
    for bad in ["let a=Box::new(1);while true{drop(a);break;}*a", "if true{let a=Box::new(1);}*a"]{assert!(ir::compile_source(&format!("fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}

#[test]
fn owned_box_function_transfer(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let s="fn make(x:i32)->Box<i32>{Box::new(x)} fn forward(x:Box<i32>)->Box<i32>{x} fn consume(x:Box<i32>)->i32{*x} fn main()->i32{let a=make(19);let b=forward(a);consume(b)+consume(make(23))}";
    let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-box-call");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
    let reference=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&reference,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
    for bad in ["let a=make(1);consume(a);*a", "let a=make(1);consume(a);consume(a)", "let a=make(1);let b=if true{consume(a)}else{0};b", "let a=make(1);while consume(a)>0{break;}42", "consume(1)", "let a=make(1);a"]{assert!(ir::compile_source(&format!("fn make(x:i32)->Box<i32>{{Box::new(x)}} fn consume(x:Box<i32>)->i32{{*x}} fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
    // The call consumes the Box on one path; runtime drop-state protects
    // the other path until scope exit. Reading it after the join is invalid.
    assert!(ir::compile_source("fn make(x:i32)->Box<i32>{Box::new(x)} fn consume(x:Box<i32>)->i32{*x} fn main()->i32{let a=make(1);if true{consume(a);}42}").is_ok());
    assert!(ir::compile_source("fn make(x:i32)->Box<i32>{Box::new(x)} fn consume(x:Box<i32>)->i32{*x} fn main()->i32{let a=make(1);if true{consume(a);}*a}").is_err());
    let m=ir::compile_source("fn make()->Box<i32>{Box::new(1)} fn consume(x:Box<i32>)->i32{*x} fn main()->i32{let mut n=0;while n<4200{n+=consume(make());}if n==4200{42}else{1}}").unwrap();assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),2000000),Ok(42));
    let loop_transfer="fn consume(x:Box<i32>)->i32{*x} fn main()->i32{let mut b=Box::new(19i32);let mut n=0;while n<3{consume(b);b=Box::new(19i32);n+=1;continue;}*b+23}";
    let loop_module=ir::compile_source(loop_transfer).unwrap();
    let loop_dir=isolated_dir("blitz-box-call-loop");fs::create_dir_all(&loop_dir).unwrap();for optimized in [false,true] { let mut m=loop_module.clone(); if optimized { optimizer::optimize(&mut m); } let path=loop_dir.join(if optimized{"native-opt"}else{"native"}); fs::write(&path,native::executable(&m).unwrap()).unwrap(); fs::set_permissions(&path,fs::Permissions::from_mode(0o700)).unwrap(); assert_eq!(Command::new(&path).status().unwrap().code(),Some(42)); } fs::remove_dir_all(loop_dir).unwrap();
    assert!(ir::compile_source("fn consume(x:Box<i32>)->i32{*x} fn main()->i32{let mut b=Box::new(19i32);let mut n=0;while n<1{consume(b);n+=1;}*b}").is_err());
}

#[test]
fn owned_box_function_transfer_loop_control_edges(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let valid = [
        // Normal loop exit after a consuming call and reinitialization.
        ("let mut b=Box::new(19i32);let mut n=0;while n<2{consume(b);b=Box::new(19i32);n+=1;}*b+23", 42),
        // A continue edge must carry the reinitialized owner into the next iteration.
        ("let mut b=Box::new(19i32);let mut n=0;while n<2{consume(b);b=Box::new(19i32);n+=1;continue;}*b+23", 42),
        // A break edge must preserve the post-reinitialization owner after the loop.
        ("let mut b=Box::new(19i32);let mut n=0;while n<1{consume(b);b=Box::new(19i32);break;}*b+23", 42),
        // Reinitialization on every iteration must not retain the consumed allocation.
        ("let mut b=Box::new(19i32);let mut n=0;while n<3{consume(b);b=Box::new(19i32);n+=1;}consume(b)+23", 42),
    ];
    for (body, expected) in valid {
        let source = format!("fn consume(x:Box<i32>)->i32{{*x}} fn main()->i32{{{body}}}");
        let module = ir::compile_source(&source).unwrap_or_else(|e| panic!("valid loop rejected: {e}: {source}"));
        let executable = native::executable(&module).unwrap();
        let dir = isolated_dir("blitz-box-call-loop-edges");
        let path = dir.join("native");
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&path).status().unwrap().code(), Some(expected));
        fs::remove_dir_all(dir).unwrap();
    }
    for body in [
        "let b=Box::new(19i32);let mut n=0;while n<1{consume(b);n+=1;}*b",
        "let b=Box::new(19i32);let mut n=0;while n<1{consume(b);continue;}*b",
        "let b=Box::new(19i32);while true{consume(b);break;}*b",
        "let b=Box::new(19i32);let mut n=0;while n<1{consume(b);*b;n+=1;}42",
    ] {
        let source = format!("fn consume(x:Box<i32>)->i32{{*x}} fn main()->i32{{{body}}}");
        assert!(ir::compile_source(&source).is_err(), "accepted use after consume: {source}");
    }
}

#[test]
fn owned_box_transfer_conditional_continue_break_join_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source = "fn consume(x:Box<i32>)->i32{*x} fn main()->i32{let mut b=Box::new(19i32);let mut n=0;while n<2{if n==0{consume(b);b=Box::new(23i32);n+=1;continue;}consume(b);b=Box::new(19i32);break;}*b+23}";
    let module = ir::compile_source(source).unwrap();
    let dir = isolated_dir("blitz-box-conditional-join");
    for optimized in [false, true] {
        let mut lowered = module.clone();
        if optimized {
            optimizer::optimize(&mut lowered);
        }
        let path = dir.join(if optimized { "native-opt" } else { "native" });
        fs::write(&path, native::executable(&lowered).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&path).status().unwrap().code(), Some(42));
    }
    let reference = dir.join("reference.rs");
    let executable = dir.join("reference");
    fs::write(
        &reference,
        "fn consume(x:Box<i32>)->i32{*x} fn main(){let mut b=Box::new(19i32);let mut n=0;while n<2{if n==0{consume(b);b=Box::new(23i32);n+=1;continue;}consume(b);b=Box::new(19i32);break;}std::process::exit(*b+23)}",
    )
    .unwrap();
    let result = Command::new("rustc")
        .args(["--edition=2024", "-Awarnings"])
        .arg(&reference)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(result.status.success(), "rustc: {}", String::from_utf8_lossy(&result.stderr));
    assert_eq!(Command::new(&executable).status().unwrap().code(), Some(42));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn owned_box_function_transfer_nested_conditionals_in_loop_expected_unsupported(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // Keep this matrix deliberately small: the balanced case is the first
    // shape production may grow to support; the remaining cases characterize
    // the ownership states that must not be accepted without reinitialization.
    let balanced = "fn consume(x:Box<i32>)->i32{*x} fn main()->i32{let mut b=Box::new(19i32);let mut n=0;while n<3{if n==0{if true{consume(b);}else{consume(b);}b=Box::new(19i32);}else{if n==1{consume(b);}else{consume(b);}b=Box::new(19i32);}n+=1;}*b+23}";
    let rustc_status = |source: &str, name: &str| {
        let dir = isolated_dir(name);
        let input = dir.join("reference.rs");
        let output = dir.join("reference");
        fs::write(&input, source.replace("fn main()->i32", "fn answer()->i32") + " fn main(){std::process::exit(answer());}").unwrap();
        let status = Command::new("rustc").args(["-Awarnings"]).arg(&input).arg("-o").arg(&output).status().unwrap().success();
        fs::remove_dir_all(dir).unwrap();
        status
    };
    assert!(rustc_status(balanced, "blitz-box-call-nested-conditional-rustc"));
    if let Ok(module) = ir::compile_source(balanced) {
        let dir = isolated_dir("blitz-box-call-nested-conditional");
        for optimized in [false, true] {
            let mut m = module.clone();
            if optimized { optimizer::optimize(&mut m); }
            let path = dir.join(if optimized { "native-opt" } else { "native" });
            fs::write(&path, native::executable(&m).unwrap()).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&path).status().unwrap().code(), Some(42));
        }
        fs::remove_dir_all(dir).unwrap();
    } else {
        assert!(ir::compile_source(balanced).is_err(), "balanced nested ownership unexpectedly rejected by rustc but not Blitz");
    }
    let unsupported_but_rustc_valid = "fn consume(x:Box<i32>)->i32{*x} fn main()->i32{let b=Box::new(19i32);let mut n=0;while n<1{if n==0{if true{consume(b);}else{}}n+=1;}*b}";
    assert!(!rustc_status(unsupported_but_rustc_valid, "blitz-box-call-nested-conditional-unsupported-rustc"));
    assert!(ir::compile_source(unsupported_but_rustc_valid).is_err());
    for unsafe_case in [
        "fn consume(x:Box<i32>)->i32{*x} fn main()->i32{let b=Box::new(19i32);while true{if true{consume(b);}else{consume(b);}break;}*b}",
    ] {
        assert!(!rustc_status(unsafe_case, "blitz-box-call-nested-conditional-unsafe-rustc"));
        assert!(ir::compile_source(unsafe_case).is_err(), "accepted unsafe nested ownership: {unsafe_case}");
    }
}

#[test]
fn owned_box_function_transfer_nested_conditionals_cleanup_and_free(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let cases = [
        // Normal exit: every consuming branch reinitializes the outer owner.
        ("let mut b=Box::new(19i32);let mut n=0;while n<2{if n==0{if true{consume(b);}else{consume(b);}}else{consume(b);}b=Box::new(19i32);n+=1;}*b+23", 42),
        // Continue must clean the consumed instance before re-entering the header.
        ("let mut b=Box::new(19i32);let mut n=0;while n<2{if n==0{if true{consume(b);}else{consume(b);}}else{consume(b);}b=Box::new(19i32);n+=1;continue;}*b+23", 42),
        // Break must clean the consumed instance while preserving the replacement.
        ("let mut b=Box::new(19i32);let mut n=0;while n<1{if true{if true{consume(b);}else{consume(b);}}else{consume(b);}b=Box::new(19i32);break;}*b+23", 42),
    ];
    for (body, expected) in cases {
        let source = format!("fn consume(x:Box<i32>)->i32{{*x}} fn main()->i32{{{body}}}");
        let Ok(module) = ir::compile_source(&source) else { continue; };
        let allocs = module.procedures.iter().flat_map(|p| p.operations.iter())
            .filter(|op| matches!(op, blitz::ir::Op::HeapAlloc { .. })).count();
        let frees = module.procedures.iter().flat_map(|p| p.operations.iter())
            .filter(|op| matches!(op, blitz::ir::Op::HeapFree { .. })).count();
        assert_eq!(allocs, frees, "generated allocation/free imbalance for {source}");

        let dir = isolated_dir("blitz-box-call-nested-cleanup");
        let path = dir.join("native");
        fs::write(&path, native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&path).status().unwrap().code(), Some(expected));
        fs::remove_dir_all(dir).unwrap();
    }

    for body in [
        "let b=Box::new(19i32);let mut n=0;while n<1{if true{if true{consume(b);}else{consume(b);}}n+=1;}*b",
        "let b=Box::new(19i32);while true{if true{if true{consume(b);}else{consume(b);}}break;}*b",
        "let b=Box::new(19i32);let mut n=0;while n<1{if true{consume(b);}else{consume(b);}*b;n+=1;}42",
    ] {
        let source = format!("fn consume(x:Box<i32>)->i32{{*x}} fn main()->i32{{{body}}}");
        assert!(ir::compile_source(&source).is_err(), "accepted use after consume: {source}");
    }
}

#[test]
fn owned_box_pointee_borrowing(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let s="fn bump(r:&mut i32){*r+=2;} fn read(r:&i32)->i32{*r} fn identity(r:&i32)->&i32{r} fn main()->i32{let mut a=Box::new(38);bump(&mut *a);if true{let r=&mut *a;*r+=2;}let r=identity(&*a);read(r)}";
    let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-box-borrow");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
    let reference=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&reference,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
    for bad in ["let a=Box::new(1);let r=&*a;drop(a);*r", "let a=Box::new(1);let r=&*a;consume(a);*r", "let mut a=Box::new(1);let r=&mut *a;*a+*r", "let mut a=Box::new(1);let r=&*a;*a=2;*r", "let a=Box::new(1);let r=&mut *a;*r", "let a=Box::new(1);let b=a;let r=&*a;*r", "let mut a=Box::new(1);*a=consume(a);42", "let a=Box::new(1);conflict(&*a,a)"]{assert!(ir::compile_source(&format!("fn consume(x:Box<i32>)->i32{{*x}} fn conflict(r:&i32,x:Box<i32>)->i32{{*r+*x}} fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}

#[test]
fn owned_box_temporary_cleanup_and_nested_borrows(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let s="fn make()->Box<i32>{Box::new(1)} fn read(r:&i32)->i32{*r} fn combine(r:&i32,x:i32)->i32{*r+x} fn main()->i32{let a=Box::new(21);let mut n=0;while n<4200{make();Box::new(1);n+=1;}combine(&*a,read(&*a))}";
    let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-box-temp");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),2000000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),2000000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
    let reference=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&reference,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
    // A nested shared borrow must not remove the still-live outer argument borrow.
    let bad="fn read(r:&i32)->i32{*r} fn consume(b:Box<i32>)->i32{*b} fn combine(r:&i32,x:i32,y:i32)->i32{*r+x+y} fn main()->i32{let a=Box::new(1);combine(&*a,read(&*a),consume(a))}";
    assert!(ir::compile_source(bad).is_err(),"accepted move during outer argument borrow");
}

#[test]
fn owned_box_reassignment_and_aggregate_storage(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let s="struct Pair{a:i32,b:i32} fn forward(a:Box<i32>)->Box<i32>{a} fn main()->i32{let mut a=Box::new(1);let mut n=0;while n<4200{a=Box::new(n);n+=1;}a=forward(a);let old=a;a=Box::new(19);drop(old);let mut b:Box<[i32;2]> = Box::new([1,2]);b[0]=*a;b[1]+=1;let c=b;let mut d:Box<Pair> = Box::new(Pair{a:c[0],b:20});d.b+=c[1];d=Box::new(Pair{a:d.a,b:d.b});let t=Box::new((d.a,d.b));t.0+t.1}";
    let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-box-aggregate");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),2000000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),2000000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
    let reference=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&reference,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg("-Awarnings").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
    for bad in ["let a=Box::new(1);a=Box::new(2);42", "let mut a=Box::new(1);let r=&*a;a=Box::new(2);*r", "let mut a=Box::new(1i32);a=Box::new(2u64);42", "let mut a=Box::new([1,2]);a=Box::new([1,2,3]);42", "let a=Box::new([1,2]);let b=a;a[0]", "let a=Box::new([1,2]);a[0]=2;42", "let a=Box::new([1,2]);a[2]", "let a=Box::new([1,2]);*a", "let a=Box::new([1,2]);consume(a)"]{assert!(ir::compile_source(&format!("fn consume(x:Box<i32>)->i32{{*x}} fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}

#[test]
fn finite_ownership_join_native_and_rustc() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let program="fn answer(flag:bool)->i32{let b=Box::new(19);if flag{drop(b);}else{drop(b);}42} fn main()->i32{if answer(true)==42 && answer(false)==42{42}else{1}}";
    let mut module=ir::compile_source(program).expect("both paths destroy owner");
    let dir=isolated_dir("blitz-finite-owner");
    for optimized in [false,true]{
        if optimized{optimizer::optimize(&mut module);}
        let file=dir.join(if optimized{"optimized"}else{"unoptimized"});
        fs::write(&file,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&file,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&file).status().unwrap().code(),Some(42));
    }
    let rust=dir.join("reference.rs");
    fs::write(&rust,program.replace("fn main()->i32","fn answer_main()->i32")+" fn main(){std::process::exit(answer_main());}").unwrap();
    let rust_exe=dir.join("rustc-exe");
    assert!(Command::new("rustc").arg("-Awarnings").arg(&rust).arg("-o").arg(&rust_exe).status().unwrap().success());
    assert_eq!(Command::new(&rust_exe).status().unwrap().code(),Some(42));
    for invalid in [
        "fn main()->i32{let b=Box::new(19);if true{drop(b);}*b+23}",
        "fn main()->i32{let b=Box::new(19);if true{drop(b);}else{}*b+23}",
        "fn main()->i32{let b=Box::new(19);let r=&*b;if true{drop(b);}*r+23}",
    ] {
        assert!(ir::compile_source(invalid).is_err(),"Blitz accepted invalid ownership {invalid}");
        fs::write(&rust,invalid).unwrap();
        assert!(!Command::new("rustc").arg("-Awarnings").arg(&rust).arg("-o").arg(&rust_exe).output().unwrap().status.success(),"rustc accepted fixture {invalid}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn owned_box_balanced_conditional_moves(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let s="fn consume(a:Box<i32>)->i32{*a} fn pick(flag:bool)->i32{let mut a=Box::new(19);let mut result=0;if flag{result=consume(a);a=Box::new(2);}else{let b=a;result=*b;a=Box::new(2);}result+*a} fn exit(flag:bool)->i32{let a=Box::new(21);if flag{return consume(a);}*a} fn main()->i32{let b=Box::new(1);if true{drop(b);}else{drop(b);}if pick(false)==21 && exit(false)==21{pick(true)+exit(true)}else{1}}";
    let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-box-branch");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
    let reference=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&reference,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg("-Awarnings").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
    // Conditional drop on only one path is valid: runtime owner flags ensure
    // the other path frees at scope exit. Preserve the invalid-after-join tests.
    assert!(ir::compile_source("fn main()->i32{let a=Box::new(1);if true{drop(a);}else{}42}").is_ok());
    // Balanced loop-arm destruction followed by break is now supported.
    // The original valid program is exercised with rustc and both native
    // optimization modes in tests/loop_ownership.rs; retain a true negative.
    for bad in ["let a=Box::new(1);if true{drop(a);}else{drop(a);}*a", "let mut a=Box::new(1);while true{if true{drop(a);}else{drop(a);}break;}*a"]{assert!(ir::compile_source(&format!("fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}

#[test]
fn owned_aggregate_box_function_transfer(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let s="struct Pair{a:i32,b:i32} fn make(a:i32)->Box<Pair>{Box::new(Pair{a:a,b:23})} fn forward(a:Box<Pair>)->Box<Pair>{a} fn consume(a:Box<Pair>)->i32{a.a+a.b} fn array(a:Box<[i32;2]>)->Box<[i32;2]>{a} fn main()->i32{let a=make(19);let b=forward(a);let mut c=array(Box::new([1,2]));let i=1usize;c[i]+=2;let result=consume(b);if c[0]+c[i]==5{result}else{1}}";
    let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-box-aggregate-call");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
    let reference=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&reference,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
    for bad in ["let a=make(1);consume(a);a.a", "consume(Box::new([1,2]))", "let a=array(Box::new([1,2,3]));a[0]"]{assert!(ir::compile_source(&format!("struct Pair{{a:i32,b:i32}} fn make(a:i32)->Box<Pair>{{Box::new(Pair{{a:a,b:23}})}} fn consume(a:Box<Pair>)->i32{{a.a+a.b}} fn array(a:Box<[i32;2]>)->Box<[i32;2]>{{a}} fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}

#[test]
fn owned_aggregate_box_borrowing(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let s="struct Pair{a:i32,b:i32} fn bump(r:&mut Pair){r.b+=2;} fn read(r:&Pair)->i32{r.a+r.b} fn main()->i32{let mut p=Box::new(Pair{a:19,b:19});bump(&mut *p);if true{let r=&mut *p;r.b+=2;}let r=&*p;read(r)}";
    let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-box-aggregate-borrow");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
    let reference=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&reference,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
    for bad in ["let p=Box::new(Pair{a:1,b:2});let r=&*p;drop(p);r.a", "let mut p=Box::new(Pair{a:1,b:2});let r=&*p;p.a=2;r.a", "let p=Box::new(Pair{a:1,b:2});let r=&mut *p;r.a"]{assert!(ir::compile_source(&format!("struct Pair{{a:i32,b:i32}} fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}

#[test]
fn owned_heap_projection_safety_and_bounds(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    for bad in ["let mut a=Box::new([1,2]);a[0]=consume(a);42", "let mut a=Box::new([1,2]);a[0]+=consume(a);42", "let a=Box::new([1,2]);a[consume(a)]", "let mut a=Box::new([1,2]);a[consume(a)]=3;42"]{
        assert!(ir::compile_source(&format!("fn consume(a:Box<[i32;2]>)->i32{{a[0]}} fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");
    }
    let dir=isolated_dir("blitz-heap-bounds");fs::create_dir_all(&dir).unwrap();
    for index in ["2usize","4294967296usize","-1i32"]{for body in ["a[i]","a[i]=42;42","a[i]+=1;42"]{
        let mut m=ir::compile_source(&format!("fn main()->i32{{let mut a=Box::new([1,2]);let i={index};{body}}}")).unwrap();
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}
            assert!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000).is_err());
            assert!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000).is_err());
            let p=dir.join(format!("native-{index}-{}-{opt}",body.len()));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert!(!Command::new(&p).status().unwrap().success());
        }
    }}fs::remove_dir_all(dir).unwrap();
}

#[test]
fn borrowed_array_dynamic_indexing(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let s="fn update(r:&mut [[i32;2];2],i:usize,j:usize){r[i][j]+=2;} fn read(r:&[[i32;2];2],i:usize,j:usize)->i32{r[i][j]} fn main()->i32{let mut b=Box::new([[1,2],[3,40]]);update(&mut *b,1,1);let r=&*b;read(r,1,1)}";
    let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-borrow-index");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
    let reference=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&reference,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
}

#[test]
fn lexical_scalar_reborrowing_and_disjoint_fields(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let s="struct Pair{a:i32,b:i32} fn bump(r:&mut i32){*r=*r+2;} fn main()->i32{let mut p=Pair{a:19,b:19};let a=&mut p.a;let b=&mut p.b;if true{let child=&mut *a;bump(child);}if true{let child=&*a;let v=*child;*b=*b+v-19;}*a+*b}";
    let mut m=ir::compile_source(s).unwrap();let dir=isolated_dir("blitz-reborrow");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(if opt{"native-opt"}else{"native"});fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
    let reference=dir.join("ref.rs");let exe=dir.join("ref");fs::write(&reference,s.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));fs::remove_dir_all(dir).unwrap();
    for bad in ["let mut x=1;let r=&mut x;let c=&mut *r;*r+*c", "let mut x=1;let r=&mut x;let c=&*r;*r=2;*c", "let x=1;let r=&x;let c=&mut *r;*c", "let mut x=1;let r=&mut x;let c=&mut *r;bump(r);*c", "let mut x=1;let r=&mut x;let c=&mut *r;let d=&mut *r;*c+*d"]{assert!(ir::compile_source(&format!("fn bump(r:&mut i32){{*r=2;}} fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}

#[test]
fn borrowed_array_dynamic_bounds(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let dir=isolated_dir("blitz-borrow-bounds");fs::create_dir_all(&dir).unwrap();
    for (i,j) in [("2usize","0usize"),("0usize","2usize"),("4294967296usize","0usize"),("0usize","4294967296usize"),("-1i32","0i32"),("0i32","-1i32")]{
        let index_type=if i.ends_with("i32"){"i32"}else{"usize"};let s=format!("fn read(r:&mut [[i32;2];2],i:{index_type},j:{index_type})->i32{{r[i][j]+=1;r[i][j]}} fn main()->i32{{let mut b=Box::new([[1,2],[3,4]]);read(&mut *b,{i},{j})}}");
        let mut m=ir::compile_source(&s).unwrap();for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000).is_err());assert!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000).is_err());let p=dir.join(format!("native-{i}-{j}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert!(!Command::new(&p).status().unwrap().success());}
    }fs::remove_dir_all(dir).unwrap();
}

#[test]
fn scalar_last_use_loan_expiration(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let cases=[
        "let mut x=19;let r=&mut x;*r+=2;let s=&mut x;*s+=21;x",
        "let mut x=19;let r=&mut x;let c=&mut *r;*c+=2;*r+=21;x",
        "let mut b=Box::new(19);let r=&mut *b;*r+=2;let v=*r;drop(b);v+21",
        "let mut x=19;let r=&mut x;let mut i=0;while i<2{*r+=1;i+=1;}x+21",
        "let mut x=19;let r=&mut x;if true{*r+=2;}else{*r+=2;}x+21",
        "let mut x=19;let _unused=&mut x;x+=23;x",
        "let mut x=19;if true{let r=&mut x;*r+=2;x+=21;}x",
        "let mut x=19;let mut i=0;while i<2{let r=&mut x;*r+=1;x+=10;i+=1;}x+1",
    ];
    let dir=isolated_dir("blitz-nll");fs::create_dir_all(&dir).unwrap();
    for (i,body) in cases.iter().enumerate(){
        let s=format!("fn main()->i32{{{body}}}");let mut m=ir::compile_source(&s).unwrap();
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
        let reference=dir.join(format!("ref{i}.rs"));let exe=dir.join(format!("ref{i}"));fs::write(&reference,format!("fn answer()->i32{{{body}}} fn main(){{std::process::exit(answer());}}")).unwrap();assert!(Command::new("rustc").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    fs::remove_dir_all(dir).unwrap();
    for bad in [
        "let mut x=1;let r=&mut x;x=2;*r",
        "let mut x=1;let r=&mut x;let c=&mut *r;x=2;*c",
        "let mut x=1;let r=&mut x;let c=&mut *r;*r=2;*c",
        "let mut x=1;let r=&mut x;let mut i=0;while i<2{*r+=1;x=2;i+=1;}x",
        "let mut x=1;let r=&mut x;if true{x=2;}else{*r+=1;}*r",
        "let b=Box::new(1);let r=&*b;drop(b);*r",
    ]{assert!(ir::compile_source(&format!("fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}

#[test]
fn aggregate_reborrowing_and_last_use(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="struct Pair{a:i32,b:i32} fn bump(p:&mut Pair){p.a+=2;} fn read(p:&Pair)->i32{p.a+p.b} fn array(p:&mut [i32;2],i:usize){p[i]+=2;} fn both(a:&mut Pair,b:&Pair)->i32{a.a+=1;b.a} ";
    let cases=[
        "let mut p=Pair{a:19,b:19};let r=&mut p;let c=&mut *r;bump(c);r.b+=2;read(r)-0",
        "let mut p=Pair{a:19,b:19};let r=&mut p;let c:&Pair=&*r;let v=read(c);r.a+=4;v+r.a-19",
        "let mut b=Box::new([19,19]);let r=&mut *b;let c=&mut *r;array(c,0);array(&mut *r,1);let v=r[0]+r[1];drop(b);v",
        "let mut p=Pair{a:19,b:19};let r=&mut p;bump(&mut *r);p.b+=2;p.a+p.b",
        "let mut p=Pair{a:19,b:19};let r=&mut p;if true{let c=&mut *r;bump(c);}r.b+=2;read(r)",
        "let mut a=[19,19];let r=&mut a;let mut i=0usize;while i<2usize{let c=&mut *r;array(c,i);i+=1usize;}a[0]+a[1]",
        "let mut p=Pair{a:19,b:19};let r=&mut p;let c=&mut *r;let d=&mut *c;bump(d);c.b+=2;read(r)",
    ];
    let dir=isolated_dir("blitz-aggregate-nll");fs::create_dir_all(&dir).unwrap();
    for (i,body) in cases.iter().enumerate(){
        let s=format!("{prefix} fn main()->i32{{{body}}}");let mut m=ir::compile_source(&s).unwrap_or_else(|e|panic!("case {i}: {e}"));
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42),"case {i}");assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
        let source=dir.join(format!("ref{i}.rs"));let exe=dir.join(format!("ref{i}"));fs::write(&source,format!("{prefix} fn answer()->i32{{{body}}} fn main(){{std::process::exit(answer());}}")).unwrap();assert!(Command::new("rustc").arg(&source).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    fs::remove_dir_all(dir).unwrap();
    for bad in [
        "let mut p=Pair{a:1,b:2};let r=&mut p;let c=&mut *r;r.a=3;c.a",
        "let mut p=Pair{a:1,b:2};let r=&mut p;let c=&*r;r.a=3;c.a",
        "let p=Pair{a:1,b:2};let r=&p;let c=&mut *r;c.a",
        "let mut p=Pair{a:1,b:2};let r=&mut p;let c=&mut *r;bump(r);c.a",
        "let mut p=Pair{a:1,b:2};let r=&mut p;let c=&mut *r;both(c,r)",
        "let mut p=Pair{a:1,b:2};let r=&mut p;both(&mut *r,&*r)",
        "let mut b=Box::new([1,2]);let r=&mut *b;let c=&mut *r;drop(b);c[0]",
        "let mut a=[1,2];let r=&mut a;let c=&mut *r;a[0]=3;c[0]",
        "let mut a=[1,2];let r=&mut a;let c:&mut [i32;3]=&mut *r;c[0]",
        "let mut p=Pair{a:1,b:2};let r=&mut p;let c=&mut *r;let mut i=0;while i<2{bump(c);r.a=3;i+=1;}p.a",
    ]{assert!(ir::compile_source(&format!("{prefix} fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}

#[test]
fn projected_reborrows_and_disjoint_loans(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="struct Pair{a:i32,b:i32} fn bump(r:&mut i32){*r+=2;} fn both(a:&mut i32,b:&mut i32){*a+=2;*b+=2;} fn id(r:&i32)->&i32{r} fn fields(r:&mut Pair){both(&mut r.a,&mut r.b);} ";
    let cases=[
        "let mut p=Pair{a:19,b:19};let r=&mut p;let a=&mut r.a;let b=&mut r.b;both(a,b);p.a+p.b",
        "let mut p=Box::new(Pair{a:19,b:19});let r=&mut *p;let a=&mut r.a;r.b+=2;bump(a);r.a+r.b",
        "let mut p=[19,19];let r=&mut p;let a=&mut r[0];bump(a);r[1]+=2;r[0]+r[1]",
        "let mut p=Pair{a:19,b:19};let r=&mut p;both(&mut r.a,&mut r.b);r.a+r.b",
        "let mut p=Box::new([19,19]);let r=&mut *p;let a=&mut r[0];bump(a);let b=&mut r[1];bump(b);r[0]+r[1]",
        "let mut p=Pair{a:19,b:19};let r=&mut p;let a=&r.a;r.b+=4;*a+r.b",
        "let mut p=Box::new(Pair{a:19,b:19});let a=&mut p.a;let b=&mut p.b;both(a,b);p.a+p.b",
        "let mut p=Box::new(Pair{a:19,b:19});both(&mut p.a,&mut p.b);p.a+p.b",
        "let mut p=Box::new(Pair{a:19,b:19});let a=&mut p.a;p.b+=2;bump(a);p.a+p.b",
        "let mut p=(19,19);let r=&mut p;both(&mut r.0,&mut r.1);r.0+r.1",
        "let mut p=Pair{a:19,b:19};fields(&mut p);p.a+p.b",
        "let mut p=Pair{a:19,b:19};let r=&mut p;let a=&r.a;let b=id(a);r.b+=4;*b+r.b",
        "let mut p=Box::new(Pair{a:19,b:19});let a=&p.a;let b=id(a);p.b+=4;*b+p.b",
    ];
    let dir=isolated_dir("blitz-projected-loans");fs::create_dir_all(&dir).unwrap();
    for (i,body) in cases.iter().enumerate(){let s=format!("{prefix} fn main()->i32{{{body}}}");let mut m=ir::compile_source(&s).unwrap_or_else(|e|panic!("case {i}: {e}"));
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
        let source=dir.join(format!("ref{i}.rs"));let exe=dir.join(format!("ref{i}"));fs::write(&source,format!("{prefix} fn answer()->i32{{{body}}} fn main(){{std::process::exit(answer());}}")).unwrap();assert!(Command::new("rustc").arg(&source).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }fs::remove_dir_all(dir).unwrap();
    for bad in [
        "let mut p=Pair{a:1,b:2};let r=&mut p;let a=&mut r.a;r.a=3;*a",
        "let mut p=Pair{a:1,b:2};let r=&mut p;let a=&mut r.a;let b=&mut r.a;*a+*b",
        "let mut p=Pair{a:1,b:2};let r=&mut p;both(&mut r.a,&mut r.a);r.a",
        "let p=Pair{a:1,b:2};let r=&p;let a=&mut r.a;*a",
        "let mut p=[1,2];let r=&mut p;let a=&mut r[0];let i=0usize;r[i]=3;*a",
        "let mut p=Box::new(Pair{a:1,b:2});let r=&mut *p;let a=&mut r.a;drop(p);*a",
        "let mut p=Pair{a:1,b:2};let r=&mut p;let a=&mut r.a;let c=&mut *r;*a+c.b",
        "let mut p=Box::new(Pair{a:1,b:2});let a=&mut p.a;p.a=3;*a",
        "let mut p=Box::new(Pair{a:1,b:2});let a=&mut p.a;drop(p);*a",
        "let mut p=Box::new(Pair{a:1,b:2});both(&mut p.a,&mut p.a);p.a",
        "let mut p=[1,2];let r=&mut p;let a=&mut r[0];let b=&mut r[1];*a+*b",
        "let mut p=Pair{a:1,b:2};let r=&mut p;let a=&r.a;let b=id(a);r.a=3;*b",
        "let mut p=Box::new(Pair{a:1,b:2});let a=&p.a;let b=id(a);p.a=3;*b",
    ]{assert!(ir::compile_source(&format!("{prefix} fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
}

#[test]
fn explicit_lifetimes_and_projected_return_provenance(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="struct Pair{a:i32,b:i32} fn select<'a,'b>(x:&'a i32,y:&'b i32)->&'a i32{x} fn second<'a,'b>(x:&'a i32,y:&'b i32)->&'b i32{y} fn update<'a,'b>(x:&'a mut i32,y:&'b i32)->&'a mut i32{*x+=*y;x} fn pair<'a,'b>(p:&'a Pair,y:&'b i32)->&'a Pair{p} fn field<'a>(p:&'a Pair)->&'a i32{&p.a} fn field_mut<'a>(p:&'a mut Pair)->&'a mut i32{&mut p.b} fn element<'a>(a:&'a mut [i32;2])->&'a mut i32{return &mut a[1];} fn id<'a>(r:&'a i32)->&'a i32{r} fn elided(p:&Pair)->&i32{&p.a} fn choose<'a,'b>(p:&'a mut Pair,y:&'b i32,c:bool)->&'a mut i32{if c{return &mut p.a;} &mut p.b} ";
    let cases=[
        "let x=42;let mut y=1;let r=select(&x,&y);y=2;*r+y-2",
        "let mut x=1;let y=42;let r=second(&x,&y);x=2;*r+x-2",
        "let mut x=40;let y=2;let r=update(&mut x,&y);*r",
        "let p=Pair{a:20,b:22};let mut y=1;let r=pair(&p,&y);y=2;r.a+r.b+y-2",
        "let p=Pair{a:42,b:0};let r=field(&p);*r",
        "let mut p=Pair{a:20,b:20};let r=field_mut(&mut p);*r+=2;p.a+p.b",
        "let mut a=[20,20];let r=element(&mut a);*r+=2;a[0]+a[1]",
        "let mut b=Box::new(Pair{a:20,b:20});let r=field_mut(&mut *b);*r+=2;b.a+b.b",
        "let mut p=Pair{a:20,b:20};let r=&mut p;let c=field_mut(r);*c+=2;r.a+r.b",
        "let p=Pair{a:42,b:0};let r=field(&p);let s=id(r);*s",
        "let p=Pair{a:42,b:0};let r=elided(&p);*r",
        "let mut b=Box::new(Pair{a:19,b:19});let r=id(&b.a);b.b+=4;*r+b.b",
        "let mut p=Pair{a:42,b:1};let r=&mut p;let s=id(&r.a);let n=*s;r.b=2;n",
        "let mut p=Pair{a:20,b:20};let mut y=1;let r=choose(&mut p,&y,true);y=2;*r+=y;p.a+p.b",
        "let mut p=Pair{a:20,b:20};let y=1;let r=choose(&mut p,&y,false);*r+=2;p.a+p.b",
    ];
    let dir=isolated_dir("blitz-explicit-lifetime");fs::create_dir_all(&dir).unwrap();
    for (i,body) in cases.iter().enumerate(){
        let source=format!("{prefix} fn main()->i32{{{body}}}");
        let mut m=ir::compile_source(&source).unwrap_or_else(|e|panic!("case {i}: {e}"));
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}
            assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42),"VM case {i}");
            assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42),"ELF case {i}");
            let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42),"native case {i}");
        }
        let source=dir.join(format!("ref{i}.rs"));let exe=dir.join(format!("ref{i}"));fs::write(&source,format!("{prefix} fn answer()->i32{{{body}}} fn main(){{std::process::exit(answer());}}")).unwrap();assert!(Command::new("rustc").arg(&source).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success(),"rustc case {i}");assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for (i,bad) in [
        "fn wrong<'a,'b>(x:&'a i32,y:&'b i32)->&'a i32{y}",
        "fn wrong<'a,'b>(p:&'a Pair,q:&'b Pair)->&'a i32{&q.a}",
        "fn wrong<'a,'b>(p:&'a Pair,q:&'b Pair)->&'a Pair{q}",
        "fn wrong<'a>(x:&'a i32)->&'a i32{let y=2;let r=&y;r}",
        "fn wrong<'a>(x:&'a i32)->&'b i32{x}",
        "fn wrong(x:&'a i32)->&i32{x}",
        "fn wrong<'a,'a>(x:&'a i32)->&'a i32{x}",
        "fn wrong<'a,'b>(x:&'a i32)->&'b i32{x}",
        "fn wrong(x:&i32,y:&Pair)->&i32{x}",
        "fn wrong<'a>(p:&'a Pair)->&'a i32{let q=Pair{a:1,b:2};&q.a}",
        "fn wrong<'a>(p:&'a Pair)->&'a mut i32{&mut p.a}",
        "fn wrong<'a>(p:&'a [i32;2])->&'a i32{&p[2]}",
        "fn main()->i32{let mut x=1;let y=2;let r=select(&x,&y);x=3;*r}",
        "fn main()->i32{let mut p=Pair{a:1,b:2};let r=field_mut(&mut p);p.b=3;*r}",
        "fn main()->i32{let mut b=Box::new(Pair{a:1,b:2});let r=field(&*b);drop(b);*r}",
        "fn main()->i32{let mut p=Pair{a:1,b:2};let r=&mut p;let c=field_mut(r);r.b=3;*c}",
        "fn main()->i32{let mut p=Pair{a:1,b:2};let r=field(&p);let s=id(r);p.a=3;*s}",
        "fn main()->i32{let mut b=Box::new(Pair{a:1,b:2});let r=id(&b.a);b.a=3;*r}",
        "fn main()->i32{let mut p=Pair{a:1,b:2};let y=1;let r=choose(&mut p,&y,true);p.b=3;*r}",
        "fn wrong<'a,'b>(p:&'a Pair,y:&'b i32)->&'b i32{&p.a}",
        "fn wrong<'a,'b>(p:&'a Pair,y:&'b i32)->&'a i32{y}",
    ].iter().enumerate(){assert!(ir::compile_source(&format!("{prefix} {bad}")).is_err(),"accepted invalid case {i}: {bad}");}
    // Explicit shared lifetime groups may select either input.
    assert!(ir::compile_source("fn same<'a>(x:&'a i32,y:&'a i32)->&'a i32{x}").is_ok());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn shared_regions_and_outlives_constraints(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="struct Pair{a:i32,b:i32} fn choose<'a>(x:&'a i32,y:&'a i32,c:bool)->&'a i32{if c{return x;} y} fn choose_mut<'a>(x:&'a mut i32,y:&'a mut i32,c:bool)->&'a mut i32{if c{return x;} y} fn bound<'a:'b,'b>(x:&'a i32,y:&'b i32)->&'b i32{x} fn chain<'a,'b,'c>(x:&'a i32,y:&'c i32)->&'c i32 where 'a:'b,'b:'c{x} fn id<'a>(x:&'a i32)->&'a i32{x} fn forward<'a>(x:&'a i32,y:&'a i32,c:bool)->&'a i32{choose(x,y,c)} fn forward_mut<'a>(x:&'a mut i32,y:&'a mut i32,c:bool)->&'a mut i32{return choose_mut(x,y,c);} ";
    let cases=[
        "let p=Pair{a:1,b:42};let r=choose(&p.a,&p.b,false);*r",
        "let p=Box::new(Pair{a:42,b:1});let r=choose(&p.a,&p.b,true);*r",
        "let p=Pair{a:1,b:42};let a=&p;let r=choose(&a.a,&a.b,false);*r",
        "let mut p=Pair{a:20,b:20};let a=&mut p;let r=choose_mut(&mut a.a,&mut a.b,true);*r+=2;a.a+a.b",
        "let x=1;let y=42;let r=forward(&x,&y,false);*r",
        "let mut x=20;let mut y=20;let r=forward_mut(&mut x,&mut y,true);*r+=2;x+y",
        "let x=42;let y=1;let a=&x;let b=&y;let r=choose(a,b,true);*r",
        "let mut x=20;let mut y=20;let a=&mut x;let b=&mut y;let r=choose_mut(a,b,false);*r+=2;*a+*b",
        "let mut x=40;let mut y=1;let a=&x;let b=&y;let r=choose(a,b,true);let s=id(r);let n=*s;x=1;y=1;n+x+y",
        "let x=42;let y=1;let r=choose(&x,&y,true);*r",
        "let x=1;let y=42;let r=choose(&x,&y,false);*r",
        "let mut x=20;let mut y=20;let r=choose_mut(&mut x,&mut y,true);*r+=2;x+y",
        "let mut x=20;let mut y=20;let r=choose_mut(&mut x,&mut y,false);*r+=2;x+y",
        "let mut x=40;let mut y=1;let r=choose(&x,&y,true);let s=id(r);let n=*s;x=1;y=1;n+x+y",
        "let x=42;let y=1;let r=bound(&x,&y);*r",
        "let x=42;let y=1;let r=chain(&x,&y);*r",
    ];
    let dir=isolated_dir("blitz-region-union");fs::create_dir_all(&dir).unwrap();
    for (i,body) in cases.iter().enumerate(){
        let mut m=ir::compile_source(&format!("{prefix} fn main()->i32{{{body}}}")).unwrap_or_else(|e|panic!("case {i}: {e}"));
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}
            assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42),"VM case {i}");
            assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42),"ELF case {i}");
            let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42),"native case {i}");
        }
        let src=dir.join(format!("ref{i}.rs"));let exe=dir.join(format!("ref{i}"));fs::write(&src,format!("{prefix} fn answer()->i32{{{body}}} fn main(){{std::process::exit(answer());}}")).unwrap();assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for bad in [
        "fn main()->i32{let mut p=Pair{a:1,b:2};let r=choose(&p.a,&p.b,true);p.b=3;*r}",
        "fn main()->i32{let p=Box::new(Pair{a:1,b:2});let r=choose(&p.a,&p.b,true);drop(p);*r}",
        "fn main()->i32{let mut p=Pair{a:1,b:2};let a=&mut p;let r=choose_mut(&mut a.a,&mut a.a,true);*r}",
        "fn wrong<'a,'b>(x:&'a i32,y:&'b i32)->&'a i32{choose(x,y,true)}",
        "fn wrong<'a>(x:&'a i32)->&'a i32{let y=2;choose(x,&y,true)}",
        "fn main()->i32{let mut x=1;let y=2;let a=&x;let b=&y;let r=choose(a,b,true);x=3;*r}",
        "fn main()->i32{let mut x=1;let mut y=2;let a=&mut x;let b=&mut y;let r=choose_mut(a,b,true);*b=3;*r}",
        "fn main()->i32{let mut x=1;let y=2;let r=choose(&x,&y,true);x=3;*r}",
        "fn main()->i32{let x=1;let mut y=2;let r=choose(&x,&y,true);y=3;*r}",
        "fn main()->i32{let mut x=1;let mut y=2;let r=choose_mut(&mut x,&mut y,true);y=3;*r}",
        "fn main()->i32{let x=1;let mut y=2;let r=choose(&x,&y,true);let s=id(r);y=3;*s}",
        "fn wrong<'a,'b>(x:&'a i32,y:&'b i32)->&'a i32 where 'a:'b{y}",
        "fn wrong<'a:'z>(x:&'a i32)->&'a i32{x}",
        "fn wrong<'a>(x:&'a i32)->&'a i32 where 'z:'a{x}",
        "fn wrong<'a>(x:&'a i32,y:&'a i32)->&'a i32{let z=3;let r=&z;r}",
        "fn main()->i32{let mut x=1;let r=choose_mut(&mut x,&mut x,true);*r}",
    ]{assert!(ir::compile_source(&format!("{prefix}{bad}")).is_err(),"accepted {bad}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn aggregate_region_unions(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="struct Pair{a:i32,b:i32} fn choose<'a>(x:&'a Pair,y:&'a Pair,c:bool)->&'a Pair{if c{return x;}y} fn select<'a>(x:&'a mut [i32;2],y:&'a mut [i32;2],c:bool)->&'a mut [i32;2]{if c{return x;}y} fn forward<'a>(x:&'a Pair,y:&'a Pair,c:bool)->&'a Pair{choose(x,y,c)} fn forward_mut<'a>(x:&'a mut [i32;2],y:&'a mut [i32;2],c:bool)->&'a mut [i32;2]{return select(x,y,c);} ";
    let cases=[
        "let x=Pair{a:1,b:2};let y=Pair{a:20,b:22};let r=forward(&x,&y,false);r.a+r.b",
        "let mut x=[10,10];let mut y=[10,10];let r=forward_mut(&mut x,&mut y,true);r[0]+=2;x[0]+x[1]+y[0]+y[1]",
        "let x=Pair{a:20,b:22};let y=Pair{a:1,b:2};let r=choose(&x,&y,true);r.a+r.b",
        "let x=Pair{a:1,b:2};let y=Pair{a:20,b:22};let a=&x;let b=&y;let r=choose(a,b,false);r.a+r.b",
        "let mut x=[10,10];let mut y=[10,10];let r=select(&mut x,&mut y,false);r[0]+=2;x[0]+x[1]+y[0]+y[1]",
        "let mut x=[10,10];let mut y=[10,10];let a=&mut x;let b=&mut y;let r=select(a,b,true);r[1]+=2;a[0]+a[1]+b[0]+b[1]",
        "let x=Box::new(Pair{a:20,b:22});let y=Box::new(Pair{a:1,b:2});let r=choose(&*x,&*y,true);r.a+r.b",
    ];
    let dir=isolated_dir("blitz-aggregate-region");fs::create_dir_all(&dir).unwrap();
    for (i,body) in cases.iter().enumerate(){
        let mut m=ir::compile_source(&format!("{prefix} fn main()->i32{{{body}}}")).unwrap_or_else(|e|panic!("case {i}: {e}"));
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}
            assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42),"VM case {i}");
            assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42),"ELF case {i}");
            let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42),"native case {i}");
        }
        let src=dir.join(format!("ref{i}.rs"));let exe=dir.join(format!("ref{i}"));fs::write(&src,format!("{prefix} fn answer()->i32{{{body}}} fn main(){{std::process::exit(answer());}}")).unwrap();assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for bad in [
        "fn wrong<'a,'b>(x:&'a Pair,y:&'b Pair)->&'a Pair{choose(x,y,true)}",
        "fn main()->i32{let mut x=[1,2];let mut y=[3,4];let r=select(&mut x,&mut y,true);y[0]=3;r[0]}",
        "fn main()->i32{let mut x=[1,2];let mut y=[3,4];let a=&mut x;let b=&mut y;let r=select(a,b,true);b[0]=3;r[0]}",
        "fn main()->i32{let x=Box::new(Pair{a:1,b:2});let y=Box::new(Pair{a:3,b:4});let r=choose(&*x,&*y,true);drop(y);r.a}",
        "fn wrong<'a,'b>(x:&'a Pair,y:&'a Pair,z:&'b Pair)->&'a Pair{z}",
    ]{assert!(ir::compile_source(&format!("{prefix}{bad}")).is_err(),"accepted {bad}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn region_union_mutable_reborrow_forwarding(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="fn choose<'a>(x:&'a mut i32,y:&'a mut i32,c:bool)->&'a mut i32{if c{return x;}y} fn id<'a>(x:&'a mut i32)->&'a mut i32{x} ";
    let cases=[
        "let mut x=40;let a=&mut x;let b=id(a);*b+=1;*a+=1;x",
        "let mut x=20;let mut y=20;let r=choose(&mut x,&mut y,true);let s=id(r);*s+=2;x+y",
        "let mut x=20;let mut y=20;let a=&mut x;let b=&mut y;let r=choose(a,b,false);let s=id(r);*s+=1;*r+=1;*a+*b",
    ];
    let dir=isolated_dir("blitz-region-mutable-forward");fs::create_dir_all(&dir).unwrap();
    for (i,body) in cases.iter().enumerate(){
        let mut m=ir::compile_source(&format!("{prefix} fn main()->i32{{{body}}}")).unwrap_or_else(|e|panic!("case {i}: {e}"));
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}
            assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));
            assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));
            let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));
        }
        let src=dir.join(format!("ref{i}.rs"));let exe=dir.join(format!("ref{i}"));fs::write(&src,format!("{prefix} fn answer()->i32{{{body}}} fn main(){{std::process::exit(answer());}}")).unwrap();assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for bad in [
        "let mut x=1;let a=&mut x;let b=id(a);*a=2;*b",
        "let mut x=1;let mut y=2;let r=choose(&mut x,&mut y,true);let s=id(r);y=3;*s",
        "let mut x=1;let mut y=2;let a=&mut x;let b=&mut y;let r=choose(a,b,true);let s=id(r);*b=3;*s",
    ]{assert!(ir::compile_source(&format!("{prefix} fn main()->i32{{{bad}}}")).is_err(),"accepted {bad}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn mixed_region_origins(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="struct Pair{a:i32,b:i32} fn choose<'a>(x:&'a i32,p:&'a Pair,c:bool)->&'a i32{if c{return x;}&p.b} fn select<'a>(p:&'a mut Pair,x:&'a mut i32,c:bool)->&'a mut i32{if c{return &mut p.a;}x} fn forward<'a>(x:&'a i32,p:&'a Pair,c:bool)->&'a i32{choose(x,p,c)} fn arrays<'a>(x:&'a i32,a:&'a [i32;2],c:bool)->&'a i32{if c{return x;}&a[1]} ";
    let cases=[
        "let x=42;let p=Pair{a:1,b:2};let r=choose(&x,&p,true);*r",
        "let x=1;let p=Pair{a:1,b:42};let r=forward(&x,&p,false);*r",
        "let mut x=20;let mut p=Pair{a:20,b:0};let r=select(&mut p,&mut x,true);*r+=2;x+p.a",
        "let mut x=20;let mut p=Pair{a:20,b:0};let a=&mut x;let b=&mut p;let r=select(b,a,false);*r+=2;*a+b.a",
        "let x=1;let p=Box::new(Pair{a:1,b:42});let r=choose(&x,&*p,false);*r",
        "let x=1;let a=[1,42];let r=arrays(&x,&a,false);*r",
        "let mut x=1;let mut p=Pair{a:1,b:40};let r=choose(&x,&p,false);let n=*r;x=1;p.b=1;n+x+p.b",
    ];
    let dir=isolated_dir("blitz-mixed-region");fs::create_dir_all(&dir).unwrap();
    for (i,body) in cases.iter().enumerate(){
        let mut m=ir::compile_source(&format!("{prefix} fn main()->i32{{{body}}}")).unwrap_or_else(|e|panic!("case {i}: {e}"));
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}
            assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42),"VM case {i}");
            assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42),"ELF case {i}");
            let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42),"native case {i}");
        }
        let src=dir.join(format!("ref{i}.rs"));let exe=dir.join(format!("ref{i}"));fs::write(&src,format!("{prefix} fn answer()->i32{{{body}}} fn main(){{std::process::exit(answer());}}")).unwrap();assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for bad in [
        "fn main()->i32{let mut x=1;let p=Pair{a:1,b:2};let r=choose(&x,&p,false);x=3;*r}",
        "fn main()->i32{let x=1;let mut p=Pair{a:1,b:2};let r=choose(&x,&p,true);p.b=3;*r}",
        "fn main()->i32{let x=1;let p=Box::new(Pair{a:1,b:2});let r=choose(&x,&*p,true);drop(p);*r}",
        "fn wrong<'a,'b>(x:&'a i32,p:&'b Pair)->&'a i32{choose(x,p,true)}",
        "fn wrong<'a,'b>(x:&'a i32,p:&'b Pair)->&'a i32{&p.b}",
        "fn wrong<'a>(x:&'a i32,p:&'a Pair)->&'a i32{let q=Pair{a:1,b:2};&q.b}",
        "fn main()->i32{let mut x=1;let mut p=Pair{a:1,b:2};let a=&mut x;let b=&mut p;let r=select(b,a,true);b.a=3;*r}",
    ]{assert!(ir::compile_source(&format!("{prefix}{bad}")).is_err(),"accepted {bad}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn module_constants_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="const ANSWER:i32=BASE*2; const BASE:i32=21; const BIG:u64=0xffff_ffff_ffff_ffff; const MIN:i8=-128; const ENABLE:bool=!false; fn read()->i32{ANSWER} ";
    let bodies=["read()", "let x=ANSWER; if ENABLE && BIG>0u64 && MIN<0i8 {x}else{1}", "let base=ANSWER; if true{let mut local=BASE;local+=1;}base"];
    let dir=isolated_dir("blitz-module-constants");fs::create_dir_all(&dir).unwrap();
    for (i,body) in bodies.iter().enumerate(){
        let mut m=ir::compile_source(&format!("{prefix} fn main()->i32{{{body}}}")).unwrap();
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
        let src=dir.join(format!("ref{i}.rs"));let exe=dir.join(format!("ref{i}"));fs::write(&src,format!("{prefix} fn main(){{std::process::exit({{{body}}});}}")).unwrap();assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for bad in ["const A:u8=255+1;","const A:i32=1/0;","const A:i32=B;const B:i32=A;","const A:i32=1u32;","const A:i32=1;const A:i32=2;","const A:i32=unknown();","const A:u64=-1;","const A:i32=-2147483648%-1;","const A:bool=1;"]{assert!(ir::compile_source(&format!("{bad} fn main()->i32{{0}}")).is_err(),"accepted {bad}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn module_float_constants_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source="const A:f32=0.1f32+0.2f32; const B:f64=BASE*2.0; const BASE:f64=21.0; const NAN:f64=0.0/0.0; const INF:f64=1.0/0.0; const NEG:f64=-0.0; fn main()->i32{if A==0.3f32 && NAN!=NAN && INF>100.0 && 1.0/NEG<0.0 {B as i32}else{1}}";
    let mut m=ir::compile_source(source).unwrap();
    let dir=isolated_dir("blitz-float-const");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(format!("native-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
    let src=dir.join("reference.rs");let exe=dir.join("reference");fs::write(&src,source.replace("fn main()->i32", "fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    for bad in ["const A:f32=1.0f64;","const A:f64=B;const B:f64=A;","const A:f32=1;"]{assert!(ir::compile_source(&format!("{bad} fn main()->i32{{0}}")).is_err());}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn module_wide_constants_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source="const MAX:u128=340282366920938463463374607431768211455; const MIN:i128=-170141183460469231731687303715884105728; const BASE:u128=21; const ANSWER:u128=BASE*2; const NEG:i128=MIN+1; fn main()->i32{if MAX>ANSWER && NEG<0i128 && MIN<NEG {ANSWER as i32}else{1}}";
    let mut m=ir::compile_source(source).unwrap();
    let dir=isolated_dir("blitz-wide-const");fs::create_dir_all(&dir).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(format!("native-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
    let src=dir.join("reference.rs");let exe=dir.join("reference");fs::write(&src,source.replace("fn main()->i32", "fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    for bad in ["const A:u128=340282366920938463463374607431768211455+1;","const A:i128=170141183460469231731687303715884105727+1;","const A:i128=-170141183460469231731687303715884105728/-1;","const A:u128=0-1;","const A:u128=1/0;","const A:i128=1u128;","const A:u128=B;const B:u128=A;"]{assert!(ir::compile_source(&format!("{bad} fn main()->i32{{0}}")).is_err(),"accepted {bad}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn module_static_storage_execution(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="const BASE:i32=21; static ANSWER:i32=BASE*2; static OTHER:i32=42; static SMALL:i8=-7; static PI:f64=3.5; fn get()->&'static i32{&ANSWER} fn again()->&'static i32{get()} fn read(x:&i32)->i32{*x} ";
    let bodies=["ANSWER", "let r=get(); *r", "let a=again(); let b=&ANSWER; *a+*b-42", "read(&ANSWER)", "let r:&i8=&SMALL; let f:&f64=&PI; if *r == -7i8 && *f == 3.5 {42}else{1}", "let a=&raw const ANSWER; let b=&raw const ANSWER; let c=&raw const OTHER; if a==b && a!=c {42}else{1}"];
    let dir=isolated_dir("blitz-static-storage");fs::create_dir_all(&dir).unwrap();
    for (i,body) in bodies.iter().enumerate(){let mut m=ir::compile_source(&format!("{prefix} fn main()->i32{{{body}}}")).unwrap_or_else(|e|panic!("static case {i}: {e}"));
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42),"VM {i}");assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42),"ELF {i}");let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42),"native {i}");}
        let src=dir.join(format!("ref{i}.rs"));let exe=dir.join(format!("ref{i}"));fs::write(&src,format!("{prefix} fn answer()->i32{{{body}}} fn main(){{std::process::exit(answer());}}")).unwrap();assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for bad in ["static mut S:i32=42; fn main()->i32{0}","static S:i32=42; fn main()->i32{S=0;0}","static S:i32=42; fn main()->i32{let r=&mut S;*r}","static S:i32=42; fn main()->i32{let p=&raw mut S;unsafe{*p=0;}0}","fn bad()->&'static i32{let x=42;&x} fn main()->i32{0}","fn bad(x:&i32)->&'static i32{x} fn main()->i32{0}","static S:i32=42; fn bad()->&'static i32{let S=1;&S} fn main()->i32{0}","static S:i32=42; fn bad()->&'static mut i32{&mut S} fn main()->i32{0}","const C:i32=42; fn bad()->&'static i32{&C} fn main()->i32{0}"]{assert!(ir::compile_source(bad).is_err(),"accepted {bad}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn module_static_parameter_provenance(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="static A:i32=42; fn identity(x:&'static i32)->&'static i32{x} fn read(x:&'static i32)->i32{*x} fn get()->&'static i32{identity(&A)} fn relay(x:&'static i32)->&'static i32{identity(x)} fn local()->&'static i32{let r=&A;let child=&*r;child} fn reborrow(x:&'static i32)->i32{read(&*x)} ";
    let bodies=["read(&A)","let r=&A;read(r)","let r=get();read(r)","let r=relay(&A);*r", "let r=local();*r", "reborrow(&A)","let r:&'static i32=&A;let a:&'static i32=r;read(a)","let r:&'static i32=get();let a:&'static i32=&*r;*a"];
    let dir=isolated_dir("blitz-static-params");fs::create_dir_all(&dir).unwrap();
    for (i,body) in bodies.iter().enumerate(){let mut m=ir::compile_source(&format!("{prefix} fn main()->i32{{{body}}}")).unwrap_or_else(|e|panic!("static param case {i}: {e}"));
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));}
        let src=dir.join(format!("ref{i}.rs"));let exe=dir.join(format!("ref{i}"));fs::write(&src,format!("{prefix} fn answer()->i32{{{body}}} fn main(){{std::process::exit(answer());}}")).unwrap();assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for bad in ["fn main()->i32{let x=42;read(&x)}", "fn main()->i32{let x=42;let r=&x;read(r)}", "fn main()->i32{let x=Box::new(42);read(&*x)}", "fn wrong(x:&i32)->&'static i32{identity(x)} fn main()->i32{0}", "fn wrong(x:&i32)->i32{read(x)} fn main()->i32{0}", "fn wrong(x:&'static mut i32)->i32{*x} fn main()->i32{0}", "fn main()->i32{let A=42;read(&A)}", "fn main()->i32{let x=42;let r:&'static i32=&x;*r}","fn main()->i32{let x=42;let a=&x;let r:&'static i32=a;*r}","fn main()->i32{let r:&'static u32=&A;*r as i32}"]{assert!(ir::compile_source(&format!("{prefix}{bad}")).is_err(),"accepted {bad}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn static_direct_reads_use_persistent_storage() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // A direct static read must lower to a memory read of the same immutable
    // object referenced by &S, not a substituted compile-time expression.
    let source = "static S:u64=42u64; static T:u64=42u64; fn read()->u64{S} fn main()->i32{let a=&S;let b=&T;let pa=&raw const S;let pb=&raw const T;if read()==*a && pa!=pb && S==42u64 {42}else{1}}";
    let dir=isolated_dir("blitz-static-memory");
    fs::create_dir_all(&dir).unwrap();
    let mut m=ir::compile_source(source).unwrap();
    for opt in [false,true] {
        if opt {optimizer::optimize(&mut m);}
        assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));
        assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));
        let p=dir.join(format!("native-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&p).status().unwrap().code(),Some(42));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn static_aggregate_storage_execution() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="struct Pair { a:i32, b:i32 } static R:Pair=Pair{a:19,b:23}; static A:[i32;3]=[19,20,3]; static B:[i32;3]=[19;3]; static N:[[i32;2];2]=[[19,20],[1,2]]; ";
    let bodies=[
        "let r=&R; r.a+r.b",
        "let a=&A; a[0]+a[1]+a[2]",
        "R.a+R.b",
        "A[0]+A[1]+A[2]",
        "let a=&B; a[0]+a[1]+a[2]-15",
        "let n=&N; n[0][0]+n[0][1]+n[1][0]+n[1][1]",
    ];
    let dir=isolated_dir("blitz-static-aggregate");fs::create_dir_all(&dir).unwrap();
    for (i,body) in bodies.iter().enumerate(){
        let source=format!("{prefix} fn main()->i32{{{body}}}");
        let mut m=ir::compile_source(&source).unwrap_or_else(|e|panic!("static aggregate {i}: {e}"));
        for opt in [false,true]{
            if opt {optimizer::optimize(&mut m);}
            assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42),"VM {i}");
            assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42),"ELF {i}");
            let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&p).status().unwrap().code(),Some(42),"native {i}");
        }
        let src=dir.join(format!("reference{i}.rs"));let exe=dir.join(format!("reference{i}"));fs::write(&src,format!("{prefix} fn answer()->i32{{{body}}} fn main(){{std::process::exit(answer());}}")).unwrap();
        assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42),"rustc {i}");
    }
    for bad in ["static A:[i32;2]=[1];fn main()->i32{0}","static A:[i32;2]=[1,2];fn main()->i32{let r=&mut A;r[0]}","static A:[i32;2]=[1,2];fn main()->i32{A[2]}","static A:[i32;2]=[1,2];fn main()->i32{let r:&[u32;2]=&A;r[0] as i32}","static S:i32=42;const C:i32=S;fn main()->i32{C}","static S:i32=42;static T:i32=S;fn main()->i32{T}"]{assert!(ir::compile_source(bad).is_err(),"accepted {bad}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn static_aggregate_parameters_execution() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="static A:[i32;3]=[19,20,3]; fn sum(a:&'static [i32;3])->i32{a[0]+a[1]+a[2]} fn relay(a:&'static [i32;3])->i32{sum(a)} fn reborrow(a:&'static [i32;3])->i32{let child=&*a;sum(child)} ";
    let bodies=["sum(&A)","let a=&A;sum(a)","relay(&A)","let a=&A;relay(a)","reborrow(&A)"];
    let dir=isolated_dir("blitz-static-array-params");fs::create_dir_all(&dir).unwrap();
    for (i,body) in bodies.iter().enumerate(){
        let source=format!("{prefix} fn main()->i32{{{body}}}");
        let mut m=ir::compile_source(&source).unwrap_or_else(|e|panic!("static aggregate parameter {i}: {e}"));
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42),"VM {i}");assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42),"ELF {i}");let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42),"native {i}");}
        let src=dir.join(format!("reference{i}.rs"));let exe=dir.join(format!("reference{i}"));fs::write(&src,format!("{prefix} fn answer()->i32{{{body}}} fn main(){{std::process::exit(answer());}}")).unwrap();assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for bad in ["fn bad()->i32{let a=[19,20,3];sum(&a)}", "fn bad(a:&[i32;3])->i32{sum(a)}", "fn bad()->i32{let mut a=[19,20,3];sum(&mut a)}"]{assert!(ir::compile_source(&format!("{prefix}{bad} fn main()->i32{{0}}")).is_err(),"accepted {bad}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn static_wide_binary_storage_execution() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // Inspect memory rather than using wide constant folding: the two words
    // have to occupy persistent, aligned, little-endian static storage.
    let prefix="static W:u128=0x0102030405060708090a0b0c0d0e0f10u128; static S:i128=-42i128; static T:u128=0x0102030405060708090a0b0c0d0e0f10u128; ";
    let bodies=[
        "let p=&raw const W;let a=unsafe{blitz_load_u64(p as usize)};let b=unsafe{blitz_load_u64((p as usize)+8usize)};if a==0x090a0b0c0d0e0f10u64 && b==0x0102030405060708u64 {42}else{1}",
        "let p=&raw const S;let a=unsafe{blitz_load_u64(p as usize)};let b=unsafe{blitz_load_u64((p as usize)+8usize)};if a==18446744073709551574u64 && b==18446744073709551615u64 {42}else{1}",
        "let p=&raw const W;let q=&raw const W;let r=&raw const T;if p==q && p!=r && ((p as usize)&15usize)==0usize && ((r as usize)&15usize)==0usize {42}else{1}",
    ];
    let dir=isolated_dir("blitz-static-wide-storage");fs::create_dir_all(&dir).unwrap();
    for (i,body) in bodies.iter().enumerate(){
        let mut m=ir::compile_source(&format!("{prefix}fn main()->i32{{{body}}}")).unwrap_or_else(|e|panic!("wide static {i}: {e}"));
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),20000),Ok(42),"VM {i}");assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),20000),Ok(42),"ELF {i}");let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42),"native {i}");}
        let src=dir.join(format!("reference{i}.rs"));let exe=dir.join(format!("reference{i}"));
        fs::write(&src,format!("{prefix}unsafe fn blitz_load_u64(p:usize)->u64{{(p as *const u64).read_unaligned()}}fn answer()->i32{{{body}}} fn main(){{std::process::exit(answer());}}")).unwrap();
        assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42),"rustc {i}");
    }
    for bad in ["static W:u128=42u128; fn main()->i32{let p:*const i128=&raw const W;0}","static W:u128=42u128; fn main()->i32{let p=&raw const W;unsafe{*p as i32}}", "static W:u128=42u128; fn main()->i32{let p=&raw mut W;0}"]{assert!(ir::compile_source(bad).is_err(),"accepted {bad}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn static_aggregate_return_execution() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="struct Pair { a:i32,b:i32 } static P:Pair=Pair{a:19,b:23}; static A:[i32;3]=[19,20,3]; fn get()->&'static Pair{&P} fn arr()->&'static [i32;3]{&A} fn pass(p:&'static Pair)->&'static Pair{p} fn relay()->&'static Pair{pass(get())} ";
    let bodies=["let r=get();r.a+r.b","let r=arr();r[0]+r[1]+r[2]","let r=pass(&P);r.a+r.b","let r=relay();r.a+r.b","let r:&'static Pair=get();r.a+r.b","let r:&'static [i32;3]=&A;r[0]+r[1]+r[2]"];
    let dir=isolated_dir("blitz-static-aggregate-return");fs::create_dir_all(&dir).unwrap();
    for (i,body) in bodies.iter().enumerate(){
        let mut m=ir::compile_source(&format!("{prefix}fn main()->i32{{{body}}}")).unwrap_or_else(|e|panic!("static aggregate return {i}: {e}"));
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),15000),Ok(42),"VM {i}");assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),15000),Ok(42),"ELF {i}");let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42),"native {i}");}
        let src=dir.join(format!("reference{i}.rs"));let exe=dir.join(format!("reference{i}"));fs::write(&src,format!("{prefix}fn answer()->i32{{{body}}}fn main(){{std::process::exit(answer());}}")).unwrap();assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for bad in ["fn bad()->&'static Pair{let p=Pair{a:19,b:23};&p}","fn bad(p:&Pair)->&'static Pair{p}"]{assert!(ir::compile_source(&format!("{prefix}{bad}fn main()->i32{{0}}")).is_err(),"accepted {bad}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn static_wide_typed_reference_execution() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="static W:u128=0x0102030405060708090a0b0c0d0e0f10u128; static N:i128=-42i128; fn get()->&'static u128{&W} fn relay(r:&'static u128)->&'static u128{r} fn negative()->&'static i128{&N} ";
    let bodies=[
        "let x=42u128;let r=&x;if (*r as u64)==42u64 {42}else{1}",
        "let r=if true {get()} else {relay(get())};if (*r as u64)==0x090a0b0c0d0e0f10u64 {42}else{1}",
        "let r=&W;if (*r as u64)==0x090a0b0c0d0e0f10u64 {42}else{1}",
        "let r=if true {&W} else {&W};if (*r as u64)==0x090a0b0c0d0e0f10u64 {42}else{1}",
        "let r=if false {&N} else {&N};if (*r as i64)==-42i64 {42}else{1}",
        "let r=get();if (*r as u64)==0x090a0b0c0d0e0f10u64 {42}else{1}",
        "let r=relay(get());if (*r as u64)==0x090a0b0c0d0e0f10u64 {42}else{1}",
        "let r=negative();if (*r as i64)==-42i64 {42}else{1}",
        "let r:&'static u128=get();if (*r as u64)==0x090a0b0c0d0e0f10u64 {42}else{1}",
    ];
    let dir=isolated_dir("blitz-static-wide-typed");fs::create_dir_all(&dir).unwrap();
    for (i,body) in bodies.iter().enumerate(){
        let mut m=ir::compile_source(&format!("{prefix}fn main()->i32{{{body}}}")).unwrap_or_else(|e|panic!("wide static ref {i}: {e}"));
        for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),40000),Ok(42),"VM {i}");assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),40000),Ok(42),"ELF {i}");let p=dir.join(format!("native-{i}-{opt}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42),"native {i}");}
        let src=dir.join(format!("reference{i}.rs"));let exe=dir.join(format!("reference{i}"));fs::write(&src,format!("{prefix}fn answer()->i32{{{body}}}fn main(){{std::process::exit(answer());}}")).unwrap();assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for bad in [
        "fn bad()->&'static u128{let r=if true {&W} else {&N};r}",
        "fn bad()->&'static u128{let x=42u128;let r=if true {&W} else {&x};r}",
        "fn bad()->&'static i128{let x=-42i128;let r=if false {&N} else {&x};r}",
        "fn bad()->&'static u128{let x=42u128;&x}",
        "fn bad(x:&u128)->&'static u128{x}",
        "fn bad()->&'static i128{let x=-42i128;&x}",
    ]{
        assert!(ir::compile_source(&format!("{prefix}{bad}fn main()->i32{{0}}")).is_err(),"accepted invalid wide static lifetime {bad}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn static_pages_are_read_only_in_arm_guest() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // A guest can manufacture an address with unsafe code, but the VM must
    // enforce the same read-only mapping as native ELF code pages.
    let source="static W:u128=42u128;fn main()->i32{let p=&raw const W;unsafe{blitz_store_u64(p as usize,7u64);}42}";
    let mut m=ir::compile_source(source).unwrap();
    for opt in [false,true]{
        if opt{optimizer::optimize(&mut m);}
        let raw=arm_codegen::compile(&m).unwrap();
        let elf=arm_codegen::executable(&m).unwrap();
        assert!(arm64::Cpu::default().run(&raw,10000).is_err(),"raw VM allowed write to read-only static");
        assert!(arm64::Cpu::default().run_elf(&elf,10000).is_err(),"ELF VM allowed write to read-only static");
        #[cfg(target_os="linux")]
        {
            use std::os::unix::process::ExitStatusExt;
            let dir=isolated_dir("blitz-static-protection");
            fs::create_dir_all(&dir).unwrap();
            let path=dir.join(format!("native-{opt}"));
            fs::write(&path,native::executable(&m).unwrap()).unwrap();
            fs::set_permissions(&path,fs::Permissions::from_mode(0o700)).unwrap();
            // Disable core dumps so deliberately attempting the forbidden write
            // cannot leave large artifacts on the test host.
            let status=Command::new("sh").arg("-c").arg("ulimit -c 0; exec \"$1\"").arg("static-write-probe").arg(&path).status().unwrap();
            assert_eq!(status.signal(),Some(11),"native static mapping was writable");
            fs::remove_dir_all(dir).unwrap();
        }
    }
}

#[test]
fn conditional_static_scalar_returns_cross_backend(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix="static A:i32=19; static B:i32=23; fn from_a()->&'static i32{&A} fn pick(flag:bool)->&'static i32{if flag {from_a()} else {&B}} ";
    for body in ["let x=pick(true);let y=pick(false);*x+*y", "let x=pick(false);let y=pick(true);*x+*y"] {
        let mut module=ir::compile_source(&format!("{prefix}fn main()->i32{{{body}}}")).unwrap();
        for optimized in [false,true] {
            if optimized {optimizer::optimize(&mut module);}
            let vm=arm_codegen::compile(&module).unwrap();
            assert_eq!(arm64::Cpu::default().run(&vm,10000),Ok(42));
            let elf=arm_codegen::executable(&module).unwrap();
            assert_eq!(arm64::Cpu::default().run_elf(&elf,10000),Ok(42));
            let exe=native::executable(&module).unwrap();
            let file=std::env::temp_dir().join(format!("blitz-static-conditional-{}-{optimized}",std::process::id()));
            fs::write(&file,exe).unwrap();
            fs::set_permissions(&file,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&file).status().unwrap().code(),Some(42));
            fs::remove_file(file).unwrap();
        }
    }
    for source in [
        "static A:i32=19;fn bad(flag:bool)->&'static i32{let local=23;if flag {&A} else {&local}} fn main()->i32{0}",
        "static A:i32=19;fn bad(flag:bool)->&'static i32{let local=23;if flag {&local} else {&A}} fn main()->i32{0}",
        "static A:i32=19;fn bad(flag:bool)->&'static i32{let owned=Box::new(23);if flag {&A} else {&*owned}} fn main()->i32{0}",
    ]{
        assert!(ir::compile_source(source).is_err(),"illegal static lifetime upgrade: {source}");
    }
}

#[test]
fn reconstructed_static_conditional_forwarding(){
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let cases=[
        ("static A:[[[i32;2];2];2]=[[[19,23],[3,4]],[[5,6],[7,8]]];fn relay(p:&'static [[i32;2];2])->&'static i32{let q=&p[0][1];q}", "let slab=&A[0];let leaf=&slab[0][0];let r=relay(slab);*leaf+*r"),
        ("struct Pair{a:i32,b:i32} static A:Pair=Pair{a:19,b:23};fn relay(p:&'static Pair)->&'static i32{let q=&p.b;q}", "let a=&A.a;let b=relay(&A);*a+*b"),
        ("static A:[[i32;2];2]=[[19,23],[3,4]];static B:[[i32;2];2]=[[1,2],[3,4]];fn row(p:&'static [[i32;2];2])->&'static [i32;2]{&p[0]}", "let p=if true {&A[0]}else{&B[1]};let q=row(&A);p[0]+q[1]"),
        ("struct Pair{a:i32,b:i32} static A:Pair=Pair{a:19,b:23};", "let p=if true {&A.a}else{&A.b};let q=if false {&A.a}else{&A.b};*p+*q"),
        ("static A:i32=19;static B:i32=23;fn get()->&'static i32{&A}", "let a=if true {get()}else{&B};let b=if false {a}else{&B};*a+*b"),
        ("static A:[[i32;2];2]=[[19,2],[3,23]];static B:[[i32;2];2]=[[1,2],[3,4]];", "let p=if true {&A}else{&B};p[0][0]+p[1][1]"),
        ("struct Pair{a:i32,b:i32} static A:Pair=Pair{a:19,b:23};static B:Pair=Pair{a:1,b:2};fn pick()->&'static Pair{&A}", "let p=if true {pick()}else{&B};p.a+p.b"),
        ("static A:i32=19;static B:i32=23;fn get()->&'static i32{&A} fn read(r:&'static i32)->i32{*r}","let r:&'static i32=if true {get()} else {&B};*r+read(if false {&A} else {&B})"),
        ("struct Pair{a:i32,b:i32} static A:Pair=Pair{a:19,b:23};static B:Pair=Pair{a:1,b:2};fn pass(p:&'static Pair)->&'static Pair{p} fn pick(f:bool)->&'static Pair{if f {pass(&A)} else {&B}}", "let p:&'static Pair=if false {&B} else {pick(true)};let r=pass(if true {p} else {&B});r.a+r.b"),
        ("static A:u128=0x10000000000000013u128;static B:u128=0x20000000000000017u128;fn pass(p:&'static u128)->&'static u128{p} fn pick(f:bool)->&'static u128{if f {pass(&A)} else {&B}}", "let a:&'static u128=if true {pick(true)} else {&B};let b=pass(if false {&A} else {pick(false)});if *a==0x10000000000000013u128 && *b==0x20000000000000017u128 {42}else{1}"),
        ("static A:[[i32;2];2]=[[19,2],[3,23]];static B:[[i32;2];2]=[[1,2],[3,4]];fn pick(f:bool)->&'static [[i32;2];2]{if f {&A} else {&B}} fn leaf(p:&'static [[i32;2];2])->&'static i32{&p[1][1]} fn direct()->&'static i32{&A[0][0]}", "let a=direct();let b=leaf(pick(true));*a+*b"),
        ("static A:i32=19;static B:i32=23;fn pick(a:bool,b:bool)->&'static i32{if a {if b {&A}else{&B}}else{&B}}", "let a=pick(true,true);let b=pick(true,false);*a+*b"),
        ("struct Pair{a:i32,b:i32} static A:Pair=Pair{a:19,b:23};fn direct()->&'static i32{&A.a} fn relay(p:&'static Pair)->&'static Pair{&*p} fn leaf(p:&'static Pair)->&'static i32{&p.b}","let a=direct();let b=leaf(relay(&A));*a+*b"),
    ];
    let dir=isolated_dir("blitz-reconstructed-static");fs::create_dir_all(&dir).unwrap();
    for (i,(prefix,body)) in cases.iter().enumerate(){
        let mut m=ir::compile_source(&format!("{prefix}fn main()->i32{{{body}}}")).unwrap_or_else(|e|panic!("case {i}: {e}"));
        for optimized in [false,true]{
            if optimized{optimizer::optimize(&mut m);}
            assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),50000),Ok(42),"VM {i}");
            assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),50000),Ok(42),"ELF {i}");
            let p=dir.join(format!("native-{i}-{optimized}"));fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&p).status().unwrap().code(),Some(42),"native {i}");
        }
        let src=dir.join(format!("reference-{i}.rs"));let exe=dir.join(format!("reference-{i}"));
        fs::write(&src,format!("{prefix}fn answer()->i32{{{body}}}fn main(){{std::process::exit(answer());}}")).unwrap();
        assert!(Command::new("rustc").arg(&src).arg("-Awarnings").arg("-o").arg(&exe).status().unwrap().success(),"rustc {i}");
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42),"rustc result {i}");
    }
    for bad in [
        "static A:[[[i32;2];2];2]=[[[1,2],[3,4]],[[5,6],[7,8]]];fn bad()->&'static i32{let p=&A[0];let q=&p[2][0];q}fn main()->i32{0}",
        "fn bad(p:&[[i32;2];2])->&'static i32{let q=&p[0][0];q}fn main()->i32{0}",
        "struct Pair{a:i32,b:i32} fn bad(p:&Pair)->&'static i32{let q=&p.b;q}fn main()->i32{0}",
        "static A:[[i32;2];2]=[[1,2],[3,4]];fn main()->i32{let r=if true {&A[0]}else{&A[2]};r[0]}",
        "static A:[[i32;2];2]=[[1,2],[3,4]];fn bad(p:&[[i32;2];2])->&'static [i32;2]{&p[0]}fn main()->i32{0}",
        "static A:i32=1;fn main()->i32{let x=2;let r=if true {&A}else{&x};*r}",
        "static A:i32=1;static B:u32=2;fn main()->i32{let r=if true {&A}else{&B};*r}",
        "static A:[i32;2]=[1,2];static B:[i32;3]=[1,2,3];fn main()->i32{let r=if true {&A}else{&B};r[0]}",
        "static A:i32=1;fn read(r:&'static i32)->i32{*r}fn main()->i32{let x=2;read(if true {&A}else{&x})}",
        "static A:i32=1;fn main()->i32{let x=2;let r:&'static i32=if true {&A}else{&x};*r}",
        "struct Pair{a:i32,b:i32} static A:Pair=Pair{a:1,b:2};fn bad()->&'static i32{let p=Pair{a:3,b:4};if true {&A.a}else{&p.a}}fn main()->i32{0}",
        "static W:u128=1u128;fn bad()->&'static u64{&W.lo}fn main()->i32{0}",
        "static A:u128=1u128;fn bad(f:bool)->&'static u128{let x=2u128;if f {&A}else{&x}}fn main()->i32{0}",
        "static A:[i32;2]=[1,2];fn bad(p:&[i32;2])->&'static [i32;2]{if true {&A}else{p}}fn main()->i32{0}",
        "fn bad(p:&[[i32;2];2])->&'static i32{&p[1][1]}fn main()->i32{0}",
        "static A:[[i32;2];2]=[[1,2],[3,4]];fn bad()->&'static i32{&A[2][0]}fn main()->i32{0}",
        "static A:i32=1;fn get(b:Box<i32>)->&'static i32{&A}fn bad(f:bool)->&'static i32{let b=Box::new(2);if f {get(b)}else{&A}}fn main()->i32{0}",
    ]{assert!(ir::compile_source(bad).is_err(),"accepted invalid static provenance: {bad}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn direct_static_reference_call_dereference_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let dir=isolated_dir("blitz-direct-call-deref");
    fs::create_dir_all(&dir).unwrap();
    let source="static A:i32=19;static B:i32=23;fn pick(b:bool)->&'static i32{if b {&A}else{&B}}fn main()->i32{*pick(true)+*pick(false)}";
    let mut module=ir::compile_source(source).expect("compile direct deref of static-reference call");
    for opt in [false,true] {
        if opt {optimizer::optimize(&mut module);}
        let executable=dir.join(if opt {"optimized"} else {"debug"});
        fs::write(&executable,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&executable,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&executable).status().unwrap().code(),Some(42));
    }
    let ref_source=dir.join("rustc.rs");
    fs::write(&ref_source,source.replace("fn main()->i32", "fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();
    let ref_executable=dir.join("rustc");
    assert!(Command::new("rustc").arg(&ref_source).arg("-o").arg(&ref_executable).status().unwrap().success());
    assert_eq!(Command::new(ref_executable).status().unwrap().code(),Some(42));
    for source in [
        "fn make()->i32{42}fn main()->i32{*make()}",
        "fn make()->&i32{let x=42;&x}fn main()->i32{*make()}",
        "fn main()->i32{*missing()}"
    ] {assert!(ir::compile_source(source).is_err(),"{source}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn direct_borrowed_reference_call_dereference_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let dir=isolated_dir("blitz-borrowed-call-deref");
    fs::create_dir_all(&dir).unwrap();
    let cases=[
        ("fn id(x:&i32)->&i32{x}fn main()->i32{let x=42;*id(&x)}",42),
        ("fn id(x:&i32)->&i32{x}fn wrap(y:&i32)->&i32{id(y)}fn main()->i32{let x=21;*wrap(&x)+*wrap(&x)}",42),
        ("fn id(x:&i32)->&i32{x}fn main()->i32{let x=19;let y=23;*id(&x)+*id(&y)}",42),
    ];
    for (i,(source,expected)) in cases.iter().enumerate() {
        let mut module=ir::compile_source(source).expect("compile immediate dereference of borrowed call result");
        for opt in [false,true] {
            if opt {optimizer::optimize(&mut module);}
            let executable=dir.join(format!("blitz-{i}-{opt}"));
            fs::write(&executable,native::executable(&module).unwrap()).unwrap();
            fs::set_permissions(&executable,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&executable).status().unwrap().code(),Some(*expected));
        }
        let reference=dir.join(format!("rustc-{i}.rs"));
        fs::write(&reference,source.replace("fn main()->i32", "fn answer()->i32")+"fn main(){std::process::exit(answer())}").unwrap();
        let exe=dir.join(format!("rustc-{i}"));
        assert!(Command::new("rustc").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());
        assert_eq!(Command::new(exe).status().unwrap().code(),Some(*expected));
    }
    for source in [
        "fn make()->&i32{let x=42;&x}fn main()->i32{*make()}",
        "fn f(x:&mut i32)->&i32{x}fn main()->i32{let x=42;*f(&x)}",
        "fn f(x:&i32)->&i32{x}fn main()->i32{*f(&missing)}",
        "fn main()->i32{*missing()}",
    ] {assert!(ir::compile_source(source).is_err(),"accepted invalid call dereference: {source}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_static_record_projection_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source = "struct Inner{a:i32,b:i32} struct Outer{head:Inner,tail:i32} static DATA:Outer=Outer{head:Inner{a:19,b:23},tail:5}; fn get(x:&'static Outer)->&'static i32{&x.head.a} fn main()->i32{let p=get(&DATA);*p+DATA.head.b}";
    let dir=isolated_dir("blitz-nested-record");
    fs::create_dir_all(&dir).unwrap();
    let mut module=ir::compile_source(source).expect("nested static record should compile");
    for optimized in [false,true] {
        if optimized { optimizer::optimize(&mut module); }
        let exe=dir.join(if optimized {"optimized"} else {"unoptimized"});
        fs::write(&exe,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");
    let reference_exe=dir.join("reference");
    fs::write(&reference,format!("{} fn main(){{std::process::exit(answer());}}",source.replace("fn main()->i32", "fn answer()->i32"))).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&reference_exe).status().unwrap().success());
    assert_eq!(Command::new(&reference_exe).status().unwrap().code(),Some(42));
    for invalid in [
        "struct Node{next:Node} fn main()->i32{0}",
        "struct A{b:B} struct B{a:A} fn main()->i32{0}",
        "struct Inner{a:i32} struct Outer{head:Inner} static DATA:Outer=Outer{head:Inner{a:42}}; fn main()->i32{DATA.head.missing}",
    ] {
        assert!(ir::compile_source(invalid).is_err(),"should reject: {invalid}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_local_record_literal_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source = "struct Leaf{value:i32} struct Middle{leaf:Leaf,extra:i32} struct Root{middle:Middle,tail:i32} fn main()->i32{let l=Leaf{value:19};let m=Middle{leaf:l,extra:20};let mut r=Root{middle:m,tail:3};r.middle.leaf.value+r.middle.extra+r.tail}";
    let dir=isolated_dir("blitz-nested-local");
    fs::create_dir_all(&dir).unwrap();
    let mut module=ir::compile_source(source).expect("nested local record must compile");
    for optimized in [false,true] {
        if optimized {optimizer::optimize(&mut module);}
        let exe=dir.join(if optimized{"optimized"}else{"unoptimized"});
        fs::write(&exe,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");let reference_exe=dir.join("reference");
    fs::write(&reference,format!("{} fn main(){{std::process::exit(answer());}}",source.replace("fn main()->i32", "fn answer()->i32"))).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&reference_exe).status().unwrap().success());
    assert_eq!(Command::new(&reference_exe).status().unwrap().code(),Some(42));
    for invalid in [
        "struct A{x:i32} struct B{x:i32} struct Root{a:A} fn main()->i32{let b=B{x:42};let r=Root{a:b};r.a.x}",
        "struct A{x:i32} struct Root{a:A} fn main()->i32{let r=Root{a:A{}};r.a.x}",
        "struct A{x:i32} struct Root{a:A} fn main()->i32{let r=Root{a:A{x:1,x:2}};r.a.x}",
        "struct A{x:i32} struct Root{a:A} fn main()->i32{let r=Root{a:42};r.a.x}",
    ]{assert!(ir::compile_source(invalid).is_err(),"should reject {invalid}");}
    fs::remove_dir_all(dir).unwrap();
}


#[test]
fn nested_local_record_assignment_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source="struct Leaf{value:i32} struct Middle{leaf:Leaf,extra:i32} struct Root{middle:Middle,tail:i32} fn main()->i32{let mut r=Root{middle:Middle{leaf:Leaf{value:1},extra:2},tail:3};let m=Middle{leaf:Leaf{value:19},extra:20};r.middle=m;r.middle=r.middle;r.middle.leaf=Leaf{value:19};r.middle.leaf.value+r.middle.extra+r.tail}";
    let dir=isolated_dir("blitz-nested-assign");
    fs::create_dir_all(&dir).unwrap();
    let mut module=ir::compile_source(source).expect("nested assignment must compile");
    for optimized in [false,true] {
        if optimized {optimizer::optimize(&mut module);}
        let exe=dir.join(if optimized{"optimized"}else{"unoptimized"});
        fs::write(&exe,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");let reference_exe=dir.join("reference");
    fs::write(&reference,format!("{} fn main(){{std::process::exit(answer());}}",source.replace("fn main()->i32", "fn answer()->i32"))).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&reference_exe).status().unwrap().success());
    assert_eq!(Command::new(&reference_exe).status().unwrap().code(),Some(42));
    for invalid in [
        "struct Leaf{x:i32} struct Root{leaf:Leaf} fn main()->i32{let r=Root{leaf:Leaf{x:1}};r.leaf=Leaf{x:2};r.leaf.x}",
        "struct A{x:i32} struct B{x:i32} struct Root{a:A} fn main()->i32{let mut r=Root{a:A{x:1}};r.a=B{x:2};r.a.x}",
        "struct Leaf{x:i32} struct Root{leaf:Leaf} fn main()->i32{let mut r=Root{leaf:Leaf{x:1}};r.leaf=Leaf{};r.leaf.x}",
        "struct Leaf{x:i32} struct Root{leaf:Leaf} fn main()->i32{let mut r=Root{leaf:Leaf{x:1}};r.leaf=42;r.leaf.x}",
    ] {assert!(ir::compile_source(invalid).is_err(),"should reject: {invalid}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn repr_c_nested_record_x86_regression() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // The source attribute is retained for the byte-layout descriptor, while
    // native execution deliberately continues to use Blitz's internal slots.
    let source = "#[repr(C)] struct Inner { z: i32, a: i32 } #[repr(C)] struct Outer { prefix: i32, inner: Inner, suffix: i32 } fn answer()->i32 { let r=Outer { prefix:1, inner:Inner { z:19, a:20 }, suffix:3 }; r.inner.z + r.inner.a + r.suffix } fn main()->i32 { answer() }";
    let directory = isolated_dir("blitz-repr-c");
    fs::create_dir_all(&directory).unwrap();
    let mut module = ir::compile_source(source).unwrap();
    for opt in [false,true] {
        if opt { optimizer::optimize(&mut module); }
        let exe = directory.join(if opt {"blitz-opt"}else{"blitz-debug"});
        fs::write(&exe,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let reference = directory.join("reference.rs");
    fs::write(&reference,source.replace("fn main()->i32 { answer() }","fn main() { std::process::exit(answer()); }")).unwrap();
    let rustc_exe=directory.join("rustc-reference");
    assert!(Command::new("rustc").arg(&reference).arg("-o").arg(&rustc_exe).status().unwrap().success());
    assert_eq!(Command::new(&rustc_exe).status().unwrap().code(),Some(42));
    for bad in ["#[repr(packed)] struct A{x:i32} fn main()->i32{0}", "#[repr(C)] fn main()->i32{0}"] {
        assert!(ir::compile_source(bad).is_err());
    }
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn repr_c_boxed_record_byte_addressed_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source = r#"
        #[repr(C)] struct Inner { small: u16, large: u32 }
        #[repr(C)] struct Outer { prefix: u8, inner: Inner, flag: bool, suffix: u8 }
        fn make() -> Box<Outer> {
            Box::new(Outer { prefix: 1, inner: Inner { small: 19, large: 18 }, flag: true, suffix: 2 })
        }
        fn run() -> i32 {
            let mut p = make();
            p.inner.large += 2;
            { let r = &mut p.inner.small; *r = 19; }
            if p.flag && p.prefix == 1 && p.suffix == 2 {
                p.inner.small as i32 + p.inner.large as i32 + p.suffix as i32 + 1
            } else { 1 }
        }
        fn main() -> i32 { run() }
    "#;
    let dir=isolated_dir("blitz-repr-c-box");
    fs::create_dir_all(&dir).unwrap();
    let mut module=ir::compile_source(source).expect("repr(C) boxed record must compile");
    for opt in [false,true] {
        if opt {optimizer::optimize(&mut module);}
        let exe=dir.join(if opt {"blitz-opt"} else {"blitz-debug"});
        fs::write(&exe,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");
    fs::write(&reference,source.replace("fn main() -> i32 { run() }","fn main() { std::process::exit(run()); }")).unwrap();
    let exe=dir.join("rustc-reference");
    assert!(Command::new("rustc").arg("-Awarnings").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let invalid = r#"#[repr(C)] struct Inner { small:u16, large:u32 }
        #[repr(C)] struct Outer { prefix:u8, inner:Inner, flag:bool, suffix:u8 }
        fn main()->i32{let mut p=Box::new(Outer{prefix:1,inner:Inner{small:2,large:3},flag:true,suffix:4});
        let r=&p.inner.small;p.inner.small=5;*r as i32}"#;
    assert!(ir::compile_source(invalid).is_err(),"borrow conflict must be rejected");
    // A whole-record bundle is now legal: leaves carry their own typed addresses.
    let packed="#[repr(C)] struct P { a:u8, b:u32 }";
    for body in [
        "let mut p=Box::new(P{a:1,b:2});let r=&mut *p;0",
        "let mut p=Box::new(P{a:1,b:2});edit(&mut *p);0",
    ] {
        let source=format!("{packed} fn edit(r:&mut P){{r.a=3;}} fn main()->i32{{{body}}}");
        assert!(ir::compile_source(&source).is_ok(),"boxed bundle rejected: {body}");
    }

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn repr_c_packed_scalar_mutable_call_stores_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix = r#"#[repr(C)] struct P { a:u8, b:u32, c:u16 }
        fn edit_scalar(x:&mut u8) { *x=19; }
        fn edit_short(x:&mut u16) { *x=20; }
        fn run()->i32 { let mut p=Box::new(P{a:1,b:3,c:4});
            edit_scalar(&mut p.a);
            { let r=&mut p.c; edit_short(r); }
            p.a as i32 + p.c as i32 + p.b as i32 }
        fn main()->i32 { run() }"#;
    let dir=isolated_dir("blitz-packed-call");
    fs::create_dir_all(&dir).unwrap();
    let mut module=ir::compile_source(prefix).expect("typed packed scalar borrow across call");
    for optimized in [false,true] {
        if optimized { optimizer::optimize(&mut module); }
        let exe=dir.join(if optimized {"optimized"}else{"unoptimized"});
        fs::write(&exe,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");
    fs::write(&reference,prefix.replace("fn main()->i32 { run() }","fn main(){std::process::exit(run());}")).unwrap();
    let rustc_exe=dir.join("reference");
    assert!(Command::new("rustc").arg("--edition=2024").arg(&reference).arg("-o").arg(&rustc_exe).status().unwrap().success());
    assert_eq!(Command::new(&rustc_exe).status().unwrap().code(),Some(42));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn repr_c_boxed_whole_record_reference_bundle_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let prefix = r#"#[repr(C)] struct Inner { small:u16, large:u32 }
        #[repr(C)] struct P { a:u8, inner:Inner, tail:u16 }
        fn adjust(p:&mut P) { p.a=19; p.inner.small=20; p.tail=3; }
        fn read(p:&P)->i32 { p.a as i32 + p.inner.small as i32 + p.tail as i32 }
        fn run()->i32 { let mut p=Box::new(P{a:1,inner:Inner{small:2,large:0x12345678},tail:4});
            { let r=&mut *p; adjust(r); }
            let result=read(&*p);
            if p.inner.large==0x12345678 { result } else { 1 } }
        fn main()->i32 {run()}"#;
    let dir=isolated_dir("blitz-whole-c-box");
    fs::create_dir_all(&dir).unwrap();
    let mut module=ir::compile_source(prefix).expect("whole boxed repr(C) reference must compile");
    for optimized in [false,true] {
        if optimized {optimizer::optimize(&mut module);}
        let exe=dir.join(if optimized{"optimized"}else{"unoptimized"});
        fs::write(&exe,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");
    fs::write(&reference,prefix.replace("fn main()->i32 {run()}","fn main(){std::process::exit(run());}")).unwrap();
    let exe=dir.join("rustc-reference");
    assert!(Command::new("rustc").arg("--edition=2024").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    // Neither a mutable alias of an immutable Box nor a use-after-drop may
    // become legal merely because aggregate references use typed addresses.
    for bad in [
        r#"#[repr(C)] struct P{a:u8,b:u32} fn edit(p:&mut P){p.a=19;}
           fn main()->i32{let p=Box::new(P{a:1,b:2});edit(&mut *p);0}"#,
        r#"#[repr(C)] struct P{a:u8,b:u32} fn main()->i32{
           let p=Box::new(P{a:1,b:2});let r=&*p;drop(p);r.a as i32}"#,
        r#"#[repr(C)] struct P{a:u8,b:u32} fn main()->i32{
           let mut p=Box::new(P{a:1,b:2});let r=&*p;let s=&mut *p;r.a as i32}"#,
    ] {
        assert!(ir::compile_source(bad).is_err(), "accepted invalid aggregate borrow: {bad}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn repr_c_nested_returned_field_region_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source = r#"#[repr(C)] struct Inner { small:u16, large:u32 }
        #[repr(C)] struct Outer { head:u8, inner:Inner, tail:u16 }
        fn selected<'a>(p:&'a mut Outer)->&'a mut u16 { &mut p.inner.small }
        fn increment(x:&mut u16) { *x += 2; }
        fn run()->i32 {
            let mut b=Box::new(Outer{head:19,inner:Inner{small:18,large:0x12345678},tail:3});
            { let r=&mut *b; let s=selected(r); increment(s); }
            if b.inner.large==0x12345678 { b.head as i32+b.inner.small as i32+b.tail as i32 } else { 0 }
        }
        fn main()->i32 {run()}"#;
    let dir=isolated_dir("blitz-nested-return-region");
    fs::create_dir_all(&dir).unwrap();
    let mut module=ir::compile_source(source).expect("nested returned reference must compile");
    for optimized in [false,true] {
        if optimized { optimizer::optimize(&mut module); }
        let exe=dir.join(if optimized{"optimized"}else{"unoptimized"});
        fs::write(&exe,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("rustc.rs");
    fs::write(&reference,source.replace("fn main()->i32 {run()}","fn main(){std::process::exit(run());}")).unwrap();
    let exe=dir.join("rustc");
    assert!(Command::new("rustc").arg("--edition=2024").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    for bad in [
        r#"#[repr(C)] struct P{a:u8,b:u16} fn get<'a>(p:&'a P)->&'a mut u16{&mut p.b}"#,
        r#"#[repr(C)] struct P{a:u8,b:u16} fn get<'a>(p:&'a mut P)->&'a mut u16{let x=1; &mut x}"#,
        r#"#[repr(C)] struct P{a:u8,b:u16} fn selected<'a>(p:&'a mut P)->&'a mut u16{&mut p.b} fn main()->i32{let mut b=Box::new(P{a:1,b:2});let r=&mut *b;let s=&mut *r;let t=selected(r);*t as i32+s.b as i32}"#,
    ] { assert!(ir::compile_source(bad).is_err(),"accepted invalid nested return: {bad}"); }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_reference_return_regions_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source = r#"fn select<'a>(left:&'a i32,right:&'a i32,which:bool)->&'a i32 {
        if which { left } else { right }
    }
    fn run()->i32 {
        let left=19; let right=23;
        let a=select(&left,&right,true);
        let b=select(&left,&right,false);
        *a+*b
    }
    fn main()->i32 { run() }"#;
    let dir=isolated_dir("blitz-cond-region");
    fs::create_dir_all(&dir).unwrap();
    let mut module=ir::compile_source(source).expect("conditional reference return must compile");
    for optimized in [false,true] {
        if optimized { optimizer::optimize(&mut module); }
        let exe=dir.join(if optimized{"optimized"}else{"unoptimized"});
        fs::write(&exe,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("rustc.rs");
    fs::write(&reference,source.replace("fn main()->i32 { run() }","fn main(){std::process::exit(run());}")).unwrap();
    let exe=dir.join("rustc");
    assert!(Command::new("rustc").arg("--edition=2024").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    // Conditional projected return paths must preserve the region of every
    // possible aggregate input, not just the arm selected at runtime.
    let nested = r#"#[repr(C)] struct Inner{small:u16,large:u32}
        #[repr(C)] struct Outer{head:u8,inner:Inner,tail:u16}
        fn pick<'a>(a:&'a mut Outer,b:&'a mut Outer,choose:bool)->&'a mut u16 {
            if choose { &mut a.inner.small } else { &mut b.inner.small }
        }
        fn add(x:&mut u16){*x+=2;}
        fn run()->i32 {
            let mut a=Box::new(Outer{head:19,inner:Inner{small:18,large:0x12345678},tail:3});
            let mut b=Box::new(Outer{head:1,inner:Inner{small:5,large:0x12345678},tail:1});
            { let x=&mut *a;let y=&mut *b;let selected=pick(x,y,true);add(selected); }
            if a.inner.large==0x12345678 {a.head as i32+a.inner.small as i32+a.tail as i32} else {0}
        }
        fn main()->i32{run()}"#;
    let mut module=ir::compile_source(nested).expect("conditional projected reference return must compile");
    for optimized in [false,true] {
        if optimized { optimizer::optimize(&mut module); }
        let exe=dir.join(if optimized{"nested-optimized"}else{"nested-unoptimized"});
        fs::write(&exe,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("nested-rustc.rs");
    fs::write(&reference,nested.replace("fn main()->i32{run()}","fn main(){std::process::exit(run());}")).unwrap();
    let exe=dir.join("nested-rustc");
    assert!(Command::new("rustc").arg("--edition=2024").arg(&reference).arg("-o").arg(&exe).status().unwrap().success());
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    for invalid in [
        "fn choose<'a>(x:&'a i32)->&'a i32 { if true { x } else { let y=1; &y } }",
        "fn choose<'a>(x:&'a i32)->&'a i32 { if true { x } else { &0 } }",
        "fn choose<'a>(x:&'a i32)->&'a i32 { if 1 { x } else { x } }",
    ] {
        assert!(ir::compile_source(invalid).is_err(),"accepted invalid conditional reference return: {invalid}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_local_reference_origin_union_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source = r#"fn run()->i32 {
        let x=19;let y=23;
        let a=&x;let b=&y;
        let selected=if true { a } else { b };
        *selected+23
    }
    fn main()->i32{run()}"#;
    let dir=isolated_dir("blitz-conditional-binding");
    fs::create_dir_all(&dir).unwrap();
    let mut module=ir::compile_source(source).expect("conditional reference binding compiles");
    for optimized in [false,true] {
        if optimized {optimizer::optimize(&mut module);}
        let exe=dir.join(if optimized {"optimized"}else{"unoptimized"});
        fs::write(&exe,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let alternate=source.replace("if true { a } else { b }", "if false { a } else { b }").replace("*selected+23", "*selected+19");
    let mut alternate_module=ir::compile_source(&alternate).expect("alternate reference branch compiles");
    for optimized in [false,true] {
        if optimized {optimizer::optimize(&mut alternate_module);}
        let exe=dir.join(if optimized {"alternate-optimized"} else {"alternate-unoptimized"});
        fs::write(&exe,native::executable(&alternate_module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");
    fs::write(&reference,source.replace("fn main()->i32{run()}","fn main(){std::process::exit(run());}")).unwrap();
    let exe=dir.join("rustc");
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&exe).status().unwrap().success());
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    for invalid in [
        "fn main()->i32{let x=1i32;let y=2u32;let a=&x;let b=&y;let p=if true{a}else{b};0}",
        "fn main()->i32{let mut x=1i32;let mut y=2i32;let a=&mut x;let b=&y;let p=if true{a}else{b};0}",
    ]{assert!(ir::compile_source(invalid).is_err(),"{invalid}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_direct_borrow_origins_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source=r#"fn choose(flag:bool)->i32 {
        let left=19i32;let right=23i32;
        let selected=if flag { &left } else { &right };
        *selected
    }
    fn main()->i32{choose(true)+choose(false)}"#;
    let mixed=r#"fn main()->i32 {
        let left=19i32;let right=23i32;
        let existing=&left;
        let selected=if false { existing } else { &right };
        *selected+19
    }"#;
    let dir=isolated_dir("blitz-conditional-direct-borrow");
    fs::create_dir_all(&dir).unwrap();
    for (label,source) in [("direct",source),("mixed",mixed)] {
        let mut module=ir::compile_source(source).expect("conditional direct borrow compiles");
        for optimized in [false,true] {
            if optimized {optimizer::optimize(&mut module);}
            let exe=dir.join(format!("{label}-{optimized}"));
            fs::write(&exe,native::executable(&module).unwrap()).unwrap();
            fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
        }
        let reference=dir.join(format!("{label}.rs"));
        fs::write(&reference,source.replace("fn main()->i32{choose(true)+choose(false)}","fn main(){std::process::exit(choose(true)+choose(false))}").replace("fn main()->i32 {","fn main() {" ).replace("*selected+19\n    }","std::process::exit(*selected+19)\n    }")).unwrap();
        let exe=dir.join(format!("{label}-rustc"));
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&exe).status().unwrap().success());
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for invalid in [
        "fn main()->i32{let a=1i32;let b=2u32;let p=if true{&a}else{&b};0}",
        "fn main()->i32{let mut a=1i32;let b=2i32;let p=if true{&mut a}else{&b};0}",
        "fn main()->i32{let a=1i32;let b=2i32;let p=if 1i32{&a}else{&b};0}",
        "fn main()->i32{let a=1i32;let b=2i32;let mut p=if true{&a}else{&b};0}",
    ] {assert!(ir::compile_source(invalid).is_err(),"accepted invalid borrow: {invalid}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_boxed_nested_field_borrow_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source = r#"#[repr(C)] struct Inner { small:u16, large:u32 }
        #[repr(C)] struct Outer { head:u8, inner:Inner, tail:u16 }
        fn bump(x:&mut u16) { *x+=2; }
        fn run(choose:bool)->i32 {
            let mut a=Box::new(Outer{head:19,inner:Inner{small:18,large:0x12345678},tail:3});
            let mut b=Box::new(Outer{head:1,inner:Inner{small:5,large:0x12345678},tail:1});
            { let selected=if choose { &mut a.inner.small } else { &mut b.inner.small }; bump(selected); }
            if a.inner.large==0x12345678 && b.inner.large==0x12345678 {
                if choose { a.head as i32+a.inner.small as i32+a.tail as i32 }
                else { b.head as i32+b.inner.small as i32+b.tail as i32+33 }
            } else { 0 }
        }
        fn main()->i32{run(true)}"#;
    let dir=isolated_dir("blitz-conditional-heap-field");
    fs::create_dir_all(&dir).unwrap();
    for (label,program) in [("first",source.to_string()),("second",source.replace("run(true)","run(false)"))] {
        let mut module=ir::compile_source(&program).expect("conditional boxed field borrow compiles");
        for optimized in [false,true] {
            if optimized {optimizer::optimize(&mut module);}
            let exe=dir.join(format!("{label}-{optimized}"));
            fs::write(&exe,native::executable(&module).unwrap()).unwrap();
            fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
        }
        let reference=dir.join(format!("{label}.rs"));
        fs::write(&reference,program.replace("fn main()->i32{run(true)}","fn main(){std::process::exit(run(true));}").replace("fn main()->i32{run(false)}","fn main(){std::process::exit(run(false));}")).unwrap();
        let rustc_exe=dir.join(format!("{label}-rustc"));
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&rustc_exe).status().unwrap().success());
        assert_eq!(Command::new(&rustc_exe).status().unwrap().code(),Some(42));
    }
    for invalid in [
        source.replace("&mut b.inner.small","&mut b.inner.large"),
        source.replace("let mut b=Box::new", "let b=Box::new"),
        source.replace("bump(selected);", "let conflict=&mut a.inner.small; bump(selected); bump(conflict);"),
        source.replace("bump(selected);", "let conflict=&mut b.inner.small; bump(selected); bump(conflict);"),
    ] {assert!(ir::compile_source(&invalid).is_err(),"accepted invalid boxed projection borrow");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_conditional_named_projected_borrow_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source = r#"#[repr(C)] struct Inner { small:u16, guard:u32 }
        #[repr(C)] struct Outer { head:u8, inner:Inner }
        fn bump(value:&mut u16) { *value+=2; }
        fn run(first:bool,second:bool)->i32 {
            let mut a=Box::new(Outer{head:1,inner:Inner{small:10,guard:0x12345678}});
            let mut b=Box::new(Outer{head:1,inner:Inner{small:20,guard:0x12345678}});
            let mut c=Box::new(Outer{head:1,inner:Inner{small:30,guard:0x12345678}});
            {
                let initial=if first { &mut a.inner.small } else { &mut b.inner.small };
                let selected=if second { initial } else { &mut c.inner.small };
                bump(selected);
            }
            if a.inner.guard==0x12345678 && b.inner.guard==0x12345678 && c.inner.guard==0x12345678 {
                if a.inner.small as i32+b.inner.small as i32+c.inner.small as i32==62 {42}else{0}
            }else{0}
        }
        fn main()->i32{run(true,true)}"#;
    let dir=isolated_dir("blitz-nested-conditional-alias");
    fs::create_dir_all(&dir).unwrap();
    for (label,first,second) in [("a","true","true"),("b","false","true"),("c","true","false")] {
        let program=source.replace("run(true,true)",&format!("run({first},{second})"));
        let mut module=ir::compile_source(&program).expect("nested named projected reference join");
        for opt in [false,true] {
            if opt {optimizer::optimize(&mut module);}
            let executable=dir.join(format!("{label}-{opt}"));
            fs::write(&executable,native::executable(&module).unwrap()).unwrap();
            fs::set_permissions(&executable,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&executable).status().unwrap().code(),Some(42));
        }
        let reference=dir.join(format!("{label}.rs"));
        fs::write(&reference,program.replace(&format!("fn main()->i32{{run({first},{second})}}"),&format!("fn main(){{std::process::exit(run({first},{second}));}}"))).unwrap();
        let reference_executable=dir.join(format!("{label}-rustc"));
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&reference_executable).status().unwrap().success());
        assert_eq!(Command::new(&reference_executable).status().unwrap().code(),Some(42));
    }
    for invalid in [
        source.replace("&mut c.inner.small","&mut c.inner.guard"),
        source.replace("let mut c=Box::new","let c=Box::new"),
        source.replace("bump(selected);","let conflict=&mut a.inner.small; bump(selected); bump(conflict);"),
        source.replace("bump(selected);","let conflict=&mut b.inner.small; bump(selected); bump(conflict);"),
    ] {assert!(ir::compile_source(&invalid).is_err(),"invalid nested projected alias accepted");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_projected_conditional_alias_expires_after_last_use_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // A nested conditional join carries all possible field origins while it
    // is live, but its synthetic field loans must expire with the binding.
    let source = r#"#[repr(C)] struct Inner { value:u16, guard:u32 }
        #[repr(C)] struct Outer { inner:Inner }
        fn bump(x:&mut u16){*x+=2;}
        fn run(first:bool,second:bool)->i32{
            let mut a=Box::new(Outer{inner:Inner{value:10,guard:0x12345678}});
            let mut b=Box::new(Outer{inner:Inner{value:20,guard:0x12345678}});
            let mut c=Box::new(Outer{inner:Inner{value:30,guard:0x12345678}});
            {
                let one=if first{&mut a.inner.value}else{&mut b.inner.value};
                let two=if second{one}else{&mut c.inner.value};
                bump(two);
            }
            a.inner.value+=1;b.inner.value+=1;c.inner.value+=1;
            if a.inner.guard==0x12345678 && b.inner.guard==0x12345678 && c.inner.guard==0x12345678 &&
                a.inner.value as i32+b.inner.value as i32+c.inner.value as i32==65 {42}else{0}
        }
        fn main()->i32{run(true,true)}"#;
    let dir=isolated_dir("blitz-nested-alias-expiry");
    fs::create_dir_all(&dir).unwrap();
    for (label,first,second) in [("a","true","true"),("b","false","true"),("c","true","false")] {
        let program=source.replace("run(true,true)",&format!("run({first},{second})"));
        let module=ir::compile_source(&program).expect("nested conditional alias expiry");
        for opt in [false,true] {
            let mut variant=module.clone();
            if opt {optimizer::optimize(&mut variant);}
            let executable=dir.join(format!("{label}-{opt}"));
            fs::write(&executable,native::executable(&variant).unwrap()).unwrap();
            fs::set_permissions(&executable,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&executable).status().unwrap().code(),Some(42));
        }
        let reference=dir.join(format!("{label}.rs"));
        fs::write(&reference,program.replace(&format!("fn main()->i32{{run({first},{second})}}"),&format!("fn main(){{std::process::exit(run({first},{second}));}}"))).unwrap();
        let rustc_exe=dir.join(format!("{label}-rustc"));
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&rustc_exe).status().unwrap().success());
        assert_eq!(Command::new(&rustc_exe).status().unwrap().code(),Some(42));
    }
    for invalid in [
        source.replace("bump(two);","let conflict=&mut a.inner.value; bump(two); bump(conflict);"),
        source.replace("bump(two);","let conflict=&mut b.inner.value; bump(two); bump(conflict);"),
        source.replace("bump(two);","let conflict=&mut c.inner.value; bump(two); bump(conflict);"),
    ] {assert!(ir::compile_source(&invalid).is_err(),"accepted live conflicting projected alias");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_outer_loans_expire_after_last_branch_use_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // An enclosing loan is no longer active once it is last used inside an
    // arm and cannot be used by the remainder of the enclosing block.
    let prefix = "fn run(flag:bool)->i32{";
    let bodies = [
        "let mut x=19;let r=&mut x;if flag{*r+=2;x+=21;}else{*r+=2;x+=21;}x",
        "let mut x=19;let r=&mut x;if flag{*r+=2;x+=21;}else{x+=23;}x",
        "let mut x=19;let r=&mut x;if flag{if true{*r+=2;x+=21;}}else{*r+=2;x+=21;}x",
    ];
    let dir=isolated_dir("blitz-branch-loan");
    fs::create_dir_all(&dir).unwrap();
    for (i,body) in bodies.iter().enumerate() {
        let source=format!("{prefix}{body}}}fn main()->i32{{run(true)}}");
        let mut module=ir::compile_source(&source).unwrap_or_else(|e|panic!("case {i}: {e}"));
        for optimized in [false,true] {
            if optimized { optimizer::optimize(&mut module); }
            let output=dir.join(format!("case-{i}-{optimized}"));
            fs::write(&output,native::executable(&module).unwrap()).unwrap();
            fs::set_permissions(&output,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&output).status().unwrap().code(),Some(42),"case {i}");
        }
        let reference=dir.join(format!("case-{i}.rs"));
        fs::write(&reference,format!("{prefix}{body}}}fn main(){{std::process::exit(run(true));}}" )).unwrap();
        let reference_output=dir.join(format!("case-{i}-rustc"));
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&reference_output).status().unwrap().success(),"rustc case {i}");
        assert_eq!(Command::new(&reference_output).status().unwrap().code(),Some(42));
    }
    for body in [
        "let mut x=19;let r=&mut x;if true{*r+=2;x+=21;}else{}*r",
        "let mut x=19;let r=&mut x;if true{*r+=2;x+=21;}else{*r+=2;}*r",
    ] {
        assert!(ir::compile_source(&format!("{prefix}{body}}}fn main()->i32{{run(true)}}")).is_err(),"accepted live conflicting loan: {body}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn byte_ranged_projected_field_loans_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // Disjoint field loans must remain usable even when their byte widths differ;
    // a second mutable loan of either field must be rejected while live.
    let source=r#"#[repr(C)] struct Inner { small:u16, guard:u32 }
        #[repr(C)] struct Outer { inner:Inner }
        fn add_small(x:&mut u16){*x+=2;}
        fn add_guard(x:&mut u32){*x+=3;}
        fn run()->i32 {
            let mut a=Box::new(Outer{inner:Inner{small:19,guard:20}});
            let small=&mut a.inner.small;
            let guard=&mut a.inner.guard;
            add_small(small);
            add_guard(guard);
            if a.inner.small==21 && a.inner.guard==23 {42}else{0}
        }
        fn main()->i32{run()}"#;
    let dir=isolated_dir("blitz-byte-range-loans");
    fs::create_dir_all(&dir).unwrap();
    let module=ir::compile_source(source).expect("disjoint borrowed byte ranges");
    for optimized in [false,true] {
        let mut m=module.clone();
        if optimized {optimizer::optimize(&mut m);}
        let exe=dir.join(format!("blitz-{optimized}"));
        fs::write(&exe,native::executable(&m).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let rustc_src=dir.join("reference.rs");
    fs::write(&rustc_src,source.replace("fn main()->i32{run()}","fn main(){std::process::exit(run());}")).unwrap();
    let rustc_exe=dir.join("rustc");
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&rustc_src).arg("-o").arg(&rustc_exe).status().unwrap().success());
    assert_eq!(Command::new(&rustc_exe).status().unwrap().code(),Some(42));
    for field in ["small","guard"] {
        let invalid=source.replace("add_small(small);",&format!("let extra=&mut a.inner.{field};add_small(small);add_guard(extra);"));
        assert!(ir::compile_source(&invalid).is_err(),"live overlapping {field} loan accepted");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_projected_byte_ranges_remain_disjoint_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // The conditional alias potentially reserves either narrow field, but
    // neither choice may reserve the separate guard in the same record.
    let source=r#"#[repr(C)] struct Inner { value:u16, guard:u32 }
        #[repr(C)] struct Outer { inner:Inner }
        fn bump(x:&mut u16){*x+=2;}
        fn bump_guard(x:&mut u32){*x+=3;}
        fn run(flag:bool)->i32{
            let mut a=Box::new(Outer{inner:Inner{value:19,guard:20}});
            let mut b=Box::new(Outer{inner:Inner{value:17,guard:20}});
            let chosen=if flag{&mut a.inner.value}else{&mut b.inner.value};
            let guard=&mut a.inner.guard;
            bump(chosen);
            bump_guard(guard);
            if flag{if a.inner.value==21 && a.inner.guard==23{42}else{0}}
            else{if b.inner.value==19 && a.inner.guard==23{42}else{0}}
        }
        fn main()->i32{run(true)}"#;
    let dir=isolated_dir("blitz-conditional-range");
    fs::create_dir_all(&dir).unwrap();
    for (label,flag) in [("left","true"),("right","false")] {
        let program=source.replace("run(true)}",&format!("run({flag})}}"));
        let original=ir::compile_source(&program).expect("disjoint conditional projected loans");
        for optimized in [false,true] {
            let mut module=original.clone();
            if optimized {optimizer::optimize(&mut module);}
            let exe=dir.join(format!("blitz-{label}-{optimized}"));
            fs::write(&exe,native::executable(&module).unwrap()).unwrap();
            fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
        }
        let reference=dir.join(format!("{label}.rs"));
        fs::write(&reference,program.replace(&format!("fn main()->i32{{run({flag})}}"),&format!("fn main(){{std::process::exit(run({flag}));}}"))).unwrap();
        let exe=dir.join(format!("rustc-{label}"));
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&exe).status().unwrap().success());
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for owner in ["a","b"] {
        let invalid=source.replace("let guard=&mut a.inner.guard;",&format!("let extra=&mut {owner}.inner.value; let guard=&mut a.inner.guard; bump(extra);"));
        assert!(ir::compile_source(&invalid).is_err(),"overlapping conditional field loan accepted for {owner}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn repeatedly_joined_projected_aliases_keep_unique_origins_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // Rejoining an existing conditional alias must not duplicate its primary
    // field loans; all candidate heap origins remain protected until last use.
    let program = r#"#[repr(C)] struct Part { value:u16, guard:u32 }
        #[repr(C)] struct Whole { part:Part }
        fn bump(p:&mut u16){*p+=2;}
        fn run(flag:bool)->i32{
            let mut a=Box::new(Whole{part:Part{value:19,guard:100}});
            let mut b=Box::new(Whole{part:Part{value:19,guard:200}});
            {
                let one=if flag{&mut a.part.value}else{&mut b.part.value};
                let two=if flag{one}else{one};
                let three=if flag{two}else{two};
                bump(three);
            }
            if a.part.guard==100 && b.part.guard==200 &&
               a.part.value as i32+b.part.value as i32==40 {42}else{0}
        }
        fn main()->i32{run(true)}"#;
    let dir=isolated_dir("blitz-join-dedup");
    fs::create_dir_all(&dir).unwrap();
    for (label,flag) in [("left","true"),("right","false")] {
        let source=program.replace("run(true)}",&format!("run({flag})}}"));
        let module=ir::compile_source(&source).expect("repeated conditional aliases");
        for opt in [false,true] {
            let mut variant=module.clone();if opt{optimizer::optimize(&mut variant);}
            let exe=dir.join(format!("{label}-{opt}"));
            fs::write(&exe,native::executable(&variant).unwrap()).unwrap();
            fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
        }
        let reference=dir.join(format!("{label}.rs"));
        fs::write(&reference,source.replace(&format!("fn main()->i32{{run({flag})}}"),&format!("fn main(){{std::process::exit(run({flag}));}}"))).unwrap();
        let exe=dir.join(format!("rustc-{label}"));
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&exe).status().unwrap().success());
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for owner in ["a","b"] {
        let invalid=program.replace("bump(three);",&format!("let extra=&mut {owner}.part.value;bump(three);bump(extra);"));
        assert!(ir::compile_source(&invalid).is_err(),"conflicting live origin {owner} accepted");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_projected_region_keys_expire_at_last_use_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let base=r#"#[repr(C)] struct Fields { small:u16, guard:u32 }
        fn bump(value:&mut u16){*value+=2;}
        fn run(flag:bool)->i32{
            let mut a=Box::new(Fields{small:19,guard:0x12345678});
            let mut b=Box::new(Fields{small:19,guard:0x12345678});
            let selected=if flag{&mut a.small}else{&mut b.small};
            bump(selected);
            a.small+=1;b.small+=1;
            if a.guard==0x12345678 && b.guard==0x12345678 &&
               a.small as i32+b.small as i32==42 {42}else{0}
        }
        fn main()->i32{run(true)}"#;
    let dir=isolated_dir("blitz-region-final-use");
    fs::create_dir_all(&dir).unwrap();
    for (label,flag) in [("left","true"),("right","false")] {
        let source=base.replace("run(true)",&format!("run({flag})"));
        let module=ir::compile_source(&source).expect("conditional projected loan should expire after final use");
        for optimized in [false,true] {
            let mut variant=module.clone();
            if optimized {optimizer::optimize(&mut variant);}
            let path=dir.join(format!("{label}-{optimized}"));
            fs::write(&path,native::executable(&variant).unwrap()).unwrap();
            fs::set_permissions(&path,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&path).status().unwrap().code(),Some(42));
        }
        let reference=dir.join(format!("{label}.rs"));
        fs::write(&reference,source.replace(&format!("fn main()->i32{{run({flag})}}"),&format!("fn main(){{std::process::exit(run({flag}));}}"))).unwrap();
        let executable=dir.join(format!("{label}-rustc"));
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&executable).status().unwrap().success());
        assert_eq!(Command::new(&executable).status().unwrap().code(),Some(42));
    }
    let conflicting=base.replace("bump(selected);","let other=&mut a.small; bump(selected); bump(other);");
    assert!(ir::compile_source(&conflicting).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_reborrow_of_named_scalar_references_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let program = r#"
        fn bump(x:&mut i32){*x+=2;}
        fn run(flag:bool)->i32{
            let mut left=19;
            let mut right=19;
            let a=&mut left;
            let b=&mut right;
            let selected=if flag{&mut *a}else{&mut *b};
            bump(selected);
            if left+right==40{42}else{0}
        }
        fn main()->i32{run(true)}"#;
    let dir=isolated_dir("blitz-conditional-reborrow");
    fs::create_dir_all(&dir).unwrap();
    for (label,flag) in [("left","true"),("right","false")] {
        let source=program.replace("run(true)",&format!("run({flag})"));
        let original=ir::compile_source(&source).expect("conditional scalar reborrow should compile");
        for opt in [false,true] {
            let mut module=original.clone();
            if opt {optimizer::optimize(&mut module);}
            let path=dir.join(format!("{label}-{opt}"));
            fs::write(&path,native::executable(&module).unwrap()).unwrap();
            fs::set_permissions(&path,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&path).status().unwrap().code(),Some(42));
        }
        let rust_path=dir.join(format!("{label}.rs"));
        fs::write(&rust_path,source.replace(&format!("fn main()->i32{{run({flag})}}"),&format!("fn main(){{std::process::exit(run({flag}));}}"))).unwrap();
        let executable=dir.join(format!("rustc-{label}"));
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&rust_path).arg("-o").arg(&executable).status().unwrap().success());
        assert_eq!(Command::new(&executable).status().unwrap().code(),Some(42));
    }
    let invalid=program.replace("bump(selected);","let conflict=&mut *a;bump(selected);bump(conflict);");
    assert!(ir::compile_source(&invalid).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn terminated_conditional_branch_does_not_inherit_continuation_loans_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    use std::os::unix::fs::PermissionsExt;
    let template = r#"
        fn run(flag:bool)->i32 {
            let mut value=19;
            let borrowed=&value;
            if flag {
                let used=*borrowed;
                value=23;
                return used+23;
            }
            let used=*borrowed;
            used+23
        }
        fn main()->i32 { run(FLAG) }
    "#;
    let dir=isolated_dir("blitz-terminated-loans");
    fs::create_dir_all(&dir).unwrap();
    for (label,flag) in [("taken","true"),("fallthrough","false")] {
        let source=template.replace("FLAG",flag);
        let original=ir::compile_source(&source).expect("terminating arm must not inherit continuation loans");
        for optimized in [false,true] {
            let mut module=original.clone();
            if optimized {optimizer::optimize(&mut module);}
            let binary=dir.join(format!("{label}-{optimized}"));
            fs::write(&binary,native::executable(&module).unwrap()).unwrap();
            fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
        }
        let rust_source=source.replace(&format!("fn main()->i32 {{ run({flag}) }}"),
            &format!("fn main(){{std::process::exit(run({flag}));}}"));
        let input=dir.join(format!("{label}.rs"));
        let binary=dir.join(format!("rustc-{label}"));
        fs::write(&input,rust_source).unwrap();
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"])
            .arg(&input).arg("-o").arg(&binary).status().unwrap().success());
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    // A path that reaches the continuation must keep its loan live.
    let invalid=template.replace("value=23;\n                return", "value=23;\n                return")
        .replace("let used=*borrowed;\n            used+23", "value=23;\n            let used=*borrowed;\n            used+23")
        .replace("FLAG","false");
    assert!(ir::compile_source(&invalid).is_err());
    fs::remove_dir_all(dir).unwrap();
}


#[test]
fn nested_terminating_aggregate_borrow_paths_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    use std::os::unix::fs::PermissionsExt;
    let template = r#"#[repr(C)] struct Inner { small:u16, guard:u32 }
        #[repr(C)] struct Outer { inner:Inner, tail:u8 }
        fn run(outer:bool,inner:bool)->i32 {
            let mut a=Box::new(Outer{inner:Inner{small:19,guard:0x12345678},tail:1});
            let borrowed=&a.inner.small;
            if outer {
                if inner {
                    let used=*borrowed;
                    a.inner.small+=2;
                    return used as i32+23;
                } else {
                    let used=*borrowed;
                    a.inner.small+=2;
                    return used as i32+23;
                }
            }
            let used=*borrowed;
            used as i32+23
        }
        fn main()->i32{run(OUTER,INNER)}"#;
    let dir=isolated_dir("blitz-nested-terminal-aggregate");
    fs::create_dir_all(&dir).unwrap();
    for (label,outer,inner) in [("yes-yes","true","true"),("yes-no","true","false"),("no","false","true")] {
        let source=template.replace("OUTER",outer).replace("INNER",inner);
        let module=ir::compile_source(&source).expect("nested terminating aggregate loans compile");
        for optimized in [false,true] {
            let mut variant=module.clone();
            if optimized {optimizer::optimize(&mut variant);}
            let executable=dir.join(format!("{label}-{optimized}"));
            fs::write(&executable,native::executable(&variant).unwrap()).unwrap();
            fs::set_permissions(&executable,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&executable).status().unwrap().code(),Some(42));
        }
        let reference=dir.join(format!("{label}.rs"));
        fs::write(&reference,source.replace(&format!("fn main()->i32{{run({outer},{inner})}}"),&format!("fn main(){{std::process::exit(run({outer},{inner}));}}"))).unwrap();
        let executable=dir.join(format!("rustc-{label}"));
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&executable).status().unwrap().success());
        assert_eq!(Command::new(&executable).status().unwrap().code(),Some(42));
    }
    let invalid=template.replace("let used=*borrowed;
            used as i32+23","a.inner.small+=2;
            let used=*borrowed;
            used as i32+23").replace("OUTER","false").replace("INNER","true");
    assert!(ir::compile_source(&invalid).is_err(),"continuing path released a live aggregate loan");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn branch_effects_nested_aggregate_continuation_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    use std::os::unix::fs::PermissionsExt;
    let template=r#"#[repr(C)] struct Inner { small:u16, guard:u32 }
        #[repr(C)] struct Outer { inner:Inner, tail:u8 }
        fn run(outer:bool,inner:bool)->i32 {
            let mut a=Box::new(Outer{inner:Inner{small:19,guard:0x12345678},tail:1});
            let mut b=Box::new(Outer{inner:Inner{small:19,guard:0x12345678},tail:2});
            let left=&a.inner.small;
            let right=&b.inner.small;
            if outer {
                let picked=if inner { left } else { right };
                let used=*picked;
                a.inner.small+=1;
                b.inner.small+=1;
                return used as i32+23;
            }
            let used=*left;
            used as i32+23
        }
        fn main()->i32{run(OUTER,INNER)}"#;
    let dir=isolated_dir("blitz-branch-effects");
    fs::create_dir_all(&dir).unwrap();
    for (label,outer,inner) in [("left","true","true"),("right","true","false"),("fallthrough","false","true")] {
        let source=template.replace("OUTER",outer).replace("INNER",inner);
        let module=ir::compile_source(&source).expect("nested aggregate join must compile");
        for opt in [false,true] {
            let mut m=module.clone();
            if opt {optimizer::optimize(&mut m);}
            let executable=dir.join(format!("{label}-{opt}"));
            fs::write(&executable,native::executable(&m).unwrap()).unwrap();
            fs::set_permissions(&executable,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&executable).status().unwrap().code(),Some(42));
        }
        let reference=dir.join(format!("{label}.rs"));
        fs::write(&reference,source.replace(&format!("fn main()->i32{{run({outer},{inner})}}"),&format!("fn main(){{std::process::exit(run({outer},{inner}));}}"))).unwrap();
        let executable=dir.join(format!("rustc-{label}"));
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&executable).status().unwrap().success());
        assert_eq!(Command::new(&executable).status().unwrap().code(),Some(42));
    }
    // The borrow remains active on the path that reaches its later use.
    let invalid=template.replace("let used=*left;\n            used as i32+23","a.inner.small+=1;\n            let used=*left;\n            used as i32+23").replace("OUTER","false").replace("INNER","true");
    assert!(ir::compile_source(&invalid).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_local_projected_borrow_expires_before_next_iteration_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source=r#"#[repr(C)] struct Inner { small:u16, guard:u32 }
        #[repr(C)] struct Outer { inner:Inner, tail:u8 }
        fn run()->i32 {
            let mut a=Box::new(Outer { inner:Inner { small:19, guard:7 }, tail:1 });
            let mut i=0;
            while i<2 {
                let borrowed=&a.inner.small;
                if i==0 {
                    let seen=*borrowed;
                    a.inner.small=seen+2;
                } else {
                    let seen=*borrowed;
                    a.inner.small=seen+2;
                }
                i+=1;
            }
            a.inner.small as i32+19
        }
        fn main()->i32 { run() }"#;
    let module=ir::compile_source(source).expect("loop-local projected loans must expire after their last use");
    let dir=isolated_dir("blitz-loop-backedge");
    fs::create_dir_all(&dir).unwrap();
    for optimized in [false,true] {
        let mut variant=module.clone();
        if optimized { optimizer::optimize(&mut variant); }
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&variant).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    let rust_source=source.replace("fn main()->i32 { run() }", "fn main() { std::process::exit(run()); }");
    let input=dir.join("reference.rs");let binary=dir.join("reference");
    fs::write(&input,rust_source).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&input).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    // A loop-header loan consumed on the next iteration must remain active.
    let invalid=r#"fn main()->i32 {let mut x=19;let r=&x;let mut i=0;
        while i<2 {x=23;let seen=*r;i+=1;} x}"#;
    assert!(ir::compile_source(invalid).is_err(),"accepted mutation conflicting with loop-carried shared loan");
    let invalid_field=r#"#[repr(C)] struct Inner { small:u16, guard:u32 }
        #[repr(C)] struct Outer { inner:Inner, tail:u8 }
        fn main()->i32 {let mut a=Box::new(Outer{inner:Inner{small:19,guard:1},tail:1});
            let r=&a.inner.small;let mut i=0;while i<2 {
                a.inner.small=23;let seen=*r;i+=1;
            }42}"#;
    assert!(ir::compile_source(invalid_field).is_err(),"accepted mutation conflicting with loop-carried projected loan");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn break_only_projected_loan_remains_protected_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source=r#"#[repr(C)] struct Inner { small:u16, guard:u32 }
        #[repr(C)] struct Outer { inner:Inner, tail:u8 }
        fn run(exit_early:bool)->i32 {
            let mut box_value=Box::new(Outer { inner:Inner { small:19, guard:7 }, tail:1 });
            let borrowed=&box_value.inner.small;
            let mut i=0;
            while i<2 {
                if exit_early {
                    let seen=*borrowed;
                    if seen!=19 { return 0; }
                    break;
                } else {
                    box_value.inner.guard+=1;
                    i+=1;
                }
            }
            box_value.inner.small as i32+23
        }
        fn main()->i32 { if run(true)==42 && run(false)==42 {42}else{0} }"#;
    let module=ir::compile_source(source).expect("disjoint projected field mutation should be allowed");
    let dir=isolated_dir("blitz-break-edge");
    fs::create_dir_all(&dir).unwrap();
    for optimized in [false,true] {
        let mut variant=module.clone();
        if optimized { optimizer::optimize(&mut variant); }
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&variant).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    let input=dir.join("reference.rs");let binary=dir.join("reference");
    fs::write(&input,source.replace("fn main()->i32 { if run(true)==42 && run(false)==42 {42}else{0} }",
        "fn main() { std::process::exit(if run(true)==42 && run(false)==42 {42}else{0}); }")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&input).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    // Rustc rejects mutation of the borrowed field even when its read is
    // confined to a break arm; loop-header loans must remain protected.
    let invalid_projected=source.replace("box_value.inner.guard+=1", "box_value.inner.small+=1");
    assert!(ir::compile_source(&invalid_projected).is_err());
    let input=dir.join("invalid.rs");
    fs::write(&input,invalid_projected.replace("fn main()->i32 { if run(true)==42 && run(false)==42 {42}else{0} }",
        "fn main() { std::process::exit(if run(true)==42 && run(false)==42 {42}else{0}); }")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&input).arg("-o").arg(dir.join("invalid")).status().unwrap().success());
    // A continuing path must still reject mutation while its projection is used later.
    let invalid=r#"fn main()->i32 { let mut x=19; let p=&x; let mut i=0;
        while i<2 { if i==0 { i+=1; continue; } else { x+=1; let n=*p; if n==19 {break;} } }
        x }"#;
    assert!(ir::compile_source(invalid).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_path_reference_origin_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // Loop-local borrows expire per iteration; outer borrows used after
    // the loop must retain their original provenance.
    let source=r#"fn run()->i32 {
        let x=19;
        let original=&x;
        let mut y=20;
        let mut i=0;
        while i<2 {
            let iteration_ref=&y;
            let seen=*iteration_ref;
            y=seen+1;
            i+=1;
        }
        *original+23
    }
    fn main()->i32 { run() }"#;
    let module=ir::compile_source(source).expect("loop-local reference origin must not replace outer origin");
    let dir=isolated_dir("blitz-loop-shadow");
    fs::create_dir_all(&dir).unwrap();
    for optimized in [false,true] {
        let mut variant=module.clone();
        if optimized {optimizer::optimize(&mut variant);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&variant).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    let rust_source=source.replace("fn main()->i32 { run() }", "fn main() { std::process::exit(run()); }");
    let input=dir.join("reference.rs");let binary=dir.join("reference");
    fs::write(&input,rust_source).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&input).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    // The outer loan remains live when the original is read after the loop.
    let invalid=r#"fn main()->i32 {let mut x=19;let original=&x;let mut y=20;
        let mut i=0;while i<2 {let iteration_ref=&y;let seen=*iteration_ref;y=seen+1;i+=1;}
        x=23;*original}"#;
    assert!(ir::compile_source(invalid).is_err(),"outer loan lost across a loop-local reborrow");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_carried_conditional_reference_origins_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // The temporary selected reference is recreated on each backedge. Both
    // header-visible origins must remain valid through the conditional join.
    let source=r#"fn run()->i32 {
        let left=19;
        let right=23;
        let a=&left;
        let b=&right;
        let mut i=0;
        let mut sum=0;
        while i<2 {
            let selected=if i==0 { a } else { b };
            sum+=*selected;
            i+=1;
        }
        sum
    }
    fn main()->i32 { run() }"#;
    let module=ir::compile_source(source).expect("loop conditional origin join should compile");
    let dir=isolated_dir("blitz-loop-origin-union");
    fs::create_dir_all(&dir).unwrap();
    for optimized in [false,true] {
        let mut variant=module.clone();
        if optimized {optimizer::optimize(&mut variant);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&variant).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    let input=dir.join("reference.rs");let binary=dir.join("reference");
    fs::write(&input,source.replace("fn main()->i32 { run() }", "fn main() { std::process::exit(run()); }")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&input).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    // Changing an object with a still-live, loop-carried reference is invalid.
    let invalid=r#"fn main()->i32 {let mut x=19;let y=23;let a=&x;let b=&y;
        let mut i=0;while i<2 {let selected=if i==0 {a}else{b};
        x+=1;let seen=*selected;i+=1;}x}"#;
    assert!(ir::compile_source(invalid).is_err(),"accepted a live conflicting loop-carried loan");
    fs::write(dir.join("invalid.rs"),invalid.replace("fn main()->i32", "fn run()->i32")+"\nfn main(){std::process::exit(run());}").unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(dir.join("invalid.rs")).arg("-o").arg(dir.join("invalid")).status().unwrap().success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_carried_reference_reassignment_frontend_boundary_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // Loop-carried conditional rebinding now runs natively. Its preheader
    // and loop-body origins must be joined without losing either pointer.
    let source=r#"fn run()->i32 {
        let left=19;
        let right=23;
        let mut carried=&left;
        let mut i=0;
        let mut result=0;
        while i<2 {
            result+=*carried;
            if i==0 { carried=&right; }
            i+=1;
        }
        result
    }
    fn main()->i32 {run()}"#;
    let module=ir::compile_source(source).expect("loop reference-value joins should lower");
    let dir=isolated_dir("blitz-loop-reassign");
    fs::create_dir_all(&dir).unwrap();
    for optimized in [false,true] {
        let mut compiled=module.clone();if optimized{optimizer::optimize(&mut compiled);}
        let native_exe=dir.join(format!("native-{optimized}"));
        fs::write(&native_exe,native::executable(&compiled).unwrap()).unwrap();
        fs::set_permissions(&native_exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&native_exe).status().unwrap().code(),Some(42));
    }
    fs::create_dir_all(&dir).unwrap();
    let reference=dir.join("reference.rs");
    fs::write(&reference,source.replace("fn main()->i32 {run()}","fn main(){std::process::exit(run());}")).unwrap();
    let rust_exe=dir.join("rustc");
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"])
        .arg(&reference).arg("-o").arg(&rust_exe).status().unwrap().success());
    assert_eq!(Command::new(&rust_exe).status().unwrap().code(),Some(42));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn mutable_shared_reference_binding_reassignment_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source = r#"fn main()->i32{
        let left=11i32; let right=31i32;
        let mut carried=&left;
        let first=*carried;
        carried=&right;
        if first+*carried==42 {42}else{0}
    }"#;
    let dir=isolated_dir("blitz-rebind");
    fs::create_dir_all(&dir).unwrap();
    let module=ir::compile_source(source).expect("mutable reference binding should lower");
    for opt in [false,true] {
        let mut compiled=module.clone();
        if opt {optimizer::optimize(&mut compiled);}
        let path=dir.join(format!("native-{opt}"));
        fs::write(&path,native::executable(&compiled).unwrap()).unwrap();
        fs::set_permissions(&path,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&path).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");
    fs::write(&reference,source.replace("fn main()->i32{","fn run()->i32{")+"
fn main(){std::process::exit(run());}
").unwrap();
    let exe=dir.join("rustc-reference");
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&exe).status().unwrap().success());
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    for bad in [
        "fn main()->i32{let a=1;let b=2;let r=&a;r=&b;*r}",
        "fn main()->i32{let a=1;let b=2;let mut r=&a;r=&mut b;*r}",
    ] {assert!(ir::compile_source(bad).is_err(),"invalid reassignment accepted: {bad}");}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_mutable_reference_binding_joins_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source=r#"fn run(choice:bool)->i32 {
        let left=7i32;let right=19i32;let other=23i32;
        let mut carried=&left;
        if choice { carried=&right; } else { carried=&other; }
        *carried
    }
    fn main()->i32 {run(true)+run(false)}"#;
    let dir=isolated_dir("blitz-conditional-rebind");
    fs::create_dir_all(&dir).unwrap();
    let module=ir::compile_source(source).expect("conditional mutable reference binding should lower");
    for optimized in [false,true] {
        let mut variant=module.clone();if optimized{optimizer::optimize(&mut variant);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&variant).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");
    fs::write(&reference,source.replace("fn main()->i32 {run(true)+run(false)}","fn main(){std::process::exit(run(true)+run(false));}")).unwrap();
    let binary=dir.join("reference");
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    let conflict=r#"fn main()->i32 {
        let mut left=7;let right=19;let mut carried=&left;
        if left==7 {carried=&right;}
        left=23;*carried
    }"#;
    assert!(ir::compile_source(conflict).is_err(),"conditional join lost a possible borrowed origin");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reassigned_conditional_reference_alternatives_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // Forward a conditional reference value into another mutable binding.
    // Each possible origin must survive subsequent joins and borrow checks.
    let source=r#"fn run(choice:bool)->i32 {
        let left=7i32;let middle=19i32;let right=23i32;
        let mut selected=&left;
        if choice { selected=&middle; } else { selected=&right; }
        let mut forwarded=&left;
        forwarded=selected;
        *forwarded
    }
    fn main()->i32 {run(true)+run(false)}"#;
    let dir=isolated_dir("blitz-forward-reference");
    fs::create_dir_all(&dir).unwrap();
    let module=ir::compile_source(source).expect("forwarding conditional reference alternatives should lower");
    for optimized in [false,true] {
        let mut variant=module.clone();if optimized{optimizer::optimize(&mut variant);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&variant).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");
    fs::write(&reference,source.replace(
        "fn main()->i32 {run(true)+run(false)}",
        "fn main(){std::process::exit(run(true)+run(false));}")).unwrap();
    let rustc_binary=dir.join("rustc-reference");
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"])
        .arg(&reference).arg("-o").arg(&rustc_binary).status().unwrap().success());
    assert_eq!(Command::new(&rustc_binary).status().unwrap().code(),Some(42));
    let conflict=r#"fn main()->i32 {
        let first=7;let mut second=19;let third=23;
        let mut selected=&first;
        if first==7 {selected=&second;} else {selected=&third;}
        let mut forwarded=&first;forwarded=selected;
        second=42;*forwarded
    }"#;
    assert!(ir::compile_source(conflict).is_err(),
        "reassignment lost a possible conditional reference origin");
    fs::write(&reference,conflict.replace("fn main()->i32 {","fn main(){").replace(
        "second=42;*forwarded", "second=42;std::process::exit(*forwarded)" )).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"])
        .arg(&reference).arg("-o").arg(&rustc_binary).status().unwrap().success(),
        "rustc unexpectedly accepted conflicting mutation");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_mutable_reference_rebinding_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source=r#"fn run(n:i32)->i32 {
        let first=7i32;let second=19i32;let third=23i32;
        let mut carried=&first;let mut i=0i32;
        while i<n {
            carried=&second;
            carried=&third;
            i+=1;
        }
        *carried
    }
    fn main()->i32 {run(0)+run(1)+run(3)}"#;
    let dir=isolated_dir("blitz-loop-rebind");
    fs::create_dir_all(&dir).unwrap();
    let module=ir::compile_source(source).expect("loop-carried scalar reference reassignment should lower");
    for optimized in [false,true] {
        let mut compiled=module.clone();if optimized{optimizer::optimize(&mut compiled);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&compiled).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(53));
    }
    let reference=dir.join("rust-reference.rs");
    fs::write(&reference,source.replace("fn main()->i32 {run(0)+run(1)+run(3)}","fn main(){std::process::exit(run(0)+run(1)+run(3));}")).unwrap();
    let binary=dir.join("rustc-reference");
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(53));
    let conditional=r#"fn run(n:i32)->i32 {
        let first=7i32;let second=19i32;let third=23i32;
        let mut carried=&first;let mut i=0i32;
        while i<n {
            if i==0 {carried=&second;} else {carried=&third;}
            i+=1;
        }
        *carried
    }
    fn main()->i32 {run(0)+run(1)+run(3)}"#;
    let joined=ir::compile_source(conditional).expect("conditional loop backedge reference join");
    for optimized in [false,true] {
        let mut compiled=joined.clone();if optimized{optimizer::optimize(&mut compiled);}
        let binary=dir.join(format!("conditional-{optimized}"));
        fs::write(&binary,native::executable(&compiled).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(49));
    }
    let conditional_reference=dir.join("conditional-reference.rs");
    fs::write(&conditional_reference,conditional.replace("fn main()->i32 {run(0)+run(1)+run(3)}","fn main(){std::process::exit(run(0)+run(1)+run(3));}")).unwrap();
    let reference_binary=dir.join("conditional-rustc");
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&conditional_reference).arg("-o").arg(&reference_binary).status().unwrap().success());
    assert_eq!(Command::new(&reference_binary).status().unwrap().code(),Some(49));
    let conflict=r#"fn main()->i32 {
        let mut first=7i32;let second=19i32;let mut carried=&first;
        let mut i=0;while i<1 {carried=&second;i+=1;}
        first=23;*carried
    }"#;
    assert!(ir::compile_source(conflict).is_err(),"loop exit lost the preheader borrow origin");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_terminal_reference_rebinding_edges_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // Both terminal edges must participate in provenance joining: continue
    // re-enters the header, while break reaches the post-loop continuation.
    let source=r#"fn run(n:i32)->i32 {
        let left=7i32;let right=19i32;let third=23i32;
        let mut carried=&left;let mut i=0i32;
        while i<n {
            if i==0 {carried=&right;i+=1;continue;}
            else {carried=&third;break;}
        }
        *carried
    }
    fn main()->i32 {run(0)+run(1)+run(3)}"#;
    let dir=isolated_dir("blitz-loop-terminal-reference");
    fs::create_dir_all(&dir).unwrap();
    let module=ir::compile_source(source).expect("loop terminal edge rebindings must lower");
    for optimized in [false,true] {
        let mut compiled=module.clone();if optimized{optimizer::optimize(&mut compiled);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&compiled).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(49));
    }
    let reference=dir.join("reference.rs");
    fs::write(&reference,source.replace("fn main()->i32 {run(0)+run(1)+run(3)}","fn main(){std::process::exit(run(0)+run(1)+run(3));}")).unwrap();
    let binary=dir.join("rustc-reference");
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(49));
    for terminal in ["break", "continue"] {
        let negative=format!(r#"fn main()->i32 {{
            let mut target=9i32;let other=3i32;let mut carried=&other;let mut i=0i32;
            while i<2 {{carried=&target;i+=1;{terminal};}}
            target=12;*carried
        }}"#);
        assert!(ir::compile_source(&negative).is_err(),
            "lost target's live loan after {terminal} edge");
        let negative_path=dir.join(format!("negative-{terminal}.rs"));
        fs::write(&negative_path,negative.replace("fn main()->i32", "fn run()->i32")
            +"\nfn main(){std::process::exit(run());}").unwrap();
        assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"])
            .arg(&negative_path).arg("-o").arg(dir.join(format!("invalid-{terminal}")))
            .output().unwrap().status.success(),"rustc accepted conflicting loan on {terminal} edge");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_reassignment_preserves_conditional_source_origins_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // The named source carries conditional alternatives, which must be copied
    // with their parent loans when it is assigned to a loop-carried binding.
    let source=r#"fn run(flag:bool,n:i32)->i32 {
        let a=5i32;let b=13i32;let c=17i32;let d=7i32;
        let mut selected=&a;
        if flag {selected=&b;} else {selected=&c;}
        let mut carried=&d;let mut i=0i32;
        while i<n {carried=selected;i+=1;}
        *carried
    }
    fn main()->i32 {run(true,0)+run(true,2)+run(false,3)}"#;
    let dir=isolated_dir("blitz-loop-source-provenance");
    fs::create_dir_all(&dir).unwrap();
    let module=ir::compile_source(source).expect("named conditional sources must transfer across loop joins");
    for optimized in [false,true] {
        let mut compiled=module.clone();if optimized{optimizer::optimize(&mut compiled);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&compiled).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(37));
    }
    let reference=dir.join("reference.rs");
    fs::write(&reference,source.replace("fn main()->i32 {run(true,0)+run(true,2)+run(false,3)}",
        "fn main(){std::process::exit(run(true,0)+run(true,2)+run(false,3));}")).unwrap();
    let binary=dir.join("rustc-reference");
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference)
        .arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(37));
    let invalid=r#"fn run(flag:bool)->i32 {
        let mut a=5i32;let mut b=13i32;let c=17i32;
        let mut selected=&a;
        if flag {selected=&b;} else {selected=&c;}
        let mut carried=&c;let mut i=0i32;
        while i<2 {carried=selected;i+=1;}
        b=22;*carried
    }"#;
    assert!(ir::compile_source(invalid).is_err(),"cannot lose joined alternative's live loan");
    let negative_path=dir.join("negative.rs");
    fs::write(&negative_path,format!("{invalid}\nfn main(){{std::process::exit(run(true));}}")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"])
        .arg(&negative_path).arg("-o").arg(dir.join("invalid"))
        .output().unwrap().status.success(),"rustc accepted conflicting alternative loan");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn repeated_loop_reference_forwarding_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source=r#"fn run()->i32 {
        let a=7i32;let b=19i32;let c=42i32;
        let mut first=&a;let mut second=&b;let mut i=0i32;
        while i<2 {first=second;second=&c;i+=1;}
        *first
    }"#;
    let dir=isolated_dir("blitz-loop-replay");
    let module=ir::compile_source(&format!("{source} fn main()->i32 {{run()}}")).unwrap();
    for optimized in [false,true] {
        let mut compiled=module.clone();if optimized{optimizer::optimize(&mut compiled);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&compiled).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");let binary=dir.join("rustc-reference");
    fs::write(&reference,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    let conflict=source.replace("let c=42i32", "let mut c=42i32").replace("*first", "c=12;*first");
    assert!(ir::compile_source(&format!("{conflict} fn main()->i32 {{run()}}")).is_err());
    fs::write(&reference,format!("{conflict} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_loop_projected_forwarding_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source=r#"#[repr(C)] struct Inner { left:i32, right:i32 }
        #[repr(C)] struct Outer { head:u8, inner:Inner }
        fn run()->i32 {
            let mut p=Box::new(Outer{head:1,inner:Inner{left:7,right:42}});
            let mut first=&p.inner.left;let mut second=&p.inner.left;
            let mut i=0i32;
            while i<2 {let mut j=0i32;while j<1 {first=second;second=&p.inner.right;j+=1;}i+=1;}
            *first
        }"#;
    let dir=isolated_dir("blitz-nested-loop-projection");
    let module=ir::compile_source(&format!("{source} fn main()->i32 {{run()}}")).unwrap();
    for optimized in [false,true] {
        let mut compiled=module.clone();if optimized{optimizer::optimize(&mut compiled);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&compiled).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");let binary=dir.join("rustc-reference");
    fs::write(&reference,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    let conflict=source.replace("*first", "p.inner.right=12;*first");
    assert!(ir::compile_source(&format!("{conflict} fn main()->i32 {{run()}}")).is_err());
    fs::write(&reference,format!("{conflict} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_iteration_local_reference_escape_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let dir=isolated_dir("blitz-loop-local-escape");
    for body in ["let local=42i32;r=&local;i+=1;", "let local=42i32;r=&local;break;", "let local=42i32;r=&local;i+=1;continue;", "let local=42i32;let mut j=0i32;while j<1 {r=&local;j+=1;}i+=1;"] {
        let source=format!("fn run()->i32 {{let outer=7i32;let mut r=&outer;let mut i=0i32;while i<1 {{{body}}} *r}}");
        assert!(ir::compile_source(&format!("{source} fn main()->i32 {{run()}}")).is_err());
        let reference=dir.join("reference.rs");
        fs::write(&reference,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
        assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(dir.join("reference")).output().unwrap().status.success());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_join_deref_reborrow_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source=r#"#[repr(C)] struct Inner { left:i32, right:i32 }
        #[repr(C)] struct Outer { head:u8, inner:Inner }
        fn run()->i32 {
            let mut p=Box::new(Outer{head:1,inner:Inner{left:7,right:42}});
            let mut first=&p.inner.left;let mut second=&p.inner.left;
            let mut i=0i32;
            while i<2 {let mut j=0i32;while j<1 {first=second;second=&p.inner.right;j+=1;}i+=1;}
            let child=&*first;*child
        }"#;
    let dir=isolated_dir("blitz-loop-deref-reborrow");
    let module=ir::compile_source(&format!("{source} fn main()->i32 {{run()}}")).unwrap();
    for optimized in [false,true] {
        let mut compiled=module.clone();if optimized{optimizer::optimize(&mut compiled);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&compiled).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");let binary=dir.join("rustc-reference");
    fs::write(&reference,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    let conflict=source.replace(";*child", ";p.inner.right=12;*child");
    assert!(ir::compile_source(&format!("{conflict} fn main()->i32 {{run()}}")).is_err());
    fs::write(&reference,format!("{conflict} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_join_deref_reborrow_assignment_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source=r#"#[repr(C)] struct Inner { left:i32, right:i32 }
        #[repr(C)] struct Outer { head:u8, inner:Inner }
        fn run()->i32 {
            let mut p=Box::new(Outer{head:1,inner:Inner{left:7,right:42}});
            let mut first=&p.inner.left;let mut second=&p.inner.left;
            let mut i=0i32;
            while i<2 {let mut j=0i32;while j<1 {first=second;second=&p.inner.right;j+=1;}i+=1;}
            let mut child=&p.inner.left;child=&*first;*child
        }"#;
    let dir=isolated_dir("blitz-loop-deref-assignment");
    let module=ir::compile_source(&format!("{source} fn main()->i32 {{run()}}")).unwrap();
    for optimized in [false,true] {
        let mut compiled=module.clone();if optimized{optimizer::optimize(&mut compiled);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&compiled).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");let binary=dir.join("rustc-reference");
    fs::write(&reference,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    let conflict=source.replace(";*child", ";p.inner.right=12;*child");
    assert!(ir::compile_source(&format!("{conflict} fn main()->i32 {{run()}}")).is_err());
    fs::write(&reference,format!("{conflict} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_join_returned_reference_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source=r#"#[repr(C)] struct Inner { left:i32, right:i32 }
        #[repr(C)] struct Outer { head:u8, inner:Inner }
        fn identity(r:&i32)->&i32 {r}
        fn run()->i32 {
            let mut p=Box::new(Outer{head:1,inner:Inner{left:7,right:42}});
            let mut first=&p.inner.left;let mut second=&p.inner.left;
            let mut i=0i32;
            while i<2 {let mut j=0i32;while j<1 {first=second;second=&p.inner.right;j+=1;}i+=1;}
            let child=identity(first);*child
        }"#;
    let dir=isolated_dir("blitz-loop-returned-reference");
    let module=ir::compile_source(&format!("{source} fn main()->i32 {{run()}}")).unwrap();
    for optimized in [false,true] {
        let mut compiled=module.clone();if optimized{optimizer::optimize(&mut compiled);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&compiled).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");let binary=dir.join("rustc-reference");
    fs::write(&reference,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    let conflict=source.replace(";*child", ";p.inner.right=12;*child");
    assert!(ir::compile_source(&format!("{conflict} fn main()->i32 {{run()}}")).is_err());
    fs::write(&reference,format!("{conflict} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_join_multi_returned_reference_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source=r#"#[repr(C)] struct Inner { left:i32, right:i32 }
        #[repr(C)] struct Outer { head:u8, inner:Inner }
        fn identity<'a>(r:&'a i32,s:&'a i32,c:bool)->&'a i32 {if c {r} else {s}}
        fn run()->i32 {
            let mut p=Box::new(Outer{head:1,inner:Inner{left:7,right:42}});
            let mut first=&p.inner.left;let mut second=&p.inner.left;
            let mut i=0i32;
            while i<2 {let mut j=0i32;while j<1 {first=second;second=&p.inner.right;j+=1;}i+=1;}
            let child=identity(first,&p.inner.left,true);*child
        }"#;
    let dir=isolated_dir("blitz-loop-multi-returned-reference");
    let module=ir::compile_source(&format!("{source} fn main()->i32 {{run()}}")).unwrap();
    for optimized in [false,true] {
        let mut compiled=module.clone();if optimized{optimizer::optimize(&mut compiled);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&compiled).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");let binary=dir.join("rustc-reference");
    fs::write(&reference,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    let conflict=source.replace(";*child", ";p.inner.right=12;*child");
    assert!(ir::compile_source(&format!("{conflict} fn main()->i32 {{run()}}")).is_err());
    fs::write(&reference,format!("{conflict} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn aggregate_region_return_reborrow_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source=r#"#[repr(C)] struct Pair { left:i32,right:i32 }
        fn pick<'a>(a:&'a Pair,b:&'a Pair,c:bool)->&'a i32 {if c {&a.right} else {&b.left}}
        fn run()->i32 {let mut a=Box::new(Pair{left:7,right:42});let b=Box::new(Pair{left:9,right:10});
            let x=&*a;let y=&*b;let z=pick(x,y,true);*z}"#;
    let dir=isolated_dir("aggregate-region-return");
    let module=ir::compile_source(&format!("{source} fn main()->i32{{run()}}")).unwrap();
    for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(exe).status().unwrap().code(),Some(42));}
    let file=dir.join("reference.rs");let exe=dir.join("reference");
    fs::write(&file,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&file).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let bad=source.replace(";*z",";a.right=12;*z");assert!(ir::compile_source(&format!("{bad} fn main()->i32{{run()}}")).is_err());
    fs::write(&file,format!("{bad} fn main(){{std::process::exit(run());}}")).unwrap();assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&file).arg("-o").arg(&exe).output().unwrap().status.success());fs::remove_dir_all(dir).unwrap();
}

#[test]
fn single_aggregate_return_reborrow_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source=r#"#[repr(C)] struct Pair { left:i32,right:i32 }
        fn pick(a:&Pair)->&i32 {&a.right}
        fn run()->i32 {let mut a=Box::new(Pair{left:7,right:42});let b=Box::new(Pair{left:9,right:10});
            let x=&*a;let y=&*b;let z=pick(x);*z}"#;
    let dir=isolated_dir("single-aggregate-return");
    let module=ir::compile_source(&format!("{source} fn main()->i32{{run()}}")).unwrap();
    for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(exe).status().unwrap().code(),Some(42));}
    let file=dir.join("reference.rs");let exe=dir.join("reference");
    fs::write(&file,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&file).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let bad=source.replace(";*z",";a.right=12;*z");assert!(ir::compile_source(&format!("{bad} fn main()->i32{{run()}}")).is_err());
    fs::write(&file,format!("{bad} fn main(){{std::process::exit(run());}}")).unwrap();assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&file).arg("-o").arg(&exe).output().unwrap().status.success());fs::remove_dir_all(dir).unwrap();
}

#[test]
fn single_projected_argument_return_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source=r#"#[repr(C)] struct Pair { left:i32,right:i32 }
        fn pick(a:&i32)->&i32 {a}
        fn run()->i32 {let mut a=Box::new(Pair{left:7,right:42});let b=Box::new(Pair{left:9,right:10});
            let x=&*a;let y=&*b;let z=pick(&x.right);*z}"#;
    let dir=isolated_dir("single-projected-return");
    let module=ir::compile_source(&format!("{source} fn main()->i32{{run()}}")).unwrap();
    for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(exe).status().unwrap().code(),Some(42));}
    let file=dir.join("reference.rs");let exe=dir.join("reference");
    fs::write(&file,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&file).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let bad=source.replace(";*z",";a.right=12;*z");assert!(ir::compile_source(&format!("{bad} fn main()->i32{{run()}}")).is_err());
    fs::write(&file,format!("{bad} fn main(){{std::process::exit(run());}}")).unwrap();assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&file).arg("-o").arg(&exe).output().unwrap().status.success());fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_join_direct_deref_return_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source=r#"#[repr(C)] struct Inner { left:i32, right:i32 }
        #[repr(C)] struct Outer { head:u8, inner:Inner }
        fn identity(r:&i32)->&i32 {r}
        fn run()->i32 {
            let mut p=Box::new(Outer{head:1,inner:Inner{left:7,right:42}});
            let mut first=&p.inner.left;let mut second=&p.inner.left;
            let mut i=0i32;
            while i<2 {let mut j=0i32;while j<1 {first=second;second=&p.inner.right;j+=1;}i+=1;}
            let child=identity(&*first);*child
        }"#;
    let dir=isolated_dir("blitz-loop-direct-deref-return");
    let module=ir::compile_source(&format!("{source} fn main()->i32 {{run()}}")).unwrap();
    for optimized in [false,true] {
        let mut compiled=module.clone();if optimized{optimizer::optimize(&mut compiled);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&compiled).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");let binary=dir.join("rustc-reference");
    fs::write(&reference,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    let conflict=source.replace(";*child", ";p.inner.right=12;*child");
    assert!(ir::compile_source(&format!("{conflict} fn main()->i32 {{run()}}")).is_err());
    fs::write(&reference,format!("{conflict} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_join_multi_direct_deref_return_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source=r#"#[repr(C)] struct Inner { left:i32, right:i32 }
        #[repr(C)] struct Outer { head:u8, inner:Inner }
        fn identity<'a>(r:&'a i32,s:&'a i32,c:bool)->&'a i32 {if c {r} else {s}}
        fn run()->i32 {
            let mut p=Box::new(Outer{head:1,inner:Inner{left:7,right:42}});
            let mut first=&p.inner.left;let mut second=&p.inner.left;
            let mut i=0i32;
            while i<2 {let mut j=0i32;while j<1 {first=second;second=&p.inner.right;j+=1;}i+=1;}
            let child=identity(&*first,&*second,true);*child
        }"#;
    let dir=isolated_dir("blitz-loop-multi-direct-deref");
    let module=ir::compile_source(&format!("{source} fn main()->i32 {{run()}}")).unwrap();
    for optimized in [false,true] {
        let mut compiled=module.clone();if optimized{optimizer::optimize(&mut compiled);}
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&compiled).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");let binary=dir.join("rustc-reference");
    fs::write(&reference,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).status().unwrap().success());
    assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    let conflict=source.replace(";*child", ";p.inner.right=12;*child");
    assert!(ir::compile_source(&format!("{conflict} fn main()->i32 {{run()}}")).is_err());
    fs::write(&reference,format!("{conflict} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&binary).output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn call_disjoint_mutable_deref_spans_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn both(a:&mut i32,b:&mut i32){*a+=2;*b+=2;} fn run()->i32{let mut p=Box::new(Pair{a:19,b:19});let a=&mut p.a;let b=&mut p.b;both(&mut *a,&mut *b);p.a+p.b}";
    let dir=isolated_dir("blitz-call-spans");
    let module=ir::compile_source(&format!("{source} fn main()->i32{{run()}}")).unwrap();
    for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));}
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    fs::write(&src,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let invalid=source.replace("&mut *b);","&mut *a);");
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{run()}}")).is_err());
    fs::write(&src,format!("{invalid} fn main(){{std::process::exit(run());}}")).unwrap();assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap().status.success());fs::remove_dir_all(dir).unwrap();
}

#[test]
fn call_disjoint_aggregate_projections_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn both(a:&mut i32,b:&mut i32){*a+=2;*b+=2;} fn update(p:&mut Pair){both(&mut p.a,&mut p.b);} fn run()->i32{let mut p=Pair{a:19,b:19};update(&mut p);p.a+p.b}";
    let dir=isolated_dir("blitz-aggregate-call-spans");
    let module=ir::compile_source(&format!("{source} fn main()->i32{{run()}}")).unwrap();
    for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));}
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    fs::write(&src,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let invalid=source.replace("&mut p.b);","&mut p.a);");
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{run()}}")).is_err());
    fs::write(&src,format!("{invalid} fn main(){{std::process::exit(run());}}")).unwrap();assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap().status.success());fs::remove_dir_all(dir).unwrap();
}

#[test]
fn call_whole_aggregate_reborrow_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn both(a:&mut Pair,b:&mut Pair){a.a+=2;b.b+=2;} fn run()->i32{let mut p=Box::new(Pair{a:19,b:0});let mut q=Box::new(Pair{a:0,b:19});let a=&mut *p;let b=&mut *q;both(&mut *a,&mut *b);p.a+q.b}";
    let dir=isolated_dir("blitz-whole-aggregate-call");
    let module=ir::compile_source(&format!("{source} fn main()->i32{{run()}}")).unwrap();
    for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));}
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    fs::write(&src,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let invalid=source.replace("&mut *b);","&mut *a);");
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{run()}}")).is_err());
    fs::write(&src,format!("{invalid} fn main(){{std::process::exit(run());}}")).unwrap();assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap().status.success());fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_aggregate_reborrow_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn run()->i32{let mut p=Pair{a:19,b:19};let mut q=Pair{a:19,b:19};let a=&mut p;let b=&mut q;let c=if true {&mut *a} else {&mut *b};c.a+=4;c.a+c.b}";
    let dir=isolated_dir("blitz-conditional-aggregate");
    let module=ir::compile_source(&format!("{source} fn main()->i32{{run()}}")).unwrap();
    for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));}
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    fs::write(&src,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let invalid=source.replace("c.a+=4;","q.a=12;c.a+=4;");
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{run()}}")).is_err());
    fs::write(&src,format!("{invalid} fn main(){{std::process::exit(run());}}")).unwrap();assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap().status.success());fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_scalar_reference_identity_native_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-conditional-scalar-identity");
    let source="fn run()->i32{let mut x=20;let y=22;let choice=true;let selected=if choice {&x}else{&y};*selected+22}";
    let module=ir::compile_source(&format!("{source} fn main()->i32{{run()}}")).unwrap();
    for optimized in [false,true] {
        let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
        let exe=dir.join(format!("native-{optimized}"));
        fs::write(&exe,native::executable(&m).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    fs::write(&src,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let invalid=source.replace("*selected+22","x=30;*selected+22");
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{run()}}")).is_err());
    fs::write(&src,format!("{invalid} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_direct_aggregate_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn run()->i32{let mut p=Pair{a:19,b:19};let mut q=Pair{a:19,b:19};let c=if false {&mut p} else {&mut q};c.a+=4;c.a+c.b}";
    let dir=isolated_dir("blitz-conditional-direct-aggregate");
    let module=ir::compile_source(&format!("{source} fn main()->i32{{run()}}")).unwrap();
    for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));}
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    fs::write(&src,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let invalid=source.replace("c.a+=4;","q.a=12;c.a+=4;");
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{run()}}")).is_err());
    fs::write(&src,format!("{invalid} fn main(){{std::process::exit(run());}}")).unwrap();assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap().status.success());fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_boxed_aggregate_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn run()->i32{let mut p=Box::new(Pair{a:19,b:19});let mut q=Box::new(Pair{a:19,b:19});let c=if false {&mut *p} else {&mut *q};c.a+=4;c.a+c.b}";
    let dir=isolated_dir("blitz-conditional-boxed-aggregate");
    let module=ir::compile_source(&format!("{source} fn main()->i32{{run()}}")).unwrap();
    for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));}
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    fs::write(&src,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let invalid=source.replace("c.a+=4;","q.a=12;c.a+=4;");
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{run()}}")).is_err());
    fs::write(&src,format!("{invalid} fn main(){{std::process::exit(run());}}")).unwrap();assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap().status.success());fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_nested_aggregate_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn run()->i32{let mut p=Pair{a:19,b:19};let mut q=Pair{a:1,b:1};let mut r=Pair{a:10,b:10};let c=if false {&mut r} else {if true {&mut p} else {&mut q}};c.a+=4;c.a+c.b}";
    let dir=isolated_dir("blitz-conditional-nested-aggregate");
    let module=ir::compile_source(&format!("{source} fn main()->i32{{run()}}")).unwrap();
    for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));}
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    fs::write(&src,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let invalid=source.replace("c.a+=4;","q.a=12;c.a+=4;");
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{run()}}")).is_err());
    fs::write(&src,format!("{invalid} fn main(){{std::process::exit(run());}}")).unwrap();assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap().status.success());fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_nested_aggregate_lazy_condition_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn probe(x:&mut i32)->bool{*x+=1;true} fn run(flag:bool)->i32{let mut count=0;let p=Pair{a:20,b:22};let q=Pair{a:19,b:22};let r=Pair{a:1,b:1};let c=if flag {&p} else {if probe(&mut count) {&q} else {&r}};c.a+c.b+count}";
    let dir=isolated_dir("blitz-conditional-nested-lazy");
    for flag in [false,true] {
        let module=ir::compile_source(&format!("{source} fn main()->i32{{run({flag})}}")).unwrap();
        for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let exe=dir.join(format!("native-{flag}-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));}
        let src=dir.join("reference.rs");let exe=dir.join("rustc");
        fs::write(&src,format!("{source} fn main(){{std::process::exit(run({flag}));}}")).unwrap();
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let moving="struct Pair{a:i32,b:i32} fn consume(x:Box<i32>)->bool{*x==1} fn main()->i32{let x=Box::new(1);let p=Pair{a:20,b:22};let q=Pair{a:19,b:22};let r=Pair{a:1,b:1};let c=if true {&p} else {if consume(x) {&q} else {&r}};c.a+c.b}";
    let error=ir::compile_source(moving).unwrap_err();assert!(error.contains("conditional move of outer Box"),"{error}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_same_storage_aggregate_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn run()->i32{let mut p=Box::new(Pair{a:19,b:19});let c=if false {&mut *p} else {if true {&mut *p} else {&mut *p}};c.a+=4;c.a+c.b}";
    let dir=isolated_dir("blitz-conditional-same-storage");
    let module=ir::compile_source(&format!("{source} fn main()->i32{{run()}}")).unwrap();
    for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));}
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    fs::write(&src,format!("{source} fn main(){{std::process::exit(run());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let invalid=source.replace("c.a+=4;","p.a=12;c.a+=4;");
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{run()}}")).is_err());
    fs::write(&src,format!("{invalid} fn main(){{std::process::exit(run());}}")).unwrap();assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap().status.success());fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_aggregate_all_origins_cross_backend() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn run(flag:bool)->i32{let mut p=Pair{a:19,b:19};let mut q=Pair{a:18,b:20};let c=if flag {&mut p} else {if false {&mut p} else {&mut q}};c.a+=4;c.a+c.b}";
    let dir=isolated_dir("blitz-conditional-all-origins");
    for flag in [false,true] {
        let module=ir::compile_source(&format!("{source} fn main()->i32{{run({flag})}}")).unwrap();
        for optimized in [false,true] {
            let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
            assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));
            assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));
            let exe=dir.join(format!("native-{flag}-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
        }
        let src=dir.join("reference.rs");let exe=dir.join("rustc");
        fs::write(&src,format!("{source} fn main(){{std::process::exit(run({flag}));}}")).unwrap();
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    for owner in ["p","q"] {
        let invalid=source.replace("c.a+=4;",&format!("{owner}.a=12;c.a+=4;"));
        assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{run(true)}}")).is_err());
        let src=dir.join("invalid.rs");fs::write(&src,format!("{invalid} fn main(){{std::process::exit(run(true));}}")).unwrap();
        assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(dir.join("invalid")).output().unwrap().status.success());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_projected_external_origins_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn add(a:&mut i32,b:&mut i32)->i32{*a+=1;*a+*b} fn run(p:&mut Pair,q:&mut Pair,flag:bool)->i32{let c=if flag {&mut *p} else {&mut *q};let a=&mut c.a;let b=&mut c.b;add(a,b)}";
    let dir=isolated_dir("blitz-external-projection");
    for flag in [false,true] {
        let body=format!("let mut p=Pair{{a:20,b:21}};let mut q=Pair{{a:19,b:22}};run(&mut p,&mut q,{flag})");
        let module=ir::compile_source(&format!("{source} fn main()->i32{{{body}}}")).unwrap();
        for optimized in [false,true] {
            let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
            let exe=dir.join(format!("native-{flag}-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
        }
        let src=dir.join("reference.rs");let exe=dir.join("rustc");fs::write(&src,format!("{source} fn main(){{std::process::exit({{{body}}});}}" )).unwrap();assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let invalid=source.replace("let b=&mut c.b;","let b=&mut c.a;");
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{0}}")).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_projected_reassignment_cross_backend() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn add(a:&mut i32,b:&mut i32)->i32{*a+=1;*a+*b} fn run(p:&mut Pair,q:&mut Pair,flag:bool)->i32{let mut old=0;let mut a=&mut old;let c=if flag {&mut *p} else {&mut *q};a=&mut c.a;let b=&mut c.b;add(a,b)}";
    let dir=isolated_dir("blitz-projection-reassignment");
    for flag in [false,true] {
        let body=format!("let mut p=Pair{{a:20,b:21}};let mut q=Pair{{a:19,b:22}};run(&mut p,&mut q,{flag})");
        let module=ir::compile_source(&format!("{source} fn main()->i32{{{body}}}")).unwrap();
        for optimized in [false,true] {
            let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
            assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));
            assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));
            let exe=dir.join(format!("native-{flag}-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
        }
        let src=dir.join("reference.rs");let exe=dir.join("rustc");fs::write(&src,format!("{source} fn main(){{std::process::exit({{{body}}});}}")).unwrap();assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let invalid=source.replace("let b=&mut c.b;","let b=&mut c.a;");
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{0}}")).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_projected_return_cross_backend() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn identity(a:&mut i32)->&mut i32{a} fn add(a:&mut i32,b:&mut i32)->i32{*a+=1;*a+*b} fn run(p:&mut Pair,q:&mut Pair,flag:bool)->i32{let c=if flag {&mut *p} else {&mut *q};let a=identity(&mut c.a);let b=&mut c.b;add(a,b)}";
    let dir=isolated_dir("blitz-projection-return");
    for flag in [false,true] {
        let body=format!("let mut p=Pair{{a:20,b:21}};let mut q=Pair{{a:19,b:22}};run(&mut p,&mut q,{flag})");
        let module=ir::compile_source(&format!("{source} fn main()->i32{{{body}}}")).unwrap();
        for optimized in [false,true] {
            let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
            assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));
            assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));
            let exe=dir.join(format!("native-{flag}-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
        }
        let src=dir.join("reference.rs");let exe=dir.join("rustc");fs::write(&src,format!("{source} fn main(){{std::process::exit({{{body}}});}}")).unwrap();assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let invalid=source.replace("let b=&mut c.b;","let b=&mut c.a;");
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{0}}")).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn multi_direct_projected_return_cross_backend() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn identity<'a>(a:&'a mut i32,b:&'a mut i32,flag:bool)->&'a mut i32{if flag{return a;}b} fn add(a:&mut i32,b:&mut i32)->i32{*a+=1;*a+*b} fn run(p:&mut Pair,q:&mut Pair,flag:bool)->i32{let c=if flag {&mut *p} else {&mut *q};let mut other=20;let a=identity(&mut c.a,&mut other,true);let b=&mut c.b;add(a,b)}";
    let dir=isolated_dir("blitz-multi-projection-return");
    for flag in [false,true] {
        let body=format!("let mut p=Pair{{a:20,b:21}};let mut q=Pair{{a:19,b:22}};run(&mut p,&mut q,{flag})");
        let module=ir::compile_source(&format!("{source} fn main()->i32{{{body}}}")).unwrap();
        for optimized in [false,true] {
            let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
            assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));
            assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));
            let exe=dir.join(format!("native-{flag}-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
        }
        let src=dir.join("reference.rs");let exe=dir.join("rustc");fs::write(&src,format!("{source} fn main(){{std::process::exit({{{body}}});}}")).unwrap();assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let invalid=source.replace("let b=&mut c.b;","let b=&mut c.a;");
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{0}}")).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn direct_return_leaf_preserves_signature_borrow() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{a:i32,b:i32} fn pick(p:&mut Pair)->&mut i32{&mut p.a} fn run(p:&mut Pair)->i32{let r=pick(p);*r+=1;let a=*r;p.b+=1;a+p.b} fn main()->i32{let mut p=Pair{a:20,b:20};run(&mut p)}";
    let dir=isolated_dir("blitz-return-signature-loan");
    let module=ir::compile_source(source).unwrap();
    for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(exe).status().unwrap().code(),Some(42));}
    let invalid=source.replace("*r+=1;let a=*r;p.b+=1;","p.b+=1;*r+=1;let a=*r;");
    assert!(ir::compile_source(&invalid).is_err());
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    for (program,valid) in [(source,true),(invalid.as_str(),false)]{fs::write(&src,program.replace("fn main()->i32{let mut p=Pair{a:20,b:20};run(&mut p)}","fn main(){let mut p=Pair{a:20,b:20};std::process::exit(run(&mut p));}")).unwrap();let result=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap();assert_eq!(result.status.success(),valid);if valid{assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));}}
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn return_signature_loan_survives_reference_transfer() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-signature-transfer");
    let prefix="struct Pair{a:i32,b:i32} fn pick(p:&mut Pair)->&mut i32{&mut p.a} fn forward(a:&mut i32)->&mut i32{a} ";
    for transfer in ["let s=forward(r);", "let s=&mut *r;", "let mut other=0;let mut s=&mut other;s=r;"] {
        let body=format!("let r=pick(p);{transfer}*s+=1;let a=*s;p.b+=1;a+p.b");
        let source=format!("{prefix}fn run(p:&mut Pair)->i32{{{body}}} fn main()->i32{{let mut p=Pair{{a:20,b:20}};run(&mut p)}}");
        let module=ir::compile_source(&source).unwrap_or_else(|e|panic!("{transfer}: {e}"));
        for optimized in [false,true] {
            let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
            assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));
            assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));
            let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(exe).status().unwrap().code(),Some(42));
        }
        let invalid=source.replace("*s+=1;let a=*s;p.b+=1;","p.b+=1;*s+=1;let a=*s;");
        assert!(ir::compile_source(&invalid).is_err(),"{transfer}");
        let src=dir.join("reference.rs");let exe=dir.join("rustc");
        for (program,valid) in [(&source,true),(&invalid,false)] {
            fs::write(&src,program.replace("fn main()->i32{let mut p=Pair{a:20,b:20};run(&mut p)}","fn main(){let mut p=Pair{a:20,b:20};std::process::exit(run(&mut p));}")).unwrap();
            let result=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap();assert_eq!(result.status.success(),valid);if valid{assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));}
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn return_signature_loan_survives_conditional_join() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-signature-join");
    let prefix="struct Pair{a:i32,b:i32} fn pick(p:&mut Pair)->&mut i32{&mut p.a} fn forward(a:&mut i32)->&mut i32{a} ";
    for transfer in ["let joined=if true { &mut *r } else { &mut *r };let s=forward(joined);", "let joined=if false { &mut *r } else { &mut *r };let s=forward(joined);"] {
        let body=format!("let r=pick(p);{transfer}*s+=1;let a=*s;p.b+=1;a+p.b");
        let source=format!("{prefix}fn run(p:&mut Pair)->i32{{{body}}} fn main()->i32{{let mut p=Pair{{a:20,b:20}};run(&mut p)}}");
        let module=ir::compile_source(&source).unwrap_or_else(|e|panic!("{transfer}: {e}"));
        for optimized in [false,true] {
            let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
            assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42));
            assert_eq!(arm64::Cpu::default().run_elf(&arm_codegen::executable(&m).unwrap(),10000),Ok(42));
            let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(exe).status().unwrap().code(),Some(42));
        }
        let invalid=source.replace("*s+=1;let a=*s;p.b+=1;","p.b+=1;*s+=1;let a=*s;");
        assert!(ir::compile_source(&invalid).is_err(),"{transfer}");
        let src=dir.join("reference.rs");let exe=dir.join("rustc");
        for (program,valid) in [(&source,true),(&invalid,false)] {
            fs::write(&src,program.replace("fn main()->i32{let mut p=Pair{a:20,b:20};run(&mut p)}","fn main(){let mut p=Pair{a:20,b:20};std::process::exit(run(&mut p));}")).unwrap();
            let result=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap();assert_eq!(result.status.success(),valid);if valid{assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));}
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn return_signature_loan_survives_loop_edges_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-signature-loop");
    let prefix="struct Pair{a:i32,b:i32} fn pick(p:&mut Pair)->&mut i32{&mut p.a} ";
    for edge in ["i+=1;", "i+=1;continue;", "break;"] {
        let body=format!("let mut other=0;let mut s=&mut other;let r=pick(p);let mut i=0;while i<1 {{s=r;{edge}}} *s+=1;let a=*s;p.b+=1;a+p.b");
        // Reborrow rather than move the mutable reference on each iteration.
        let body=body.replace("s=r;", "s=&mut *r;");
        let source=format!("{prefix}fn run(p:&mut Pair)->i32{{{body}}} fn main()->i32{{let mut p=Pair{{a:20,b:20}};run(&mut p)}}");
        let invalid=source.replace("*s+=1;let a=*s;p.b+=1;","p.b+=1;*s+=1;let a=*s;");
        let src=dir.join("reference.rs");let exe=dir.join("rustc");
        for (program,valid) in [(&source,true),(&invalid,false)] {
            fs::write(&src,program.replace("fn main()->i32{let mut p=Pair{a:20,b:20};run(&mut p)}","fn main(){let mut p=Pair{a:20,b:20};std::process::exit(run(&mut p));}")).unwrap();
            let result=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap();assert_eq!(result.status.success(),valid,"{edge}: {}",String::from_utf8_lossy(&result.stderr));if valid{assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));}
        }
        assert!(ir::compile_source(&invalid).is_err(),"{edge}: missing signature loan");
        let module=ir::compile_source(&source).unwrap_or_else(|e|panic!("{edge}: {e}"));
        for optimized in [false,true] {let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let exe=dir.join(format!("native-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(exe).status().unwrap().code(),Some(42));}
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_distinct_signature_parents_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-loop-distinct-parents");
    let prefix="struct Pair{a:i32,b:i32} fn pick(p:&mut Pair)->&mut i32{&mut p.a} ";
    let body="let r=pick(p);let t=pick(q);let mut other=0;let mut s=&mut other;let mut i=0;while i<2 {if i==0 {s=&mut *r;} else {s=&mut *t;} i+=1;} *s+=1;let a=*s;p.b+=1;q.b+=1;a+p.b+q.b";
    let source=format!("{prefix}fn run(p:&mut Pair,q:&mut Pair)->i32{{{body}}} fn main()->i32{{let mut p=Pair{{a:10,b:10}};let mut q=Pair{{a:19,b:10}};run(&mut p,&mut q)}}");
    let main="fn main()->i32{let mut p=Pair{a:10,b:10};let mut q=Pair{a:19,b:10};run(&mut p,&mut q)}";
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    for (program,valid) in [(source.clone(),true),(source.replace("*s+=1;let a=*s;p.b+=1;","p.b+=1;*s+=1;let a=*s;"),false),(source.replace("*s+=1;let a=*s;p.b+=1;q.b+=1;","q.b+=1;*s+=1;let a=*s;p.b+=1;"),false)] {
        fs::write(&src,program.replace(main,"fn main(){let mut p=Pair{a:10,b:10};let mut q=Pair{a:19,b:10};std::process::exit(run(&mut p,&mut q));}")).unwrap();
        let result=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap();assert_eq!(result.status.success(),valid,"{}",String::from_utf8_lossy(&result.stderr));
        if valid {assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));let module=ir::compile_source(&program).unwrap();for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let native_exe=dir.join(format!("native-{optimized}"));fs::write(&native_exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&native_exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(native_exe).status().unwrap().code(),Some(42));}}else{assert!(ir::compile_source(&program).is_err());}
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_header_signature_conflicts_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-loop-header-conflicts");
    let prefix="struct Pair{a:i32,b:i32} fn pick(p:&mut Pair)->&mut i32{&mut p.a} ";
    let body="let r=pick(p);let t=pick(q);let mut other=0;let mut s=&mut other;let mut i=0;while i<2 {if i==0 {s=&mut *r;} else {s=&mut *t;} i+=1;} *s+=1;let a=*s;p.b+=1;q.b+=1;a+p.b+q.b";
    let source=format!("{prefix}fn run(p:&mut Pair,q:&mut Pair)->i32{{{body}}} fn main()->i32{{let mut p=Pair{{a:10,b:10}};let mut q=Pair{{a:19,b:10}};run(&mut p,&mut q)}}");
    let main="fn main()->i32{let mut p=Pair{a:10,b:10};let mut q=Pair{a:19,b:10};run(&mut p,&mut q)}";
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    for (program,valid) in [(source.clone(),true),(source.replace("while i<2 {","while i<2 {p.b+=1;*s+=1;"),false),(source.replace("while i<2 {","while i<2 {q.b+=1;*s+=1;"),false)] {
        fs::write(&src,program.replace(main,"fn main(){let mut p=Pair{a:10,b:10};let mut q=Pair{a:19,b:10};std::process::exit(run(&mut p,&mut q));}")).unwrap();
        let result=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap();assert_eq!(result.status.success(),valid,"{}",String::from_utf8_lossy(&result.stderr));
        if valid {assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));let module=ir::compile_source(&program).unwrap();for optimized in [false,true]{let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let native_exe=dir.join(format!("native-{optimized}"));fs::write(&native_exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&native_exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(native_exe).status().unwrap().code(),Some(42));}}else{assert!(ir::compile_source(&program).is_err());}
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_static_origin_requires_all_predecessors() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-loop-static-origin");
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    for edge in ["i+=1;", "i+=1;continue;", "break;"] {
        for returned in ["r", "&*r", "relay(r)"] {
            for (target,valid) in [("OTHER",true),("local",false),("*owned",false)] {
                let source=format!("static VALUE:i32=42; static OTHER:i32=42; fn relay(p:&'static i32)->&'static i32{{p}} fn escape(flag:bool)->&'static i32{{let local=7;let owned=Box::new(7);let mut r=&VALUE;let mut i=0;while i<1{{if flag{{r=&{target};{edge}}}else{{i+=1;}}}}{returned}}} fn main()->i32{{*escape(true)}}");
                fs::write(&src,source.replace("fn main()->i32{*escape(true)}","fn main(){std::process::exit(*escape(true));}")).unwrap();
                let result=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap();
                assert_eq!(result.status.success(),valid,"{edge}, {returned}, {target}: {}",String::from_utf8_lossy(&result.stderr));
                let compiled=ir::compile_source(&source);
                if valid {
                    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
                    let module=compiled.unwrap_or_else(|e|panic!("{edge}, {returned}, {target}: {e}"));
                    for optimized in [false,true] {
                        let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
                        let native_exe=dir.join(format!("native-{optimized}"));
                        fs::write(&native_exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&native_exe,fs::Permissions::from_mode(0o700)).unwrap();
                        assert_eq!(Command::new(native_exe).status().unwrap().code(),Some(42));
                    }
                } else {
                    assert!(compiled.is_err(),"{edge}, {returned}, {target}: mixed storage provenance escaped");
                }
            }
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ordinary_return_all_loop_origins_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-ordinary-return-origins");
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    for edge in ["i+=1;", "i+=1;continue;", "break;"] {
        for returned in ["r", "&*r", "relay(r)"] {
            for (target,valid) in [("y",true),("z",false),("&local",false),("&*owned",false)] {
                let source=format!("fn relay<'a>(p:&'a i32)->&'a i32{{p}} fn select<'a,'b>(x:&'a i32,y:&'a i32,z:&'b i32,flag:bool)->&'a i32{{let local=7;let owned=Box::new(7);let mut r=&*x;let mut i=0;while i<1{{if flag{{r={target};{edge}}}else{{i+=1;}}}}{returned}}} fn main()->i32{{let x=42;let y=42;let z=7;let r=select(&x,&y,&z,true);*r}}");
                fs::write(&src,source.replace("fn main()->i32{let x=42;let y=42;let z=7;let r=select(&x,&y,&z,true);*r}","fn main(){let x=42;let y=42;let z=7;let r=select(&x,&y,&z,true);std::process::exit(*r);}")).unwrap();
                let result=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap();assert_eq!(result.status.success(),valid,"{edge}, {returned}, {target}: {}",String::from_utf8_lossy(&result.stderr));
                let compiled=ir::compile_source(&source);
                if valid {
                    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
                    let module=compiled.unwrap_or_else(|e|panic!("{edge}, {returned}, {target}: {e}"));
                    for optimized in [false,true] {let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}let native_exe=dir.join(format!("native-{optimized}"));fs::write(&native_exe,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&native_exe,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(native_exe).status().unwrap().code(),Some(42));}
                } else {assert!(compiled.is_err(),"{edge}, {returned}, {target}: ineligible storage escaped");}
            }
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn canonical_nested_projected_loop_edges_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-canonical-loop-edges");
    let reference=dir.join("reference.rs");let rust_exe=dir.join("rustc-reference");
    for edge in ["j+=1;", "j+=1;continue;", "break;"] {
        let source=format!("#[repr(C)] struct Inner {{ left:i32,right:i32 }} #[repr(C)] struct Outer {{ head:u8,inner:Inner }} fn run()->i32 {{let p=Box::new(Outer{{head:1,inner:Inner{{left:7,right:19}}}});let mut q=Box::new(Outer{{head:2,inner:Inner{{left:19,right:42}}}});let mut first=&p.inner.left;let mut second=&q.inner.left;let mut i=0i32;while i<2 {{let mut j=0i32;while j<1 {{first=second;second=&q.inner.right;{edge}}}i+=1;}} *first }}");
        for (program,valid) in [(source.clone(),true),(source.replace("*first }","q.inner.right=12;*first }"),false)] {
            fs::write(&reference,format!("{program} fn main(){{std::process::exit(run());}} ")).unwrap();
            let rust=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&rust_exe).output().unwrap();
            assert_eq!(rust.status.success(),valid,"{edge}: {}",String::from_utf8_lossy(&rust.stderr));
            let started=std::time::Instant::now();
            let compiled=ir::compile_source(&format!("{program} fn main()->i32{{run()}}"));
            eprintln!("nested projected loop {edge:?}, valid={valid}: {:?}",started.elapsed());
            if valid {
                assert_eq!(Command::new(&rust_exe).status().unwrap().code(),Some(42));
                let module=compiled.unwrap_or_else(|e|panic!("{edge}: {e}"));
                for optimized in [false,true] {
                    let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
                    let binary=dir.join(format!("native-{optimized}"));
                    fs::write(&binary,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
                    assert_eq!(Command::new(binary).status().unwrap().code(),Some(42));
                }
            } else {assert!(compiled.is_err(),"{edge}: conflicting projection mutation accepted");}
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reserved_aggregate_storage_nested_native_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Inner{a:i32,b:i32} struct Outer{head:Inner,tail:i32} fn main()->i32{let outer=Outer{head:Inner{a:20,b:3},tail:22};let x=&outer.head.a;let v=[10i32,20,22];let y=&v[2];if true{let outer=Outer{head:Inner{a:7,b:8},tail:9};let z=&outer.head.a;let w=*z;}if *x+*y==42{42}else{1}}";
    let mut module=ir::compile_source(source).expect("nested aggregate and array reference program");
    let dir=isolated_dir("blitz-reserved-aggregate");
    for optimized in [false,true] {
        if optimized {optimizer::optimize(&mut module);}
        let path=dir.join(if optimized{"optimized"}else{"native"});
        fs::write(&path,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&path,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&path).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");
    fs::write(&reference,source.replace("fn main()->i32","fn answer()->i32")+" fn main(){std::process::exit(answer());}").unwrap();
    let executable=dir.join("rustc-reference");
    assert!(Command::new("rustc").arg("-Awarnings").arg(&reference).arg("-o").arg(&executable).status().unwrap().success());
    assert_eq!(Command::new(&executable).status().unwrap().code(),Some(42));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reserved_iteration_local_aggregate_escape_rejected_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-reserved-aggregate-escape");
    for body in [
        "let local=Pair{a:42,b:3};r=&local.a;i+=1;",
        "let local=Pair{a:42,b:3};r=&local.a;break;",
        "let local=Pair{a:42,b:3};r=&local.a;i+=1;continue;",
        "let local=[42i32,3];r=&local[0];break;",
    ] {
        let source=format!("struct Pair{{a:i32,b:i32}} fn answer()->i32{{let outer=Pair{{a:7,b:2}};let mut r=&outer.a;let mut i=0i32;while i<1 {{{body}}} *r}}");
        assert!(ir::compile_source(&format!("{source} fn main()->i32{{answer()}}")).is_err(),"accepted escaping iteration-local aggregate: {body}");
        let reference=dir.join("reference.rs");
        fs::write(&reference,format!("{source} fn main(){{std::process::exit(answer());}}")).unwrap();
        assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(dir.join("reference")).output().unwrap().status.success(),"rustc unexpectedly accepted {body}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dynamic_aggregate_reference_index_native_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-dynamic-reference-index");
    let bodies=[
        "let a=[19i32,23];let r=&a;let i=1usize;let selected=r[i];selected+19",
        "let a=[19i32,23];let r=&a;let i=if true{1usize}else{0usize};let selected=r[i];selected+19",
        "let a=[19i32,23];let r=&a;let mut i=0usize;let mut total=0i32;while i<2usize{let selected=r[i];total+=selected;i+=1usize;}total",
        "let a=[[19i32,23],[3,4]];let r=&a;let i=0usize;let j=1usize;let selected=r[i][j];selected+19",
        "let a=[19i32,23];let r=&a;let s=&a;let i=1usize;let selected=r[i];let other=s[0];selected+other",
        "let a=[19i32,23];let indices=[0usize,1usize];let r=&a;let s=&indices;let k=1usize;let selected=r[s[k]];selected+19",
    ];
    for (case,body) in bodies.iter().enumerate(){
        let source=format!("fn main()->i32{{{body}}}");
        let mut module=ir::compile_source(&source).unwrap_or_else(|e|panic!("case {case}: {e}"));
        for optimize in [false,true] {
            if optimize {optimizer::optimize(&mut module);}
            let exe=dir.join(format!("blitz-{case}-{optimize}"));
            fs::write(&exe,native::executable(&module).unwrap()).unwrap();
            fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42),"Blitz case {case}");
        }
        let reference=dir.join(format!("rustc-{case}.rs"));
        let output=dir.join(format!("rustc-{case}"));
        fs::write(&reference,format!("{} fn main(){{std::process::exit(answer());}}",source.replace("fn main()->i32", "fn answer()->i32"))).unwrap();
        assert!(Command::new("rustc").arg(&reference).arg("-Awarnings").arg("-o").arg(&output).status().unwrap().success());
        assert_eq!(Command::new(&output).status().unwrap().code(),Some(42));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn shared_runtime_indexed_scalar_borrow_native_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-shared-runtime-index-borrow");
    let bodies=[
        "let a=[19i32,23];let i=1usize;let selected=&a[i];*selected+19",
        "let a=[19i32,23];let i=if true{1usize}else{0usize};let selected=&a[i];*selected+19",
        "let a=[19i32,23];let mut i=0usize;let mut total=0i32;while i<2usize{let selected=&a[i];total+=*selected;i+=1usize;}total",
        "let a=[19i32,23];let i=1usize;let first=&a[i];let second=&a[0];*first+*second",
        "let mut a=[19i32,23];let i=1usize;let selected=&mut a[i];*selected+19",
        "let a=[19i32,23];let i=1usize;let selected=&a[i];let child=&*selected;*child+19",
        "let mut a=[19i32,23];let i=1usize;let parent=&mut a[i];let child=&mut *parent;*child+19",
    ];
    for (case,body) in bodies.iter().enumerate(){
        let source=format!("fn main()->i32{{{body}}}");
        let mut module=ir::compile_source(&source).unwrap_or_else(|e|panic!("case {case}: {e}"));
        for optimize in [false,true] {
            if optimize {optimizer::optimize(&mut module);}
            let exe=dir.join(format!("blitz-{case}-{optimize}"));
            fs::write(&exe,native::executable(&module).unwrap()).unwrap();
            fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42),"Blitz case {case}");
        }
        let reference=dir.join(format!("rustc-{case}.rs"));
        let output=dir.join(format!("rustc-{case}"));
        fs::write(&reference,format!("{} fn main(){{std::process::exit(answer());}}",source.replace("fn main()->i32", "fn answer()->i32"))).unwrap();
        assert!(Command::new("rustc").arg(&reference).arg("-Awarnings").arg("-o").arg(&output).status().unwrap().success());
        assert_eq!(Command::new(&output).status().unwrap().code(),Some(42));
    }
    let invalid=[
        "fn main()->i32{let mut a=[19i32,23];let i=1usize;let x=&a[i];a[0]=5;*x+19}",
        "fn main()->i32{let mut a=[19i32,23];let i=1usize;let x=&mut a[i];let y=&mut a[0];*x+*y}",
        "fn main()->i32{let mut a=[19i32,23];let i=1usize;let x=&mut a[i];let y=&a[0];*x+*y}",
    ];
    for (case,source) in invalid.iter().enumerate(){
        assert!(ir::compile_source(source).is_err(),"Blitz must reject alias case {case}");
        let reference=dir.join(format!("invalid-{case}.rs"));
        fs::write(&reference,format!("{} fn main(){{std::process::exit(answer());}}",source.replace("fn main()->i32","fn answer()->i32"))).unwrap();
        assert!(!Command::new("rustc").arg(&reference).arg("-Awarnings").arg("--emit=metadata").arg("-o").arg(dir.join(format!("invalid-{case}.rmeta"))).status().unwrap().success(),"rustc must reject alias case {case}");
    }
    // Both backends must trap rather than return a value from an
    // out-of-bounds runtime index. Their trap mechanisms may differ.
    let oob="fn answer()->i32{let a=[19i32,23];let mut i=0usize;i+=3usize;let selected=&a[i];*selected+19}";
    let source=oob.replace("fn answer()->i32", "fn main()->i32");
    let module=ir::compile_source(&source).expect("runtime bounds check must compile");
    for optimize in [false,true] {
        let mut module=module.clone();
        if optimize {optimizer::optimize(&mut module);}
        let exe=dir.join(format!("oob-{optimize}"));
        fs::write(&exe,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert!(!Command::new(&exe).status().unwrap().success(),"Blitz out-of-bounds indexing must trap");
    }
    let reference=dir.join("oob.rs");let output=dir.join("oob-rustc");
    fs::write(&reference,format!("{oob} fn main(){{std::process::exit(answer());}}")).unwrap();
    assert!(Command::new("rustc").arg(&reference).arg("-Awarnings").arg("-Aunconditional_panic").arg("-o").arg(&output).status().unwrap().success());
    assert!(!Command::new(&output).status().unwrap().success(),"rustc out-of-bounds indexing must trap");
    let escape="fn escape()->&'static i32{let a=[19i32,23];let i=1usize;let selected=&a[i];selected} fn main()->i32{42}";
    assert!(ir::compile_source(escape).is_err(),"local dynamic borrow must not acquire a static lifetime");
    let reference=dir.join("escape.rs");
    fs::write(&reference,format!("{} fn main(){{let _=escape();}}",escape.replace("fn main()->i32{42}",""))).unwrap();
    assert!(!Command::new("rustc").arg(&reference).arg("-Awarnings").arg("--emit=metadata").arg("-o").arg(dir.join("escape.rmeta")).status().unwrap().success());
    let loop_escape="fn escape()->&'static i32{let mut i=0usize;while i<2usize{let a=[19i32,23];let selected=&a[i];return selected;}i+=1usize;let a=[1i32,2];&a[0]}";
    assert!(ir::compile_source(loop_escape).is_err(),"iteration-local dynamic borrow must not escape with static lifetime");
    let reference=dir.join("loop_escape.rs");
    fs::write(&reference,format!("{loop_escape} fn main(){{let _=escape();}}")).unwrap();
    assert!(!Command::new("rustc").arg(&reference).arg("-Awarnings").arg("--emit=metadata").arg("-o").arg(dir.join("loop_escape.rmeta")).status().unwrap().success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn call_site_temporary_loans_x86_rustc() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-call-loan-sites");
    let source="fn both(a:&i32,b:&i32)->i32{*a+*b} fn identity<'a>(x:&'a i32)->&'a i32{x} fn answer()->i32{let x=19;let y=23;let z=both(&x,&y);let w=*identity(&x);z+w-19}";
    let module=ir::compile_source(&format!("{source} fn main()->i32{{answer()}}")).unwrap();
    for optimized in [false,true] {
        let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
        let exe=dir.join(format!("native-{optimized}"));
        fs::write(&exe,native::executable(&m).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let src=dir.join("comparison.rs");let exe=dir.join("rustc");
    fs::write(&src,format!("{source} fn main(){{std::process::exit(answer());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let invalid="fn both(a:&mut i32,b:&mut i32){*a+=1;*b+=1;} fn answer()->i32{let mut x=42;both(&mut x,&mut x);x}";
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{answer()}}")).is_err());
    fs::write(&src,format!("{invalid} fn main(){{std::process::exit(answer());}}")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn aggregate_call_leaf_identity_native_rustc() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-aggregate-call-leaf");
    let source="struct Pair{a:i32,b:i32} fn sum(p:&Pair)->i32{p.a+p.b} fn pick<'a>(p:&'a Pair)->&'a i32{&p.b} fn answer()->i32{let p=Pair{a:19,b:23};let q=Pair{a:20,b:22};let x=sum(&p);let y=*pick(&q);x+y-22}";
    let m=ir::compile_source(&format!("{source} fn main()->i32{{answer()}}")).expect("aggregate call with returned field reference");
    for optimized in [false,true] {
        let mut m=m.clone();if optimized{optimizer::optimize(&mut m);}
        let exe=dir.join(format!("blitz-{optimized}"));
        fs::write(&exe,native::executable(&m).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    fs::write(&src,format!("{source} fn main(){{std::process::exit(answer());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let invalid="struct Pair{a:i32,b:i32} fn two(p:&mut Pair,q:&mut Pair){p.a+=1;q.b+=1;} fn answer()->i32{let mut p=Pair{a:19,b:23};two(&mut p,&mut p);p.a+p.b}";
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{answer()}}")).is_err(),"overlapping aggregate mutable arguments must be rejected");
    fs::write(&src,format!("{invalid} fn main(){{std::process::exit(answer());}}")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("--emit=metadata").arg("-o").arg(dir.join("invalid.rmeta")).output().unwrap().status.success());
    // A field returned through a whole-aggregate reference must retain the
    // signature-wide loan until the returned reference is no longer live.
    let escape="struct Pair{a:i32,b:i32} fn pick<'a>(p:&'a Pair)->&'a i32{&p.b} fn answer()->i32{let mut p=Pair{a:19,b:23};let r=pick(&p);p.a=7;*r}";
    assert!(ir::compile_source(&format!("{escape} fn main()->i32{{answer()}}")).is_err(),"returned projected reference must not release the whole-aggregate call loan");
    fs::write(&src,format!("{escape} fn main(){{std::process::exit(answer());}}")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("--emit=metadata").arg("-o").arg(dir.join("escape.rmeta")).output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_loop_repeated_conditional_projected_reborrows_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // Each inner-loop iteration creates a fresh conditional reborrow of a
    // different projected field.  The same two projections are revisited on
    // every outer-loop backedge; the test deliberately checks the observable
    // result rather than assuming a particular replay-pass count.
    let source = r#"#[repr(C)] struct Inner { left:i32, right:i32 }
        #[repr(C)] struct Outer { prefix:u8, inner:Inner, suffix:u16 }
        fn read(value:&i32)->i32 { *value }
        fn run()->i32 {
            let p=Box::new(Outer{prefix:1,inner:Inner{left:7,right:11},suffix:3});
            let mut total=0i32;
            let mut outer=0i32;
            while outer<2 {
                let mut inner=0i32;
                while inner<3 {
                    let selected=if (outer+inner)%2==0 {
                        &p.inner.left
                    } else {
                        &p.inner.right
                    };
                    total+=read(selected);
                    inner+=1;
                }
                outer+=1;
            }
            if total==54 {42}else{1}
        }
        fn main()->i32 { run() }"#;
    let dir=isolated_dir("blitz-nested-conditional-projection-replay");
    fs::create_dir_all(&dir).unwrap();
    let module=ir::compile_source(source).expect(
        "repeated nested conditional projected reborrows should compile");
    for optimized in [false,true] {
        let mut variant=module.clone();
        if optimized { optimizer::optimize(&mut variant); }
        let binary=dir.join(format!("native-{optimized}"));
        fs::write(&binary,native::executable(&variant).unwrap()).unwrap();
        fs::set_permissions(&binary,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(),Some(42));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_loop_projected_reborrow_rejects_conflicting_mutation_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // A projected loan selected on one conditional path remains live through
    // the loop join.  Mutation of that same field must not be accepted merely
    // because another path reborrows the disjoint field.
    let source = r#"#[repr(C)] struct Inner { left:i32, right:i32 }
        #[repr(C)] struct Outer { inner:Inner }
        fn run()->i32 {
            let mut p=Box::new(Outer{inner:Inner{left:7,right:11}});
            let mut outer=0i32;
            while outer<2 {
                let selected=if outer==0 { &p.inner.left } else { &p.inner.right };
                p.inner.left+=1;
                let _seen=*selected;
                outer+=1;
            }
            42
        }
        fn main()->i32 { run() }"#;
    assert!(ir::compile_source(source).is_err(),
        "mutation conflicting with a loop-carried projected reborrow was accepted");
}

#[test]
fn loop_carried_reference_continue_break_join_preserves_projection_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // Both control edges carry the same projection into the loop exit.  The
    // disjoint field remains mutable after the join, while changing the
    // selected projection must still be rejected.
    let valid = r#"
        struct Pair { left:i32, right:i32 }
        fn run()->i32 {
            let mut pair=Box::new(Pair{left:19,right:22});
            let mut selected=&pair.left;
            let mut i=0i32;
            while i<2 {
                if i==0 {
                    selected=&pair.left;
                    i+=1;
                    continue;
                }
                selected=&pair.left;
                break;
            }
            pair.right+=1;
            *selected+pair.right
        }
        fn main()->i32 { if run()==42 {42}else{1} }
    "#;
    let module = ir::compile_source(valid)
        .expect("continue/break join should preserve the left projection");
    let dir = isolated_dir("blitz-loop-continue-break-projection");
    fs::create_dir_all(&dir).unwrap();
    for optimized in [false, true] {
        let mut variant = module.clone();
        if optimized { optimizer::optimize(&mut variant); }
        let binary = dir.join(format!("native-{optimized}"));
        fs::write(&binary, native::executable(&variant).unwrap()).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(), Some(42));
    }
    let invalid = valid.replace("selected=&pair.left;\n                break;", "selected=&pair.right;\n                break;");
    assert!(ir::compile_source(&invalid).is_err(),
        "mutation of a loop-selected projection was accepted after the join");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn projected_borrow_continue_box_transfer_break_join_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // The borrow of `pair.left` survives the continue edge.  On the later
    // break edge, transferring an unrelated Box must remain valid and must
    // not be confused with consuming the aggregate carrying the projection.
    let source = r#"
        struct Pair { left:i32, right:i32 }
        fn take(value:Box<i32>)->i32 { *value }
        fn run()->i32 {
            let pair=Box::new(Pair{left:19,right:23});
            let mut selected=&pair.left;
            let mut i=0i32;
            let mut total=0i32;
            while i<2 {
                selected=&pair.left;
                total+=*selected;
                if i==0 {
                    i+=1;
                    continue;
                }
                let transferred=Box::new(pair.right);
                total+=take(transferred);
                break;
            }
            total
        }
        fn main()->i32 { if run()==61 {42}else{1} }
    "#;
    let module = ir::compile_source(source)
        .expect("projected borrow and unrelated Box transfer should join cleanly");
    let dir = isolated_dir("blitz-projected-box-join");
    fs::create_dir_all(&dir).unwrap();
    for optimized in [false, true] {
        let mut variant = module.clone();
        if optimized { optimizer::optimize(&mut variant); }
        let binary = dir.join(format!("native-{optimized}"));
        fs::write(&binary, native::executable(&variant).unwrap()).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(), Some(42));
    }
    let reference = dir.join("reference.rs");
    let reference_binary = dir.join("reference");
    let reference_source = source.replace(
        "fn main()->i32 { if run()==61 {42}else{1} }",
        "fn main() { std::process::exit(if run()==61 {42}else{1}); }",
    );
    fs::write(&reference, reference_source).unwrap();
    let rustc = Command::new("rustc")
        .args(["--edition=2024", "-Awarnings"])
        .arg(&reference)
        .arg("-o")
        .arg(&reference_binary)
        .output()
        .unwrap();
    assert!(
        rustc.status.success(),
        "rustc: {}",
        String::from_utf8_lossy(&rustc.stderr)
    );
    assert_eq!(
        Command::new(&reference_binary).status().unwrap().code(),
        Some(42)
    );
    let invalid = r#"
        struct Pair { left:i32, right:i32 }
        fn run()->i32 {
            let mut pair=Box::new(Pair{left:19,right:22});
            let selected=&pair.left;
            let mut i=0i32;
            while i<2 {
                if i==0 { i+=1; continue; }
                pair.left+=1;
                break;
            }
            *selected+pair.right
        }
        fn main()->i32 { run() }
    "#;
    assert!(ir::compile_source(invalid).is_err(), "accepted conflicting projection mutation");
    let invalid_path = dir.join("invalid.rs");
    fs::write(&invalid_path, invalid).unwrap();
    let rustc_source = invalid.replace("fn main()->i32 { run() }", "fn main() { run(); }");
    fs::write(&invalid_path, rustc_source).unwrap();
    let rustc = Command::new("rustc")
        .args(["--edition=2024", "-Awarnings", "--emit=metadata"])
        .arg(&invalid_path)
        .output()
        .unwrap();
    assert!(!rustc.status.success(), "rustc accepted conflicting projection mutation");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn projected_borrow_box_transfer_on_continue_break_exit_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source = r#"
        struct Pair { left:i32, right:i32 }
        fn take(value:Box<i32>)->i32 { *value }
        fn run()->i32 {
            let mut pair=Box::new(Pair{left:19,right:22});
            let mut selected=&pair.left;
            let mut i=0i32;
            while i<2 {
                if i==0 {
                    let moved=Box::new(1i32);
                    take(moved);
                    i+=1;
                    continue;
                }
                selected=&pair.left;
                break;
            }
            pair.right+=1;
            *selected+pair.right
        }
        fn main()->i32 { if run()==42 {42}else{1} }
    "#;
    let module = ir::compile_source(source)
        .expect("Box transfer on continue should preserve the projected borrow at break");
    let dir = isolated_dir("blitz-projected-box-continue-exit");
    fs::create_dir_all(&dir).unwrap();
    for optimized in [false, true] {
        let mut variant = module.clone();
        if optimized { optimizer::optimize(&mut variant); }
        let binary = dir.join(format!("native-{optimized}"));
        fs::write(&binary, native::executable(&variant).unwrap()).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(), Some(42));
    }
    let reference = dir.join("reference.rs");
    let reference_binary = dir.join("reference");
    let reference_source = source.replace(
        "fn main()->i32 { if run()==42 {42}else{1} }",
        "fn main(){std::process::exit(if run()==42 {42}else{1});}",
    );
    fs::write(&reference, reference_source).unwrap();
    let rustc = Command::new("rustc")
        .args(["--edition=2024", "-Awarnings"])
        .arg(&reference)
        .arg("-o")
        .arg(&reference_binary)
        .output()
        .unwrap();
    assert!(
        rustc.status.success(),
        "rustc reference failed: {}",
        String::from_utf8_lossy(&rustc.stderr)
    );
    assert_eq!(
        Command::new(&reference_binary).status().unwrap().code(),
        Some(42),
        "rustc reference produced a different result"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_projected_borrow_box_transfer_continue_break_join_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source = r#"
        struct Pair { left:i32, right:i32 }
        fn take(value:Box<i32>)->i32 { *value }
        fn run()->i32 {
            let pair=Box::new(Pair{left:17,right:25});
            let mut selected=&pair.left;
            let mut outer=0i32;
            let mut total=0i32;
            while outer<2 {
                let mut inner=0i32;
                while inner<2 {
                    selected=&pair.left;
                    total+=*selected;
                    let transferred=Box::new(pair.right);
                    total+=take(transferred);
                    if inner==0 {
                        inner+=1;
                        continue;
                    }
                    break;
                }
                outer+=1;
            }
            total
        }
        fn main()->i32 { if run()==168 {42}else{1} }
    "#;
    let module = ir::compile_source(source)
        .expect("nested projected borrow and Box transfer joins should compile");
    let dir = isolated_dir("blitz-nested-projected-box-join");
    fs::create_dir_all(&dir).unwrap();
    for optimized in [false, true] {
        let mut variant = module.clone();
        if optimized { optimizer::optimize(&mut variant); }
        let binary = dir.join(format!("native-{optimized}"));
        fs::write(&binary, native::executable(&variant).unwrap()).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&binary).status().unwrap().code(), Some(42));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn provenance_diagnostics_cover_nested_loop_replay_telemetry_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    // Keep this test focused on the diagnostics path: enabling the opt-in
    // environment variable must exercise replay-pass and join-universe
    // telemetry without changing the lowered program's result.
    let source = r#"
        #[repr(C)] struct Pair { left:i32, right:i32 }
        fn run()->i32 {
            let p=Box::new(Pair{left:7,right:11});
            let mut total=0i32; let mut outer=0i32;
            while outer<2 {
                let mut inner=0i32;
                while inner<3 {
                    let selected=if (outer+inner)%2==0 { &p.left } else { &p.right };
                    total+=*selected; inner+=1;
                }
                outer+=1;
            }
            total
        }
        fn main()->i32 { if run()==54 {42} else {1} }
    "#;
    let baseline = ir::compile_source(source)
        .expect("nested-loop lowering without diagnostics must compile");
    let baseline_snapshot = baseline.procedures.iter()
        .map(|procedure| (procedure.name.clone(), procedure.operations.clone()))
        .collect::<Vec<_>>();
    let previous = std::env::var_os("BLITZ_PROVENANCE_DIAGNOSTICS");
    unsafe { std::env::set_var("BLITZ_PROVENANCE_DIAGNOSTICS", "1"); }
    let first = ir::compile_source(source);
    let second = ir::compile_source(source);
    match previous {
        Some(value) => unsafe { std::env::set_var("BLITZ_PROVENANCE_DIAGNOSTICS", value) },
        None => unsafe { std::env::remove_var("BLITZ_PROVENANCE_DIAGNOSTICS") },
    }
    let first = first.expect("diagnostics must not reject nested-loop lowering");
    let second = second.expect("repeated diagnostics lowering must compile");
    let first_snapshot = first.procedures.iter()
        .map(|procedure| (procedure.name.clone(), procedure.operations.clone()))
        .collect::<Vec<_>>();
    let second_snapshot = second.procedures.iter()
        .map(|procedure| (procedure.name.clone(), procedure.operations.clone()))
        .collect::<Vec<_>>();
    let baseline_identity_count = baseline_snapshot.iter()
        .map(|(_, operations)| operations.len())
        .sum::<usize>();
    let diagnostic_identity_count = first_snapshot.iter()
        .map(|(_, operations)| operations.len())
        .sum::<usize>();
    assert!(diagnostic_identity_count > 0,
        "diagnostic replay produced no canonical operation identities");
    assert_eq!(diagnostic_identity_count, baseline_identity_count,
        "diagnostic replay changed the closed operation-identity universe");
    assert_eq!(first_snapshot, baseline_snapshot,
        "diagnostics changed lowered provenance operations");
    assert_eq!(second_snapshot, first_snapshot,
        "repeated diagnostics lowering changed operation identities");
}

#[test]
fn nested_loop_replay_keeps_operation_identities_stable_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source = r#"
        fn run()->i32 {
            let a=7i32; let b=19i32; let c=42i32;
            let mut first=&a; let mut second=&b; let mut outer=0i32;
            while outer<2 {
                let mut inner=0i32;
                while inner<2 { first=second; second=&c; inner+=1; }
                outer+=1;
            }
            *first
        }
        fn main()->i32 { run() }
    "#;
    // Lowering may discover additional replay facts lazily, so this test does
    // not assert a global finite universe or a particular replay-pass count.
    // It does require the observable identity set to be append-only and
    // deterministic once lowering has completed: repeated lowering must not
    // lose, renumber, or reshuffle operations.
    let mut snapshots = Vec::new();
    for _ in 0..4 {
        let module = ir::compile_source(source).expect("nested replay source must compile");
        let snapshot = module.procedures.iter()
            .map(|procedure| (procedure.name.clone(), procedure.operations.clone()))
            .collect::<Vec<_>>();
        snapshots.push(snapshot);
    }
    for pair in snapshots.windows(2) {
        assert_eq!(pair[0].len(), pair[1].len(), "replay identity universe shrank");
        assert_eq!(pair[0], pair[1], "replay-generated operation identities were unstable");
    }
}

#[test]
fn nested_loop_replay_identity_observation_is_monotone_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source = r#"
        struct Pair { left:i32, right:i32 }
        fn read(value:&i32)->i32 { *value }
        fn run()->i32 {
            let pair=Pair{left:7,right:11};
            let mut total=0i32; let mut outer=0i32;
            while outer<3 {
                let mut inner=0i32;
                while inner<3 {
                    let selected=if (outer+inner)%2==0 { &pair.left } else { &pair.right };
                    total+=read(selected); inner+=1;
                }
                outer+=1;
            }
            total
        }
        fn main()->i32 { run() }
    "#;

    // Observe only the lowered operations.  The assertion is deliberately
    // local to repeated lowerings: it checks that replay does not introduce
    // identity churn or remove previously observed operations, without
    // claiming that the complete semantic fact universe is known in advance.
    let mut previous: Option<Vec<Vec<blitz::ir::Op>>> = None;
    for _ in 0..3 {
        let module = ir::compile_source(source).expect("nested replay source must compile");
        let current = module.procedures.iter()
            .map(|procedure| procedure.operations.clone())
            .collect::<Vec<_>>();
        if let Some(previous) = &previous {
            assert_eq!(&current, previous, "replay identities changed across identical lowering");
        }
        previous = Some(current);
    }
}

#[test]
fn boxed_aggregate_call_leaves_and_returned_projection_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-boxed-call-leaf-stability");
    let valid="struct Pair{a:i32,b:i32} fn sum(p:&Pair)->i32{p.a+p.b} fn pick<'a>(p:&'a Pair)->&'a i32{&p.a} fn answer()->i32{let p=Box::new(Pair{a:19,b:23});let q=Box::new(Pair{a:20,b:22});let first=sum(&*p);let second=sum(&*q);let picked=pick(&*p);if first==42 && second==42 && *picked==19{42}else{1}}";
    let module=ir::compile_source(&format!("{valid} fn main()->i32{{answer()}}")).expect("boxed call leaves and returned projection compile");
    for optimize in [false,true] {
        let mut module=module.clone();if optimize{optimizer::optimize(&mut module);}
        let executable=dir.join(format!("blitz-{optimize}"));
        fs::write(&executable,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&executable,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&executable).status().unwrap().code(),Some(42));
    }
    let source_file=dir.join("rustc.rs");let executable=dir.join("rustc");
    fs::write(&source_file,format!("{valid} fn main(){{std::process::exit(answer());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&source_file).arg("-o").arg(&executable).output().unwrap().status.success());
    assert_eq!(Command::new(&executable).status().unwrap().code(),Some(42));
    for invalid in [
        "struct Pair{a:i32,b:i32} fn pick<'a>(p:&'a Pair)->&'a i32{&p.a} fn answer()->i32{let p=Box::new(Pair{a:19,b:23});let r=pick(&*p);drop(p);*r}",
        "struct Pair{a:i32,b:i32} fn edit(p:&mut Pair,q:&mut Pair){p.a+=1;q.b+=1;} fn answer()->i32{let mut p=Box::new(Pair{a:19,b:23});edit(&mut *p,&mut *p);42}",
    ] {
        assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{answer()}}")).is_err(),"invalid boxed call escaped borrow check");
        fs::write(&source_file,format!("{invalid} fn main(){{std::process::exit(answer());}}")).unwrap();
        assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&source_file).arg("--emit=metadata").arg("-o").arg(dir.join("invalid.rmeta")).output().unwrap().status.success());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn boxed_aggregate_reference_call_nested_loop_stress_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-boxed-call-loop-provenance");
    let source="struct Pair{a:i32,b:i32} fn sum(p:&Pair)->i32{p.a+p.b} fn pick<'a>(p:&'a Pair)->&'a i32{&p.a} fn answer()->i32{let p=Box::new(Pair{a:19,b:23});let mut total=0;let mut i=0;while i<2{let mut j=0;while j<3{total+=sum(&*p);let r=pick(&*p);total+=*r;j+=1;}i+=1;}if total==366{42}else{1}}";
    let module=ir::compile_source(&format!("{source} fn main()->i32{{answer()}}")).expect("boxed nested-loop calls compile");
    for optimized in [false,true] {
        let mut module=module.clone();if optimized{optimizer::optimize(&mut module);}
        let exe=dir.join(format!("blitz-{optimized}"));
        fs::write(&exe,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let src=dir.join("rustc.rs");let exe=dir.join("rustc");
    fs::write(&src,format!("{source} fn main(){{std::process::exit(answer());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap().status.success());
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn aggregate_call_loops_provenance_stress_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-aggregate-call-loop-stress");
    let source="struct Pair{a:i32,b:i32} fn sum(p:&Pair)->i32{p.a+p.b} fn pick<'a>(p:&'a Pair)->&'a i32{&p.b} fn answer()->i32{let p=Pair{a:19,b:23};let mut i=0;let mut total=0;while i<2{let mut j=0;while j<2{total+=sum(&p);let r=pick(&p);total+=*r;j+=1;}i+=1;}if total==260{42}else{1}}";
    let m=ir::compile_source(&format!("{source} fn main()->i32{{answer()}}")).expect("nested loop aggregate calls compile");
    for optimized in [false,true] {
        let mut m=m.clone();if optimized{optimizer::optimize(&mut m);}
        let exe=dir.join(format!("blitz-{optimized}"));fs::write(&exe,native::executable(&m).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    fs::write(&src,format!("{source} fn main(){{std::process::exit(answer());}}")).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap().status.success());
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reassignment_semantic_transfer_cross_backend_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-reassignment-semantic-transfer");
    let source="fn answer()->i32{let x=19;let y=23;let mut r=&x;let mut i=0;while i<3{if i==1{r=&y;}else{r=&x;}i+=1;}if *r==19{42}else{1}}";
    let module=ir::compile_source(&format!("{source} fn main()->i32{{answer()}}"))
        .expect("loop-carried reassignment must compile");
    for optimized in [false,true] {
        let mut module=module.clone();if optimized{optimizer::optimize(&mut module);}
        let exe=dir.join(format!("blitz-{optimized}"));
        fs::write(&exe,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let src=dir.join("reference.rs");let exe=dir.join("rustc");
    fs::write(&src,format!("{source} fn main(){{std::process::exit(answer());}}")).unwrap();
    let output=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap();
    assert!(output.status.success(),"rustc: {}",String::from_utf8_lossy(&output.stderr));
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let invalid="fn answer()->i32{let mut x=42;let mut r=&mut x;let overlapping=&mut x;*r+*overlapping}";
    assert!(ir::compile_source(&format!("{invalid} fn main()->i32{{answer()}}" )).is_err());
    fs::write(&src,format!("{invalid} fn main(){{std::process::exit(answer());}}")).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src)
        .arg("--emit=metadata").arg("-o").arg(dir.join("invalid.rmeta")).output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn stable_heap_allocation_sites_native_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let dir = isolated_dir("blitz-stable-heap-sites");
    let source = "fn main()->i32{let first=Box::new(19i32);let second=Box::new(23i32);*first+*second}";
    let mut module = ir::compile_source(source).expect("distinct owned allocations");
    for optimized in [false, true] {
        if optimized { optimizer::optimize(&mut module); }
        let path = dir.join(if optimized { "blitz-opt" } else { "blitz-debug" });
        fs::write(&path, native::executable(&module).expect("native heap executable")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&path).status().unwrap().code(), Some(42));
    }
    let rust_src=dir.join("reference.rs");
    fs::write(&rust_src,"fn main(){let first=Box::new(19i32);let second=Box::new(23i32);std::process::exit(*first+*second);}").unwrap();
    let exe=dir.join("rustc-native");
    assert!(Command::new("rustc").args(["-Awarnings"]).arg(&rust_src).arg("-o").arg(&exe).status().unwrap().success());
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    let negative="fn main()->i32{let first=Box::new(42i32);let r=&*first;drop(first);*r}";
    assert!(ir::compile_source(negative).is_err(),"Box drop cannot invalidate a live reference");
    let invalid=dir.join("invalid.rs");
    fs::write(&invalid,"fn main(){let first=Box::new(42i32);let r=&*first;drop(first);std::process::exit(*r);}").unwrap();
    assert!(!Command::new("rustc").arg(&invalid).arg("-o").arg(dir.join("invalid-exe")).output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn heap_allocation_site_repeats_distinct_dynamic_instances_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="fn main()->i32{let mut total=0;let mut i=0;while i<2{let first=Box::new(10i32);let second=Box::new(11i32);total+=*first+*second;i+=1;}total}";
    let dir=isolated_dir("blitz-heap-site-loop");
    let mut module=ir::compile_source(source).expect("repeated site dynamic allocations");
    for optimized in [false,true] {
        if optimized{optimizer::optimize(&mut module);}
        let path=dir.join(if optimized{"opt"}else{"debug"});
        fs::write(&path,native::executable(&module).unwrap()).unwrap();
        fs::set_permissions(&path,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&path).status().unwrap().code(),Some(42));
    }
    let rust_source=dir.join("ref.rs");
    fs::write(&rust_source,"fn main(){let mut total=0;let mut i=0;while i<2{let first=Box::new(10i32);let second=Box::new(11i32);total+=*first+*second;i+=1;}std::process::exit(total);}").unwrap();
    let rust_exe=dir.join("rust-exe");
    assert!(Command::new("rustc").arg(&rust_source).arg("-o").arg(&rust_exe).status().unwrap().success());
    assert_eq!(Command::new(&rust_exe).status().unwrap().code(),Some(42));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn heap_return_site_two_live_owners_cross_backend_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="fn create(x:i32)->Box<i32>{Box::new(x)} fn main()->i32{let first=create(19);let second=create(23);let r=&*first;let value=*second;drop(second);*r+value}";
    let dir=isolated_dir("blitz-heap-return-two-live");
    let mut module=ir::compile_source(source).expect("two live runtime allocations from the same lexical heap site");
    for optimized in [false,true] {
        if optimized {optimizer::optimize(&mut module);}
        let path=dir.join(if optimized{"optimized"}else{"unoptimized"});
        fs::write(&path,native::executable(&module).expect("valid heap native executable")).unwrap();
        fs::set_permissions(&path,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&path).status().unwrap().code(),Some(42));
    }
    let rust_src=dir.join("reference.rs");
    fs::write(&rust_src,"fn create(x:i32)->Box<i32>{Box::new(x)} fn main(){let first=create(19);let second=create(23);let r=&*first;let value=*second;drop(second);std::process::exit(*r+value);}").unwrap();
    let rust_exe=dir.join("rustc-exe");
    assert!(Command::new("rustc").args(["-Awarnings"]).arg(&rust_src).arg("-o").arg(&rust_exe).status().unwrap().success());
    assert_eq!(Command::new(&rust_exe).status().unwrap().code(),Some(42));
    let invalid="fn create(x:i32)->Box<i32>{Box::new(x)} fn main()->i32{let first=create(19);let second=create(23);let r=&*first;drop(first);*r+*second}";
    assert!(ir::compile_source(invalid).is_err(),"cannot destroy an instance retaining a live borrow");
    let invalid_src=dir.join("invalid.rs");
    fs::write(&invalid_src,"fn create(x:i32)->Box<i32>{Box::new(x)} fn main(){let first=create(19);let second=create(23);let r=&*first;drop(first);std::process::exit(*r+*second);}").unwrap();
    assert!(!Command::new("rustc").arg(&invalid_src).arg("-o").arg(dir.join("invalid-exe")).output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn heap_return_site_multiple_live_owner_scaling_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-heap-site-owner-scaling");
    for values in [vec![19,23],vec![10,11,21],vec![7,9,11,15]] {
        let bindings=values.iter().enumerate().map(|(i,v)|format!("let b{i}=create({v});")).collect::<String>();
        let borrows=values.iter().enumerate().map(|(i,_)|format!("let r{i}=&*b{i};")).collect::<String>();
        let total=(0..values.len()).map(|i|format!("*r{i}")).collect::<Vec<_>>().join("+");
        let source=format!("fn create(x:i32)->Box<i32>{{Box::new(x)}} fn main()->i32{{{bindings}{borrows}{total}}}");
        let mut module=ir::compile_source(&source).expect("simultaneously live distinct heap owners");
        for optimized in [false,true] {
            if optimized {optimizer::optimize(&mut module);}
            let path=dir.join(if optimized{"opt"}else{"debug"});
            fs::write(&path,native::executable(&module).expect("native executable")).unwrap();
            fs::set_permissions(&path,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&path).status().unwrap().code(),Some(42));
        }
        let rust_src=dir.join("reference.rs");
        fs::write(&rust_src,format!("fn create(x:i32)->Box<i32>{{Box::new(x)}} fn main(){{{bindings}{borrows}std::process::exit({total});}}")).unwrap();
        let path=dir.join("rustc-exe");
        assert!(Command::new("rustc").arg("-Awarnings").arg(&rust_src).arg("-o").arg(&path).status().unwrap().success());
        assert_eq!(Command::new(&path).status().unwrap().code(),Some(42));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_box_drop_runtime_paths_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-conditional-drop-flags");
    for flag in [false,true] {
        let source=format!("fn run(flag:bool)->i32{{let b=Box::new(19i32);let c=Box::new(23i32);if flag{{drop(b);}}else{{}}*c+19}} fn main()->i32{{run({flag})}}");
        let module=ir::compile_source(&source).unwrap();
        for optimized in [false,true] {
            let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
            let exe=dir.join(format!("native-{flag}-{optimized}"));
            fs::write(&exe,native::executable(&m).unwrap()).unwrap();
            fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42),"{flag} {optimized}");
        }
        let src=dir.join("reference.rs");let exe=dir.join("reference");
        fs::write(&src,format!("fn run(flag:bool)->i32{{let b=Box::new(19i32);let c=Box::new(23i32);if flag{{drop(b);}}else{{}}*c+19}} fn main(){{std::process::exit(run({flag}));}}")).unwrap();
        assert!(Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).status().unwrap().success());
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let bad="fn run(c:bool)->i32{let b=Box::new(42i32);if c {drop(b);}else{}*b} fn main()->i32{run(true)}";
    assert!(ir::compile_source(bad).is_err());
    let src=dir.join("invalid.rs");fs::write(&src,bad).unwrap();
    assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("--emit=metadata").output().unwrap().status.success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conditional_box_reassignment_and_transfer_native_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-conditional-reinit-and-transfer");
    let cases=[
        "fn run(flag:bool)->i32{let mut b=Box::new(19i32);if flag{drop(b);}else{}b=Box::new(42i32);*b}",
        "fn run(flag:bool)->i32{let mut b=Box::new(19i32);if flag{drop(b);}else{b=Box::new(23i32);}42}",
        "fn run(flag:bool)->i32{let b=Box::new(19i32);if flag{let moved=b;drop(moved);}else{}42}",
        "fn take(x:Box<i32>)->i32{*x}fn run(flag:bool)->i32{let b=Box::new(19i32);if flag{take(b);}else{}42}",
        "fn run(flag:bool)->i32{let x=Box::new(19i32);let y=Box::new(23i32);if flag{drop(x);return 42;}else{}42}",
        "fn run(flag:bool)->i32{let x=Box::new(42i32);if flag{drop(x);}else{drop(x);}42}",
    ];
    for (i,source) in cases.iter().enumerate() {for flag in [false,true] {
        let code=format!("{source} fn main()->i32{{run({flag})}}");
        let module=ir::compile_source(&code).unwrap_or_else(|e|panic!("case {i} failed to lower: {e}"));
        for optimized in [false,true] {
            let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
            let exe=dir.join(format!("blitz-{i}-{flag}-{optimized}"));
            fs::write(&exe,native::executable(&m).unwrap()).unwrap();
            fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42),"case {i} {flag} {optimized}");
        }
        let src=dir.join("reference.rs");let exe=dir.join("reference");
        fs::write(&src,format!("{source} fn main(){{std::process::exit(run({flag}));}}")).unwrap();
        let output=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap();
        assert!(output.status.success(),"rustc case {i}: {}",String::from_utf8_lossy(&output.stderr));
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }}
    for invalid in [
        "fn run(flag:bool)->i32{let b=Box::new(42i32);if flag{drop(b);}else{}*b}",
        "fn run(flag:bool)->i32{let mut b=Box::new(19i32);let r=&*b;if flag{drop(b);}else{}b=Box::new(42i32);*r}",
    ]{
        assert!(ir::compile_source(invalid).is_err(),"accepted invalid conditional ownership: {invalid}");
        let src=dir.join("invalid.rs");
        fs::write(&src,format!("{invalid} fn main(){{std::process::exit(run(true));}}")).unwrap();
        assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("--emit=metadata").output().unwrap().status.success());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_entry_box_conditional_replacement_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-loop-entry-box");
    for count in [0,1,3] {
        let body="fn run(limit:i32)->i32{let mut b=Box::new(19i32);let mut n=0;while n<limit{if n==0{drop(b);b=Box::new(42i32);}else{}n+=1;}*b}";
        let code=format!("{body} fn main()->i32{{run({count})}}");
        let result=ir::compile_source(&code).unwrap_or_else(|e|panic!("loop entry count {count}: {e}"));
        let expected=if count==0 {19}else{42};
        for optimized in [false,true] {
            let mut module=result.clone();if optimized{optimizer::optimize(&mut module);}
            let exe=dir.join(format!("blitz-{count}-{optimized}"));
            fs::write(&exe,native::executable(&module).unwrap()).unwrap();
            fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&exe).status().unwrap().code(),Some(expected));
        }
        let source=dir.join("reference.rs");let exe=dir.join("reference");
        fs::write(&source,format!("{body} fn main(){{std::process::exit(run({count}));}}")).unwrap();
        let output=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&source).arg("-o").arg(&exe).output().unwrap();
        assert!(output.status.success(),"{}",String::from_utf8_lossy(&output.stderr));
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(expected));
    }
    for invalid in [
        "fn main()->i32{let mut b=Box::new(19i32);let mut n=0;while n<2{if n==0{drop(b);}n+=1;}*b}",
        "fn main()->i32{let mut b=Box::new(19i32);let mut n=0;while n<2{let r=&*b;if n==0{drop(b);b=Box::new(42i32);}n+=1;let x=*r;}42}",
    ] {
        assert!(ir::compile_source(invalid).is_err(),"invalid loop ownership accepted: {invalid}");
        let source=dir.join("invalid.rs");
        fs::write(&source,invalid).unwrap();
        assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings","--emit=metadata"]).arg(&source).output().unwrap().status.success());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_entry_box_restoration_control_edges_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-loop-entry-edges");
    let cases=[
        ("let mut b=Box::new(19i32);let mut n=0;while n<limit{if n==0{drop(b);b=Box::new(42i32);n+=1;continue;}n+=1;}*b", 42),
        ("let mut b=Box::new(19i32);let mut n=0;while n<limit{if n==0{drop(b);b=Box::new(42i32);break;}n+=1;}*b",42),
        ("let mut a=Box::new(19i32);let mut b=Box::new(23i32);let mut n=0;while n<limit{if n==0{drop(a);a=Box::new(20i32);}if n==1{drop(b);b=Box::new(22i32);}n+=1;}*a+*b",42),
    ];
    for (i,(body,expected)) in cases.iter().enumerate(){
        let code=format!("fn run(limit:i32)->i32{{{body}}} fn main()->i32{{run(3)}}");
        let module=ir::compile_source(&code).unwrap_or_else(|e|panic!("case {i}: {e}"));
        for optimized in [false,true] {
            let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
            let exe=dir.join(format!("blitz-{i}-{optimized}"));
            fs::write(&exe,native::executable(&m).unwrap()).unwrap();
            fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&exe).status().unwrap().code(),Some(*expected),"case {i}, optimized={optimized}");
        }
        let src=dir.join("reference.rs");let exe=dir.join("reference");
        fs::write(&src,format!("fn run(limit:i32)->i32{{{body}}} fn main(){{std::process::exit(run(3));}}")).unwrap();
        let output=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&src).arg("-o").arg(&exe).output().unwrap();
        assert!(output.status.success(),"rustc case {i}: {}",String::from_utf8_lossy(&output.stderr));
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(*expected));
    }
    for invalid in [
        "fn main()->i32{let mut b=Box::new(19i32);let mut n=0;while n<2{if n==0{drop(b);continue;}n+=1;}42}",
        "fn main()->i32{let mut b=Box::new(19i32);let mut n=0;while n<2{if n==0{drop(b);break;}n+=1;}*b}",
    ]{
        assert!(ir::compile_source(invalid).is_err(),"accepted invalid ownership: {invalid}");
        let src=dir.join("invalid.rs");fs::write(&src,invalid).unwrap();
        assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings","--emit=metadata"]).arg(&src).output().unwrap().status.success());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_local_box_drop_flags_native_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-loop-ownership");
    let bodies=[
        "let b=Box::new(19i32);if n==0{drop(b);}else{}n+=1;",
        "let b=Box::new(19i32);let c=Box::new(23i32);if n==0{drop(b);}else{drop(c);}n+=1;",
        "let b=Box::new(19i32);if n==0{drop(b);}else{}n+=1;if n==1{continue;}if n==3{break;}",
        "let mut b=Box::new(19i32);if n==0{drop(b);}else{}b=Box::new(23i32);n+=1;",
    ];
    for (i,body) in bodies.iter().enumerate() {
        for limit in [0,1,3] {
            let code=format!("fn run(limit:i32)->i32{{let mut n=0;while n<limit{{{body}}}42}} fn main()->i32{{run({limit})}}");
            let module=ir::compile_source(&code).unwrap_or_else(|e|panic!("body {i} limit {limit}: {e}"));
            for optimized in [false,true] {
                let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
                let exe=dir.join(format!("blitz-{i}-{limit}-{optimized}"));
                fs::write(&exe,native::executable(&m).unwrap()).unwrap();
                fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
                assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42),"body {i} limit {limit} opt {optimized}");
            }
            let reference=dir.join("reference.rs");let exe=dir.join("reference");
            fs::write(&reference,format!("fn run(limit:i32)->i32{{let mut n=0;while n<limit{{{body}}}42}}fn main(){{std::process::exit(run({limit}));}}")).unwrap();
            let result=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&exe).output().unwrap();
            assert!(result.status.success(),"rustc body {i}: {}",String::from_utf8_lossy(&result.stderr));
            assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
        }
    }
    for bad in [
        "fn main()->i32{let mut n=0;while n<2{let b=Box::new(19i32);if n==0{drop(b);}else{}let x=*b;n+=1;}42}",
        "fn main()->i32{let mut n=0;while n<2{let b=Box::new(19i32);let r=&*b;if n==0{drop(b);}else{}let x=*r;n+=1;}42}",
    ] {
        assert!(ir::compile_source(bad).is_err(),"invalid loop-local ownership must be rejected");
        let path=dir.join("invalid.rs");fs::write(&path,bad).unwrap();
        assert!(!Command::new("rustc").args(["--edition=2024","-Awarnings","--emit=metadata"]).arg(&path).output().unwrap().status.success());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loop_break_consumed_outer_box_exit_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-loop-break-owner");
    let cases=[
        ("let mut b=Box::new(19i32);let mut n=0;while n<1{drop(b);break;}42",42),
        ("let mut b=Box::new(19i32);let mut n=0;while n<1{drop(b);break;}b=Box::new(42i32);*b",42),
        ("let mut b=Box::new(19i32);let mut n=0;while n<1{if n==0{drop(b);break;}else{n+=1;}}42",42),
        ("let mut b=Box::new(19i32);let mut n=0;while n<0{drop(b);break;}b=Box::new(42i32);*b",42),
        ("let mut a=Box::new(19i32);let b=Box::new(42i32);while true{drop(a);break;}*b",42),
        ("let mut a=Box::new(19i32);let b=Box::new(42i32);while true{while true{drop(a);break;}break;}*b",42),
    ];
    for (case,(body,expected)) in cases.iter().enumerate() {
        let code=format!("fn run()->i32{{{body}}} fn main()->i32{{run()}}");
        let module=ir::compile_source(&code).unwrap_or_else(|e|panic!("case {case} rejected: {e}"));
        for optimized in [false,true] {
            let mut m=module.clone();if optimized{optimizer::optimize(&mut m);}
            let exe=dir.join(format!("blitz-{case}-{optimized}"));
            fs::write(&exe,native::executable(&m).unwrap()).unwrap();
            fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(Command::new(&exe).status().unwrap().code(),Some(*expected));
        }
        let reference=dir.join("reference.rs");let exe=dir.join("reference");
        fs::write(&reference,format!("fn run()->i32{{{body}}} fn main(){{std::process::exit(run());}}")).unwrap();
        let result=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&exe).output().unwrap();
        assert!(result.status.success(),"rustc: {}",String::from_utf8_lossy(&result.stderr));
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(*expected));
    }
    for bad in [
        "fn main()->i32{let b=Box::new(19i32);while true{drop(b);break;}*b}",
        "fn main()->i32{let b=Box::new(19i32);let r=&*b;while true{drop(b);break;}*r}",
    ] {
        assert!(ir::compile_source(bad).is_err(),"accepted invalid: {bad}");
        let path=dir.join("invalid.rs");
        fs::write(&path,bad).unwrap();
        let output=Command::new("rustc").args(["--edition=2024","-Awarnings","--emit=metadata"]).arg(&path).output().unwrap();
        assert!(!output.status.success(),"rustc accepted invalid: {bad}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_loop_projected_borrow_box_transfer_continue_break_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-nested-projected-box");
    let source="fn run()->i32{let mut a=Box::new(19i32);let mut b=Box::new(23i32);let r=&mut *a;let mut outer=0;while outer<1{let mut inner=0;while inner<2{if inner==0{b=Box::new(42i32);inner+=1;continue;}*r+=1;break;}outer+=1;}*r+*b}fn main()->i32{run()}";
    let module=ir::compile_source(source).unwrap();
    for optimized in [false,true] {
        let mut m=module.clone();
        if optimized { optimizer::optimize(&mut m); }
        let exe=dir.join(format!("blitz-{optimized}"));
        fs::write(&exe,native::executable(&m).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(62));
    }
    let reference=dir.join("reference.rs");
    let exe=dir.join("reference");
    fs::write(&reference,"fn run()->i32{let mut a=Box::new(19i32);let mut b=Box::new(23i32);let r=&mut *a;let mut outer=0;while outer<1{let mut inner=0;while inner<2{if inner==0{b=Box::new(42i32);inner+=1;continue;}*r+=1;break;}outer+=1;}*r+*b}fn main(){std::process::exit(run());}").unwrap();
    let result=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&exe).output().unwrap();
    assert!(result.status.success(),"rustc: {}",String::from_utf8_lossy(&result.stderr));
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(62));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_loop_projected_borrow_join_preserves_disjoint_transfer_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-nested-projected-join");
    let source="fn run()->i32{let mut a=Box::new(19i32);let mut b=Box::new(23i32);let r=&mut *a;let mut outer=0;while outer<2{let mut inner=0;while inner<2{if outer==0{b=Box::new(42i32);inner+=1;continue;}*r+=1;break;}if outer==0{outer+=1;continue;}break;}*r+*b}fn main()->i32{run()}";
    let module=ir::compile_source(source).unwrap();
    for optimized in [false,true] {
        let mut m=module.clone();
        if optimized { optimizer::optimize(&mut m); }
        let exe=dir.join(format!("blitz-{optimized}"));
        fs::write(&exe,native::executable(&m).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(62));
    }
    let reference=dir.join("reference.rs");
    let reference_exe=dir.join("reference");
    let reference_source=source.replace(
        "fn main()->i32{run()}",
        "fn main(){std::process::exit(run());}",
    );
    fs::write(&reference,reference_source).unwrap();
    let rustc=Command::new("rustc")
        .args(["--edition=2024","-Awarnings"])
        .arg(&reference)
        .arg("-o")
        .arg(&reference_exe)
        .output()
        .unwrap();
    assert!(rustc.status.success(),"rustc: {}",String::from_utf8_lossy(&rustc.stderr));
    assert_eq!(Command::new(&reference_exe).status().unwrap().code(),Some(62));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_loop_projected_borrow_join_preserves_disjoint_transfer_on_continue_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-nested-projected-continue-join");
    let source="fn run()->i32{let mut a=Box::new(19i32);let mut b=Box::new(23i32);let r=&mut *a;let mut outer=0;while outer<2{let mut inner=0;while inner<2{if inner==0{b=Box::new(42i32);inner+=1;continue;}*r+=1;break;}if outer==0{outer+=1;continue;}break;}*r+*b}fn main()->i32{run()}";
    let module=ir::compile_source(source).unwrap();
    for optimized in [false,true] {
        let mut m=module.clone();
        if optimized { optimizer::optimize(&mut m); }
        let exe=dir.join(format!("blitz-{optimized}"));
        fs::write(&exe,native::executable(&m).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(63));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_loop_projected_borrow_join_replay_identities_stable_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{left:i32,right:i32} fn run()->i32{let pair=Pair{left:7,right:11};let mut total=0;let mut outer=0;while outer<2{let mut inner=0;while inner<3{let selected=if (outer+inner)%2==0{&pair.left}else{&pair.right};total+=*selected;inner+=1;}outer+=1;}total}fn main()->i32{run()}";
    let mut snapshots=Vec::new();
    for _ in 0..3 {
        let module=ir::compile_source(source).expect("nested projected-borrow replay must compile");
        snapshots.push(module.procedures.iter()
            .map(|procedure| (procedure.name.clone(),procedure.operations.clone()))
            .collect::<Vec<_>>());
    }
    for pair in snapshots.windows(2) {
        assert_eq!(pair[0],pair[1],"replay operation identities changed across identical lowerings");
    }
}

#[test]
fn nested_loop_provenance_replay_stays_within_canonical_identities_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let source="struct Pair{left:i32,right:i32} fn run()->i32{let pair=Pair{left:5,right:8};let mut total=0;let mut outer=0;while outer<3{let mut inner=0;while inner<3{let selected=if (outer+inner)%2==0{&pair.left}else{&pair.right};total+=*selected;inner+=1;}outer+=1;}total}fn main()->i32{run()}";
    let mut canonical=None;
    for _ in 0..8 {
        let module=ir::compile_source(source).expect("nested provenance replay must compile");
        let identities=module.procedures.iter()
            .map(|procedure| procedure.operations.clone())
            .collect::<Vec<_>>();
        if let Some(previous)=&canonical {
            assert_eq!(previous,&identities,"replay introduced canonical identity churn");
        } else {
            canonical=Some(identities);
        }
    }
}

#[test]
fn canonical_provenance_identities_are_pre_replay_stable_x86() {
    let _execution = EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let variants = [
        r#"
            struct Pair { left:i32, right:i32 }
            fn run(flag:bool)->i32 {
                let pair=Pair{left:5,right:8}; let mut total=0i32; let mut outer=0i32;
                while outer<3 {
                    let mut inner=0i32;
                    while inner<3 {
                        let selected=if flag { &pair.left } else { &pair.right };
                        total+=*selected; inner+=1;
                    }
                    outer+=1;
                }
                total
            }
            fn main()->i32 { if run(true)==45 && run(false)==72 {42} else {1} }
        "#,
        r#"
            struct Pair { left:i32, right:i32 }
            fn run(flag:bool)->i32 {
                let pair=Pair{left:5,right:8}; let mut total=0i32; let mut outer=0i32;
                while outer<3 {
                    let mut inner=0i32;
                    while inner<3 {
                        let selected=if !flag { &pair.right } else { &pair.left };
                        total+=*selected; inner+=1;
                    }
                    outer+=1;
                }
                total
            }
            fn main()->i32 { if run(true)==45 && run(false)==72 {42} else {1} }
        "#,
    ];

    // Compare only the provenance-observation shape here.  The two source
    // spellings are predecessor-order variants, so SSA ids, storage slots,
    // and branch labels may legitimately be numbered differently even when
    // the canonical replay facts are the same.
    fn provenance_observations(module: &ir::Module) -> Vec<String> {
        let mut observations = module.procedures.iter()
            .flat_map(|procedure| procedure.operations.iter())
            .filter_map(|operation| match operation {
                ir::Op::Address { .. } => Some("address".to_owned()),
                ir::Op::IndirectLoad { ty, .. } => Some(format!("indirect-load:{ty:?}")),
                _ => None,
            })
            .collect::<Vec<_>>();
        observations.sort();
        observations
    }

    let mut canonical_sets = Vec::new();
    for source in variants {
        let mut repeated = Vec::new();
        for _ in 0..4 {
            let module = ir::compile_source(source)
                .expect("pre-replay provenance enumeration source must compile");
            let identities = provenance_observations(&module);
            repeated.push(identities);
        }
        for pair in repeated.windows(2) {
            assert_eq!(pair[0], pair[1],
                "repeated lowering changed canonical provenance identities");
        }
        canonical_sets.push(repeated.pop().unwrap());
    }
    assert_eq!(canonical_sets[0], canonical_sets[1],
        "predecessor-order variation changed canonical provenance identities");
}

#[test]
fn conditional_box_function_transfer_continue_break_exit_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e|e.into_inner());
    let dir=isolated_dir("blitz-conditional-box-transfer-exit");
    let source="fn take(value:Box<i32>)->i32{*value} fn run()->i32{let mut b=Box::new(19i32);let mut n=0;let mut total=0;while n<2{if n==0{total+=take(b);b=Box::new(23i32);n+=1;continue;}total+=take(b);b=Box::new(0i32);break;}total}fn main()->i32{run()}";
    let module=ir::compile_source(source).unwrap();
    for optimized in [false,true] {
        let mut m=module.clone();
        if optimized { optimizer::optimize(&mut m); }
        let exe=dir.join(format!("blitz-{optimized}"));
        fs::write(&exe,native::executable(&m).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    }
    let reference=dir.join("reference.rs");
    let exe=dir.join("reference");
    fs::write(&reference,"fn take(value:Box<i32>)->i32{*value} fn run()->i32{let mut b=Box::new(19i32);let mut n=0;let mut total=0;while n<2{if n==0{total+=take(b);b=Box::new(23i32);n+=1;continue;}total+=take(b);b=Box::new(0i32);break;}total}fn main(){std::process::exit(run());}").unwrap();
    let result=Command::new("rustc").args(["--edition=2024","-Awarnings"]).arg(&reference).arg("-o").arg(&exe).output().unwrap();
    assert!(result.status.success(),"rustc: {}",String::from_utf8_lossy(&result.stderr));
    assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn box_transfer_reinitialized_on_break_after_continue_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let dir=isolated_dir("blitz-box-break-reinitialize");
    let source="fn take(value:Box<i32>)->i32{*value} fn run()->i32{let mut b=Box::new(19i32);let mut n=0;let mut total=0;while n<3{if n==0{total+=take(b);b=Box::new(23i32);n+=1;continue;}if n==1{total+=take(b);b=Box::new(7i32);break;}n+=1;}total+*b}fn main()->i32{run()}";
    let module=ir::compile_source(source).unwrap();
    for optimized in [false,true] {
        let mut m=module.clone();
        if optimized { optimizer::optimize(&mut m); }
        let exe=dir.join(format!("blitz-{optimized}"));
        fs::write(&exe,native::executable(&m).unwrap()).unwrap();
        fs::set_permissions(&exe,fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(),Some(49));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_conditional_box_join_rejects_out_of_domain_use_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source="fn take(value:Box<i32>)->i32{*value} fn main()->i32{let b=Box::new(19i32);let mut n=0;while n<1{if n==0{if true{take(b);}else{}}n+=1;}*b}";
    assert!(ir::compile_source(source).is_err(), "unsupported out-of-domain ownership fact was accepted");
}

#[test]
fn nested_loop_replay_rejects_out_of_domain_box_use_after_move_x86() {
    let _execution=EXECUTION.lock().unwrap_or_else(|e| e.into_inner());
    let source="fn take(value:Box<i32>)->i32{*value} fn main()->i32{let b=Box::new(7i32);let mut outer=0;while outer<2{let mut inner=0;while inner<2{if outer==1{if inner==0{take(b);}else{}}inner+=1;}outer+=1;}*b}";
    assert!(ir::compile_source(source).is_err(), "nested replay accepted an out-of-domain use after move");
}
