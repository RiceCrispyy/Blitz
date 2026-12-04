fn run()->i32 {let mut n=0;while n<8{let b=Box::new(19i32);if n==0{drop(b);}else{}n+=1;if n==1{continue;}if n==3{break;}}42}
fn main()->i32{run()}
