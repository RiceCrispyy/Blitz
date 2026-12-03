fn twice(x: i32) -> i32 { x * 2 }
fn nested(x: i32) -> i32 { twice(x) + twice(x + 1) }
fn main() -> i32 { nested(10) }
