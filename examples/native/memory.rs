struct Label { width: i32, height: i32, quantity: i32 }
fn main() -> i32 {
    let mut label = Label { width: 4, height: 6, quantity: 3 };
    label.quantity = 5;
    let values = [10, 20, 30, 40];
    let mut i = 0;
    let mut total = 0;
    while i < 4 { total = total + values[i]; i = i + 1; }
    label.width * label.height * label.quantity + total
}
