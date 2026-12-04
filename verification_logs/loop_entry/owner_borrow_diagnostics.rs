fn main()->i32 { let mut a=Box::new(19i32);let c=Box::new(23i32);let r=&*c;let mut n=0;while n<3{if n==0{drop(a);a=Box::new(19i32);}let x=*r;n+=1;}*a+*r }
