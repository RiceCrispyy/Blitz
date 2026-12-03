fn main() -> i32 {
    let mut i = 0;
    let mut sum = 0;
    while i < 10 {
        i = i + 1;
        if i == 3 { continue; }
        if i > 6 { break; }
        sum = sum + i;
    }
    sum
}
