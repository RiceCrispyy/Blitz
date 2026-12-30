use blitz::{arm64, arm_codegen, ir, native, optimizer, wasm};
use std::process::Command;

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!(
        "blitz-v09-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn run_native_and_check(tag: &str, src: &str, expected_code: i32) {
    for opt in [false, true] {
        let mut m = ir::compile_source(src).unwrap_or_else(|e| panic!("{tag} compile failed: {e}"));
        if opt { optimizer::optimize(&mut m); }

        // 1. ARM64 VM verification
        let arm_elf = arm_codegen::executable(&m).unwrap();
        let mut cpu = arm64::Cpu::default();
        let arm_rc = cpu.run_elf(&arm_elf, 2_000_000).unwrap();
        assert_eq!(arm_rc, expected_code as u64, "{tag} ARM64 mismatch (opt={opt})");

        // 2. WebAssembly (wasm32) verification
        let wasm_bytes = wasm::compile_module(&m).unwrap();
        let wasm_rc = wasm::exec_wasm(&wasm_bytes, "main", &[], 2_000_000).unwrap();
        assert_eq!(wasm_rc, Some(wasm::WasmVal::I32(expected_code)), "{tag} Wasm32 mismatch (opt={opt})");

        // 3. Host native x86-64 PE64 / ELF64 execution
        let dir = temp_dir(&format!("{tag}-opt{opt}"));
        #[cfg(target_os = "windows")]
        let bin = {
            let p = dir.join("prog.exe");
            std::fs::write(&p, native::pe_executable(&m).unwrap()).unwrap();
            p
        };
        #[cfg(target_os = "linux")]
        let bin = {
            use std::os::unix::fs::PermissionsExt;
            let p = dir.join("prog");
            std::fs::write(&p, native::executable(&m).unwrap()).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p
        };
        let out = Command::new(&bin).output().unwrap();
        assert_eq!(out.status.code(), Some(expected_code), "{tag} host native mismatch (opt={opt})");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn optimizer_inlining_cse_branch_folding_and_licm() {
    let src = r#"
        fn sq(x: i32) -> i32 { x * x }
        fn compute(k: i32, n: i32) -> i32 {
            let guard = if 10 > 3 { 7 } else { 9999 };
            let a = (k + 2) * 3;
            let b = (k + 2) * 3;
            let mut sum = guard + a + b;
            let mut i = 0;
            while i < n {
                let inv = k * 4 + 1;
                sum += inv;
                i += 1;
            }
            sum
        }
        fn main() -> i32 {
            sq(3) + compute(2, 5)
        }
    "#;
    // sq(3) = 9; guard = 7; a = 12; b = 12; loop: 5 * 9 = 45 => 9 + 7 + 12 + 12 + 45 = 85.
    let mut m = ir::compile_source(src).unwrap();
    optimizer::optimize(&mut m);
    let main_p = m.procedures.iter().find(|p| p.name == "main").unwrap();
    assert!(!main_p.operations.iter().any(|op| matches!(op, ir::Op::Call { name, .. } if name == "sq")));
    let comp_p = m.procedures.iter().find(|p| p.name == "compute").unwrap();
    assert!(!comp_p.operations.iter().any(|op| matches!(op, ir::Op::Constant { value: 9999, .. })));
    // Idempotence
    let once = m.clone();
    optimizer::optimize(&mut m);
    assert_eq!(m, once);

    run_native_and_check("opt_full", src, 85);
}

#[test]
fn x86_64_linear_scan_register_allocation() {
    let src = r#"
        fn helper(v: i64) -> i64 {
            v * 3i64 - 1i64
        }
        fn hot_loop(n: i64, seed: i64) -> i64 {
            let mut a: i64 = seed;
            let mut b: i64 = 1i64;
            let mut c: i64 = 2i64;
            let mut i: i64 = 0i64;
            while i < n {
                let h = helper(i);
                a = a + b + h;
                b = b + 1i64;
                c = c ^ (a & 15i64);
                i = i + 1i64;
            }
            a + b + c
        }
        fn main() -> i32 {
            // Manually verified:
            // i=0: h=-1, a=5+1-1=5, b=2, c=2^5=7
            // i=1: h=2,  a=5+2+2=9, b=3, c=7^9=14
            // i=2: h=5,  a=9+3+5=17, b=4, c=14^1=15
            // i=3: h=8,  a=17+4+8=29, b=5, c=15^13=2
            // i=4: h=11, a=29+5+11=45, b=6, c=2^13=15
            // return 45 + 6 + 15 = 66
            hot_loop(5i64, 5i64) as i32
        }
    "#;
    let mut m = ir::compile_source(src).unwrap();
    optimizer::optimize(&mut m);
    // Verify emitted object machine code actually saves/uses callee-saved r12..r15 (`41 54`..`41 57`).
    let obj = native::object(&m).unwrap();
    assert!(
        obj.windows(2).any(|w| w == [0x41, 0x54]),
        "expected linear-scan register allocator to allocate r12 (push r12 = 41 54)"
    );
    run_native_and_check("regalloc_hot", src, 66);
}

#[test]
fn windows_coff_object_and_static_archive_emission() {
    let dir = temp_dir("coff_ar");
    let src_path = dir.join("mathlib.rs");
    let src = r#"
        #[no_mangle]
        pub extern "C" fn blitz_math_poly(x: i32, y: i32) -> i32 {
            x * x + y * 3 + 7
        }
        #[no_mangle]
        pub extern "C" fn blitz_math_sum_to(n: i32) -> i32 {
            let mut s = 0;
            let mut i = 1;
            while i <= n { s += i; i += 1; }
            s
        }
    "#;
    std::fs::write(&src_path, src).unwrap();

    // 1. Emit Windows COFF .obj via CLI `--emit coff`
    let coff_path = dir.join("mathlib.obj");
    let st = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .args(["native"])
        .arg(&src_path)
        .arg("-o")
        .arg(&coff_path)
        .args(["--emit", "coff"])
        .status()
        .unwrap();
    assert!(st.success());
    let coff = std::fs::read(&coff_path).unwrap();
    assert_eq!(u16::from_le_bytes(coff[0..2].try_into().unwrap()), 0x8664); // AMD64
    assert_eq!(&coff[20..28], b".text\0\0\0");
    assert!(coff.windows(15).any(|w| w == b"blitz_math_poly"));
    assert!(coff.windows(17).any(|w| w == b"blitz_math_sum_to"));

    // 2. Emit Windows COFF static .lib via CLI `--emit lib`
    let lib_path = dir.join("mathlib.lib");
    let st2 = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .args(["native"])
        .arg(&src_path)
        .arg("-o")
        .arg(&lib_path)
        .args(["--emit", "lib"])
        .status()
        .unwrap();
    assert!(st2.success());
    let lib = std::fs::read(&lib_path).unwrap();
    assert_eq!(&lib[..8], b"!<arch>\n");
    assert!(lib.windows(15).any(|w| w == b"blitz_math_poly"));

    // 3. On Linux x86-64, emit ELF static archive `.a` and link directly with real `gcc`!
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        let ar_path = dir.join("libblitzmath.a");
        let st3 = Command::new(env!("CARGO_BIN_EXE_blitz"))
            .args(["native"])
            .arg(&src_path)
            .arg("-o")
            .arg(&ar_path)
            .args(["--emit", "archive"])
            .status()
            .unwrap();
        assert!(st3.success());

        let c_path = dir.join("driver.c");
        std::fs::write(
            &c_path,
            r#"
            #include <stdint.h>
            extern int32_t blitz_math_poly(int32_t x, int32_t y);
            extern int32_t blitz_math_sum_to(int32_t n);
            int main(void) {
                // poly(4, 5) = 16 + 15 + 7 = 38; sum_to(10) = 55 => 93
                return blitz_math_poly(4, 5) + blitz_math_sum_to(10);
            }
            "#,
        ).unwrap();
        let exe_path = dir.join("linked_app");
        let gcc = Command::new("gcc")
            .arg(&c_path)
            .arg(&ar_path)
            .arg("-o")
            .arg(&exe_path)
            .output()
            .unwrap();
        assert!(gcc.status.success(), "gcc link of Blitz .a failed: {}", String::from_utf8_lossy(&gcc.stderr));
        let run = Command::new(&exe_path).status().unwrap();
        assert_eq!(run.code(), Some(93));
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wasm32_backend_and_cli_execution() {
    let dir = temp_dir("wasm_cli");
    let src_path = dir.join("app.rs");
    let wasm_path = dir.join("app.wasm");
    std::fs::write(
        &src_path,
        r#"
        fn main() -> i32 {
            let mut m: HashMap<i32, i32> = HashMap::new();
            m.insert(10, 42);
            m.insert(20, 58);
            let a = m.get(10).unwrap_or(0);
            let b = m.get(20).unwrap_or(0);
            let f: f64 = 2.5 + 3.5;
            a + b + (f as i32) // 42 + 58 + 6 = 106
        }
        "#,
    ).unwrap();

    let st = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .args(["wasm"])
        .arg(&src_path)
        .arg("-o")
        .arg(&wasm_path)
        .status()
        .unwrap();
    assert!(st.success());

    let out = Command::new(env!("CARGO_BIN_EXE_blitz"))
        .args(["vm-wasm"])
        .arg(&wasm_path)
        .output()
        .unwrap();
    assert!(out.status.success(), "vm-wasm failed: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "106");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dyn_trait_dynamic_dispatch_cross_backend() {
    let src = r#"
        trait Shape {
            fn area(&self) -> i32;
            fn scaled(&self, factor: i32) -> i32 {
                self.area() * factor
            }
        }
        struct Circle { r: i32 }
        impl Shape for Circle {
            fn area(&self) -> i32 { 3 * self.r * self.r }
        }
        struct Rect { w: i32, h: i32, label: &str }
        impl Shape for Rect {
            fn area(&self) -> i32 { self.w * self.h + (self.label.len() as i32) }
        }

        fn measure(s: &dyn Shape, k: i32) -> i32 {
            s.area() + s.scaled(k)
        }
        fn choose(flag: bool, c: &Circle, r: &Rect) -> &dyn Shape {
            if flag { c } else { r }
        }
        fn main() -> i32 {
            let c = Circle { r: 2 };           // area = 12
            let r = Rect { w: 4, h: 5, label: "box" }; // area = 20 + 3 = 23
            let s1: &dyn Shape = if true { &c } else { &r };
            let s2: &dyn Shape = choose(false, &c, &r);
            // measure(&c, 2) = 12 + 24 = 36
            // s1.area() = 12
            // s2.area() = 23
            // measure(s2, 1) = 23 + 23 = 46
            // total = 36 + 12 + 23 + 46 = 117
            measure(&c, 2) + s1.area() + s2.area() + measure(s2, 1)
        }
    "#;
    run_native_and_check("dyn_trait", src, 117);
}

#[test]
fn repr_c_struct_by_value_c_abi_ffi() {
    let dir = temp_dir("repr_c_ffi");

    // 1. Cross-platform COFF emission + local pack/unpack export check
    let export_src = r#"
        #[repr(C)]
        struct Pair { a: i32, b: i32 }
        #[repr(C)]
        struct Mixed { tag: u8, val: i32 }

        #[no_mangle]
        pub extern "C" fn blitz_swap_pair(p: Pair) -> Pair {
            Pair { a: p.b + 1, b: p.a * 2 }
        }
        #[no_mangle]
        pub extern "C" fn blitz_mixed_score(m: Mixed) -> i32 {
            (m.tag as i32) * 10 + m.val
        }
    "#;
    let m = ir::compile_source(export_src).unwrap();
    let coff = native::coff_object(&m).unwrap();
    assert_eq!(u16::from_le_bytes(coff[0..2].try_into().unwrap()), 0x8664);
    assert!(coff.windows(15).any(|w| w == b"blitz_swap_pair"));
    assert!(coff.windows(17).any(|w| w == b"blitz_mixed_score"));

    // 2. Live bidirectional C <-> Blitz struct-by-value FFI with real `gcc` on Linux x86-64!
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        let blitz_src = r#"
            #[repr(C)]
            struct Pair { a: i32, b: i32 }
            #[repr(C)]
            struct Mixed { tag: u8, val: i32 }

            extern "C" {
                fn c_make_pair(x: i32, y: i32) -> Pair;
                fn c_sum_mixed(m: Mixed) -> i32;
            }

            #[no_mangle]
            pub extern "C" fn blitz_roundtrip(p: Pair) -> Pair {
                let from_c = unsafe { c_make_pair(p.a + 3, p.b + 4) };
                let mx = Mixed { tag: 5u8, val: from_c.a + from_c.b };
                let bonus = unsafe { c_sum_mixed(mx) };
                Pair { a: from_c.a, b: bonus }
            }
        "#;
        let mut bm = ir::compile_source(blitz_src).unwrap();
        optimizer::optimize(&mut bm);
        let obj_path = dir.join("blitz_ffi.o");
        std::fs::write(&obj_path, native::object(&bm).unwrap()).unwrap();

        let c_path = dir.join("main.c");
        std::fs::write(
            &c_path,
            r#"
            #include <stdint.h>
            struct Pair { int32_t a; int32_t b; };
            struct Mixed { uint8_t tag; int32_t val; };

            struct Pair c_make_pair(int32_t x, int32_t y) {
                struct Pair r = { x * 2, y * 3 };
                return r;
            }
            int32_t c_sum_mixed(struct Mixed m) {
                return (int32_t)m.tag + m.val;
            }
            extern struct Pair blitz_roundtrip(struct Pair p);

            int main(void) {
                // p = {2, 3} -> c_make_pair(5, 7) = {10, 21}
                // mx = {tag: 5, val: 31} -> c_sum_mixed = 36
                // out = {10, 36} -> 10 + 36 = 46
                struct Pair in = { 2, 3 };
                struct Pair out = blitz_roundtrip(in);
                return out.a + out.b;
            }
            "#,
        ).unwrap();
        let exe_path = dir.join("ffi_struct_app");
        let gcc = Command::new("gcc")
            .arg(&c_path)
            .arg(&obj_path)
            .arg("-o")
            .arg(&exe_path)
            .output()
            .unwrap();
        assert!(gcc.status.success(), "gcc link failed: {}", String::from_utf8_lossy(&gcc.stderr));
        let run = Command::new(&exe_path).status().unwrap();
        assert_eq!(run.code(), Some(46));
    }

    let _ = std::fs::remove_dir_all(&dir);
}
