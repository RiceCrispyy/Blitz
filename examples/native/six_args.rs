// Tests the x86-64 System V register argument convention (EDI, ESI, EDX, ECX, R8D, R9D).
fn sum_six(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) -> i32 {
    a + b + c + d + e + f
}
fn main() -> i32 { sum_six(1, 2, 3, 4, 5, 6) }
