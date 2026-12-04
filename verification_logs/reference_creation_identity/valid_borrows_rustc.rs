fn compute() -> i32 { let x = 20; let a = &x; let y = 22; let b = &y; *a + *b }

fn main() { std::process::exit(compute()); }
