fn main() -> i32 {
    let mut i = 0;
    while i < 5 && !(i == 3) {
        i = i + 1;
    }
    if i == 3 || 1 / 0 == 0 { 42 } else { 0 }
}
