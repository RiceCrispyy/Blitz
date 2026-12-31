//! Monomorphization, trait verification, closure lowering, and standard prelude
//! (`Option<T>`, `Result<T, E>`). Runs immediately before `desugar::desugar`.

use crate::frontend::{
    self, EnumDef, EnumVariant, Expr, Function, MatchPat, Program, Record, RecordRepr, Stmt,
    TraitDef, TraitImpl,
};
use std::collections::{HashMap, HashSet, VecDeque};

const MAX_INSTANTIATIONS: usize = 4096;

const PRELUDE_OPTION: &str = r#"
enum Option<T> {
    Some(T),
    None,
}
impl<T> Option<T> {
    fn is_some(&self) -> bool {
        match self {
            Option::Some(_) => true,
            Option::None => false,
        }
    }
    fn is_none(&self) -> bool {
        match self {
            Option::Some(_) => false,
            Option::None => true,
        }
    }
    fn unwrap_or(self, default: T) -> T {
        match self {
            Option::Some(v) => v,
            Option::None => default,
        }
    }
    fn unwrap(self) -> T {
        match self {
            Option::Some(v) => v,
            Option::None => { panic!("called Option::unwrap() on a None value"); }
        }
    }
    fn expect(self, msg: &str) -> T {
        match self {
            Option::Some(v) => v,
            Option::None => { panic!("{}", msg); }
        }
    }
}
"#;

const PRELUDE_RESULT: &str = r#"
enum Result<T, E> {
    Ok(T),
    Err(E),
}
impl<T, E> Result<T, E> {
    fn is_ok(&self) -> bool {
        match self {
            Result::Ok(_) => true,
            Result::Err(_) => false,
        }
    }
    fn is_err(&self) -> bool {
        match self {
            Result::Ok(_) => false,
            Result::Err(_) => true,
        }
    }
    fn unwrap_or(self, default: T) -> T {
        match self {
            Result::Ok(v) => v,
            Result::Err(_) => default,
        }
    }
    fn unwrap(self) -> T {
        match self {
            Result::Ok(v) => v,
            Result::Err(_) => { panic!("called Result::unwrap() on an Err value"); }
        }
    }
    fn expect(self, msg: &str) -> T {
        match self {
            Result::Ok(v) => v,
            Result::Err(_) => { panic!("{}", msg); }
        }
    }
    fn unwrap_err(self) -> E {
        match self {
            Result::Ok(_) => { panic!("called Result::unwrap_err() on an Ok value"); }
            Result::Err(e) => e,
        }
    }
    fn ok(self) -> Option<T> {
        match self {
            Result::Ok(v) => Option::Some(v),
            Result::Err(_) => Option::<T>::None,
        }
    }
}
"#;

const PRELUDE_FS_ENV: &str = r#"
struct fs { _u: i32 }
impl fs {
    fn write(path: &str, data: &str) -> bool {
        unsafe { blitz_file_write(path.as_ptr(), path.len(), data.as_ptr(), data.len()) }
    }
    fn append(path: &str, data: &str) -> bool {
        unsafe { blitz_sys_op(6, path.as_ptr(), path.len(), data.as_ptr(), data.len()) != 0i64 }
    }
    fn is_file(path: &str) -> bool {
        unsafe { blitz_sys_op(7, path.as_ptr(), path.len(), 0usize, 0usize) == 1i64 }
    }
    fn is_dir(path: &str) -> bool {
        unsafe { blitz_sys_op(7, path.as_ptr(), path.len(), 0usize, 0usize) == 2i64 }
    }
    fn file_size(path: &str) -> i64 {
        unsafe { blitz_sys_op(8, path.as_ptr(), path.len(), 0usize, 0usize) }
    }
    fn exists(path: &str) -> bool {
        let mut dummy: [u8; 1] = [0u8; 1];
        let ptr = unsafe { blitz_alloc_bytes(16usize) };
        let n = unsafe { blitz_file_read(path.as_ptr(), path.len(), ptr, 0usize) };
        unsafe { blitz_free_bytes(ptr, 16usize); }
        let _keep = dummy[0usize];
        n >= 0isize
    }
    fn read_to_string(path: &str) -> Result<String, i32> {
        let cap = 65536usize;
        let ptr = unsafe { blitz_alloc_bytes(cap) };
        let n = unsafe { blitz_file_read(path.as_ptr(), path.len(), ptr, cap) };
        if n < 0isize {
            unsafe { blitz_free_bytes(ptr, cap); }
            return Result::<String, i32>::Err(-1);
        }
        Result::Ok(String { ptr: ptr, len: n as usize, cap: cap })
    }
    fn remove_file(path: &str) -> bool {
        unsafe { blitz_fs_remove(path.as_ptr(), path.len()) }
    }
    fn remove_dir(path: &str) -> bool {
        unsafe { blitz_sys_op(2, path.as_ptr(), path.len(), 0usize, 0usize) != 0i64 }
    }
    fn rename(old_path: &str, new_path: &str) -> bool {
        unsafe { blitz_sys_op(3, old_path.as_ptr(), old_path.len(), new_path.as_ptr(), new_path.len()) != 0i64 }
    }
    fn create_dir(path: &str) -> bool {
        unsafe { blitz_fs_mkdir(path.as_ptr(), path.len()) }
    }
    fn create_dir_all(path: &str) -> bool {
        let n = path.len();
        if n == 0usize { return false; }
        let p = path.as_ptr();
        let mut i = 1usize;
        while i < n {
            let b = unsafe { blitz_load_u8(p + i) };
            if b == 47u8 || b == 92u8 {
                let is_drive = i == 2usize && unsafe { blitz_load_u8(p + 1usize) } == 58u8;
                if !is_drive {
                    let _ok = unsafe { blitz_fs_mkdir(p, i) };
                }
            }
            i = i + 1usize;
        }
        let _last = unsafe { blitz_fs_mkdir(p, n) };
        true
    }
}
struct io { _u: i32 }
impl io {
    fn read_stdin() -> String {
        let mut out = String::new();
        let cap = 4096usize;
        let buf = unsafe { blitz_alloc_bytes(cap) };
        loop {
            let n = unsafe { blitz_stdin_read(buf, cap) };
            if n <= 0isize { break; }
            let cnt = n as usize;
            let mut i = 0usize;
            while i < cnt {
                out.push_byte(unsafe { blitz_load_u8(buf + i) });
                i = i + 1usize;
            }
        }
        unsafe { blitz_free_bytes(buf, cap); }
        out
    }
    fn read_line() -> String {
        let mut out = String::new();
        let buf = unsafe { blitz_alloc_bytes(16usize) };
        loop {
            let n = unsafe { blitz_stdin_read(buf, 1usize) };
            if n <= 0isize { break; }
            let b = unsafe { blitz_load_u8(buf) };
            if b == 10u8 { break; }
            if b != 13u8 { out.push_byte(b); }
        }
        unsafe { blitz_free_bytes(buf, 16usize); }
        out
    }
}
struct process { _u: i32 }
impl process {
    fn exec(cmd: &str) -> i32 {
        unsafe { blitz_exec_cmd(cmd.as_ptr(), cmd.len()) }
    }
}
struct Output {
    status: i32,
    stdout: String,
}
impl Output {
    fn drop(&mut self) {
        self.stdout.free();
    }
}
struct Command {
    cmd: String,
}
impl Command {
    fn new(program: &str) -> Command {
        Command { cmd: String::from(program) }
    }
    fn arg(self, a: &str) -> Command {
        let mut s = self.cmd;
        s.push_byte(32u8);
        s.push_str(a);
        Command { cmd: s }
    }
    fn status(self) -> i32 {
        let s = self.cmd;
        unsafe { blitz_exec_cmd(s.ptr, s.len) }
    }
    fn output(self) -> Output {
        let s = self.cmd;
        let cap = 65536usize;
        let buf = unsafe { blitz_alloc_bytes(cap) };
        let packed = unsafe { blitz_sys_op(5, s.ptr, s.len, buf, cap) };
        if packed < 0i64 {
            unsafe { blitz_free_bytes(buf, cap); }
            return Output { status: -1, stdout: String::new() };
        }
        let u = packed as u64;
        let code = (u >> 32u64) as i32;
        let n = (u & 4294967295u64) as usize;
        Output { status: code, stdout: String { ptr: buf, len: n, cap: cap } }
    }
}
struct thread { _u: i32 }
impl thread {
    fn sleep_ms(ms: u64) {
        let _r = unsafe { blitz_sys_op(1, ms as usize, 0usize, 0usize, 0usize) };
    }
    fn spawn_raw(fn_ptr: usize, arg: i64) -> JoinHandle {
        let ctx = unsafe { blitz_alloc_bytes(32usize) };
        unsafe { blitz_store_usize(ctx, fn_ptr); }
        unsafe { blitz_store_i64(ctx + 8usize, arg); }
        unsafe { blitz_store_i64(ctx + 16usize, 0i64); }
        unsafe { blitz_store_i64(ctx + 24usize, 1i64); }
        let handle = unsafe { blitz_sys_op(30, fn_ptr, arg as usize, ctx, 0usize) };
        JoinHandle { handle: handle, ctx: ctx }
    }
}
struct JoinHandle {
    handle: i64,
    ctx: usize,
}
impl JoinHandle {
    fn join(self) -> i64 {
        let res = unsafe { blitz_sys_op(31, self.handle as usize, self.ctx, 0usize, 0usize) };
        unsafe { blitz_free_bytes(self.ctx, 32usize); }
        res
    }
}
struct AtomicI64 {
    ptr: usize,
}
impl AtomicI64 {
    fn new(v: i64) -> AtomicI64 {
        let ptr = unsafe { blitz_alloc_bytes(8usize) };
        unsafe { blitz_store_i64(ptr, v); }
        AtomicI64 { ptr: ptr }
    }
    fn as_ptr(&self) -> usize { self.ptr }
    fn load(&self) -> i64 {
        unsafe { blitz_sys_op(20, self.ptr, 0usize, 0usize, 0usize) }
    }
    fn store(&self, v: i64) {
        let _r = unsafe { blitz_sys_op(21, self.ptr, v as usize, 0usize, 0usize) };
    }
    fn fetch_add(&self, delta: i64) -> i64 {
        unsafe { blitz_sys_op(22, self.ptr, delta as usize, 0usize, 0usize) }
    }
    fn compare_exchange(&self, expected: i64, desired: i64) -> i64 {
        unsafe { blitz_sys_op(23, self.ptr, expected as usize, desired as usize, 0usize) }
    }
    fn load_ptr(ptr: usize) -> i64 {
        unsafe { blitz_sys_op(20, ptr, 0usize, 0usize, 0usize) }
    }
    fn fetch_add_ptr(ptr: usize, delta: i64) -> i64 {
        unsafe { blitz_sys_op(22, ptr, delta as usize, 0usize, 0usize) }
    }
    fn drop(&mut self) {
        if self.ptr != 0usize {
            unsafe { blitz_free_bytes(self.ptr, 8usize); }
            self.ptr = 0usize;
        }
    }
}
struct AtomicBool {
    ptr: usize,
}
impl AtomicBool {
    fn new(v: bool) -> AtomicBool {
        let ptr = unsafe { blitz_alloc_bytes(8usize) };
        unsafe { blitz_store_i64(ptr, if v { 1i64 } else { 0i64 }); }
        AtomicBool { ptr: ptr }
    }
    fn as_ptr(&self) -> usize { self.ptr }
    fn load(&self) -> bool {
        unsafe { blitz_sys_op(20, self.ptr, 0usize, 0usize, 0usize) != 0i64 }
    }
    fn store(&self, v: bool) {
        let iv = if v { 1usize } else { 0usize };
        let _r = unsafe { blitz_sys_op(21, self.ptr, iv, 0usize, 0usize) };
    }
    fn compare_exchange(&self, expected: bool, desired: bool) -> bool {
        let ev = if expected { 1usize } else { 0usize };
        let dv = if desired { 1usize } else { 0usize };
        unsafe { blitz_sys_op(23, self.ptr, ev, dv, 0usize) != 0i64 }
    }
    fn load_ptr(ptr: usize) -> bool {
        unsafe { blitz_sys_op(20, ptr, 0usize, 0usize, 0usize) != 0i64 }
    }
    fn store_ptr(ptr: usize, v: bool) {
        let iv = if v { 1usize } else { 0usize };
        let _r = unsafe { blitz_sys_op(21, ptr, iv, 0usize, 0usize) };
    }
    fn drop(&mut self) {
        if self.ptr != 0usize {
            unsafe { blitz_free_bytes(self.ptr, 8usize); }
            self.ptr = 0usize;
        }
    }
}
struct TcpStream {
    fd: i64,
}
impl TcpStream {
    fn connect_local(port: u16) -> Result<TcpStream, i32> {
        let fd = unsafe { blitz_sys_op(12, 2130706433usize, port as usize, 0usize, 0usize) };
        if fd < 0i64 { return Result::<TcpStream, i32>::Err(-1); }
        Result::Ok(TcpStream { fd: fd })
    }
    fn connect_ipv4(a: u8, b: u8, c: u8, d: u8, port: u16) -> Result<TcpStream, i32> {
        let ip = ((a as usize) << 24usize) | ((b as usize) << 16usize) | ((c as usize) << 8usize) | (d as usize);
        let fd = unsafe { blitz_sys_op(12, ip, port as usize, 0usize, 0usize) };
        if fd < 0i64 { return Result::<TcpStream, i32>::Err(-1); }
        Result::Ok(TcpStream { fd: fd })
    }
    fn write_str(&self, s: &str) -> isize {
        unsafe { blitz_sys_op(14, self.fd as usize, s.as_ptr(), s.len(), 0usize) as isize }
    }
    fn read_to_string(&self) -> String {
        let mut out = String::new();
        let cap = 4096usize;
        let buf = unsafe { blitz_alloc_bytes(cap) };
        loop {
            let n = unsafe { blitz_sys_op(13, self.fd as usize, buf, cap, 0usize) };
            if n <= 0i64 { break; }
            let cnt = n as usize;
            let mut i = 0usize;
            while i < cnt {
                out.push_byte(unsafe { blitz_load_u8(buf + i) });
                i = i + 1usize;
            }
        }
        unsafe { blitz_free_bytes(buf, cap); }
        out
    }
    fn close(&mut self) {
        if self.fd >= 0i64 {
            let _r = unsafe { blitz_sys_op(15, self.fd as usize, 0usize, 0usize, 0usize) };
            self.fd = -1i64;
        }
    }
    fn drop(&mut self) {
        self.close();
    }
}
struct TcpListener {
    fd: i64,
}
impl TcpListener {
    fn bind_local(port: u16) -> Result<TcpListener, i32> {
        let fd = unsafe { blitz_sys_op(10, port as usize, 0usize, 0usize, 0usize) };
        if fd < 0i64 { return Result::<TcpListener, i32>::Err(-1); }
        Result::Ok(TcpListener { fd: fd })
    }
    fn accept(&self) -> Result<TcpStream, i32> {
        let cfd = unsafe { blitz_sys_op(11, self.fd as usize, 0usize, 0usize, 0usize) };
        if cfd < 0i64 { return Result::<TcpStream, i32>::Err(-1); }
        Result::Ok(TcpStream { fd: cfd })
    }
    fn close(&mut self) {
        if self.fd >= 0i64 {
            let _r = unsafe { blitz_sys_op(15, self.fd as usize, 0usize, 0usize, 0usize) };
            self.fd = -1i64;
        }
    }
    fn drop(&mut self) {
        self.close();
    }
}
struct UdpSocket {
    fd: i64,
}
impl UdpSocket {
    fn bind_local(port: u16) -> Result<UdpSocket, i32> {
        let fd = unsafe { blitz_sys_op(16, port as usize, 0usize, 0usize, 0usize) };
        if fd < 0i64 { return Result::<UdpSocket, i32>::Err(-1); }
        Result::Ok(UdpSocket { fd: fd })
    }
    fn send_to_local(&self, port: u16, data: &str) -> isize {
        unsafe { blitz_sys_op(17, self.fd as usize, port as usize, data.as_ptr(), data.len()) as isize }
    }
    fn recv_string(&self) -> String {
        let cap = 4096usize;
        let buf = unsafe { blitz_alloc_bytes(cap) };
        let n = unsafe { blitz_sys_op(18, self.fd as usize, buf, cap, 0usize) };
        if n <= 0i64 {
            unsafe { blitz_free_bytes(buf, cap); }
            return String::new();
        }
        String { ptr: buf, len: n as usize, cap: cap }
    }
    fn close(&mut self) {
        if self.fd >= 0i64 {
            let _r = unsafe { blitz_sys_op(15, self.fd as usize, 0usize, 0usize, 0usize) };
            self.fd = -1i64;
        }
    }
    fn drop(&mut self) {
        self.close();
    }
}
struct SystemTime { _u: i32 }
impl SystemTime {
    fn unix_millis() -> u64 {
        unsafe { blitz_sys_op(40, 0usize, 0usize, 0usize, 0usize) as u64 }
    }
    fn unix_secs() -> u64 {
        SystemTime::unix_millis() / 1000u64
    }
}
struct os { _u: i32 }
impl os {
    fn random_u64() -> u64 {
        unsafe { blitz_sys_op(41, 0usize, 0usize, 0usize, 0usize) as u64 }
    }
}
struct env { _u: i32 }
impl env {
    fn arg_count() -> usize {
        let cap = 4096usize;
        let buf = unsafe { blitz_alloc_bytes(cap) };
        let n = unsafe { blitz_get_cmdline(buf, cap) };
        let mut has_nul = false;
        let mut i = 0usize;
        while i < n {
            if unsafe { blitz_load_u8(buf + i) } == 0u8 { has_nul = true; break; }
            i = i + 1usize;
        }
        let mut count = 0usize;
        if has_nul {
            let mut k = 0usize;
            while k < n {
                while k < n && unsafe { blitz_load_u8(buf + k) } != 0u8 { k = k + 1usize; }
                count = count + 1usize;
                k = k + 1usize;
            }
        } else {
            let mut k = 0usize;
            while k < n {
                while k < n && (unsafe { blitz_load_u8(buf + k) } == 32u8 || unsafe { blitz_load_u8(buf + k) } == 9u8) { k = k + 1usize; }
                if k >= n { break; }
                count = count + 1usize;
                let mut in_q = false;
                while k < n {
                    let b = unsafe { blitz_load_u8(buf + k) };
                    if b == 34u8 { in_q = !in_q; }
                    else if !in_q && (b == 32u8 || b == 9u8) { break; }
                    k = k + 1usize;
                }
            }
        }
        unsafe { blitz_free_bytes(buf, cap); }
        count
    }
    fn arg(target: usize) -> Option<String> {
        let cap = 4096usize;
        let buf = unsafe { blitz_alloc_bytes(cap) };
        let n = unsafe { blitz_get_cmdline(buf, cap) };
        let mut has_nul = false;
        let mut i = 0usize;
        while i < n {
            if unsafe { blitz_load_u8(buf + i) } == 0u8 { has_nul = true; break; }
            i = i + 1usize;
        }
        let mut idx = 0usize;
        let mut out = String::new();
        let mut found = false;
        if has_nul {
            let mut k = 0usize;
            while k < n {
                let start = k;
                while k < n && unsafe { blitz_load_u8(buf + k) } != 0u8 { k = k + 1usize; }
                if idx == target {
                    let mut j = start;
                    while j < k {
                        out.push_byte(unsafe { blitz_load_u8(buf + j) });
                        j = j + 1usize;
                    }
                    found = true;
                    break;
                }
                idx = idx + 1usize;
                k = k + 1usize;
            }
        } else {
            let mut k = 0usize;
            while k < n {
                while k < n && (unsafe { blitz_load_u8(buf + k) } == 32u8 || unsafe { blitz_load_u8(buf + k) } == 9u8) { k = k + 1usize; }
                if k >= n { break; }
                let mut in_q = false;
                if idx == target {
                    while k < n {
                        let b = unsafe { blitz_load_u8(buf + k) };
                        if b == 34u8 { in_q = !in_q; }
                        else if !in_q && (b == 32u8 || b == 9u8) { break; }
                        else { out.push_byte(b); }
                        k = k + 1usize;
                    }
                    found = true;
                    break;
                } else {
                    while k < n {
                        let b = unsafe { blitz_load_u8(buf + k) };
                        if b == 34u8 { in_q = !in_q; }
                        else if !in_q && (b == 32u8 || b == 9u8) { break; }
                        k = k + 1usize;
                    }
                }
                idx = idx + 1usize;
            }
        }
        unsafe { blitz_free_bytes(buf, cap); }
        if found { Option::Some(out) } else { Option::<String>::None }
    }
    fn current_dir() -> String {
        let cap = 4096usize;
        let buf = unsafe { blitz_alloc_bytes(cap) };
        let n = unsafe { blitz_sys_op(4, buf, cap, 0usize, 0usize) };
        if n <= 0i64 {
            unsafe { blitz_free_bytes(buf, cap); }
            return String::new();
        }
        String { ptr: buf, len: n as usize, cap: cap }
    }
    fn temp_dir() -> String {
        if cfg!(target_os = "windows") {
            match env::var("TEMP") {
                Option::Some(v) => v,
                Option::None => match env::var("TMP") {
                    Option::Some(v2) => v2,
                    Option::None => String::from("C:\\Windows\\Temp"),
                }
            }
        } else {
            match env::var("TMPDIR") {
                Option::Some(v) => v,
                Option::None => String::from("/tmp"),
            }
        }
    }
    fn var(key: &str) -> Option<String> {
        if cfg!(target_os = "windows") {
            let cap = 4096usize;
            let buf = unsafe { blitz_alloc_bytes(cap) };
            let n = unsafe { blitz_get_env(key.as_ptr(), key.len(), buf, cap) };
            if n < 0isize {
                unsafe { blitz_free_bytes(buf, cap); }
                return Option::<String>::None;
            }
            return Option::Some(String { ptr: buf, len: n as usize, cap: cap });
        }
        let cap = 65536usize;
        let buf = unsafe { blitz_alloc_bytes(cap) };
        let path = "/proc/self/environ";
        let n = unsafe { blitz_file_read(path.as_ptr(), path.len(), buf, cap) };
        if n <= 0isize {
            unsafe { blitz_free_bytes(buf, cap); }
            return Option::<String>::None;
        }
        let total = n as usize;
        let kptr = key.as_ptr();
        let klen = key.len();
        let mut pos = 0usize;
        while pos < total {
            let start = pos;
            while pos < total && unsafe { blitz_load_u8(buf + pos) } != 0u8 {
                pos = pos + 1usize;
            }
            let entry_len = pos - start;
            if entry_len > klen && unsafe { blitz_load_u8(buf + start + klen) } == 61u8 {
                let mut matched = true;
                let mut j = 0usize;
                while j < klen {
                    if unsafe { blitz_load_u8(buf + start + j) } != unsafe { blitz_load_u8(kptr + j) } {
                        matched = false;
                        break;
                    }
                    j = j + 1usize;
                }
                if matched {
                    let mut out = String::new();
                    let mut v = start + klen + 1usize;
                    while v < pos {
                        out.push_byte(unsafe { blitz_load_u8(buf + v) });
                        v = v + 1usize;
                    }
                    unsafe { blitz_free_bytes(buf, cap); }
                    return Option::Some(out);
                }
            }
            pos = pos + 1usize;
        }
        unsafe { blitz_free_bytes(buf, cap); }
        Option::<String>::None
    }
}
"#;

const PRELUDE_INSTANT: &str = r#"
struct Instant {
    nanos: u64,
}
impl Instant {
    fn now() -> Instant {
        Instant { nanos: unsafe { blitz_clock_ns() } }
    }
    fn elapsed_ns(&self) -> u64 {
        let cur = unsafe { blitz_clock_ns() };
        if cur >= self.nanos { cur - self.nanos } else { 0u64 }
    }
    fn elapsed_ms(&self) -> u64 {
        self.elapsed_ns() / 1000000u64
    }
    fn elapsed(&self) -> Duration {
        Duration { nanos: self.elapsed_ns() }
    }
}
"#;

const PRELUDE_STRING: &str = r#"
struct String {
    ptr: usize,
    len: usize,
    cap: usize,
}
impl String {
    fn new() -> String {
        String { ptr: 0usize, len: 0usize, cap: 0usize }
    }
    fn with_capacity(cap: usize) -> String {
        if cap == 0usize {
            return String { ptr: 0usize, len: 0usize, cap: 0usize };
        }
        let ptr = unsafe { blitz_alloc_bytes(cap) };
        String { ptr: ptr, len: 0usize, cap: cap }
    }
    fn from(s: &str) -> String {
        let n = s.len();
        if n == 0usize {
            return String { ptr: 0usize, len: 0usize, cap: 0usize };
        }
        let ptr = unsafe { blitz_alloc_bytes(n) };
        let src = s.as_ptr();
        let mut i = 0usize;
        while i < n {
            let b = unsafe { blitz_load_u8(src + i) };
            unsafe { blitz_store_u8(ptr + i, b); }
            i = i + 1usize;
        }
        String { ptr: ptr, len: n, cap: n }
    }
    fn from_view(s: &str) -> String {
        String { ptr: s.as_ptr(), len: s.len(), cap: 0usize }
    }
    fn to_string(&self) -> String { self.clone() }
    fn to_owned(&self) -> String { self.clone() }
    fn len(&self) -> usize { self.len }
    fn capacity(&self) -> usize { self.cap }
    fn is_empty(&self) -> bool { self.len == 0usize }
    fn clear(&mut self) { self.len = 0usize; }
    fn push_byte(&mut self, b: u8) {
        if self.len == self.cap {
            let new_cap = if self.cap == 0usize { 16usize } else { self.cap * 2usize };
            let new_ptr = unsafe { blitz_alloc_bytes(new_cap) };
            let mut i = 0usize;
            while i < self.len {
                let c = unsafe { blitz_load_u8(self.ptr + i) };
                unsafe { blitz_store_u8(new_ptr + i, c); }
                i = i + 1usize;
            }
            if self.cap > 0usize {
                unsafe { blitz_free_bytes(self.ptr, self.cap); }
            }
            self.ptr = new_ptr;
            self.cap = new_cap;
        }
        unsafe { blitz_store_u8(self.ptr + self.len, b); }
        self.len = self.len + 1usize;
    }
    fn push_str(&mut self, s: &str) {
        let add = s.len();
        if add == 0usize { return; }
        let need = self.len + add;
        if need > self.cap {
            let mut new_cap = if self.cap == 0usize { 16usize } else { self.cap * 2usize };
            while new_cap < need { new_cap = new_cap * 2usize; }
            let new_ptr = unsafe { blitz_alloc_bytes(new_cap) };
            let mut i = 0usize;
            while i < self.len {
                let c = unsafe { blitz_load_u8(self.ptr + i) };
                unsafe { blitz_store_u8(new_ptr + i, c); }
                i = i + 1usize;
            }
            if self.cap > 0usize {
                unsafe { blitz_free_bytes(self.ptr, self.cap); }
            }
            self.ptr = new_ptr;
            self.cap = new_cap;
        }
        let src = s.as_ptr();
        let mut j = 0usize;
        while j < add {
            let c = unsafe { blitz_load_u8(src + j) };
            unsafe { blitz_store_u8(self.ptr + self.len + j, c); }
            j = j + 1usize;
        }
        self.len = need;
    }
    fn push(&mut self, ch: u32) {
        if ch < 128u32 {
            self.push_byte(ch as u8);
        } else if ch < 2048u32 {
            self.push_byte((192u32 | (ch >> 6u32)) as u8);
            self.push_byte((128u32 | (ch & 63u32)) as u8);
        } else if ch < 65536u32 {
            self.push_byte((224u32 | (ch >> 12u32)) as u8);
            self.push_byte((128u32 | ((ch >> 6u32) & 63u32)) as u8);
            self.push_byte((128u32 | (ch & 63u32)) as u8);
        } else {
            self.push_byte((240u32 | (ch >> 18u32)) as u8);
            self.push_byte((128u32 | ((ch >> 12u32) & 63u32)) as u8);
            self.push_byte((128u32 | ((ch >> 6u32) & 63u32)) as u8);
            self.push_byte((128u32 | (ch & 63u32)) as u8);
        }
    }
    fn eq_str(&self, s: &str) -> bool {
        if self.len != s.len() { return false; }
        let src = s.as_ptr();
        let mut i = 0usize;
        while i < self.len {
            let a = unsafe { blitz_load_u8(self.ptr + i) };
            let b = unsafe { blitz_load_u8(src + i) };
            if a != b { return false; }
            i = i + 1usize;
        }
        true
    }
    fn free(&mut self) {
        if self.cap > 0usize {
            unsafe { blitz_free_bytes(self.ptr, self.cap); }
            self.ptr = 0usize;
            self.len = 0usize;
            self.cap = 0usize;
        }
    }
    fn drop(&mut self) {
        self.free();
    }
    fn push_bool(&mut self, v: bool) {
        if v { self.push_str("true"); } else { self.push_str("false"); }
    }
    fn push_u64(&mut self, n: u64) {
        if n == 0u64 {
            self.push_byte(48u8);
            return;
        }
        let mut buf: [u8; 24] = [0u8; 24];
        let mut count = 0usize;
        let mut cur = n;
        while cur > 0u64 {
            let d = (cur % 10u64) as u8;
            buf[count] = 48u8 + d;
            count = count + 1usize;
            cur = cur / 10u64;
        }
        while count > 0usize {
            count = count - 1usize;
            self.push_byte(buf[count]);
        }
    }
    fn push_i64(&mut self, n: i64) {
        if n < 0i64 {
            self.push_byte(45u8);
            let mag = (0u64 - (n as u64));
            self.push_u64(mag);
        } else {
            self.push_u64(n as u64);
        }
    }
    fn push_u64_radix(&mut self, n: u64, base: u64, upper: bool) {
        if n == 0u64 {
            self.push_byte(48u8);
            return;
        }
        let mut buf: [u8; 64] = [0u8; 64];
        let mut count = 0usize;
        let mut cur = n;
        while cur > 0u64 {
            let d = (cur % base) as u8;
            if d < 10u8 {
                buf[count] = 48u8 + d;
            } else if upper {
                buf[count] = 65u8 + (d - 10u8);
            } else {
                buf[count] = 97u8 + (d - 10u8);
            }
            count = count + 1usize;
            cur = cur / base;
        }
        while count > 0usize {
            count = count - 1usize;
            self.push_byte(buf[count]);
        }
    }
    fn push_f64(&mut self, x: f64, prec: i64) {
        if x != x {
            self.push_str("NaN");
            return;
        }
        let mut v = x;
        if v < 0.0 {
            self.push_byte(45u8);
            v = -v;
        }
        let p = if prec < 0i64 { 6i64 } else if prec > 12i64 { 12i64 } else { prec };
        let mut scale = 1.0;
        let mut k = 0i64;
        while k < p {
            scale = scale * 10.0;
            k = k + 1i64;
        }
        let total = (v * scale + 0.5) as u64;
        let iscale = scale as u64;
        let ipart = total / iscale;
        let fpart = total % iscale;
        self.push_u64(ipart);
        if p > 0i64 {
            self.push_byte(46u8);
            let mut div = iscale / 10u64;
            let mut rem = fpart;
            while div > 0u64 {
                let d = (rem / div) as u8;
                self.push_byte(48u8 + d);
                rem = rem % div;
                div = div / 10u64;
            }
        }
    }
    fn push_padded(&mut self, s: &String, width: usize, align: u8, fill: u8) {
        if s.len >= width {
            self.push_str(s.as_str());
            return;
        }
        let pad = width - s.len;
        if align == 60u8 {
            self.push_str(s.as_str());
            let mut i = 0usize;
            while i < pad { self.push_byte(fill); i = i + 1usize; }
        } else if align == 94u8 {
            let lpad = pad / 2usize;
            let rpad = pad - lpad;
            let mut i = 0usize;
            while i < lpad { self.push_byte(fill); i = i + 1usize; }
            self.push_str(s.as_str());
            i = 0usize;
            while i < rpad { self.push_byte(fill); i = i + 1usize; }
        } else {
            let mut start = 0usize;
            if fill == 48u8 && s.len > 0usize {
                let b0 = s.byte_at(0usize);
                if b0 == 45u8 || b0 == 43u8 {
                    self.push_byte(b0);
                    start = 1usize;
                }
            }
            let mut i = 0usize;
            while i < pad { self.push_byte(fill); i = i + 1usize; }
            while start < s.len {
                self.push_byte(s.byte_at(start));
                start = start + 1usize;
            }
        }
    }
    fn byte_at(&self, idx: usize) -> u8 {
        assert!(idx < self.len, "String byte_at out of bounds");
        unsafe { blitz_load_u8(self.ptr + idx) }
    }
    fn clone(&self) -> String {
        let mut out = String::with_capacity(self.len);
        let mut i = 0usize;
        while i < self.len {
            out.push_byte(unsafe { blitz_load_u8(self.ptr + i) });
            i = i + 1usize;
        }
        out
    }
    fn eq(&self, other: &String) -> bool {
        if self.len != other.len { return false; }
        let mut i = 0usize;
        while i < self.len {
            if unsafe { blitz_load_u8(self.ptr + i) } != unsafe { blitz_load_u8(other.ptr + i) } {
                return false;
            }
            i = i + 1usize;
        }
        true
    }
    fn starts_with(&self, pat: &str) -> bool {
        let plen = pat.len();
        if plen > self.len { return false; }
        let p = pat.as_ptr();
        let mut i = 0usize;
        while i < plen {
            if unsafe { blitz_load_u8(self.ptr + i) } != unsafe { blitz_load_u8(p + i) } { return false; }
            i = i + 1usize;
        }
        true
    }
    fn ends_with(&self, pat: &str) -> bool {
        let plen = pat.len();
        if plen > self.len { return false; }
        let off = self.len - plen;
        let p = pat.as_ptr();
        let mut i = 0usize;
        while i < plen {
            if unsafe { blitz_load_u8(self.ptr + off + i) } != unsafe { blitz_load_u8(p + i) } { return false; }
            i = i + 1usize;
        }
        true
    }
    fn find(&self, pat: &str) -> Option<usize> {
        let plen = pat.len();
        if plen == 0usize { return Option::Some(0usize); }
        if plen > self.len { return Option::<usize>::None; }
        let p = pat.as_ptr();
        let limit = self.len - plen;
        let mut i = 0usize;
        while i <= limit {
            let mut j = 0usize;
            let mut ok = true;
            while j < plen {
                if unsafe { blitz_load_u8(self.ptr + i + j) } != unsafe { blitz_load_u8(p + j) } {
                    ok = false;
                    break;
                }
                j = j + 1usize;
            }
            if ok { return Option::Some(i); }
            i = i + 1usize;
        }
        Option::<usize>::None
    }
    fn contains(&self, pat: &str) -> bool {
        self.find(pat).is_some()
    }
    fn substr(&self, start: usize, end: usize) -> String {
        assert!(start <= end, "String::substr start > end");
        assert!(end <= self.len, "String::substr end out of bounds");
        let mut out = String::with_capacity(end - start);
        let mut i = start;
        while i < end {
            out.push_byte(unsafe { blitz_load_u8(self.ptr + i) });
            i = i + 1usize;
        }
        out
    }
    fn trim(&self) -> String {
        let mut s = 0usize;
        while s < self.len {
            let b = unsafe { blitz_load_u8(self.ptr + s) };
            if b == 32u8 || b == 9u8 || b == 10u8 || b == 13u8 { s = s + 1usize; } else { break; }
        }
        let mut e = self.len;
        while e > s {
            let b = unsafe { blitz_load_u8(self.ptr + e - 1usize) };
            if b == 32u8 || b == 9u8 || b == 10u8 || b == 13u8 { e = e - 1usize; } else { break; }
        }
        self.substr(s, e)
    }
    fn trim_start(&self) -> String {
        let mut s = 0usize;
        while s < self.len {
            let b = unsafe { blitz_load_u8(self.ptr + s) };
            if b == 32u8 || b == 9u8 || b == 10u8 || b == 13u8 { s = s + 1usize; } else { break; }
        }
        self.substr(s, self.len)
    }
    fn trim_end(&self) -> String {
        let mut e = self.len;
        while e > 0usize {
            let b = unsafe { blitz_load_u8(self.ptr + e - 1usize) };
            if b == 32u8 || b == 9u8 || b == 10u8 || b == 13u8 { e = e - 1usize; } else { break; }
        }
        self.substr(0usize, e)
    }
    fn strip_prefix(&self, pat: &str) -> Option<String> {
        if !self.starts_with(pat) { return Option::<String>::None; }
        Option::Some(self.substr(pat.len(), self.len))
    }
    fn strip_suffix(&self, pat: &str) -> Option<String> {
        if !self.ends_with(pat) { return Option::<String>::None; }
        Option::Some(self.substr(0usize, self.len - pat.len()))
    }
    fn parse_u64(&self) -> Result<u64, i32> {
        let t = self.trim();
        if t.len == 0usize { return Result::<u64, i32>::Err(-1); }
        let mut i = 0usize;
        if unsafe { blitz_load_u8(t.ptr) } == 43u8 { i = 1usize; }
        if i >= t.len { return Result::<u64, i32>::Err(-1); }
        let mut acc = 0u64;
        while i < t.len {
            let b = unsafe { blitz_load_u8(t.ptr + i) };
            if b < 48u8 || b > 57u8 { return Result::<u64, i32>::Err(-2); }
            acc = acc * 10u64 + ((b - 48u8) as u64);
            i = i + 1usize;
        }
        Result::Ok(acc)
    }
    fn parse_usize(&self) -> Result<usize, i32> {
        match self.parse_u64() {
            Result::Ok(v) => Result::Ok(v as usize),
            Result::Err(e) => Result::<usize, i32>::Err(e),
        }
    }
    fn parse_f64(&self) -> Result<f64, i32> {
        let t = self.trim();
        if t.len == 0usize { return Result::<f64, i32>::Err(-1); }
        let mut i = 0usize;
        let mut neg = false;
        let first = unsafe { blitz_load_u8(t.ptr) };
        if first == 45u8 { neg = true; i = 1usize; }
        else if first == 43u8 { i = 1usize; }
        if i >= t.len { return Result::<f64, i32>::Err(-1); }
        let mut acc = 0.0;
        let mut has_digit = false;
        while i < t.len {
            let b = unsafe { blitz_load_u8(t.ptr + i) };
            if b >= 48u8 && b <= 57u8 {
                acc = acc * 10.0 + ((b - 48u8) as f64);
                has_digit = true;
                i = i + 1usize;
            } else { break; }
        }
        if i < t.len && unsafe { blitz_load_u8(t.ptr + i) } == 46u8 {
            i = i + 1usize;
            let mut scale = 0.1;
            while i < t.len {
                let b = unsafe { blitz_load_u8(t.ptr + i) };
                if b >= 48u8 && b <= 57u8 {
                    acc = acc + ((b - 48u8) as f64) * scale;
                    scale = scale * 0.1;
                    has_digit = true;
                    i = i + 1usize;
                } else { break; }
            }
        }
        if !has_digit { return Result::<f64, i32>::Err(-2); }
        if i < t.len && (unsafe { blitz_load_u8(t.ptr + i) } == 101u8 || unsafe { blitz_load_u8(t.ptr + i) } == 69u8) {
            i = i + 1usize;
            let mut eneg = false;
            if i < t.len {
                let eb = unsafe { blitz_load_u8(t.ptr + i) };
                if eb == 45u8 { eneg = true; i = i + 1usize; }
                else if eb == 43u8 { i = i + 1usize; }
            }
            let mut exp = 0i32;
            while i < t.len {
                let b = unsafe { blitz_load_u8(t.ptr + i) };
                if b >= 48u8 && b <= 57u8 { exp = exp * 10 + ((b - 48u8) as i32); i = i + 1usize; }
                else { break; }
            }
            let mut k = 0i32;
            while k < exp {
                if eneg { acc = acc / 10.0; } else { acc = acc * 10.0; }
                k = k + 1;
            }
        }
        if i != t.len { return Result::<f64, i32>::Err(-2); }
        Result::Ok(if neg { -acc } else { acc })
    }
    fn parse_bool(&self) -> Result<bool, i32> {
        let t = self.trim();
        if t.eq_str("true") { return Result::Ok(true); }
        if t.eq_str("false") { return Result::Ok(false); }
        Result::<bool, i32>::Err(-1)
    }
    fn replace(&self, from: &str, to: &str) -> String {
        let flen = from.len();
        if flen == 0usize { return self.clone(); }
        let fp = from.as_ptr();
        let mut out = String::with_capacity(self.len);
        let mut i = 0usize;
        while i < self.len {
            if i + flen <= self.len {
                let mut j = 0usize;
                let mut ok = true;
                while j < flen {
                    if unsafe { blitz_load_u8(self.ptr + i + j) } != unsafe { blitz_load_u8(fp + j) } {
                        ok = false;
                        break;
                    }
                    j = j + 1usize;
                }
                if ok {
                    out.push_str(to);
                    i = i + flen;
                    continue;
                }
            }
            out.push_byte(unsafe { blitz_load_u8(self.ptr + i) });
            i = i + 1usize;
        }
        out
    }
    fn to_uppercase(&self) -> String {
        let mut out = String::with_capacity(self.len);
        let mut i = 0usize;
        while i < self.len {
            let b = unsafe { blitz_load_u8(self.ptr + i) };
            if b >= 97u8 && b <= 122u8 { out.push_byte(b - 32u8); } else { out.push_byte(b); }
            i = i + 1usize;
        }
        out
    }
    fn to_lowercase(&self) -> String {
        let mut out = String::with_capacity(self.len);
        let mut i = 0usize;
        while i < self.len {
            let b = unsafe { blitz_load_u8(self.ptr + i) };
            if b >= 65u8 && b <= 90u8 { out.push_byte(b + 32u8); } else { out.push_byte(b); }
            i = i + 1usize;
        }
        out
    }
    fn parse_i64(&self) -> Result<i64, i32> {
        let t = self.trim();
        if t.len == 0usize { return Result::<i64, i32>::Err(-1); }
        let mut i = 0usize;
        let mut neg = false;
        let first = unsafe { blitz_load_u8(t.ptr) };
        if first == 45u8 { neg = true; i = 1usize; }
        else if first == 43u8 { i = 1usize; }
        if i >= t.len { return Result::<i64, i32>::Err(-1); }
        let mut acc = 0i64;
        while i < t.len {
            let b = unsafe { blitz_load_u8(t.ptr + i) };
            if b < 48u8 || b > 57u8 { return Result::<i64, i32>::Err(-2); }
            acc = acc * 10i64 + ((b - 48u8) as i64);
            i = i + 1usize;
        }
        Result::Ok(if neg { -acc } else { acc })
    }
    fn parse_i32(&self) -> Result<i32, i32> {
        match self.parse_i64() {
            Result::Ok(v) => Result::Ok(v as i32),
            Result::Err(e) => Result::<i32, i32>::Err(e),
        }
    }
    fn split_count(&self, delim: u8) -> usize {
        let mut count = 1usize;
        let mut i = 0usize;
        while i < self.len {
            if unsafe { blitz_load_u8(self.ptr + i) } == delim { count = count + 1usize; }
            i = i + 1usize;
        }
        count
    }
    fn split_nth(&self, delim: u8, target: usize) -> String {
        let mut cur = 0usize;
        let mut start = 0usize;
        let mut i = 0usize;
        while i <= self.len {
            let at_end = i == self.len;
            if at_end || unsafe { blitz_load_u8(self.ptr + i) } == delim {
                if cur == target {
                    return self.substr(start, i);
                }
                cur = cur + 1usize;
                start = i + 1usize;
            }
            i = i + 1usize;
        }
        String::new()
    }
    fn pop(&mut self) -> Option<u8> {
        if self.len == 0usize { return Option::<u8>::None; }
        self.len = self.len - 1usize;
        Option::Some(unsafe { blitz_load_u8(self.ptr + self.len) })
    }
    fn repeat(&self, n: usize) -> String {
        let mut out = String::with_capacity(self.len * n);
        let mut k = 0usize;
        while k < n {
            let mut i = 0usize;
            while i < self.len {
                out.push_byte(unsafe { blitz_load_u8(self.ptr + i) });
                i = i + 1usize;
            }
            k = k + 1usize;
        }
        out
    }
    fn lines_count(&self) -> usize {
        if self.len == 0usize { return 0usize; }
        let mut count = 1usize;
        let mut i = 0usize;
        while i < self.len {
            if unsafe { blitz_load_u8(self.ptr + i) } == 10u8 && i + 1usize < self.len {
                count = count + 1usize;
            }
            i = i + 1usize;
        }
        count
    }
    fn line_nth(&self, target: usize) -> String {
        let mut cur = 0usize;
        let mut start = 0usize;
        let mut i = 0usize;
        while i <= self.len {
            let at_end = i == self.len;
            if at_end || unsafe { blitz_load_u8(self.ptr + i) } == 10u8 {
                if cur == target {
                    let mut end = i;
                    if end > start && unsafe { blitz_load_u8(self.ptr + end - 1usize) } == 13u8 {
                        end = end - 1usize;
                    }
                    return self.substr(start, end);
                }
                cur = cur + 1usize;
                start = i + 1usize;
            }
            i = i + 1usize;
        }
        String::new()
    }
    fn write_str(&mut self, s: &str) -> Result<(), i32> {
        self.push_str(s);
        Result::Ok(())
    }
}
"#;

const PRELUDE_POLL: &str = r#"
enum Poll<T> {
    Ready(T),
    Pending,
}
"#;

const PRELUDE_ASYNC_RT: &str = r#"
struct Context {
    _u: i32,
}
fn block_on<F: Future>(mut fut: F) -> F::Output {
    loop {
        match fut.poll() {
            Poll::Ready(v) => return v,
            Poll::Pending => {}
        }
    }
}
fn join2<A: Future, B: Future>(mut a: A, mut b: B) -> (A::Output, B::Output) {
    let va = block_on(a);
    let vb = block_on(b);
    (va, vb)
}
fn select2<A: Future, B: Future>(mut a: A, mut b: B) -> Result<A::Output, B::Output> {
    loop {
        match a.poll() {
            Poll::Ready(va) => return Result::Ok(va),
            Poll::Pending => {}
        }
        match b.poll() {
            Poll::Ready(vb) => return Result::Err(vb),
            Poll::Pending => {}
        }
    }
}
"#;

const PRELUDE_PROC_MACRO: &str = r#"
struct TokenStream {
    ptr: usize,
    len: usize,
    cap: usize,
}
impl TokenStream {
    fn new() -> TokenStream {
        TokenStream { ptr: 0usize, len: 0usize, cap: 0usize }
    }
    fn from_str(s: &str) -> Result<TokenStream, i32> {
        let n = s.len();
        if n == 0usize {
            return Result::Ok(TokenStream { ptr: 0usize, len: 0usize, cap: 0usize });
        }
        let p = unsafe { blitz_alloc_bytes(n) };
        let src = s.as_ptr();
        let mut i = 0usize;
        while i < n {
            unsafe { blitz_store_u8(p + i, blitz_load_u8(src + i)); }
            i = i + 1usize;
        }
        Result::Ok(TokenStream { ptr: p, len: n, cap: n })
    }
    fn to_string(&self) -> String {
        let mut out = String::with_capacity(self.len);
        let mut i = 0usize;
        while i < self.len {
            out.push_byte(unsafe { blitz_load_u8(self.ptr + i) });
            i = i + 1usize;
        }
        out
    }
    fn as_str(&self) -> &str {
        self.to_string().as_str()
    }
    fn is_empty(&self) -> bool {
        self.len == 0usize
    }
    fn push_str(&mut self, s: &str) {
        let mut cur = self.to_string();
        cur.push_str(s);
        let next = TokenStream::from_str(cur.as_str()).unwrap();
        self.ptr = next.ptr;
        self.len = next.len;
        self.cap = next.cap;
    }
    fn extend(&mut self, other: TokenStream) {
        let s = other.to_string();
        if !s.is_empty() {
            if !self.is_empty() {
                self.push_str(" ");
            }
            self.push_str(s.as_str());
        }
    }
    fn into_trees(&self) -> Vec<TokenTree> {
        let mut out: Vec<TokenTree> = Vec::new();
        let s = self.to_string();
        let ss = s.as_str();
        let n = ss.len();
        let mut i = 0usize;
        while i < n {
            let b = ss.byte_at(i);
            if b == 32u8 || b == 9u8 || b == 10u8 || b == 13u8 {
                i = i + 1usize;
                continue;
            }
            if (b >= 65u8 && b <= 90u8) || (b >= 97u8 && b <= 122u8) || b == 95u8 {
                let start = i;
                while i < n {
                    let c = ss.byte_at(i);
                    if (c >= 65u8 && c <= 90u8) || (c >= 97u8 && c <= 122u8) || (c >= 48u8 && c <= 57u8) || c == 95u8 {
                        i = i + 1usize;
                    } else {
                        break;
                    }
                }
                let word = s.substr(start, i);
                out.push(TokenTree { kind: 1u8, text: word, ch: 0u8 });
            } else if b >= 48u8 && b <= 57u8 {
                let start = i;
                while i < n {
                    let c = ss.byte_at(i);
                    if (c >= 48u8 && c <= 57u8) || c == 95u8 {
                        i = i + 1usize;
                    } else {
                        break;
                    }
                }
                out.push(TokenTree { kind: 2u8, text: s.substr(start, i), ch: 0u8 });
            } else {
                let mut ps = String::new();
                ps.push_byte(b);
                out.push(TokenTree { kind: 3u8, text: ps, ch: b });
                i = i + 1usize;
            }
        }
        out
    }
}
enum Delimiter {
    Parenthesis,
    Brace,
    Bracket,
    None,
}
enum Spacing {
    Alone,
    Joint,
}
struct Span {
    line: usize,
}
impl Span {
    fn call_site() -> Span {
        Span { line: 0usize }
    }
    fn join(&self, _other: Span) -> Option<Span> {
        Option::Some(Span { line: self.line })
    }
}
struct Group {
    delim: u8,
    text: String,
}
impl Group {
    fn new(delim: Delimiter, stream: TokenStream) -> Group {
        let d = match delim {
            Delimiter::Parenthesis => 1u8,
            Delimiter::Brace => 2u8,
            Delimiter::Bracket => 3u8,
            Delimiter::None => 0u8,
        };
        let inner = stream.to_string();
        let mut out = String::new();
        if d == 1u8 { out.push_str("("); out.push_str(inner.as_str()); out.push_str(")"); }
        else if d == 2u8 { out.push_str("{"); out.push_str(inner.as_str()); out.push_str("}"); }
        else if d == 3u8 { out.push_str("["); out.push_str(inner.as_str()); out.push_str("]"); }
        else { out.push_str(inner.as_str()); }
        Group { delim: d, text: out }
    }
    fn to_string(&self) -> String {
        self.text.clone()
    }
}
struct Ident {
    text: String,
}
impl Ident {
    fn new(name: &str, _span: Span) -> Ident {
        Ident { text: String::from(name) }
    }
    fn to_string(&self) -> String {
        self.text.clone()
    }
}
struct Punct {
    ch: u8,
    spacing: u8,
}
impl Punct {
    fn new(ch: u8, spacing: Spacing) -> Punct {
        let sp = match spacing { Spacing::Alone => 0u8, Spacing::Joint => 1u8 };
        Punct { ch: ch, spacing: sp }
    }
    fn as_char(&self) -> u8 {
        self.ch
    }
}
struct Literal {
    text: String,
}
impl Literal {
    fn string(s: &str) -> Literal {
        let mut out = String::from("\"");
        out.push_str(s);
        out.push_str("\"");
        Literal { text: out }
    }
    fn i32_unsuffixed(n: i32) -> Literal {
        Literal { text: format!("{}", n) }
    }
    fn to_string(&self) -> String {
        self.text.clone()
    }
}
struct TokenTree {
    kind: u8,
    text: String,
    ch: u8,
}
impl TokenTree {
    fn is_ident(&self) -> bool { self.kind == 1u8 }
    fn is_literal(&self) -> bool { self.kind == 2u8 }
    fn is_punct(&self) -> bool { self.kind == 3u8 }
    fn to_string(&self) -> String {
        self.text.clone()
    }
}
"#;

const PRELUDE_FORMATTER: &str = r#"
struct Formatter {
    ptr: usize,
    len: usize,
    cap: usize,
}
impl Formatter {
    fn new() -> Formatter {
        Formatter { ptr: 0usize, len: 0usize, cap: 0usize }
    }
    fn write_str(&mut self, s: &str) -> Result<(), i32> {
        self.push_str(s);
        Result::Ok(())
    }
    fn push_str(&mut self, s: &str) {
        let add = s.len();
        if add == 0usize { return; }
        let needed = self.len + add;
        if needed > self.cap {
            let mut new_cap = if self.cap == 0usize { 16usize } else { self.cap };
            while new_cap < needed { new_cap = new_cap * 2usize; }
            let new_ptr = unsafe { blitz_alloc_bytes(new_cap) };
            let mut i = 0usize;
            while i < self.len {
                unsafe { blitz_store_u8(new_ptr + i, blitz_load_u8(self.ptr + i)); }
                i = i + 1usize;
            }
            if self.cap > 0usize {
                unsafe { blitz_free_bytes(self.ptr, self.cap); }
            }
            self.ptr = new_ptr;
            self.cap = new_cap;
        }
        let sp = s.as_ptr();
        let mut j = 0usize;
        while j < add {
            unsafe { blitz_store_u8(self.ptr + self.len + j, blitz_load_u8(sp + j)); }
            j = j + 1usize;
        }
        self.len = needed;
    }
    fn into_string(self) -> String {
        String { ptr: self.ptr, len: self.len, cap: self.cap }
    }
}
"#;

fn vec_elem_spec(elem: &str) -> Option<(usize, &'static str, &'static str, bool)> {
    Some(match elem {
        "i8" => (1, "blitz_load_i8", "blitz_store_i8", false),
        "u8" => (1, "blitz_load_u8", "blitz_store_u8", false),
        "bool" => (1, "blitz_load_u8", "blitz_store_u8", true),
        "i16" => (2, "blitz_load_i16", "blitz_store_i16", false),
        "u16" => (2, "blitz_load_u16", "blitz_store_u16", false),
        "i32" => (4, "blitz_load_i32", "blitz_store_i32", false),
        "u32" => (4, "blitz_load_u32", "blitz_store_u32", false),
        "f32" => (4, "blitz_load_f32", "blitz_store_f32", false),
        "i64" => (8, "blitz_load_i64", "blitz_store_i64", false),
        "u64" => (8, "blitz_load_u64", "blitz_store_u64", false),
        "isize" => (8, "blitz_load_isize", "blitz_store_isize", false),
        "usize" => (8, "blitz_load_usize", "blitz_store_usize", false),
        "f64" => (8, "blitz_load_f64", "blitz_store_f64", false),
        _ => return None,
    })
}

fn generate_vec_source_with_codec(
    mangled: &str,
    elem: &str,
    sz: usize,
    load_body: &str,
    store_body: &str,
    extra_helpers: &str,
) -> String {
    format!(r#"
struct {mangled} {{
    ptr: usize,
    len: usize,
    cap: usize,
}}
impl {mangled} {{
    {extra_helpers}
    fn __load_elem(addr: usize) -> {elem} {{
        {load_body}
    }}
    fn __store_elem(addr: usize, val: {elem}) {{
        {store_body}
    }}
    fn new() -> {mangled} {{
        {mangled} {{ ptr: 0usize, len: 0usize, cap: 0usize }}
    }}
    fn with_capacity(cap: usize) -> {mangled} {{
        if cap == 0usize {{
            return {mangled} {{ ptr: 0usize, len: 0usize, cap: 0usize }};
        }}
        let ptr = unsafe {{ blitz_alloc_bytes(cap * {sz}usize) }};
        {mangled} {{ ptr: ptr, len: 0usize, cap: cap }}
    }}
    fn len(&self) -> usize {{ self.len }}
    fn capacity(&self) -> usize {{ self.cap }}
    fn is_empty(&self) -> bool {{ self.len == 0usize }}
    fn clear(&mut self) {{ self.len = 0usize; }}
    fn push(&mut self, val: {elem}) {{
        let sz_bytes = {sz}usize;
        if self.len == self.cap {{
            let new_cap = if self.cap == 0usize {{ 8usize }} else {{ self.cap * 2usize }};
            let new_ptr = unsafe {{ blitz_alloc_bytes(new_cap * sz_bytes) }};
            let mut i = 0usize;
            while i < self.len {{
                let off = i * sz_bytes;
                let item = {mangled}::__load_elem(self.ptr + off);
                {mangled}::__store_elem(new_ptr + off, item);
                i = i + 1usize;
            }}
            if self.cap > 0usize {{
                unsafe {{ blitz_free_bytes(self.ptr, self.cap * sz_bytes); }}
            }}
            self.ptr = new_ptr;
            self.cap = new_cap;
        }}
        {mangled}::__store_elem(self.ptr + self.len * sz_bytes, val);
        self.len = self.len + 1usize;
    }}
    fn pop(&mut self) -> Option<{elem}> {{
        let sz_bytes = {sz}usize;
        if self.len == 0usize {{
            return Option::<{elem}>::None;
        }}
        self.len = self.len - 1usize;
        let v = {mangled}::__load_elem(self.ptr + self.len * sz_bytes);
        Option::Some(v)
    }}
    fn get(&self, idx: usize) -> Option<{elem}> {{
        let sz_bytes = {sz}usize;
        if idx >= self.len {{
            return Option::<{elem}>::None;
        }}
        let v = {mangled}::__load_elem(self.ptr + idx * sz_bytes);
        Option::Some(v)
    }}
    fn at(&self, idx: usize) -> {elem} {{
        let sz_bytes = {sz}usize;
        assert!(idx < self.len, "Vec index out of bounds");
        {mangled}::__load_elem(self.ptr + idx * sz_bytes)
    }}
    fn set(&mut self, idx: usize, val: {elem}) {{
        let sz_bytes = {sz}usize;
        assert!(idx < self.len, "Vec index out of bounds");
        {mangled}::__store_elem(self.ptr + idx * sz_bytes, val);
    }}
    fn first(&self) -> Option<{elem}> {{
        if self.len == 0usize {{ return Option::<{elem}>::None; }}
        Option::Some({mangled}::__load_elem(self.ptr))
    }}
    fn last(&self) -> Option<{elem}> {{
        if self.len == 0usize {{ return Option::<{elem}>::None; }}
        Option::Some({mangled}::__load_elem(self.ptr + (self.len - 1usize) * {sz}usize))
    }}
    fn swap(&mut self, a: usize, b: usize) {{
        assert!(a < self.len && b < self.len, "Vec swap out of bounds");
        if a == b {{ return; }}
        let va = {mangled}::__load_elem(self.ptr + a * {sz}usize);
        let vb = {mangled}::__load_elem(self.ptr + b * {sz}usize);
        {mangled}::__store_elem(self.ptr + a * {sz}usize, vb);
        {mangled}::__store_elem(self.ptr + b * {sz}usize, va);
    }}
    fn reverse(&mut self) {{
        if self.len <= 1usize {{ return; }}
        let mut lo = 0usize;
        let mut hi = self.len - 1usize;
        while lo < hi {{
            self.swap(lo, hi);
            lo = lo + 1usize;
            hi = hi - 1usize;
        }}
    }}
    fn remove(&mut self, idx: usize) -> {elem} {{
        assert!(idx < self.len, "Vec remove out of bounds");
        let val = {mangled}::__load_elem(self.ptr + idx * {sz}usize);
        let mut i = idx;
        while i + 1usize < self.len {{
            let next_v = {mangled}::__load_elem(self.ptr + (i + 1usize) * {sz}usize);
            {mangled}::__store_elem(self.ptr + i * {sz}usize, next_v);
            i = i + 1usize;
        }}
        self.len = self.len - 1usize;
        val
    }}
    fn insert(&mut self, idx: usize, val: {elem}) {{
        assert!(idx <= self.len, "Vec insert out of bounds");
        self.push(val);
        let mut i = self.len - 1usize;
        while i > idx {{
            self.swap(i - 1usize, i);
            i = i - 1usize;
        }}
    }}
    fn clone(&self) -> {mangled} {{
        let mut out = {mangled}::with_capacity(self.len);
        let mut i = 0usize;
        while i < self.len {{
            out.push({mangled}::__load_elem(self.ptr + i * {sz}usize));
            i = i + 1usize;
        }}
        out
    }}
    fn extend(&mut self, other: &{mangled}) {{
        let mut i = 0usize;
        while i < other.len {{
            self.push({mangled}::__load_elem(other.ptr + i * {sz}usize));
            i = i + 1usize;
        }}
    }}
    fn free(&mut self) {{
        if self.cap > 0usize {{
            unsafe {{ blitz_free_bytes(self.ptr, self.cap * {sz}usize); }}
            self.ptr = 0usize;
            self.len = 0usize;
            self.cap = 0usize;
        }}
    }}
    fn drop(&mut self) {{
        self.free();
    }}
}}
"#)
}

fn generate_slice_source_with_codec(
    mangled: &str,
    elem: &str,
    sz: usize,
    load_body: &str,
    store_body: &str,
    extra_helpers: &str,
) -> String {
    format!(r#"
struct {mangled} {{
    ptr: usize,
    len: usize,
}}
impl {mangled} {{
    {extra_helpers}
    fn __load_elem(addr: usize) -> {elem} {{
        {load_body}
    }}
    fn __store_elem(addr: usize, val: {elem}) {{
        {store_body}
    }}
    fn set(&mut self, idx: usize, val: {elem}) {{
        assert!(idx < self.len, "slice index out of bounds");
        {mangled}::__store_elem(self.ptr + idx * {sz}usize, val);
    }}
    fn len(&self) -> usize {{ self.len }}
    fn is_empty(&self) -> bool {{ self.len == 0usize }}
    fn at(&self, idx: usize) -> {elem} {{
        assert!(idx < self.len, "slice index out of bounds");
        {mangled}::__load_elem(self.ptr + idx * {sz}usize)
    }}
    fn get(&self, idx: usize) -> Option<{elem}> {{
        if idx >= self.len {{
            return Option::<{elem}>::None;
        }}
        Option::Some({mangled}::__load_elem(self.ptr + idx * {sz}usize))
    }}
    fn first(&self) -> Option<{elem}> {{
        if self.len == 0usize {{ return Option::<{elem}>::None; }}
        Option::Some({mangled}::__load_elem(self.ptr))
    }}
    fn last(&self) -> Option<{elem}> {{
        if self.len == 0usize {{ return Option::<{elem}>::None; }}
        Option::Some({mangled}::__load_elem(self.ptr + (self.len - 1usize) * {sz}usize))
    }}
    fn slice(&self, start: usize, end: usize) -> {mangled} {{
        assert!(start <= end, "slice start > end");
        assert!(end <= self.len, "slice end out of bounds");
        {mangled} {{ ptr: self.ptr + start * {sz}usize, len: end - start }}
    }}
}}
"#)
}

fn generate_vec_iter_source(mangled: &str, vec_ty: &str, elem: &str) -> String {
    let sum_method = match elem {
        "i8" | "i16" | "i32" | "i64" | "isize"
        | "u8" | "u16" | "u32" | "u64" | "usize" => format!(
            "    fn sum(self) -> {elem} {{\n        let mut src = self.data;\n        let mut acc: {elem} = 0{elem};\n        let mut i = self.pos;\n        while i < src.len() {{\n            acc = acc + src.at(i);\n            i = i + 1usize;\n        }}\n        acc\n    }}\n"
        ),
        "f32" | "f64" => format!(
            "    fn sum(self) -> {elem} {{\n        let mut src = self.data;\n        let mut acc: {elem} = 0.0{elem};\n        let mut i = self.pos;\n        while i < src.len() {{\n            acc = acc + src.at(i);\n            i = i + 1usize;\n        }}\n        acc\n    }}\n"
        ),
        _ => String::new(),
    };
    let min_max_methods = match elem {
        "i8" | "i16" | "i32" | "i64" | "isize"
        | "u8" | "u16" | "u32" | "u64" | "usize"
        | "f32" | "f64" => format!(
            "    fn min(self) -> Option<{elem}> {{\n        let mut src = self.data;\n        if self.pos >= src.len() {{ return Option::<{elem}>::None; }}\n        let mut best = src.at(self.pos);\n        let mut i = self.pos + 1usize;\n        while i < src.len() {{\n            let v = src.at(i);\n            if v < best {{ best = v; }}\n            i = i + 1usize;\n        }}\n        Option::Some(best)\n    }}\n    fn max(self) -> Option<{elem}> {{\n        let mut src = self.data;\n        if self.pos >= src.len() {{ return Option::<{elem}>::None; }}\n        let mut best = src.at(self.pos);\n        let mut i = self.pos + 1usize;\n        while i < src.len() {{\n            let v = src.at(i);\n            if v > best {{ best = v; }}\n            i = i + 1usize;\n        }}\n        Option::Some(best)\n    }}\n"
        ),
        _ => String::new(),
    };
    let eq_method = if vec_elem_spec(elem).is_some() || matches!(elem, "String" | "&str" | "&'static str") {
        format!(
            "    fn eq(self, other: {mangled}) -> bool {{\n        let mut a = self.data;\n        let mut b = other.data;\n        let na = if self.pos >= a.len() {{ 0usize }} else {{ a.len() - self.pos }};\n        let nb = if other.pos >= b.len() {{ 0usize }} else {{ b.len() - other.pos }};\n        if na != nb {{ return false; }}\n        let mut i = 0usize;\n        while i < na {{\n            if a.at(self.pos + i) != b.at(other.pos + i) {{ return false; }}\n            i = i + 1usize;\n        }}\n        true\n    }}\n"
        )
    } else {
        String::new()
    };
    format!(r#"
struct {mangled} {{
    data: {vec_ty},
    pos: usize,
}}
impl {mangled} {{
    fn clone(&self) -> {mangled} {{
        {mangled} {{ data: self.data.clone(), pos: self.pos }}
    }}
    fn next(&mut self) -> Option<{elem}> {{
        if self.pos >= self.data.len() {{
            return Option::<{elem}>::None;
        }}
        let item = self.data.at(self.pos);
        self.pos = self.pos + 1usize;
        Option::Some(item)
    }}
    fn skip(self, n: usize) -> {mangled} {{
        let next_pos = if self.pos + n > self.data.len() {{ self.data.len() }} else {{ self.pos + n }};
        {mangled} {{ data: {vec_ty} {{ ptr: self.data.ptr, len: self.data.len, cap: self.data.cap }}, pos: next_pos }}
    }}
    fn take(self, n: usize) -> {mangled} {{
        let avail = if self.pos >= self.data.len() {{ 0usize }} else {{ self.data.len() - self.pos }};
        let keep = if n < avail {{ n }} else {{ avail }};
        let mut src = self.data;
        let mut out = {vec_ty}::with_capacity(keep);
        let mut i = 0usize;
        while i < keep {{
            out.push(src.at(self.pos + i));
            i = i + 1usize;
        }}
        {mangled} {{ data: out, pos: 0usize }}
    }}
    fn count(self) -> usize {{
        let mut src = self.data;
        if self.pos >= src.len() {{ return 0usize; }}
        src.len() - self.pos
    }}
    fn collect(self) -> {vec_ty} {{
        if self.pos == 0usize {{
            return {vec_ty} {{ ptr: self.data.ptr, len: self.data.len, cap: self.data.cap }};
        }}
        let mut src = self.data;
        let mut out = {vec_ty}::with_capacity(src.len() - self.pos);
        let mut i = self.pos;
        while i < src.len() {{
            out.push(src.at(i));
            i = i + 1usize;
        }}
        out
    }}
    fn nth(&mut self, n: usize) -> Option<{elem}> {{
        let idx = self.pos + n;
        if idx >= self.data.len() {{
            self.pos = self.data.len();
            return Option::<{elem}>::None;
        }}
        self.pos = idx + 1usize;
        Option::Some(self.data.at(idx))
    }}
    fn last(self) -> Option<{elem}> {{
        let mut src = self.data;
        if self.pos >= src.len() {{ return Option::<{elem}>::None; }}
        Option::Some(src.at(src.len() - 1usize))
    }}
    fn rev(self) -> {mangled} {{
        let mut src = self.data;
        let avail = if self.pos >= src.len() {{ 0usize }} else {{ src.len() - self.pos }};
        let mut out = {vec_ty}::with_capacity(avail);
        let mut i = src.len();
        while i > self.pos {{
            i = i - 1usize;
            out.push(src.at(i));
        }}
        {mangled} {{ data: out, pos: 0usize }}
    }}
    fn cloned(self) -> {mangled} {{ self }}
    fn copied(self) -> {mangled} {{ self }}
    fn into_iter(self) -> {mangled} {{ self }}
    fn peekable(self) -> {mangled} {{ self }}
    fn peek(&self) -> Option<{elem}> {{
        if self.pos >= self.data.len() {{
            return Option::<{elem}>::None;
        }}
        Option::Some(self.data.at(self.pos))
    }}
{eq_method}
{sum_method}
{min_max_methods}
    fn drop(&mut self) {{
        self.data.free();
    }}
}}
"#)
}

fn generate_vec_source(mangled: &str, elem: &str) -> Result<String, String> {
    let (sz, load_fn, store_fn, is_bool) = vec_elem_spec(elem)
        .ok_or_else(|| format!("Vec<{elem}> currently supports scalar element types (i8..i64, u8..u64, isize, usize, f32, f64, bool)"))?;
    let mk_load = |addr: &str| -> String {
        if is_bool { format!("{load_fn}({addr}) != 0u8") } else { format!("{load_fn}({addr})") }
    };
    let mk_store = |addr: &str, val: &str| -> String {
        if is_bool { format!("{store_fn}({addr}, if {val} {{ 1u8 }} else {{ 0u8 }})") } else { format!("{store_fn}({addr}, {val})") }
    };
    let copy_load = mk_load("self.ptr + off");
    let copy_store = mk_store("new_ptr + off", "item");
    let push_store = mk_store("self.ptr + self.len * sz_bytes", "val");
    let pop_load = mk_load("self.ptr + self.len * sz_bytes");
    let idx_load = mk_load("self.ptr + idx * sz_bytes");
    let idx_store = mk_store("self.ptr + idx * sz_bytes", "val");
    let sort_method = if !is_bool {
        format!(
            "    fn sort(&mut self) {{\n        if self.len <= 1usize {{ return; }}\n        let mut gap = self.len / 2usize;\n        while gap > 0usize {{\n            let mut i = gap;\n            while i < self.len {{\n                let key = self.at(i);\n                let mut j = i;\n                while j >= gap && self.at(j - gap) > key {{\n                    let prev = self.at(j - gap);\n                    self.set(j, prev);\n                    j = j - gap;\n                }}\n                self.set(j, key);\n                i = i + 1usize;\n            }}\n            gap = gap / 2usize;\n        }}\n    }}\n"
        )
    } else {
        String::new()
    };
    Ok(format!(r#"
struct {mangled} {{
    ptr: usize,
    len: usize,
    cap: usize,
}}
impl {mangled} {{
    fn new() -> {mangled} {{
        {mangled} {{ ptr: 0usize, len: 0usize, cap: 0usize }}
    }}
    fn with_capacity(cap: usize) -> {mangled} {{
        if cap == 0usize {{
            return {mangled} {{ ptr: 0usize, len: 0usize, cap: 0usize }};
        }}
        let ptr = unsafe {{ blitz_alloc_bytes(cap * {sz}usize) }};
        {mangled} {{ ptr: ptr, len: 0usize, cap: cap }}
    }}
    fn len(&self) -> usize {{ self.len }}
    fn capacity(&self) -> usize {{ self.cap }}
    fn is_empty(&self) -> bool {{ self.len == 0usize }}
    fn clear(&mut self) {{ self.len = 0usize; }}
    fn push(&mut self, val: {elem}) {{
        let sz_bytes = {sz}usize;
        if self.len == self.cap {{
            let new_cap = if self.cap == 0usize {{ 8usize }} else {{ self.cap * 2usize }};
            let new_ptr = unsafe {{ blitz_alloc_bytes(new_cap * sz_bytes) }};
            let mut i = 0usize;
            while i < self.len {{
                let off = i * sz_bytes;
                let item = unsafe {{ {copy_load} }};
                unsafe {{ {copy_store}; }}
                i = i + 1usize;
            }}
            if self.cap > 0usize {{
                unsafe {{ blitz_free_bytes(self.ptr, self.cap * sz_bytes); }}
            }}
            self.ptr = new_ptr;
            self.cap = new_cap;
        }}
        unsafe {{ {push_store}; }}
        self.len = self.len + 1usize;
    }}
    fn pop(&mut self) -> Option<{elem}> {{
        let sz_bytes = {sz}usize;
        if self.len == 0usize {{
            return Option::<{elem}>::None;
        }}
        self.len = self.len - 1usize;
        let v = unsafe {{ {pop_load} }};
        Option::Some(v)
    }}
    fn get(&self, idx: usize) -> Option<{elem}> {{
        let sz_bytes = {sz}usize;
        if idx >= self.len {{
            return Option::<{elem}>::None;
        }}
        let v = unsafe {{ {idx_load} }};
        Option::Some(v)
    }}
    fn at(&self, idx: usize) -> {elem} {{
        let sz_bytes = {sz}usize;
        assert!(idx < self.len, "Vec index out of bounds");
        unsafe {{ {idx_load} }}
    }}
    fn set(&mut self, idx: usize, val: {elem}) {{
        let sz_bytes = {sz}usize;
        assert!(idx < self.len, "Vec index out of bounds");
        unsafe {{ {idx_store}; }}
    }}
    fn first(&self) -> Option<{elem}> {{
        if self.len == 0usize {{ return Option::<{elem}>::None; }}
        Option::Some(self.at(0usize))
    }}
    fn last(&self) -> Option<{elem}> {{
        if self.len == 0usize {{ return Option::<{elem}>::None; }}
        Option::Some(self.at(self.len - 1usize))
    }}
    fn contains(&self, target: {elem}) -> bool {{
        let mut i = 0usize;
        while i < self.len {{
            if self.at(i) == target {{ return true; }}
            i = i + 1usize;
        }}
        false
    }}
    fn swap(&mut self, a: usize, b: usize) {{
        assert!(a < self.len && b < self.len, "Vec swap out of bounds");
        if a == b {{ return; }}
        let va = self.at(a);
        let vb = self.at(b);
        self.set(a, vb);
        self.set(b, va);
    }}
    fn reverse(&mut self) {{
        if self.len <= 1usize {{ return; }}
        let mut lo = 0usize;
        let mut hi = self.len - 1usize;
        while lo < hi {{
            self.swap(lo, hi);
            lo = lo + 1usize;
            hi = hi - 1usize;
        }}
    }}
    fn remove(&mut self, idx: usize) -> {elem} {{
        assert!(idx < self.len, "Vec remove out of bounds");
        let val = self.at(idx);
        let mut i = idx;
        while i + 1usize < self.len {{
            let nv = self.at(i + 1usize);
            self.set(i, nv);
            i = i + 1usize;
        }}
        self.len = self.len - 1usize;
        val
    }}
    fn insert(&mut self, idx: usize, val: {elem}) {{
        assert!(idx <= self.len, "Vec insert out of bounds");
        self.push(val);
        let mut i = self.len - 1usize;
        while i > idx {{
            self.swap(i - 1usize, i);
            i = i - 1usize;
        }}
    }}
    fn clone(&self) -> {mangled} {{
        let mut out = {mangled}::with_capacity(self.len);
        let mut i = 0usize;
        while i < self.len {{
            out.push(self.at(i));
            i = i + 1usize;
        }}
        out
    }}
    fn extend(&mut self, other: &{mangled}) {{
        let mut i = 0usize;
        while i < other.len {{
            self.push(other.at(i));
            i = i + 1usize;
        }}
    }}
{sort_method}
    fn free(&mut self) {{
        if self.cap > 0usize {{
            unsafe {{ blitz_free_bytes(self.ptr, self.cap * {sz}usize); }}
            self.ptr = 0usize;
            self.len = 0usize;
            self.cap = 0usize;
        }}
    }}
    fn drop(&mut self) {{
        self.free();
    }}
}}
"#))
}


fn generate_vec_deque_source(
    mangled: &str,
    elem: &str,
    sz: usize,
    load_body: &str,
    store_body: &str,
    extra_helpers: &str,
) -> String {
    format!(r#"
struct {mangled} {{
    ptr: usize,
    head: usize,
    len: usize,
    cap: usize,
}}
impl {mangled} {{
    {extra_helpers}
    fn __load_elem(addr: usize) -> {elem} {{ {load_body} }}
    fn __store_elem(addr: usize, val: {elem}) {{ {store_body} }}
    fn new() -> {mangled} {{
        {mangled} {{ ptr: 0usize, head: 0usize, len: 0usize, cap: 0usize }}
    }}
    fn len(&self) -> usize {{ self.len }}
    fn is_empty(&self) -> bool {{ self.len == 0usize }}
    fn clear(&mut self) {{ self.head = 0usize; self.len = 0usize; }}
    fn __grow(&mut self) {{
        let new_cap = if self.cap == 0usize {{ 8usize }} else {{ self.cap * 2usize }};
        let new_ptr = unsafe {{ blitz_alloc_bytes(new_cap * {sz}usize) }};
        let mut i = 0usize;
        while i < self.len {{
            let src_idx = (self.head + i) % self.cap;
            let item = {mangled}::__load_elem(self.ptr + src_idx * {sz}usize);
            {mangled}::__store_elem(new_ptr + i * {sz}usize, item);
            i = i + 1usize;
        }}
        if self.cap > 0usize {{
            unsafe {{ blitz_free_bytes(self.ptr, self.cap * {sz}usize); }}
        }}
        self.ptr = new_ptr;
        self.head = 0usize;
        self.cap = new_cap;
    }}
    fn push_back(&mut self, val: {elem}) {{
        if self.len == self.cap {{ self.__grow(); }}
        let tail = (self.head + self.len) % self.cap;
        {mangled}::__store_elem(self.ptr + tail * {sz}usize, val);
        self.len = self.len + 1usize;
    }}
    fn push_front(&mut self, val: {elem}) {{
        if self.len == self.cap {{ self.__grow(); }}
        self.head = if self.head == 0usize {{ self.cap - 1usize }} else {{ self.head - 1usize }};
        {mangled}::__store_elem(self.ptr + self.head * {sz}usize, val);
        self.len = self.len + 1usize;
    }}
    fn pop_front(&mut self) -> Option<{elem}> {{
        if self.len == 0usize {{ return Option::<{elem}>::None; }}
        let v = {mangled}::__load_elem(self.ptr + self.head * {sz}usize);
        self.head = (self.head + 1usize) % self.cap;
        self.len = self.len - 1usize;
        Option::Some(v)
    }}
    fn pop_back(&mut self) -> Option<{elem}> {{
        if self.len == 0usize {{ return Option::<{elem}>::None; }}
        self.len = self.len - 1usize;
        let idx = (self.head + self.len) % self.cap;
        let v = {mangled}::__load_elem(self.ptr + idx * {sz}usize);
        Option::Some(v)
    }}
    fn front(&self) -> Option<{elem}> {{
        if self.len == 0usize {{ return Option::<{elem}>::None; }}
        Option::Some({mangled}::__load_elem(self.ptr + self.head * {sz}usize))
    }}
    fn back(&self) -> Option<{elem}> {{
        if self.len == 0usize {{ return Option::<{elem}>::None; }}
        let idx = (self.head + self.len - 1usize) % self.cap;
        Option::Some({mangled}::__load_elem(self.ptr + idx * {sz}usize))
    }}
    fn at(&self, idx: usize) -> {elem} {{
        assert!(idx < self.len, "VecDeque index out of bounds");
        let slot = (self.head + idx) % self.cap;
        {mangled}::__load_elem(self.ptr + slot * {sz}usize)
    }}
    fn free(&mut self) {{
        if self.cap > 0usize {{
            unsafe {{ blitz_free_bytes(self.ptr, self.cap * {sz}usize); }}
            self.ptr = 0usize;
            self.head = 0usize;
            self.len = 0usize;
            self.cap = 0usize;
        }}
    }}
    fn drop(&mut self) {{ self.free(); }}
}}
"#)
}

fn generate_mutex_source(
    mangled: &str,
    guard_mangled: &str,
    elem: &str,
    sz: usize,
    load_body: &str,
    store_body: &str,
    extra_helpers: &str,
) -> String {
    let total_sz = 8 + sz;
    format!(r#"
struct {guard_mangled} {{
    ptr: usize,
}}
impl {guard_mangled} {{
    {extra_helpers}
    fn __load_elem(addr: usize) -> {elem} {{ {load_body} }}
    fn __store_elem(addr: usize, val: {elem}) {{ {store_body} }}
    fn get(&self) -> {elem} {{
        {guard_mangled}::__load_elem(self.ptr + 8usize)
    }}
    fn set(&mut self, val: {elem}) {{
        {guard_mangled}::__store_elem(self.ptr + 8usize, val);
    }}
    fn drop(&mut self) {{
        if self.ptr != 0usize {{
            let _r = unsafe {{ blitz_sys_op(21, self.ptr, 0usize, 0usize, 0usize) }};
            self.ptr = 0usize;
        }}
    }}
}}
struct {mangled} {{
    ptr: usize,
    owned: bool,
}}
impl {mangled} {{
    fn new(val: {elem}) -> {mangled} {{
        let ptr = unsafe {{ blitz_alloc_bytes({total_sz}usize) }};
        unsafe {{ blitz_store_i64(ptr, 0i64); }}
        {guard_mangled}::__store_elem(ptr + 8usize, val);
        {mangled} {{ ptr: ptr, owned: true }}
    }}
    fn from_raw(ptr: usize) -> {mangled} {{
        {mangled} {{ ptr: ptr, owned: false }}
    }}
    fn as_ptr(&self) -> usize {{ self.ptr }}
    fn lock(&self) -> {guard_mangled} {{
        let mut spins = 0i32;
        while unsafe {{ blitz_sys_op(23, self.ptr, 0usize, 1usize, 0usize) }} != 0i64 {{
            spins = spins + 1;
            if spins >= 64 {{
                spins = 0;
                let _s = unsafe {{ blitz_sys_op(1, 0usize, 0usize, 0usize, 0usize) }};
            }}
        }}
        {guard_mangled} {{ ptr: self.ptr }}
    }}
    fn drop(&mut self) {{
        if self.owned && self.ptr != 0usize {{
            unsafe {{ blitz_free_bytes(self.ptr, {total_sz}usize); }}
            self.ptr = 0usize;
            self.owned = false;
        }}
    }}
}}
"#)
}

fn generate_rc_source(
    mangled: &str,
    elem: &str,
    sz: usize,
    load_body: &str,
    store_body: &str,
    extra_helpers: &str,
    atomic: bool,
) -> String {
    let total_sz = 8 + sz;
    let inc = if atomic {
        "let _prev = unsafe { blitz_sys_op(22, self.ptr, 1usize, 0usize, 0usize) };"
    } else {
        "let cur = unsafe { blitz_load_usize(self.ptr) }; unsafe { blitz_store_usize(self.ptr, cur + 1usize); }"
    };
    let dec_is_last = if atomic {
        "let __last = unsafe { blitz_sys_op(22, self.ptr, (0usize - 1usize), 0usize, 0usize) } == 1i64;"
    } else {
        "let cur = unsafe { blitz_load_usize(self.ptr) }; unsafe { blitz_store_usize(self.ptr, cur - 1usize); } let __last = cur == 1usize;"
    };
    let count_expr = if atomic {
        "unsafe { blitz_sys_op(20, self.ptr, 0usize, 0usize, 0usize) } as usize"
    } else {
        "unsafe { blitz_load_usize(self.ptr) }"
    };
    format!(r#"
struct {mangled} {{
    ptr: usize,
}}
impl {mangled} {{
    {extra_helpers}
    fn __load_elem(addr: usize) -> {elem} {{ {load_body} }}
    fn __store_elem(addr: usize, val: {elem}) {{ {store_body} }}
    fn new(val: {elem}) -> {mangled} {{
        let ptr = unsafe {{ blitz_alloc_bytes({total_sz}usize) }};
        unsafe {{ blitz_store_usize(ptr, 1usize); }}
        {mangled}::__store_elem(ptr + 8usize, val);
        {mangled} {{ ptr: ptr }}
    }}
    fn clone(&self) -> {mangled} {{
        {inc}
        {mangled} {{ ptr: self.ptr }}
    }}
    fn strong_count(&self) -> usize {{
        if self.ptr == 0usize {{ return 0usize; }}
        {count_expr}
    }}
    fn get(&self) -> {elem} {{
        {mangled}::__load_elem(self.ptr + 8usize)
    }}
    fn as_ptr(&self) -> usize {{ self.ptr + 8usize }}
    fn drop(&mut self) {{
        if self.ptr != 0usize {{
            {dec_is_last}
            if __last {{
                unsafe {{ blitz_free_bytes(self.ptr, {total_sz}usize); }}
            }}
            self.ptr = 0usize;
        }}
    }}
}}
"#)
}

fn generate_cell_source(
    mangled: &str,
    elem: &str,
    sz: usize,
    load_body: &str,
    store_body: &str,
    extra_helpers: &str,
) -> String {
    let total_sz = 8 + sz;
    format!(r#"
struct {mangled} {{
    ptr: usize,
}}
impl {mangled} {{
    {extra_helpers}
    fn __load_elem(addr: usize) -> {elem} {{ {load_body} }}
    fn __store_elem(addr: usize, val: {elem}) {{ {store_body} }}
    fn new(val: {elem}) -> {mangled} {{
        let ptr = unsafe {{ blitz_alloc_bytes({total_sz}usize) }};
        unsafe {{ blitz_store_usize(ptr, 1usize); }}
        {mangled}::__store_elem(ptr + 8usize, val);
        {mangled} {{ ptr: ptr }}
    }}
    fn clone(&self) -> {mangled} {{
        let cur = unsafe {{ blitz_load_usize(self.ptr) }};
        unsafe {{ blitz_store_usize(self.ptr, cur + 1usize); }}
        {mangled} {{ ptr: self.ptr }}
    }}
    fn get(&self) -> {elem} {{
        {mangled}::__load_elem(self.ptr + 8usize)
    }}
    fn set(&self, val: {elem}) {{
        {mangled}::__store_elem(self.ptr + 8usize, val);
    }}
    fn replace(&self, val: {elem}) -> {elem} {{
        let old = {mangled}::__load_elem(self.ptr + 8usize);
        {mangled}::__store_elem(self.ptr + 8usize, val);
        old
    }}
    fn drop(&mut self) {{
        if self.ptr != 0usize {{
            let cur = unsafe {{ blitz_load_usize(self.ptr) }};
            if cur <= 1usize {{
                unsafe {{ blitz_free_bytes(self.ptr, {total_sz}usize); }}
            }} else {{
                unsafe {{ blitz_store_usize(self.ptr, cur - 1usize); }}
            }}
            self.ptr = 0usize;
        }}
    }}
}}
"#)
}

fn generate_refcell_source(
    mangled: &str,
    ref_mangled: &str,
    refmut_mangled: &str,
    elem: &str,
    sz: usize,
    load_body: &str,
    store_body: &str,
    extra_helpers: &str,
) -> String {
    let total_sz = 16 + sz;
    format!(r#"
struct {ref_mangled} {{
    ptr: usize,
}}
impl {ref_mangled} {{
    {extra_helpers}
    fn __load_elem(addr: usize) -> {elem} {{ {load_body} }}
    fn get(&self) -> {elem} {{
        {ref_mangled}::__load_elem(self.ptr + 16usize)
    }}
    fn drop(&mut self) {{
        if self.ptr != 0usize {{
            let st = unsafe {{ blitz_load_i64(self.ptr + 8usize) }};
            unsafe {{ blitz_store_i64(self.ptr + 8usize, st - 1i64); }}
            self.ptr = 0usize;
        }}
    }}
}}
struct {refmut_mangled} {{
    ptr: usize,
}}
impl {refmut_mangled} {{
    {extra_helpers}
    fn __load_elem(addr: usize) -> {elem} {{ {load_body} }}
    fn __store_elem(addr: usize, val: {elem}) {{ {store_body} }}
    fn get(&self) -> {elem} {{
        {refmut_mangled}::__load_elem(self.ptr + 16usize)
    }}
    fn set(&mut self, val: {elem}) {{
        {refmut_mangled}::__store_elem(self.ptr + 16usize, val);
    }}
    fn drop(&mut self) {{
        if self.ptr != 0usize {{
            unsafe {{ blitz_store_i64(self.ptr + 8usize, 0i64); }}
            self.ptr = 0usize;
        }}
    }}
}}
struct {mangled} {{
    ptr: usize,
}}
impl {mangled} {{
    {extra_helpers}
    fn __load_elem(addr: usize) -> {elem} {{ {load_body} }}
    fn __store_elem(addr: usize, val: {elem}) {{ {store_body} }}
    fn new(val: {elem}) -> {mangled} {{
        let ptr = unsafe {{ blitz_alloc_bytes({total_sz}usize) }};
        unsafe {{ blitz_store_usize(ptr, 1usize); }}
        unsafe {{ blitz_store_i64(ptr + 8usize, 0i64); }}
        {mangled}::__store_elem(ptr + 16usize, val);
        {mangled} {{ ptr: ptr }}
    }}
    fn clone(&self) -> {mangled} {{
        let cur = unsafe {{ blitz_load_usize(self.ptr) }};
        unsafe {{ blitz_store_usize(self.ptr, cur + 1usize); }}
        {mangled} {{ ptr: self.ptr }}
    }}
    fn borrow(&self) -> {ref_mangled} {{
        let st = unsafe {{ blitz_load_i64(self.ptr + 8usize) }};
        assert!(st >= 0i64, "RefCell already mutably borrowed");
        unsafe {{ blitz_store_i64(self.ptr + 8usize, st + 1i64); }}
        {ref_mangled} {{ ptr: self.ptr }}
    }}
    fn borrow_mut(&self) -> {refmut_mangled} {{
        let st = unsafe {{ blitz_load_i64(self.ptr + 8usize) }};
        assert!(st == 0i64, "RefCell already borrowed");
        unsafe {{ blitz_store_i64(self.ptr + 8usize, -1i64); }}
        {refmut_mangled} {{ ptr: self.ptr }}
    }}
    fn get(&self) -> {elem} {{
        {mangled}::__load_elem(self.ptr + 16usize)
    }}
    fn replace(&self, val: {elem}) -> {elem} {{
        let st = unsafe {{ blitz_load_i64(self.ptr + 8usize) }};
        assert!(st == 0i64, "RefCell already borrowed");
        let old = {mangled}::__load_elem(self.ptr + 16usize);
        {mangled}::__store_elem(self.ptr + 16usize, val);
        old
    }}
    fn drop(&mut self) {{
        if self.ptr != 0usize {{
            let cur = unsafe {{ blitz_load_usize(self.ptr) }};
            if cur <= 1usize {{
                unsafe {{ blitz_free_bytes(self.ptr, {total_sz}usize); }}
            }} else {{
                unsafe {{ blitz_store_usize(self.ptr, cur - 1usize); }}
            }}
            self.ptr = 0usize;
        }}
    }}
}}
"#)
}

fn generate_btreemap_source(mangled: &str, key_ty: &str, val_ty: &str) -> Result<String, String> {
    if matches!(key_ty, "f32" | "f64") {
        return Err(format!("BTreeMap key type '{key_ty}' does not implement Ord"));
    }
    let key_is_str = matches!(key_ty, "String" | "&str" | "&'static str");
    let (vsz, vload, vstore, vis_bool) = vec_elem_spec(val_ty)
        .ok_or_else(|| format!("BTreeMap value type '{val_ty}' currently supports scalar types"))?;
    let val_load_expr = |addr: &str| if vis_bool { format!("unsafe {{ {vload}({addr}) != 0u8 }}") } else { format!("unsafe {{ {vload}({addr}) }}") };
    let val_store_stmt = |addr: &str, v: &str| if vis_bool { format!("unsafe {{ {vstore}({addr}, if {v} {{ 1u8 }} else {{ 0u8 }}); }}") } else { format!("unsafe {{ {vstore}({addr}, {v}); }}") };
    let vl_idx = val_load_expr(&format!("self.vals_ptr + idx * {vsz}usize"));
    let vl_mid = val_load_expr(&format!("self.vals_ptr + mid * {vsz}usize"));
    let vl_nxt = val_load_expr(&format!("self.vals_ptr + (i + 1usize) * {vsz}usize"));
    let vs_shift_r = val_store_stmt(&format!("self.vals_ptr + i * {vsz}usize"), &val_load_expr(&format!("self.vals_ptr + (i - 1usize) * {vsz}usize")));
    let vs_shift_l = val_store_stmt(&format!("self.vals_ptr + i * {vsz}usize"), &vl_nxt);
    let vs_copy = val_store_stmt(&format!("nv + i * {vsz}usize"), &val_load_expr(&format!("self.vals_ptr + i * {vsz}usize")));

    let (k_fields, k_init, k_cmp, k_store_new, k_shift_r, k_shift_l, k_grow, k_drop_all, k_param_ty, k_eq_ret) = if key_is_str {
        (
            "keys_ptr: usize, keys_len: usize,".to_string(),
            "keys_ptr: 0usize, keys_len: 0usize,".to_string(),
            // Compare key at index `mid` against `&k` (String view): returns -1, 0, 1.
            r#"
    fn __cmp_at(&self, idx: usize, kp: usize, kl: usize) -> i32 {
        let ep = unsafe { blitz_load_usize(self.keys_ptr + idx * 8usize) };
        let el = unsafe { blitz_load_usize(self.keys_len + idx * 8usize) };
        let min_l = if el < kl { el } else { kl };
        let mut i = 0usize;
        while i < min_l {
            let a = unsafe { blitz_load_u8(ep + i) };
            let b = unsafe { blitz_load_u8(kp + i) };
            if a < b { return -1i32; }
            if a > b { return 1i32; }
            i = i + 1usize;
        }
        if el < kl { -1i32 } else if el > kl { 1i32 } else { 0i32 }
    }
"# .to_string(),
            r#"
        let klen = key.len();
        let kbuf = unsafe { blitz_alloc_bytes(if klen == 0usize { 1usize } else { klen }) };
        let ksrc = key.as_ptr();
        let mut ci = 0usize;
        while ci < klen { unsafe { blitz_store_u8(kbuf + ci, blitz_load_u8(ksrc + ci)); } ci = ci + 1usize; }
        unsafe { blitz_store_usize(self.keys_ptr + idx * 8usize, kbuf); }
        unsafe { blitz_store_usize(self.keys_len + idx * 8usize, klen); }
"#.to_string(),
            r#"
        let ep = unsafe { blitz_load_usize(self.keys_ptr + (i - 1usize) * 8usize) };
        let el = unsafe { blitz_load_usize(self.keys_len + (i - 1usize) * 8usize) };
        unsafe { blitz_store_usize(self.keys_ptr + i * 8usize, ep); }
        unsafe { blitz_store_usize(self.keys_len + i * 8usize, el); }
"#.to_string(),
            r#"
        let ep = unsafe { blitz_load_usize(self.keys_ptr + (i + 1usize) * 8usize) };
        let el = unsafe { blitz_load_usize(self.keys_len + (i + 1usize) * 8usize) };
        unsafe { blitz_store_usize(self.keys_ptr + i * 8usize, ep); }
        unsafe { blitz_store_usize(self.keys_len + i * 8usize, el); }
"#.to_string(),
            format!(r#"
            let nk = unsafe {{ blitz_alloc_bytes(new_cap * 8usize) }};
            let nkl = unsafe {{ blitz_alloc_bytes(new_cap * 8usize) }};
            let nv = unsafe {{ blitz_alloc_bytes(new_cap * {vsz}usize) }};
            let mut i = 0usize;
            while i < self.len {{
                unsafe {{ blitz_store_usize(nk + i * 8usize, blitz_load_usize(self.keys_ptr + i * 8usize)); }}
                unsafe {{ blitz_store_usize(nkl + i * 8usize, blitz_load_usize(self.keys_len + i * 8usize)); }}
                {vs_copy}
                i = i + 1usize;
            }}
            if self.cap > 0usize {{
                unsafe {{ blitz_free_bytes(self.keys_ptr, self.cap * 8usize); }}
                unsafe {{ blitz_free_bytes(self.keys_len, self.cap * 8usize); }}
                unsafe {{ blitz_free_bytes(self.vals_ptr, self.cap * {vsz}usize); }}
            }}
            self.keys_ptr = nk;
            self.keys_len = nkl;
            self.vals_ptr = nv;
            self.cap = new_cap;
"#),
            format!(r#"
        let mut i = 0usize;
        while i < self.len {{
            let ep = unsafe {{ blitz_load_usize(self.keys_ptr + i * 8usize) }};
            let el = unsafe {{ blitz_load_usize(self.keys_len + i * 8usize) }};
            unsafe {{ blitz_free_bytes(ep, if el == 0usize {{ 1usize }} else {{ el }}); }}
            i = i + 1usize;
        }}
        if self.cap > 0usize {{
            unsafe {{ blitz_free_bytes(self.keys_ptr, self.cap * 8usize); }}
            unsafe {{ blitz_free_bytes(self.keys_len, self.cap * 8usize); }}
            unsafe {{ blitz_free_bytes(self.vals_ptr, self.cap * {vsz}usize); }}
            self.keys_ptr = 0usize; self.keys_len = 0usize; self.vals_ptr = 0usize; self.len = 0usize; self.cap = 0usize;
        }}
"#),
            "&str".to_string(),
            "key.as_ptr(), key.len()".to_string(),
        )
    } else {
        let (ksz, kload, kstore, kis_bool) = vec_elem_spec(key_ty)
            .ok_or_else(|| format!("BTreeMap key type '{key_ty}' currently supports scalar or String/&str keys"))?;
        let kl_expr = |addr: &str| if kis_bool { format!("unsafe {{ {kload}({addr}) != 0u8 }}") } else { format!("unsafe {{ {kload}({addr}) }}") };
        let ks_stmt = |addr: &str, v: &str| if kis_bool { format!("unsafe {{ {kstore}({addr}, if {v} {{ 1u8 }} else {{ 0u8 }}); }}") } else { format!("unsafe {{ {kstore}({addr}, {v}); }}") };
        let kl_mid = kl_expr(&format!("self.keys_ptr + idx * {ksz}usize"));
        let ks_new = ks_stmt(&format!("self.keys_ptr + idx * {ksz}usize"), "key");
        let ks_r = ks_stmt(&format!("self.keys_ptr + i * {ksz}usize"), &kl_expr(&format!("self.keys_ptr + (i - 1usize) * {ksz}usize")));
        let ks_l = ks_stmt(&format!("self.keys_ptr + i * {ksz}usize"), &kl_expr(&format!("self.keys_ptr + (i + 1usize) * {ksz}usize")));
        let ks_copy = ks_stmt(&format!("nk + i * {ksz}usize"), &kl_expr(&format!("self.keys_ptr + i * {ksz}usize")));
        (
            "keys_ptr: usize,".to_string(),
            "keys_ptr: 0usize,".to_string(),
            format!(r#"
    fn __cmp_at(&self, idx: usize, key: {key_ty}) -> i32 {{
        let ek = {kl_mid};
        if ek < key {{ -1i32 }} else if ek > key {{ 1i32 }} else {{ 0i32 }}
    }}
"#),
            ks_new,
            ks_r,
            ks_l,
            format!(r#"
            let nk = unsafe {{ blitz_alloc_bytes(new_cap * {ksz}usize) }};
            let nv = unsafe {{ blitz_alloc_bytes(new_cap * {vsz}usize) }};
            let mut i = 0usize;
            while i < self.len {{
                {ks_copy}
                {vs_copy}
                i = i + 1usize;
            }}
            if self.cap > 0usize {{
                unsafe {{ blitz_free_bytes(self.keys_ptr, self.cap * {ksz}usize); }}
                unsafe {{ blitz_free_bytes(self.vals_ptr, self.cap * {vsz}usize); }}
            }}
            self.keys_ptr = nk;
            self.vals_ptr = nv;
            self.cap = new_cap;
"#),
            format!(r#"
        if self.cap > 0usize {{
            unsafe {{ blitz_free_bytes(self.keys_ptr, self.cap * {ksz}usize); }}
            unsafe {{ blitz_free_bytes(self.vals_ptr, self.cap * {vsz}usize); }}
            self.keys_ptr = 0usize; self.vals_ptr = 0usize; self.len = 0usize; self.cap = 0usize;
        }}
"#),
            key_ty.to_string(),
            "key".to_string(),
        )
    };
    let rem_key_free = if key_is_str {
        "let ep = unsafe { blitz_load_usize(self.keys_ptr + idx * 8usize) }; let el = unsafe { blitz_load_usize(self.keys_len + idx * 8usize) }; unsafe { blitz_free_bytes(ep, if el == 0usize { 1usize } else { el }); }"
    } else { "" };
    let search_args = if key_is_str { "kp: usize, kl: usize" } else { &format!("key: {key_ty}") };
    let search_call_cmp = if key_is_str { "self.__cmp_at(mid, kp, kl)" } else { "self.__cmp_at(mid, key)" };
    let vs_at_idx = val_store_stmt(&format!("self.vals_ptr + idx * {vsz}usize"), "val");
    let vs_at_mid = val_store_stmt(&format!("self.vals_ptr + mid * {vsz}usize"), "val");
    let insert_key_arg = if key_is_str { "key: &str" } else { &format!("key: {key_ty}") };
    Ok(format!(r#"
struct {mangled} {{
    {k_fields}
    vals_ptr: usize,
    len: usize,
    cap: usize,
}}
impl {mangled} {{
    fn new() -> {mangled} {{
        {mangled} {{ {k_init} vals_ptr: 0usize, len: 0usize, cap: 0usize }}
    }}
    fn len(&self) -> usize {{ self.len }}
    fn is_empty(&self) -> bool {{ self.len == 0usize }}
    fn clear(&mut self) {{ self.len = 0usize; }}
    {k_cmp}
    fn __grow(&mut self) {{
        if self.len == self.cap {{
            let new_cap = if self.cap == 0usize {{ 8usize }} else {{ self.cap * 2usize }};
            {k_grow}
        }}
    }}
    fn __find(&self, {search_args}) -> usize {{
        let mut lo = 0usize;
        let mut hi = self.len;
        while lo < hi {{
            let mid = lo + (hi - lo) / 2usize;
            let c = {search_call_cmp};
            if c < 0i32 {{ lo = mid + 1usize; }}
            else {{ hi = mid; }}
        }}
        lo
    }}
    fn insert(&mut self, {insert_key_arg}, val: {val_ty}) -> Option<{val_ty}> {{
        let mid = self.__find({k_eq_ret});
        if mid < self.len && self.__cmp_at(mid, {k_eq_ret}) == 0i32 {{
            let old = {vl_mid};
            {vs_at_mid}
            return Option::Some(old);
        }}
        self.__grow();
        let mut i = self.len;
        while i > mid {{
            {k_shift_r}
            {vs_shift_r}
            i = i - 1usize;
        }}
        let idx = mid;
        {k_store_new}
        {vs_at_idx}
        self.len = self.len + 1usize;
        Option::<{val_ty}>::None
    }}
    fn get(&self, key: {k_param_ty}) -> Option<{val_ty}> {{
        let idx = self.__find({k_eq_ret});
        if idx < self.len && self.__cmp_at(idx, {k_eq_ret}) == 0i32 {{
            return Option::Some({vl_idx});
        }}
        Option::<{val_ty}>::None
    }}
    fn contains_key(&self, key: {k_param_ty}) -> bool {{
        let idx = self.__find({k_eq_ret});
        idx < self.len && self.__cmp_at(idx, {k_eq_ret}) == 0i32
    }}
    fn remove(&mut self, key: {k_param_ty}) -> Option<{val_ty}> {{
        let idx = self.__find({k_eq_ret});
        if idx >= self.len || self.__cmp_at(idx, {k_eq_ret}) != 0i32 {{
            return Option::<{val_ty}>::None;
        }}
        let old = {vl_idx};
        {rem_key_free}
        let mut i = idx;
        while i + 1usize < self.len {{
            {k_shift_l}
            {vs_shift_l}
            i = i + 1usize;
        }}
        self.len = self.len - 1usize;
        Option::Some(old)
    }}
    fn drop(&mut self) {{
        {k_drop_all}
    }}
}}
"#))
}

fn generate_btreeset_source(mangled: &str, key_ty: &str) -> Result<String, String> {
    let k_param = if matches!(key_ty, "String" | "&str" | "&'static str") { "&str" } else { key_ty };
    let base = generate_btreemap_source(mangled, key_ty, "u8")?;
    let mut src = base
        .replace("fn insert(&mut self,", "fn insert_kv(&mut self,")
        .replace("fn remove(&mut self,", "fn remove_kv(&mut self,")
        .replace("self.insert(", "self.insert_kv(");
    src.push_str(&format!(
        "\nimpl {mangled} {{\n    fn contains(&self, key: {k_param}) -> bool {{ self.contains_key(key) }}\n    fn insert(&mut self, key: {k_param}) -> bool {{\n        self.insert_kv(key, 1u8).is_none()\n    }}\n    fn remove(&mut self, key: {k_param}) -> bool {{\n        self.remove_kv(key).is_some()\n    }}\n}}\n"
    ));
    Ok(src)
}

fn generate_hashset_source(mangled: &str, key_ty: &str) -> Result<String, String> {
    let base = generate_hashmap_source(mangled, key_ty, "u8")?;
    let mut src = base
        .replace("fn insert(&mut self,", "fn insert_kv(&mut self,")
        .replace("fn remove(&mut self,", "fn remove_kv(&mut self,")
        .replace("self.insert(", "self.insert_kv(");
    src.push_str(&format!(
        "\nimpl {mangled} {{\n    fn contains(&self, key: {key_ty}) -> bool {{ self.contains_key(key) }}\n    fn insert(&mut self, key: {key_ty}) -> bool {{\n        let existed = self.contains_key(key);\n        self.insert_kv(key, 1u8);\n        !existed\n    }}\n    fn remove(&mut self, key: {key_ty}) -> bool {{\n        self.remove_kv(key).is_some()\n    }}\n}}\n"
    ));
    Ok(src)
}

fn generate_hashmap_source(mangled: &str, key_ty: &str, val_ty: &str) -> Result<String, String> {
    let (vsz, vload, vstore, vis_bool) = vec_elem_spec(val_ty)
        .ok_or_else(|| format!("HashMap<{key_ty}, {val_ty}> currently supports scalar value types"))?;
    let is_str_key = key_ty == "&str" || key_ty == "&'static str";
    let v_load = |addr: &str| if vis_bool { format!("{vload}({addr}) != 0u8") } else { format!("{vload}({addr})") };
    let v_store = |addr: &str, val: &str| if vis_bool { format!("{vstore}({addr}, if {val} {{ 1u8 }} else {{ 0u8 }})") } else { format!("{vstore}({addr}, {val})") };

    if is_str_key {
        let copy_v_load = v_load("old_vals + idx * vsz");
        let copy_v_store = v_store("self.vals_ptr + slot * vsz", "ov");
        let ins_v_store = v_store("self.vals_ptr + target * vsz", "val");
        let get_v_load = v_load("self.vals_ptr + slot * vsz");
        return Ok(format!(r#"
struct {mangled} {{
    states_ptr: usize,
    kptr_ptr: usize,
    klen_ptr: usize,
    vals_ptr: usize,
    len: usize,
    used: usize,
    cap: usize,
}}
impl {mangled} {{
    fn new() -> {mangled} {{
        {mangled} {{ states_ptr: 0usize, kptr_ptr: 0usize, klen_ptr: 0usize, vals_ptr: 0usize, len: 0usize, used: 0usize, cap: 0usize }}
    }}
    fn with_capacity(_cap: usize) -> {mangled} {{
        {mangled}::new()
    }}
    fn len(&self) -> usize {{ self.len }}
    fn is_empty(&self) -> bool {{ self.len == 0usize }}
    fn hash_key(ptr: usize, len: usize) -> u64 {{
        let mut h = 14695981039346656037u64;
        let mut i = 0usize;
        while i < len {{
            let b = unsafe {{ blitz_load_u8(ptr + i) }};
            h = (h ^ (b as u64)) * 1099511628211u64;
            i = i + 1usize;
        }}
        h
    }}
    fn keys_eq(p1: usize, l1: usize, p2: usize, l2: usize) -> bool {{
        if l1 != l2 {{ return false; }}
        let mut i = 0usize;
        while i < l1 {{
            let a = unsafe {{ blitz_load_u8(p1 + i) }};
            let b = unsafe {{ blitz_load_u8(p2 + i) }};
            if a != b {{ return false; }}
            i = i + 1usize;
        }}
        true
    }}
    fn grow(&mut self, new_cap: usize) {{
        let vsz = {vsz}usize;
        let old_cap = self.cap;
        let old_states = self.states_ptr;
        let old_kptr = self.kptr_ptr;
        let old_klen = self.klen_ptr;
        let old_vals = self.vals_ptr;
        self.states_ptr = unsafe {{ blitz_alloc_bytes(new_cap) }};
        self.kptr_ptr = unsafe {{ blitz_alloc_bytes(new_cap * 8usize) }};
        self.klen_ptr = unsafe {{ blitz_alloc_bytes(new_cap * 8usize) }};
        self.vals_ptr = unsafe {{ blitz_alloc_bytes(new_cap * vsz) }};
        self.cap = new_cap;
        self.len = 0usize;
        self.used = 0usize;
        let mask = new_cap - 1usize;
        let mut idx = 0usize;
        while idx < old_cap {{
            let st = unsafe {{ blitz_load_u8(old_states + idx) }};
            if st == 1u8 {{
                let kp = unsafe {{ blitz_load_usize(old_kptr + idx * 8usize) }};
                let kl = unsafe {{ blitz_load_usize(old_klen + idx * 8usize) }};
                let ov = unsafe {{ {copy_v_load} }};
                let mut slot = ({mangled}::hash_key(kp, kl) as usize) & mask;
                while unsafe {{ blitz_load_u8(self.states_ptr + slot) }} == 1u8 {{
                    slot = (slot + 1usize) & mask;
                }}
                unsafe {{ blitz_store_u8(self.states_ptr + slot, 1u8); }}
                unsafe {{ blitz_store_usize(self.kptr_ptr + slot * 8usize, kp); }}
                unsafe {{ blitz_store_usize(self.klen_ptr + slot * 8usize, kl); }}
                unsafe {{ {copy_v_store}; }}
                self.len = self.len + 1usize;
                self.used = self.used + 1usize;
            }}
            idx = idx + 1usize;
        }}
        if old_cap > 0usize {{
            unsafe {{ blitz_free_bytes(old_states, old_cap); }}
            unsafe {{ blitz_free_bytes(old_kptr, old_cap * 8usize); }}
            unsafe {{ blitz_free_bytes(old_klen, old_cap * 8usize); }}
            unsafe {{ blitz_free_bytes(old_vals, old_cap * vsz); }}
        }}
    }}
    fn insert(&mut self, key: &str, val: {val_ty}) {{
        let vsz = {vsz}usize;
        if self.cap == 0usize {{
            self.grow(16usize);
        }} else if (self.used + 1usize) * 10usize >= self.cap * 7usize {{
            let next_cap = self.cap * 2usize;
            self.grow(next_cap);
        }}
        let kp = key.as_ptr();
        let kl = key.len();
        let mask = self.cap - 1usize;
        let mut slot = ({mangled}::hash_key(kp, kl) as usize) & mask;
        let mut first_tomb = self.cap;
        loop {{
            let st = unsafe {{ blitz_load_u8(self.states_ptr + slot) }};
            if st == 0u8 {{
                let target = if first_tomb < self.cap {{ first_tomb }} else {{ slot }};
                if first_tomb == self.cap {{ self.used = self.used + 1usize; }}
                unsafe {{ blitz_store_u8(self.states_ptr + target, 1u8); }}
                unsafe {{ blitz_store_usize(self.kptr_ptr + target * 8usize, kp); }}
                unsafe {{ blitz_store_usize(self.klen_ptr + target * 8usize, kl); }}
                unsafe {{ {ins_v_store}; }}
                self.len = self.len + 1usize;
                return;
            }}
            if st == 1u8 {{
                let ekp = unsafe {{ blitz_load_usize(self.kptr_ptr + slot * 8usize) }};
                let ekl = unsafe {{ blitz_load_usize(self.klen_ptr + slot * 8usize) }};
                if {mangled}::keys_eq(ekp, ekl, kp, kl) {{
                    let target = slot;
                    unsafe {{ {ins_v_store}; }}
                    return;
                }}
            }} else if first_tomb == self.cap {{
                first_tomb = slot;
            }}
            slot = (slot + 1usize) & mask;
        }}
    }}
    fn get(&self, key: &str) -> Option<{val_ty}> {{
        let vsz = {vsz}usize;
        if self.cap == 0usize {{ return Option::<{val_ty}>::None; }}
        let kp = key.as_ptr();
        let kl = key.len();
        let mask = self.cap - 1usize;
        let mut slot = ({mangled}::hash_key(kp, kl) as usize) & mask;
        let mut probes = 0usize;
        while probes < self.cap {{
            let st = unsafe {{ blitz_load_u8(self.states_ptr + slot) }};
            if st == 0u8 {{ return Option::<{val_ty}>::None; }}
            if st == 1u8 {{
                let ekp = unsafe {{ blitz_load_usize(self.kptr_ptr + slot * 8usize) }};
                let ekl = unsafe {{ blitz_load_usize(self.klen_ptr + slot * 8usize) }};
                if {mangled}::keys_eq(ekp, ekl, kp, kl) {{
                    let v = unsafe {{ {get_v_load} }};
                    return Option::Some(v);
                }}
            }}
            slot = (slot + 1usize) & mask;
            probes = probes + 1usize;
        }}
        Option::<{val_ty}>::None
    }}
    fn contains_key(&self, key: &str) -> bool {{
        self.get(key).is_some()
    }}
    fn get_or_insert(&mut self, key: &str, default_val: {val_ty}) -> {val_ty} {{
        match self.get(key) {{
            Option::Some(v) => v,
            Option::None => {{
                self.insert(key, default_val);
                default_val
            }}
        }}
    }}
    fn remove(&mut self, key: &str) -> Option<{val_ty}> {{
        let vsz = {vsz}usize;
        if self.cap == 0usize {{ return Option::<{val_ty}>::None; }}
        let kp = key.as_ptr();
        let kl = key.len();
        let mask = self.cap - 1usize;
        let mut slot = ({mangled}::hash_key(kp, kl) as usize) & mask;
        let mut probes = 0usize;
        while probes < self.cap {{
            let st = unsafe {{ blitz_load_u8(self.states_ptr + slot) }};
            if st == 0u8 {{ return Option::<{val_ty}>::None; }}
            if st == 1u8 {{
                let ekp = unsafe {{ blitz_load_usize(self.kptr_ptr + slot * 8usize) }};
                let ekl = unsafe {{ blitz_load_usize(self.klen_ptr + slot * 8usize) }};
                if {mangled}::keys_eq(ekp, ekl, kp, kl) {{
                    let v = unsafe {{ {get_v_load} }};
                    unsafe {{ blitz_store_u8(self.states_ptr + slot, 2u8); }}
                    self.len = self.len - 1usize;
                    return Option::Some(v);
                }}
            }}
            slot = (slot + 1usize) & mask;
            probes = probes + 1usize;
        }}
        Option::<{val_ty}>::None
    }}
    fn clear(&mut self) {{
        let mut i = 0usize;
        while i < self.cap {{
            unsafe {{ blitz_store_u8(self.states_ptr + i, 0u8); }}
            i = i + 1usize;
        }}
        self.len = 0usize;
        self.used = 0usize;
    }}
    fn free(&mut self) {{
        if self.cap > 0usize {{
            let vsz = {vsz}usize;
            unsafe {{ blitz_free_bytes(self.states_ptr, self.cap); }}
            unsafe {{ blitz_free_bytes(self.kptr_ptr, self.cap * 8usize); }}
            unsafe {{ blitz_free_bytes(self.klen_ptr, self.cap * 8usize); }}
            unsafe {{ blitz_free_bytes(self.vals_ptr, self.cap * vsz); }}
            self.states_ptr = 0usize;
            self.kptr_ptr = 0usize;
            self.klen_ptr = 0usize;
            self.vals_ptr = 0usize;
            self.len = 0usize;
            self.used = 0usize;
            self.cap = 0usize;
        }}
    }}
    fn drop(&mut self) {{
        self.free();
    }}
}}
"#));
    }

    let key_is_ref = key_ty.starts_with('&');
    let store_key_ty = key_ty.strip_prefix('&').filter(|k| vec_elem_spec(k).is_some() && !matches!(*k, "f32" | "f64")).unwrap_or(key_ty);
    let (ksz, kload, kstore, kis_bool) = vec_elem_spec(store_key_ty)
        .ok_or_else(|| format!("HashMap<{key_ty}, {val_ty}> currently supports integer/bool/&str keys"))?;
    if matches!(store_key_ty, "f32" | "f64") {
        return Err(format!("HashMap<{key_ty}, {val_ty}> does not support floating-point keys"));
    }
    let key_deref = if key_is_ref { "let key = *key_arg;\n        " } else { "" };
    let key_param = if key_is_ref { "key_arg" } else { "key" };
    let k_load = |addr: &str| if kis_bool { format!("{kload}({addr}) != 0u8") } else { format!("{kload}({addr})") };
    let k_store = |addr: &str, val: &str| if kis_bool { format!("{kstore}({addr}, if {val} {{ 1u8 }} else {{ 0u8 }})") } else { format!("{kstore}({addr}, {val})") };
    let key_to_u64 = if kis_bool { "if key { 1u64 } else { 0u64 }" } else { "(key as u64)" };
    let copy_k_load = k_load("old_keys + idx * ksz");
    let copy_k_store = k_store("self.keys_ptr + slot * ksz", "ok");
    let copy_v_load = v_load("old_vals + idx * vsz");
    let copy_v_store = v_store("self.vals_ptr + slot * vsz", "ov");
    let ins_k_store = k_store("self.keys_ptr + target * ksz", "key");
    let ins_v_store = v_store("self.vals_ptr + target * vsz", "val");
    let slot_k_load = k_load("self.keys_ptr + slot * ksz");
    let get_v_load = v_load("self.vals_ptr + slot * vsz");

    Ok(format!(r#"
struct {mangled} {{
    states_ptr: usize,
    keys_ptr: usize,
    vals_ptr: usize,
    len: usize,
    used: usize,
    cap: usize,
}}
impl {mangled} {{
    fn new() -> {mangled} {{
        {mangled} {{ states_ptr: 0usize, keys_ptr: 0usize, vals_ptr: 0usize, len: 0usize, used: 0usize, cap: 0usize }}
    }}
    fn with_capacity(_cap: usize) -> {mangled} {{
        {mangled}::new()
    }}
    fn len(&self) -> usize {{ self.len }}
    fn is_empty(&self) -> bool {{ self.len == 0usize }}
    fn hash_key(key: {store_key_ty}) -> u64 {{
        let x = {key_to_u64};
        let y = (x ^ (x >> 30u64)) * 0xbf58476d1ce4e5b9u64;
        let z = (y ^ (y >> 27u64)) * 0x94d049bb133111ebu64;
        z ^ (z >> 31u64)
    }}
    fn grow(&mut self, new_cap: usize) {{
        let ksz = {ksz}usize;
        let vsz = {vsz}usize;
        let old_cap = self.cap;
        let old_states = self.states_ptr;
        let old_keys = self.keys_ptr;
        let old_vals = self.vals_ptr;
        self.states_ptr = unsafe {{ blitz_alloc_bytes(new_cap) }};
        self.keys_ptr = unsafe {{ blitz_alloc_bytes(new_cap * ksz) }};
        self.vals_ptr = unsafe {{ blitz_alloc_bytes(new_cap * vsz) }};
        self.cap = new_cap;
        self.len = 0usize;
        self.used = 0usize;
        let mask = new_cap - 1usize;
        let mut idx = 0usize;
        while idx < old_cap {{
            let st = unsafe {{ blitz_load_u8(old_states + idx) }};
            if st == 1u8 {{
                let ok = unsafe {{ {copy_k_load} }};
                let ov = unsafe {{ {copy_v_load} }};
                let mut slot = ({mangled}::hash_key(ok) as usize) & mask;
                while unsafe {{ blitz_load_u8(self.states_ptr + slot) }} == 1u8 {{
                    slot = (slot + 1usize) & mask;
                }}
                unsafe {{ blitz_store_u8(self.states_ptr + slot, 1u8); }}
                unsafe {{ {copy_k_store}; }}
                unsafe {{ {copy_v_store}; }}
                self.len = self.len + 1usize;
                self.used = self.used + 1usize;
            }}
            idx = idx + 1usize;
        }}
        if old_cap > 0usize {{
            unsafe {{ blitz_free_bytes(old_states, old_cap); }}
            unsafe {{ blitz_free_bytes(old_keys, old_cap * ksz); }}
            unsafe {{ blitz_free_bytes(old_vals, old_cap * vsz); }}
        }}
    }}
    fn insert(&mut self, {key_param}: {key_ty}, val: {val_ty}) {{
        {key_deref}let ksz = {ksz}usize;
        let vsz = {vsz}usize;
        if self.cap == 0usize {{
            self.grow(16usize);
        }} else if (self.used + 1usize) * 10usize >= self.cap * 7usize {{
            let next_cap = self.cap * 2usize;
            self.grow(next_cap);
        }}
        let mask = self.cap - 1usize;
        let mut slot = ({mangled}::hash_key(key) as usize) & mask;
        let mut first_tomb = self.cap;
        loop {{
            let st = unsafe {{ blitz_load_u8(self.states_ptr + slot) }};
            if st == 0u8 {{
                let target = if first_tomb < self.cap {{ first_tomb }} else {{ slot }};
                if first_tomb == self.cap {{ self.used = self.used + 1usize; }}
                unsafe {{ blitz_store_u8(self.states_ptr + target, 1u8); }}
                unsafe {{ {ins_k_store}; }}
                unsafe {{ {ins_v_store}; }}
                self.len = self.len + 1usize;
                return;
            }}
            if st == 1u8 {{
                let ek = unsafe {{ {slot_k_load} }};
                if ek == key {{
                    let target = slot;
                    unsafe {{ {ins_v_store}; }}
                    return;
                }}
            }} else if first_tomb == self.cap {{
                first_tomb = slot;
            }}
            slot = (slot + 1usize) & mask;
        }}
    }}
    fn get(&self, {key_param}: {key_ty}) -> Option<{val_ty}> {{
        {key_deref}let ksz = {ksz}usize;
        let vsz = {vsz}usize;
        if self.cap == 0usize {{ return Option::<{val_ty}>::None; }}
        let mask = self.cap - 1usize;
        let mut slot = ({mangled}::hash_key(key) as usize) & mask;
        let mut probes = 0usize;
        while probes < self.cap {{
            let st = unsafe {{ blitz_load_u8(self.states_ptr + slot) }};
            if st == 0u8 {{ return Option::<{val_ty}>::None; }}
            if st == 1u8 {{
                let ek = unsafe {{ {slot_k_load} }};
                if ek == key {{
                    let v = unsafe {{ {get_v_load} }};
                    return Option::Some(v);
                }}
            }}
            slot = (slot + 1usize) & mask;
            probes = probes + 1usize;
        }}
        Option::<{val_ty}>::None
    }}
    fn contains_key(&self, {key_param}: {key_ty}) -> bool {{
        self.get({key_param}).is_some()
    }}
    fn remove(&mut self, {key_param}: {key_ty}) -> Option<{val_ty}> {{
        {key_deref}let ksz = {ksz}usize;
        let vsz = {vsz}usize;
        if self.cap == 0usize {{ return Option::<{val_ty}>::None; }}
        let mask = self.cap - 1usize;
        let mut slot = ({mangled}::hash_key(key) as usize) & mask;
        let mut probes = 0usize;
        while probes < self.cap {{
            let st = unsafe {{ blitz_load_u8(self.states_ptr + slot) }};
            if st == 0u8 {{ return Option::<{val_ty}>::None; }}
            if st == 1u8 {{
                let ek = unsafe {{ {slot_k_load} }};
                if ek == key {{
                    let v = unsafe {{ {get_v_load} }};
                    unsafe {{ blitz_store_u8(self.states_ptr + slot, 2u8); }}
                    self.len = self.len - 1usize;
                    return Option::Some(v);
                }}
            }}
            slot = (slot + 1usize) & mask;
            probes = probes + 1usize;
        }}
        Option::<{val_ty}>::None
    }}
    fn clear(&mut self) {{
        let mut i = 0usize;
        while i < self.cap {{
            unsafe {{ blitz_store_u8(self.states_ptr + i, 0u8); }}
            i = i + 1usize;
        }}
        self.len = 0usize;
        self.used = 0usize;
    }}
    fn free(&mut self) {{
        if self.cap > 0usize {{
            let ksz = {ksz}usize;
            let vsz = {vsz}usize;
            unsafe {{ blitz_free_bytes(self.states_ptr, self.cap); }}
            unsafe {{ blitz_free_bytes(self.keys_ptr, self.cap * ksz); }}
            unsafe {{ blitz_free_bytes(self.vals_ptr, self.cap * vsz); }}
            self.states_ptr = 0usize;
            self.keys_ptr = 0usize;
            self.vals_ptr = 0usize;
            self.len = 0usize;
            self.used = 0usize;
            self.cap = 0usize;
        }}
    }}
    fn drop(&mut self) {{
        self.free();
    }}
}}
"#))
}

const PRELUDE_STD_TIME_IO: &str = r#"
struct Duration {
    nanos: u64,
}
impl Duration {
    fn from_secs(secs: u64) -> Duration {
        Duration { nanos: secs * 1000000000u64 }
    }
    fn from_millis(ms: u64) -> Duration {
        Duration { nanos: ms * 1000000u64 }
    }
    fn from_nanos(ns: u64) -> Duration {
        Duration { nanos: ns }
    }
    fn as_secs(&self) -> u64 {
        self.nanos / 1000000000u64
    }
    fn as_millis(&self) -> u64 {
        self.nanos / 1000000u64
    }
    fn as_nanos(&self) -> u64 {
        self.nanos
    }
}
struct BufReader {
    data: String,
    pos: usize,
}
impl BufReader {
    fn new(s: &str) -> BufReader {
        BufReader { data: String::from(s), pos: 0usize }
    }
    fn read_line(&mut self, buf: &mut String) -> usize {
        let n = self.data.len();
        if self.pos >= n {
            return 0usize;
        }
        let start = self.pos;
        let ss = self.data.as_str();
        while self.pos < n {
            let b = ss.byte_at(self.pos);
            self.pos = self.pos + 1usize;
            if b == 10u8 {
                break;
            }
        }
        let line = self.data.substr(start, self.pos);
        buf.push_str(line.as_str());
        self.pos - start
    }
}
struct BufWriter {
    buf: Vec<u8>,
}
impl BufWriter {
    fn new() -> BufWriter {
        BufWriter { buf: Vec::<u8>::new() }
    }
    fn write_str(&mut self, s: &str) -> Result<usize, i32> {
        let mut b = self.buf;
        let n = s.len();
        let mut i = 0usize;
        while i < n {
            b.push(s.byte_at(i));
            i = i + 1usize;
        }
        self.buf.ptr = b.ptr;
        self.buf.len = b.len;
        self.buf.cap = b.cap;
        b.cap = 0usize;
        Result::Ok(n)
    }
    fn flush(&mut self) -> Result<i32, i32> {
        Result::Ok(0i32)
    }
    fn len(&self) -> usize {
        self.buf.len()
    }
}
struct Barrier {
    total: i64,
    arrived: AtomicI64,
    gen: AtomicI64,
}
impl Barrier {
    fn new(n: usize) -> Barrier {
        Barrier {
            total: n as i64,
            arrived: AtomicI64::new(0i64),
            gen: AtomicI64::new(0i64),
        }
    }
    fn wait(&self) -> bool {
        let my_gen = self.gen.load();
        let prev = self.arrived.fetch_add(1i64);
        if prev + 1i64 >= self.total {
            self.arrived.store(0i64);
            self.gen.fetch_add(1i64);
            return true;
        }
        loop {
            let cur = self.gen.load();
            if cur != my_gen { break; }
        }
        false
    }
}
struct Condvar {
    epoch: AtomicI64,
}
impl Condvar {
    fn new() -> Condvar {
        Condvar { epoch: AtomicI64::new(0i64) }
    }
    fn notify_one(&self) {
        self.epoch.fetch_add(1i64);
    }
    fn notify_all(&self) {
        self.epoch.fetch_add(1i64);
    }
    fn wait_epoch(&self, seen: usize) -> usize {
        let s = seen as i64;
        loop {
            let cur = self.epoch.load();
            if cur != s {
                return cur as usize;
            }
        }
    }
}
struct Cursor {
    data: Vec<u8>,
    pos: usize,
}
impl Cursor {
    fn new(data: Vec<u8>) -> Cursor {
        Cursor { data: data, pos: 0usize }
    }
    fn position(&self) -> usize {
        self.pos
    }
    fn read_byte(&mut self) -> Option<u8> {
        if self.pos >= self.data.len() {
            return Option::<u8>::None;
        }
        let b = self.data.at(self.pos);
        self.pos = self.pos + 1usize;
        Option::Some(b)
    }
    fn remaining(&self) -> usize {
        if self.pos >= self.data.len() { 0usize } else { self.data.len() - self.pos }
    }
    fn seek(&mut self, pos: usize) -> usize {
        self.pos = if pos > self.data.len() { self.data.len() } else { pos };
        self.pos
    }
}
"#;

const PRELUDE_COW: &str = r#"
enum Cow<T> {
    Borrowed(T),
    Owned(T),
}
impl<T> Cow<T> {
    fn is_borrowed(&self) -> bool {
        match self {
            Cow::Borrowed(_) => true,
            Cow::Owned(_) => false,
        }
    }
    fn is_owned(&self) -> bool {
        !self.is_borrowed()
    }
    fn into_owned(self) -> T {
        match self {
            Cow::Borrowed(v) => v,
            Cow::Owned(v) => v,
        }
    }
}
"#;

const PRELUDE_PATH: &str = r#"
struct PathBuf {
    inner: String,
}
impl PathBuf {
    fn new() -> PathBuf {
        PathBuf { inner: String::new() }
    }
    fn from(s: &str) -> PathBuf {
        PathBuf { inner: String::from(s) }
    }
    fn push(&mut self, p: &str) {
        let mut s = self.inner;
        if !s.is_empty() && !s.ends_with("/") && !s.ends_with("\\") && !p.starts_with("/") {
            s.push_str("/");
        }
        s.push_str(p);
        self.inner.ptr = s.ptr;
        self.inner.len = s.len;
        self.inner.cap = s.cap;
        s.ptr = 0usize;
        s.len = 0usize;
        s.cap = 0usize;
    }
    fn join(&self, p: &str) -> PathBuf {
        let mut out = PathBuf { inner: self.inner.clone() };
        out.push(p);
        out
    }
    fn as_str(&self) -> &str {
        self.inner.as_str()
    }
    fn to_str(&self) -> Option<&str> {
        Option::Some(self.inner.as_str())
    }
    fn file_name(&self) -> Option<String> {
        let s = self.inner.as_str();
        let n = s.len();
        if n == 0usize { return Option::<String>::None; }
        let mut i = n;
        while i > 0usize {
            let b = s.byte_at(i - 1usize);
            if b == 47u8 || b == 92u8 {
                if i == n { return Option::<String>::None; }
                return Option::<String>::Some(self.inner.substr(i, n));
            }
            i = i - 1usize;
        }
        Option::<String>::Some(self.inner.clone())
    }
    fn extension(&self) -> Option<String> {
        match self.file_name() {
            Option::Some(name) => {
                let s = name.as_str();
                let n = s.len();
                let mut i = n;
                while i > 0usize {
                    if s.byte_at(i - 1usize) == 46u8 {
                        if i == 1usize || i == n { return Option::<String>::None; }
                        return Option::<String>::Some(name.substr(i, n));
                    }
                    i = i - 1usize;
                }
                Option::<String>::None
            }
            Option::None => Option::<String>::None,
        }
    }
    fn parent(&self) -> Option<PathBuf> {
        let s = self.inner.as_str();
        let n = s.len();
        let mut i = n;
        while i > 0usize {
            let b = s.byte_at(i - 1usize);
            if b == 47u8 || b == 92u8 {
                return Option::<PathBuf>::Some(PathBuf { inner: self.inner.substr(0usize, i - 1usize) });
            }
            i = i - 1usize;
        }
        Option::<PathBuf>::None
    }
    fn exists(&self) -> bool {
        fs::exists(self.inner.as_str())
    }
    fn clone(&self) -> PathBuf {
        PathBuf { inner: self.inner.clone() }
    }
}
"#;

fn generate_pin_source(mangled: &str, ptr_ty: &str) -> String {
    format!(r#"
struct {mangled} {{
    pointer: {ptr_ty},
}}
impl {mangled} {{
    fn new(pointer: {ptr_ty}) -> {mangled} {{
        {mangled} {{ pointer: pointer }}
    }}
    fn get_ref(&self) -> &{ptr_ty} {{
        &self.pointer
    }}
    fn as_ref(&self) -> &{ptr_ty} {{
        &self.pointer
    }}
    fn as_mut(&mut self) -> &mut {ptr_ty} {{
        &mut self.pointer
    }}
    fn into_inner(self) -> {ptr_ty} {{
        self.pointer
    }}
}}
"#)
}

fn generate_maybe_uninit_source(mangled: &str, val_ty: &str, zero_expr: &str) -> String {
    format!(r#"
struct {mangled} {{
    val: {val_ty},
}}
impl {mangled} {{
    fn new(val: {val_ty}) -> {mangled} {{
        {mangled} {{ val: val }}
    }}
    fn uninit() -> {mangled} {{
        {mangled} {{ val: {zero_expr} }}
    }}
    fn zeroed() -> {mangled} {{
        {mangled} {{ val: {zero_expr} }}
    }}
    fn write(&mut self, val: {val_ty}) {{
        self.val = val;
    }}
    fn assume_init(self) -> {val_ty} {{
        self.val
    }}
}}
"#)
}

fn generate_manually_drop_source(mangled: &str, val_ty: &str) -> String {
    format!(r#"
struct {mangled} {{
    val: {val_ty},
}}
impl {mangled} {{
    fn new(val: {val_ty}) -> {mangled} {{
        {mangled} {{ val: val }}
    }}
    fn into_inner(self) -> {val_ty} {{
        self.val
    }}
    fn take(&mut self) -> {val_ty} {{
        self.val
    }}
}}
"#)
}

fn generate_nonnull_source(mangled: &str) -> String {
    format!(r#"
struct {mangled} {{
    ptr: usize,
}}
impl {mangled} {{
    fn new(ptr: usize) -> Option<{mangled}> {{
        if ptr == 0usize {{ Option::<{mangled}>::None }}
        else {{ Option::Some({mangled} {{ ptr: ptr }}) }}
    }}
    fn new_unchecked(ptr: usize) -> {mangled} {{
        {mangled} {{ ptr: ptr }}
    }}
    fn dangling() -> {mangled} {{
        {mangled} {{ ptr: 8usize }}
    }}
    fn as_ptr(&self) -> usize {{
        self.ptr
    }}
}}
"#)
}

fn generate_binary_heap_source(mangled: &str, elem_ty: &str, vec_ty: &str) -> String {
    format!(r#"
struct {mangled} {{
    data: {vec_ty},
}}
impl {mangled} {{
    fn new() -> {mangled} {{
        {mangled} {{ data: {vec_ty}::new() }}
    }}
    fn with_capacity(_cap: usize) -> {mangled} {{
        {mangled}::new()
    }}
    fn len(&self) -> usize {{ self.data.len() }}
    fn is_empty(&self) -> bool {{ self.data.is_empty() }}
    fn clear(&mut self) {{
        let mut d = self.data;
        d.clear();
        self.data.len = d.len;
        d.cap = 0usize;
    }}
    fn into_vec(self) -> {vec_ty} {{ self.data }}
    fn peek(&self) -> Option<{elem_ty}> {{
        if self.data.is_empty() {{ Option::<{elem_ty}>::None }}
        else {{ Option::Some(self.data.at(0usize)) }}
    }}
    fn push(&mut self, val: {elem_ty}) {{
        let mut d = self.data;
        d.push(val);
        let mut idx = d.len() - 1usize;
        while idx > 0usize {{
            let parent = (idx - 1usize) / 2usize;
            let cur = d.at(idx);
            let par = d.at(parent);
            if cur > par {{
                d.set(idx, par);
                d.set(parent, cur);
                idx = parent;
            }} else {{
                break;
            }}
        }}
        self.data.ptr = d.ptr;
        self.data.len = d.len;
        self.data.cap = d.cap;
        d.cap = 0usize;
    }}
    fn pop(&mut self) -> Option<{elem_ty}> {{
        let mut d = self.data;
        let n = d.len();
        if n == 0usize {{ d.cap = 0usize; return Option::<{elem_ty}>::None; }}
        let top = d.at(0usize);
        let last = d.pop().unwrap();
        let m = d.len();
        if m > 0usize {{
            d.set(0usize, last);
            let mut idx = 0usize;
            loop {{
                let left = idx * 2usize + 1usize;
                if left >= m {{ break; }}
                let right = left + 1usize;
                let mut best = left;
                if right < m && d.at(right) > d.at(left) {{
                    best = right;
                }}
                let cur = d.at(idx);
                let bval = d.at(best);
                if bval > cur {{
                    d.set(idx, bval);
                    d.set(best, cur);
                    idx = best;
                }} else {{
                    break;
                }}
            }}
        }}
        self.data.ptr = d.ptr;
        self.data.len = d.len;
        self.data.cap = d.cap;
        d.cap = 0usize;
        Option::Some(top)
    }}
}}
"#)
}

fn generate_linked_list_source(mangled: &str, elem_ty: &str, vec_ty: &str) -> String {
    format!(r#"
struct {mangled} {{
    data: {vec_ty},
}}
impl {mangled} {{
    fn new() -> {mangled} {{
        {mangled} {{ data: {vec_ty}::new() }}
    }}
    fn len(&self) -> usize {{ self.data.len() }}
    fn is_empty(&self) -> bool {{ self.data.is_empty() }}
    fn clear(&mut self) {{
        let mut d = self.data;
        d.clear();
        self.data.len = d.len;
        d.cap = 0usize;
    }}
    fn push_back(&mut self, val: {elem_ty}) {{
        let mut d = self.data;
        d.push(val);
        self.data.ptr = d.ptr;
        self.data.len = d.len;
        self.data.cap = d.cap;
        d.cap = 0usize;
    }}
    fn pop_back(&mut self) -> Option<{elem_ty}> {{
        let mut d = self.data;
        let r = d.pop();
        self.data.ptr = d.ptr;
        self.data.len = d.len;
        self.data.cap = d.cap;
        d.cap = 0usize;
        r
    }}
    fn front(&self) -> Option<{elem_ty}> {{
        if self.data.is_empty() {{ Option::<{elem_ty}>::None }}
        else {{ Option::Some(self.data.at(0usize)) }}
    }}
    fn back(&self) -> Option<{elem_ty}> {{
        let n = self.data.len();
        if n == 0usize {{ Option::<{elem_ty}>::None }}
        else {{ Option::Some(self.data.at(n - 1usize)) }}
    }}
    fn push_front(&mut self, val: {elem_ty}) {{
        let mut d = self.data;
        let n = d.len();
        d.push(val);
        let mut i = n;
        while i > 0usize {{
            let prev = d.at(i - 1usize);
            d.set(i, prev);
            i = i - 1usize;
        }}
        d.set(0usize, val);
        self.data.ptr = d.ptr;
        self.data.len = d.len;
        self.data.cap = d.cap;
        d.cap = 0usize;
    }}
    fn pop_front(&mut self) -> Option<{elem_ty}> {{
        let mut d = self.data;
        let n = d.len();
        if n == 0usize {{ d.cap = 0usize; return Option::<{elem_ty}>::None; }}
        let first = d.at(0usize);
        let mut i = 1usize;
        while i < n {{
            let v = d.at(i);
            d.set(i - 1usize, v);
            i = i + 1usize;
        }}
        let _ = d.pop();
        self.data.ptr = d.ptr;
        self.data.len = d.len;
        self.data.cap = d.cap;
        d.cap = 0usize;
        Option::Some(first)
    }}
}}
"#)
}

fn generate_oncelock_source(mangled: &str, val_ty: &str, zero_expr: &str) -> String {
    format!(r#"
struct {mangled} {{
    init: u8,
    val: {val_ty},
}}
impl {mangled} {{
    fn new() -> {mangled} {{
        {mangled} {{ init: 0u8, val: {zero_expr} }}
    }}
    fn get(&self) -> Option<{val_ty}> {{
        if self.init != 0u8 {{ Option::Some(self.val) }} else {{ Option::<{val_ty}>::None }}
    }}
    fn set(&mut self, v: {val_ty}) -> Result<(), {val_ty}> {{
        if self.init != 0u8 {{ Result::Err(v) }}
        else {{ self.val = v; self.init = 1u8; Result::Ok(()) }}
    }}
    fn take(&mut self) -> Option<{val_ty}> {{
        if self.init != 0u8 {{ self.init = 0u8; Option::Some(self.val) }}
        else {{ Option::<{val_ty}>::None }}
    }}
}}
"#)
}

fn generate_rwlock_source(mangled: &str, val_ty: &str) -> String {
    format!(r#"
struct {mangled} {{
    lock: AtomicI64,
    val: {val_ty},
}}
impl {mangled} {{
    fn new(v: {val_ty}) -> {mangled} {{
        {mangled} {{ lock: AtomicI64::new(0i64), val: v }}
    }}
    fn read(&self) -> {val_ty} {{
        self.val
    }}
    fn get_mut(&mut self) -> &mut {val_ty} {{
        &mut self.val
    }}
    fn set(&mut self, v: {val_ty}) {{
        self.val = v;
    }}
    fn into_inner(self) -> {val_ty} {{
        self.val
    }}
}}
"#)
}

fn generate_mpsc_source(elem_ty: &str, sender_ty: &str, receiver_ty: &str) -> String {
    let is_bool = elem_ty == "bool";
    let to_u64 = if is_bool { "if v { 1u64 } else { 0u64 }".to_string() } else { "v as u64".to_string() };
    let from_u64 = if is_bool { "raw != 0u64".to_string() } else { format!("raw as {elem_ty}") };
    format!(r#"
struct {sender_ty} {{
    q: usize,
}}
struct {receiver_ty} {{
    q: usize,
}}
impl {sender_ty} {{
    fn _alloc_q() -> usize {{
        let q = unsafe {{ blitz_alloc_bytes(32usize) }};
        unsafe {{
            blitz_store_usize(q, 0usize);
            blitz_store_usize(q + 8usize, 0usize);
            blitz_store_usize(q + 16usize, 0usize);
            blitz_store_usize(q + 24usize, 0usize);
        }}
        q
    }}
    fn clone(&self) -> {sender_ty} {{
        {sender_ty} {{ q: self.q }}
    }}
    fn send(&self, v: {elem_ty}) -> Result<(), i32> {{
        let mut ptr = unsafe {{ blitz_load_usize(self.q) }};
        let len = unsafe {{ blitz_load_usize(self.q + 8usize) }};
        let cap = unsafe {{ blitz_load_usize(self.q + 16usize) }};
        if len >= cap {{
            let new_cap = if cap == 0usize {{ 16usize }} else {{ cap * 2usize }};
            let new_ptr = unsafe {{ blitz_alloc_bytes(new_cap * 8usize) }};
            let mut i = 0usize;
            while i < len {{
                unsafe {{ blitz_store_u64(new_ptr + i * 8usize, blitz_load_u64(ptr + i * 8usize)); }}
                i = i + 1usize;
            }}
            if cap > 0usize {{
                unsafe {{ blitz_free_bytes(ptr, cap * 8usize); }}
            }}
            ptr = new_ptr;
            unsafe {{
                blitz_store_usize(self.q, ptr);
                blitz_store_usize(self.q + 16usize, new_cap);
            }}
        }}
        unsafe {{
            blitz_store_u64(ptr + len * 8usize, {to_u64});
            blitz_store_usize(self.q + 8usize, len + 1usize);
        }}
        Result::Ok(())
    }}
}}
impl {receiver_ty} {{
    fn try_recv(&self) -> Result<{elem_ty}, i32> {{
        let ptr = unsafe {{ blitz_load_usize(self.q) }};
        let len = unsafe {{ blitz_load_usize(self.q + 8usize) }};
        let head = unsafe {{ blitz_load_usize(self.q + 24usize) }};
        if head < len {{
            let raw = unsafe {{ blitz_load_u64(ptr + head * 8usize) }};
            unsafe {{ blitz_store_usize(self.q + 24usize, head + 1usize); }}
            Result::Ok({from_u64})
        }} else {{
            Result::Err(1i32)
        }}
    }}
    fn recv(&self) -> Result<{elem_ty}, i32> {{
        self.try_recv()
    }}
}}
"#)
}

fn generate_hashmap_struct_source(
    mangled: &str,
    key_ty: &str,
    val_ty: &str,
    keys_vec_ty: &str,
    vals_vec_ty: &str,
    active_vec_ty: &str,
    fields: &[(String, String)],
) -> String {
    let mut eq_parts = Vec::new();
    for (fname, fty) in fields {
        if fty == "&str" || fty == "String" {
            eq_parts.push(format!("a.{fname} == b.{fname}"));
        } else {
            eq_parts.push(format!("a.{fname} == b.{fname}"));
        }
    }
    let eq_expr = if eq_parts.is_empty() { "true".to_string() } else { eq_parts.join(" && ") };
    format!(r#"
struct {mangled} {{
    keys: {keys_vec_ty},
    vals: {vals_vec_ty},
    active: {active_vec_ty},
    len: usize,
}}
impl {mangled} {{
    fn new() -> {mangled} {{
        {mangled} {{
            keys: {keys_vec_ty}::new(),
            vals: {vals_vec_ty}::new(),
            active: {active_vec_ty}::new(),
            len: 0usize,
        }}
    }}
    fn with_capacity(_cap: usize) -> {mangled} {{
        {mangled}::new()
    }}
    fn len(&self) -> usize {{ self.len }}
    fn is_empty(&self) -> bool {{ self.len == 0usize }}
    fn keys_eq(a: {key_ty}, b: {key_ty}) -> bool {{
        {eq_expr}
    }}
    fn insert(&mut self, key: {key_ty}, val: {val_ty}) {{
        let mut ks = self.keys;
        let mut vs = self.vals;
        let mut act = self.active;
        let n = ks.len();
        let mut i = 0usize;
        while i < n {{
            if act.at(i) == 1u8 && {mangled}::keys_eq(ks.at(i), key) {{
                vs.set(i, val);
                ks.cap = 0usize; vs.cap = 0usize; act.cap = 0usize;
                return;
            }}
            i = i + 1usize;
        }}
        ks.push(key);
        vs.push(val);
        act.push(1u8);
        self.keys.ptr = ks.ptr; self.keys.len = ks.len; self.keys.cap = ks.cap;
        self.vals.ptr = vs.ptr; self.vals.len = vs.len; self.vals.cap = vs.cap;
        self.active.ptr = act.ptr; self.active.len = act.len; self.active.cap = act.cap;
        ks.cap = 0usize; vs.cap = 0usize; act.cap = 0usize;
        self.len = self.len + 1usize;
    }}
    fn get(&self, key: {key_ty}) -> Option<{val_ty}> {{
        let n = self.keys.len();
        let mut i = 0usize;
        while i < n {{
            if self.active.at(i) == 1u8 && {mangled}::keys_eq(self.keys.at(i), key) {{
                return Option::Some(self.vals.at(i));
            }}
            i = i + 1usize;
        }}
        Option::<{val_ty}>::None
    }}
    fn contains_key(&self, key: {key_ty}) -> bool {{
        self.get(key).is_some()
    }}
    fn remove(&mut self, key: {key_ty}) -> Option<{val_ty}> {{
        let n = self.keys.len();
        let mut i = 0usize;
        while i < n {{
            if self.active.at(i) == 1u8 && {mangled}::keys_eq(self.keys.at(i), key) {{
                self.active.set(i, 0u8);
                self.len = self.len - 1usize;
                return Option::Some(self.vals.at(i));
            }}
            i = i + 1usize;
        }}
        Option::<{val_ty}>::None
    }}
    fn clear(&mut self) {{
        self.keys.clear();
        self.vals.clear();
        self.active.clear();
        self.len = 0usize;
    }}
}}
"#)
}

/// Split `Foo<A, B<C>>` into `Some(("Foo", vec!["A", "B<C>"]))`.
fn split_generic_type(ty: &str) -> Option<(&str, Vec<String>)> {
    let open = ty.find('<')?;
    if !ty.ends_with('>') { return None; }
    let base = &ty[..open];
    if base.is_empty() || base == "Box" { return None; }
    let inner = &ty[open + 1..ty.len() - 1];
    let mut args = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, ch) in inner.char_indices() {
        match ch {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                let part = inner[start..i].trim();
                if !part.is_empty() { args.push(part.to_string()); }
                start = i + 1;
            }
            _ => {}
        }
    }
    let last = inner[start..].trim();
    if !last.is_empty() { args.push(last.to_string()); }
    if args.is_empty() { None } else { Some((base, args)) }
}

fn mangle_atom(ty: &str) -> String {
    let mut out = String::new();
    for ch in ty.chars() {
        match ch {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '_' => out.push(ch),
            '&' => out.push_str("ref_"),
            '*' => out.push_str("ptr_"),
            '<' => out.push_str("__"),
            ',' => out.push_str("__"),
            '>' | ' ' => {}
            ':' => out.push('_'),
            '[' => out.push_str("arr_"),
            ';' => out.push('_'),
            ']' => {}
            _ => out.push('_'),
        }
    }
    out
}

fn mangle_generic_name(base: &str, args: &[String]) -> String {
    let parts: Vec<String> = args.iter().map(|a| {
        let ma = if a == "()" { "$Unit".to_string() } else { mangle_type(a) };
        mangle_atom(&ma)
    }).collect();
    format!("{base}__{}", parts.join("__"))
}

fn extract_slice_elem(ty: &str) -> Option<&str> {
    let rest = ty.strip_prefix("&mut ")
        .or_else(|| ty.strip_prefix("&'static "))
        .or_else(|| ty.strip_prefix('&'))?;
    let inner = rest.strip_prefix('[')?.strip_suffix(']')?;
    let mut depth = 0usize;
    for ch in inner.chars() {
        match ch {
            '[' | '<' | '(' => depth += 1,
            ']' | '>' | ')' => depth = depth.saturating_sub(1),
            ';' if depth == 0 => return None,
            _ => {}
        }
    }
    Some(inner)
}

fn normalize_trait_name(name: &str) -> String {
    let mut s = name.trim();
    if let Some((base, _)) = s.split_once('<') {
        s = base.trim();
    }
    for pfx in [
        "std::fmt::", "core::fmt::", "fmt::",
        "std::error::", "core::error::", "error::",
        "std::cmp::", "core::cmp::", "cmp::",
        "std::clone::", "core::clone::", "clone::",
        "std::default::", "core::default::", "default::",
        "std::ops::", "core::ops::", "ops::",
        "std::hash::", "core::hash::", "hash::",
        "std::iter::", "core::iter::", "iter::",
        "std::convert::", "core::convert::", "convert::",
        "std::marker::", "core::marker::", "marker::",
    ] {
        if let Some(rest) = s.strip_prefix(pfx) {
            return rest.to_string();
        }
    }
    s.to_string()
}

fn normalize_builtin_type(ty: &str) -> &str {
    match ty.trim() {
        "fmt::Formatter" | "std::fmt::Formatter" | "core::fmt::Formatter" => "Formatter",
        "fmt::Result" | "std::fmt::Result" | "core::fmt::Result" => "Result<$Unit,i32>",
        "fmt::Error" | "std::fmt::Error" | "core::fmt::Error" => "i32",
        "Chars" | "std::str::Chars" | "core::str::Chars" => "VecIter<u32>",
        "Poll" | "std::task::Poll" | "core::task::Poll" => "Poll",
        "Context" | "std::task::Context" | "core::task::Context" => "Context",
        "Future" | "std::future::Future" | "core::future::Future" => "Future",
        "FromStr" | "std::str::FromStr" | "core::str::FromStr" => "FromStr",
        "proc_macro::TokenStream" | "TokenStream" => "TokenStream",
        "Pin" | "std::pin::Pin" | "core::pin::Pin" => "Pin",
        "MaybeUninit" | "std::mem::MaybeUninit" | "core::mem::MaybeUninit" => "MaybeUninit",
        "ManuallyDrop" | "std::mem::ManuallyDrop" | "core::mem::ManuallyDrop" => "ManuallyDrop",
        "NonNull" | "std::ptr::NonNull" | "core::ptr::NonNull" => "NonNull",
        "BinaryHeap" | "std::collections::BinaryHeap" | "alloc::collections::BinaryHeap" => "BinaryHeap",
        "LinkedList" | "std::collections::LinkedList" | "alloc::collections::LinkedList" => "LinkedList",
        "OnceLock" | "std::sync::OnceLock" => "OnceLock",
        "RwLock" | "std::sync::RwLock" => "RwLock",
        "PathBuf" | "Path" | "std::path::PathBuf" | "std::path::Path" => "PathBuf",
        "Sender" | "std::sync::mpsc::Sender" => "Sender",
        "Receiver" | "std::sync::mpsc::Receiver" => "Receiver",
        other => other,
    }
}

/// Convert any type containing `Name<Args>` into its mangled concrete form `Name__Args`.
fn mangle_type(ty: &str) -> String {
    let ty = normalize_builtin_type(ty);
    if let Some(elem) = extract_slice_elem(ty) {
        return mangle_generic_name("Slice", &[elem.to_string()]);
    }
    if let Some(rest) = ty.strip_prefix("&'static ") {
        return format!("&'static {}", mangle_type(rest));
    }
    if let Some(rest) = ty.strip_prefix("&mut ") {
        return format!("&mut {}", mangle_type(rest));
    }
    if let Some(rest) = ty.strip_prefix('&') {
        return format!("&{}", mangle_type(rest));
    }
    if let Some(rest) = ty.strip_prefix("*mut ") {
        return format!("*mut {}", mangle_type(rest));
    }
    if let Some(rest) = ty.strip_prefix("*const ") {
        return format!("*const {}", mangle_type(rest));
    }
    if let Some(inner) = ty.strip_prefix("Box<").and_then(|s| s.strip_suffix('>')) {
        return format!("Box<{}>", mangle_type(inner));
    }
    if let Some(inner) = ty.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        if let Some((elem, len)) = inner.rsplit_once(';') {
            return format!("[{};{len}]", mangle_type(elem));
        }
    }
    if let Some((base, args)) = split_generic_type(ty) {
        return mangle_generic_name(base, &args);
    }
    ty.to_string()
}

fn subst_type(ty: &str, map: &HashMap<String, String>) -> String {
    if let Some(rep) = map.get(ty) {
        return rep.clone();
    }
    if let Some((head, assoc)) = ty.split_once("::") {
        if let Some(rep) = map.get(head) {
            return format!("{rep}::{assoc}");
        }
    }
    if let Some(elem) = extract_slice_elem(ty) {
        return format!("&[{}]", subst_type(elem, map));
    }
    if let Some(rest) = ty.strip_prefix("&'static ") {
        return format!("&'static {}", subst_type(rest, map));
    }
    if let Some(rest) = ty.strip_prefix("&mut ") {
        return format!("&mut {}", subst_type(rest, map));
    }
    if let Some(rest) = ty.strip_prefix('&') {
        return format!("&{}", subst_type(rest, map));
    }
    if let Some(rest) = ty.strip_prefix("*mut ") {
        return format!("*mut {}", subst_type(rest, map));
    }
    if let Some(rest) = ty.strip_prefix("*const ") {
        return format!("*const {}", subst_type(rest, map));
    }
    if let Some(inner) = ty.strip_prefix("Box<").and_then(|s| s.strip_suffix('>')) {
        return format!("Box<{}>", subst_type(inner, map));
    }
    if let Some(inner) = ty.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        if let Some((elem, len)) = inner.rsplit_once(';') {
            return format!("[{};{len}]", subst_type(elem, map));
        }
    }
    if let Some((base, args)) = split_generic_type(ty) {
        let new_args: Vec<String> = args.iter().map(|a| subst_type(a, map)).collect();
        return format!("{base}<{}>", new_args.join(","));
    }
    ty.to_string()
}

fn subst_expr(e: &mut Expr, map: &HashMap<String, String>) {
    match e {
        Expr::Cast(inner, t) => {
            subst_expr(inner, map);
            *t = subst_type(t, map);
        }
        Expr::Record(name, fields) => {
            if let Some((head, v)) = name.rsplit_once("::") {
                *name = format!("{}::{v}", subst_type(head, map));
            } else {
                *name = subst_type(name, map);
            }
            for (_, v) in fields { subst_expr(v, map); }
        }
        Expr::Call(name, args) => {
            if let Some((head, tail)) = name.rsplit_once("::") {
                *name = format!("{}::{tail}", subst_type(head, map));
            } else if let Some((base, gargs)) = split_generic_type(name) {
                let na: Vec<String> = gargs.iter().map(|a| subst_type(a, map)).collect();
                *name = format!("{base}<{}>", na.join(","));
            }
            for a in args { subst_expr(a, map); }
        }
        Expr::Path(head, _) => {
            *head = subst_type(head, map);
        }
        Expr::MethodCall(r, _, args) => {
            subst_expr(r, map);
            for a in args { subst_expr(a, map); }
        }
        Expr::Neg(a) | Expr::Not(a) | Expr::Repeat(a, _) | Expr::BorrowTemp(a, _) | Expr::Try(a) => subst_expr(a, map),
        Expr::Format(_, args) => { for a in args { subst_expr(a, map); } }
        Expr::Binary(_, a, b) | Expr::Compare(_, a, b) | Expr::Logical(_, a, b) => {
            subst_expr(a, map);
            subst_expr(b, map);
        }
        Expr::If(c, a, b) => {
            subst_expr(c, map);
            subst_expr(a, map);
            subst_expr(b, map);
        }
        Expr::Match(s, arms) => {
            subst_expr(s, map);
            for (pats, b) in arms {
                for p in pats { subst_pat(p, map); }
                subst_expr(b, map);
            }
        }
        Expr::Block(stmts, tail) => {
            for s in stmts { subst_stmt(s, map); }
            if let Some(t) = tail { subst_expr(t, map); }
        }
        Expr::Closure { params, ret, statements, tail, .. } => {
            for (_, pt) in params {
                if let Some(t) = pt { *t = subst_type(t, map); }
            }
            if let Some(r) = ret { *r = subst_type(r, map); }
            for s in statements { subst_stmt(s, map); }
            if let Some(t) = tail { subst_expr(t, map); }
        }
        Expr::Array(v) | Expr::Index(_, v) => {
            for x in v { subst_expr(x, map); }
        }
        _ => {}
    }
}

fn subst_pat(p: &mut MatchPat, map: &HashMap<String, String>) {
    match p {
        MatchPat::Enum(h, _, _) => *h = subst_type(h, map),
        MatchPat::Struct(h, _, checks) => {
            *h = subst_type(h, map);
            for (_, e) in checks { subst_expr(e, map); }
        }
        MatchPat::Guard(inner, guard) => {
            subst_pat(inner, map);
            subst_expr(guard, map);
        }
        _ => {}
    }
}

fn subst_stmt(s: &mut Stmt, map: &HashMap<String, String>) {
    match s {
        Stmt::Let(_, ty, e) | Stmt::LetMut(_, ty, e) => {
            if let Some(t) = ty { *t = subst_type(t, map); }
            subst_expr(e, map);
        }
        Stmt::Assign(_, e) | Stmt::DerefAssign(_, e) | Stmt::FieldAssign(_, _, e) | Stmt::Expr(e) => {
            subst_expr(e, map);
        }
        Stmt::Compound(p, _, e) => {
            subst_expr(p, map);
            subst_expr(e, map);
        }
        Stmt::IndexAssign(_, idx, e) => {
            for x in idx { subst_expr(x, map); }
            subst_expr(e, map);
        }
        Stmt::While(c, body) | Stmt::LabeledWhile(_, c, body) => {
            subst_expr(c, map);
            for st in body { subst_stmt(st, map); }
        }
        Stmt::ForIn(_, iter, body) => {
            subst_expr(iter, map);
            for st in body { subst_stmt(st, map); }
        }
        Stmt::If(c, a, b) => {
            subst_expr(c, map);
            for st in a.iter_mut().chain(b) { subst_stmt(st, map); }
        }
        Stmt::Match(sc, arms) => {
            subst_expr(sc, map);
            for (pats, body) in arms {
                for p in pats { subst_pat(p, map); }
                for st in body { subst_stmt(st, map); }
            }
        }
        Stmt::Print { args, .. } => {
            for a in args { subst_expr(a, map); }
        }
        Stmt::Return(Some(e)) => subst_expr(e, map),
        _ => {}
    }
}

/// Unify a template type pattern (e.g. `&Pair<T, U>`, `&[T]`, or `T`) with a concrete type (`&Pair__i32__i64`, `&Vec__i32`, `Slice__i32`).
fn unify_type(
    pattern: &str,
    concrete: &str,
    type_params: &HashSet<String>,
    subst: &mut HashMap<String, String>,
    record_instances: &HashMap<String, (String, Vec<String>)>,
    enum_instances: &HashMap<String, (String, Vec<String>)>,
) {
    if type_params.contains(pattern) {
        subst.entry(pattern.to_string()).or_insert_with(|| concrete.to_string());
        return;
    }
    if let Some(p_elem) = extract_slice_elem(pattern) {
        let stripped = strip_ref_box(concrete);
        if let Some((kind, cargs)) = record_instances.get(stripped) {
            if kind == "Slice" && cargs.len() == 1 {
                unify_type(p_elem, &cargs[0], type_params, subst, record_instances, enum_instances);
                return;
            }
            if kind == "Vec" && cargs.len() == 1 && concrete.starts_with('&') {
                unify_type(p_elem, &cargs[0], type_params, subst, record_instances, enum_instances);
                return;
            }
        }
        if let Some(arr) = stripped.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            if let Some((c_elem, _)) = arr.rsplit_once(';') {
                if concrete.starts_with('&') {
                    unify_type(p_elem, c_elem.trim(), type_params, subst, record_instances, enum_instances);
                    return;
                }
            }
        }
    }
    for prefix in ["&'static ", "&mut ", "&", "*mut ", "*const "] {
        if let (Some(p), Some(c)) = (pattern.strip_prefix(prefix), concrete.strip_prefix(prefix)) {
            unify_type(p, c, type_params, subst, record_instances, enum_instances);
            return;
        }
    }
    if let (Some(p), Some(c)) = (
        pattern.strip_prefix("Box<").and_then(|s| s.strip_suffix('>')),
        concrete.strip_prefix("Box<").and_then(|s| s.strip_suffix('>')),
    ) {
        unify_type(p, c, type_params, subst, record_instances, enum_instances);
        return;
    }
    if let Some((pb, pargs)) = split_generic_type(pattern) {
        if let Some((cb, cargs)) = split_generic_type(concrete) {
            if pb == cb && pargs.len() == cargs.len() {
                for (pa, ca) in pargs.iter().zip(cargs.iter()) {
                    unify_type(pa, ca, type_params, subst, record_instances, enum_instances);
                }
            }
        } else if let Some((cb, cargs)) = record_instances.get(concrete).or_else(|| enum_instances.get(concrete)) {
            if cb == pb && pargs.len() == cargs.len() {
                for (pa, ca) in pargs.iter().zip(cargs.iter()) {
                    unify_type(pa, ca, type_params, subst, record_instances, enum_instances);
                }
            }
        }
    }
}

fn strip_ref_box(ty: &str) -> &str {
    if ty == "&str" || ty == "&'static str" { return ty; }
    if let Some(r) = ty.strip_prefix("&'static ") { return strip_ref_box(r); }
    if let Some(r) = ty.strip_prefix("&mut ") { return strip_ref_box(r); }
    if let Some(r) = ty.strip_prefix('&') { return strip_ref_box(r); }
    if let Some(r) = ty.strip_prefix("Box<").and_then(|s| s.strip_suffix('>')) { return strip_ref_box(r); }
    ty
}

fn type_base_name(ty: &str) -> &str {
    let inner = strip_ref_box(ty);
    if let Some(idx) = inner.find('<') {
        &inner[..idx]
    } else if let Some(idx) = inner.find("__") {
        &inner[..idx]
    } else {
        inner
    }
}

struct MonoCtx {
    generic_records: HashMap<String, Record>,
    generic_enums: HashMap<String, EnumDef>,
    generic_fns: HashMap<String, Function>,
    /// Generic impl methods indexed by base target name (e.g. `"Option"` -> `[Function]`).
    generic_methods: HashMap<String, Vec<Function>>,
    /// `(target_or_base, trait_name)` pairs that have verified `impl Trait for Target`.
    trait_impls: HashSet<(String, String)>,
    /// Blanket impls `impl<T: Bounds> Trait for T`: `(tp_name, bounds, trait_name, methods)`.
    blanket_trait_impls: Vec<(String, Vec<String>, String, Vec<Function>)>,
    union_names: HashSet<String>,

    /// Concrete emitted items (mangled names).
    concrete_records: Vec<Record>,
    concrete_record_names: HashSet<String>,
    concrete_enums: Vec<EnumDef>,
    concrete_enum_names: HashSet<String>,
    /// Map `mangled_enum_name -> (base_enum_name, concrete_type_args)`
    enum_instances: HashMap<String, (String, Vec<String>)>,
    /// Map `mangled_record_name -> (base_record_name, concrete_type_args)`
    record_instances: HashMap<String, (String, Vec<String>)>,
    /// Map `mangled_type_name -> concrete_enum_variants` for quick type lookups.
    concrete_enum_map: HashMap<String, Vec<EnumVariant>>,
    concrete_record_fields: HashMap<String, Vec<(String, String)>>,

    concrete_fns: Vec<Function>,
    fn_queue: VecDeque<Function>,
    instantiated_fns: HashSet<String>,
    fn_returns: HashMap<String, Option<String>>,
    /// Non-generic top-level function signatures `(param_types, ret_type)` so fn items can be passed as values.
    fn_sigs: HashMap<String, (Vec<String>, Option<String>)>,
    const_types: HashMap<String, String>,
    global_assoc_map: HashMap<String, String>,
    closure_counter: usize,
    total_instantiations: usize,
    current_fn_ret: Option<String>,
}

impl MonoCtx {
    fn check_bounds(
        &self,
        owner: &str,
        type_params: &[(String, Vec<String>)],
        subst: &HashMap<String, String>,
    ) -> Result<(), String> {
        for (tp, bounds) in type_params {
            if bounds.is_empty() { continue; }
            let concrete = subst.get(tp)
                .ok_or_else(|| format!("unresolved type parameter '{tp}' in '{owner}'"))?;
            let stripped = strip_ref_box(concrete);
            let mangled = mangle_type(stripped);
            let base = type_base_name(stripped);
            for bound in bounds {
                if bound.starts_with('?') || bound.starts_with("$assoc:") { continue; }
                let norm = normalize_trait_name(bound);
                if matches!(norm.as_str(), "Sized" | "Send" | "Sync" | "Unpin" | "Error") {
                    continue;
                }
                if matches!(norm.as_str(), "Fn" | "FnMut" | "FnOnce") && stripped.starts_with("__blitz_closure_") {
                    continue;
                }
                let is_builtin_scalar = matches!(
                    stripped,
                    "i8" | "u8" | "i16" | "u16" | "i32" | "u32" | "i64" | "u64"
                    | "i128" | "u128" | "isize" | "usize" | "f32" | "f64" | "bool"
                    | "char" | "&str" | "&'static str" | "$str" | "$Unit"
                );
                let is_builtin_container = stripped.starts_with('[')
                    || matches!(base, "Vec" | "String" | "Option" | "Result" | "$tuple" | "Slice" | "VecIter");
                if (is_builtin_scalar || is_builtin_container)
                    && matches!(norm.as_str(), "Clone" | "Copy" | "PartialEq" | "Eq" | "PartialOrd" | "Ord" | "Default" | "Debug" | "Display" | "Hash" | "From" | "Into" | "AsRef" | "Iterator" | "IntoIterator")
                {
                    continue;
                }
                let mut ok = self.trait_impls.contains(&(stripped.to_string(), norm.clone()))
                    || self.trait_impls.contains(&(mangled.clone(), norm.clone()))
                    || self.trait_impls.contains(&(base.to_string(), norm.clone()));
                if !ok {
                    for (btp, bbounds, btname, _) in &self.blanket_trait_impls {
                        if btname == &norm {
                            let check_tp = vec![(btp.clone(), bbounds.clone())];
                            let mut b_subst = HashMap::new();
                            b_subst.insert(btp.clone(), concrete.clone());
                            if self.check_bounds(owner, &check_tp, &b_subst).is_ok() {
                                ok = true;
                                break;
                            }
                        }
                    }
                }
                if !ok {
                    return Err(format!("type '{concrete}' does not implement trait '{bound}' required by '{owner}'"));
                }
            }
        }
        Ok(())
    }

    fn emit_store_at(
        &self,
        ty: &str,
        base_expr: &str,
        slot_off: usize,
        val_expr: &str,
        out: &mut String,
        id: &mut usize,
    ) -> Result<usize, String> {
        let addr = if slot_off == 0 {
            base_expr.to_string()
        } else {
            format!("{base_expr} + {}usize", slot_off * 8)
        };
        if let Some((_, _, store_fn, is_bool)) = vec_elem_spec(ty) {
            if is_bool {
                out.push_str(&format!("unsafe {{ {store_fn}({addr}, if {val_expr} {{ 1u8 }} else {{ 0u8 }}); }}\n"));
            } else {
                out.push_str(&format!("unsafe {{ {store_fn}({addr}, {val_expr}); }}\n"));
            }
            return Ok(1);
        }
        if let Some(variants) = self.concrete_enum_map.get(ty) {
            if variants.iter().all(|v| v.fields.is_empty()) {
                out.push_str(&format!("unsafe {{ blitz_store_i32({addr}, ({val_expr}) as i32); }}\n"));
                return Ok(1);
            }
            out.push_str(&format!("match {val_expr} {{\n"));
            let mut max_payload = 0usize;
            for (v_idx, v) in variants.iter().enumerate() {
                if v.fields.is_empty() {
                    out.push_str(&format!("    {ty}::{} => {{ unsafe {{ blitz_store_i32({addr}, {v_idx}i32); }} }}\n", v.name));
                } else if v.is_struct {
                    let pats: Vec<String> = v.fields.iter().map(|(f, _)| f.clone()).collect();
                    out.push_str(&format!("    {ty}::{} {{ {} }} => {{\n        unsafe {{ blitz_store_i32({addr}, {v_idx}i32); }}\n", v.name, pats.join(", ")));
                    let mut cur = 0usize;
                    for (f, fty) in &v.fields {
                        cur += self.emit_store_at(fty, base_expr, slot_off + 1 + cur, f, out, id)?;
                    }
                    max_payload = max_payload.max(cur);
                    out.push_str("    }\n");
                } else {
                    let base_id = *id;
                    *id += v.fields.len();
                    let pats: Vec<String> = (0..v.fields.len()).map(|i| format!("__sp{}", base_id + i)).collect();
                    out.push_str(&format!("    {ty}::{}({}) => {{\n        unsafe {{ blitz_store_i32({addr}, {v_idx}i32); }}\n", v.name, pats.join(", ")));
                    let mut cur = 0usize;
                    for (i, (_, fty)) in v.fields.iter().enumerate() {
                        cur += self.emit_store_at(fty, base_expr, slot_off + 1 + cur, &pats[i], out, id)?;
                    }
                    max_payload = max_payload.max(cur);
                    out.push_str("    }\n");
                }
            }
            out.push_str("}\n");
            return Ok(1 + max_payload);
        }
        if let Some(fields) = self.concrete_record_fields.get(ty) {
            let mut cur = 0usize;
            for (fname, fty) in fields {
                cur += self.emit_store_at(fty, base_expr, slot_off + cur, &format!("{val_expr}.{fname}"), out, id)?;
            }
            return Ok(cur.max(1));
        }
        Err(format!("Vec/Slice element type '{ty}' is not supported for memory serialization"))
    }

    fn emit_load_at(
        &self,
        owner: &str,
        ty: &str,
        base_expr: &str,
        slot_off: usize,
        out: &mut String,
        helpers: &mut String,
        id: &mut usize,
    ) -> Result<(String, usize), String> {
        let addr = if slot_off == 0 {
            base_expr.to_string()
        } else {
            format!("{base_expr} + {}usize", slot_off * 8)
        };
        let k = *id;
        *id += 1;
        if let Some((_, load_fn, _, is_bool)) = vec_elem_spec(ty) {
            if is_bool {
                out.push_str(&format!("let __v{k} = unsafe {{ {load_fn}({addr}) != 0u8 }};\n"));
            } else {
                out.push_str(&format!("let __v{k} = unsafe {{ {load_fn}({addr}) }};\n"));
            }
            return Ok((format!("__v{k}"), 1));
        }
        if let Some(variants) = self.concrete_enum_map.get(ty) {
            if variants.iter().all(|v| v.fields.is_empty()) {
                let mut arms = Vec::with_capacity(variants.len() + 1);
                for v in variants {
                    arms.push(format!("{}i32 => {ty}::{}", v.discriminant, v.name));
                }
                arms.push(format!("_ => {ty}::{}", variants[0].name));
                out.push_str(&format!(
                    "let __t{k} = unsafe {{ blitz_load_i32({addr}) }};\nlet __v{k} = match __t{k} {{ {} }};\n",
                    arms.join(", ")
                ));
                return Ok((format!("__v{k}"), 1));
            }
            let hname = format!("__load_sub_{k}");
            let mut hbody = String::from("let __tag = unsafe { blitz_load_i32(addr) };\n");
            let mut max_payload = 0usize;
            for (v_idx, v) in variants.iter().enumerate() {
                hbody.push_str(&format!("if __tag == {v_idx}i32 {{\n"));
                let mut cur = 0usize;
                if v.fields.is_empty() {
                    hbody.push_str(&format!("    return {ty}::{};\n", v.name));
                } else if v.is_struct {
                    let mut inits = Vec::with_capacity(v.fields.len());
                    for (fname, fty) in &v.fields {
                        let (fvar, used) = self.emit_load_at(owner, fty, "addr", 1 + cur, &mut hbody, helpers, id)?;
                        cur += used;
                        inits.push(format!("{fname}: {fvar}"));
                    }
                    hbody.push_str(&format!("    return {ty}::{} {{ {} }};\n", v.name, inits.join(", ")));
                } else {
                    let mut vals = Vec::with_capacity(v.fields.len());
                    for (_, fty) in &v.fields {
                        let (fvar, used) = self.emit_load_at(owner, fty, "addr", 1 + cur, &mut hbody, helpers, id)?;
                        cur += used;
                        vals.push(fvar);
                    }
                    hbody.push_str(&format!("    return {ty}::{}({});\n", v.name, vals.join(", ")));
                }
                max_payload = max_payload.max(cur);
                hbody.push_str("}\n");
            }
            // Fallback branch (unreachable for valid tags) constructs variant 0 so every path returns.
            let v0 = &variants[0];
            if v0.fields.is_empty() {
                hbody.push_str(&format!("{ty}::{}\n", v0.name));
            } else if v0.is_struct {
                let mut cur = 0usize;
                let mut inits = Vec::with_capacity(v0.fields.len());
                for (fname, fty) in &v0.fields {
                    let (fvar, used) = self.emit_load_at(owner, fty, "addr", 1 + cur, &mut hbody, helpers, id)?;
                    cur += used;
                    inits.push(format!("{fname}: {fvar}"));
                }
                hbody.push_str(&format!("{ty}::{} {{ {} }}\n", v0.name, inits.join(", ")));
            } else {
                let mut cur = 0usize;
                let mut vals = Vec::with_capacity(v0.fields.len());
                for (_, fty) in &v0.fields {
                    let (fvar, used) = self.emit_load_at(owner, fty, "addr", 1 + cur, &mut hbody, helpers, id)?;
                    cur += used;
                    vals.push(fvar);
                }
                hbody.push_str(&format!("{ty}::{}({})\n", v0.name, vals.join(", ")));
            }
            helpers.push_str(&format!("fn {hname}(addr: usize) -> {ty} {{\n{hbody}}}\n"));
            out.push_str(&format!("let __v{k} = {owner}::{hname}({addr});\n"));
            return Ok((format!("__v{k}"), 1 + max_payload));
        }
        if let Some(fields) = self.concrete_record_fields.get(ty) {
            let mut cur = 0usize;
            let mut inits = Vec::with_capacity(fields.len());
            for (fname, fty) in fields {
                let (fvar, used) = self.emit_load_at(owner, fty, base_expr, slot_off + cur, out, helpers, id)?;
                cur += used;
                inits.push(format!("{fname}: {fvar}"));
            }
            out.push_str(&format!("let __v{k} = {ty} {{ {} }};\n", inits.join(", ")));
            return Ok((format!("__v{k}"), cur.max(1)));
        }
        Err(format!("Vec/Slice element type '{ty}' is not supported for memory deserialization"))
    }

    fn elem_stride_and_codec(&self, owner: &str, elem: &str) -> Result<(usize, String, String, String), String> {
        if let Some((sz, load_fn, store_fn, is_bool)) = vec_elem_spec(elem) {
            let load_body = if is_bool {
                format!("unsafe {{ {load_fn}(addr) != 0u8 }}")
            } else {
                format!("unsafe {{ {load_fn}(addr) }}")
            };
            let store_body = if is_bool {
                format!("unsafe {{ {store_fn}(addr, if val {{ 1u8 }} else {{ 0u8 }}); }}")
            } else {
                format!("unsafe {{ {store_fn}(addr, val); }}")
            };
            return Ok((sz, load_body, store_body, String::new()));
        }
        let mut id = 0usize;
        let mut load_body = String::new();
        let mut helpers = String::new();
        let (res_var, load_slots) = self.emit_load_at(owner, elem, "addr", 0, &mut load_body, &mut helpers, &mut id)?;
        load_body.push_str(&res_var);
        let mut store_body = String::new();
        let store_slots = self.emit_store_at(elem, "addr", 0, "val", &mut store_body, &mut id)?;
        let stride = load_slots.max(store_slots) * 8;
        Ok((stride, load_body, store_body, helpers))
    }

    /// Ensure any `Name<Args>` inside `ty` is instantiated as a concrete Record/Enum (plus its generic impl methods).
    fn ensure_type(&mut self, ty: &str) -> Result<String, String> {
        let resolved_assoc = self.global_assoc_map.get(ty.trim()).cloned();
        let ty = resolved_assoc.as_deref().unwrap_or(ty);
        let ty = normalize_builtin_type(ty);
        if ty == "Formatter" {
            self.ensure_formatter()?;
            return Ok("Formatter".into());
        }
        if ty.starts_with("impl ") {
            return Ok(ty.to_string());
        }
        if let Some(elem) = extract_slice_elem(ty) {
            return self.ensure_type(&format!("Slice<{elem}>"));
        }
        if let Some(rest) = ty.strip_prefix("&'static ") {
            return Ok(format!("&'static {}", self.ensure_type(rest)?));
        }
        if let Some(rest) = ty.strip_prefix("&mut ") {
            return Ok(format!("&mut {}", self.ensure_type(rest)?));
        }
        if let Some(rest) = ty.strip_prefix('&') {
            return Ok(format!("&{}", self.ensure_type(rest)?));
        }
        if let Some(rest) = ty.strip_prefix("*mut ") {
            return Ok(format!("*mut {}", self.ensure_type(rest)?));
        }
        if let Some(rest) = ty.strip_prefix("*const ") {
            return Ok(format!("*const {}", self.ensure_type(rest)?));
        }
        if let Some(inner) = ty.strip_prefix("Box<").and_then(|s| s.strip_suffix('>')) {
            return Ok(format!("Box<{}>", self.ensure_type(inner)?));
        }
        if let Some(inner) = ty.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            if let Some((elem, len)) = inner.rsplit_once(';') {
                return Ok(format!("[{};{len}]", self.ensure_type(elem)?));
            }
        }
        if matches!(ty, "Command" | "Output" | "JoinHandle" | "AtomicI64" | "AtomicBool" | "TcpStream" | "TcpListener" | "UdpSocket" | "SystemTime" | "os") && !self.concrete_record_names.contains("fs") {
            self.ensure_fs_env()?;
            return Ok(ty.to_string());
        }
        if ty == "$Unit" {
            self.ensure_unit();
            return Ok("$Unit".into());
        }
        if let Some((base, raw_args)) = split_generic_type(ty) {
            let mut concrete_args = Vec::with_capacity(raw_args.len());
            for a in &raw_args {
                if a == "()" {
                    self.ensure_unit();
                    concrete_args.push("$Unit".into());
                } else {
                    concrete_args.push(self.ensure_type(a)?);
                }
            }
            let mangled = mangle_generic_name(base, &concrete_args);

            if base == "Vec" && !self.generic_records.contains_key("Vec") {
                if concrete_args.len() != 1 {
                    return Err(format!("Vec expects 1 type argument, got {}", concrete_args.len()));
                }
                if self.concrete_record_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let src = if vec_elem_spec(&concrete_args[0]).is_some() {
                        generate_vec_source(&mangled, &concrete_args[0])?
                    } else {
                        let (sz, load_body, store_body, helpers) = self.elem_stride_and_codec(&mangled, &concrete_args[0])?;
                        generate_vec_source_with_codec(&mangled, &concrete_args[0], sz, &load_body, &store_body, &helpers)
                    };
                    let parsed = frontend::parse_internal_program(&src)?;
                    for r in parsed.records {
                        self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                        self.record_instances.insert(r.name.clone(), ("Vec".into(), concrete_args.clone()));
                        self.concrete_records.push(r);
                    }
                    for f in parsed.functions {
                        self.fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
                        if self.instantiated_fns.insert(f.name.clone()) {
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                return Ok(mangled);
            }

            if base == "Slice" && !self.generic_records.contains_key("Slice") {
                if concrete_args.len() != 1 {
                    return Err(format!("Slice expects 1 type argument, got {}", concrete_args.len()));
                }
                if self.concrete_record_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let (sz, load_body, store_body, helpers) = self.elem_stride_and_codec(&mangled, &concrete_args[0])?;
                    let src = generate_slice_source_with_codec(&mangled, &concrete_args[0], sz, &load_body, &store_body, &helpers);
                    let parsed = frontend::parse_internal_program(&src)?;
                    for r in parsed.records {
                        self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                        self.record_instances.insert(r.name.clone(), ("Slice".into(), concrete_args.clone()));
                        self.concrete_records.push(r);
                    }
                    for f in parsed.functions {
                        self.fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
                        if self.instantiated_fns.insert(f.name.clone()) {
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                return Ok(mangled);
            }

            if base == "VecIter" && !self.generic_records.contains_key("VecIter") {
                if concrete_args.len() != 1 {
                    return Err(format!("VecIter expects 1 type argument, got {}", concrete_args.len()));
                }
                let vec_ty = self.ensure_type(&format!("Vec<{}>", concrete_args[0]))?;
                if self.concrete_record_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let src = generate_vec_iter_source(&mangled, &vec_ty, &concrete_args[0]);
                    let parsed = frontend::parse_internal_program(&src)?;
                    for r in parsed.records {
                        self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                        self.record_instances.insert(r.name.clone(), ("VecIter".into(), concrete_args.clone()));
                        self.concrete_records.push(r);
                    }
                    for f in parsed.functions {
                        self.fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
                        if self.instantiated_fns.insert(f.name.clone()) {
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                return Ok(mangled);
            }

            if base == "$tuple" && !self.generic_records.contains_key("$tuple") {
                if self.concrete_record_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let fields: Vec<(String, String)> = concrete_args
                        .iter()
                        .enumerate()
                        .map(|(i, t)| (i.to_string(), t.clone()))
                        .collect();
                    let rec = Record {
                        name: mangled.clone(),
                        type_params: vec![],
                        fields: fields.clone(),
                        repr: RecordRepr::Rust,
                        derives: vec![],
                    };
                    self.concrete_record_fields.insert(mangled.clone(), fields.clone());
                    self.record_instances.insert(mangled.clone(), ("$tuple".into(), concrete_args.clone()));
                    self.concrete_records.push(rec);
                    let all_scalar = concrete_args.iter().all(|t| matches!(t.as_str(), "i8"|"i16"|"i32"|"i64"|"isize"|"u8"|"u16"|"u32"|"u64"|"usize"|"f32"|"f64"|"bool"));
                    if all_scalar {
                        let _ = self.emit_record_derives(&mangled, &fields, &["PartialEq".into(), "Debug".into(), "Clone".into()]);
                    }
                }
                return Ok(mangled);
            }

            if (base == "Rc" || base == "Arc") && !self.generic_records.contains_key(base) {
                if concrete_args.len() != 1 { return Err(format!("{base} expects 1 type argument")); }
                if self.concrete_record_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let (sz, load_body, store_body, helpers) = self.elem_stride_and_codec(&mangled, &concrete_args[0])?;
                    let src = generate_rc_source(&mangled, &concrete_args[0], sz, &load_body, &store_body, &helpers, base == "Arc");
                    let parsed = frontend::parse_internal_program(&src)?;
                    for r in parsed.records {
                        self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                        self.record_instances.insert(r.name.clone(), (base.into(), concrete_args.clone()));
                        self.concrete_records.push(r);
                    }
                    for f in parsed.functions {
                        self.fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
                        if self.instantiated_fns.insert(f.name.clone()) { self.fn_queue.push_back(f); }
                    }
                }
                return Ok(mangled);
            }

            if base == "Cell" && !self.generic_records.contains_key("Cell") {
                if concrete_args.len() != 1 { return Err("Cell expects 1 type argument".into()); }
                if self.concrete_record_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let (sz, load_body, store_body, helpers) = self.elem_stride_and_codec(&mangled, &concrete_args[0])?;
                    let src = generate_cell_source(&mangled, &concrete_args[0], sz, &load_body, &store_body, &helpers);
                    let parsed = frontend::parse_internal_program(&src)?;
                    for r in parsed.records {
                        self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                        self.record_instances.insert(r.name.clone(), ("Cell".into(), concrete_args.clone()));
                        self.concrete_records.push(r);
                    }
                    for f in parsed.functions {
                        self.fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
                        if self.instantiated_fns.insert(f.name.clone()) { self.fn_queue.push_back(f); }
                    }
                }
                return Ok(mangled);
            }

            if base == "RefCell" && !self.generic_records.contains_key("RefCell") {
                if concrete_args.len() != 1 { return Err("RefCell expects 1 type argument".into()); }
                if self.concrete_record_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let ref_m = format!("{mangled}__Ref");
                    let refmut_m = format!("{mangled}__RefMut");
                    let (sz, load_body, store_body, helpers) = self.elem_stride_and_codec(&mangled, &concrete_args[0])?;
                    let src = generate_refcell_source(&mangled, &ref_m, &refmut_m, &concrete_args[0], sz, &load_body, &store_body, &helpers);
                    let parsed = frontend::parse_internal_program(&src)?;
                    for r in parsed.records {
                        self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                        let kind = if r.name == ref_m { "Ref" } else if r.name == refmut_m { "RefMut" } else { "RefCell" };
                        self.record_instances.insert(r.name.clone(), (kind.into(), concrete_args.clone()));
                        self.concrete_records.push(r);
                    }
                    for f in parsed.functions {
                        self.fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
                        if self.instantiated_fns.insert(f.name.clone()) { self.fn_queue.push_back(f); }
                    }
                }
                return Ok(mangled);
            }

            if base == "BTreeMap" && !self.generic_records.contains_key("BTreeMap") {
                if concrete_args.len() != 2 { return Err(format!("BTreeMap expects 2 type arguments, got {}", concrete_args.len())); }
                if self.concrete_record_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let src = generate_btreemap_source(&mangled, &concrete_args[0], &concrete_args[1])?;
                    let parsed = frontend::parse_internal_program(&src)?;
                    for r in parsed.records {
                        self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                        self.record_instances.insert(r.name.clone(), ("BTreeMap".into(), concrete_args.clone()));
                        self.concrete_records.push(r);
                    }
                    for f in parsed.functions {
                        self.fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
                        if self.instantiated_fns.insert(f.name.clone()) { self.fn_queue.push_back(f); }
                    }
                }
                return Ok(mangled);
            }

            if base == "BTreeSet" && !self.generic_records.contains_key("BTreeSet") {
                if concrete_args.len() != 1 { return Err(format!("BTreeSet expects 1 type argument, got {}", concrete_args.len())); }
                if self.concrete_record_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let src = generate_btreeset_source(&mangled, &concrete_args[0])?;
                    let parsed = frontend::parse_internal_program(&src)?;
                    for r in parsed.records {
                        self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                        self.record_instances.insert(r.name.clone(), ("BTreeSet".into(), concrete_args.clone()));
                        self.concrete_records.push(r);
                    }
                    for f in parsed.functions {
                        self.fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
                        if self.instantiated_fns.insert(f.name.clone()) { self.fn_queue.push_back(f); }
                    }
                }
                return Ok(mangled);
            }

            if base == "HashMap" && !self.generic_records.contains_key("HashMap") {
                if concrete_args.len() != 2 {
                    return Err(format!("HashMap expects 2 type arguments, got {}", concrete_args.len()));
                }
                if self.concrete_record_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let src = match generate_hashmap_source(&mangled, &concrete_args[0], &concrete_args[1]) {
                        Ok(s) => s,
                        Err(e) => {
                            if let Some(fields) = self.concrete_record_fields.get(&concrete_args[0]).cloned() {
                                let kvt = self.ensure_type(&format!("Vec<{}>", concrete_args[0]))?;
                                let vvt = self.ensure_type(&format!("Vec<{}>", concrete_args[1]))?;
                                let avt = self.ensure_type("Vec<u8>")?;
                                generate_hashmap_struct_source(&mangled, &concrete_args[0], &concrete_args[1], &kvt, &vvt, &avt, &fields)
                            } else {
                                return Err(e);
                            }
                        }
                    };
                    let parsed = frontend::parse_internal_program(&src)?;
                    for r in parsed.records {
                        self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                        self.record_instances.insert(r.name.clone(), ("HashMap".into(), concrete_args.clone()));
                        self.concrete_records.push(r);
                    }
                    for f in parsed.functions {
                        self.fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
                        if self.instantiated_fns.insert(f.name.clone()) {
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                return Ok(mangled);
            }

            if matches!(base, "Pin" | "MaybeUninit" | "ManuallyDrop" | "NonNull" | "BinaryHeap" | "LinkedList" | "OnceLock" | "RwLock") && !self.generic_records.contains_key(base) {
                if concrete_args.len() != 1 {
                    return Err(format!("{base} expects 1 type argument, got {}", concrete_args.len()));
                }
                if self.concrete_record_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let src = match base {
                        "Pin" => generate_pin_source(&mangled, &concrete_args[0]),
                        "MaybeUninit" => {
                            let z = default_zero_src(&concrete_args[0], &self.concrete_record_fields);
                            generate_maybe_uninit_source(&mangled, &concrete_args[0], &z)
                        }
                        "ManuallyDrop" => generate_manually_drop_source(&mangled, &concrete_args[0]),
                        "NonNull" => generate_nonnull_source(&mangled),
                        "BinaryHeap" => {
                            let vt = self.ensure_type(&format!("Vec<{}>", concrete_args[0]))?;
                            generate_binary_heap_source(&mangled, &concrete_args[0], &vt)
                        }
                        "LinkedList" => {
                            let vt = self.ensure_type(&format!("Vec<{}>", concrete_args[0]))?;
                            generate_linked_list_source(&mangled, &concrete_args[0], &vt)
                        }
                        "OnceLock" => {
                            let z = default_zero_src(&concrete_args[0], &self.concrete_record_fields);
                            generate_oncelock_source(&mangled, &concrete_args[0], &z)
                        }
                        "RwLock" => generate_rwlock_source(&mangled, &concrete_args[0]),
                        _ => unreachable!(),
                    };
                    let parsed = frontend::parse_internal_program(&src)?;
                    for r in parsed.records {
                        self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                        self.record_instances.insert(r.name.clone(), (base.to_string(), concrete_args.clone()));
                        self.concrete_records.push(r);
                    }
                    for f in parsed.functions {
                        self.fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
                        if self.instantiated_fns.insert(f.name.clone()) {
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                return Ok(mangled);
            }

            if (base == "Sender" || base == "Receiver") && !self.generic_records.contains_key(base) {
                if concrete_args.len() != 1 {
                    return Err(format!("{base} expects 1 type argument, got {}", concrete_args.len()));
                }
                let sender_ty = mangle_generic_name("Sender", &concrete_args);
                let receiver_ty = mangle_generic_name("Receiver", &concrete_args);
                if self.concrete_record_names.insert(sender_ty.clone()) {
                    self.concrete_record_names.insert(receiver_ty.clone());
                    self.bump_instantiations()?;
                    let src = generate_mpsc_source(&concrete_args[0], &sender_ty, &receiver_ty);
                    let parsed = frontend::parse_internal_program(&src)?;
                    for r in parsed.records {
                        let kind = if r.name == sender_ty { "Sender" } else { "Receiver" };
                        self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                        self.record_instances.insert(r.name.clone(), (kind.into(), concrete_args.clone()));
                        self.concrete_records.push(r);
                    }
                    for f in parsed.functions {
                        self.fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
                        if self.instantiated_fns.insert(f.name.clone()) {
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                return Ok(mangled);
            }

            if base == "HashSet" && !self.generic_records.contains_key("HashSet") {
                if concrete_args.len() != 1 {
                    return Err(format!("HashSet expects 1 type argument, got {}", concrete_args.len()));
                }
                if self.concrete_record_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let src = generate_hashset_source(&mangled, &concrete_args[0])?;
                    let parsed = frontend::parse_internal_program(&src)?;
                    for r in parsed.records {
                        self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                        self.record_instances.insert(r.name.clone(), ("HashSet".into(), concrete_args.clone()));
                        self.concrete_records.push(r);
                    }
                    for f in parsed.functions {
                        self.fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
                        if self.instantiated_fns.insert(f.name.clone()) {
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                return Ok(mangled);
            }

            if base == "VecDeque" && !self.generic_records.contains_key("VecDeque") {
                if concrete_args.len() != 1 {
                    return Err(format!("VecDeque expects 1 type argument, got {}", concrete_args.len()));
                }
                if self.concrete_record_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let (sz, load_body, store_body, helpers) = self.elem_stride_and_codec(&mangled, &concrete_args[0])?;
                    let src = generate_vec_deque_source(&mangled, &concrete_args[0], sz, &load_body, &store_body, &helpers);
                    let parsed = frontend::parse_internal_program(&src)?;
                    for r in parsed.records {
                        self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                        self.record_instances.insert(r.name.clone(), ("VecDeque".into(), concrete_args.clone()));
                        self.concrete_records.push(r);
                    }
                    for f in parsed.functions {
                        self.fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
                        if self.instantiated_fns.insert(f.name.clone()) {
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                return Ok(mangled);
            }

            if (base == "Mutex" || base == "MutexGuard") && !self.generic_records.contains_key("Mutex") {
                if concrete_args.len() != 1 {
                    return Err(format!("{base} expects 1 type argument, got {}", concrete_args.len()));
                }
                let m_mangled = mangle_generic_name("Mutex", &concrete_args);
                let g_mangled = mangle_generic_name("MutexGuard", &concrete_args);
                if self.concrete_record_names.insert(m_mangled.clone()) {
                    self.concrete_record_names.insert(g_mangled.clone());
                    self.bump_instantiations()?;
                    let (sz, load_body, store_body, helpers) = self.elem_stride_and_codec(&g_mangled, &concrete_args[0])?;
                    let src = generate_mutex_source(&m_mangled, &g_mangled, &concrete_args[0], sz, &load_body, &store_body, &helpers);
                    let parsed = frontend::parse_internal_program(&src)?;
                    for r in parsed.records {
                        let kind = if r.name == g_mangled { "MutexGuard" } else { "Mutex" };
                        self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                        self.record_instances.insert(r.name.clone(), (kind.into(), concrete_args.clone()));
                        self.concrete_records.push(r);
                    }
                    for f in parsed.functions {
                        self.fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
                        if self.instantiated_fns.insert(f.name.clone()) {
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                return Ok(if base == "MutexGuard" { g_mangled } else { m_mangled });
            }

            if let Some(tpl) = self.generic_records.get(base).cloned() {
                if tpl.type_params.len() != concrete_args.len() {
                    return Err(format!("struct '{base}' expects {} type argument(s), got {}", tpl.type_params.len(), concrete_args.len()));
                }
                if self.concrete_record_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let subst: HashMap<String, String> = tpl.type_params.iter().cloned().zip(concrete_args.iter().cloned()).collect();
                    let mut fields = Vec::with_capacity(tpl.fields.len());
                    for (fname, fty) in &tpl.fields {
                        let sub = subst_type(fty, &subst);
                        let resolved = self.ensure_type(&sub)?;
                        fields.push((fname.clone(), resolved));
                    }
                    self.concrete_record_fields.insert(mangled.clone(), fields.clone());
                    self.record_instances.insert(mangled.clone(), (base.to_string(), concrete_args.clone()));
                    self.concrete_records.push(Record { name: mangled.clone(), type_params: vec![], fields: fields.clone(), repr: tpl.repr, derives: vec![] });
                    if !tpl.derives.is_empty() {
                        self.emit_record_derives(&mangled, &fields, &tpl.derives)?;
                    }
                    self.instantiate_generic_methods(base, &concrete_args, &mangled)?;
                }
                return Ok(mangled);
            }

            if let Some(tpl) = self.generic_enums.get(base).cloned() {
                if tpl.type_params.len() != concrete_args.len() {
                    return Err(format!("enum '{base}' expects {} type argument(s), got {}", tpl.type_params.len(), concrete_args.len()));
                }
                if self.concrete_enum_names.insert(mangled.clone()) {
                    self.bump_instantiations()?;
                    let subst: HashMap<String, String> = tpl.type_params.iter().cloned().zip(concrete_args.iter().cloned()).collect();
                    let mut variants = Vec::with_capacity(tpl.variants.len());
                    for v in &tpl.variants {
                        let mut vfields = Vec::with_capacity(v.fields.len());
                        for (fname, fty) in &v.fields {
                            let sub = subst_type(fty, &subst);
                            let resolved = self.ensure_type(&sub)?;
                            vfields.push((fname.clone(), resolved));
                        }
                        variants.push(EnumVariant {
                            name: v.name.clone(),
                            discriminant: v.discriminant,
                            fields: vfields,
                            is_struct: v.is_struct,
                        });
                    }
                    self.concrete_enum_map.insert(mangled.clone(), variants.clone());
                    self.enum_instances.insert(mangled.clone(), (base.to_string(), concrete_args.clone()));
                    self.concrete_enums.push(EnumDef { name: mangled.clone(), type_params: vec![], variants: variants.clone(), derives: vec![] });
                    if !tpl.derives.is_empty() {
                        self.emit_enum_derives(&mangled, &variants, &tpl.derives)?;
                    }
                    self.instantiate_generic_methods(base, &concrete_args, &mangled)?;
                }
                return Ok(mangled);
            }
            return Err(format!("unknown generic type '{base}'"));
        }
        if ty == "String" && !self.concrete_record_names.contains("String") {
            self.ensure_string()?;
        }
        if ty == "Instant" && !self.concrete_record_names.contains("Instant") {
            self.ensure_instant()?;
        }
        Ok(ty.to_string())
    }

    fn ensure_instant(&mut self) -> Result<(), String> {
        if !self.concrete_record_names.insert("Instant".into()) {
            return Ok(());
        }
        let parsed = frontend::parse_program(PRELUDE_INSTANT)?;
        for r in parsed.records {
            self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
            self.concrete_records.push(r);
        }
        for f in parsed.functions {
            let resolved_ret = match f.result.as_ref() {
                Some(r) => Some(self.ensure_type(r)?),
                None => None,
            };
            self.fn_returns.insert(f.name.clone(), resolved_ret);
            if self.instantiated_fns.insert(f.name.clone()) {
                self.fn_queue.push_back(f);
            }
        }
        Ok(())
    }

    fn ensure_fs_env(&mut self) -> Result<(), String> {
        if !self.concrete_record_names.insert("fs".into()) {
            return Ok(());
        }
        self.concrete_record_names.insert("env".into());
        self.concrete_record_names.insert("io".into());
        self.concrete_record_names.insert("process".into());
        self.concrete_record_names.insert("Command".into());
        self.concrete_record_names.insert("Output".into());
        self.concrete_record_names.insert("thread".into());
        self.concrete_record_names.insert("JoinHandle".into());
        self.concrete_record_names.insert("AtomicI64".into());
        self.concrete_record_names.insert("AtomicBool".into());
        self.concrete_record_names.insert("TcpStream".into());
        self.concrete_record_names.insert("TcpListener".into());
        self.concrete_record_names.insert("UdpSocket".into());
        self.concrete_record_names.insert("SystemTime".into());
        self.concrete_record_names.insert("os".into());
        if !self.concrete_record_names.contains("String") {
            self.ensure_string()?;
        }
        let parsed = frontend::parse_program(PRELUDE_FS_ENV)?;
        for r in parsed.records {
            self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
            self.concrete_records.push(r);
        }
        for f in parsed.functions {
            let resolved_ret = match f.result.as_ref() {
                Some(r) => Some(self.ensure_type(r)?),
                None => None,
            };
            self.fn_returns.insert(f.name.clone(), resolved_ret);
            if self.instantiated_fns.insert(f.name.clone()) {
                self.fn_queue.push_back(f);
            }
        }
        Ok(())
    }

    fn ensure_unit(&mut self) {
        if self.concrete_record_names.insert("$Unit".into()) {
            let fields = vec![("_u".into(), "i32".into())];
            self.concrete_record_fields.insert("$Unit".into(), fields.clone());
            self.concrete_records.push(Record {
                name: "$Unit".into(),
                type_params: vec![],
                fields,
                repr: RecordRepr::Rust,
                derives: vec![],
            });
        }
    }

    fn ensure_formatter(&mut self) -> Result<(), String> {
        if !self.concrete_record_names.insert("Formatter".into()) {
            return Ok(());
        }
        self.ensure_string()?;
        let parsed = frontend::parse_program(PRELUDE_FORMATTER)?;
        for r in parsed.records {
            self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
            self.concrete_records.push(r);
        }
        for f in parsed.functions {
            let resolved_ret = match f.result.as_ref() {
                Some(r) => Some(self.ensure_type(r)?),
                None => None,
            };
            self.fn_returns.insert(f.name.clone(), resolved_ret);
            if self.instantiated_fns.insert(f.name.clone()) {
                self.fn_queue.push_back(f);
            }
        }
        Ok(())
    }

    fn ensure_string(&mut self) -> Result<(), String> {
        if !self.concrete_record_names.insert("String".into()) {
            return Ok(());
        }
        let parsed = frontend::parse_program(PRELUDE_STRING)?;
        for r in parsed.records {
            self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
            self.concrete_records.push(r);
        }
        for f in parsed.functions {
            let resolved_ret = match f.result.as_ref() {
                Some(r) => Some(self.ensure_type(r)?),
                None => None,
            };
            self.fn_returns.insert(f.name.clone(), resolved_ret);
            if self.instantiated_fns.insert(f.name.clone()) {
                self.fn_queue.push_back(f);
            }
        }
        self.fn_returns.insert("String::as_str".into(), Some("&str".into()));
        Ok(())
    }

    fn default_expr_for_type(&mut self, ty: &str) -> Result<String, String> {
        let t = ty.trim();
        match t {
            "bool" => Ok("false".into()),
            "i8" | "i16" | "i32" | "i64" | "isize"
            | "u8" | "u16" | "u32" | "u64" | "usize" => Ok(format!("0{t}")),
            "f32" => Ok("0.0f32".into()),
            "f64" => Ok("0.0f64".into()),
            "&str" | "&'static str" => Ok("\"\"".into()),
            "String" => {
                self.ensure_string()?;
                Ok("String::new()".into())
            }
            _ => {
                let concrete = self.ensure_type(t)?;
                if concrete.starts_with("Vec__") || concrete.starts_with("HashMap__") || concrete.starts_with("HashSet__") {
                    Ok(format!("{concrete}::new()"))
                } else {
                    Ok(format!("{concrete}::default()"))
                }
            }
        }
    }

    fn emit_record_derives(
        &mut self,
        name: &str,
        fields: &[(String, String)],
        derives: &[String],
    ) -> Result<(), String> {
        for d in derives {
            if d == "$union" { continue; }
            self.trait_impls.insert((name.to_string(), d.clone()));
            match d.as_str() {
                "Clone" => {
                    let fname = format!("{name}::clone");
                    if self.instantiated_fns.insert(fname.clone()) {
                        let inits: Vec<String> = fields.iter().map(|(f, _)| format!("{f}: self.{f}")).collect();
                        let src = format!("impl {name} {{ fn clone(&self) -> {name} {{ {name} {{ {} }} }} }}", inits.join(", "));
                        let parsed = frontend::parse_internal_program(&src)?;
                        for f in parsed.functions {
                            self.fn_returns.insert(f.name.clone(), Some(name.to_string()));
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                "PartialEq" => {
                    let fname = format!("{name}::eq");
                    if self.instantiated_fns.insert(fname.clone()) {
                        let checks: Vec<String> = fields.iter().map(|(f, _)| format!("self.{f} == other.{f}")).collect();
                        let body = if checks.is_empty() { "true".to_string() } else { checks.join(" && ") };
                        let src = format!("impl {name} {{ fn eq(&self, other: &{name}) -> bool {{ {body} }} }}");
                        let parsed = frontend::parse_internal_program(&src)?;
                        for f in parsed.functions {
                            self.fn_returns.insert(f.name.clone(), Some("bool".into()));
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                "PartialOrd" => {
                    let fname = format!("{name}::cmp_order");
                    if self.instantiated_fns.insert(fname.clone()) {
                        let mut body = String::new();
                        for (f, _) in fields {
                            body.push_str(&format!(
                                "if self.{f} < other.{f} {{ return -1i32; }}\nif self.{f} > other.{f} {{ return 1i32; }}\n"
                            ));
                        }
                        body.push_str("0i32");
                        let src = format!("impl {name} {{ fn cmp_order(&self, other: &{name}) -> i32 {{ {body} }} }}");
                        let parsed = frontend::parse_internal_program(&src)?;
                        for f in parsed.functions {
                            self.fn_returns.insert(f.name.clone(), Some("i32".into()));
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                "Default" => {
                    let fname = format!("{name}::default");
                    if self.instantiated_fns.insert(fname.clone()) {
                        let mut inits = Vec::with_capacity(fields.len());
                        for (f, fty) in fields {
                            let def = self.default_expr_for_type(fty)?;
                            inits.push(format!("{f}: {def}"));
                        }
                        let src = format!("impl {name} {{ fn default() -> {name} {{ {name} {{ {} }} }} }}", inits.join(", "));
                        let parsed = frontend::parse_internal_program(&src)?;
                        for f in parsed.functions {
                            self.fn_returns.insert(f.name.clone(), Some(name.to_string()));
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                "Debug" => {
                    let fname = format!("{name}::debug_str");
                    if self.instantiated_fns.insert(fname.clone()) {
                        self.ensure_string()?;
                        let src = if fields.is_empty() {
                            format!("impl {name} {{ fn debug_str(&self) -> String {{ String::from(\"{name}\") }} }}")
                        } else {
                            let fmt_parts: Vec<String> = fields.iter().map(|(f, _)| format!("{f}: {{:?}}")).collect();
                            let args: Vec<String> = fields.iter().map(|(f, _)| format!("self.{f}")).collect();
                            format!(
                                "impl {name} {{ fn debug_str(&self) -> String {{ format!(\"{name} {{{{ {} }}}}\", {}) }} }}",
                                fmt_parts.join(", "),
                                args.join(", ")
                            )
                        };
                        let parsed = frontend::parse_internal_program(&src)?;
                        for f in parsed.functions {
                            self.fn_returns.insert(f.name.clone(), Some("String".into()));
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn emit_enum_derives(
        &mut self,
        name: &str,
        variants: &[EnumVariant],
        derives: &[String],
    ) -> Result<(), String> {
        let is_unit = variants.iter().all(|v| v.fields.is_empty());
        for d in derives {
            if d == "$union" { continue; }
            self.trait_impls.insert((name.to_string(), d.clone()));
            match d.as_str() {
                "Clone" => {
                    let fname = format!("{name}::clone");
                    if self.instantiated_fns.insert(fname.clone()) {
                        let arms: Vec<String> = variants.iter().map(|v| {
                            if v.fields.is_empty() {
                                format!("{name}::{} => {name}::{}", v.name, v.name)
                            } else if v.is_struct {
                                let pats: Vec<String> = v.fields.iter().map(|(f, _)| f.clone()).collect();
                                let inits: Vec<String> = v.fields.iter().map(|(f, _)| format!("{f}: {f}")).collect();
                                format!("{name}::{} {{ {} }} => {name}::{} {{ {} }}", v.name, pats.join(", "), v.name, inits.join(", "))
                            } else {
                                let pats: Vec<String> = (0..v.fields.len()).map(|i| format!("v{i}")).collect();
                                format!("{name}::{}({}) => {name}::{}({})", v.name, pats.join(", "), v.name, pats.join(", "))
                            }
                        }).collect();
                        let scrut = if is_unit { "*self" } else { "self" };
                        let src = format!("impl {name} {{ fn clone(&self) -> {name} {{ match {scrut} {{ {} }} }} }}", arms.join(", "));
                        let parsed = frontend::parse_internal_program(&src)?;
                        for f in parsed.functions {
                            self.fn_returns.insert(f.name.clone(), Some(name.to_string()));
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                "PartialEq" => {
                    let fname = format!("{name}::eq");
                    if self.instantiated_fns.insert(fname.clone()) {
                        let src = if is_unit {
                            format!("impl {name} {{ fn eq(&self, other: &{name}) -> bool {{ (*self as i32) == (*other as i32) }} }}")
                        } else {
                            let arms: Vec<String> = variants.iter().map(|v| {
                                if v.fields.is_empty() {
                                    format!("{name}::{} => match other {{ {name}::{} => true, _ => false }}", v.name, v.name)
                                } else if v.is_struct {
                                    let pats_a: Vec<String> = v.fields.iter().map(|(f, _)| format!("{f}: __a_{f}")).collect();
                                    let pats_b: Vec<String> = v.fields.iter().map(|(f, _)| format!("{f}: __b_{f}")).collect();
                                    let cmps: Vec<String> = v.fields.iter().map(|(f, _)| format!("__a_{f} == __b_{f}")).collect();
                                    format!("{name}::{} {{ {} }} => match other {{ {name}::{} {{ {} }} => {}, _ => false }}", v.name, pats_a.join(", "), v.name, pats_b.join(", "), cmps.join(" && "))
                                } else {
                                    let pats_a: Vec<String> = (0..v.fields.len()).map(|i| format!("__a_{i}")).collect();
                                    let pats_b: Vec<String> = (0..v.fields.len()).map(|i| format!("__b_{i}")).collect();
                                    let cmps: Vec<String> = (0..v.fields.len()).map(|i| format!("__a_{i} == __b_{i}")).collect();
                                    format!("{name}::{}({}) => match other {{ {name}::{}({}) => {}, _ => false }}", v.name, pats_a.join(", "), v.name, pats_b.join(", "), cmps.join(" && "))
                                }
                            }).collect();
                            format!("impl {name} {{ fn eq(&self, other: &{name}) -> bool {{ match self {{ {} }} }} }}", arms.join(", "))
                        };
                        let parsed = frontend::parse_internal_program(&src)?;
                        for f in parsed.functions {
                            self.fn_returns.insert(f.name.clone(), Some("bool".into()));
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                "Default" if !variants.is_empty() => {
                    let fname = format!("{name}::default");
                    if self.instantiated_fns.insert(fname.clone()) {
                        let v0 = &variants[0];
                        let body = if v0.fields.is_empty() {
                            format!("{name}::{}", v0.name)
                        } else if v0.is_struct {
                            let mut inits = Vec::with_capacity(v0.fields.len());
                            for (f, fty) in &v0.fields {
                                inits.push(format!("{f}: {}", self.default_expr_for_type(fty)?));
                            }
                            format!("{name}::{} {{ {} }}", v0.name, inits.join(", "))
                        } else {
                            let mut inits = Vec::with_capacity(v0.fields.len());
                            for (_, fty) in &v0.fields {
                                inits.push(self.default_expr_for_type(fty)?);
                            }
                            format!("{name}::{}({})", v0.name, inits.join(", "))
                        };
                        let src = format!("impl {name} {{ fn default() -> {name} {{ {body} }} }}");
                        let parsed = frontend::parse_internal_program(&src)?;
                        for f in parsed.functions {
                            self.fn_returns.insert(f.name.clone(), Some(name.to_string()));
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                "Debug" => {
                    let fname = format!("{name}::debug_str");
                    if self.instantiated_fns.insert(fname.clone()) {
                        self.ensure_string()?;
                        let mut arms = Vec::with_capacity(variants.len());
                        for v in variants {
                            if v.fields.is_empty() {
                                arms.push(format!("{name}::{} => {{ return String::from(\"{}\"); }}", v.name, v.name));
                            } else if v.is_struct {
                                let pats: Vec<String> = v.fields.iter().map(|(f, _)| f.clone()).collect();
                                let fmts: Vec<String> = v.fields.iter().map(|(f, _)| format!("{f}: {{:?}}")).collect();
                                arms.push(format!(
                                    "{name}::{} {{ {} }} => {{ return format!(\"{} {{{{ {} }}}}\", {}); }}",
                                    v.name, pats.join(", "), v.name, fmts.join(", "), pats.join(", ")
                                ));
                            } else {
                                let pats: Vec<String> = (0..v.fields.len()).map(|i| format!("v{i}")).collect();
                                let fmts: Vec<&str> = vec!["{:?}"; v.fields.len()];
                                arms.push(format!(
                                    "{name}::{}({}) => {{ return format!(\"{}({})\", {}); }}",
                                    v.name, pats.join(", "), v.name, fmts.join(", "), pats.join(", ")
                                ));
                            }
                        }
                        let scrut = if is_unit { "*self" } else { "self" };
                        let src = format!("impl {name} {{ fn debug_str(&self) -> String {{ match {scrut} {{ {} }} String::new() }} }}", arms.join(" "));
                        let parsed = frontend::parse_internal_program(&src)?;
                        for f in parsed.functions {
                            self.fn_returns.insert(f.name.clone(), Some("String".into()));
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn bump_instantiations(&mut self) -> Result<(), String> {
        self.total_instantiations += 1;
        if self.total_instantiations > MAX_INSTANTIATIONS {
            return Err("generic monomorphization instantiation limit exceeded".into());
        }
        Ok(())
    }

    fn instantiate_generic_methods(
        &mut self,
        base: &str,
        concrete_args: &[String],
        mangled_target: &str,
    ) -> Result<(), String> {
        let Some(methods) = self.generic_methods.get(base).cloned() else { return Ok(()); };
        for method in methods {
            let Some((raw_target, mname)) = method.name.rsplit_once("::") else { continue; };
            let target_params: Vec<String> = split_generic_type(raw_target)
                .map(|(_, a)| a)
                .unwrap_or_default();
            if target_params.len() != concrete_args.len() { continue; }
            let mut subst = HashMap::new();
            for (tp, ca) in target_params.iter().zip(concrete_args.iter()) {
                subst.insert(tp.clone(), ca.clone());
            }
            // Only instantiate impl methods whose type params are all bound by the target type
            // (methods with additional fn-level type params are instantiated on call!).
            let remaining: Vec<(String, Vec<String>)> = method.type_params.iter()
                .filter(|(t, _)| !subst.contains_key(t))
                .cloned()
                .collect();
            if !remaining.is_empty() { continue; }
            self.check_bounds(&method.name, &method.type_params, &subst)?;

            let concrete_name = format!("{mangled_target}::{mname}");
            if !self.instantiated_fns.insert(concrete_name.clone()) { continue; }
            self.bump_instantiations()?;
            let mut inst = method.clone();
            inst.name = concrete_name.clone();
            inst.type_params.clear();
            for (_, pt) in &mut inst.params {
                let s = subst_type(pt, &subst);
                *pt = self.ensure_type(&s)?;
            }
            if let Some(ref mut r) = inst.result {
                let s = subst_type(r, &subst);
                *r = self.ensure_type(&s)?;
            }
            for st in &mut inst.statements { subst_stmt(st, &subst); }
            if let Some(ref mut t) = inst.tail { subst_expr(t, &subst); }
            self.fn_returns.insert(concrete_name, inst.result.clone());
            self.fn_queue.push_back(inst);
        }
        Ok(())
    }

    fn instantiate_generic_fn(&mut self, base_name: &str, type_args: &[String]) -> Result<String, String> {
        let tpl = self.generic_fns.get(base_name).cloned()
            .ok_or_else(|| format!("unknown generic function '{base_name}'"))?;
        if tpl.type_params.len() != type_args.len() {
            return Err(format!("generic function '{base_name}' expects {} type argument(s), got {}", tpl.type_params.len(), type_args.len()));
        }
        let mut concrete_args = Vec::with_capacity(type_args.len());
        for a in type_args { concrete_args.push(self.ensure_type(a)?); }
        let subst: HashMap<String, String> = tpl.type_params.iter()
            .map(|(t, _)| t.clone())
            .zip(concrete_args.iter().cloned())
            .collect();
        self.check_bounds(base_name, &tpl.type_params, &subst)?;

        let mangled = mangle_generic_name(base_name, &concrete_args);
        if self.instantiated_fns.insert(mangled.clone()) {
            self.bump_instantiations()?;
            let mut inst = tpl;
            inst.name = mangled.clone();
            inst.type_params.clear();
            for (_, pt) in &mut inst.params {
                let s = subst_type(pt, &subst);
                *pt = self.ensure_type(&s)?;
            }
            if let Some(ref mut r) = inst.result {
                let s = subst_type(r, &subst);
                *r = self.ensure_type(&s)?;
            }
            for st in &mut inst.statements { subst_stmt(st, &subst); }
            if let Some(ref mut t) = inst.tail { subst_expr(t, &subst); }
            self.fn_returns.insert(mangled.clone(), inst.result.clone());
            self.fn_queue.push_back(inst);
        }
        Ok(mangled)
    }

    fn infer_expr_type(&self, e: &Expr, env: &HashMap<String, String>) -> Option<String> {
        match e {
            Expr::Bool(_) | Expr::Compare(..) | Expr::Logical(..) => Some("bool".into()),
            Expr::StringLit(_) => Some("&str".into()),
            Expr::Format(..) => Some("String".into()),
            Expr::Try(inner) => {
                let ity = self.infer_expr_type(inner, env)?;
                let base = strip_ref_box(&ity);
                self.concrete_enum_map.get(base)
                    .and_then(|vs| vs.first())
                    .and_then(|v| v.fields.first())
                    .map(|(_, t)| t.clone())
            }
            Expr::Integer(s) => {
                for t in ["f32", "f64", "i128", "u128", "usize", "isize", "i64", "u64", "u32", "i32", "i16", "u16", "i8", "u8"] {
                    if s.ends_with(t) { return Some(t.to_string()); }
                }
                let is_float = !s.starts_with("0x") && !s.starts_with("0X") && !s.starts_with("0b") && !s.starts_with("0B") && !s.starts_with("0o") && !s.starts_with("0O") && !s.ends_with("usize") && !s.ends_with("isize") && (s.contains('.') || s.contains('e') || s.contains('E'));
                if is_float { Some("f64".into()) } else { Some("i32".into()) }
            }
            Expr::Name(n) => env.get(n).or_else(|| self.const_types.get(n)).cloned(),
            Expr::Path(head, _) => Some(mangle_type(head)),
            Expr::Record(name, _) => {
                if let Some((h, _)) = name.rsplit_once("::") { Some(mangle_type(h)) }
                else { Some(mangle_type(name)) }
            }
            Expr::Cast(_, t) => Some(mangle_type(t)),
            Expr::Neg(a) | Expr::Not(a) => self.infer_expr_type(a, env),
            Expr::Binary(_, a, b) => {
                let is_unsuffixed = |ex: &Expr| matches!(ex, Expr::Integer(s) if !s.ends_with("usize") && !s.ends_with("isize") && !s.ends_with("i32") && !s.ends_with("i64") && !s.ends_with("u64") && !s.ends_with("u32") && !s.ends_with("i16") && !s.ends_with("u16") && !s.ends_with("i8") && !s.ends_with("u8") && !s.ends_with("f32") && !s.ends_with("f64"));
                if is_unsuffixed(a) {
                    self.infer_expr_type(b, env).or_else(|| self.infer_expr_type(a, env))
                } else {
                    self.infer_expr_type(a, env).or_else(|| self.infer_expr_type(b, env))
                }
            }
            Expr::If(_, a, b) => {
                let is_unsuffixed = |ex: &Expr| matches!(ex, Expr::Integer(s) if !s.ends_with("usize") && !s.ends_with("isize") && !s.ends_with("i32") && !s.ends_with("i64") && !s.ends_with("u64") && !s.ends_with("u32"));
                if is_unsuffixed(a) {
                    self.infer_expr_type(b, env).or_else(|| self.infer_expr_type(a, env))
                } else {
                    self.infer_expr_type(a, env).or_else(|| self.infer_expr_type(b, env))
                }
            }
            Expr::Match(_, arms) => {
                let is_unsuffixed = |ex: &Expr| matches!(ex, Expr::Integer(s) if !s.ends_with("usize") && !s.ends_with("isize") && !s.ends_with("i32") && !s.ends_with("i64") && !s.ends_with("u64") && !s.ends_with("u32"));
                let mut fallback = None;
                for (_, b) in arms {
                    let is_unsuf = is_unsuffixed(b);
                    if let Some(t) = self.infer_expr_type(b, env) {
                        if !is_unsuf { return Some(t); }
                        if fallback.is_none() { fallback = Some(t); }
                    }
                }
                fallback
            }
            Expr::Block(stmts, tail) => {
                let Some(t) = tail.as_deref() else { return None; };
                let mut inner = env.clone();
                for s in stmts {
                    if let Stmt::Let(n, ty, e) | Stmt::LetMut(n, ty, e) = s {
                        if let Some(et) = ty.as_ref().map(|t| mangle_type(t)).or_else(|| self.infer_expr_type(e, &inner)) {
                            inner.insert(n.clone(), et);
                        }
                    }
                }
                self.infer_expr_type(t, &inner)
            }
            Expr::Borrow(target, m) => {
                let base = target.strip_prefix("$box_deref$").unwrap_or(target);
                env.get(base).map(|t| {
                    let inner = t.strip_prefix("Box<").and_then(|s| s.strip_suffix('>')).unwrap_or(t);
                    format!("&{}{inner}", if *m { "mut " } else { "" })
                })
            }
            Expr::BorrowTemp(inner, m) => {
                self.infer_expr_type(inner, env).map(|t| format!("&{}{t}", if *m { "mut " } else { "" }))
            }
            Expr::Deref(n) => env.get(n).and_then(|t| {
                t.strip_prefix("Box<").and_then(|s| s.strip_suffix('>'))
                    .or_else(|| t.strip_prefix("&'static "))
                    .or_else(|| t.strip_prefix("&mut "))
                    .or_else(|| t.strip_prefix('&'))
            }).map(str::to_owned),
            Expr::Call(n, args) => {
                if n == "$tuple_lit" && !args.is_empty() {
                    let mut elems = Vec::with_capacity(args.len());
                    for a in args {
                        elems.push(self.infer_expr_type(a, env)?);
                    }
                    return Some(mangle_generic_name("$tuple", &elems));
                }
                if n == "$box_new" && args.len() == 1 {
                    return self.infer_expr_type(&args[0], env).map(|t| format!("Box<{t}>"));
                }
                if let Some(vt) = n.strip_prefix("$vec_lit::").or_else(|| n.strip_prefix("$vec_rep::")) {
                    return Some(vt.to_string());
                }
                if (n == "$range_excl" || n == "$range_incl") && args.len() == 2 {
                    let is_unsuf = |ex: &Expr| matches!(ex, Expr::Integer(s) if !s.ends_with("usize") && !s.ends_with("isize") && !s.ends_with("i32") && !s.ends_with("i64") && !s.ends_with("u64") && !s.ends_with("u32"));
                    let ety = if is_unsuf(&args[0]) {
                        self.infer_expr_type(&args[1], env).or_else(|| self.infer_expr_type(&args[0], env))
                    } else {
                        self.infer_expr_type(&args[0], env).or_else(|| self.infer_expr_type(&args[1], env))
                    }
                    .unwrap_or_else(|| "usize".into());
                    return Some(mangle_generic_name("VecIter", &[ety]));
                }
                if let Some((head, variant)) = n.rsplit_once("::") {
                    let base = type_base_name(head);
                    if self.generic_enums.contains_key(base) {
                        if split_generic_type(head).is_some() || head.contains("__") {
                            return Some(mangle_type(head));
                        }
                        if let Some(etpl) = self.generic_enums.get(base) {
                            if let Some(vdef) = etpl.variants.iter().find(|v| v.name == variant) {
                                let tps: HashSet<String> = etpl.type_params.iter().cloned().collect();
                                let mut subst = HashMap::new();
                                for ((_, fty), a) in vdef.fields.iter().zip(args.iter()) {
                                    if let Some(at) = self.infer_expr_type(a, env) {
                                        unify_type(fty, &at, &tps, &mut subst, &self.record_instances, &self.enum_instances);
                                    }
                                }
                                if etpl.type_params.iter().all(|tp| subst.contains_key(tp)) {
                                    let cargs: Vec<String> = etpl.type_params.iter().map(|tp| subst[tp].clone()).collect();
                                    return Some(mangle_generic_name(base, &cargs));
                                }
                            }
                        }
                        return None;
                    }
                    if self.concrete_enum_names.contains(head) {
                        return Some(mangle_type(head));
                    }
                }
                self.fn_returns.get(n)
                    .or_else(|| n.strip_prefix("std::").or_else(|| n.strip_prefix("core::")).and_then(|r| self.fn_returns.get(r)))
                    .cloned().flatten()
            }
            Expr::MethodCall(r, m, _) => {
                let rty = self.infer_expr_type(r, env)?;
                let base = strip_ref_box(&rty);
                if let Some(fld) = m.strip_prefix("$field$") {
                    return self.concrete_record_fields.get(base)
                        .and_then(|fs| fs.iter().find(|(k, _)| k == fld).map(|(_, t)| t.clone()));
                }
                let full = format!("{base}::{m}");
                self.fn_returns.get(&full).cloned().flatten()
            }
            Expr::Array(items) => {
                let first = items.first()?;
                let ety = self.infer_expr_type(first, env)?;
                Some(format!("[{ety};{}]", items.len()))
            }
            Expr::Repeat(val, n) => {
                let ety = self.infer_expr_type(val, env)?;
                Some(format!("[{ety};{n}]"))
            }
            Expr::Index(n, _) => {
                let rty = env.get(n)?;
                let base = strip_ref_box(rty);
                if let Some((kind, args)) = self.record_instances.get(base) {
                    if (kind == "Vec" || kind == "Slice") && args.len() == 1 {
                        return Some(args[0].clone());
                    }
                }
                if let Some(inner) = base.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                    if let Some((el, _)) = inner.rsplit_once(';') {
                        return Some(el.trim().to_string());
                    }
                }
                None
            }
            Expr::Field(n, f) => {
                let mut cur = env.get(n)?.as_str();
                for seg in f.split('.') {
                    let base = strip_ref_box(cur);
                    cur = self.concrete_record_fields.get(base)?
                        .iter().find(|(k, _)| k == seg)?.1.as_str();
                }
                Some(cur.to_string())
            }
            _ => None,
        }
    }

    #[inline(never)]
    fn process_closure(
        &mut self,
        is_move: bool,
        params: Vec<(String, Option<String>)>,
        ret: Option<String>,
        statements: Vec<Stmt>,
        tail: Option<Box<Expr>>,
        env: &HashMap<String, String>,
    ) -> Result<Expr, String> {
        self.closure_counter += 1;
        let cname = format!("__blitz_closure_{}", self.closure_counter);
        let param_names: HashSet<String> = params.iter().map(|(n, _)| n.clone()).collect();
        let mut free = Vec::new();
        let mut seen = HashSet::new();
        let mut bound = param_names.clone();
        collect_free_vars_stmts(&statements, &mut bound, env, &mut free, &mut seen);
        if let Some(ref t) = tail {
            collect_free_vars_expr(t, &bound, env, &mut free, &mut seen);
        }
        let mut mutated = HashSet::new();
        let mut mbnd = param_names.clone();
        collect_mutated_free_vars_stmts(&statements, &mut mbnd, env, &mut mutated);

        let mut cap_fields = Vec::new();
        let mut cap_inits = Vec::new();
        let mut cap_set = HashSet::new();
        // Map `var -> (ptr_field_name, load_fn, store_fn, is_bool)` for mutable-ref scalar captures.
        let mut ref_caps: HashMap<String, (String, &'static str, &'static str, bool)> = HashMap::new();
        let mut needs_mut_self = false;
        for var in &free {
            let vty = env.get(var).cloned().unwrap_or_else(|| "i32".into());
            let cty = self.ensure_type(&vty)?;
            if !is_move && mutated.contains(var) {
                if let Some((_, load_fn, store_fn, is_bool)) = vec_elem_spec(&cty) {
                    let pfield = format!("__ref_{var}");
                    cap_fields.push((pfield.clone(), "usize".into()));
                    cap_inits.push((pfield.clone(), Expr::Call("$addr_of".into(), vec![Expr::Name(var.clone())])));
                    ref_caps.insert(var.clone(), (pfield, load_fn, store_fn, is_bool));
                    continue;
                }
            }
            if cty.starts_with('&') && !cty.starts_with("&mut ") && cty != "&str" && cty != "&'static str" {
                let inner = strip_ref_box(&cty).to_string();
                cap_fields.push((var.clone(), inner));
                cap_inits.push((var.clone(), Expr::Deref(var.clone())));
                cap_set.insert(var.clone());
                continue;
            }
            if mutated.contains(var) {
                needs_mut_self = true;
            }
            cap_fields.push((var.clone(), cty));
            cap_inits.push((var.clone(), Expr::Name(var.clone())));
            cap_set.insert(var.clone());
        }
        if cap_fields.is_empty() {
            cap_fields.push(("_unit".into(), "i32".into()));
            cap_inits.push(("_unit".into(), Expr::Integer("0i32".into())));
        }
        self.concrete_record_fields.insert(cname.clone(), cap_fields.clone());
        self.concrete_record_names.insert(cname.clone());
        self.concrete_records.push(Record {
            name: cname.clone(),
            type_params: vec![],
            fields: cap_fields,
            repr: RecordRepr::Rust,
            derives: vec![],
        });

        let self_ty = if needs_mut_self { format!("&mut {cname}") } else { format!("&{cname}") };
        let mut fn_params = vec![("self".into(), self_ty.clone())];
        let mut body_env = env.clone();
        body_env.insert("self".into(), self_ty);
        for (pn, pt) in params {
            let concrete_pt = if let Some(t) = pt { self.ensure_type(&t)? } else { "i32".into() };
            body_env.insert(pn.clone(), concrete_pt.clone());
            fn_params.push((pn, concrete_pt));
        }
        let mut body_stmts = statements;
        let mut body_tail = tail.map(|b| *b);
        if !cap_set.is_empty() || !ref_caps.is_empty() {
            let mut bnd = param_names;
            rewrite_captures_stmts(&mut body_stmts, &mut bnd, &cap_set, &ref_caps);
            if let Some(ref mut t) = body_tail {
                rewrite_captures_expr(t, &bnd, &cap_set, &ref_caps);
            }
        }
        let mut ret_from_stmt = None;
        for st in &body_stmts {
            match st {
                Stmt::Let(n, ty, e) | Stmt::LetMut(n, ty, e) => {
                    let inferred = ty.as_ref().map(|t| mangle_type(t))
                        .or_else(|| self.infer_expr_type(e, &body_env));
                    if let Some(t) = inferred {
                        body_env.insert(n.clone(), t);
                    }
                }
                Stmt::Return(Some(e)) if ret_from_stmt.is_none() => {
                    ret_from_stmt = self.infer_expr_type(e, &body_env);
                }
                _ => {}
            }
        }
        let result_ty = match ret {
            Some(r) => Some(self.ensure_type(&r)?),
            None => body_tail.as_ref()
                .and_then(|t| self.infer_expr_type(t, &body_env))
                .or(ret_from_stmt),
        };
        let call_name = format!("{cname}::__call");
        let call_fn = Function {
            name: call_name.clone(),
            source_line: 0,
            is_test: false,
            test_ignore: false,
            test_should_panic: false,
            is_extern_c: false,
            is_async: false,
            type_params: vec![],
            lifetime_bounds: vec![],
            param_lifetimes: vec![None; fn_params.len()],
            result_lifetime: None,
            params: fn_params,
            result: result_ty.clone(),
            statements: body_stmts,
            tail: body_tail,
        };
        self.fn_returns.insert(call_name.clone(), result_ty);
        self.instantiated_fns.insert(call_name);
        self.fn_queue.push_back(call_fn);

        Ok(Expr::Record(cname, cap_inits))
    }

    #[inline(never)]
    fn process_call(
        &mut self,
        name: String,
        args: Vec<Expr>,
        expected: Option<&str>,
        env: &HashMap<String, String>,
    ) -> Result<Expr, String> {
        // 1. Closure variable call: `f(x)` -> `f.__call(x)`!
        if let Some(vty) = env.get(&name).cloned() {
            let base = strip_ref_box(&vty);
            if base.starts_with("__blitz_closure_") {
                let mut pargs = Vec::with_capacity(args.len());
                for a in args { pargs.push(self.process_expr(a, None, env)?); }
                return Ok(Expr::MethodCall(Box::new(Expr::Name(name)), "__call".into(), pargs));
            }
        }

        // 1b. Built-in polymorphic tuples and `vec![...]` / `vec![val; count]` macros.
        if name == "$tuple_lit" {
            let exp_elems: Option<Vec<String>> = expected.and_then(|exp| {
                let inner = strip_ref_box(exp);
                self.record_instances.get(inner)
                    .filter(|(b, _)| b == "$tuple")
                    .map(|(_, a)| a.clone())
                    .or_else(|| split_generic_type(inner).filter(|(b, _)| *b == "$tuple").map(|(_, a)| a))
            });
            let mut pargs = Vec::with_capacity(args.len());
            let mut elem_tys = Vec::with_capacity(args.len());
            for (i, a) in args.into_iter().enumerate() {
                let et = exp_elems.as_ref().and_then(|v| v.get(i)).map(String::as_str);
                let pa = self.process_expr(a, et, env)?;
                let it = self.infer_expr_type(&pa, env).or_else(|| et.map(str::to_string))
                    .ok_or_else(|| format!("cannot infer tuple element type for {:?}", pa))?;
                elem_tys.push(self.ensure_type(&it)?);
                pargs.push(pa);
            }
            let mangled = self.ensure_type(&format!("$tuple<{}>", elem_tys.join(",")))?;
            let fields = pargs.into_iter().enumerate().map(|(i, e)| (i.to_string(), e)).collect();
            return Ok(Expr::Record(mangled, fields));
        }
        if name == "$range_from" && args.len() == 1 {
            let a_raw = args.into_iter().next().unwrap();
            let pa = self.process_expr(a_raw, None, env)?;
            let ety = self.infer_expr_type(&pa, env).unwrap_or_else(|| "usize".into());
            let vec_ty = self.ensure_type(&format!("Vec<{ety}>"))?;
            let iter_ty = self.ensure_type(&format!("VecIter<{ety}>"))?;
            let fname = format!("__blitz_range_from_{}", mangle_atom(&ety));
            if self.instantiated_fns.insert(fname.clone()) {
                let src = format!(
                    "fn {fname}(start: {ety}) -> {iter_ty} {{ let mut out = {vec_ty}::with_capacity(1024usize); let mut i = start; let mut cnt = 0usize; while cnt < 1024usize {{ out.push(i); i = i + 1{ety}; cnt = cnt + 1usize; }} {iter_ty} {{ data: out, pos: 0usize }} }}"
                );
                for f in frontend::parse_internal_program(&src)?.functions {
                    self.fn_returns.insert(f.name.clone(), Some(iter_ty.clone()));
                    self.fn_queue.push_back(f);
                }
            }
            return Ok(Expr::Call(fname, vec![pa]));
        }
        if (name == "$range_excl" || name == "$range_incl") && args.len() == 2 {
            let incl = name == "$range_incl";
            let mut it = args.into_iter();
            let a_raw = it.next().unwrap();
            let b_raw = it.next().unwrap();
            let exp_elem = expected.and_then(|exp| {
                let inner = strip_ref_box(exp);
                self.record_instances.get(inner)
                    .filter(|(b, _)| b == "VecIter")
                    .and_then(|(_, v)| v.first().cloned())
            }).or_else(|| {
                let is_unsuf = matches!(&a_raw, Expr::Integer(s) if !s.ends_with("usize") && !s.ends_with("isize") && !s.ends_with("i32") && !s.ends_with("i64") && !s.ends_with("u64") && !s.ends_with("u32"));
                if is_unsuf {
                    self.infer_expr_type(&b_raw, env)
                } else {
                    None
                }
            });
            let pa = self.process_expr(a_raw, exp_elem.as_deref(), env)?;
            let ety = exp_elem
                .or_else(|| self.infer_expr_type(&pa, env))
                .unwrap_or_else(|| "usize".into());
            let pb = self.process_expr(b_raw, Some(&ety), env)?;
            let vec_ty = self.ensure_type(&format!("Vec<{ety}>"))?;
            let iter_ty = self.ensure_type(&format!("VecIter<{ety}>"))?;
            let fname = format!("__blitz_range_{}_{}", mangle_atom(&ety), if incl { "incl" } else { "excl" });
            if self.instantiated_fns.insert(fname.clone()) {
                let cmp_op = if incl { "<=" } else { "<" };
                let src = format!(
                    "fn {fname}(start: {ety}, end: {ety}) -> {iter_ty} {{ let mut out = {vec_ty}::new(); let mut i = start; while i {cmp_op} end {{ out.push(i); i = i + 1{ety}; }} {iter_ty} {{ data: out, pos: 0usize }} }}"
                );
                for f in frontend::parse_internal_program(&src)?.functions {
                    self.fn_returns.insert(f.name.clone(), Some(iter_ty.clone()));
                    self.fn_queue.push_back(f);
                }
            }
            return Ok(Expr::Call(fname, vec![pa, pb]));
        }
        if name == "$async_block" && args.len() == 1 {
            let pc = self.process_expr(args.into_iter().next().unwrap(), None, env)?;
            let cty = self.infer_expr_type(&pc, env);
            let (cname, has_state) = match &pc {
                Expr::Name(n) => (n.clone(), false),
                Expr::Record(r, _) => (r.clone(), true),
                _ => (cty.clone().unwrap_or_default(), true),
            };
            let out_ty = self.fn_returns.get(&format!("{cname}::__call")).cloned().flatten().unwrap_or_else(|| "$Unit".into());
            self.closure_counter += 1;
            let bname = format!("__BlitzAsyncBlk_{}", self.closure_counter);
            let poll_ty = self.ensure_type(&format!("Poll<{out_ty}>"))?;
            let src = if has_state {
                format!("struct {bname} {{ c: {cname} }} impl {bname} {{ fn poll(&mut self) -> {poll_ty} {{ Poll::Ready(self.c.__call()) }} }}")
            } else {
                format!("struct {bname} {{ _u: i32 }} impl {bname} {{ fn poll(&mut self) -> {poll_ty} {{ Poll::Ready({cname}::__call()) }} }}")
            };
            let mut parsed = frontend::parse_internal_program(&src)?;
            for r in parsed.records.drain(..) {
                self.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
                self.concrete_record_names.insert(r.name.clone());
                self.concrete_records.push(r);
            }
            for f in parsed.functions.drain(..) {
                self.fn_returns.insert(f.name.clone(), f.result.clone());
                self.fn_sigs.insert(f.name.clone(), (f.params.iter().map(|(_, t)| t.clone()).collect(), f.result.clone()));
                self.fn_queue.push_back(f);
            }
            self.trait_impls.insert((bname.clone(), "Future".into()));
            self.global_assoc_map.insert(format!("{bname}::Output"), out_ty);
            return Ok(if has_state {
                Expr::Record(bname, vec![("c".into(), pc)])
            } else {
                Expr::Record(bname, vec![("_u".into(), Expr::Integer("0i32".into()))])
            });
        }
        if name == "Default::default" && args.is_empty() {
            let exp = expected.ok_or_else(|| "cannot infer type for Default::default()".to_string())?;
            let def_src = self.default_expr_for_type(exp)?;
            let mut parsed = frontend::parse_internal_program(&format!("fn __tmp() {{ {def_src} }}"))?;
            if let Some(tail) = parsed.functions.pop().and_then(|f| f.tail) {
                return self.process_expr(tail, expected, env);
            }
        }
        if let Some((head, member)) = name.rsplit_once("::") {
            if matches!(head, "std::mem" | "core::mem" | "mem") {
                if let Some((mb, targs)) = split_generic_type(member).or_else(|| member.split_once("::<").and_then(|(b, r)| r.strip_suffix('>').map(|i| (b, vec![i.to_string()])))) {
                    if (mb == "size_of" || mb == "align_of") && args.is_empty() && targs.len() == 1 {
                        let sz = match targs[0].trim() {
                            "i8" | "u8" | "bool" => 1usize,
                            "i16" | "u16" => 2usize,
                            "i32" | "u32" | "f32" | "char" => 4usize,
                            "i128" | "u128" => if mb == "size_of" { 16usize } else { 8usize },
                            "()" => 0usize,
                            _ => 8usize,
                        };
                        return Ok(Expr::Integer(format!("{sz}usize")));
                    }
                }
            }
            if matches!(head, "usize"|"isize"|"u64"|"i64"|"u32"|"i32"|"u16"|"i16"|"u8"|"i8"|"f64"|"f32") && args.len() == 1 {
                if member == "from" {
                    let pa = self.process_expr(args.into_iter().next().unwrap(), None, env)?;
                    if self.infer_expr_type(&pa, env).as_deref() == Some("bool") {
                        let (one, zero) = if matches!(head, "f32" | "f64") {
                            (format!("1.0{head}"), format!("0.0{head}"))
                        } else {
                            (format!("1{head}"), format!("0{head}"))
                        };
                        return Ok(Expr::If(Box::new(pa), Box::new(Expr::Integer(one)), Box::new(Expr::Integer(zero))));
                    }
                    return Ok(Expr::Cast(Box::new(pa), head.to_string()));
                }
                if member == "try_from" {
                    let pa = self.process_expr(args.into_iter().next().unwrap(), None, env)?;
                    let res_ty = self.ensure_type(&format!("Result<{head},i32>"))?;
                    return Ok(Expr::Call(format!("{res_ty}::Ok"), vec![Expr::Cast(Box::new(pa), head.to_string())]));
                }
            }
            if (head == "char" || (head == "u32" && member == "from_u32")) && args.len() == 1 && matches!(member, "from_u32" | "is_whitespace" | "is_alphabetic" | "is_numeric" | "is_alphanumeric") {
                let pa = self.process_expr(args.into_iter().next().unwrap(), None, env)?;
                match member {
                    "from_u32" => {
                        let opt_ty = self.ensure_type("Option<u32>")?;
                        return Ok(Expr::Call(format!("{opt_ty}::Some"), vec![Expr::Cast(Box::new(pa), "u32".into())]));
                    }
                    "is_whitespace" | "is_alphabetic" | "is_numeric" | "is_alphanumeric" => {
                        return self.try_process_scalar_method(&pa, "u32", member, &[], env)
                            .map(|o| o.unwrap_or(pa));
                    }
                    _ => unreachable!(),
                }
            }
        }
        if (name == "$std_cmp_min" || name == "$std_cmp_max" || name == "std::cmp::min" || name == "std::cmp::max") && args.len() == 2 {
            let is_min = name.ends_with("min");
            let mut it = args.into_iter();
            let a = self.process_expr(it.next().unwrap(), expected, env)?;
            let aty = self.infer_expr_type(&a, env).unwrap_or_else(|| "i32".into());
            let b = self.process_expr(it.next().unwrap(), Some(&aty), env)?;
            let op = if is_min { "<=" } else { ">=" };
            self.closure_counter += 1;
            let cid = self.closure_counter;
            let ca = format!("$cmp_a_{cid}");
            let cb = format!("$cmp_b_{cid}");
            return Ok(Expr::Block(
                vec![
                    Stmt::Let(ca.clone(), None, a),
                    Stmt::Let(cb.clone(), None, b),
                ],
                Some(Box::new(Expr::If(
                    Box::new(Expr::Compare(op.into(), Box::new(Expr::Name(ca.clone())), Box::new(Expr::Name(cb.clone())))),
                    Box::new(Expr::Name(ca)),
                    Box::new(Expr::Name(cb)),
                ))),
            ));
        }
        if (name == "$std_mem_swap" || name == "std::mem::swap") && args.len() == 2 {
            let mut it = args.into_iter();
            let a_arg = self.process_expr(it.next().unwrap(), None, env)?;
            let b_arg = self.process_expr(it.next().unwrap(), None, env)?;
            if let (Expr::Borrow(va, true), Expr::Borrow(vb, true)) = (a_arg, b_arg) {
                self.closure_counter += 1;
                let tmp = format!("$sw_t_{}", self.closure_counter);
                return Ok(Expr::Block(
                    vec![
                        Stmt::Let(tmp.clone(), None, Expr::Name(va.clone())),
                        Stmt::Assign(va, Expr::Name(vb.clone())),
                        Stmt::Assign(vb, Expr::Name(tmp)),
                    ],
                    None,
                ));
            }
            return Err("std::mem::swap expects two &mut local variable references".into());
        }
        if (name == "$std_mem_replace" || name == "std::mem::replace") && args.len() == 2 {
            let mut it = args.into_iter();
            let a_arg = self.process_expr(it.next().unwrap(), None, env)?;
            let v_arg = self.process_expr(it.next().unwrap(), None, env)?;
            if let Expr::Borrow(va, true) = a_arg {
                self.closure_counter += 1;
                let tmp = format!("$rp_t_{}", self.closure_counter);
                let (read_e, write_s) = if let Some((root, path)) = va.split_once('.') {
                    (Expr::Field(root.into(), path.into()), Stmt::FieldAssign(root.into(), path.into(), v_arg))
                } else {
                    (Expr::Name(va.clone()), Stmt::Assign(va, v_arg))
                };
                return Ok(Expr::Block(
                    vec![
                        Stmt::Let(tmp.clone(), None, read_e),
                        write_s,
                    ],
                    Some(Box::new(Expr::Name(tmp))),
                ));
            }
            if let Expr::MethodCall(inner_opt, ref m1, _) = a_arg {
                if m1 == "expect" || m1 == "unwrap" {
                    let field_pair = match *inner_opt {
                        Expr::Field(root, path) => Some((root, path)),
                        Expr::MethodCall(base_place, ref m2, _) if m2 == "as_mut" => {
                            if let Expr::Field(root, path) = *base_place { Some((root, path)) } else { None }
                        }
                        _ => None,
                    };
                    if let Some((root, path)) = field_pair {
                        let opt_ty = self.infer_expr_type(&Expr::Field(root.clone(), path.clone()), env)
                            .unwrap_or_default();
                        let opt_base = strip_ref_box(&opt_ty).to_string();
                        self.closure_counter += 1;
                        let tmp = format!("$rp_t_{}", self.closure_counter);
                        return Ok(Expr::Block(
                            vec![
                                Stmt::Let(tmp.clone(), None, Expr::MethodCall(Box::new(Expr::Field(root.clone(), path.clone())), "unwrap".into(), vec![])),
                                Stmt::FieldAssign(root, path, Expr::Call(format!("{opt_base}::Some"), vec![v_arg])),
                            ],
                            Some(Box::new(Expr::Name(tmp))),
                        ));
                    }
                }
            }
            return Err("std::mem::replace expects a &mut local variable reference".into());
        }
        if name == "$vec_lit" {
            let mut pargs = Vec::with_capacity(args.len());
            for a in args { pargs.push(self.process_expr(a, None, env)?); }
            let elem = expected.and_then(|exp| {
                let inner = strip_ref_box(exp);
                self.record_instances.get(inner)
                    .filter(|(b, _)| b == "Vec")
                    .and_then(|(_, a)| a.first().cloned())
                    .or_else(|| split_generic_type(inner).filter(|(b, _)| *b == "Vec").and_then(|(_, a)| a.into_iter().next()))
            }).or_else(|| pargs.first().and_then(|a| self.infer_expr_type(a, env)))
            .ok_or_else(|| "cannot infer element type for vec![]; add a type annotation like `let v: Vec<i32> = vec![];`".to_string())?;
            let mangled = self.ensure_type(&format!("Vec<{elem}>"))?;
            if pargs.is_empty() {
                return Ok(Expr::Call(format!("{mangled}::new"), vec![]));
            }
            return Ok(Expr::Call(format!("$vec_lit::{mangled}"), pargs));
        }
        if name == "$vec_rep" && args.len() == 2 {
            let mut it = args.into_iter();
            let elem_from_exp = expected.and_then(|exp| {
                let inner = strip_ref_box(exp);
                self.record_instances.get(inner)
                    .filter(|(b, _)| b == "Vec")
                    .and_then(|(_, a)| a.first().cloned())
                    .or_else(|| split_generic_type(inner).filter(|(b, _)| *b == "Vec").and_then(|(_, a)| a.into_iter().next()))
            });
            let val = self.process_expr(it.next().unwrap(), elem_from_exp.as_deref(), env)?;
            let cnt = self.process_expr(it.next().unwrap(), Some("usize"), env)?;
            let elem = elem_from_exp.or_else(|| self.infer_expr_type(&val, env))
            .ok_or_else(|| "cannot infer element type for vec![val; count]".to_string())?;
            let mangled = self.ensure_type(&format!("Vec<{elem}>"))?;
            return Ok(Expr::Call(format!("$vec_rep::{mangled}"), vec![val, cnt]));
        }

        // 2. Explicit turbofish generic function call: `foo<i32>(x)`
        if let Some((base, gargs)) = split_generic_type(&name) {
            if self.generic_fns.contains_key(base) {
                let mut pargs = Vec::with_capacity(args.len());
                for a in args { pargs.push(self.process_expr(a, None, env)?); }
                let mangled = self.instantiate_generic_fn(base, &gargs)?;
                return Ok(Expr::Call(mangled, pargs));
            }
        }

        // 3. Qualified call: `Type<Args>::method(...)` or `Enum<Args>::Variant(...)` or `Enum::Variant(...)`
        if name == "thread::spawn" && args.len() == 2 {
            if !self.concrete_record_names.contains("fs") {
                self.ensure_fs_env()?;
            }
            let mut it = args.into_iter();
            let Expr::Name(fn_name) = it.next().unwrap() else {
                return Err("thread::spawn expects a top-level function name as first argument".into());
            };
            let arg_expr = self.process_expr(it.next().unwrap(), Some("i64"), env)?;
            return Ok(Expr::Call(
                "thread::spawn_raw".into(),
                vec![Expr::Call("$os_fn_addr".into(), vec![Expr::Name(fn_name)]), arg_expr],
            ));
        }
        if let Some((head, member)) = name.rsplit_once("::") {
            if matches!(head, "fs" | "env" | "io" | "process" | "Command" | "Output" | "thread" | "JoinHandle" | "AtomicI64" | "AtomicBool" | "TcpStream" | "TcpListener" | "UdpSocket" | "SystemTime" | "os")
                && !self.concrete_record_names.contains("fs")
            {
                self.ensure_fs_env()?;
            }
            if head == "Instant" && !self.concrete_record_names.contains("Instant") {
                self.ensure_instant()?;
            }
            if head == "String" && !self.concrete_record_names.contains("String") {
                self.ensure_string()?;
            }
            if head == "Path" && member == "new" && args.len() == 1 {
                let mut pargs = Vec::with_capacity(1);
                for a in args { pargs.push(self.process_expr(a, Some("&str"), env)?); }
                return Ok(Expr::Call("PathBuf::from".into(), pargs));
            }
            if matches!(head, "i32" | "i64" | "u32" | "u64" | "usize" | "f64" | "bool") && member == "from_str" && args.len() == 1 {
                let arg = args.into_iter().next().unwrap();
                return self.process_method_call(arg, format!("parse::<{head}>"), vec![], env);
            }
            if head == "proc_macro::TokenStream" {
                let mut pargs = Vec::with_capacity(args.len());
                for a in args { pargs.push(self.process_expr(a, None, env)?); }
                return Ok(Expr::Call(format!("TokenStream::{member}"), pargs));
            }
            if head == "TokenStream" && member == "from_str" && args.len() == 1 {
                let pa = self.process_expr(args.into_iter().next().unwrap(), Some("&str"), env)?;
                return Ok(Expr::Call("TokenStream::from_str".into(), vec![pa]));
            }
            if head == "String" && member == "from_str" && args.len() == 1 {
                let pa = self.process_expr(args.into_iter().next().unwrap(), Some("&str"), env)?;
                return Ok(Expr::Call("Result::Ok".into(), vec![Expr::Call("String::from".into(), vec![pa])]));
            }
            if (head == "mpsc" || head == "std::sync::mpsc") && member.starts_with("channel") && args.is_empty() {
                let elem_ty = if let Some((_, targs)) = split_generic_type(member).or_else(|| member.split_once("::<").and_then(|(b, r)| r.strip_suffix('>').map(|i| (b, vec![i.to_string()])))) {
                    targs.first().map(|t| mangle_type(t)).unwrap_or_else(|| "i32".into())
                } else if let Some(exp) = expected {
                    let inner = strip_ref_box(exp);
                    self.concrete_record_fields.get(inner)
                        .and_then(|fs| fs.first())
                        .and_then(|(_, st)| self.record_instances.get(st))
                        .and_then(|(_, ga)| ga.first().cloned())
                        .unwrap_or_else(|| "i32".into())
                } else {
                    "i32".into()
                };
                let s_ty = self.ensure_type(&format!("Sender<{elem_ty}>"))?;
                let r_ty = self.ensure_type(&format!("Receiver<{elem_ty}>"))?;
                let tuple_ty = self.ensure_type(&format!("$tuple<{s_ty},{r_ty}>"))?;
                self.closure_counter += 1;
                let ch_fn = format!("__blitz_mpsc_channel_{}", self.closure_counter);
                if self.instantiated_fns.insert(ch_fn.clone()) {
                    let src = format!(
                        "fn {ch_fn}() -> {tuple_ty} {{ let q = {s_ty}::_alloc_q(); {tuple_ty} {{ 0: {s_ty} {{ q: q }}, 1: {r_ty} {{ q: q }} }} }}"
                    );
                    for f in frontend::parse_internal_program(&src)?.functions {
                        self.fn_returns.insert(f.name.clone(), Some(tuple_ty.clone()));
                        self.fn_sigs.insert(f.name.clone(), (vec![], Some(tuple_ty.clone())));
                        self.fn_queue.push_back(f);
                    }
                }
                return Ok(Expr::Call(ch_fn, vec![]));
            }
            if matches!(head, "std::hint" | "core::hint" | "hint") && member == "unreachable_unchecked" && args.is_empty() {
                self.ensure_unit();
                return Ok(Expr::Record("$Unit".into(), vec![("_u".into(), Expr::Integer("0i32".into()))]));
            }
            if matches!(head, "std::mem" | "core::mem" | "mem") && member == "forget" && args.len() == 1 {
                self.ensure_unit();
                let _ = self.process_expr(args.into_iter().next().unwrap(), None, env)?;
                return Ok(Expr::Record("$Unit".into(), vec![("_u".into(), Expr::Integer("0i32".into()))]));
            }
            if (head == "Rc" || head == "Arc" || head == "Cell" || head == "RefCell" || head == "BTreeMap" || head == "BTreeSet" || head == "Pin" || head == "MaybeUninit" || head == "ManuallyDrop" || head == "NonNull" || head == "BinaryHeap" || head == "LinkedList" || head == "OnceLock" || head == "RwLock") && !self.generic_records.contains_key(head) {
                let mut pargs = Vec::with_capacity(args.len());
                for a in args { pargs.push(self.process_expr(a, None, env)?); }
                if (head == "Rc" || head == "Arc") && member == "clone" && pargs.len() == 1 {
                    let rty = self.infer_expr_type(&pargs[0], env).unwrap_or_default();
                    let rb = strip_ref_box(&rty).to_string();
                    if self.record_instances.get(&rb).is_some_and(|(k, _)| k == head) {
                        return Ok(Expr::Call(format!("{rb}::clone"), pargs));
                    }
                }
                if (head == "Rc" || head == "Arc") && member == "strong_count" && pargs.len() == 1 {
                    let rty = self.infer_expr_type(&pargs[0], env).unwrap_or_default();
                    let rb = strip_ref_box(&rty).to_string();
                    if self.record_instances.get(&rb).is_some_and(|(k, _)| k == head) {
                        return Ok(Expr::Call(format!("{rb}::strong_count"), pargs));
                    }
                }
                let gargs: Vec<String> = expected.and_then(|exp| {
                    let inner = strip_ref_box(exp);
                    self.record_instances.get(inner)
                        .filter(|(b, _)| b == head)
                        .map(|(_, a)| a.clone())
                        .or_else(|| split_generic_type(inner).filter(|(b, _)| *b == head).map(|(_, a)| a))
                }).or_else(|| {
                    if member == "new" && pargs.len() == 1 && matches!(head, "Rc" | "Arc" | "Cell" | "RefCell") {
                        self.infer_expr_type(&pargs[0], env).map(|t| vec![t])
                    } else { None }
                }).or_else(|| {
                    if matches!(head, "Pin" | "RwLock" | "MaybeUninit" | "ManuallyDrop") && member == "new" {
                        pargs.first().and_then(|a| self.infer_expr_type(a, env)).map(|t| vec![t])
                    } else { None }
                }).ok_or_else(|| format!("cannot infer type argument(s) for '{head}::{member}'; add a type annotation or use '{head}::<T>::{member}(...)'"))?;
                let mangled = self.ensure_type(&format!("{head}<{}>", gargs.join(",")))?;
                return Ok(Expr::Call(format!("{mangled}::{member}"), pargs));
            }
            if head == "HashSet" && !self.generic_records.contains_key("HashSet") {
                let mut pargs = Vec::with_capacity(args.len());
                for a in args { pargs.push(self.process_expr(a, None, env)?); }
                let elem = expected.and_then(|exp| {
                    let inner = strip_ref_box(exp);
                    self.record_instances.get(inner)
                        .filter(|(b, _)| b == "HashSet")
                        .and_then(|(_, a)| a.first().cloned())
                        .or_else(|| split_generic_type(inner).filter(|(b, _)| *b == "HashSet").and_then(|(_, a)| a.into_iter().next()))
                }).ok_or_else(|| format!("cannot infer type argument for 'HashSet::{member}'; add a type annotation like `let mut s: HashSet<i32> = HashSet::new();`"))?;
                let mangled = self.ensure_type(&format!("HashSet<{elem}>"))?;
                return Ok(Expr::Call(format!("{mangled}::{member}"), pargs));
            }
            if head == "HashMap" && !self.generic_records.contains_key("HashMap") {
                let mut pargs = Vec::with_capacity(args.len());
                for a in args { pargs.push(self.process_expr(a, None, env)?); }
                let gargs = expected.and_then(|exp| {
                    let inner = strip_ref_box(exp);
                    self.record_instances.get(inner)
                        .filter(|(b, _)| b == "HashMap")
                        .map(|(_, a)| a.clone())
                        .or_else(|| split_generic_type(inner).filter(|(b, _)| *b == "HashMap").map(|(_, a)| a))
                }).ok_or_else(|| format!("cannot infer type arguments for 'HashMap::{member}'; add a type annotation like `let mut m: HashMap<i32, i32> = HashMap::new();`"))?;
                let mangled = self.ensure_type(&format!("HashMap<{}>", gargs.join(",")))?;
                return Ok(Expr::Call(format!("{mangled}::{member}"), pargs));
            }
            if head == "Vec" && !self.generic_records.contains_key("Vec") {
                let mut pargs = Vec::with_capacity(args.len());
                for a in args { pargs.push(self.process_expr(a, None, env)?); }
                let elem = expected.and_then(|exp| {
                    let inner = strip_ref_box(exp);
                    self.record_instances.get(inner)
                        .filter(|(b, _)| b == "Vec")
                        .and_then(|(_, a)| a.first().cloned())
                        .or_else(|| split_generic_type(inner).filter(|(b, _)| *b == "Vec").and_then(|(_, a)| a.into_iter().next()))
                }).ok_or_else(|| format!("cannot infer type argument for 'Vec::{member}'; add a type annotation or use 'Vec::<T>::{member}(...)'"))?;
                let mangled = self.ensure_type(&format!("Vec<{elem}>"))?;
                return Ok(Expr::Call(format!("{mangled}::{member}"), pargs));
            }
            if head == "VecDeque" && !self.generic_records.contains_key("VecDeque") {
                let mut pargs = Vec::with_capacity(args.len());
                for a in args { pargs.push(self.process_expr(a, None, env)?); }
                let elem = expected.and_then(|exp| {
                    let inner = strip_ref_box(exp);
                    self.record_instances.get(inner)
                        .filter(|(b, _)| b == "VecDeque")
                        .and_then(|(_, a)| a.first().cloned())
                        .or_else(|| split_generic_type(inner).filter(|(b, _)| *b == "VecDeque").and_then(|(_, a)| a.into_iter().next()))
                }).ok_or_else(|| format!("cannot infer type argument for 'VecDeque::{member}'; add a type annotation or use 'VecDeque::<T>::{member}(...)'"))?;
                let mangled = self.ensure_type(&format!("VecDeque<{elem}>"))?;
                return Ok(Expr::Call(format!("{mangled}::{member}"), pargs));
            }
            if head == "Mutex" && !self.generic_records.contains_key("Mutex") {
                let mut pargs = Vec::with_capacity(args.len());
                for a in args { pargs.push(self.process_expr(a, None, env)?); }
                let elem = expected.and_then(|exp| {
                    let inner = strip_ref_box(exp);
                    self.record_instances.get(inner)
                        .filter(|(b, _)| b == "Mutex")
                        .and_then(|(_, a)| a.first().cloned())
                        .or_else(|| split_generic_type(inner).filter(|(b, _)| *b == "Mutex").and_then(|(_, a)| a.into_iter().next()))
                }).or_else(|| if member == "new" { pargs.first().and_then(|a| self.infer_expr_type(a, env)) } else { None })
                .ok_or_else(|| format!("cannot infer type argument for 'Mutex::{member}'; use 'Mutex::<T>::{member}(...)'"))?;
                let mangled = self.ensure_type(&format!("Mutex<{elem}>"))?;
                return Ok(Expr::Call(format!("{mangled}::{member}"), pargs));
            }
            if let Some((base, gargs)) = split_generic_type(head) {
                let mangled_head = self.ensure_type(&format!("{base}<{}>", gargs.join(",")))?;
                let mut pargs = Vec::with_capacity(args.len());
                for a in args { pargs.push(self.process_expr(a, None, env)?); }
                return Ok(Expr::Call(format!("{mangled_head}::{member}"), pargs));
            }
            if let Some(methods) = self.generic_methods.get(head).cloned() {
                if let Some(mtpl) = methods.into_iter().find(|m| {
                    m.name.rsplit_once("::").map(|(_, mn)| mn == member).unwrap_or(false)
                }) {
                    let mut pargs = Vec::with_capacity(args.len());
                    for a in args { pargs.push(self.process_expr(a, None, env)?); }
                    let target_params: Vec<String> = mtpl.name.rsplit_once("::")
                        .and_then(|(raw_t, _)| split_generic_type(raw_t))
                        .map(|(_, a)| a)
                        .unwrap_or_default();
                    let tps: HashSet<String> = target_params.iter().cloned().collect();
                    let mut subst = HashMap::new();
                    if let Some(exp) = expected {
                        let exp_inner = strip_ref_box(exp);
                        if let Some((rb, rargs)) = self.record_instances.get(exp_inner) {
                            if rb == head {
                                for (tp, ca) in target_params.iter().zip(rargs.iter()) {
                                    subst.insert(tp.clone(), ca.clone());
                                }
                            }
                        } else if let Some((eb, eargs)) = self.enum_instances.get(exp_inner) {
                            if eb == head {
                                for (tp, ca) in target_params.iter().zip(eargs.iter()) {
                                    subst.insert(tp.clone(), ca.clone());
                                }
                            }
                        } else if let Some((b, bargs)) = split_generic_type(exp_inner) {
                            if b == head {
                                for (tp, ca) in target_params.iter().zip(bargs.iter()) {
                                    subst.insert(tp.clone(), ca.clone());
                                }
                            }
                        }
                    }
                    for ((_, pty), arg) in mtpl.params.iter().zip(pargs.iter()) {
                        if let Some(aty) = self.infer_expr_type(arg, env) {
                            unify_type(pty, &aty, &tps, &mut subst, &self.record_instances, &self.enum_instances);
                        }
                    }
                    let mut gargs = Vec::with_capacity(target_params.len());
                    for tp in &target_params {
                        let ca = subst.get(tp).cloned().ok_or_else(|| {
                            format!("cannot infer type parameter '{tp}' for '{head}::{member}'; use '{head}::<T>::{member}(...)'")
                        })?;
                        gargs.push(ca);
                    }
                    let mangled_head = self.ensure_type(&format!("{head}<{}>", gargs.join(",")))?;
                    return Ok(Expr::Call(format!("{mangled_head}::{member}"), pargs));
                }
            }
            if let Some(etpl) = self.generic_enums.get(head).cloned() {
                if let Some(vdef) = etpl.variants.iter().find(|v| v.name == member) {
                    let tps: HashSet<String> = etpl.type_params.iter().cloned().collect();
                    let mut subst = HashMap::new();
                    if let Some(exp) = expected {
                        if let Some((_, eargs)) = self.enum_instances.get(strip_ref_box(exp)) {
                            for (tp, ca) in etpl.type_params.iter().zip(eargs.iter()) {
                                subst.insert(tp.clone(), ca.clone());
                            }
                        } else if let Some((eb, eargs)) = split_generic_type(strip_ref_box(exp)) {
                            if eb == head {
                                for (tp, ca) in etpl.type_params.iter().zip(eargs.iter()) {
                                    subst.insert(tp.clone(), ca.clone());
                                }
                            }
                        }
                    }
                    let mut pargs = Vec::with_capacity(args.len());
                    for (i, a) in args.into_iter().enumerate() {
                        let f_exp = vdef.fields.get(i).map(|(_, fty)| subst_type(fty, &subst));
                        let f_exp_concrete = match f_exp {
                            Some(ref fe) if !tps.contains(fe) => Some(self.ensure_type(fe)?),
                            _ => None,
                        };
                        pargs.push(self.process_expr(a, f_exp_concrete.as_deref(), env)?);
                    }
                    for ((_, fty), arg) in vdef.fields.iter().zip(pargs.iter()) {
                        if let Some(aty) = self.infer_expr_type(arg, env) {
                            unify_type(fty, &aty, &tps, &mut subst, &self.record_instances, &self.enum_instances);
                        }
                    }
                    let mut gargs = Vec::with_capacity(etpl.type_params.len());
                    for tp in &etpl.type_params {
                        let ca = subst.get(tp).cloned().ok_or_else(|| {
                            format!("cannot infer type parameter '{tp}' for '{head}::{member}'; add type annotation or turbofish '{head}::<T>::{member}'")
                        })?;
                        gargs.push(ca);
                    }
                    let mangled_head = self.ensure_type(&format!("{head}<{}>", gargs.join(",")))?;
                    return Ok(Expr::Call(format!("{mangled_head}::{member}"), pargs));
                }
            }
        }

        // 4. Generic free function call with inferred type arguments: `max(3, 7)` or `apply(f, 10)`
        if let Some(tpl) = self.generic_fns.get(&name).cloned() {
            let mut pargs = Vec::with_capacity(args.len());
            for a in args { pargs.push(self.process_expr(a, None, env)?); }
            let tps: HashSet<String> = tpl.type_params.iter().map(|(t, _)| t.clone()).collect();
            let mut subst = HashMap::new();
            for ((_, pty), arg) in tpl.params.iter().zip(pargs.iter()) {
                if let Some(aty) = self.infer_expr_type(arg, env) {
                    unify_type(pty, &aty, &tps, &mut subst, &self.record_instances, &self.enum_instances);
                }
            }
            if let (Some(ret_tpl), Some(exp)) = (&tpl.result, expected) {
                unify_type(ret_tpl, exp, &tps, &mut subst, &self.record_instances, &self.enum_instances);
            }
            // Resolve associated-type params like `where Iter1: IntoIterator<Item = Elem1>`
            for (tp, bounds) in &tpl.type_params {
                if subst.contains_key(tp) { continue; }
                for b in bounds {
                    if let Some(rest) = b.strip_prefix("$assoc:") {
                        if let Some((src_lhs, aname)) = rest.split_once(':') {
                            let src_tp = src_lhs.trim_start_matches('&');
                            if let Some(src_concrete) = subst.get(src_tp).cloned() {
                                let sb = strip_ref_box(&src_concrete);
                                let resolved = if aname == "Item" {
                                    if let Some((k, a)) = self.record_instances.get(sb) {
                                        if matches!(k.as_str(), "VecIter" | "Vec" | "Slice" | "VecDeque") && !a.is_empty() {
                                            Some(a[0].clone())
                                        } else { None }
                                    } else if let Some(inner) = sb.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                                        inner.rsplit_once(';').map(|(el, _)| el.trim().to_string())
                                    } else {
                                        None
                                    }
                                } else { None }.or_else(|| {
                                    let keys = [
                                        format!("&{sb}::{aname}"),
                                        format!("{sb}::{aname}"),
                                        format!("&{}::{aname}", type_base_name(sb)),
                                        format!("{}::{aname}", type_base_name(sb)),
                                    ];
                                    keys.iter().find_map(|k| self.global_assoc_map.get(k).cloned())
                                });
                                if let Some(mut r) = resolved {
                                    if r == "char" { r = "u32".into(); }
                                    let cr = self.ensure_type(&r)?;
                                    subst.insert(tp.clone(), cr);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            let mut gargs = Vec::with_capacity(tpl.type_params.len());
            for (tp, _) in &tpl.type_params {
                let ca = subst.get(tp).cloned().ok_or_else(|| {
                    format!("cannot infer type parameter '{tp}' in call to '{name}'; use turbofish '{name}::<T>(...)'")
                })?;
                gargs.push(ca);
            }
            let mangled = self.instantiate_generic_fn(&name, &gargs)?;
            let mut coerced = Vec::with_capacity(pargs.len());
            for ((_, pty), pa) in tpl.params.iter().zip(pargs.into_iter()) {
                let sub_p = subst_type(pty, &subst);
                let exp_p = if extract_slice_elem(&sub_p).is_some() {
                    self.ensure_type(&sub_p)?
                } else {
                    mangle_type(&sub_p)
                };
                coerced.push(self.coerce_deref_expr(pa, &exp_p, env)?);
            }
            return Ok(Expr::Call(mangled, coerced));
        }

        // 5. Ordinary function call (with deref coercions `&Vec<T> -> &[T]`, `&String -> &str`).
        let sig_params = self.fn_sigs.get(&name).map(|(ps, _)| ps.clone());
        let mut pargs = Vec::with_capacity(args.len());
        for (i, a) in args.into_iter().enumerate() {
            let pexp = sig_params.as_ref().and_then(|ps| ps.get(i)).map(String::as_str);
            let mut pa = self.process_expr(a, pexp, env)?;
            if let Some(exp) = pexp {
                pa = self.coerce_deref_expr(pa, exp, env)?;
            }
            pargs.push(pa);
        }
        Ok(Expr::Call(name, pargs))
    }

    fn coerce_deref_expr(
        &mut self,
        expr: Expr,
        expected: &str,
        env: &HashMap<String, String>,
    ) -> Result<Expr, String> {
        let Some(aty) = self.infer_expr_type(&expr, env) else { return Ok(expr); };
        if (expected == "&str" || expected == "&'static str") && matches!(aty.as_str(), "&String" | "&mut String") {
            return Ok(Expr::MethodCall(Box::new(expr), "as_str".into(), vec![]));
        }
        if let Some((exp_kind, exp_args)) = self.record_instances.get(strip_ref_box(expected)).cloned() {
            if exp_kind == "Slice" && exp_args.len() == 1 {
                let abase = strip_ref_box(&aty);
                if let Some((akind, aargs)) = self.record_instances.get(abase).cloned() {
                    if akind == "Vec" && aargs == exp_args && aty.starts_with('&') {
                        return self.process_method_call(expr, "as_slice".into(), vec![], env);
                    }
                }
                if let Some(arr) = abase.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                    if let Some((el, _)) = arr.rsplit_once(';') {
                        if el.trim() == exp_args[0] && aty.starts_with('&') {
                            let iter_e = self.process_method_call(expr, "into_iter".into(), vec![], env)?;
                            let data_e = Expr::MethodCall(Box::new(iter_e), "$field$data".into(), vec![]);
                            return self.process_method_call(data_e, "as_slice".into(), vec![], env);
                        }
                    }
                }
            }
        }
        Ok(expr)
    }

    #[inline(never)]
    fn process_method_call(
        &mut self,
        recv: Expr,
        method: String,
        args: Vec<Expr>,
        env: &HashMap<String, String>,
    ) -> Result<Expr, String> {
        if method == "$await" && args.is_empty() {
            return self.process_call("block_on".into(), vec![recv], None, env);
        }
        // Strip method turbofish if present: `parse::<i32>` -> ("parse", Some(["i32"]))
        let (method_base, turbo_args): (String, Option<Vec<String>>) = if let Some((mb, rest)) = method.split_once("::<") {
            if let Some(inner) = rest.strip_suffix('>') {
                let parts: Vec<String> = inner.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                (mb.to_string(), Some(parts))
            } else { (method.clone(), None) }
        } else { (method.clone(), None) };
        let method = method_base;

        let pr = self.process_expr(recv, None, env)?;
        let rty = self.infer_expr_type(&pr, env);
        let rbase = rty.as_deref().map(strip_ref_box).map(str::to_owned);

        // Chained postfix indexing `expr[idx]` lowered via `$index`.
        if method == "$index" && args.len() == 1 {
            let idx_e = self.process_expr(args.into_iter().next().unwrap(), None, env)?;
            if let Some(ref rb) = rbase {
                if rb == "String" || rb == "&str" || rb == "&'static str" || rb == "$str" {
                    let srecv = if rb == "String" { pr } else {
                        if !self.concrete_record_names.contains("String") { self.ensure_string()?; }
                        Expr::Call("String::from_view".into(), vec![pr])
                    };
                    return Ok(Expr::MethodCall(Box::new(srecv), "byte_at".into(), vec![Expr::Cast(Box::new(idx_e), "usize".into())]));
                }
                if let Some((kind, _)) = self.record_instances.get(rb) {
                    if kind == "Vec" || kind == "Slice" {
                        return Ok(Expr::MethodCall(Box::new(pr), "at".into(), vec![Expr::Cast(Box::new(idx_e), "usize".into())]));
                    }
                    if kind == "HashMap" || kind == "BTreeMap" {
                        return Ok(Expr::MethodCall(Box::new(Expr::MethodCall(Box::new(pr), "get".into(), vec![idx_e])), "unwrap".into(), vec![]));
                    }
                }
            }
            return Ok(Expr::MethodCall(Box::new(pr), "$index".into(), vec![idx_e]));
        }

        // String / &str and scalar (char, u8, int, float) methods extracted to keep debug stack frames small.
        if let Some(ref rb) = rbase {
            if let Some(res) = self.try_process_str_method(&pr, rb, &method, turbo_args.as_deref(), &args, env)? {
                return Ok(res);
            }
            if let Some(res) = self.try_process_scalar_method(&pr, rb, &method, &args, env)? {
                return Ok(res);
            }
        }
        // Lazily synthesize Vec/Slice view & iterator entry methods on demand.
        if let Some(ref rb) = rbase {
            if let Some((kind, rargs)) = self.record_instances.get(rb).cloned() {
                if kind == "Vec" && rargs.len() == 1 {
                    let elem = &rargs[0];
                    if method == "as_slice" && args.is_empty() {
                        let slice_ty = self.ensure_type(&format!("Slice<{elem}>"))?;
                        let fname = format!("{rb}::as_slice");
                        if self.instantiated_fns.insert(fname.clone()) {
                            let src = format!(
                                "impl {rb} {{ fn as_slice(&self) -> {slice_ty} {{ {slice_ty} {{ ptr: self.ptr, len: self.len }} }} }}"
                            );
                            for f in frontend::parse_program(&src)?.functions {
                                self.fn_returns.insert(f.name.clone(), Some(slice_ty.clone()));
                                self.fn_queue.push_back(f);
                            }
                        }
                        return Ok(Expr::MethodCall(Box::new(pr), method, vec![]));
                    }
                    if method == "slice" && args.len() == 2 {
                        let slice_ty = self.ensure_type(&format!("Slice<{elem}>"))?;
                        let (sz, _, _, _) = self.elem_stride_and_codec(rb, elem)?;
                        let fname = format!("{rb}::slice");
                        if self.instantiated_fns.insert(fname.clone()) {
                            let src = format!(
                                "impl {rb} {{ fn slice(&self, start: usize, end: usize) -> {slice_ty} {{ assert!(start <= end, \"slice start > end\"); assert!(end <= self.len, \"slice end out of bounds\"); {slice_ty} {{ ptr: self.ptr + start * {sz}usize, len: end - start }} }} }}"
                            );
                            for f in frontend::parse_program(&src)?.functions {
                                self.fn_returns.insert(f.name.clone(), Some(slice_ty.clone()));
                                self.fn_queue.push_back(f);
                            }
                        }
                        let mut pargs = Vec::with_capacity(2);
                        for a in args { pargs.push(self.process_expr(a, Some("usize"), env)?); }
                        return Ok(Expr::MethodCall(Box::new(pr), method, pargs));
                    }
                    if method == "iter" && args.is_empty() {
                        let iter_ty = self.ensure_type(&format!("VecIter<{elem}>"))?;
                        let fname = format!("{rb}::iter");
                        if self.instantiated_fns.insert(fname.clone()) {
                            let src = format!(
                                "impl {rb} {{ fn iter(&self) -> {iter_ty} {{ let mut out = {rb}::with_capacity(self.len); let mut i = 0usize; while i < self.len {{ out.push(self.at(i)); i = i + 1usize; }} {iter_ty} {{ data: out, pos: 0usize }} }} }}"
                            );
                            for f in frontend::parse_program(&src)?.functions {
                                self.fn_returns.insert(f.name.clone(), Some(iter_ty.clone()));
                                self.fn_queue.push_back(f);
                            }
                        }
                        return Ok(Expr::MethodCall(Box::new(pr), method, vec![]));
                    }
                    if method == "into_iter" && args.is_empty() {
                        let iter_ty = self.ensure_type(&format!("VecIter<{elem}>"))?;
                        let fname = format!("{rb}::into_iter");
                        if self.instantiated_fns.insert(fname.clone()) {
                            let src = format!(
                                "impl {rb} {{ fn into_iter(self) -> {iter_ty} {{ {iter_ty} {{ data: self, pos: 0usize }} }} }}"
                            );
                            for f in frontend::parse_internal_program(&src)?.functions {
                                self.fn_returns.insert(f.name.clone(), Some(iter_ty.clone()));
                                self.fn_queue.push_back(f);
                            }
                        }
                        return Ok(Expr::MethodCall(Box::new(pr), method, vec![]));
                    }
                    if method == "extend_from_slice" && args.len() == 1 {
                        let other_e = self.process_expr(args.into_iter().next().unwrap(), None, env)?;
                        let o_ty = self.infer_expr_type(&other_e, env).unwrap_or_default();
                        let o_base = strip_ref_box(&o_ty).to_string();
                        let mname = format!("extend_from_slice__{}", mangle_atom(&o_base));
                        let fname = format!("{rb}::{mname}");
                        if self.instantiated_fns.insert(fname.clone()) {
                            let src = format!(
                                "impl {rb} {{ fn {mname}(&mut self, other: &{o_base}) {{ let mut i = 0usize; while i < other.len() {{ self.push(other.at(i)); i = i + 1usize; }} }} }}"
                            );
                            for f in frontend::parse_internal_program(&src)?.functions {
                                self.fn_returns.insert(f.name.clone(), None);
                                self.fn_queue.push_back(f);
                            }
                        }
                        return Ok(Expr::MethodCall(Box::new(pr), mname, vec![other_e]));
                    }
                    if (method == "split_at" || method == "split_at_mut") && args.len() == 1 {
                        let mid_e = self.process_expr(args.into_iter().next().unwrap(), Some("usize"), env)?;
                        let slice_ty = self.ensure_type(&format!("Slice<{elem}>"))?;
                        let pair_ty = self.ensure_type(&format!("$tuple<{slice_ty},{slice_ty}>"))?;
                        let fname = format!("{rb}::{method}");
                        if self.instantiated_fns.insert(fname.clone()) {
                            let sig = if method == "split_at_mut" { "&mut self" } else { "&self" };
                            let src = format!(
                                "impl {rb} {{ fn {method}({sig}, mid: usize) -> {pair_ty} {{ (self.slice(0usize, mid), self.slice(mid, self.len)) }} }}"
                            );
                            for f in frontend::parse_internal_program(&src)?.functions {
                                self.fn_returns.insert(f.name.clone(), Some(pair_ty.clone()));
                                self.fn_queue.push_back(f);
                            }
                        }
                        return Ok(Expr::MethodCall(Box::new(pr), method, vec![mid_e]));
                    }
                } else if kind == "Slice" && rargs.len() == 1 && (method == "iter" || method == "into_iter") && args.is_empty() {
                    let elem = &rargs[0];
                    let vec_ty = self.ensure_type(&format!("Vec<{elem}>"))?;
                    let iter_ty = self.ensure_type(&format!("VecIter<{elem}>"))?;
                    let fname = format!("{rb}::iter");
                    if self.instantiated_fns.insert(fname.clone()) {
                        let src = format!(
                            "impl {rb} {{ fn iter(&self) -> {iter_ty} {{ let mut out = {vec_ty}::with_capacity(self.len); let mut i = 0usize; while i < self.len {{ out.push(self.at(i)); i = i + 1usize; }} {iter_ty} {{ data: out, pos: 0usize }} }} }}"
                        );
                        for f in frontend::parse_program(&src)?.functions {
                            self.fn_returns.insert(f.name.clone(), Some(iter_ty.clone()));
                            self.fn_queue.push_back(f);
                        }
                    }
                    return Ok(Expr::MethodCall(Box::new(pr), method, vec![]));
                } else if kind == "BTreeMap" && rargs.len() == 2 && args.is_empty() && (method == "keys" || method == "values") {
                    let key_ty = &rargs[0];
                    let val_ty = &rargs[1];
                    if method == "keys" {
                        if matches!(key_ty.as_str(), "String" | "&str" | "&'static str") {
                            if !self.concrete_record_names.contains("String") { self.ensure_string()?; }
                            let vec_ty = self.ensure_type("Vec<String>")?;
                            let fname = format!("{rb}::keys");
                            if self.instantiated_fns.insert(fname.clone()) {
                                let src = format!(
                                    "impl {rb} {{ fn keys(&self) -> {vec_ty} {{ let mut out = {vec_ty}::with_capacity(self.len); let mut idx = 0usize; while idx < self.len {{ let ep = unsafe {{ blitz_load_usize(self.keys_ptr + idx * 8usize) }}; let el = unsafe {{ blitz_load_usize(self.keys_len + idx * 8usize) }}; let mut s = String::with_capacity(el); let mut j = 0usize; while j < el {{ s.push_byte(unsafe {{ blitz_load_u8(ep + j) }}); j = j + 1usize; }} out.push(s); idx = idx + 1usize; }} out }} }}"
                                );
                                for f in frontend::parse_internal_program(&src)?.functions {
                                    self.fn_returns.insert(f.name.clone(), Some(vec_ty.clone()));
                                    self.fn_queue.push_back(f);
                                }
                            }
                            return Ok(Expr::MethodCall(Box::new(pr), method, vec![]));
                        } else if let Some((ksz, kload, _, kis_bool)) = vec_elem_spec(key_ty) {
                            let vec_ty = self.ensure_type(&format!("Vec<{key_ty}>"))?;
                            let fname = format!("{rb}::keys");
                            if self.instantiated_fns.insert(fname.clone()) {
                                let k_load = if kis_bool { format!("{kload}(self.keys_ptr + idx * {ksz}usize) != 0u8") } else { format!("{kload}(self.keys_ptr + idx * {ksz}usize)") };
                                let src = format!(
                                    "impl {rb} {{ fn keys(&self) -> {vec_ty} {{ let mut out = {vec_ty}::with_capacity(self.len); let mut idx = 0usize; while idx < self.len {{ out.push(unsafe {{ {k_load} }}); idx = idx + 1usize; }} out }} }}"
                                );
                                for f in frontend::parse_internal_program(&src)?.functions {
                                    self.fn_returns.insert(f.name.clone(), Some(vec_ty.clone()));
                                    self.fn_queue.push_back(f);
                                }
                            }
                            return Ok(Expr::MethodCall(Box::new(pr), method, vec![]));
                        }
                    } else if let Some((vsz, vload, _, vis_bool)) = vec_elem_spec(val_ty) {
                        let vec_ty = self.ensure_type(&format!("Vec<{val_ty}>"))?;
                        let fname = format!("{rb}::values");
                        if self.instantiated_fns.insert(fname.clone()) {
                            let v_load = if vis_bool { format!("{vload}(self.vals_ptr + idx * {vsz}usize) != 0u8") } else { format!("{vload}(self.vals_ptr + idx * {vsz}usize)") };
                            let src = format!(
                                "impl {rb} {{ fn values(&self) -> {vec_ty} {{ let mut out = {vec_ty}::with_capacity(self.len); let mut idx = 0usize; while idx < self.len {{ out.push(unsafe {{ {v_load} }}); idx = idx + 1usize; }} out }} }}"
                            );
                            for f in frontend::parse_internal_program(&src)?.functions {
                                self.fn_returns.insert(f.name.clone(), Some(vec_ty.clone()));
                                self.fn_queue.push_back(f);
                            }
                        }
                        return Ok(Expr::MethodCall(Box::new(pr), method, vec![]));
                    }
                } else if kind == "HashMap" && rargs.len() == 2 && args.is_empty() && (method == "keys" || method == "values") {
                    let key_ty = &rargs[0];
                    let val_ty = &rargs[1];
                    if method == "keys" {
                        if let Some((ksz, kload, _, kis_bool)) = vec_elem_spec(key_ty) {
                            let vec_ty = self.ensure_type(&format!("Vec<{key_ty}>"))?;
                            let fname = format!("{rb}::keys");
                            if self.instantiated_fns.insert(fname.clone()) {
                                let k_load = if kis_bool { format!("{kload}(self.keys_ptr + idx * {ksz}usize) != 0u8") } else { format!("{kload}(self.keys_ptr + idx * {ksz}usize)") };
                                let src = format!(
                                    "impl {rb} {{ fn keys(&self) -> {vec_ty} {{ let mut out = {vec_ty}::with_capacity(self.len); let mut idx = 0usize; while idx < self.cap {{ if unsafe {{ blitz_load_u8(self.states_ptr + idx) }} == 1u8 {{ out.push(unsafe {{ {k_load} }}); }} idx = idx + 1usize; }} out }} }}"
                                );
                                for f in frontend::parse_program(&src)?.functions {
                                    self.fn_returns.insert(f.name.clone(), Some(vec_ty.clone()));
                                    self.fn_queue.push_back(f);
                                }
                            }
                            return Ok(Expr::MethodCall(Box::new(pr), method, vec![]));
                        }
                    } else if let Some((vsz, vload, _, vis_bool)) = vec_elem_spec(val_ty) {
                        let vec_ty = self.ensure_type(&format!("Vec<{val_ty}>"))?;
                        let fname = format!("{rb}::values");
                        if self.instantiated_fns.insert(fname.clone()) {
                            let v_load = if vis_bool { format!("{vload}(self.vals_ptr + idx * {vsz}usize) != 0u8") } else { format!("{vload}(self.vals_ptr + idx * {vsz}usize)") };
                            let src = format!(
                                "impl {rb} {{ fn values(&self) -> {vec_ty} {{ let mut out = {vec_ty}::with_capacity(self.len); let mut idx = 0usize; while idx < self.cap {{ if unsafe {{ blitz_load_u8(self.states_ptr + idx) }} == 1u8 {{ out.push(unsafe {{ {v_load} }}); }} idx = idx + 1usize; }} out }} }}"
                            );
                            for f in frontend::parse_program(&src)?.functions {
                                self.fn_returns.insert(f.name.clone(), Some(vec_ty.clone()));
                                self.fn_queue.push_back(f);
                            }
                        }
                        return Ok(Expr::MethodCall(Box::new(pr), method, vec![]));
                    }
                } else if kind == "VecIter" && rargs.len() == 1
                    && matches!(method.as_str(), "enumerate" | "zip" | "chain")
                {
                    let elem = rargs[0].clone();
                    if method == "enumerate" && args.is_empty() {
                        let pair_ty = self.ensure_type(&format!("$tuple<usize,{elem}>"))?;
                        let vec_ty = self.ensure_type(&format!("Vec<{pair_ty}>"))?;
                        let iter_ty = self.ensure_type(&format!("VecIter<{pair_ty}>"))?;
                        let fname = format!("{rb}::enumerate");
                        if self.instantiated_fns.insert(fname.clone()) {
                            let src = format!(
                                "impl {rb} {{ fn enumerate(self) -> {iter_ty} {{ let mut src = self.data; let avail = if self.pos >= src.len() {{ 0usize }} else {{ src.len() - self.pos }}; let mut out = {vec_ty}::with_capacity(avail); let mut i = self.pos; let mut idx = 0usize; while i < src.len() {{ out.push((idx, src.at(i))); i = i + 1usize; idx = idx + 1usize; }} {iter_ty} {{ data: out, pos: 0usize }} }} }}"
                            );
                            for f in frontend::parse_internal_program(&src)?.functions {
                                self.fn_returns.insert(f.name.clone(), Some(iter_ty.clone()));
                                self.fn_queue.push_back(f);
                            }
                        }
                        return Ok(Expr::MethodCall(Box::new(pr), method, vec![]));
                    }
                    if method == "zip" && args.len() == 1 {
                        let raw_other = self.process_expr(args[0].clone(), None, env)?;
                        let raw_ty = self.infer_expr_type(&raw_other, env).unwrap_or_default();
                        let raw_base = strip_ref_box(&raw_ty).to_string();
                        let other_e = if self.record_instances.get(&raw_base).is_some_and(|(k, _)| k == "VecIter") {
                            raw_other
                        } else {
                            self.process_method_call(raw_other, "into_iter".into(), vec![], env)?
                        };
                        let o_ty = self.infer_expr_type(&other_e, env).unwrap_or_default();
                        let o_base = strip_ref_box(&o_ty).to_string();
                        if let Some((okind, oargs)) = self.record_instances.get(&o_base).cloned() {
                            if okind == "VecIter" && oargs.len() == 1 {
                                let o_elem = &oargs[0];
                                let pair_ty = self.ensure_type(&format!("$tuple<{elem},{o_elem}>"))?;
                                let vec_ty = self.ensure_type(&format!("Vec<{pair_ty}>"))?;
                                let iter_ty = self.ensure_type(&format!("VecIter<{pair_ty}>"))?;
                                let mname = format!("zip__{}", mangle_atom(&o_base));
                                let fname = format!("{rb}::{mname}");
                                if self.instantiated_fns.insert(fname.clone()) {
                                    let src = format!(
                                        "impl {rb} {{ fn {mname}(self, other: {o_base}) -> {iter_ty} {{ let mut a = self.data; let mut b = other.data; let na = if self.pos >= a.len() {{ 0usize }} else {{ a.len() - self.pos }}; let nb = if other.pos >= b.len() {{ 0usize }} else {{ b.len() - other.pos }}; let n = if na < nb {{ na }} else {{ nb }}; let mut out = {vec_ty}::with_capacity(n); let mut i = 0usize; while i < n {{ out.push((a.at(self.pos + i), b.at(other.pos + i))); i = i + 1usize; }} {iter_ty} {{ data: out, pos: 0usize }} }} }}"
                                    );
                                    for f in frontend::parse_internal_program(&src)?.functions {
                                        self.fn_returns.insert(f.name.clone(), Some(iter_ty.clone()));
                                        self.fn_queue.push_back(f);
                                    }
                                }
                                return Ok(Expr::MethodCall(Box::new(pr), mname, vec![other_e]));
                            }
                        }
                    }
                    if method == "chain" && args.len() == 1 {
                        let other_e = self.process_expr(args.into_iter().next().unwrap(), None, env)?;
                        let vec_ty = self.ensure_type(&format!("Vec<{elem}>"))?;
                        let fname = format!("{rb}::chain");
                        if self.instantiated_fns.insert(fname.clone()) {
                            let src = format!(
                                "impl {rb} {{ fn chain(self, other: {rb}) -> {rb} {{ let mut a = self.data; let mut b = other.data; let mut out = {vec_ty}::new(); let mut i = self.pos; while i < a.len() {{ out.push(a.at(i)); i = i + 1usize; }} let mut j = other.pos; while j < b.len() {{ out.push(b.at(j)); j = j + 1usize; }} {rb} {{ data: out, pos: 0usize }} }} }}"
                            );
                            for f in frontend::parse_internal_program(&src)?.functions {
                                self.fn_returns.insert(f.name.clone(), Some(rb.clone()));
                                self.fn_queue.push_back(f);
                            }
                        }
                        return Ok(Expr::MethodCall(Box::new(pr), method, vec![other_e]));
                    }
                } else if (kind == "Rc" || kind == "Arc") && rargs.len() == 1
                    && !matches!(method.as_str(), "clone" | "strong_count" | "get" | "as_ptr" | "drop")
                {
                    let inner_ty = rargs[0].clone();
                    if let Some((ik, iargs)) = self.record_instances.get(&inner_ty).cloned() {
                        if ik == "RefCell" && (method == "borrow" || method == "borrow_mut") && args.is_empty() {
                            let guard_ty = if method == "borrow" { format!("{inner_ty}__Ref") } else { format!("{inner_ty}__RefMut") };
                            let fname = format!("{rb}::{method}");
                            if self.instantiated_fns.insert(fname.clone()) {
                                let src = if method == "borrow" {
                                    format!("impl {rb} {{ fn borrow(&self) -> {guard_ty} {{ let cell_ptr = unsafe {{ blitz_load_usize(self.ptr + 8usize) }}; let st = unsafe {{ blitz_load_i64(cell_ptr + 8usize) }}; assert!(st >= 0i64, \"RefCell already mutably borrowed\"); unsafe {{ blitz_store_i64(cell_ptr + 8usize, st + 1i64); }} {guard_ty} {{ ptr: cell_ptr }} }} }}")
                                } else {
                                    format!("impl {rb} {{ fn borrow_mut(&self) -> {guard_ty} {{ let cell_ptr = unsafe {{ blitz_load_usize(self.ptr + 8usize) }}; let st = unsafe {{ blitz_load_i64(cell_ptr + 8usize) }}; assert!(st == 0i64, \"RefCell already borrowed\"); unsafe {{ blitz_store_i64(cell_ptr + 8usize, -1i64); }} {guard_ty} {{ ptr: cell_ptr }} }} }}")
                                };
                                for f in frontend::parse_program(&src)?.functions {
                                    self.fn_returns.insert(f.name.clone(), Some(guard_ty.clone()));
                                    self.fn_queue.push_back(f);
                                }
                            }
                            return Ok(Expr::MethodCall(Box::new(pr), method, vec![]));
                        }
                        if ik == "Mutex" && method == "lock" && args.is_empty() && iargs.len() == 1 {
                            let guard_ty = mangle_generic_name("MutexGuard", &iargs);
                            let fname = format!("{rb}::lock");
                            if self.instantiated_fns.insert(fname.clone()) {
                                let src = format!(
                                    "impl {rb} {{ fn lock(&self) -> {guard_ty} {{ let mptr = unsafe {{ blitz_load_usize(self.ptr + 8usize) }}; let m = {inner_ty}::from_raw(mptr); m.lock() }} }}"
                                );
                                for f in frontend::parse_program(&src)?.functions {
                                    self.fn_returns.insert(f.name.clone(), Some(guard_ty.clone()));
                                    self.fn_queue.push_back(f);
                                }
                            }
                            return Ok(Expr::MethodCall(Box::new(pr), method, vec![]));
                        }
                        if ik == "Cell" && matches!(method.as_str(), "get" | "set" | "replace") {
                            let get_call = Expr::MethodCall(Box::new(pr), "get".into(), vec![]);
                            return self.process_method_call(get_call, method, args, env);
                        }
                    }
                } else if kind == "VecIter" && rargs.len() == 1
                    && matches!(method.as_str(), "filter" | "map" | "any" | "all" | "fold" | "for_each" | "find" | "position" | "take_while" | "skip_while" | "inspect")
                {
                    let elem = rargs[0].clone();
                    let vec_ty = self.ensure_type(&format!("Vec<{elem}>"))?;
                    let mut pargs = Vec::with_capacity(args.len());
                    if method == "fold" && args.len() == 2 {
                        let mut it = args.into_iter();
                        let init_expr = self.process_expr(it.next().unwrap(), None, env)?;
                        let acc_ty = self.infer_expr_type(&init_expr, env)
                            .unwrap_or_else(|| elem.clone());
                        let mut cl = it.next().unwrap();
                        if let Expr::Closure { params, .. } = &mut cl {
                            if params.len() == 2 {
                                if params[0].1.is_none() { params[0].1 = Some(acc_ty.clone()); }
                                if params[1].1.is_none() { params[1].1 = Some(elem.clone()); }
                            }
                        }
                        let cl_expr = self.process_expr(cl, None, env)?;
                        let f_ty = self.infer_expr_type(&cl_expr, env)
                            .ok_or_else(|| "cannot infer closure type for VecIter::fold".to_string())?;
                        let f_clean = strip_ref_box(&f_ty).to_string();
                        let ret_ty = self.fn_returns.get(&format!("{f_clean}::__call"))
                            .and_then(|r| r.clone())
                            .unwrap_or(acc_ty);
                        let suffix = mangle_atom(&f_clean);
                        let mname = format!("fold__{suffix}");
                        let fname = format!("{rb}::{mname}");
                        if self.instantiated_fns.insert(fname.clone()) {
                            let src = format!(
                                "impl {rb} {{ fn {mname}(self, init: {ret_ty}, f: {f_clean}) -> {ret_ty} {{ let mut __f = f; let mut src = self.data; let mut acc = init; let mut i = self.pos; while i < src.len() {{ acc = __f(acc, src.at(i)); i = i + 1usize; }} acc }} }}"
                            );
                            for f in frontend::parse_program(&src)?.functions {
                                self.fn_returns.insert(f.name.clone(), Some(ret_ty.clone()));
                                self.fn_queue.push_back(f);
                            }
                        }
                        return Ok(Expr::MethodCall(Box::new(pr), mname, vec![init_expr, cl_expr]));
                    }
                    if args.len() == 1 {
                        let mut cl = args.into_iter().next().unwrap();
                        if let Expr::Closure { params, .. } = &mut cl {
                            if params.len() == 1 && params[0].1.is_none() {
                                params[0].1 = Some(elem.clone());
                            }
                        }
                        let cl_expr = self.process_expr(cl, None, env)?;
                        let f_ty = self.infer_expr_type(&cl_expr, env)
                            .ok_or_else(|| format!("cannot infer closure type for VecIter::{method}"))?;
                        let f_clean = strip_ref_box(&f_ty).to_string();
                        let suffix = mangle_atom(&f_clean);
                        let mname = format!("{method}__{suffix}");
                        let fname = format!("{rb}::{mname}");
                        match method.as_str() {
                            "filter" => {
                                if self.instantiated_fns.insert(fname.clone()) {
                                    let src = format!(
                                        "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> {rb} {{ let mut __f = f; let mut src = self.data; let mut out = {vec_ty}::new(); let mut i = self.pos; while i < src.len() {{ let item = src.at(i); if __f(item) {{ out.push(item); }} i = i + 1usize; }} {rb} {{ data: out, pos: 0usize }} }} }}"
                                    );
                                    for f in frontend::parse_program(&src)?.functions {
                                        self.fn_returns.insert(f.name.clone(), Some(rb.clone()));
                                        self.fn_queue.push_back(f);
                                    }
                                }
                                return Ok(Expr::MethodCall(Box::new(pr), mname, vec![cl_expr]));
                            }
                            "take_while" => {
                                if self.instantiated_fns.insert(fname.clone()) {
                                    let src = format!(
                                        "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> {rb} {{ let mut __f = f; let mut src = self.data; let mut out = {vec_ty}::new(); let mut i = self.pos; while i < src.len() {{ let item = src.at(i); if !__f(item) {{ break; }} out.push(item); i = i + 1usize; }} {rb} {{ data: out, pos: 0usize }} }} }}"
                                    );
                                    for f in frontend::parse_program(&src)?.functions {
                                        self.fn_returns.insert(f.name.clone(), Some(rb.clone()));
                                        self.fn_queue.push_back(f);
                                    }
                                }
                                return Ok(Expr::MethodCall(Box::new(pr), mname, vec![cl_expr]));
                            }
                            "skip_while" => {
                                if self.instantiated_fns.insert(fname.clone()) {
                                    let src = format!(
                                        "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> {rb} {{ let mut __f = f; let mut src = self.data; let mut i = self.pos; while i < src.len() {{ if !__f(src.at(i)) {{ break; }} i = i + 1usize; }} let mut out = {vec_ty}::with_capacity(src.len() - i); while i < src.len() {{ out.push(src.at(i)); i = i + 1usize; }} {rb} {{ data: out, pos: 0usize }} }} }}"
                                    );
                                    for f in frontend::parse_program(&src)?.functions {
                                        self.fn_returns.insert(f.name.clone(), Some(rb.clone()));
                                        self.fn_queue.push_back(f);
                                    }
                                }
                                return Ok(Expr::MethodCall(Box::new(pr), mname, vec![cl_expr]));
                            }
                            "inspect" => {
                                if self.instantiated_fns.insert(fname.clone()) {
                                    let src = format!(
                                        "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> {rb} {{ let mut __f = f; let mut src = self.data; let mut out = {vec_ty}::with_capacity(src.len() - self.pos); let mut i = self.pos; while i < src.len() {{ let item = src.at(i); __f(item); out.push(item); i = i + 1usize; }} {rb} {{ data: out, pos: 0usize }} }} }}"
                                    );
                                    for f in frontend::parse_program(&src)?.functions {
                                        self.fn_returns.insert(f.name.clone(), Some(rb.clone()));
                                        self.fn_queue.push_back(f);
                                    }
                                }
                                return Ok(Expr::MethodCall(Box::new(pr), mname, vec![cl_expr]));
                            }
                            "map" => {
                                let out_elem = self.fn_returns.get(&format!("{f_clean}::__call"))
                                    .and_then(|r| r.clone())
                                    .ok_or_else(|| "cannot infer return type of closure in VecIter::map".to_string())?;
                                let out_vec = self.ensure_type(&format!("Vec<{out_elem}>"))?;
                                let out_iter = self.ensure_type(&format!("VecIter<{out_elem}>"))?;
                                if self.instantiated_fns.insert(fname.clone()) {
                                    let src = format!(
                                        "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> {out_iter} {{ let mut __f = f; let mut src = self.data; let mut out = {out_vec}::with_capacity(src.len() - self.pos); let mut i = self.pos; while i < src.len() {{ out.push(__f(src.at(i))); i = i + 1usize; }} {out_iter} {{ data: out, pos: 0usize }} }} }}"
                                    );
                                    for f in frontend::parse_program(&src)?.functions {
                                        self.fn_returns.insert(f.name.clone(), Some(out_iter.clone()));
                                        self.fn_queue.push_back(f);
                                    }
                                }
                                return Ok(Expr::MethodCall(Box::new(pr), mname, vec![cl_expr]));
                            }
                            "any" => {
                                if self.instantiated_fns.insert(fname.clone()) {
                                    let src = format!(
                                        "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> bool {{ let mut __f = f; let mut src = self.data; let mut i = self.pos; while i < src.len() {{ if __f(src.at(i)) {{ return true; }} i = i + 1usize; }} false }} }}"
                                    );
                                    for f in frontend::parse_program(&src)?.functions {
                                        self.fn_returns.insert(f.name.clone(), Some("bool".into()));
                                        self.fn_queue.push_back(f);
                                    }
                                }
                                return Ok(Expr::MethodCall(Box::new(pr), mname, vec![cl_expr]));
                            }
                            "all" => {
                                if self.instantiated_fns.insert(fname.clone()) {
                                    let src = format!(
                                        "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> bool {{ let mut __f = f; let mut src = self.data; let mut i = self.pos; while i < src.len() {{ if !__f(src.at(i)) {{ return false; }} i = i + 1usize; }} true }} }}"
                                    );
                                    for f in frontend::parse_program(&src)?.functions {
                                        self.fn_returns.insert(f.name.clone(), Some("bool".into()));
                                        self.fn_queue.push_back(f);
                                    }
                                }
                                return Ok(Expr::MethodCall(Box::new(pr), mname, vec![cl_expr]));
                            }
                            "for_each" => {
                                if self.instantiated_fns.insert(fname.clone()) {
                                    let src = format!(
                                        "impl {rb} {{ fn {mname}(self, f: {f_clean}) {{ let mut __f = f; let mut src = self.data; let mut i = self.pos; while i < src.len() {{ __f(src.at(i)); i = i + 1usize; }} }} }}"
                                    );
                                    for f in frontend::parse_program(&src)?.functions {
                                        self.fn_returns.insert(f.name.clone(), None);
                                        self.fn_queue.push_back(f);
                                    }
                                }
                                return Ok(Expr::MethodCall(Box::new(pr), mname, vec![cl_expr]));
                            }
                            "find" => {
                                let opt_ty = self.ensure_type(&format!("Option<{elem}>"))?;
                                if self.instantiated_fns.insert(fname.clone()) {
                                    let src = format!(
                                        "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> {opt_ty} {{ let mut __f = f; let mut src = self.data; let mut i = self.pos; while i < src.len() {{ let item = src.at(i); if __f(item) {{ return {opt_ty}::Some(item); }} i = i + 1usize; }} {opt_ty}::None }} }}"
                                    );
                                    for f in frontend::parse_program(&src)?.functions {
                                        self.fn_returns.insert(f.name.clone(), Some(opt_ty.clone()));
                                        self.fn_queue.push_back(f);
                                    }
                                }
                                return Ok(Expr::MethodCall(Box::new(pr), mname, vec![cl_expr]));
                            }
                            "position" => {
                                let opt_ty = self.ensure_type("Option<usize>")?;
                                if self.instantiated_fns.insert(fname.clone()) {
                                    let src = format!(
                                        "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> {opt_ty} {{ let mut __f = f; let mut src = self.data; let mut i = self.pos; while i < src.len() {{ if __f(src.at(i)) {{ return {opt_ty}::Some(i - self.pos); }} i = i + 1usize; }} {opt_ty}::None }} }}"
                                    );
                                    for f in frontend::parse_program(&src)?.functions {
                                        self.fn_returns.insert(f.name.clone(), Some(opt_ty.clone()));
                                        self.fn_queue.push_back(f);
                                    }
                                }
                                return Ok(Expr::MethodCall(Box::new(pr), mname, vec![cl_expr]));
                            }
                            _ => {}
                        }
                        pargs.push(cl_expr);
                        return Ok(Expr::MethodCall(Box::new(pr), method, pargs));
                    }
                }
            }
            if let Some((ekind, eargs)) = self.enum_instances.get(rb).cloned() {
                if let Some(res) = self.process_enum_combinator(&pr, rb, &ekind, &eargs, &method, &args, env)? {
                    return Ok(res);
                }
            }
            if let Some(inner) = rb.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                if let Some((elem_raw, len_str)) = inner.rsplit_once(';') {
                    if (method == "iter" || method == "into_iter") && args.is_empty() {
                        if let Ok(len) = len_str.trim().parse::<usize>() {
                            let elem = self.ensure_type(elem_raw.trim())?;
                            let vec_ty = self.ensure_type(&format!("Vec<{elem}>"))?;
                            let iter_ty = self.ensure_type(&format!("VecIter<{elem}>"))?;
                            let arr_name = match &pr {
                                Expr::Name(v) => v.clone(),
                                _ => String::new(),
                            };
                            self.closure_counter += 1;
                            let aid = self.closure_counter;
                            let v_name = format!("__ai_v_{aid}");
                            let a_name = format!("__ai_arr_{aid}");
                            let mut stmts = vec![Stmt::LetMut(
                                v_name.clone(),
                                None,
                                Expr::Call(format!("{vec_ty}::with_capacity"), vec![Expr::Integer(format!("{len}usize"))]),
                            )];
                            let src_expr = if arr_name.is_empty() {
                                stmts.insert(0, Stmt::Let(a_name.clone(), None, pr.clone()));
                                a_name
                            } else {
                                arr_name
                            };
                            for idx in 0..len {
                                stmts.push(Stmt::Expr(Expr::Call(
                                    format!("{vec_ty}::push"),
                                    vec![
                                        Expr::Borrow(v_name.clone(), true),
                                        Expr::Index(src_expr.clone(), vec![Expr::Integer(format!("{idx}usize"))]),
                                    ],
                                )));
                            }
                            let ret_rec = Expr::Record(
                                iter_ty,
                                vec![
                                    ("data".into(), Expr::Name(v_name)),
                                    ("pos".into(), Expr::Integer("0usize".into())),
                                ],
                            );
                            return Ok(Expr::Block(stmts, Some(Box::new(ret_rec))));
                        }
                    }
                }
            }
        }
        if let Some(ref rty) = rty {
            let rb = strip_ref_box(rty).to_string();
            if method == "sort_by" && args.len() == 1 {
                if let Some((vkind, vargs)) = self.record_instances.get(&rb).cloned() {
                    if vkind == "Vec" && vargs.len() == 1 {
                        let elem = &vargs[0];
                        let mut cl = args.into_iter().next().unwrap();
                        if let Expr::Closure { params, .. } = &mut cl {
                            if params.len() == 2 && params[0].1.is_none() && params[1].1.is_none() {
                                params[0].1 = Some(elem.clone());
                                params[1].1 = Some(elem.clone());
                            }
                        }
                        let cl_expr = self.process_expr(cl, None, env)?;
                        let f_ty = self.infer_expr_type(&cl_expr, env)
                            .ok_or_else(|| "cannot infer comparator type for Vec::sort_by".to_string())?;
                        let f_clean = strip_ref_box(&f_ty).to_string();
                        let mname = format!("sort_by__{}", mangle_atom(&f_clean));
                        let fname = format!("{rb}::{mname}");
                        if self.instantiated_fns.insert(fname.clone()) {
                            let src = format!(
                                "impl {rb} {{ fn {mname}(&mut self, mut cmp: {f_clean}) {{ if self.len <= 1usize {{ return; }} let mut gap = self.len / 2usize; while gap > 0usize {{ let mut i = gap; while i < self.len {{ let key = self.at(i); let mut j = i; loop {{ if j < gap {{ break; }} let prev = self.at(j - gap); if cmp(prev, key) <= 0i32 {{ break; }} self.set(j, prev); j = j - gap; }} self.set(j, key); i = i + 1usize; }} gap = gap / 2usize; }} }} }}"
                            );
                            for f in frontend::parse_internal_program(&src)?.functions {
                                self.fn_returns.insert(f.name.clone(), None);
                                self.fn_queue.push_back(f);
                            }
                        }
                        return Ok(Expr::MethodCall(Box::new(pr), mname, vec![cl_expr]));
                    }
                }
            }
            let full_m = format!("{rb}::{method}");
            if let Some(tpl) = self.generic_fns.get(&full_m).cloned() {
                let mut raw_args = args;
                let tls_inner_ty = if full_m.starts_with("__BlitzTls_") && method == "with" {
                    tpl.statements.first().and_then(|st| match st {
                        Stmt::Let(_, Some(t), _) => Some(t.clone()),
                        _ => None,
                    })
                } else {
                    None
                };
                for (raw_a, (_, pty)) in raw_args.iter_mut().zip(tpl.params.iter().skip(1)) {
                    if let Expr::Closure { params, .. } = raw_a {
                        if let Some(ref inner_t) = tls_inner_ty {
                            if params.len() == 1 && params[0].1.is_none() {
                                let resolved = self.ensure_type(&format!("&{inner_t}"))?;
                                params[0].1 = Some(resolved);
                                continue;
                            }
                        }
                        let p_clean = strip_ref_box(pty);
                        for (tp_n, tp_bounds) in &tpl.type_params {
                            if tp_n == p_clean {
                                for b in tp_bounds {
                                    if let Some(inner) = b.strip_prefix("FnOnce(").or_else(|| b.strip_prefix("FnMut(")).or_else(|| b.strip_prefix("Fn(")) {
                                        if let Some((args_part, _)) = inner.split_once(')') {
                                            let arg_tys: Vec<&str> = args_part.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
                                            for (cp, aty) in params.iter_mut().zip(arg_tys.iter()) {
                                                if cp.1.is_none() { cp.1 = Some(self.ensure_type(aty)?); }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let mut pargs = Vec::with_capacity(raw_args.len());
                for a in raw_args { pargs.push(self.process_expr(a, None, env)?); }
                let tps: HashSet<String> = tpl.type_params.iter().map(|(t, _)| t.clone()).collect();
                let mut subst = HashMap::new();
                for ((_, pty), arg) in tpl.params.iter().skip(1).zip(pargs.iter()) {
                    if let Some(aty) = self.infer_expr_type(arg, env) {
                        unify_type(pty, &aty, &tps, &mut subst, &self.record_instances, &self.enum_instances);
                    }
                }
                for (tp_n, tp_bounds) in &tpl.type_params {
                    if let Some(f_concrete) = subst.get(tp_n).cloned() {
                        if tp_bounds.iter().any(|b| b.starts_with("FnOnce") || b.starts_with("FnMut") || b.starts_with("Fn")) {
                            let f_clean = strip_ref_box(&f_concrete);
                            let call_m = format!("{f_clean}::__call");
                            if let Some(Some(ret_c)) = self.fn_returns.get(&call_m) {
                                if let Some(ref res_tp) = tpl.result {
                                    if tps.contains(res_tp) && !subst.contains_key(res_tp) {
                                        subst.insert(res_tp.clone(), ret_c.clone());
                                    }
                                }
                            }
                        }
                    }
                }
                let type_args: Vec<String> = tpl.type_params.iter().filter_map(|(t, _)| subst.get(t).cloned()).collect();
                if type_args.len() == tpl.type_params.len() {
                    let mangled_full = self.instantiate_generic_fn(&full_m, &type_args)?;
                    let short_m = mangled_full.rsplit_once("::").map(|(_, s)| s.to_string()).unwrap_or(method);
                    let recv_expr = if tls_inner_ty.is_some() {
                        Expr::Record(rb.clone(), vec![("_u".into(), Expr::Integer("0i32".into()))])
                    } else {
                        pr
                    };
                    return Ok(Expr::MethodCall(Box::new(recv_expr), short_m, pargs));
                }
                return Ok(Expr::MethodCall(Box::new(pr), method, pargs));
            }
            if !self.fn_returns.contains_key(&full_m) && !self.instantiated_fns.contains(&full_m) {
                let _ = self.try_instantiate_blanket_method(&rb, &method)?;
            }
        }
        let mut pargs = Vec::with_capacity(args.len());
        for a in args { pargs.push(self.process_expr(a, None, env)?); }
        Ok(Expr::MethodCall(Box::new(pr), method, pargs))
    }

    fn try_instantiate_blanket_method(&mut self, concrete_ty: &str, method: &str) -> Result<bool, String> {
        let rb = strip_ref_box(concrete_ty);
        let full_m = format!("{rb}::{method}");
        if self.fn_returns.contains_key(&full_m) || self.instantiated_fns.contains(&full_m) {
            return Ok(true);
        }
        let blankets = self.blanket_trait_impls.clone();
        for (btp, bbounds, _btname, methods) in blankets {
            let Some(mtpl) = methods.into_iter().find(|m| {
                m.name.rsplit_once("::").map(|(_, mn)| mn == method).unwrap_or(false)
            }) else { continue; };
            let check_tp = vec![(btp.clone(), bbounds)];
            let mut b_subst = HashMap::new();
            b_subst.insert(btp.clone(), rb.to_string());
            if self.check_bounds(&full_m, &check_tp, &b_subst).is_err() {
                continue;
            }
            let mut subst = HashMap::new();
            subst.insert(btp, rb.to_string());
            subst.insert("Self".into(), rb.to_string());
            let mut inst = mtpl;
            inst.name = full_m.clone();
            inst.type_params.clear();
            for (_, pt) in &mut inst.params {
                let st = subst_type(pt, &subst);
                *pt = self.ensure_type(&st)?;
            }
            if let Some(ref mut r) = inst.result {
                let st = subst_type(r, &subst);
                *r = self.ensure_type(&st)?;
            }
            for st in &mut inst.statements { subst_stmt(st, &subst); }
            if let Some(ref mut t) = inst.tail { subst_expr(t, &subst); }
            self.fn_returns.insert(full_m.clone(), inst.result.clone());
            if self.instantiated_fns.insert(full_m) {
                self.fn_queue.push_back(inst);
            }
            return Ok(true);
        }
        Ok(false)
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn try_process_str_method(
        &mut self,
        pr: &Expr,
        rb: &str,
        method: &str,
        turbo_args: Option<&[String]>,
        args: &[Expr],
        env: &HashMap<String, String>,
    ) -> Result<Option<Expr>, String> {
        let is_str_slice = rb == "&str" || rb == "&'static str" || rb == "$str";
        let is_string = rb == "String";
        if !is_string && !is_str_slice {
            return Ok(None);
        }
        if is_str_slice && matches!(method,
            "trim"|"trim_start"|"trim_end"|"starts_with"|"ends_with"|"find"|"contains"|
            "replace"|"to_uppercase"|"to_lowercase"|"repeat"|"substr"|"slice"|"strip_prefix"|
            "strip_suffix"|"byte_at"|"to_string"|"to_owned"|"parse_i32"|"parse_i64"|
            "parse_u64"|"parse_usize"|"parse_f64"|"parse_bool"|"eq_str"|"chars"|
            "bytes"|"as_bytes"|"lines"|"split"|"split_whitespace"|"parse"
        ) {
            if !self.concrete_record_names.contains("String") { self.ensure_string()?; }
            let view = Expr::Call("String::from_view".into(), vec![pr.clone()]);
            let mname = if let Some(ta) = turbo_args { format!("{method}::<{}>", ta.join(",")) } else { method.to_string() };
            return Ok(Some(self.process_method_call(view, mname, args.to_vec(), env)?));
        }
        if !is_string {
            return Ok(None);
        }
        if method == "slice" && args.len() == 2 {
            let a0 = self.process_expr(args[0].clone(), Some("usize"), env)?;
            let a1 = self.process_expr(args[1].clone(), Some("usize"), env)?;
            return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), "substr".into(), vec![a0, a1])));
        }
        if method == "parse" && args.is_empty() {
            let target = turbo_args.and_then(|v| v.first()).map(String::as_str).unwrap_or("i32");
            let pm = match target {
                "i64"|"isize" => "parse_i64",
                "u64" => "parse_u64",
                "usize" => "parse_usize",
                "f32"|"f64" => "parse_f64",
                "bool" => "parse_bool",
                _ => "parse_i32",
            };
            return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), pm.into(), vec![])));
        }
        if method == "lines" && args.is_empty() {
            let vec_ty = self.ensure_type("Vec<String>")?;
            let iter_ty = self.ensure_type("VecIter<String>")?;
            if self.instantiated_fns.insert("String::lines".into()) {
                let src = format!(
                    "impl String {{ fn lines(&self) -> {iter_ty} {{ let n = self.lines_count(); let mut out = {vec_ty}::with_capacity(n); let mut i = 0usize; while i < n {{ out.push(self.line_nth(i)); i = i + 1usize; }} {iter_ty} {{ data: out, pos: 0usize }} }} }}"
                );
                for f in frontend::parse_program(&src)?.functions {
                    self.fn_returns.insert(f.name.clone(), Some(iter_ty.clone()));
                    self.fn_queue.push_back(f);
                }
            }
            return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), method.into(), vec![])));
        }
        if method == "split" && args.len() == 1 {
            let pat_e = self.process_expr(args[0].clone(), None, env)?;
            let pat_ty = self.infer_expr_type(&pat_e, env).unwrap_or_else(|| "u32".into());
            let vec_ty = self.ensure_type("Vec<String>")?;
            let iter_ty = self.ensure_type("VecIter<String>")?;
            if matches!(pat_ty.as_str(), "u32" | "u8" | "i32") {
                if self.instantiated_fns.insert("String::split_byte".into()) {
                    let src = format!(
                        "impl String {{ fn split_byte(&self, delim: u8) -> {iter_ty} {{ let n = self.split_count(delim); let mut out = {vec_ty}::with_capacity(n); let mut i = 0usize; while i < n {{ out.push(self.split_nth(delim, i)); i = i + 1usize; }} {iter_ty} {{ data: out, pos: 0usize }} }} }}"
                    );
                    for f in frontend::parse_program(&src)?.functions {
                        self.fn_returns.insert(f.name.clone(), Some(iter_ty.clone()));
                        self.fn_queue.push_back(f);
                    }
                }
                return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), "split_byte".into(), vec![Expr::Cast(Box::new(pat_e), "u8".into())])));
            }
            if self.instantiated_fns.insert("String::split_str".into()) {
                let src = format!(
                    "impl String {{ fn split_str(&self, delim: &str) -> {iter_ty} {{ let mut out = {vec_ty}::new(); let dlen = delim.len(); let dptr = delim.as_ptr(); if dlen == 0usize {{ out.push(self.clone()); return {iter_ty} {{ data: out, pos: 0usize }}; }} let mut start = 0usize; let mut i = 0usize; while i + dlen <= self.len {{ let mut j = 0usize; let mut ok = true; while j < dlen {{ if unsafe {{ blitz_load_u8(self.ptr + i + j) }} != unsafe {{ blitz_load_u8(dptr + j) }} {{ ok = false; break; }} j = j + 1usize; }} if ok {{ out.push(self.substr(start, i)); i = i + dlen; start = i; }} else {{ i = i + 1usize; }} }} out.push(self.substr(start, self.len)); {iter_ty} {{ data: out, pos: 0usize }} }} }}"
                );
                for f in frontend::parse_program(&src)?.functions {
                    self.fn_returns.insert(f.name.clone(), Some(iter_ty.clone()));
                    self.fn_queue.push_back(f);
                }
            }
            let darg = if pat_ty == "&String" || pat_ty == "&mut String" {
                Expr::MethodCall(Box::new(pat_e), "as_str".into(), vec![])
            } else { pat_e };
            return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), "split_str".into(), vec![darg])));
        }
        if method == "split_whitespace" && args.is_empty() {
            let vec_ty = self.ensure_type("Vec<String>")?;
            let iter_ty = self.ensure_type("VecIter<String>")?;
            if self.instantiated_fns.insert("String::split_whitespace".into()) {
                let src = format!(
                    "impl String {{ fn split_whitespace(&self) -> {iter_ty} {{ let mut out = {vec_ty}::new(); let mut i = 0usize; while i < self.len {{ while i < self.len {{ let b = unsafe {{ blitz_load_u8(self.ptr + i) }}; if b == 32u8 || b == 9u8 || b == 10u8 || b == 13u8 {{ i = i + 1usize; }} else {{ break; }} }} if i >= self.len {{ break; }} let start = i; while i < self.len {{ let b = unsafe {{ blitz_load_u8(self.ptr + i) }}; if b == 32u8 || b == 9u8 || b == 10u8 || b == 13u8 {{ break; }} i = i + 1usize; }} out.push(self.substr(start, i)); }} {iter_ty} {{ data: out, pos: 0usize }} }} }}"
                );
                for f in frontend::parse_program(&src)?.functions {
                    self.fn_returns.insert(f.name.clone(), Some(iter_ty.clone()));
                    self.fn_queue.push_back(f);
                }
            }
            return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), method.into(), vec![])));
        }
        if method == "bytes" && args.is_empty() {
            let vec_ty = self.ensure_type("Vec<u8>")?;
            let iter_ty = self.ensure_type("VecIter<u8>")?;
            if self.instantiated_fns.insert("String::bytes".into()) {
                let src = format!(
                    "impl String {{ fn bytes(&self) -> {iter_ty} {{ let mut out = {vec_ty}::with_capacity(self.len); let mut i = 0usize; while i < self.len {{ out.push(unsafe {{ blitz_load_u8(self.ptr + i) }}); i = i + 1usize; }} {iter_ty} {{ data: out, pos: 0usize }} }} }}"
                );
                for f in frontend::parse_program(&src)?.functions {
                    self.fn_returns.insert(f.name.clone(), Some(iter_ty.clone()));
                    self.fn_queue.push_back(f);
                }
            }
            return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), method.into(), vec![])));
        }
        if method == "as_bytes" && args.is_empty() {
            let slice_ty = self.ensure_type("Slice<u8>")?;
            if self.instantiated_fns.insert("String::as_bytes".into()) {
                let src = format!(
                    "impl String {{ fn as_bytes(&self) -> {slice_ty} {{ {slice_ty} {{ ptr: self.ptr, len: self.len }} }} }}"
                );
                for f in frontend::parse_program(&src)?.functions {
                    self.fn_returns.insert(f.name.clone(), Some(slice_ty.clone()));
                    self.fn_queue.push_back(f);
                }
            }
            return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), method.into(), vec![])));
        }
        if method == "chars" && args.is_empty() {
            let vec_ty = self.ensure_type("Vec<u32>")?;
            let iter_ty = self.ensure_type("VecIter<u32>")?;
            if self.instantiated_fns.insert("String::chars".into()) {
                let src = format!(
                    "impl String {{ fn chars(&self) -> {iter_ty} {{ let mut out = {vec_ty}::with_capacity(self.len); let mut i = 0usize; while i < self.len {{ let b0 = unsafe {{ blitz_load_u8(self.ptr + i) }} as u32; if b0 < 128u32 {{ out.push(b0); i = i + 1usize; }} else if b0 < 224u32 && i + 1usize < self.len {{ let b1 = unsafe {{ blitz_load_u8(self.ptr + i + 1usize) }} as u32; out.push(((b0 & 31u32) << 6u32) | (b1 & 63u32)); i = i + 2usize; }} else if b0 < 240u32 && i + 2usize < self.len {{ let b1 = unsafe {{ blitz_load_u8(self.ptr + i + 1usize) }} as u32; let b2 = unsafe {{ blitz_load_u8(self.ptr + i + 2usize) }} as u32; out.push(((b0 & 15u32) << 12u32) | ((b1 & 63u32) << 6u32) | (b2 & 63u32)); i = i + 3usize; }} else if i + 3usize < self.len {{ let b1 = unsafe {{ blitz_load_u8(self.ptr + i + 1usize) }} as u32; let b2 = unsafe {{ blitz_load_u8(self.ptr + i + 2usize) }} as u32; let b3 = unsafe {{ blitz_load_u8(self.ptr + i + 3usize) }} as u32; out.push(((b0 & 7u32) << 18u32) | ((b1 & 63u32) << 12u32) | ((b2 & 63u32) << 6u32) | (b3 & 63u32)); i = i + 4usize; }} else {{ out.push(b0); i = i + 1usize; }} }} {iter_ty} {{ data: out, pos: 0usize }} }} }}"
                );
                for f in frontend::parse_program(&src)?.functions {
                    self.fn_returns.insert(f.name.clone(), Some(iter_ty.clone()));
                    self.fn_queue.push_back(f);
                }
            }
            return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), method.into(), vec![])));
        }
        Ok(None)
    }

    #[inline(never)]
    fn try_process_scalar_method(
        &mut self,
        pr: &Expr,
        rb: &str,
        method: &str,
        args: &[Expr],
        env: &HashMap<String, String>,
    ) -> Result<Option<Expr>, String> {
        if matches!(rb, "u32" | "u8") && args.is_empty() && matches!(method,
            "is_alphabetic"|"is_numeric"|"is_alphanumeric"|"is_whitespace"|"is_ascii"|
            "is_ascii_digit"|"is_ascii_alphabetic"|"is_ascii_alphanumeric"|"is_ascii_whitespace"|
            "is_ascii_lowercase"|"is_ascii_uppercase"|"is_ascii_hexdigit"|
            "to_ascii_lowercase"|"to_ascii_uppercase"|"to_lowercase"|"to_uppercase"|"len_utf8"
        ) {
            let c_expr = Expr::Cast(Box::new(pr.clone()), "u32".into());
            self.closure_counter += 1;
            let ch = format!("$ch_{}", self.closure_counter);
            let ch_e = || Box::new(Expr::Name(ch.clone()));
            return Ok(Some(match method {
                "is_ascii" => Expr::Compare("<=".into(), Box::new(c_expr), Box::new(Expr::Integer("127u32".into()))),
                "is_ascii_digit" | "is_numeric" => Expr::Block(vec![Stmt::Let(ch.clone(), Some("u32".into()), c_expr)], Some(Box::new(Expr::Logical("&&".into(), Box::new(Expr::Compare(">=".into(), ch_e(), Box::new(Expr::Integer("48u32".into())))), Box::new(Expr::Compare("<=".into(), ch_e(), Box::new(Expr::Integer("57u32".into())))))))),
                "is_ascii_lowercase" => Expr::Block(vec![Stmt::Let(ch.clone(), Some("u32".into()), c_expr)], Some(Box::new(Expr::Logical("&&".into(), Box::new(Expr::Compare(">=".into(), ch_e(), Box::new(Expr::Integer("97u32".into())))), Box::new(Expr::Compare("<=".into(), ch_e(), Box::new(Expr::Integer("122u32".into())))))))),
                "is_ascii_uppercase" => Expr::Block(vec![Stmt::Let(ch.clone(), Some("u32".into()), c_expr)], Some(Box::new(Expr::Logical("&&".into(), Box::new(Expr::Compare(">=".into(), ch_e(), Box::new(Expr::Integer("65u32".into())))), Box::new(Expr::Compare("<=".into(), ch_e(), Box::new(Expr::Integer("90u32".into())))))))),
                "is_ascii_alphabetic" | "is_alphabetic" => Expr::Block(vec![Stmt::Let(ch.clone(), Some("u32".into()), c_expr)], Some(Box::new(Expr::Logical("||".into(), Box::new(Expr::Logical("&&".into(), Box::new(Expr::Compare(">=".into(), ch_e(), Box::new(Expr::Integer("65u32".into())))), Box::new(Expr::Compare("<=".into(), ch_e(), Box::new(Expr::Integer("90u32".into())))))), Box::new(Expr::Logical("&&".into(), Box::new(Expr::Compare(">=".into(), ch_e(), Box::new(Expr::Integer("97u32".into())))), Box::new(Expr::Compare("<=".into(), ch_e(), Box::new(Expr::Integer("122u32".into())))))))))),
                "is_ascii_alphanumeric" | "is_alphanumeric" => Expr::Block(vec![Stmt::Let(ch.clone(), Some("u32".into()), c_expr)], Some(Box::new(Expr::Logical("||".into(), Box::new(Expr::Logical("&&".into(), Box::new(Expr::Compare(">=".into(), ch_e(), Box::new(Expr::Integer("48u32".into())))), Box::new(Expr::Compare("<=".into(), ch_e(), Box::new(Expr::Integer("57u32".into())))))), Box::new(Expr::Logical("||".into(), Box::new(Expr::Logical("&&".into(), Box::new(Expr::Compare(">=".into(), ch_e(), Box::new(Expr::Integer("65u32".into())))), Box::new(Expr::Compare("<=".into(), ch_e(), Box::new(Expr::Integer("90u32".into())))))), Box::new(Expr::Logical("&&".into(), Box::new(Expr::Compare(">=".into(), ch_e(), Box::new(Expr::Integer("97u32".into())))), Box::new(Expr::Compare("<=".into(), ch_e(), Box::new(Expr::Integer("122u32".into())))))))))))),
                "is_ascii_whitespace" | "is_whitespace" => Expr::Block(vec![Stmt::Let(ch.clone(), Some("u32".into()), c_expr)], Some(Box::new(Expr::Logical("||".into(), Box::new(Expr::Compare("==".into(), ch_e(), Box::new(Expr::Integer("32u32".into())))), Box::new(Expr::Logical("||".into(), Box::new(Expr::Compare("==".into(), ch_e(), Box::new(Expr::Integer("9u32".into())))), Box::new(Expr::Logical("||".into(), Box::new(Expr::Compare("==".into(), ch_e(), Box::new(Expr::Integer("10u32".into())))), Box::new(Expr::Compare("==".into(), ch_e(), Box::new(Expr::Integer("13u32".into())))))))))))),
                "is_ascii_hexdigit" => Expr::Block(vec![Stmt::Let(ch.clone(), Some("u32".into()), c_expr)], Some(Box::new(Expr::Logical("||".into(), Box::new(Expr::Logical("&&".into(), Box::new(Expr::Compare(">=".into(), ch_e(), Box::new(Expr::Integer("48u32".into())))), Box::new(Expr::Compare("<=".into(), ch_e(), Box::new(Expr::Integer("57u32".into())))))), Box::new(Expr::Logical("||".into(), Box::new(Expr::Logical("&&".into(), Box::new(Expr::Compare(">=".into(), ch_e(), Box::new(Expr::Integer("65u32".into())))), Box::new(Expr::Compare("<=".into(), ch_e(), Box::new(Expr::Integer("70u32".into())))))), Box::new(Expr::Logical("&&".into(), Box::new(Expr::Compare(">=".into(), ch_e(), Box::new(Expr::Integer("97u32".into())))), Box::new(Expr::Compare("<=".into(), ch_e(), Box::new(Expr::Integer("102u32".into())))))))))))),
                "to_ascii_lowercase" | "to_lowercase" => Expr::Block(vec![Stmt::Let(ch.clone(), Some("u32".into()), c_expr)], Some(Box::new(Expr::If(Box::new(Expr::Logical("&&".into(), Box::new(Expr::Compare(">=".into(), ch_e(), Box::new(Expr::Integer("65u32".into())))), Box::new(Expr::Compare("<=".into(), ch_e(), Box::new(Expr::Integer("90u32".into())))))), Box::new(Expr::Binary('+', ch_e(), Box::new(Expr::Integer("32u32".into())))), ch_e())))),
                "to_ascii_uppercase" | "to_uppercase" => Expr::Block(vec![Stmt::Let(ch.clone(), Some("u32".into()), c_expr)], Some(Box::new(Expr::If(Box::new(Expr::Logical("&&".into(), Box::new(Expr::Compare(">=".into(), ch_e(), Box::new(Expr::Integer("97u32".into())))), Box::new(Expr::Compare("<=".into(), ch_e(), Box::new(Expr::Integer("122u32".into())))))), Box::new(Expr::Binary('-', ch_e(), Box::new(Expr::Integer("32u32".into())))), ch_e())))),
                "len_utf8" => Expr::Block(vec![Stmt::Let(ch.clone(), Some("u32".into()), c_expr)], Some(Box::new(Expr::If(Box::new(Expr::Compare("<".into(), ch_e(), Box::new(Expr::Integer("128u32".into())))), Box::new(Expr::Integer("1usize".into())), Box::new(Expr::If(Box::new(Expr::Compare("<".into(), ch_e(), Box::new(Expr::Integer("2048u32".into())))), Box::new(Expr::Integer("2usize".into())), Box::new(Expr::If(Box::new(Expr::Compare("<".into(), ch_e(), Box::new(Expr::Integer("65536u32".into())))), Box::new(Expr::Integer("3usize".into())), Box::new(Expr::Integer("4usize".into())))))))))),
                _ => unreachable!(),
            }));
        }
        if matches!(rb, "u32" | "u8") && args.len() == 1 && method == "to_digit" {
            let radix_e = self.process_expr(args[0].clone(), Some("u32"), env)?;
            let opt_ty = self.ensure_type("Option<u32>")?;
            let fname = "__blitz_char_to_digit".to_string();
            if self.instantiated_fns.insert(fname.clone()) {
                let src = format!(
                    "fn __blitz_char_to_digit(c: u32, radix: u32) -> {opt_ty} {{ let d = if c >= 48u32 && c <= 57u32 {{ c - 48u32 }} else if c >= 97u32 && c <= 122u32 {{ c - 97u32 + 10u32 }} else if c >= 65u32 && c <= 90u32 {{ c - 65u32 + 10u32 }} else {{ return {opt_ty}::None; }}; if d < radix {{ {opt_ty}::Some(d) }} else {{ {opt_ty}::None }} }}"
                );
                for f in frontend::parse_program(&src)?.functions {
                    self.fn_returns.insert(f.name.clone(), Some(opt_ty.clone()));
                    self.fn_queue.push_back(f);
                }
            }
            return Ok(Some(Expr::Call(fname, vec![Expr::Cast(Box::new(pr.clone()), "u32".into()), radix_e])));
        }
        if !matches!(rb, "i8"|"i16"|"i32"|"i64"|"isize"|"u8"|"u16"|"u32"|"u64"|"usize"|"f32"|"f64") {
            return Ok(None);
        }
        let is_signed = matches!(rb, "i8"|"i16"|"i32"|"i64"|"isize"|"f32"|"f64");
        let is_float = matches!(rb, "f32"|"f64");
        let rb_s = rb.to_string();
        self.closure_counter += 1;
        let nid = self.closure_counter;
        if method == "abs" && is_signed && args.is_empty() {
            let nv = format!("$nv_{nid}");
            let zero = if is_float { format!("0.0{rb}") } else { format!("0{rb}") };
            return Ok(Some(Expr::Block(vec![Stmt::Let(nv.clone(), Some(rb_s), pr.clone())], Some(Box::new(Expr::If(Box::new(Expr::Compare("<".into(), Box::new(Expr::Name(nv.clone())), Box::new(Expr::Integer(zero)))), Box::new(Expr::Neg(Box::new(Expr::Name(nv.clone())))), Box::new(Expr::Name(nv))))))));
        }
        if (method == "min" || method == "max") && args.len() == 1 {
            let na = format!("$na_{nid}");
            let nb = format!("$nb_{nid}");
            let b = self.process_expr(args[0].clone(), Some(rb), env)?;
            let op = if method == "min" { "<=" } else { ">=" };
            return Ok(Some(Expr::Block(vec![Stmt::Let(na.clone(), Some(rb_s.clone()), pr.clone()), Stmt::Let(nb.clone(), Some(rb_s), b)], Some(Box::new(Expr::If(Box::new(Expr::Compare(op.into(), Box::new(Expr::Name(na.clone())), Box::new(Expr::Name(nb.clone())))), Box::new(Expr::Name(na)), Box::new(Expr::Name(nb))))))));
        }
        if method == "clamp" && args.len() == 2 {
            let nx = format!("$nx_{nid}");
            let nlo = format!("$nlo_{nid}");
            let nhi = format!("$nhi_{nid}");
            let lo = self.process_expr(args[0].clone(), Some(rb), env)?;
            let hi = self.process_expr(args[1].clone(), Some(rb), env)?;
            return Ok(Some(Expr::Block(vec![Stmt::Let(nx.clone(), Some(rb_s.clone()), pr.clone()), Stmt::Let(nlo.clone(), Some(rb_s.clone()), lo), Stmt::Let(nhi.clone(), Some(rb_s), hi)], Some(Box::new(Expr::If(Box::new(Expr::Compare("<".into(), Box::new(Expr::Name(nx.clone())), Box::new(Expr::Name(nlo.clone())))), Box::new(Expr::Name(nlo)), Box::new(Expr::If(Box::new(Expr::Compare(">".into(), Box::new(Expr::Name(nx.clone())), Box::new(Expr::Name(nhi.clone())))), Box::new(Expr::Name(nhi)), Box::new(Expr::Name(nx))))))))));
        }
        if method == "is_nan" && is_float && args.is_empty() {
            let nx = format!("$nnan_{nid}");
            return Ok(Some(Expr::Block(vec![Stmt::Let(nx.clone(), Some(rb_s), pr.clone())], Some(Box::new(Expr::Compare("!=".into(), Box::new(Expr::Name(nx.clone())), Box::new(Expr::Name(nx))))))));
        }
        if method == "is_finite" && is_float && args.is_empty() {
            let nx = format!("$nfin_{nid}");
            return Ok(Some(Expr::Block(vec![Stmt::Let(nx.clone(), Some(rb_s), pr.clone())], Some(Box::new(Expr::Compare("==".into(), Box::new(Expr::Binary('-', Box::new(Expr::Name(nx.clone())), Box::new(Expr::Name(nx)))), Box::new(Expr::Integer("0.0f64".into()))))))));
        }
        if method == "sqrt" && is_float && args.is_empty() {
            let fname = "__blitz_sqrt_f64".to_string();
            if self.instantiated_fns.insert(fname.clone()) {
                let src = "fn __blitz_sqrt_f64(x: f64) -> f64 { if x != x { return x; } if x <= 0.0f64 { return 0.0f64; } let mut g = if x > 1.0f64 { x } else { 1.0f64 }; let mut i = 0i32; while i < 16i32 { g = 0.5f64 * (g + x / g); i = i + 1i32; } g }";
                for f in frontend::parse_program(src)?.functions {
                    self.fn_returns.insert(f.name.clone(), Some("f64".into()));
                    self.fn_queue.push_back(f);
                }
            }
            let call = Expr::Call(fname, vec![Expr::Cast(Box::new(pr.clone()), "f64".into())]);
            return Ok(Some(if rb == "f32" { Expr::Cast(Box::new(call), "f32".into()) } else { call }));
        }
        if is_float && args.is_empty() && matches!(method, "trunc" | "floor" | "ceil" | "round") {
            let nx = format!("$nf_{nid}");
            let nt = format!("$nt_{nid}");
            let f64_val = Expr::Cast(Box::new(pr.clone()), "f64".into());
            let res = match method {
                "trunc" => Expr::Cast(Box::new(Expr::Cast(Box::new(f64_val), "i64".into())), rb_s),
                "floor" => Expr::Block(
                    vec![Stmt::Let(nx.clone(), Some("f64".into()), f64_val), Stmt::Let(nt.clone(), Some("f64".into()), Expr::Cast(Box::new(Expr::Cast(Box::new(Expr::Name(nx.clone())), "i64".into())), "f64".into()))],
                    Some(Box::new(Expr::Cast(Box::new(Expr::If(Box::new(Expr::Compare("<".into(), Box::new(Expr::Name(nx)), Box::new(Expr::Name(nt.clone())))), Box::new(Expr::Binary('-', Box::new(Expr::Name(nt.clone())), Box::new(Expr::Integer("1.0f64".into())))), Box::new(Expr::Name(nt)))), rb_s))),
                ),
                "ceil" => Expr::Block(
                    vec![Stmt::Let(nx.clone(), Some("f64".into()), f64_val), Stmt::Let(nt.clone(), Some("f64".into()), Expr::Cast(Box::new(Expr::Cast(Box::new(Expr::Name(nx.clone())), "i64".into())), "f64".into()))],
                    Some(Box::new(Expr::Cast(Box::new(Expr::If(Box::new(Expr::Compare(">".into(), Box::new(Expr::Name(nx)), Box::new(Expr::Name(nt.clone())))), Box::new(Expr::Binary('+', Box::new(Expr::Name(nt.clone())), Box::new(Expr::Integer("1.0f64".into())))), Box::new(Expr::Name(nt)))), rb_s))),
                ),
                _ => Expr::Block(
                    vec![Stmt::Let(nx.clone(), Some("f64".into()), f64_val)],
                    Some(Box::new(Expr::Cast(Box::new(Expr::Cast(Box::new(Expr::If(Box::new(Expr::Compare(">=".into(), Box::new(Expr::Name(nx.clone())), Box::new(Expr::Integer("0.0f64".into())))), Box::new(Expr::Binary('+', Box::new(Expr::Name(nx.clone())), Box::new(Expr::Integer("0.5f64".into())))), Box::new(Expr::Binary('-', Box::new(Expr::Name(nx)), Box::new(Expr::Integer("0.5f64".into())))))), "i64".into())), rb_s))),
                ),
            };
            return Ok(Some(res));
        }
        if !is_float && method == "abs_diff" && args.len() == 1 {
            let na = format!("$ada_{nid}");
            let nb = format!("$adb_{nid}");
            let b = self.process_expr(args[0].clone(), Some(rb), env)?;
            return Ok(Some(Expr::Block(vec![Stmt::Let(na.clone(), Some(rb_s.clone()), pr.clone()), Stmt::Let(nb.clone(), Some(rb_s), b)], Some(Box::new(Expr::If(Box::new(Expr::Compare(">=".into(), Box::new(Expr::Name(na.clone())), Box::new(Expr::Name(nb.clone())))), Box::new(Expr::Binary('-', Box::new(Expr::Name(na.clone())), Box::new(Expr::Name(nb.clone())))), Box::new(Expr::Binary('-', Box::new(Expr::Name(nb)), Box::new(Expr::Name(na))))))))));
        }
        if !is_float && !is_signed && method == "saturating_sub" && args.len() == 1 {
            let na = format!("$ssa_{nid}");
            let nb = format!("$ssb_{nid}");
            let b = self.process_expr(args[0].clone(), Some(rb), env)?;
            return Ok(Some(Expr::Block(vec![Stmt::Let(na.clone(), Some(rb_s.clone()), pr.clone()), Stmt::Let(nb.clone(), Some(rb_s), b)], Some(Box::new(Expr::If(Box::new(Expr::Compare(">".into(), Box::new(Expr::Name(na.clone())), Box::new(Expr::Name(nb.clone())))), Box::new(Expr::Binary('-', Box::new(Expr::Name(na)), Box::new(Expr::Name(nb)))), Box::new(Expr::Integer(format!("0{rb}")))))))));
        }
        if !is_float && (method == "wrapping_add" || method == "wrapping_sub" || method == "wrapping_mul") && args.len() == 1 {
            let b = self.process_expr(args[0].clone(), Some(rb), env)?;
            let op = match method { "wrapping_add" => '+', "wrapping_sub" => '-', _ => '*' };
            return Ok(Some(Expr::Binary(op, Box::new(pr.clone()), Box::new(b))));
        }
        if !is_float && !is_signed && method == "saturating_add" && args.len() == 1 {
            let b = self.process_expr(args[0].clone(), Some(rb), env)?;
            return Ok(Some(Expr::Binary('+', Box::new(pr.clone()), Box::new(b))));
        }
        if !is_float && !is_signed && method == "is_power_of_two" && args.is_empty() {
            let nx = format!("$pot_{nid}");
            let zero = format!("0{rb}");
            let one = format!("1{rb}");
            return Ok(Some(Expr::Block(vec![Stmt::Let(nx.clone(), Some(rb_s), pr.clone())], Some(Box::new(Expr::Logical("&&".into(), Box::new(Expr::Compare("!=".into(), Box::new(Expr::Name(nx.clone())), Box::new(Expr::Integer(zero.clone())))), Box::new(Expr::Compare("==".into(), Box::new(Expr::Binary('&', Box::new(Expr::Name(nx.clone())), Box::new(Expr::Binary('-', Box::new(Expr::Name(nx)), Box::new(Expr::Integer(one)))))), Box::new(Expr::Integer(zero))))))))));
        }
        if !is_float && method == "pow" && args.len() == 1 {
            let exp_e = self.process_expr(args[0].clone(), Some("u32"), env)?;
            let fname = format!("__blitz_pow_{rb}");
            if self.instantiated_fns.insert(fname.clone()) {
                let src = format!(
                    "fn {fname}(base: {rb}, exp: u32) -> {rb} {{ let mut acc: {rb} = 1{rb}; let mut b: {rb} = base; let mut e: u32 = exp; while e > 0u32 {{ if (e & 1u32) != 0u32 {{ acc = acc * b; }} e = e >> 1u32; if e > 0u32 {{ b = b * b; }} }} acc }}"
                );
                for f in frontend::parse_program(&src)?.functions {
                    self.fn_returns.insert(f.name.clone(), Some(rb_s.clone()));
                    self.fn_queue.push_back(f);
                }
            }
            return Ok(Some(Expr::Call(fname, vec![pr.clone(), exp_e])));
        }
        if method == "to_string" && args.is_empty() {
            if !self.concrete_record_names.contains("String") { self.ensure_string()?; }
            return Ok(Some(Expr::Format("{}".into(), vec![pr.clone()])));
        }
        Ok(None)
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn process_enum_combinator(
        &mut self,
        pr: &Expr,
        rb: &str,
        ekind: &str,
        eargs: &[String],
        method: &str,
        args: &[Expr],
        env: &HashMap<String, String>,
    ) -> Result<Option<Expr>, String> {
        if ekind == "Option" && eargs.len() == 1 {
            let elem = &eargs[0];
            if args.is_empty() && (method == "as_ref" || method == "as_mut") {
                return Ok(Some(pr.clone()));
            }
            if args.len() == 2 && (method == "map_or" || method == "map_or_else") {
                let mut it = args.iter().cloned();
                let first_arg = it.next().unwrap();
                let mut cl = it.next().unwrap();
                if let Expr::Closure { params, .. } = &mut cl {
                    if params.len() == 1 && params[0].1.is_none() {
                        params[0].1 = Some(elem.clone());
                    }
                }
                let cl_expr = self.process_expr(cl, None, env)?;
                let f_ty = self.infer_expr_type(&cl_expr, env)
                    .ok_or_else(|| format!("cannot infer closure type for Option::{method}"))?;
                let f_clean = strip_ref_box(&f_ty).to_string();
                let f_ret = self.fn_returns.get(&format!("{f_clean}::__call"))
                    .and_then(|r| r.clone())
                    .ok_or_else(|| format!("cannot infer closure return type for Option::{method}"))?;
                let def_expr = {
                    let mut d = first_arg;
                    if method == "map_or_else" {
                        if let Expr::Closure { ref mut ret, .. } = d {
                            if ret.is_none() { *ret = Some(f_ret.clone()); }
                        }
                    }
                    self.process_expr(d, if method == "map_or" { Some(&f_ret) } else { None }, env)?
                };
                if method == "map_or" {
                    let mname = format!("map_or__{}", mangle_atom(&f_clean));
                    let fname = format!("{rb}::{mname}");
                    if self.instantiated_fns.insert(fname) {
                        let src = format!(
                            "impl {rb} {{ fn {mname}(self, def: {f_ret}, f: {f_clean}) -> {f_ret} {{ let mut __f = f; match self {{ {rb}::Some(v) => __f(v), {rb}::None => def }} }} }}"
                        );
                        for f in frontend::parse_program(&src)?.functions {
                            self.fn_returns.insert(f.name.clone(), Some(f_ret.clone()));
                            self.fn_queue.push_back(f);
                        }
                    }
                    return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), mname, vec![def_expr, cl_expr])));
                } else {
                    let d_ty = self.infer_expr_type(&def_expr, env)
                        .ok_or_else(|| "cannot infer default closure type for Option::map_or_else".to_string())?;
                    let d_clean = strip_ref_box(&d_ty).to_string();
                    let mname = format!("map_or_else__{}__{}", mangle_atom(&d_clean), mangle_atom(&f_clean));
                    let fname = format!("{rb}::{mname}");
                    if self.instantiated_fns.insert(fname) {
                        let src = format!(
                            "impl {rb} {{ fn {mname}(self, d: {d_clean}, f: {f_clean}) -> {f_ret} {{ let mut __d = d; let mut __f = f; match self {{ {rb}::Some(v) => __f(v), {rb}::None => __d() }} }} }}"
                        );
                        for f in frontend::parse_program(&src)?.functions {
                            self.fn_returns.insert(f.name.clone(), Some(f_ret.clone()));
                            self.fn_queue.push_back(f);
                        }
                    }
                    return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), mname, vec![def_expr, cl_expr])));
                }
            }
            if args.len() != 1 { return Ok(None); }
            if method == "is_some_and" {
                let mut cl = args[0].clone();
                if let Expr::Closure { params, .. } = &mut cl {
                    if params.len() == 1 && params[0].1.is_none() {
                        params[0].1 = Some(elem.clone());
                    }
                }
                let cl_expr = self.process_expr(cl, None, env)?;
                let f_ty = self.infer_expr_type(&cl_expr, env)
                    .ok_or_else(|| "cannot infer closure type for Option::is_some_and".to_string())?;
                let f_clean = strip_ref_box(&f_ty).to_string();
                let mname = format!("is_some_and__{}", mangle_atom(&f_clean));
                let fname = format!("{rb}::{mname}");
                if self.instantiated_fns.insert(fname) {
                    let src = format!(
                        "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> bool {{ let mut __f = f; match self {{ {rb}::Some(v) => __f(v), {rb}::None => false }} }} }}"
                    );
                    for f in frontend::parse_program(&src)?.functions {
                        self.fn_returns.insert(f.name.clone(), Some("bool".into()));
                        self.fn_queue.push_back(f);
                    }
                }
                return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), mname, vec![cl_expr])));
            }
            if method == "ok_or" {
                let err_expr = self.process_expr(args[0].clone(), None, env)?;
                let err_ty = self.infer_expr_type(&err_expr, env)
                    .ok_or_else(|| "cannot infer error type for Option::ok_or".to_string())?;
                let res_ty = self.ensure_type(&format!("Result<{elem},{err_ty}>"))?;
                let mname = format!("ok_or__{}", mangle_atom(&err_ty));
                let fname = format!("{rb}::{mname}");
                if self.instantiated_fns.insert(fname) {
                    let src = format!(
                        "impl {rb} {{ fn {mname}(self, err: {err_ty}) -> {res_ty} {{ match self {{ {rb}::Some(v) => {res_ty}::Ok(v), {rb}::None => {res_ty}::Err(err) }} }} }}"
                    );
                    for f in frontend::parse_program(&src)?.functions {
                        self.fn_returns.insert(f.name.clone(), Some(res_ty.clone()));
                        self.fn_queue.push_back(f);
                    }
                }
                return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), mname, vec![err_expr])));
            }
            if matches!(method, "map" | "and_then" | "unwrap_or_else") {
                let mut cl = args[0].clone();
                if let Expr::Closure { params, .. } = &mut cl {
                    if method != "unwrap_or_else" && params.len() == 1 && params[0].1.is_none() {
                        params[0].1 = Some(elem.clone());
                    }
                }
                let cl_expr = self.process_expr(cl, None, env)?;
                let f_ty = self.infer_expr_type(&cl_expr, env)
                    .ok_or_else(|| format!("cannot infer closure type for Option::{method}"))?;
                let f_clean = strip_ref_box(&f_ty).to_string();
                let f_ret = self.fn_returns.get(&format!("{f_clean}::__call"))
                    .and_then(|r| r.clone())
                    .ok_or_else(|| format!("cannot infer closure return type for Option::{method}"))?;
                let mname = format!("{method}__{}", mangle_atom(&f_clean));
                let fname = format!("{rb}::{mname}");
                if method == "map" {
                    let out_opt = self.ensure_type(&format!("Option<{f_ret}>"))?;
                    if self.instantiated_fns.insert(fname) {
                        let src = format!(
                            "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> {out_opt} {{ let mut __f = f; match self {{ {rb}::Some(v) => {out_opt}::Some(__f(v)), {rb}::None => {out_opt}::None }} }} }}"
                        );
                        for f in frontend::parse_program(&src)?.functions {
                            self.fn_returns.insert(f.name.clone(), Some(out_opt.clone()));
                            self.fn_queue.push_back(f);
                        }
                    }
                } else if method == "and_then" {
                    let out_opt = self.ensure_type(&f_ret)?;
                    if self.instantiated_fns.insert(fname) {
                        let src = format!(
                            "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> {out_opt} {{ let mut __f = f; match self {{ {rb}::Some(v) => __f(v), {rb}::None => {out_opt}::None }} }} }}"
                        );
                        for f in frontend::parse_program(&src)?.functions {
                            self.fn_returns.insert(f.name.clone(), Some(out_opt.clone()));
                            self.fn_queue.push_back(f);
                        }
                    }
                } else {
                    if self.instantiated_fns.insert(fname) {
                        let src = format!(
                            "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> {elem} {{ let mut __f = f; match self {{ {rb}::Some(v) => v, {rb}::None => __f() }} }} }}"
                        );
                        for f in frontend::parse_program(&src)?.functions {
                            self.fn_returns.insert(f.name.clone(), Some(elem.clone()));
                            self.fn_queue.push_back(f);
                        }
                    }
                }
                return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), mname, vec![cl_expr])));
            }
        } else if ekind == "Result" && eargs.len() == 2 && args.len() == 1 && matches!(method, "map" | "map_err" | "and_then") {
            let ok_ty = &eargs[0];
            let err_ty = &eargs[1];
            let mut cl = args[0].clone();
            if let Expr::Closure { params, .. } = &mut cl {
                if params.len() == 1 && params[0].1.is_none() {
                    params[0].1 = Some(if method == "map_err" { err_ty.clone() } else { ok_ty.clone() });
                }
            }
            let cl_expr = self.process_expr(cl, None, env)?;
            let f_ty = self.infer_expr_type(&cl_expr, env)
                .ok_or_else(|| format!("cannot infer closure type for Result::{method}"))?;
            let f_clean = strip_ref_box(&f_ty).to_string();
            let f_ret = self.fn_returns.get(&format!("{f_clean}::__call"))
                .and_then(|r| r.clone())
                .ok_or_else(|| format!("cannot infer closure return type for Result::{method}"))?;
            let mname = format!("{method}__{}", mangle_atom(&f_clean));
            let fname = format!("{rb}::{mname}");
            if method == "map" {
                let out_res = self.ensure_type(&format!("Result<{f_ret},{err_ty}>"))?;
                if self.instantiated_fns.insert(fname) {
                    let src = format!(
                        "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> {out_res} {{ let mut __f = f; match self {{ {rb}::Ok(v) => {out_res}::Ok(__f(v)), {rb}::Err(e) => {out_res}::Err(e) }} }} }}"
                    );
                    for f in frontend::parse_program(&src)?.functions {
                        self.fn_returns.insert(f.name.clone(), Some(out_res.clone()));
                        self.fn_queue.push_back(f);
                    }
                }
            } else if method == "map_err" {
                let out_res = self.ensure_type(&format!("Result<{ok_ty},{f_ret}>"))?;
                if self.instantiated_fns.insert(fname) {
                    let src = format!(
                        "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> {out_res} {{ let mut __f = f; match self {{ {rb}::Ok(v) => {out_res}::Ok(v), {rb}::Err(e) => {out_res}::Err(__f(e)) }} }} }}"
                    );
                    for f in frontend::parse_program(&src)?.functions {
                        self.fn_returns.insert(f.name.clone(), Some(out_res.clone()));
                        self.fn_queue.push_back(f);
                    }
                }
            } else {
                let out_res = self.ensure_type(&f_ret)?;
                if self.instantiated_fns.insert(fname) {
                    let src = format!(
                        "impl {rb} {{ fn {mname}(self, f: {f_clean}) -> {out_res} {{ let mut __f = f; match self {{ {rb}::Ok(v) => __f(v), {rb}::Err(e) => {out_res}::Err(e) }} }} }}"
                    );
                    for f in frontend::parse_program(&src)?.functions {
                        self.fn_returns.insert(f.name.clone(), Some(out_res.clone()));
                        self.fn_queue.push_back(f);
                    }
                }
            }
            return Ok(Some(Expr::MethodCall(Box::new(pr.clone()), mname, vec![cl_expr])));
        }
        Ok(None)
    }

    /// Walk and lower closures, generic instantiations, and closure calls in one expression.
    fn process_expr(
        &mut self,
        e: Expr,
        expected: Option<&str>,
        env: &HashMap<String, String>,
    ) -> Result<Expr, String> {
        match e {
            Expr::Closure { is_move, params, ret, statements, tail } => {
                self.process_closure(is_move, params, ret, statements, tail, env)
            }
            Expr::Name(n) => {
                if !env.contains_key(&n) && !self.const_types.contains_key(&n) {
                    if let Some((ptys, ret)) = self.fn_sigs.get(&n).cloned() {
                        let cparams: Vec<(String, Option<String>)> = ptys.iter().enumerate()
                            .map(|(i, t)| (format!("__fp{i}"), Some(t.clone())))
                            .collect();
                        let cargs: Vec<Expr> = (0..ptys.len())
                            .map(|i| Expr::Name(format!("__fp{i}")))
                            .collect();
                        let call = Expr::Call(n, cargs);
                        let (stmts, tail) = if ret.is_some() {
                            (vec![], Some(Box::new(call)))
                        } else {
                            (vec![Stmt::Expr(call)], None)
                        };
                        return self.process_closure(false, cparams, ret, stmts, tail, env);
                    }
                }
                Ok(Expr::Name(n))
            }
            Expr::Call(name, args) => {
                self.process_call(name, args, expected, env)
            }
            Expr::Path(head, member) => {
                if let Some(cval) = match (head.as_str(), member.as_str()) {
                    ("char", "MAX") => Some("1114111u32"),
                    ("u8", "MIN") => Some("0u8"), ("u8", "MAX") => Some("255u8"),
                    ("i8", "MIN") => Some("-128i8"), ("i8", "MAX") => Some("127i8"),
                    ("u16", "MIN") => Some("0u16"), ("u16", "MAX") => Some("65535u16"),
                    ("i16", "MIN") => Some("-32768i16"), ("i16", "MAX") => Some("32767i16"),
                    ("u32", "MIN") => Some("0u32"), ("u32", "MAX") => Some("4294967295u32"),
                    ("i32", "MIN") => Some("-2147483648i32"), ("i32", "MAX") => Some("2147483647i32"),
                    ("u64", "MIN") => Some("0u64"), ("u64", "MAX") => Some("18446744073709551615u64"),
                    ("i64", "MIN") => Some("-9223372036854775808i64"), ("i64", "MAX") => Some("9223372036854775807i64"),
                    ("usize", "MIN") => Some("0usize"), ("usize", "MAX") => Some("18446744073709551615usize"),
                    ("isize", "MIN") => Some("-9223372036854775808isize"), ("isize", "MAX") => Some("9223372036854775807isize"),
                    ("f64", "MIN") => Some("-1.7976931348623157e308f64"), ("f64", "MAX") => Some("1.7976931348623157e308f64"),
                    ("f64", "EPSILON") => Some("2.2204460492503131e-16f64"),
                    ("f32", "MIN") => Some("-3.4028235e38f32"), ("f32", "MAX") => Some("3.4028235e38f32"),
                    ("f32", "EPSILON") => Some("1.1920929e-7f32"),
                    ("std::f64::consts" | "core::f64::consts" | "f64::consts", "PI") => Some("3.14159265358979323846f64"),
                    ("std::f32::consts" | "core::f32::consts" | "f32::consts", "PI") => Some("3.14159265f32"),
                    _ => None,
                } {
                    if let Some(neg_d) = cval.strip_prefix('-') {
                        return Ok(Expr::Neg(Box::new(Expr::Integer(neg_d.to_string()))));
                    }
                    return Ok(Expr::Integer(cval.to_string()));
                }
                if head == "char" && matches!(member.as_str(), "len_utf8" | "is_whitespace" | "is_alphabetic" | "is_numeric" | "is_alphanumeric") {
                    let body = Expr::MethodCall(Box::new(Expr::Name("__ch".into())), member, vec![]);
                    return self.process_closure(false, vec![("__ch".into(), Some("u32".into()))], None, vec![], Some(Box::new(body)), env);
                }
                if let Some((base, gargs)) = split_generic_type(&head) {
                    let mangled = self.ensure_type(&format!("{base}<{}>", gargs.join(",")))?;
                    return Ok(Expr::Path(mangled, member));
                }
                // Unannotated generic enum unit variant: e.g. `Option::None`
                if let Some(etpl) = self.generic_enums.get(&head).cloned() {
                    if etpl.variants.iter().any(|v| v.name == member) {
                        if let Some(exp) = expected {
                            let exp_inner = strip_ref_box(exp);
                            if let Some((eb, _)) = self.enum_instances.get(exp_inner) {
                                if eb == &head {
                                    return Ok(Expr::Path(exp_inner.to_string(), member));
                                }
                            } else if let Some((eb, eargs)) = split_generic_type(exp_inner) {
                                if eb == head {
                                    let mangled = self.ensure_type(&format!("{head}<{}>", eargs.join(",")))?;
                                    return Ok(Expr::Path(mangled, member));
                                }
                            }
                        }
                        return Err(format!("cannot infer type arguments for '{head}::{member}'; add a type annotation or use '{head}::<T>::{member}'"));
                    }
                }
                Ok(Expr::Path(head, member))
            }
            Expr::Record(name, fields) => {
                if name == "$Unit" {
                    self.ensure_unit();
                    return Ok(Expr::Record(name, fields));
                }
                if let Some((head, vname)) = name.rsplit_once("::") {
                    let resolved_head = if let Some((base, gargs)) = split_generic_type(head) {
                        self.ensure_type(&format!("{base}<{}>", gargs.join(",")))?
                    } else { head.to_string() };
                    let mut pfields = Vec::with_capacity(fields.len());
                    for (f, v) in fields { pfields.push((f, self.process_expr(v, None, env)?)); }
                    if let Some(etpl) = self.generic_enums.get(head).cloned() {
                        if let Some(vdef) = etpl.variants.iter().find(|v| v.name == vname) {
                            let tps: HashSet<String> = etpl.type_params.iter().cloned().collect();
                            let mut subst = HashMap::new();
                            for (fname, fexpr) in &pfields {
                                if let Some((_, fty)) = vdef.fields.iter().find(|(k, _)| k == fname) {
                                    if let Some(aty) = self.infer_expr_type(fexpr, env) {
                                        unify_type(fty, &aty, &tps, &mut subst, &self.record_instances, &self.enum_instances);
                                    }
                                }
                            }
                            let mut gargs = Vec::with_capacity(etpl.type_params.len());
                            for tp in &etpl.type_params {
                                let ca = subst.get(tp).cloned().ok_or_else(|| format!("cannot infer '{tp}' for '{head}::{vname}'"))?;
                                gargs.push(ca);
                            }
                            let mangled = self.ensure_type(&format!("{head}<{}>", gargs.join(",")))?;
                            return Ok(Expr::Record(format!("{mangled}::{vname}"), pfields));
                        }
                    }
                    return Ok(Expr::Record(format!("{resolved_head}::{vname}"), pfields));
                }
                if let Some((base, gargs)) = split_generic_type(&name) {
                    let mangled = self.ensure_type(&format!("{base}<{}>", gargs.join(",")))?;
                    let fdefs = self.concrete_record_fields.get(&mangled).cloned();
                    let mut pfields = Vec::with_capacity(fields.len());
                    for (f, v) in fields {
                        let fexp = fdefs.as_ref().and_then(|fs| fs.iter().find(|(k, _)| k == &f).map(|(_, t)| t.as_str()));
                        pfields.push((f, self.process_expr(v, fexp, env)?));
                    }
                    return Ok(Expr::Record(mangled, pfields));
                }
                if let Some(rtpl) = self.generic_records.get(&name).cloned() {
                    if let Some(exp) = expected {
                        let exp_inner = strip_ref_box(exp);
                        if self.record_instances.get(exp_inner).is_some_and(|(b, _)| b == &name) {
                            let fdefs = self.concrete_record_fields.get(exp_inner).cloned();
                            let mut pfields = Vec::with_capacity(fields.len());
                            for (f, v) in fields {
                                let fexp = fdefs.as_ref().and_then(|fs| fs.iter().find(|(k, _)| k == &f).map(|(_, t)| t.as_str()));
                                pfields.push((f, self.process_expr(v, fexp, env)?));
                            }
                            return Ok(Expr::Record(exp_inner.to_string(), pfields));
                        }
                    }
                    let mut pfields = Vec::with_capacity(fields.len());
                    for (f, v) in fields { pfields.push((f, self.process_expr(v, None, env)?)); }
                    let tps: HashSet<String> = rtpl.type_params.iter().cloned().collect();
                    let mut subst = HashMap::new();
                    for (fname, fexpr) in &pfields {
                        if let Some((_, fty)) = rtpl.fields.iter().find(|(k, _)| k == fname) {
                            if let Some(aty) = self.infer_expr_type(fexpr, env) {
                                unify_type(fty, &aty, &tps, &mut subst, &self.record_instances, &self.enum_instances);
                            }
                        }
                    }
                    let mut gargs = Vec::with_capacity(rtpl.type_params.len());
                    for tp in &rtpl.type_params {
                        let ca = subst.get(tp).cloned().ok_or_else(|| format!("cannot infer '{tp}' for struct '{name}'"))?;
                        gargs.push(ca);
                    }
                    let mangled = self.ensure_type(&format!("{name}<{}>", gargs.join(",")))?;
                    return Ok(Expr::Record(mangled, pfields));
                }
                let fdefs = self.concrete_record_fields.get(&name).cloned();
                let mut pfields = Vec::with_capacity(fields.len());
                for (f, v) in fields {
                    let fexp = fdefs.as_ref().and_then(|fs| fs.iter().find(|(k, _)| k == &f).map(|(_, t)| t.as_str()));
                    pfields.push((f, self.process_expr(v, fexp, env)?));
                }
                if self.union_names.contains(&name) {
                    if let Some(fs) = fdefs {
                        for (fnm, fty) in fs {
                            if !pfields.iter().any(|(k, _)| k == &fnm) {
                                let def_src = self.default_expr_for_type(&fty)?;
                                if let Ok(mut dp) = frontend::parse_internal_program(&format!("fn __u() -> {fty} {{ {def_src} }}")) {
                                    if let Some(def_e) = dp.functions.pop().and_then(|f| f.tail) {
                                        pfields.push((fnm, def_e));
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(Expr::Record(name, pfields))
            }
            Expr::Try(inner) => {
                let pi = self.process_expr(*inner, None, env)?;
                Ok(Expr::Try(Box::new(pi)))
            }
            Expr::Format(fmt, args) => {
                if !self.concrete_record_names.contains("String") {
                    self.ensure_string()?;
                }
                let mut pargs = Vec::with_capacity(args.len());
                for a in args { pargs.push(self.process_expr(a, None, env)?); }
                Ok(Expr::Format(fmt, pargs))
            }
            Expr::MethodCall(recv, method, args) => {
                self.process_method_call(*recv, method, args, env)
            }
            Expr::Match(scrut, arms) => {
                let ps = self.process_expr(*scrut, None, env)?;
                let sty = self.infer_expr_type(&ps, env);
                let mut pararms = Vec::with_capacity(arms.len());
                let mut inferred_arm_ty: Option<String> = expected.map(str::to_string);
                for (pats, body) in arms {
                    let mut arm_env = env.clone();
                    let npats = self.resolve_match_pats(pats, sty.as_deref(), &mut arm_env)?;
                    let pb = self.process_expr(body, inferred_arm_ty.as_deref(), &arm_env)?;
                    if inferred_arm_ty.is_none() {
                        inferred_arm_ty = self.infer_expr_type(&pb, &arm_env);
                    }
                    pararms.push((npats, pb));
                }
                Ok(Expr::Match(Box::new(ps), pararms))
            }
            Expr::Block(stmts, tail) => self.process_block_expr(stmts, tail, expected, env),
            Expr::If(c, a, b) => {
                let pc = self.process_expr(*c, Some("bool"), env)?;
                let pa = self.process_expr(*a, expected, env)?;
                let pb = self.process_expr(*b, expected, env)?;
                Ok(Expr::If(Box::new(pc), Box::new(pa), Box::new(pb)))
            }
            Expr::Cast(inner, t) => {
                let pi = self.process_expr(*inner, None, env)?;
                let ct = self.ensure_type(&t)?;
                Ok(Expr::Cast(Box::new(pi), ct))
            }
            Expr::Neg(a) => Ok(Expr::Neg(Box::new(self.process_expr(*a, expected, env)?))),
            Expr::Not(a) => Ok(Expr::Not(Box::new(self.process_expr(*a, expected, env)?))),
            Expr::BorrowTemp(a, m) => Ok(Expr::BorrowTemp(Box::new(self.process_expr(*a, None, env)?), m)),
            Expr::Repeat(a, n) => {
                let elem_exp = expected.and_then(|e| e.strip_prefix('[').and_then(|s| s.strip_suffix(']')).and_then(|s| s.rsplit_once(';')).map(|(el, _)| el.trim()));
                Ok(Expr::Repeat(Box::new(self.process_expr(*a, elem_exp, env)?), n))
            }
            Expr::Binary(op, a, b) => {
                let pa = self.process_expr(*a, None, env)?;
                let pb = self.process_expr(*b, None, env)?;
                Ok(Expr::Binary(op, Box::new(pa), Box::new(pb)))
            }
            Expr::Compare(op, a, b) => {
                let pa = self.process_expr(*a, None, env)?;
                let a_ty = self.infer_expr_type(&pa, env);
                let pb = self.process_expr(*b, a_ty.as_deref(), env)?;
                if op == "==" || op == "!=" {
                    if let Some(ref at) = a_ty {
                        let ab = strip_ref_box(at).to_string();
                        if ab.starts_with("Option__") || ab.starts_with("Result__") {
                            if let Some(variants) = self.concrete_enum_map.get(&ab).cloned() {
                                if variants.iter().any(|v| !v.fields.is_empty()) {
                                    self.emit_enum_derives(&ab, &variants, &["PartialEq".into()])?;
                                }
                            }
                        }
                    }
                }
                Ok(Expr::Compare(op, Box::new(pa), Box::new(pb)))
            }
            Expr::Logical(op, a, b) => {
                let pa = self.process_expr(*a, Some("bool"), env)?;
                let pb = self.process_expr(*b, Some("bool"), env)?;
                Ok(Expr::Logical(op, Box::new(pa), Box::new(pb)))
            }
            Expr::Array(v) => {
                let elem_exp = expected.and_then(|e| e.strip_prefix('[').and_then(|s| s.strip_suffix(']')).and_then(|s| s.rsplit_once(';')).map(|(el, _)| el.trim()));
                let mut out = Vec::with_capacity(v.len());
                for x in v { out.push(self.process_expr(x, elem_exp, env)?); }
                Ok(Expr::Array(out))
            }
            Expr::Index(n, v) => {
                let mut out = Vec::with_capacity(v.len());
                for x in v { out.push(self.process_expr(x, None, env)?); }
                Ok(Expr::Index(n, out))
            }
            other => Ok(other),
        }
    }

    #[inline(never)]
    fn process_block_expr(
        &mut self,
        stmts: Vec<Stmt>,
        tail: Option<Box<Expr>>,
        expected: Option<&str>,
        env: &HashMap<String, String>,
    ) -> Result<Expr, String> {
        let mut inner = env.clone();
        let fn_ret_owned = self.current_fn_ret.clone();
        let pstmts = self.process_stmts(stmts, &mut inner, fn_ret_owned.as_deref())?;
        let ptail = match tail {
            Some(t) => Some(Box::new(self.process_expr(*t, expected, &inner)?)),
            None => None,
        };
        Ok(Expr::Block(pstmts, ptail))
    }

    fn resolve_match_pats(
        &mut self,
        pats: Vec<MatchPat>,
        scrut_ty: Option<&str>,
        arm_env: &mut HashMap<String, String>,
    ) -> Result<Vec<MatchPat>, String> {
        let mut out = Vec::with_capacity(pats.len());
        let scrut_concrete = scrut_ty.map(strip_ref_box);
        for pat in pats {
            match pat {
                MatchPat::Enum(head, variant, bindings) => {
                    let resolved_head = if let Some((base, gargs)) = split_generic_type(&head) {
                        self.ensure_type(&format!("{base}<{}>", gargs.join(",")))?
                    } else if self.generic_enums.contains_key(&head) {
                        if let Some(sc) = scrut_concrete {
                            if self.enum_instances.get(sc).is_some_and(|(b, _)| b == &head)
                                || sc.starts_with(&format!("{head}__"))
                            {
                                sc.to_string()
                            } else {
                                head
                            }
                        } else {
                            head
                        }
                    } else {
                        head
                    };
                    if let Some(variants) = self.concrete_enum_map.get(&resolved_head) {
                        if let Some(vdef) = variants.iter().find(|v| v.name == variant) {
                            for (fname, bname) in &bindings {
                                if let Some(bn) = bname {
                                    if let Some((_, fty)) = vdef.fields.iter().find(|(k, _)| k == fname) {
                                        arm_env.insert(bn.clone(), fty.clone());
                                    }
                                }
                            }
                        }
                    }
                    out.push(MatchPat::Enum(resolved_head, variant, bindings));
                }
                MatchPat::Struct(head, bindings, checks) => {
                    let resolved_head = if let Some((base, gargs)) = split_generic_type(&head) {
                        self.ensure_type(&format!("{base}<{}>", gargs.join(",")))?
                    } else if self.generic_records.contains_key(&head) {
                        if let Some(sc) = scrut_concrete {
                            if self.record_instances.get(sc).is_some_and(|(b, _)| b == &head)
                                || sc.starts_with(&format!("{head}__"))
                            {
                                sc.to_string()
                            } else {
                                head
                            }
                        } else {
                            head
                        }
                    } else {
                        head
                    };
                    if let Some(rfields) = self.concrete_record_fields.get(&resolved_head) {
                        for (fname, bname) in &bindings {
                            if let Some(bn) = bname {
                                if let Some((_, fty)) = rfields.iter().find(|(k, _)| k == fname) {
                                    arm_env.insert(bn.clone(), fty.clone());
                                }
                            }
                        }
                    }
                    let mut pchecks = Vec::with_capacity(checks.len());
                    for (fname, e) in checks {
                        pchecks.push((fname, self.process_expr(e, None, arm_env)?));
                    }
                    out.push(MatchPat::Struct(resolved_head, bindings, pchecks));
                }
                MatchPat::Bind(name) => {
                    if let Some(st) = scrut_ty {
                        arm_env.insert(name.clone(), st.to_string());
                    }
                    out.push(MatchPat::Bind(name));
                }
                MatchPat::Guard(inner, guard) => {
                    let mut inner_vec = self.resolve_match_pats(vec![*inner], scrut_ty, arm_env)?;
                    let resolved_inner = inner_vec.pop().unwrap();
                    let resolved_guard = self.process_expr(*guard, Some("bool"), arm_env)?;
                    out.push(MatchPat::Guard(Box::new(resolved_inner), Box::new(resolved_guard)));
                }
                other => out.push(other),
            }
        }
        Ok(out)
    }

    fn infer_int_var_from_stmts(
        &self,
        var: &str,
        stmts: &[Stmt],
        env: &HashMap<String, String>,
        fn_ret: Option<&str>,
    ) -> Option<String> {
        let mut scan_env = env.clone();
        for (idx, st) in stmts.iter().enumerate() {
            match st {
                Stmt::Let(ln, lty, lrhs) | Stmt::LetMut(ln, lty, lrhs) => {
                    let is_unsuf_lit = lty.is_none() && matches!(lrhs, Expr::Integer(s) if !s.ends_with("usize") && !s.ends_with("isize") && !s.ends_with("i32") && !s.ends_with("i64") && !s.ends_with("u64") && !s.ends_with("u32"));
                    let inferred = if is_unsuf_lit {
                        self.infer_int_var_from_stmts(ln, &stmts[idx + 1..], &scan_env, fn_ret)
                    } else {
                        lty.as_ref()
                            .map(|t| mangle_type(t))
                            .or_else(|| self.infer_expr_type(lrhs, &scan_env))
                    };
                    if let Some(t) = inferred {
                        scan_env.insert(ln.clone(), t);
                    }
                }
                Stmt::Assign(vn, rhs) if vn == var => {
                    let is_self_unsuf = matches!(rhs, Expr::Binary(_, a, b) if (matches!(&**a, Expr::Name(n) if n == var) || matches!(&**b, Expr::Name(n) if n == var)));
                    if !is_self_unsuf {
                        if let Some(t) = self.infer_expr_type(rhs, &scan_env) {
                            if matches!(t.as_str(), "usize" | "isize" | "i64" | "u64" | "u32" | "i32") {
                                return Some(t);
                            }
                        }
                    }
                }
                Stmt::Return(Some(Expr::Call(cn, args))) if args.len() == 1 => {
                    if matches!(&args[0], Expr::Name(vn) if vn == var) {
                        if let Some(ret_ty) = fn_ret {
                            let vname = cn.rsplit("::").next().unwrap_or(cn.as_str());
                            if let Some(variants) = self.concrete_enum_map.get(ret_ty) {
                                if let Some(vdef) = variants.iter().find(|v| v.name == vname && v.fields.len() == 1) {
                                    let fty = &vdef.fields[0].1;
                                    if matches!(fty.as_str(), "usize" | "isize" | "i64" | "u64" | "u32" | "i32") {
                                        return Some(fty.clone());
                                    }
                                }
                            }
                        }
                    }
                }
                Stmt::If(_, tb, eb) => {
                    if let Some(t) = self.infer_int_var_from_stmts(var, tb, &scan_env, fn_ret)
                        .or_else(|| self.infer_int_var_from_stmts(var, eb, &scan_env, fn_ret))
                    {
                        return Some(t);
                    }
                }
                Stmt::While(cond, wb) => {
                    if let Expr::Compare(_, lhs, rhs) = cond {
                        let is_unsuf_lit = matches!(&**rhs, Expr::Integer(s) if !s.ends_with("usize") && !s.ends_with("isize") && !s.ends_with("i32") && !s.ends_with("i64") && !s.ends_with("u64") && !s.ends_with("u32"));
                        if !is_unsuf_lit && matches!(&**lhs, Expr::Name(n) if n == var) {
                            if let Some(t) = self.infer_expr_type(rhs, &scan_env) {
                                if matches!(t.as_str(), "usize" | "isize" | "i64" | "u64" | "u32" | "i32") {
                                    return Some(t);
                                }
                            }
                        }
                    }
                    if let Some(t) = self.infer_int_var_from_stmts(var, wb, &scan_env, fn_ret) {
                        return Some(t);
                    }
                }
                Stmt::Match(scrut, arms) => {
                    let scrut_ty = self.infer_expr_type(scrut, &scan_env);
                    for (pats, body) in arms {
                        let mut arm_env = scan_env.clone();
                        if let Some(ref st_ty) = scrut_ty {
                            if let Some(variants) = self.concrete_enum_map.get(st_ty.as_str()) {
                                for pat in pats {
                                    if let MatchPat::Enum(_, variant, bindings) = pat {
                                        if let Some(vdef) = variants.iter().find(|v| v.name == *variant) {
                                            for (fname, bname) in bindings {
                                                if let Some(bn) = bname {
                                                    if let Some((_, fty)) = vdef.fields.iter().find(|(k, _)| *k == *fname) {
                                                        arm_env.insert(bn.clone(), fty.clone());
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(t) = self.infer_int_var_from_stmts(var, body, &arm_env, fn_ret) {
                            return Some(t);
                        }
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn process_stmts(
        &mut self,
        stmts: Vec<Stmt>,
        env: &mut HashMap<String, String>,
        fn_ret: Option<&str>,
    ) -> Result<Vec<Stmt>, String> {
        let mut out = Vec::with_capacity(stmts.len());
        let mut it = stmts.into_iter().peekable();
        while let Some(stmt) = it.next() {
            let is_mut = matches!(&stmt, Stmt::LetMut(..));
            match stmt {
                Stmt::Let(name, ty, expr) | Stmt::LetMut(name, ty, expr) => {
                    let mut concrete_ty = match ty {
                        Some(t) => Some(self.ensure_type(&t)?),
                        None => None,
                    };
                    if concrete_ty.is_none() && name.starts_with("$assert_l_") {
                        if let Some(Stmt::Let(rn, None, re)) = it.peek() {
                            if rn.starts_with("$assert_r_") {
                                let hint = self.infer_expr_type(re, env).or_else(|| {
                                    if let Expr::Call(fn_n, _) = re {
                                        self.generic_fns.get(fn_n).and_then(|f| f.result.clone())
                                            .or_else(|| self.fn_returns.get(fn_n).cloned().flatten())
                                    } else { None }
                                });
                                if let Some(ht) = hint {
                                    if !(ht == "&str" && self.infer_expr_type(&expr, env).as_deref() == Some("String")) {
                                        if let Ok(ct) = self.ensure_type(&ht) {
                                            concrete_ty = Some(ct);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if concrete_ty.is_none() {
                        if let Expr::Integer(ref s) = expr {
                            if !s.ends_with("usize") && !s.ends_with("isize") && !s.ends_with("i32") && !s.ends_with("i64") && !s.ends_with("u64") && !s.ends_with("u32") {
                                let remaining: Vec<Stmt> = it.clone().collect();
                                if let Some(el) = self.infer_int_var_from_stmts(&name, &remaining, env, fn_ret) {
                                    concrete_ty = Some(el);
                                }
                            }
                        }
                        if let Expr::Call(ref cn, ref cargs) = expr {
                            if cn == "$vec_rep" && cargs.len() == 2 && matches!(cargs[0], Expr::Integer(ref s) if !s.ends_with("usize") && !s.ends_with("isize") && !s.ends_with("i32") && !s.ends_with("i64") && !s.ends_with("u64") && !s.ends_with("u32")) {
                                let mut scan_env = env.clone();
                                let hint_el = it.clone().find_map(|st| {
                                    match st {
                                        Stmt::Let(ln, lty, lrhs) | Stmt::LetMut(ln, lty, lrhs) => {
                                            if let Some(t) = lty.map(|t| mangle_type(&t)).or_else(|| self.infer_expr_type(&lrhs, &scan_env)) {
                                                scan_env.insert(ln, t);
                                            }
                                            None
                                        }
                                        Stmt::IndexAssign(ref vn, _, ref rhs) if vn == &name => self.infer_expr_type(rhs, &scan_env),
                                        _ => None,
                                    }
                                });
                                if let Some(el) = hint_el {
                                    if let Ok(vt) = self.ensure_type(&format!("Vec<{el}>")) {
                                        concrete_ty = Some(vt);
                                    }
                                }
                            }
                            if matches!(cn.as_str(), "Vec::new" | "Vec::with_capacity" | "std::vec::Vec::new" | "std::vec::Vec::with_capacity") {
                                fn find_vec_push_ty(ctx: &MonoCtx, var: &str, stmts: &[Stmt], env: &HashMap<String, String>) -> Option<String> {
                                    let mut senv = env.clone();
                                    for st in stmts {
                                        match st {
                                            Stmt::Let(ln, lty, lrhs) | Stmt::LetMut(ln, lty, lrhs) => {
                                                if let Some(t) = lty.as_ref().map(|t| mangle_type(t)).or_else(|| ctx.infer_expr_type(lrhs, &senv)) {
                                                    senv.insert(ln.clone(), t);
                                                }
                                            }
                                            Stmt::Expr(Expr::MethodCall(recv, m, margs)) if m == "push" && margs.len() == 1 => {
                                                if matches!(&**recv, Expr::Name(vn) if vn == var) {
                                                    if let Some(t) = ctx.infer_expr_type(&margs[0], &senv) {
                                                        return Some(t);
                                                    }
                                                }
                                            }
                                            Stmt::If(_, tb, eb) => {
                                                if let Some(t) = find_vec_push_ty(ctx, var, tb, &senv).or_else(|| find_vec_push_ty(ctx, var, eb, &senv)) {
                                                    return Some(t);
                                                }
                                            }
                                            Stmt::While(_, wb) => {
                                                if let Some(t) = find_vec_push_ty(ctx, var, wb, &senv) {
                                                    return Some(t);
                                                }
                                            }
                                            _ => {}
                                        }
                                    }
                                    None
                                }
                                let mut found_ret = false;
                                if let Some(ret_ty) = fn_ret {
                                    if let Some(vt) = ret_ty.strip_prefix("Result__Vec__").and_then(|r| r.split("__").next())
                                        .or_else(|| ret_ty.strip_prefix("Option__Vec__"))
                                        .or_else(|| ret_ty.strip_prefix("Vec__"))
                                    {
                                        if let Ok(full_vt) = self.ensure_type(&format!("Vec<{vt}>")) {
                                            concrete_ty = Some(full_vt);
                                            found_ret = true;
                                        }
                                    }
                                }
                                if !found_ret {
                                    let remaining: Vec<Stmt> = it.clone().collect();
                                    if let Some(el) = find_vec_push_ty(self, &name, &remaining, env) {
                                        if let Ok(full_vt) = self.ensure_type(&format!("Vec<{el}>")) {
                                            concrete_ty = Some(full_vt);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    let mut pe = self.process_expr(expr, concrete_ty.as_deref(), env)?;
                    if let Some(ref exp) = concrete_ty {
                        pe = self.coerce_deref_expr(pe, exp, env)?;
                    }
                    let eff = concrete_ty.clone().or_else(|| self.infer_expr_type(&pe, env));
                    if let Some(et) = eff { env.insert(name.clone(), et); } else { env.remove(&name); }
                    out.push(if is_mut { Stmt::LetMut(name, concrete_ty, pe) } else { Stmt::Let(name, concrete_ty, pe) });
                }
                Stmt::Assign(name, expr) => {
                    let exp = env.get(&name).cloned();
                    let pe = self.process_expr(expr, exp.as_deref(), env)?;
                    out.push(Stmt::Assign(name, pe));
                }
                Stmt::DerefAssign(n, e) => {
                    let pe = self.process_expr(e, None, env)?;
                    out.push(Stmt::DerefAssign(n, pe));
                }
                Stmt::FieldAssign(n, f, e) => {
                    let fexp = env.get(&n).and_then(|ty| {
                        let mut cur = ty.as_str();
                        for seg in f.split('.') {
                            let base = strip_ref_box(cur);
                            cur = self.concrete_record_fields.get(base)?
                                .iter().find(|(k, _)| k == seg)?.1.as_str();
                        }
                        Some(cur.to_string())
                    });
                    let pe = self.process_expr(e, fexp.as_deref(), env)?;
                    out.push(Stmt::FieldAssign(n, f, pe));
                }
                Stmt::IndexAssign(n, idx, e) => {
                    let mut pi = Vec::with_capacity(idx.len());
                    for x in idx { pi.push(self.process_expr(x, None, env)?); }
                    let pe = self.process_expr(e, None, env)?;
                    if pi.len() == 1 {
                        if let Some(vty) = env.get(&n) {
                            let vb = strip_ref_box(vty);
                            if self.record_instances.get(vb).is_some_and(|(k, _)| k == "Slice") {
                                out.push(Stmt::Expr(Expr::MethodCall(
                                    Box::new(Expr::Name(n)),
                                    "set".into(),
                                    vec![Expr::Cast(Box::new(pi.into_iter().next().unwrap()), "usize".into()), pe],
                                )));
                                continue;
                            }
                        }
                    }
                    out.push(Stmt::IndexAssign(n, pi, pe));
                }
                Stmt::Compound(p, op, e) => {
                    let pp = self.process_expr(p, None, env)?;
                    let pe = self.process_expr(e, None, env)?;
                    out.push(Stmt::Compound(pp, op, pe));
                }
                Stmt::While(c, body) => {
                    let pc = self.process_expr(c, Some("bool"), env)?;
                    let mut inner = env.clone();
                    let pb = self.process_stmts(body, &mut inner, fn_ret)?;
                    out.push(Stmt::While(pc, pb));
                }
                Stmt::LabeledWhile(lbl, c, body) => {
                    let pc = self.process_expr(c, Some("bool"), env)?;
                    let mut inner = env.clone();
                    let pb = self.process_stmts(body, &mut inner, fn_ret)?;
                    out.push(Stmt::LabeledWhile(lbl, pc, pb));
                }
                Stmt::ForIn(var, iter, body) => {
                    let pi = self.process_expr(iter, None, env)?;
                    let ity = self.infer_expr_type(&pi, env);
                    let elem_ty = ity.as_deref().and_then(|t| {
                        let base = strip_ref_box(t);
                        if let Some((b, args)) = self.record_instances.get(base) {
                            if b == "Vec" || b == "Slice" || b == "VecIter" { return args.first().cloned(); }
                        }
                        if let Some(inner) = base.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                            if let Some((el, _)) = inner.rsplit_once(';') {
                                return Some(el.to_string());
                            }
                        }
                        None
                    });
                    let mut inner = env.clone();
                    if let Some(et) = elem_ty { inner.insert(var.clone(), et); }
                    let pb = self.process_stmts(body, &mut inner, fn_ret)?;
                    out.push(Stmt::ForIn(var, pi, pb));
                }
                Stmt::If(c, yes, no) => {
                    let pc = self.process_expr(c, Some("bool"), env)?;
                    let mut yenv = env.clone();
                    let py = self.process_stmts(yes, &mut yenv, fn_ret)?;
                    let mut nenv = env.clone();
                    let pn = self.process_stmts(no, &mut nenv, fn_ret)?;
                    out.push(Stmt::If(pc, py, pn));
                }
                Stmt::Match(scrut, arms) => {
                    let ps = self.process_expr(scrut, None, env)?;
                    let sty = self.infer_expr_type(&ps, env);
                    let mut pararms = Vec::with_capacity(arms.len());
                    for (pats, body) in arms {
                        let mut aenv = env.clone();
                        let npats = self.resolve_match_pats(pats, sty.as_deref(), &mut aenv)?;
                        let pb = self.process_stmts(body, &mut aenv, fn_ret)?;
                        pararms.push((npats, pb));
                    }
                    out.push(Stmt::Match(ps, pararms));
                }
                Stmt::Print { stderr, newline, format, args } => {
                    if format.contains("{:") {
                        self.ensure_string()?;
                    }
                    let mut pargs = Vec::with_capacity(args.len());
                    for a in args {
                        if matches!(a, Expr::StringLit(_)) { pargs.push(a); }
                        else { pargs.push(self.process_expr(a, None, env)?); }
                    }
                    out.push(Stmt::Print { stderr, newline, format, args: pargs });
                }
                Stmt::Return(Some(e)) => {
                    if matches!(e, Expr::Record(ref n, _) if n == "$Unit") && fn_ret.is_none_or(|r| r == "()") {
                        out.push(Stmt::Return(None));
                    } else {
                        let mut pe = self.process_expr(e, fn_ret, env)?;
                        if let Some(exp) = fn_ret {
                            pe = self.coerce_deref_expr(pe, exp, env)?;
                        }
                        out.push(Stmt::Return(Some(pe)));
                    }
                }
                Stmt::Expr(e) => {
                    let pe = self.process_expr(e, None, env)?;
                    out.push(Stmt::Expr(pe));
                }
                other => out.push(other),
            }
        }
        Ok(out)
    }
}

fn collect_free_vars_expr(
    e: &Expr,
    bound: &HashSet<String>,
    outer: &HashMap<String, String>,
    free: &mut Vec<String>,
    seen: &mut HashSet<String>,
) {
    let mut record = |name: &str| {
        let root = name.strip_prefix("$box_deref$").unwrap_or(name).split(['.', '[']).next().unwrap_or(name);
        if !bound.contains(root) && outer.contains_key(root) && seen.insert(root.to_string()) {
            free.push(root.to_string());
        }
    };
    match e {
        Expr::Name(n) | Expr::Field(n, _) | Expr::Deref(n) | Expr::Borrow(n, _) => record(n),
        Expr::Index(n, idx) => {
            record(n);
            for x in idx { collect_free_vars_expr(x, bound, outer, free, seen); }
        }
        Expr::Call(n, args) => {
            record(n);
            for a in args { collect_free_vars_expr(a, bound, outer, free, seen); }
        }
        Expr::MethodCall(r, _, args) => {
            collect_free_vars_expr(r, bound, outer, free, seen);
            for a in args { collect_free_vars_expr(a, bound, outer, free, seen); }
        }
        Expr::Neg(a) | Expr::Not(a) | Expr::Cast(a, _) | Expr::Repeat(a, _) | Expr::BorrowTemp(a, _) => {
            collect_free_vars_expr(a, bound, outer, free, seen);
        }
        Expr::Binary(_, a, b) | Expr::Compare(_, a, b) | Expr::Logical(_, a, b) => {
            collect_free_vars_expr(a, bound, outer, free, seen);
            collect_free_vars_expr(b, bound, outer, free, seen);
        }
        Expr::If(c, a, b) => {
            collect_free_vars_expr(c, bound, outer, free, seen);
            collect_free_vars_expr(a, bound, outer, free, seen);
            collect_free_vars_expr(b, bound, outer, free, seen);
        }
        Expr::Match(s, arms) => {
            collect_free_vars_expr(s, bound, outer, free, seen);
            for (pats, body) in arms {
                let mut inner = bound.clone();
                for p in pats {
                    collect_pat_bindings(p, &mut inner, outer, free, seen);
                }
                collect_free_vars_expr(body, &inner, outer, free, seen);
            }
        }
        Expr::Block(stmts, tail) => {
            let mut inner = bound.clone();
            collect_free_vars_stmts(stmts, &mut inner, outer, free, seen);
            if let Some(t) = tail { collect_free_vars_expr(t, &inner, outer, free, seen); }
        }
        Expr::Record(_, fs) => { for (_, v) in fs { collect_free_vars_expr(v, bound, outer, free, seen); } }
        Expr::Array(v) => { for x in v { collect_free_vars_expr(x, bound, outer, free, seen); } }
        Expr::Closure { params, statements, tail, .. } => {
            let mut inner = bound.clone();
            for (p, _) in params { inner.insert(p.clone()); }
            collect_free_vars_stmts(statements, &mut inner, outer, free, seen);
            if let Some(t) = tail { collect_free_vars_expr(t, &inner, outer, free, seen); }
        }
        _ => {}
    }
}

fn collect_pat_bindings(
    p: &MatchPat,
    inner: &mut HashSet<String>,
    outer: &HashMap<String, String>,
    free: &mut Vec<String>,
    seen: &mut HashSet<String>,
) {
    match p {
        MatchPat::Bind(n) => { inner.insert(n.clone()); }
        MatchPat::Enum(_, _, bs) => {
            for (_, b) in bs { if let Some(n) = b { inner.insert(n.clone()); } }
        }
        MatchPat::Struct(_, bs, checks) => {
            for (_, b) in bs { if let Some(n) = b { inner.insert(n.clone()); } }
            for (_, e) in checks { collect_free_vars_expr(e, inner, outer, free, seen); }
        }
        MatchPat::Guard(sub, guard) => {
            collect_pat_bindings(sub, inner, outer, free, seen);
            collect_free_vars_expr(guard, inner, outer, free, seen);
        }
        _ => {}
    }
}

fn collect_mutated_free_vars_stmts(
    stmts: &[Stmt],
    bound: &mut HashSet<String>,
    outer: &HashMap<String, String>,
    mutated: &mut HashSet<String>,
) {
    for st in stmts {
        match st {
            Stmt::Let(n, _, _) | Stmt::LetMut(n, _, _) => { bound.insert(n.clone()); }
            Stmt::Assign(n, _) | Stmt::FieldAssign(n, _, _) | Stmt::IndexAssign(n, _, _) => {
                if !bound.contains(n) && outer.contains_key(n) { mutated.insert(n.clone()); }
            }
            Stmt::Compound(p, _, _) => {
                if let Expr::Name(n) | Expr::Field(n, _) | Expr::Index(n, _) = p {
                    if !bound.contains(n) && outer.contains_key(n) { mutated.insert(n.clone()); }
                }
            }
            Stmt::While(_, b) | Stmt::LabeledWhile(_, _, b) | Stmt::ForIn(_, _, b) => {
                collect_mutated_free_vars_stmts(b, &mut bound.clone(), outer, mutated);
            }
            Stmt::If(_, a, b) => {
                collect_mutated_free_vars_stmts(a, &mut bound.clone(), outer, mutated);
                collect_mutated_free_vars_stmts(b, &mut bound.clone(), outer, mutated);
            }
            Stmt::Match(_, arms) => {
                for (_, b) in arms {
                    collect_mutated_free_vars_stmts(b, &mut bound.clone(), outer, mutated);
                }
            }
            _ => {}
        }
    }
}

fn collect_free_vars_stmts(
    stmts: &[Stmt],
    bound: &mut HashSet<String>,
    outer: &HashMap<String, String>,
    free: &mut Vec<String>,
    seen: &mut HashSet<String>,
) {
    for st in stmts {
        match st {
            Stmt::Let(n, _, e) | Stmt::LetMut(n, _, e) => {
                collect_free_vars_expr(e, bound, outer, free, seen);
                bound.insert(n.clone());
            }
            Stmt::Assign(n, e) | Stmt::FieldAssign(n, _, e) => {
                if !bound.contains(n) && outer.contains_key(n) && seen.insert(n.clone()) {
                    free.push(n.clone());
                }
                collect_free_vars_expr(e, bound, outer, free, seen);
            }
            Stmt::DerefAssign(_, e) | Stmt::Expr(e) | Stmt::Return(Some(e)) => {
                collect_free_vars_expr(e, bound, outer, free, seen);
            }
            Stmt::Compound(p, _, e) => {
                collect_free_vars_expr(p, bound, outer, free, seen);
                collect_free_vars_expr(e, bound, outer, free, seen);
            }
            Stmt::IndexAssign(_, idx, e) => {
                for x in idx { collect_free_vars_expr(x, bound, outer, free, seen); }
                collect_free_vars_expr(e, bound, outer, free, seen);
            }
            Stmt::While(c, body) | Stmt::LabeledWhile(_, c, body) => {
                collect_free_vars_expr(c, bound, outer, free, seen);
                let mut inner = bound.clone();
                collect_free_vars_stmts(body, &mut inner, outer, free, seen);
            }
            Stmt::If(c, a, b) => {
                collect_free_vars_expr(c, bound, outer, free, seen);
                collect_free_vars_stmts(a, &mut bound.clone(), outer, free, seen);
                collect_free_vars_stmts(b, &mut bound.clone(), outer, free, seen);
            }
            Stmt::Match(s, arms) => {
                collect_free_vars_expr(s, bound, outer, free, seen);
                for (pats, body) in arms {
                    let mut inner = bound.clone();
                    for p in pats {
                        collect_pat_bindings(p, &mut inner, outer, free, seen);
                    }
                    collect_free_vars_stmts(body, &mut inner, outer, free, seen);
                }
            }
            Stmt::Print { args, .. } => {
                for a in args { collect_free_vars_expr(a, bound, outer, free, seen); }
            }
            _ => {}
        }
    }
}

fn make_ref_load_expr(pfield: &str, load_fn: &str, is_bool: bool) -> Expr {
    let call = Expr::Call(format!("$heap${load_fn}"), vec![Expr::Field("self".into(), pfield.to_string())]);
    if is_bool {
        Expr::Compare("!=".into(), Box::new(call), Box::new(Expr::Integer("0u8".into())))
    } else {
        call
    }
}

fn make_ref_store_stmt(pfield: &str, store_fn: &str, is_bool: bool, val: Expr) -> Stmt {
    let store_val = if is_bool {
        Expr::If(Box::new(val), Box::new(Expr::Integer("1u8".into())), Box::new(Expr::Integer("0u8".into())))
    } else {
        val
    };
    Stmt::Expr(Expr::Call(
        format!("$heap${store_fn}"),
        vec![Expr::Field("self".into(), pfield.to_string()), store_val],
    ))
}

fn rewrite_captures_expr(
    e: &mut Expr,
    bound: &HashSet<String>,
    caps: &HashSet<String>,
    ref_caps: &HashMap<String, (String, &'static str, &'static str, bool)>,
) {
    match e {
        Expr::Name(n) => {
            if !bound.contains(n) {
                if let Some((pf, load_fn, _, is_bool)) = ref_caps.get(n) {
                    *e = make_ref_load_expr(pf, load_fn, *is_bool);
                } else if caps.contains(n) {
                    let cap = n.clone();
                    *e = Expr::Field("self".into(), cap);
                }
            }
        }
        Expr::Field(n, sub) => {
            if !bound.contains(n) && caps.contains(n) {
                let cap = n.clone();
                *n = "self".into();
                *sub = format!("{cap}.{sub}");
            }
        }
        Expr::Neg(a) | Expr::Not(a) | Expr::Cast(a, _) | Expr::Repeat(a, _) | Expr::BorrowTemp(a, _) => {
            rewrite_captures_expr(a, bound, caps, ref_caps);
        }
        Expr::Binary(_, a, b) | Expr::Compare(_, a, b) | Expr::Logical(_, a, b) => {
            rewrite_captures_expr(a, bound, caps, ref_caps);
            rewrite_captures_expr(b, bound, caps, ref_caps);
        }
        Expr::If(c, a, b) => {
            rewrite_captures_expr(c, bound, caps, ref_caps);
            rewrite_captures_expr(a, bound, caps, ref_caps);
            rewrite_captures_expr(b, bound, caps, ref_caps);
        }
        Expr::Call(_, args) => { for a in args { rewrite_captures_expr(a, bound, caps, ref_caps); } }
        Expr::MethodCall(r, _, args) => {
            rewrite_captures_expr(r, bound, caps, ref_caps);
            for a in args { rewrite_captures_expr(a, bound, caps, ref_caps); }
        }
        Expr::Record(_, fs) => { for (_, v) in fs { rewrite_captures_expr(v, bound, caps, ref_caps); } }
        Expr::Array(v) | Expr::Index(_, v) => { for x in v { rewrite_captures_expr(x, bound, caps, ref_caps); } }
        Expr::Match(s, arms) => {
            rewrite_captures_expr(s, bound, caps, ref_caps);
            for (pats, body) in arms {
                let mut inner = bound.clone();
                for p in pats {
                    rewrite_captures_pat(p, &mut inner, caps, ref_caps);
                }
                rewrite_captures_expr(body, &inner, caps, ref_caps);
            }
        }
        Expr::Block(stmts, tail) => {
            let mut inner = bound.clone();
            rewrite_captures_stmts(stmts, &mut inner, caps, ref_caps);
            if let Some(t) = tail { rewrite_captures_expr(t, &inner, caps, ref_caps); }
        }
        _ => {}
    }
}

fn rewrite_captures_pat(
    p: &mut MatchPat,
    inner: &mut HashSet<String>,
    caps: &HashSet<String>,
    ref_caps: &HashMap<String, (String, &'static str, &'static str, bool)>,
) {
    match p {
        MatchPat::Bind(n) => { inner.insert(n.clone()); }
        MatchPat::Enum(_, _, bs) => {
            for (_, b) in bs { if let Some(n) = b { inner.insert(n.clone()); } }
        }
        MatchPat::Struct(_, bs, checks) => {
            for (_, b) in bs { if let Some(n) = b { inner.insert(n.clone()); } }
            for (_, e) in checks { rewrite_captures_expr(e, inner, caps, ref_caps); }
        }
        MatchPat::Guard(sub, guard) => {
            rewrite_captures_pat(sub, inner, caps, ref_caps);
            rewrite_captures_expr(guard, inner, caps, ref_caps);
        }
        _ => {}
    }
}

fn rewrite_captures_stmts(
    stmts: &mut [Stmt],
    bound: &mut HashSet<String>,
    caps: &HashSet<String>,
    ref_caps: &HashMap<String, (String, &'static str, &'static str, bool)>,
) {
    for st in stmts {
        match st {
            Stmt::Let(n, _, e) | Stmt::LetMut(n, _, e) => {
                rewrite_captures_expr(e, bound, caps, ref_caps);
                bound.insert(n.clone());
            }
            Stmt::Assign(n, e) => {
                rewrite_captures_expr(e, bound, caps, ref_caps);
                if !bound.contains(n.as_str()) {
                    if let Some((pf, _, store_fn, is_bool)) = ref_caps.get(n.as_str()) {
                        let rhs = std::mem::replace(e, Expr::Bool(false));
                        *st = make_ref_store_stmt(pf, store_fn, *is_bool, rhs);
                    } else if caps.contains(n.as_str()) {
                        let fname = n.clone();
                        let rhs = std::mem::replace(e, Expr::Bool(false));
                        *st = Stmt::FieldAssign("self".into(), fname, rhs);
                    }
                }
            }
            Stmt::FieldAssign(n, sub, e) => {
                rewrite_captures_expr(e, bound, caps, ref_caps);
                if !bound.contains(n.as_str()) && caps.contains(n.as_str()) {
                    let cap = n.clone();
                    *n = "self".into();
                    *sub = format!("{cap}.{sub}");
                }
            }
            Stmt::DerefAssign(_, e) | Stmt::Expr(e) | Stmt::Return(Some(e)) => {
                rewrite_captures_expr(e, bound, caps, ref_caps);
            }
            Stmt::Compound(p, op, e) => {
                rewrite_captures_expr(e, bound, caps, ref_caps);
                if let Expr::Name(n) = p {
                    if !bound.contains(n.as_str()) {
                        if let Some((pf, load_fn, store_fn, is_bool)) = ref_caps.get(n.as_str()) {
                            let lhs = make_ref_load_expr(pf, load_fn, *is_bool);
                            let rhs = std::mem::replace(e, Expr::Bool(false));
                            let bin = Expr::Binary(*op, Box::new(lhs), Box::new(rhs));
                            *st = make_ref_store_stmt(pf, store_fn, *is_bool, bin);
                            continue;
                        }
                    }
                }
                rewrite_captures_expr(p, bound, caps, ref_caps);
            }
            Stmt::IndexAssign(_, idx, e) => {
                for x in idx { rewrite_captures_expr(x, bound, caps, ref_caps); }
                rewrite_captures_expr(e, bound, caps, ref_caps);
            }
            Stmt::While(c, body) | Stmt::LabeledWhile(_, c, body) => {
                rewrite_captures_expr(c, bound, caps, ref_caps);
                let mut inner = bound.clone();
                rewrite_captures_stmts(body, &mut inner, caps, ref_caps);
            }
            Stmt::If(c, a, b) => {
                rewrite_captures_expr(c, bound, caps, ref_caps);
                rewrite_captures_stmts(a, &mut bound.clone(), caps, ref_caps);
                rewrite_captures_stmts(b, &mut bound.clone(), caps, ref_caps);
            }
            Stmt::Match(s, arms) => {
                rewrite_captures_expr(s, bound, caps, ref_caps);
                for (pats, body) in arms {
                    let mut inner = bound.clone();
                    for p in pats {
                        rewrite_captures_pat(p, &mut inner, caps, ref_caps);
                    }
                    rewrite_captures_stmts(body, &mut inner, caps, ref_caps);
                }
            }
            Stmt::Print { args, .. } => {
                for a in args { rewrite_captures_expr(a, bound, caps, ref_caps); }
            }
            _ => {}
        }
    }
}

pub fn monomorphize(program: &mut Program) -> Result<(), String> {
    // 0. Expand module type aliases (`type Alias = Target;`) and built-in `char -> u32`.
    let mut alias_map: HashMap<String, String> = HashMap::new();
    alias_map.insert("char".into(), "u32".into());
    for (alias, target) in std::mem::take(&mut program.type_aliases) {
        if alias_map.insert(alias.clone(), target).is_some() {
            return Err(format!("duplicate type alias '{alias}'"));
        }
    }
    if !alias_map.is_empty() {
        // Resolve transitive aliases with cycle detection.
        let keys: Vec<String> = alias_map.keys().cloned().collect();
        let mut resolved_map = HashMap::new();
        for k in keys {
            let mut cur = alias_map[&k].clone();
            let mut depth = 0usize;
            loop {
                let next = subst_type(&cur, &alias_map);
                if next == cur { break; }
                depth += 1;
                if depth > 32 { return Err(format!("cyclic type alias involving '{k}'")); }
                cur = next;
            }
            resolved_map.insert(k, cur);
        }
        for r in &mut program.records {
            for (_, t) in &mut r.fields { *t = subst_type(t, &resolved_map); }
        }
        for e in &mut program.enums {
            for v in &mut e.variants {
                for (_, t) in &mut v.fields { *t = subst_type(t, &resolved_map); }
            }
        }
        for tr in &mut program.traits {
            for (m, _) in &mut tr.methods {
                for (_, t) in &mut m.params { *t = subst_type(t, &resolved_map); }
                if let Some(ref mut r) = m.result { *r = subst_type(r, &resolved_map); }
                for st in &mut m.statements { subst_stmt(st, &resolved_map); }
                if let Some(ref mut tail) = m.tail { subst_expr(tail, &resolved_map); }
            }
        }
        for ti in &mut program.trait_impls {
            ti.target = subst_type(&ti.target, &resolved_map);
            for m in &mut ti.methods {
                for (_, t) in &mut m.params { *t = subst_type(t, &resolved_map); }
                if let Some(ref mut r) = m.result { *r = subst_type(r, &resolved_map); }
                for st in &mut m.statements { subst_stmt(st, &resolved_map); }
                if let Some(ref mut tail) = m.tail { subst_expr(tail, &resolved_map); }
            }
        }
        for ext in &mut program.externs {
            for (_, t) in &mut ext.params { *t = subst_type(t, &resolved_map); }
            if let Some(ref mut r) = ext.result { *r = subst_type(r, &resolved_map); }
        }
        for (_, t, e) in &mut program.constants {
            *t = subst_type(t, &resolved_map);
            subst_expr(e, &resolved_map);
        }
        for f in &mut program.functions {
            for (_, t) in &mut f.params { *t = subst_type(t, &resolved_map); }
            if let Some(ref mut r) = f.result { *r = subst_type(r, &resolved_map); }
            for st in &mut f.statements { subst_stmt(st, &resolved_map); }
            if let Some(ref mut tail) = f.tail { subst_expr(tail, &resolved_map); }
        }
    }

    // 1. Inject built-in prelude `Option<T>` / `Result<T, E>` if not defined by user.
    let user_enums: HashSet<String> = program.enums.iter().map(|e| e.name.clone()).collect();
    let user_records: HashSet<String> = program.records.iter().map(|r| r.name.clone()).collect();
    if !user_enums.contains("Option") && !user_records.contains("Option") {
        let mut p = frontend::parse_program(PRELUDE_OPTION)?;
        program.enums.append(&mut p.enums);
        program.functions.append(&mut p.functions);
    }
    if !user_enums.contains("Result") && !user_records.contains("Result") {
        let mut p = frontend::parse_program(PRELUDE_RESULT)?;
        program.enums.append(&mut p.enums);
        program.functions.append(&mut p.functions);
    }
    if !user_enums.contains("Poll") && !user_records.contains("Poll") {
        let mut p = frontend::parse_program(PRELUDE_POLL)?;
        program.enums.append(&mut p.enums);
        program.functions.append(&mut p.functions);
    }
    let prog_dbg = format!("{:?}", program);
    let needs_async_rt = program.functions.iter().any(|f| f.is_async)
        || prog_dbg.contains("block_on")
        || prog_dbg.contains("join2")
        || prog_dbg.contains("select2")
        || prog_dbg.contains("Context")
        || prog_dbg.contains("$async_block")
        || prog_dbg.contains("$await");
    if needs_async_rt && !user_records.contains("Context") && !program.functions.iter().any(|f| f.name == "block_on") {
        let mut p = frontend::parse_program(PRELUDE_ASYNC_RT)?;
        program.records.append(&mut p.records);
        program.functions.append(&mut p.functions);
    }
    let needs_proc_macro = !program.proc_macros.is_empty()
        || prog_dbg.contains("TokenStream")
        || prog_dbg.contains("TokenTree")
        || prog_dbg.contains("Span::call_site");
    if needs_proc_macro && !user_records.contains("TokenStream") {
        let mut p = frontend::parse_program(PRELUDE_PROC_MACRO)?;
        program.enums.append(&mut p.enums);
        program.records.append(&mut p.records);
        program.functions.append(&mut p.functions);
    }
    let needs_path = prog_dbg.contains("PathBuf");
    if needs_path && !user_records.contains("PathBuf") {
        let mut p = frontend::parse_program(PRELUDE_PATH)?;
        program.records.append(&mut p.records);
        program.functions.append(&mut p.functions);
    }
    if !user_enums.contains("Cow") && !user_records.contains("Cow") && prog_dbg.contains("Cow") {
        let mut p = frontend::parse_program(PRELUDE_COW)?;
        program.enums.append(&mut p.enums);
        program.functions.append(&mut p.functions);
    }
    let needs_time_io = prog_dbg.contains("Duration")
        || prog_dbg.contains("Instant")
        || prog_dbg.contains("BufReader")
        || prog_dbg.contains("BufWriter")
        || prog_dbg.contains("Cursor")
        || prog_dbg.contains("Barrier")
        || prog_dbg.contains("Condvar");
    if needs_time_io && !user_records.contains("Duration") && !user_records.contains("BufReader") {
        let mut p = frontend::parse_program(PRELUDE_STD_TIME_IO)?;
        program.records.append(&mut p.records);
        program.functions.append(&mut p.functions);
    }

    // 1b. Lower `async fn` into Future state structs + `impl Future`.
    fn wrap_async_stmt(st: &mut Stmt) {
        match st {
            Stmt::Return(opt) => {
                let inner = opt.take().unwrap_or_else(|| {
                    Expr::Record("$Unit".into(), vec![("_u".into(), Expr::Integer("0i32".into()))])
                });
                *opt = Some(Expr::Call("Poll::Ready".into(), vec![inner]));
            }
            Stmt::If(_, tb, eb) => {
                for s in tb { wrap_async_stmt(s); }
                for s in eb { wrap_async_stmt(s); }
            }
            Stmt::While(_, wb) | Stmt::LabeledWhile(_, _, wb) => {
                for s in wb { wrap_async_stmt(s); }
            }
            Stmt::ForIn(_, _, body) => {
                for s in body { wrap_async_stmt(s); }
            }
            Stmt::Match(_, arms) => {
                for (_, body) in arms {
                    for s in body { wrap_async_stmt(s); }
                }
            }
            _ => {}
        }
    }
    for f in &mut program.functions {
        if !f.is_async { continue; }
        f.is_async = false;
        let out_ty = f.result.clone().unwrap_or_else(|| "$Unit".into());
        let fut_name = format!("__BlitzFut_{}", f.name.replace("::", "_"));
        let fut_target = if f.type_params.is_empty() {
            fut_name.clone()
        } else {
            let targs: Vec<&str> = f.type_params.iter().map(|(t, _)| t.as_str()).collect();
            format!("{fut_name}<{}>", targs.join(","))
        };
        let fields = if f.params.is_empty() {
            vec![("_u".into(), "i32".into())]
        } else {
            f.params.clone()
        };
        program.records.push(Record {
            name: fut_name.clone(),
            type_params: f.type_params.iter().map(|(t, _)| t.clone()).collect(),
            fields,
            repr: frontend::RecordRepr::Rust,
            derives: vec![],
        });
        let mut poll_stmts: Vec<Stmt> = f.params.iter()
            .map(|(pn, pt)| Stmt::Let(pn.clone(), Some(pt.clone()), Expr::Field("self".into(), pn.clone())))
            .collect();
        for st in &mut f.statements { wrap_async_stmt(st); }
        poll_stmts.append(&mut f.statements);
        let wrapped_tail = Some(Expr::Call("Poll::Ready".into(), vec![
            f.tail.take().unwrap_or_else(|| {
                Expr::Record("$Unit".into(), vec![("_u".into(), Expr::Integer("0i32".into()))])
            })
        ]));
        let poll_fn = Function {
            name: format!("{fut_name}::poll"),
            source_line: f.source_line,
            is_test: false,
            test_ignore: false,
            test_should_panic: false,
            is_extern_c: false,
            is_async: false,
            type_params: f.type_params.clone(),
            lifetime_bounds: vec![],
            param_lifetimes: vec![None],
            result_lifetime: None,
            params: vec![("self".into(), format!("&mut {fut_target}"))],
            result: Some(format!("Poll<{out_ty}>")),
            statements: poll_stmts,
            tail: wrapped_tail,
        };
        program.trait_impls.push(frontend::TraitImpl {
            trait_name: "Future".into(),
            target: fut_target.clone(),
            type_params: f.type_params.clone(),
            assoc_types: vec![("Output".into(), out_ty)],
            methods: vec![poll_fn],
        });
        let ctor_inits = if f.params.is_empty() {
            vec![("_u".into(), Expr::Integer("0i32".into()))]
        } else {
            f.params.iter().map(|(pn, _)| (pn.clone(), Expr::Name(pn.clone()))).collect()
        };
        f.result = Some(fut_target.clone());
        f.tail = Some(Expr::Record(fut_target, ctor_inits));
    }

    // 2. Validate traits and merge TraitImpl methods into program.functions.
    let mut trait_defs: HashMap<String, TraitDef> = HashMap::new();
    // Register built-in standard traits so `impl Drop for T`, `#[derive(Clone, PartialEq)]`, and bounds work out of the box.
    for (tname, tsrc) in [
        ("Drop", "trait Drop { fn drop(&mut self); }"),
        ("Clone", "trait Clone { fn clone(&self) -> Self; }"),
        ("Copy", "trait Copy {}"),
        ("PartialEq", "trait PartialEq { fn eq(&self, other: &Self) -> bool; }"),
        ("Eq", "trait Eq {}"),
        ("Default", "trait Default { fn default() -> Self; }"),
        ("Debug", "trait Debug { fn debug_str(&self) -> String; }"),
        ("PartialOrd", "trait PartialOrd { fn cmp_order(&self, other: &Self) -> i32; }"),
        ("Ord", "trait Ord {}"),
        ("Add", "trait Add { fn add(self, rhs: Self) -> Self; }"),
        ("Sub", "trait Sub { fn sub(self, rhs: Self) -> Self; }"),
        ("Mul", "trait Mul { fn mul(self, rhs: Self) -> Self; }"),
        ("Div", "trait Div { fn div(self, rhs: Self) -> Self; }"),
        ("Rem", "trait Rem { fn rem(self, rhs: Self) -> Self; }"),
        ("Neg", "trait Neg { fn neg(self) -> Self; }"),
        ("BitAnd", "trait BitAnd { fn bitand(self, rhs: Self) -> Self; }"),
        ("BitOr", "trait BitOr { fn bitor(self, rhs: Self) -> Self; }"),
        ("BitXor", "trait BitXor { fn bitxor(self, rhs: Self) -> Self; }"),
        ("Shl", "trait Shl { fn shl(self, rhs: Self) -> Self; }"),
        ("Shr", "trait Shr { fn shr(self, rhs: Self) -> Self; }"),
        ("Display", "trait Display { fn fmt_str(&self) -> String; }"),
        ("Error", "trait Error {}"),
        ("Sized", "trait Sized {}"),
        ("Send", "trait Send {}"),
        ("Sync", "trait Sync {}"),
        ("Unpin", "trait Unpin {}"),
        ("Hash", "trait Hash {}"),
        ("Iterator", "trait Iterator { type Item; fn next(&mut self) -> Option<Self::Item>; }"),
        ("IntoIterator", "trait IntoIterator { type Item; type IntoIter; fn into_iter(self) -> Self::IntoIter; }"),
        ("From", "trait From { fn from(value: Self) -> Self; }"),
        ("Into", "trait Into {}"),
        ("TryFrom", "trait TryFrom {}"),
        ("TryInto", "trait TryInto {}"),
        ("AsRef", "trait AsRef {}"),
        ("AsMut", "trait AsMut {}"),
        ("Deref", "trait Deref {}"),
        ("DerefMut", "trait DerefMut {}"),
        ("Index", "trait Index {}"),
        ("IndexMut", "trait IndexMut {}"),
        ("Fn", "trait Fn {}"),
        ("FnMut", "trait FnMut {}"),
        ("FnOnce", "trait FnOnce {}"),
        ("Future", "trait Future { type Output; }"),
        ("FromStr", "trait FromStr { type Err; fn from_str(s: &str) -> Result<Self, Self::Err>; }"),
        ("ToString", "trait ToString { fn to_string(&self) -> String; }"),
        ("Read", "trait Read { fn read_byte(&mut self) -> Option<u8>; }"),
        ("Write", "trait Write { fn write_str(&mut self, s: &str) -> Result<usize, i32>; fn flush(&mut self) -> Result<i32, i32>; }"),
        ("BufRead", "trait BufRead { fn read_line(&mut self, buf: &mut String) -> usize; }"),
        ("Seek", "trait Seek { fn seek(&mut self, pos: usize) -> usize; }"),
    ] {
        if !program.traits.iter().any(|t| t.name == tname) {
            if let Ok(mut parsed) = frontend::parse_program(tsrc) {
                for tr in parsed.traits.drain(..) {
                    trait_defs.insert(tr.name.clone(), tr);
                }
            }
        }
    }
    for tr in std::mem::take(&mut program.traits) {
        if trait_defs.insert(tr.name.clone(), tr).is_some() {
            return Err("duplicate trait definition".into());
        }
    }
    let mut trait_impls: HashSet<(String, String)> = HashSet::new();
    let mut blanket_trait_impls: Vec<(String, Vec<String>, String, Vec<Function>)> = Vec::new();
    let mut global_assoc_map: HashMap<String, String> = HashMap::new();
    for timpl in std::mem::take(&mut program.trait_impls) {
        let TraitImpl { type_params, trait_name, target, assoc_types, methods } = timpl;
        let norm_trait = normalize_trait_name(&trait_name);
        let tdef = trait_defs.get(&norm_trait).or_else(|| trait_defs.get(&trait_name))
            .ok_or_else(|| format!("unknown trait '{trait_name}' in impl"))?;
        let trait_name = tdef.name.clone();
        let mut assoc_map: HashMap<String, String> = HashMap::new();
        for (aname, aty) in &assoc_types {
            assoc_map.insert(format!("Self::{aname}"), aty.clone());
            assoc_map.insert(format!("{target}::{aname}"), aty.clone());
            global_assoc_map.insert(format!("{target}::{aname}"), aty.clone());
        }
        if !matches!(trait_name.as_str(), "Iterator" | "IntoIterator") {
            for req_assoc in &tdef.assoc_types {
                if !assoc_types.iter().any(|(a, _)| a == req_assoc) {
                    return Err(format!("missing associated type '{req_assoc}' in impl '{trait_name}' for '{target}'"));
                }
            }
        }
        let mut provided: HashMap<String, Function> = HashMap::new();
        let fn_target = strip_ref_box(&target);
        for mut m in methods {
            if !assoc_map.is_empty() {
                for (_, pt) in &mut m.params { *pt = subst_type(pt, &assoc_map); }
                if let Some(ref mut r) = m.result { *r = subst_type(r, &assoc_map); }
                for st in &mut m.statements { subst_stmt(st, &assoc_map); }
                if let Some(ref mut t) = m.tail { subst_expr(t, &assoc_map); }
            }
            let short = m.name.rsplit("::").next().unwrap_or(&m.name).to_string();
            m.name = format!("{fn_target}::{short}");
            if provided.insert(short.clone(), m).is_some() {
                return Err(format!("duplicate method '{short}' in impl '{trait_name}' for '{target}'"));
            }
        }
        // Bridge standard `impl Display`/`impl Debug` `fn fmt(&self, f: &mut Formatter) -> fmt::Result`
        // to Blitz's `fmt_str(&self) -> String` / `debug_str(&self) -> String`.
        if trait_name == "Display" && !provided.contains_key("fmt_str") && provided.contains_key("fmt") {
            let bridge_src = format!(
                "impl {target} {{ fn fmt_str(&self) -> String {{ let mut __f = Formatter::new(); let _ = {target}::fmt(self, &mut __f); __f.into_string() }} }}"
            );
            if let Ok(parsed) = frontend::parse_program(&bridge_src) {
                if let Some(mut bf) = parsed.functions.into_iter().next() {
                    bf.type_params = type_params.clone();
                    provided.insert("fmt_str".into(), bf);
                }
            }
        } else if trait_name == "Debug" && !provided.contains_key("debug_str") && provided.contains_key("fmt") {
            let bridge_src = format!(
                "impl {target} {{ fn debug_str(&self) -> String {{ let mut __f = Formatter::new(); let _ = {target}::fmt(self, &mut __f); __f.into_string() }} }}"
            );
            if let Ok(parsed) = frontend::parse_program(&bridge_src) {
                if let Some(mut bf) = parsed.functions.into_iter().next() {
                    bf.type_params = type_params.clone();
                    provided.insert("debug_str".into(), bf);
                }
            }
        }
        // Check required methods & inherit default trait methods.
        if !matches!(trait_name.as_str(), "Iterator" | "IntoIterator" | "From") {
            for (req, has_body) in &tdef.methods {
                if let Some(impl_fn) = provided.get(&req.name) {
                    if impl_fn.params.len() != req.params.len() {
                        return Err(format!(
                            "method '{}' in impl '{}' for '{}' has {} parameter(s), trait requires {}",
                            req.name, trait_name, target, impl_fn.params.len(), req.params.len()
                        ));
                    }
                } else if *has_body {
                    let mut def = req.clone();
                    def.name = format!("{target}::{}", req.name);
                    def.type_params = type_params.clone();
                    let mut self_map = assoc_map.clone();
                    self_map.insert("Self".into(), target.clone());
                    for (_, pt) in &mut def.params { *pt = subst_type(pt, &self_map); }
                    if let Some(ref mut r) = def.result { *r = subst_type(r, &self_map); }
                    for st in &mut def.statements { subst_stmt(st, &self_map); }
                    if let Some(ref mut t) = def.tail { subst_expr(t, &self_map); }
                    provided.insert(req.name.clone(), def);
                } else {
                    return Err(format!("missing required trait method '{}' in impl '{}' for '{}'", req.name, trait_name, target));
                }
            }
        }
        let target_base = type_base_name(&target).to_string();
        if let Some((_, tp_bounds)) = type_params.iter().find(|(tp, _)| tp == &target) {
            blanket_trait_impls.push((
                target.clone(),
                tp_bounds.clone(),
                trait_name.clone(),
                provided.into_values().collect(),
            ));
        } else {
            trait_impls.insert((target.clone(), trait_name.clone()));
            trait_impls.insert((mangle_type(&target), trait_name.clone()));
            trait_impls.insert((target_base, trait_name));
            for (_, m) in provided {
                program.functions.push(m);
            }
        }
    }
    if !global_assoc_map.is_empty() {
        for f in &mut program.functions {
            for (_, t) in &mut f.params { *t = subst_type(t, &global_assoc_map); }
            if let Some(ref mut r) = f.result { *r = subst_type(r, &global_assoc_map); }
            for st in &mut f.statements { subst_stmt(st, &global_assoc_map); }
            if let Some(ref mut tail) = f.tail { subst_expr(tail, &global_assoc_map); }
        }
    }

    // 3. Partition generic templates vs concrete items.
    let mut generic_records = HashMap::new();
    let mut concrete_records = Vec::new();
    let mut concrete_record_names = HashSet::new();
    let mut concrete_record_fields = HashMap::new();
    for r in std::mem::take(&mut program.records) {
        if !r.type_params.is_empty() {
            generic_records.insert(r.name.clone(), r);
        } else {
            concrete_record_names.insert(r.name.clone());
            concrete_record_fields.insert(r.name.clone(), r.fields.clone());
            concrete_records.push(r);
        }
    }

    let mut generic_enums = HashMap::new();
    let mut concrete_enums = Vec::new();
    let mut concrete_enum_names = HashSet::new();
    let mut concrete_enum_map = HashMap::new();
    for e in std::mem::take(&mut program.enums) {
        if !e.type_params.is_empty() {
            generic_enums.insert(e.name.clone(), e);
        } else {
            concrete_enum_names.insert(e.name.clone());
            concrete_enum_map.insert(e.name.clone(), e.variants.clone());
            concrete_enums.push(e);
        }
    }

    let mut generic_fns = HashMap::new();
    let mut generic_methods: HashMap<String, Vec<Function>> = HashMap::new();
    let mut fn_queue = VecDeque::new();
    let mut instantiated_fns = HashSet::new();
    let mut fn_returns = HashMap::new();
    for f in std::mem::take(&mut program.functions) {
        if !f.type_params.is_empty() {
            if let Some((target, _)) = f.name.rsplit_once("::") {
                let base = type_base_name(target).to_string();
                if generic_records.contains_key(&base) || generic_enums.contains_key(&base) {
                    generic_methods.entry(base).or_default().push(f);
                    continue;
                }
            }
            generic_fns.insert(f.name.clone(), f);
        } else {
            let is_impl_ret = f.result.as_deref().is_some_and(|r| r.starts_with("impl "));
            fn_returns.insert(f.name.clone(), f.result.as_ref().map(|r| mangle_type(r)));
            instantiated_fns.insert(f.name.clone());
            if is_impl_ret {
                fn_queue.push_front(f);
            } else {
                fn_queue.push_back(f);
            }
        }
    }

    let mut fn_sigs = HashMap::new();
    for f in &fn_queue {
        if f.type_params.is_empty() {
            let ptys: Vec<String> = f.params.iter().map(|(_, t)| mangle_type(t)).collect();
            let ret = f.result.as_ref().map(|r| mangle_type(r));
            fn_sigs.insert(f.name.clone(), (ptys, ret));
        }
    }

    let mut const_types = HashMap::new();
    for (n, t, _) in &program.constants {
        const_types.insert(n.clone(), mangle_type(t));
    }
    program.constants.retain(|(_, t, _)| !t.starts_with("__BlitzTls_"));

    let mut ctx = MonoCtx {
        generic_records,
        generic_enums,
        generic_fns,
        generic_methods,
        trait_impls,
        blanket_trait_impls,
        union_names: {
            let mut un = HashSet::new();
            for r in &concrete_records {
                if r.derives.iter().any(|d| d == "$union") {
                    un.insert(r.name.clone());
                }
            }
            un
        },
        concrete_records,
        concrete_record_names,
        concrete_enums,
        concrete_enum_names,
        enum_instances: HashMap::new(),
        record_instances: HashMap::new(),
        concrete_enum_map,
        concrete_record_fields,
        concrete_fns: Vec::new(),
        fn_queue,
        instantiated_fns,
        fn_returns,
        fn_sigs,
        const_types,
        global_assoc_map,
        closure_counter: 0,
        total_instantiations: 0,
        current_fn_ret: None,
    };

    // Resolve generic field types on existing concrete records/enums and expand #[derive(...)].
    let existing_recs = std::mem::take(&mut ctx.concrete_records);
    for mut r in existing_recs {
        for (_, fty) in &mut r.fields { *fty = ctx.ensure_type(fty)?; }
        ctx.concrete_record_fields.insert(r.name.clone(), r.fields.clone());
        let derives = std::mem::take(&mut r.derives);
        let rname = r.name.clone();
        let rfields = r.fields.clone();
        ctx.concrete_records.push(r);
        if !derives.is_empty() {
            ctx.emit_record_derives(&rname, &rfields, &derives)?;
        }
    }
    let existing_ens = std::mem::take(&mut ctx.concrete_enums);
    for mut e in existing_ens {
        for v in &mut e.variants {
            for (_, fty) in &mut v.fields { *fty = ctx.ensure_type(fty)?; }
        }
        ctx.concrete_enum_map.insert(e.name.clone(), e.variants.clone());
        let derives = std::mem::take(&mut e.derives);
        let ename = e.name.clone();
        let evariants = e.variants.clone();
        ctx.concrete_enums.push(e);
        if !derives.is_empty() {
            ctx.emit_enum_derives(&ename, &evariants, &derives)?;
        }
    }

    let queue_sig_types: Vec<String> = ctx.fn_queue.iter()
        .flat_map(|f| f.params.iter().map(|(_, t)| t.clone()).chain(f.result.iter().cloned()))
        .collect();
    for st in queue_sig_types {
        let _ = ctx.ensure_type(&st)?;
    }

    // 4. Worklist: process every concrete function until convergence.
    while let Some(mut f) = ctx.fn_queue.pop_front() {
        for (_, pty) in &mut f.params {
            *pty = ctx.ensure_type(pty)?;
        }
        if let Some(ref mut ret) = f.result {
            *ret = ctx.ensure_type(ret)?;
        }
        let is_impl_ret = f.result.as_deref().is_some_and(|r| r.starts_with("impl "));
        ctx.fn_returns.insert(f.name.clone(), f.result.clone());
        let mut env: HashMap<String, String> = f.params.iter().cloned().collect();
        let ret_clone = if is_impl_ret { None } else { f.result.clone() };
        let stmts = std::mem::take(&mut f.statements);
        ctx.current_fn_ret = ret_clone.clone();
        f.statements = ctx.process_stmts(stmts, &mut env, ret_clone.as_deref())?;
        ctx.current_fn_ret = None;
        if let Some(tail) = f.tail.take() {
            let mut pt = ctx.process_expr(tail, ret_clone.as_deref(), &env)?;
            if f.result.as_deref().is_none_or(|r| r == "()") && matches!(pt, Expr::Record(ref n, _) if n == "$Unit") {
                f.tail = None;
            } else {
                if let Some(ref exp) = ret_clone {
                    pt = ctx.coerce_deref_expr(pt, exp, &env)?;
                }
                f.tail = Some(pt);
            }
        }
        if is_impl_ret {
            let inferred = if let Some(ref t) = f.tail {
                ctx.infer_expr_type(t, &env)
            } else {
                f.statements.iter().find_map(|s| match s {
                    Stmt::Return(Some(e)) => ctx.infer_expr_type(e, &env),
                    _ => None,
                })
            };
            if let Some(concrete) = inferred {
                f.result = Some(concrete.clone());
                ctx.fn_returns.insert(f.name.clone(), Some(concrete.clone()));
                if let Some(sig) = ctx.fn_sigs.get_mut(&f.name) {
                    sig.1 = Some(concrete);
                }
            }
        }
        ctx.concrete_fns.push(f);
    }

    program.records = ctx.concrete_records;
    program.enums = ctx.concrete_enums;
    program.functions = ctx.concrete_fns;

    lower_dyn_traits(program, &trait_defs, &ctx.trait_impls)?;
    lower_repr_c_ffi(program)?;
    Ok(())
}

fn dyn_trait_name(ty: &str) -> Option<&str> {
    let t = ty.trim();
    if let Some(rest) = t.strip_prefix("&mut dyn ") {
        Some(rest.trim())
    } else if let Some(rest) = t.strip_prefix("&dyn ") {
        Some(rest.trim())
    } else if let Some(rest) = t.strip_prefix("dyn ") {
        Some(rest.trim())
    } else {
        None
    }
}

fn rewrite_dyn_type_str(ty: &str) -> String {
    let t = ty.trim();
    if let Some(tr) = dyn_trait_name(t) {
        return format!("__blitz_dyn_{}", tr.replace("::", "_"));
    }
    if let Some(inner) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        if let Some((elem, len)) = inner.rsplit_once(';') {
            return format!("[{};{}]", rewrite_dyn_type_str(elem), len.trim());
        }
    }
    if let Some(inner) = t.strip_prefix("Box<").and_then(|s| s.strip_suffix('>')) {
        return format!("Box<{}>", rewrite_dyn_type_str(inner));
    }
    t.to_string()
}

fn collect_dyn_traits_in_type(ty: &str, out: &mut HashSet<String>) {
    let t = ty.trim();
    if let Some(tr) = dyn_trait_name(t) {
        out.insert(tr.to_string());
        return;
    }
    if let Some(inner) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        if let Some((elem, _)) = inner.rsplit_once(';') {
            collect_dyn_traits_in_type(elem, out);
        }
    } else if let Some(inner) = t.strip_prefix("Box<").and_then(|s| s.strip_suffix('>')) {
        collect_dyn_traits_in_type(inner, out);
    }
}

fn default_zero_src(ty: &str, rec_fields: &HashMap<String, Vec<(String, String)>>) -> String {
    match ty.trim() {
        "bool" => "false".into(),
        "f32" => "0.0f32".into(),
        "f64" => "0.0f64".into(),
        "&str" | "&'static str" | "$str" => "\"\"".into(),
        "i8" | "u8" | "i16" | "u16" | "i32" | "u32" | "i64" | "u64" | "isize" | "usize" => {
            format!("0{}", ty.trim())
        }
        other => {
            if let Some(fields) = rec_fields.get(other) {
                let inits: Vec<String> = fields
                    .iter()
                    .map(|(f, ft)| format!("{f}: {}", default_zero_src(ft, rec_fields)))
                    .collect();
                format!("{other} {{ {} }}", inits.join(", "))
            } else {
                "0i32".into()
            }
        }
    }
}

fn lower_dyn_traits(
    program: &mut Program,
    trait_defs: &HashMap<String, TraitDef>,
    trait_impls: &HashSet<(String, String)>,
) -> Result<(), String> {
    let mut used_traits = HashSet::<String>::new();
    for r in &program.records {
        for (_, ft) in &r.fields { collect_dyn_traits_in_type(ft, &mut used_traits); }
    }
    for f in &program.functions {
        for (_, pt) in &f.params { collect_dyn_traits_in_type(pt, &mut used_traits); }
        if let Some(rt) = &f.result { collect_dyn_traits_in_type(rt, &mut used_traits); }
        collect_dyn_in_stmts(&f.statements, &mut used_traits);
    }
    if used_traits.is_empty() {
        return Ok(());
    }

    let rec_fields: HashMap<String, Vec<(String, String)>> = program
        .records
        .iter()
        .map(|r| (r.name.clone(), r.fields.clone()))
        .collect();

    // Map `$dyn_<Trait>` -> trait_name -> list of concrete implementing record names.
    let mut dyn_struct_to_trait = HashMap::<String, String>::new();
    let mut trait_implementors = HashMap::<String, Vec<String>>::new();
    let mut sorted_traits: Vec<String> = used_traits.into_iter().collect();
    sorted_traits.sort();

    for tname in &sorted_traits {
        let tdef = trait_defs
            .get(tname)
            .ok_or_else(|| format!("unknown trait '{tname}' in dyn trait object"))?;
        let dyn_name = format!("__blitz_dyn_{}", tname.replace("::", "_"));
        dyn_struct_to_trait.insert(dyn_name.clone(), tname.clone());

        let mut impls: Vec<String> = program
            .records
            .iter()
            .filter(|r| trait_impls.contains(&(r.name.clone(), tname.clone())))
            .map(|r| r.name.clone())
            .collect();
        impls.sort();
        if impls.is_empty() {
            return Err(format!("no concrete struct implements trait '{tname}' for dyn {tname}"));
        }
        trait_implementors.insert(tname.clone(), impls.clone());

        // 1. Synthesize `$dyn_<Trait>` fat-pointer record holding `__vtable` + typed variant fields.
        let mut dyn_fields = vec![("__vtable".to_string(), "i32".to_string())];
        for (vi, rname) in impls.iter().enumerate() {
            for (fname, fty) in &rec_fields[rname] {
                dyn_fields.push((format!("__v{}_{}", vi + 1, fname), fty.clone()));
            }
        }
        program.records.push(Record {
            name: dyn_name.clone(),
            type_params: vec![],
            fields: dyn_fields.clone(),
            repr: RecordRepr::Rust,
            derives: vec![],
        });

        // 2. Synthesize `$dyn_<Trait>::from_<Concrete>(src: &<Concrete>) -> $dyn_<Trait>`.
        let mut generated_src = String::new();
        generated_src.push_str(&format!("impl {dyn_name} {{\n"));
        for (vi, rname) in impls.iter().enumerate() {
            let tag = vi + 1;
            let mut inits = vec![format!("__vtable: {tag}i32")];
            for (oj, oname) in impls.iter().enumerate() {
                for (fname, fty) in &rec_fields[oname] {
                    let df = format!("__v{}_{}", oj + 1, fname);
                    if oj == vi {
                        inits.push(format!("{df}: src.{fname}"));
                    } else {
                        inits.push(format!("{df}: {}", default_zero_src(fty, &rec_fields)));
                    }
                }
            }
            generated_src.push_str(&format!(
                "    fn from_{rname}(src: &{rname}) -> {dyn_name} {{ {dyn_name} {{ {} }} }}\n",
                inits.join(", ")
            ));
        }

        // 3. Synthesize vtable dispatch methods for every trait method taking `&self`.
        for (req, _) in &tdef.methods {
            let extra_params: Vec<String> = req
                .params
                .iter()
                .skip(1)
                .map(|(pn, pt)| format!("{pn}: {}", rewrite_dyn_type_str(pt)))
                .collect();
            let extra_args: Vec<String> = req.params.iter().skip(1).map(|(pn, _)| pn.clone()).collect();
            let sig_params = if extra_params.is_empty() {
                "&self".to_string()
            } else {
                format!("&self, {}", extra_params.join(", "))
            };
            let ret_sig = req
                .result
                .as_ref()
                .filter(|r| r.trim() != "()")
                .map(|r| format!(" -> {}", rewrite_dyn_type_str(r)))
                .unwrap_or_default();
            let is_unit = ret_sig.is_empty();

            let mut body = String::new();
            for (vi, rname) in impls.iter().enumerate() {
                let tag = vi + 1;
                let field_inits: Vec<String> = rec_fields[rname]
                    .iter()
                    .map(|(fname, _)| format!("{fname}: self.__v{tag}_{fname}"))
                    .collect();
                let call_args = if extra_args.is_empty() {
                    "&__obj".to_string()
                } else {
                    format!("&__obj, {}", extra_args.join(", "))
                };
                let call_expr = format!("{rname}::{}({call_args})", req.name);
                if vi + 1 < impls.len() {
                    let ret_stmt = if is_unit {
                        format!("{call_expr}; return;")
                    } else {
                        format!("return {call_expr};")
                    };
                    body.push_str(&format!(
                        "if self.__vtable == {tag}i32 {{ let __obj = {rname} {{ {} }}; {ret_stmt} }} ",
                        field_inits.join(", ")
                    ));
                } else if is_unit {
                    body.push_str(&format!(
                        "let __obj = {rname} {{ {} }}; {call_expr};",
                        field_inits.join(", ")
                    ));
                } else {
                    body.push_str(&format!(
                        "let __obj = {rname} {{ {} }}; {call_expr}",
                        field_inits.join(", ")
                    ));
                }
            }
            generated_src.push_str(&format!(
                "    fn {}({sig_params}){ret_sig} {{ {body} }}\n",
                req.name
            ));
        }
        generated_src.push_str("}\n");

        let parsed = frontend::parse_program(&generated_src)?;
        program.functions.extend(parsed.functions);
    }

    // 4. Rewrite `&dyn Trait` types across all records & functions and insert `from_<Concrete>` coercions.
    for r in &mut program.records {
        for (_, ft) in &mut r.fields { *ft = rewrite_dyn_type_str(ft); }
    }
    let fn_param_types: HashMap<String, Vec<String>> = program
        .functions
        .iter()
        .map(|f| (f.name.clone(), f.params.iter().map(|(_, t)| rewrite_dyn_type_str(t)).collect()))
        .collect();

    for f in &mut program.functions {
        for (_, pt) in &mut f.params { *pt = rewrite_dyn_type_str(pt); }
        if let Some(ref mut rt) = f.result { *rt = rewrite_dyn_type_str(rt); }
        let mut env: HashMap<String, String> = f.params.iter().cloned().collect();
        let ret_ty = f.result.clone();
        coerce_dyn_stmts(
            &mut f.statements,
            &mut env,
            ret_ty.as_deref(),
            &fn_param_types,
            &dyn_struct_to_trait,
            &trait_implementors,
        )?;
        if let Some(tail) = f.tail.take() {
            f.tail = Some(coerce_dyn_expr(
                tail,
                ret_ty.as_deref(),
                &env,
                &fn_param_types,
                &dyn_struct_to_trait,
                &trait_implementors,
            )?);
        }
    }
    Ok(())
}

fn collect_dyn_in_stmts(stmts: &[Stmt], out: &mut HashSet<String>) {
    for s in stmts {
        match s {
            Stmt::Let(_, Some(t), _) | Stmt::LetMut(_, Some(t), _) => collect_dyn_traits_in_type(t, out),
            Stmt::If(_, a, b) => { collect_dyn_in_stmts(a, out); collect_dyn_in_stmts(b, out); }
            Stmt::While(_, b) | Stmt::LabeledWhile(_, _, b) | Stmt::ForIn(_, _, b) => {
                collect_dyn_in_stmts(b, out);
            }
            _ => {}
        }
    }
}

fn coerce_dyn_stmts(
    stmts: &mut [Stmt],
    env: &mut HashMap<String, String>,
    ret_ty: Option<&str>,
    fn_params: &HashMap<String, Vec<String>>,
    dyn_map: &HashMap<String, String>,
    impls: &HashMap<String, Vec<String>>,
) -> Result<(), String> {
    for s in stmts.iter_mut() {
        match s {
            Stmt::Let(n, ty, e) | Stmt::LetMut(n, ty, e) => {
                if let Some(t) = ty.as_mut() { *t = rewrite_dyn_type_str(t); }
                let taken = std::mem::replace(e, Expr::Bool(false));
                let exp = ty.as_deref();
                *e = coerce_dyn_expr(taken, exp, env, fn_params, dyn_map, impls)?;
                if let Some(t) = ty.clone().or_else(|| infer_simple_expr_ty(e, env)) {
                    env.insert(n.clone(), t);
                }
            }
            Stmt::Assign(n, e) => {
                let exp = env.get(n).cloned();
                let taken = std::mem::replace(e, Expr::Bool(false));
                *e = coerce_dyn_expr(taken, exp.as_deref(), env, fn_params, dyn_map, impls)?;
            }
            Stmt::Expr(e) => {
                let taken = std::mem::replace(e, Expr::Bool(false));
                *e = coerce_dyn_expr(taken, None, env, fn_params, dyn_map, impls)?;
            }
            Stmt::Return(Some(e)) => {
                let taken = std::mem::replace(e, Expr::Bool(false));
                *e = coerce_dyn_expr(taken, ret_ty, env, fn_params, dyn_map, impls)?;
            }
            Stmt::If(c, a, b) => {
                let tc = std::mem::replace(c, Expr::Bool(false));
                *c = coerce_dyn_expr(tc, Some("bool"), env, fn_params, dyn_map, impls)?;
                let mut ea = env.clone();
                coerce_dyn_stmts(a, &mut ea, ret_ty, fn_params, dyn_map, impls)?;
                let mut eb = env.clone();
                coerce_dyn_stmts(b, &mut eb, ret_ty, fn_params, dyn_map, impls)?;
            }
            Stmt::While(c, body) | Stmt::LabeledWhile(_, c, body) => {
                let tc = std::mem::replace(c, Expr::Bool(false));
                *c = coerce_dyn_expr(tc, Some("bool"), env, fn_params, dyn_map, impls)?;
                let mut eb = env.clone();
                coerce_dyn_stmts(body, &mut eb, ret_ty, fn_params, dyn_map, impls)?;
            }
            Stmt::ForIn(_, _, body) => {
                let mut eb = env.clone();
                coerce_dyn_stmts(body, &mut eb, ret_ty, fn_params, dyn_map, impls)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn infer_simple_expr_ty(e: &Expr, env: &HashMap<String, String>) -> Option<String> {
    match e {
        Expr::Name(n) => env.get(n).cloned(),
        Expr::Record(r, _) => Some(r.clone()),
        Expr::Borrow(n, m) => env.get(n).map(|t| format!("&{}{t}", if *m { "mut " } else { "" })),
        Expr::Call(n, _) => {
            if let Some((rec, m)) = n.rsplit_once("::") {
                if m.starts_with("from_") && rec.starts_with("__blitz_dyn_") {
                    return Some(rec.to_string());
                }
            }
            None
        }
        _ => None,
    }
}

fn coerce_dyn_expr(
    e: Expr,
    expected: Option<&str>,
    env: &HashMap<String, String>,
    fn_params: &HashMap<String, Vec<String>>,
    dyn_map: &HashMap<String, String>,
    impls: &HashMap<String, Vec<String>>,
) -> Result<Expr, String> {
    let expected_dyn = expected.and_then(|t| dyn_map.get(t).map(|tr| (t, tr.as_str())));
    match e {
        Expr::Borrow(var, false) => {
            if let Some((dyn_ty, tname)) = expected_dyn {
                if let Some(vty) = env.get(&var) {
                    let base = vty.trim().trim_start_matches('&').trim_start_matches("mut ").trim();
                    if impls.get(tname).is_some_and(|list| list.iter().any(|x| x == base)) {
                        return Ok(Expr::Call(format!("{dyn_ty}::from_{base}"), vec![Expr::Borrow(var, false)]));
                    }
                }
            }
            Ok(Expr::Borrow(var, false))
        }
        Expr::Name(var) => {
            if let Some((dyn_ty, tname)) = expected_dyn {
                if let Some(vty) = env.get(&var) {
                    if vty != dyn_ty {
                        let base = vty.trim().trim_start_matches('&').trim_start_matches("mut ").trim();
                        if impls.get(tname).is_some_and(|list| list.iter().any(|x| x == base)) {
                            let arg = if vty.starts_with('&') { Expr::Name(var) } else { Expr::Borrow(var, false) };
                            return Ok(Expr::Call(format!("{dyn_ty}::from_{base}"), vec![arg]));
                        }
                    }
                }
            }
            Ok(Expr::Name(var))
        }
        Expr::If(c, a, b) => {
            let dc = coerce_dyn_expr(*c, Some("bool"), env, fn_params, dyn_map, impls)?;
            let da = coerce_dyn_expr(*a, expected, env, fn_params, dyn_map, impls)?;
            let db = coerce_dyn_expr(*b, expected, env, fn_params, dyn_map, impls)?;
            Ok(Expr::If(Box::new(dc), Box::new(da), Box::new(db)))
        }
        Expr::Block(mut stmts, tail) => {
            let mut inner = env.clone();
            coerce_dyn_stmts(&mut stmts, &mut inner, None, fn_params, dyn_map, impls)?;
            let dt = match tail {
                Some(t) => Some(Box::new(coerce_dyn_expr(*t, expected, &inner, fn_params, dyn_map, impls)?)),
                None => None,
            };
            Ok(Expr::Block(stmts, dt))
        }
        Expr::Call(name, args) => {
            if name == "$box_new" && args.len() == 1 {
                let inner_exp = expected.and_then(|t| t.strip_prefix("Box<").and_then(|s| s.strip_suffix('>')));
                let coerced = coerce_dyn_expr(args.into_iter().next().unwrap(), inner_exp, env, fn_params, dyn_map, impls)?;
                return Ok(Expr::Call(name, vec![coerced]));
            }
            let ptypes = fn_params.get(&name);
            let mut out_args = Vec::with_capacity(args.len());
            for (i, a) in args.into_iter().enumerate() {
                let pexp = ptypes.and_then(|ps| ps.get(i)).map(|s| s.as_str());
                out_args.push(coerce_dyn_expr(a, pexp, env, fn_params, dyn_map, impls)?);
            }
            Ok(Expr::Call(name, out_args))
        }
        Expr::Record(rname, fields) => {
            if let Some((dyn_ty, tname)) = expected_dyn {
                if impls.get(tname).is_some_and(|list| list.iter().any(|x| x == &rname)) {
                    let tmp_name = format!("__dyn_tmp_{}", rname.replace("::", "_"));
                    let call = Expr::Call(format!("{dyn_ty}::from_{rname}"), vec![Expr::Borrow(tmp_name.clone(), false)]);
                    return Ok(Expr::Block(
                        vec![Stmt::Let(tmp_name, Some(rname.clone()), Expr::Record(rname, fields))],
                        Some(Box::new(call)),
                    ));
                }
            }
            Ok(Expr::Record(rname, fields))
        }
        Expr::MethodCall(recv, method, args) => {
            let drecv = coerce_dyn_expr(*recv, None, env, fn_params, dyn_map, impls)?;
            let mut out_args = Vec::with_capacity(args.len());
            for a in args {
                out_args.push(coerce_dyn_expr(a, None, env, fn_params, dyn_map, impls)?);
            }
            Ok(Expr::MethodCall(Box::new(drecv), method, out_args))
        }
        Expr::Binary(op, a, b) => Ok(Expr::Binary(
            op,
            Box::new(coerce_dyn_expr(*a, None, env, fn_params, dyn_map, impls)?),
            Box::new(coerce_dyn_expr(*b, None, env, fn_params, dyn_map, impls)?),
        )),
        Expr::Compare(op, a, b) => Ok(Expr::Compare(
            op,
            Box::new(coerce_dyn_expr(*a, None, env, fn_params, dyn_map, impls)?),
            Box::new(coerce_dyn_expr(*b, None, env, fn_params, dyn_map, impls)?),
        )),
        Expr::Logical(op, a, b) => Ok(Expr::Logical(
            op,
            Box::new(coerce_dyn_expr(*a, Some("bool"), env, fn_params, dyn_map, impls)?),
            Box::new(coerce_dyn_expr(*b, Some("bool"), env, fn_params, dyn_map, impls)?),
        )),
        Expr::Array(elems) => {
            let elem_exp = expected.and_then(|t| t.strip_prefix('[').and_then(|s| s.strip_suffix(']')).and_then(|s| s.rsplit_once(';')).map(|(e, _)| e.trim()));
            let mut out = Vec::with_capacity(elems.len());
            for el in elems {
                out.push(coerce_dyn_expr(el, elem_exp, env, fn_params, dyn_map, impls)?);
            }
            Ok(Expr::Array(out))
        }
        other => Ok(other),
    }
}

// ---------------------------------------------------------------------------
// #[repr(C)] Struct-by-Value C ABI Lowering (<= 8-byte single-register C ABI)
// ---------------------------------------------------------------------------

struct ReprCFfiLayout {
    fields: Vec<(String, String, usize)>, // (name, ty, bit_offset)
}

fn compute_repr_c_u64_layout(rec: &Record) -> Option<ReprCFfiLayout> {
    if rec.repr != RecordRepr::C || rec.fields.is_empty() {
        return None;
    }
    let mut byte_off = 0usize;
    let mut max_align = 1usize;
    let mut fields = Vec::new();
    for (fname, fty) in &rec.fields {
        let (sz, al) = match fty.trim() {
            "i8" | "u8" | "bool" => (1, 1),
            "i16" | "u16" => (2, 2),
            "i32" | "u32" => (4, 4),
            "i64" | "u64" => (8, 8),
            _ => return None,
        };
        byte_off = (byte_off + al - 1) & !(al - 1);
        max_align = max_align.max(al);
        fields.push((fname.clone(), fty.trim().to_string(), byte_off * 8));
        byte_off += sz;
    }
    let total = (byte_off + max_align - 1) & !(max_align - 1);
    if total > 8 {
        return None;
    }
    Some(ReprCFfiLayout { fields })
}

fn lower_repr_c_ffi(program: &mut Program) -> Result<(), String> {
    let mut layouts = HashMap::<String, ReprCFfiLayout>::new();
    for r in &program.records {
        if let Some(layout) = compute_repr_c_u64_layout(r) {
            layouts.insert(r.name.clone(), layout);
        }
    }
    if layouts.is_empty() {
        return Ok(());
    }

    let mut needed_helpers = HashSet::<String>::new();
    // Map extern name -> (original param types that are repr(C) structs, original return struct if any).
    let mut extern_rewrites = HashMap::<String, (Vec<Option<String>>, Option<String>)>::new();

    for ext in &mut program.externs {
        let mut p_structs = Vec::with_capacity(ext.params.len());
        let mut touched = false;
        for (_, pt) in &mut ext.params {
            if layouts.contains_key(pt.trim()) {
                let s = pt.trim().to_string();
                needed_helpers.insert(s.clone());
                p_structs.push(Some(s));
                *pt = "u64".into();
                touched = true;
            } else {
                p_structs.push(None);
            }
        }
        let mut ret_struct = None;
        if let Some(ref mut rt) = ext.result {
            if layouts.contains_key(rt.trim()) {
                let s = rt.trim().to_string();
                needed_helpers.insert(s.clone());
                ret_struct = Some(s);
                *rt = "u64".into();
                touched = true;
            }
        }
        if touched {
            extern_rewrites.insert(ext.name.clone(), (p_structs, ret_struct));
        }
    }

    // Rewrite `#[no_mangle] pub extern "C" fn` exports taking/returning <=8-byte repr(C) structs.
    for f in &mut program.functions {
        if !f.is_extern_c { continue; }
        let mut prepend = Vec::new();
        for (pn, pt) in &mut f.params {
            if layouts.contains_key(pt.trim()) {
                let s = pt.trim().to_string();
                needed_helpers.insert(s.clone());
                let raw_name = format!("__blitz_ffi_raw_{pn}");
                prepend.push(Stmt::Let(
                    pn.clone(),
                    Some(s.clone()),
                    Expr::Call(format!("__blitz_ffi_unpack_{s}"), vec![Expr::Name(raw_name.clone())]),
                ));
                *pn = raw_name;
                *pt = "u64".into();
            }
        }
        if !prepend.is_empty() {
            prepend.append(&mut f.statements);
            f.statements = prepend;
        }
        if let Some(ref mut rt) = f.result {
            if layouts.contains_key(rt.trim()) {
                let s = rt.trim().to_string();
                needed_helpers.insert(s.clone());
                *rt = "u64".into();
                let pack_fn = format!("__blitz_ffi_pack_{s}");
                wrap_returns_in_stmts(&mut f.statements, &pack_fn);
                if let Some(tail) = f.tail.take() {
                    f.tail = Some(Expr::Call(pack_fn, vec![tail]));
                }
            }
        }
    }

    if needed_helpers.is_empty() {
        return Ok(());
    }

    // Rewrite calls to lowered `extern "C"` functions across all function bodies.
    if !extern_rewrites.is_empty() {
        for f in &mut program.functions {
            rewrite_extern_calls_stmts(&mut f.statements, &extern_rewrites);
            if let Some(tail) = f.tail.take() {
                f.tail = Some(rewrite_extern_calls_expr(tail, &extern_rewrites));
            }
        }
    }

    // Emit `$ffi_pack_<R>` and `$ffi_unpack_<R>` helpers.
    let mut sorted_helpers: Vec<String> = needed_helpers.into_iter().collect();
    sorted_helpers.sort();
    for s in sorted_helpers {
        let layout = &layouts[&s];
        let mut pack_terms = Vec::new();
        let mut unpack_fields = Vec::new();
        for (fname, fty, bit_off) in &layout.fields {
            let packed = match fty.as_str() {
                "bool" => format!("((if v.{fname} {{ 1u64 }} else {{ 0u64 }}) << {bit_off}u64)"),
                "i8" | "u8" => format!("(((v.{fname} as u8) as u64) << {bit_off}u64)"),
                "i16" | "u16" => format!("(((v.{fname} as u16) as u64) << {bit_off}u64)"),
                "i32" | "u32" => format!("(((v.{fname} as u32) as u64) << {bit_off}u64)"),
                "i64" | "u64" => format!("((v.{fname} as u64) << {bit_off}u64)"),
                _ => unreachable!(),
            };
            pack_terms.push(packed);

            let unpacked = match fty.as_str() {
                "bool" => format!("(((raw >> {bit_off}u64) & 1u64) != 0u64)"),
                "i8" => format!("(((raw >> {bit_off}u64) as u8) as i8)"),
                "u8" => format!("((raw >> {bit_off}u64) as u8)"),
                "i16" => format!("(((raw >> {bit_off}u64) as u16) as i16)"),
                "u16" => format!("((raw >> {bit_off}u64) as u16)"),
                "i32" => format!("(((raw >> {bit_off}u64) as u32) as i32)"),
                "u32" => format!("((raw >> {bit_off}u64) as u32)"),
                "i64" => format!("((raw >> {bit_off}u64) as i64)"),
                "u64" => format!("(raw >> {bit_off}u64)"),
                _ => unreachable!(),
            };
            unpack_fields.push(format!("{fname}: {unpacked}"));
        }
        let src = format!(
            "fn __blitz_ffi_pack_{s}(v: {s}) -> u64 {{ {} }}\nfn __blitz_ffi_unpack_{s}(raw: u64) -> {s} {{ {s} {{ {} }} }}\n",
            pack_terms.join(" | "),
            unpack_fields.join(", ")
        );
        let parsed = frontend::parse_program(&src)?;
        program.functions.extend(parsed.functions);
    }

    Ok(())
}

fn wrap_returns_in_stmts(stmts: &mut [Stmt], pack_fn: &str) {
    for s in stmts.iter_mut() {
        match s {
            Stmt::Return(Some(e)) => {
                let taken = std::mem::replace(e, Expr::Bool(false));
                *e = Expr::Call(pack_fn.to_string(), vec![taken]);
            }
            Stmt::If(_, a, b) => { wrap_returns_in_stmts(a, pack_fn); wrap_returns_in_stmts(b, pack_fn); }
            Stmt::While(_, b) | Stmt::LabeledWhile(_, _, b) | Stmt::ForIn(_, _, b) => {
                wrap_returns_in_stmts(b, pack_fn);
            }
            _ => {}
        }
    }
}

fn rewrite_extern_calls_stmts(
    stmts: &mut [Stmt],
    rewrites: &HashMap<String, (Vec<Option<String>>, Option<String>)>,
) {
    for s in stmts.iter_mut() {
        match s {
            Stmt::Let(_, _, e) | Stmt::LetMut(_, _, e) | Stmt::Assign(_, e)
            | Stmt::FieldAssign(_, _, e) | Stmt::DerefAssign(_, e)
            | Stmt::Expr(e) | Stmt::Return(Some(e)) => {
                let t = std::mem::replace(e, Expr::Bool(false));
                *e = rewrite_extern_calls_expr(t, rewrites);
            }
            Stmt::If(c, a, b) => {
                let tc = std::mem::replace(c, Expr::Bool(false));
                *c = rewrite_extern_calls_expr(tc, rewrites);
                rewrite_extern_calls_stmts(a, rewrites);
                rewrite_extern_calls_stmts(b, rewrites);
            }
            Stmt::While(c, b) | Stmt::LabeledWhile(_, c, b) => {
                let tc = std::mem::replace(c, Expr::Bool(false));
                *c = rewrite_extern_calls_expr(tc, rewrites);
                rewrite_extern_calls_stmts(b, rewrites);
            }
            Stmt::ForIn(_, _, b) => {
                rewrite_extern_calls_stmts(b, rewrites);
            }
            _ => {}
        }
    }
}

fn rewrite_extern_calls_expr(
    e: Expr,
    rewrites: &HashMap<String, (Vec<Option<String>>, Option<String>)>,
) -> Expr {
    match e {
        Expr::Call(name, args) => {
            let mut new_args: Vec<Expr> = args.into_iter().map(|a| rewrite_extern_calls_expr(a, rewrites)).collect();
            if let Some((p_structs, ret_struct)) = rewrites.get(&name) {
                for (a, ps) in new_args.iter_mut().zip(p_structs.iter()) {
                    if let Some(s) = ps {
                        let taken = std::mem::replace(a, Expr::Bool(false));
                        *a = Expr::Call(format!("__blitz_ffi_pack_{s}"), vec![taken]);
                    }
                }
                let call = Expr::Call(name, new_args);
                if let Some(rs) = ret_struct {
                    Expr::Call(format!("__blitz_ffi_unpack_{rs}"), vec![call])
                } else {
                    call
                }
            } else {
                Expr::Call(name, new_args)
            }
        }
        Expr::Binary(op, a, b) => Expr::Binary(op, Box::new(rewrite_extern_calls_expr(*a, rewrites)), Box::new(rewrite_extern_calls_expr(*b, rewrites))),
        Expr::Compare(op, a, b) => Expr::Compare(op, Box::new(rewrite_extern_calls_expr(*a, rewrites)), Box::new(rewrite_extern_calls_expr(*b, rewrites))),
        Expr::Logical(op, a, b) => Expr::Logical(op, Box::new(rewrite_extern_calls_expr(*a, rewrites)), Box::new(rewrite_extern_calls_expr(*b, rewrites))),
        Expr::If(c, a, b) => Expr::If(
            Box::new(rewrite_extern_calls_expr(*c, rewrites)),
            Box::new(rewrite_extern_calls_expr(*a, rewrites)),
            Box::new(rewrite_extern_calls_expr(*b, rewrites)),
        ),
        Expr::MethodCall(r, m, args) => Expr::MethodCall(
            Box::new(rewrite_extern_calls_expr(*r, rewrites)),
            m,
            args.into_iter().map(|a| rewrite_extern_calls_expr(a, rewrites)).collect(),
        ),
        Expr::Cast(inner, t) => Expr::Cast(Box::new(rewrite_extern_calls_expr(*inner, rewrites)), t),
        Expr::Neg(inner) => Expr::Neg(Box::new(rewrite_extern_calls_expr(*inner, rewrites))),
        Expr::Not(inner) => Expr::Not(Box::new(rewrite_extern_calls_expr(*inner, rewrites))),
        other => other,
    }
}
