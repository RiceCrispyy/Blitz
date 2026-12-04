fn compute() -> i32 { let mut x = 20; let a = &mut x; let b = &mut x; *a + *b }

fn main() { std::process::exit(compute()); }
