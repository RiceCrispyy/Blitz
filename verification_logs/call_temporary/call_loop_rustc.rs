fn take(x:&i32)->i32{*x}
fn run()->i32{
    let x=21;
    let y=21;
    let r=&x;
    let mut i=0;
    let mut total=0;
    while i<2 {
        let z=&*r;
        let mut j=0;
        while j<2 {
            total+=take(&*z)+take(&y);
            j+=1;
        }
        i+=1;
    }
    if total==168 {42}else{1}
}
fn main(){std::process::exit(run());}
