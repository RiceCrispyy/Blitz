fn run()->i32{let mut n=0;while n<3{let mut b=Box::new(19i32);if n==0{drop(b);}else{}b=Box::new(23i32);n+=1;}42}
fn main()->i32{run()}
