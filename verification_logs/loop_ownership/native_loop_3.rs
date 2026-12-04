fn run(limit:i32)->i32{let mut n=0;while n<limit{let b=Box::new(19i32);let c=Box::new(23i32);if n==0{drop(b);}else{drop(c);}n+=1;}42}
fn main()->i32{run(3)}
