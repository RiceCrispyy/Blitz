#![cfg(all(target_os="linux",target_arch="x86_64"))]
use blitz::{ir,native,arm_codegen,arm64,optimizer};
use std::{fs,process::Command,os::unix::fs::PermissionsExt};
#[test]
fn compound_differential(){
 let dir=std::env::temp_dir().join(format!("blitz-compound-{}",std::process::id()));fs::create_dir_all(&dir).unwrap();
 for ty in ["i32","u32","i64","u64","usize"] {
  for (op,expected) in [("+=",14),("-=",10),("*=",24),("/=",6),("%=",0),("&=",0),("|=",14),("^=",14),("<<=",48),(">>=",3)] {
   for (setup,place) in [(format!("let mut x=12{ty};"),"x"),(format!("let mut x=R{{v:12{ty}}};"),"x.v"),(format!("let mut x=[1{ty},12{ty}];"),"x[1]"),(format!("let mut x=[1{ty},12{ty}];let i=1usize;"),"x[i]")] {
    let body=format!("{setup}{place} {op} 2{ty}; if {place} == {expected}{ty} {{42}} else {{1}}");
    let prefix=format!("struct R{{v:{ty}}}");let source=format!("{prefix} fn main()->i32{{{body}}}");
    let mut m=ir::compile_source(&source).unwrap();
    for opt in [false,true]{if opt{optimizer::optimize(&mut m);}assert_eq!(arm64::Cpu::default().run(&arm_codegen::compile(&m).unwrap(),10000),Ok(42),"{source}");let p=dir.join("native");fs::write(&p,native::executable(&m).unwrap()).unwrap();fs::set_permissions(&p,fs::Permissions::from_mode(0o700)).unwrap();assert_eq!(Command::new(&p).status().unwrap().code(),Some(42),"{source}");}
    let p=dir.join("ref.rs");fs::write(&p,format!("{prefix} fn main(){{let result={{ {body} }};std::process::exit(result);}}")).unwrap();let exe=dir.join("reference");assert!(Command::new("rustc").args(["-Awarnings"]).arg(&p).arg("-o").arg(&exe).status().unwrap().success());assert_eq!(Command::new(&exe).status().unwrap().code(),Some(42));
   }
  }
 }
 fs::remove_dir_all(dir).unwrap();
}
#[test]
fn compound_rejections_and_single_index(){
 for s in ["fn f(){let x=1;x+=2;}","fn f(){let mut x=1i32;x+=2u64;}","fn f(){let x=[1];x[0]+=2;}","fn f(){let mut x=[1];x[2]+=2;}"]{assert!(ir::compile_source(s).is_err(),"{s}");}
 let m=ir::compile_source("fn idx()->usize{1usize} fn f()->i32{let mut a=[1,2];a[idx()]+=3;a[1]}").unwrap();assert_eq!(m.procedures[1].operations.iter().filter(|o|matches!(o,ir::Op::Call{name,..} if name=="idx")).count(),1);
}
