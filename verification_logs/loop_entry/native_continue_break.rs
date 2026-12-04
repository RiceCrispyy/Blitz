fn main()->i32 { let mut b=Box::new(19i32);let mut n=0;while n<3 {if n==0 {drop(b);b=Box::new(42i32);n+=1;continue;}if n==1{break;}n+=1;}*b }
