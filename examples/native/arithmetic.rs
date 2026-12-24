// Experimental Blitz native backend test program.
// An i32-returning `main` is currently a Blitz-only entry point convention.
fn twice(x: i32) -> i32 { x * 2 }
fn main() -> i32 { twice(7) + 3 }
