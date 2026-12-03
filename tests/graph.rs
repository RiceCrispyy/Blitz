use std::{fs,process::Command};
#[test]
fn selective_rebuild(){
 let dir=std::env::temp_dir().join(format!("blitz-graph-test-{}",std::process::id())); let _=fs::remove_dir_all(&dir);fs::create_dir(&dir).unwrap();
 for (name,body) in [("Blitzfile","lib base base.rs\nlib middle middle.rs base\nlib other other.rs\nbin app main.rs middle other\n"),("base.rs","pub fn value()->i32 {10}"),("middle.rs","pub fn value()->i32 {base::value()+1}"),("other.rs","pub fn value()->i32 {2}"),("main.rs","fn main(){println!(\"{}\",middle::value()+other::value());}")]{fs::write(dir.join(name),body).unwrap();}
 let run=||{let o=Command::new(env!("CARGO_BIN_EXE_blitz")).arg("graph").arg(dir.join("Blitzfile")).output().unwrap();assert!(o.status.success(),"{}",String::from_utf8_lossy(&o.stderr));let p=String::from_utf8(o.stdout).unwrap();let result=Command::new(p.trim()).output().unwrap();assert!(result.status.success());(String::from_utf8(o.stderr).unwrap(),String::from_utf8(result.stdout).unwrap())};
 let (log,value)=run();assert_eq!(log.matches(": compile").count(),4);assert_eq!(value.trim(),"13");
 assert_eq!(run().0.matches(": cached").count(),4);
 fs::write(dir.join("main.rs"),"fn main(){println!(\"{}\",middle::value()+other::value()+1);}").unwrap();let(log,value)=run();assert_eq!(log.matches(": cached").count(),3);assert!(log.contains("app: compile"));assert_eq!(value.trim(),"14");
 fs::write(dir.join("base.rs"),"pub fn value()->i32 {20}").unwrap();let(log,value)=run();assert!(log.contains("base: compile")&&log.contains("middle: compile")&&log.contains("app: compile")&&log.contains("other: cached"));assert_eq!(value.trim(),"24");
 fs::write(dir.join("Blitzfile"),"lib a base.rs b\nlib b middle.rs a\n").unwrap();let o=Command::new(env!("CARGO_BIN_EXE_blitz")).arg("graph").arg(dir.join("Blitzfile")).output().unwrap();assert!(!o.status.success());assert!(String::from_utf8_lossy(&o.stderr).contains("cycle"));fs::remove_dir_all(dir).unwrap();
}

#[test]
fn parallel_and_serial_share_cache(){
 let dir=std::env::temp_dir().join(format!("blitz-parallel-test-{}",std::process::id())); let _=fs::remove_dir_all(&dir);fs::create_dir(&dir).unwrap();
 for (name,body) in [("Blitzfile","lib a a.rs\nlib b b.rs\nbin app main.rs a b\n"),("a.rs","pub fn value()->i32 {3}"),("b.rs","pub fn value()->i32 {4}"),("main.rs","fn main(){println!(\"{}\",a::value()+b::value());}")]{fs::write(dir.join(name),body).unwrap();}
 let run=|jobs:&str|Command::new(env!("CARGO_BIN_EXE_blitz")).arg("graph").arg(dir.join("Blitzfile")).args(["--jobs",jobs]).output().unwrap();
 let first=run("2");assert!(first.status.success(),"{}",String::from_utf8_lossy(&first.stderr));assert_eq!(String::from_utf8_lossy(&first.stderr).matches(": compile").count(),3);
 let second=run("1");assert!(second.status.success());assert_eq!(String::from_utf8_lossy(&second.stderr).matches(": cached").count(),3);assert_eq!(first.stdout,second.stdout);
 let output=Command::new(String::from_utf8(second.stdout).unwrap().trim()).output().unwrap();assert_eq!(output.stdout,b"7\n");assert!(!run("0").status.success());
 fs::write(dir.join("a.rs"),"invalid rust").unwrap();assert!(!run("2").status.success());fs::remove_dir_all(dir).unwrap();
}
