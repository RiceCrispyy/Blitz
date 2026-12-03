fn main() -> i32 {
    let mut i = 0;
    let mut total = 0;
    while i < 4 {
        i = i + 1;
        while true {
            total = total + 2;
            break;
        }
        continue;
    }
    total
}
