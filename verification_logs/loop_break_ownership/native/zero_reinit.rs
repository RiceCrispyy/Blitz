fn run()->i32{let mut b=Box::new(19i32);let n=0;while n<0{drop(b);break;}b=Box::new(42i32);*b}
fn main()->i32{run()}
