struct Label {
    width: i32,
    height: i32,
    quantity: i32,
}
fn main() -> i32 {
    let label = Label { width: 4, height: 6, quantity: 3 };
    label.width * label.height * label.quantity
}
