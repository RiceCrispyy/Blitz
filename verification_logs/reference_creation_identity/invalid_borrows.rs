fn main() -> i32 { let mut x = 20; let a = &mut x; let b = &mut x; *a + *b }
