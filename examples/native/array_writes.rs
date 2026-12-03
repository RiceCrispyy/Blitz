fn main() -> i32 {
    let mut values = [10, 20, 30, 40];
    let mut i = 0;
    while i < 4 {
        values[i] = values[i] * 2;
        i = i + 1;
    }
    values[0] + values[1] + values[2] + values[3]
}
