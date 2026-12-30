// Blitz independent native compiler showcase:
// Compiles directly to a zero-linker native executable (Windows PE64 or Linux ELF)
// with: `blitz --fast examples/native/showcase.rs` or `blitz bench examples/native/showcase.rs`

pub enum Mode {
    Add,
    Scale,
}

pub struct Vec2 {
    pub x: i32,
    pub y: i32,
}

impl Vec2 {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x: x, y: y }
    }

    pub fn apply(&mut self, mode: Mode, k: i32) {
        match mode {
            Mode::Add => {
                self.x += k;
                self.y += k;
            }
            Mode::Scale => {
                self.x *= k;
                self.y *= k;
            }
        }
    }

    pub fn sum(&self) -> i32 {
        self.x + self.y
    }
}

fn main() {
    let mut v = Vec2::new(2, 3);
    for step in 1..=3 {
        v.apply(Mode::Add, step);
    }
    v.apply(Mode::Scale, 2);
    let total = v.sum();
    println!("Blitz native Vec2 result = {} (expected 34)", total);
}
