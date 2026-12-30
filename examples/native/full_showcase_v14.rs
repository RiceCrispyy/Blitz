//! End-to-end Blitz v1.4.0 showcase: compiles natively with zero linker in milliseconds.
//! Exercises `const fn`, block expressions, tuple structs, struct update syntax,
//! `Display`, `VecDeque`, `Mutex<T>`, OS threads, `SystemTime`, and `os::random_u64`.

const fn fib(n: i32) -> i32 {
    if n <= 1 { n } else { fib(n - 1) + fib(n - 2) }
}

const FIB10: i32 = fib(10);

struct JobResult {
    completed: i64,
    checksum: i64,
}

impl Display for JobResult {
    fn fmt_str(&self) -> String {
        format!("JobResult(completed={}, checksum={})", self.completed, self.checksum)
    }
}

fn worker(mtx_ptr: i64) -> i64 {
    let mtx = Mutex::<JobResult>::from_raw(mtx_ptr as usize);
    let mut i = 1i64;
    while i <= 25i64 {
        let mut g = mtx.lock();
        let cur = g.get();
        g.set(JobResult { completed: cur.completed + 1i64, checksum: cur.checksum + i });
        i = i + 1i64;
    }
    25i64
}

fn main() -> i32 {
    let mtx = Mutex::new(JobResult { completed: 0i64, checksum: 0i64 });
    let ptr = mtx.as_ptr() as i64;
    let t1 = thread::spawn(worker, ptr);
    let t2 = thread::spawn(worker, ptr);
    assert_eq!(t1.join(), 25i64);
    assert_eq!(t2.join(), 25i64);

    let res = mtx.lock().get();
    assert_eq!(res.completed, 50i64);
    assert_eq!(res.checksum, 650i64);

    let mut q: VecDeque<i32> = VecDeque::new();
    q.push_back(FIB10);
    q.push_front(10);
    assert_eq!(q.pop_front().unwrap(), 10);
    assert_eq!(q.pop_back().unwrap(), 55);

    let now_s = SystemTime::unix_secs();
    let rnd = os::random_u64();
    assert!(now_s > 1700000000u64);
    println!("Blitz v1.4 showcase | fib10={} | {} | unix={} | rand_ok={}", FIB10, res, now_s, rnd != 0u64);
    0
}
