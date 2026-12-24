fn main() -> i32 {
    let mut a = [1, 2, 3];
    let mut i = 0;
    while i < 3 {
        a[i] = a[i] * 7;
        i = i + 1;
    }
    a[0] + a[1] + a[2]
}
