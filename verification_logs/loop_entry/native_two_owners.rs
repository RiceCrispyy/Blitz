fn main()->i32 {
    let mut a=Box::new(19i32);
    let mut b=Box::new(23i32);
    let mut n=0;
    while n<3 {
        if n==0 { drop(a); a=Box::new(20i32); }
        if n==1 { drop(b); b=Box::new(22i32); }
        n+=1;
    }
    *a+*b
}
