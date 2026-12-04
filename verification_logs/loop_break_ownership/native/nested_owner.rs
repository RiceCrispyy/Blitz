fn run()->i32{let a=Box::new(19i32);let b=Box::new(42i32);while true{while true{drop(a);break;}break;}*b}
fn main()->i32{run()}
