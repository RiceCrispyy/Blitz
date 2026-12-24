use std::{fs,process::Command};
const BLITZ:&str=env!("CARGO_BIN_EXE_blitz");
#[test]
fn cli_lowers_forward_calls() {
    let dir=std::env::temp_dir().join(format!("blitz-ir-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let source=dir.join("main.rs");
    fs::write(&source,"fn main()->i32 { twice(21) } fn twice(x:i32)->i32{x*2}").unwrap();
    let result=Command::new(BLITZ).args(["ir"]).arg(&source).output().unwrap();
    assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
    let text=String::from_utf8_lossy(&result.stdout);
    assert!(text.contains("Binary"));
    assert!(text.contains("Call"));
    assert!(text.contains("Return"));
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn cli_reports_semantic_error() {
    let dir=std::env::temp_dir().join(format!("blitz-ir-bad-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let source=dir.join("bad.rs");
    fs::write(&source,"fn main()->i32 { missing(3) }").unwrap();
    let result=Command::new(BLITZ).arg("ir").arg(&source).output().unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("unknown function 'missing'"));
    fs::remove_dir_all(dir).unwrap();
}
