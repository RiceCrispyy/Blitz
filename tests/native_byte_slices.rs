//! Differential acceptance of the Linux packed-byte object ABI.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
use std::{fs, os::unix::process::ExitStatusExt, path::{Path, PathBuf}, process::{Command, Output}};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("blitz-byte-slices-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn native_object(root: &Path, src: &str, label: &str) -> (Output, PathBuf) {
    let source = root.join(format!("{label}.rs"));
    let object = root.join(format!("{label}.o"));
    fs::write(&source, src).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .arg("native").arg(&source).arg("--emit").arg("object").arg("-o").arg(&object)
        .env("PATH", "/nonexistent").env("RUSTC", "/nonexistent").env("CARGO", "/nonexistent")
        .output().unwrap();
    (result, object)
}

#[test]
fn packed_byte_storage_is_exact_and_bounds_are_checked() {
    let root = Scratch::new();
    let program = r#"
        fn byte_count(buf:&[u8])->usize { buf.len() }
        fn load(buf:&[u8], index:usize)->u8 { buf[index] }
        fn store(buf:&mut [u8], index:usize, value:u8) { buf[index] = value; }
        fn mixed(a:usize,b:usize,c:usize,d:usize,e:usize,buf:&mut [u8],index:usize,value:u8)->usize {
            buf[index] = value;
            a+b+c+d+e+buf.len()+(buf[index] as usize)
        }
        fn rhs()->u8 { eprint!("rhs"); 42u8 }
        fn store_rhs(buf:&mut [u8], index:usize) { buf[index]=rhs(); }
    "#;
    let (out, obj) = native_object(&root.0, program, "slice");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let harness = root.0.join("harness.c");
    let binary = root.0.join("test");
    fs::write(&harness, r#"
        #include <assert.h>
        #include <stdint.h>
        #include <stddef.h>
        #include <string.h>
        extern size_t byte_count(const uint8_t *, size_t);
        extern uint8_t load(const uint8_t *, size_t, size_t);
        extern void store(uint8_t *, size_t, size_t, uint8_t);
        extern size_t mixed(size_t,size_t,size_t,size_t,size_t,uint8_t *,size_t,size_t,uint8_t);
        extern void store_rhs(uint8_t *, size_t, size_t);

        int main(int argc, char **argv) {
            uint8_t bytes[]={0xaa,5,17,9,0xbb};
            uint8_t *data=bytes+1;
            if (argc==2) {
                if (!strcmp(argv[1],"end")) (void)load(data,3,3);
                if (!strcmp(argv[1],"wide")) (void)load(data,3,SIZE_MAX);
                if (!strcmp(argv[1],"empty")) (void)load(data,0,0);
                if (!strcmp(argv[1],"write")) store(data,3,3,8);
                if (!strcmp(argv[1],"null")) (void)byte_count(0,1);
                if (!strcmp(argv[1],"overflow")) (void)byte_count((uint8_t *) UINTPTR_MAX,1);
                if (!strcmp(argv[1],"oversize")) (void)byte_count(data,SIZE_MAX);
                if (!strcmp(argv[1],"rhs")) store_rhs(data,3,3);
                return 99;
            }
            assert(byte_count(0,0)==0);
            assert(byte_count(data,3)==3);
            assert(load(data,3,0)==5 && load(data,3,1)==17 && load(data,3,2)==9);
            store(data,3,1,42);
            assert(mixed(1,2,3,4,5,data,3,2,230)==248);
            const uint8_t want[]={0xaa,5,42,230,0xbb};
            assert(memcmp(bytes,want,sizeof bytes)==0);
            return 0;
        }
    "#).unwrap();
    let link = Command::new("cc").args(["-std=c17","-O2","-Wall","-Wextra","-Werror"])
        .arg(&harness).arg(&obj).arg("-o").arg(&binary).output().unwrap();
    assert!(link.status.success(), "{}", String::from_utf8_lossy(&link.stderr));
    assert!(Command::new(&binary).status().unwrap().success());
    for mode in ["end", "wide", "empty", "write", "null", "overflow", "oversize", "rhs"] {
        let result = Command::new(&binary).arg(mode).output().unwrap();
        assert_eq!(result.status.signal(), Some(4), "{mode}: {result:?}");
        assert_eq!(result.stderr, if mode == "rhs" { &b"rhs"[..] } else { &b""[..] });
    }
}

#[test]
fn unsupported_slice_uses_fail_closed() {
    let root = std::env::temp_dir().join(format!("blitz-byte-slices-negative-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let root = Scratch(root);
    for (i, (source, detail)) in [
        ("fn f(a:&[u8]){a[0]=2u8;}", "cannot write through a shared"),
        ("fn f(a:&mut [u8],i:i32)->u8{a[i]}", "conflicting inferred"),
        ("fn f(a:&mut [u8])->u8{a[1][2]}", "single usize index"),
        ("fn f(a:&mut [u8])->usize{a as usize}", "escaping reference"),
        ("fn f(a:&mut [u8]){let p=&mut a[0];}", "escaping reference"),
        ("fn f(a:&mut [u8])->u8{let a=3u8;a}", "shadowing"),
        ("fn f(a:&mut [u8])->&u8{&a[0]}", "reference result"),
        ("fn f(a:&mut [u8])->u8{a[0]} fn c(p:usize,n:usize)->u8{f(p,n)}", "passing packed slice arguments"),
    ].into_iter().enumerate() {
        let (result, output) = native_object(&root.0, source, &i.to_string());
        assert_eq!(result.status.code(), Some(1), "{source}: {result:?}");
        assert!(String::from_utf8_lossy(&result.stderr).contains(detail), "{source}: {result:?}");
        assert!(!output.exists(), "{source}");
    }
}

#[test]
fn iter_mut_borrow_ends_at_each_edge_and_parent_is_reusable() {
    let root = std::env::temp_dir().join(format!("blitz-byte-iterate-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let root = Scratch(root);
    let program = r#"
        fn iterate(a:&mut [u8], b:&mut [u8])->usize {
            let mut counter = 0usize;
            for item in a.iter_mut() {
                if *item == 0u8 { continue; }
                if *item == 9u8 { break; }
                *item += 1u8;
                for other in b.iter_mut() {
                    if *other == 1u8 { continue; }
                    *other += 2u8;
                    break;
                }
                counter += 1usize;
            }
            if a.len() > 0usize { a[0usize] = counter as u8; }
            counter
        }
        fn early(a:&mut [u8])->u8 {
            for item in a.iter_mut() { return *item; }
            99u8
        }
    "#;
    let (out, object) = native_object(&root.0, program, "iteration");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let harness = root.0.join("harness.c");
    let binary = root.0.join("test");
    fs::write(&harness, r#"
        #include <assert.h>
        #include <stdint.h>
        #include <stddef.h>
        #include <string.h>
        extern size_t iterate(uint8_t*,size_t,uint8_t*,size_t);
        extern uint8_t early(uint8_t*,size_t);
        int main(void) {
            uint8_t a[]={0xaa,0,1,2,9,20,0xbb};
            uint8_t b[]={0xcc,1,2,1,0,0xdd};
            assert(iterate(a+1,0,b+1,4)==0);
            assert(early(a+1,0)==99 && early(a+3,4)==2);
            assert(iterate(a+1,5,b+1,4)==2);
            const uint8_t want_a[]={0xaa,2,2,3,9,20,0xbb};
            const uint8_t want_b[]={0xcc,1,6,1,0,0xdd};
            assert(memcmp(a,want_a,sizeof a)==0 && memcmp(b,want_b,sizeof b)==0);
            return 0;
        }
    "#).unwrap();
    let link = Command::new("cc").args(["-std=c17","-Wall","-Wextra","-Werror"])
        .arg(harness).arg(object).arg("-o").arg(&binary).output().unwrap();
    assert!(link.status.success(), "{}", String::from_utf8_lossy(&link.stderr));
    assert!(Command::new(binary).status().unwrap().success());
}

#[test]
fn iter_mut_keeps_its_exclusive_slice_loan_and_cannot_escape() {
    let root = std::env::temp_dir().join(format!("blitz-byte-iterate-negative-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let root = Scratch(root);
    for (i, (source, detail)) in [
        ("fn f(a:&mut [u8]){for element in a.iter_mut(){a[0]=1u8;*element=2u8;}}", "iter_mut borrow is active"),
        ("fn f(a:&mut [u8]){for element in a.iter_mut(){let b=a.len();}}", "iter_mut borrow is active"),
        ("fn f(a:&mut [u8]){for element in a.iter_mut(){*element=a[0];}}", "iter_mut borrow is active"),
        ("fn f(a:&mut [u8]){for e in a.iter_mut(){for other in a.iter_mut(){*other=2u8;}}}", "iter_mut borrow is active"),
        ("fn f(a:&mut [u8]){for element in a.iter_mut(){let other=element;}}", "cannot escape or be reborrowed"),
        ("fn f(a:&mut [u8]){for element in a.iter_mut(){let other=&*element;}}", "cannot escape or be reborrowed"),
        ("fn f(a:&[u8]){for element in a.iter_mut(){}}", "requires a mutable packed byte slice"),
        ("fn f(a:&mut [u8]){for element in a.iter_mut(){let element=1u8;}}", "shadowing a slice iterator element"),
        ("fn f(a:&mut [u8]){for element in a.iter_mut(){*element=1u8;}let x=*element;}", "unknown local reference"),
        ("fn f(a:&mut [u8]){let mut item=[7u8];for item in a.iter_mut(){item[0]=42u8;}}", "cannot escape or be reborrowed"),
        ("fn f(a:&mut [u8]){let item=[7u8];for item in a.iter_mut(){*item=item[0];}}", "cannot escape or be reborrowed"),
        ("fn item()->u8{42u8} fn f(a:&mut [u8]){for item in a.iter_mut(){*item=item();}}", "cannot escape or be reborrowed"),
        ("fn slot(x:u8)->u8{x} fn f(slot:&mut [u8])->u8{slot(4u8)}", "escaping reference"),
    ].into_iter().enumerate() {
        let (result, output) = native_object(&root.0, source, &i.to_string());
        assert_eq!(result.status.code(), Some(1), "{source}: {result:?}");
        assert!(String::from_utf8_lossy(&result.stderr).contains(detail), "{source}: {result:?}");
        assert!(!output.exists(), "{source}");
    }
}
