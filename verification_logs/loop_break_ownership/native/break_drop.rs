fn run()->i32{let b=Box::new(19i32);while true{drop(b);break;}42}
fn main()->i32{run()}
