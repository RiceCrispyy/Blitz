//! Compile-time 128-bit integer expressions. Runtime wide storage is not yet supported.
use crate::frontend::{Expr, Stmt, Program};
#[derive(Clone, Copy)]
struct Wide { bits: u128, signed: bool }
fn value(e: &Expr) -> Result<Option<Wide>, String> {
    use Expr::*;
    let literal = |s: &str, negative: bool| -> Result<Option<Wide>, String> {
        let (s,signed)=if let Some(s)=s.strip_suffix("i128"){(s,true)}else if let Some(s)=s.strip_suffix("u128"){(s,false)}else{return Ok(None)};
        let (s,radix)=if let Some(s)=s.strip_prefix("0x"){(s,16)}else if let Some(s)=s.strip_prefix("0b"){(s,2)}else if let Some(s)=s.strip_prefix("0o"){(s,8)}else{(s,10)};
        let bits=u128::from_str_radix(&s.replace('_',""),radix).map_err(|_|"invalid 128-bit literal")?;
        if negative && !signed || signed && bits > (i128::MAX as u128)+u128::from(negative){return Err("128-bit literal out of range".into())}
        Ok(Some(Wide{bits:if negative{bits.wrapping_neg()}else{bits},signed}))
    };
    match e {
        Integer(s)=>literal(s,false),
        Neg(a)=>{if let Integer(s)=a.as_ref(){if let Some(v)=literal(s,true)?{return Ok(Some(v));}} match value(a)? {Some(v) if !v.signed=>Err("cannot negate unsigned wide integer".into()),v=>Ok(v.map(|v|Wide{bits:v.bits.wrapping_neg(),..v}))}},
        Not(a)=>Ok(value(a)?.map(|v|Wide{bits:!v.bits,..v})),
        Binary(op,a,b)=>{let (Some(a),Some(b))=(value(a)?,value(b)?) else{return Ok(None)};if a.signed!=b.signed{return Err("mixed wide integer types".into())}let (x,y)=(a.bits,b.bits);let bits=match op {'+'=>x.wrapping_add(y),'-'=>x.wrapping_sub(y),'*'=>x.wrapping_mul(y),'&'=>x&y,'|'=>x|y,'^'=>x^y,'<'|'>'=>{if y>=128{return Err("invalid wide shift".into())}if *op=='<'{x<<y}else if a.signed{((x as i128)>>y) as u128}else{x>>y}},'/'|'%'=>{if a.signed{let (x,y)=(x as i128,y as i128);(if *op=='/'{x.checked_div(y)}else{x.checked_rem(y)}).ok_or("invalid wide division")? as u128}else{(if *op=='/'{x.checked_div(y)}else{x.checked_rem(y)}).ok_or("invalid wide division")?}},_=>return Err("unsupported wide operation".into())};Ok(Some(Wide{bits,..a}))},
        _=>Ok(None)
    }
}
fn expr(e:&mut Expr)->Result<(),String>{
    use Expr::*;
    match e {
        Cast(a,t)=>{if let Some(v)=value(a)?{let bits=match t.as_str(){"i8"|"u8"=>8,"i16"|"u16"=>16,"i32"|"u32"=>32,"i64"|"u64"|"usize"|"isize"=>64,_=>return Err("unsupported wide cast target".into())};let n=v.bits & ((1u128<<bits)-1);*e=Cast(Box::new(Integer(format!("{n}u64"))),t.clone());return Ok(())}expr(a)?;},
        Compare(op,a,b)=>{if let (Some(a),Some(b))=(value(a)?,value(b)?){if a.signed!=b.signed{return Err("mixed wide comparison types".into())}let o=if a.signed{(a.bits as i128).cmp(&(b.bits as i128))}else{a.bits.cmp(&b.bits)};*e=Bool(match op.as_str(){"=="=>o.is_eq(),"!="=>!o.is_eq(),"<"=>o.is_lt(),">"=>o.is_gt(),"<="=>!o.is_gt(),">="=>!o.is_lt(),_=>return Err("invalid comparison".into())});return Ok(())}expr(a)?;expr(b)?;},
        Binary(_,a,b)|Logical(_,a,b)=>{expr(a)?;expr(b)?;},If(a,b,c)=>{expr(a)?;expr(b)?;expr(c)?;},Neg(a)|Not(a)|Repeat(a,_)=>expr(a)?,Array(v)|Call(_,v)|Index(_,v)=>{for a in v{expr(a)?;}},Record(_,v)=>{for (_,a) in v{expr(a)?;}},_=>{}
    } Ok(())
}
fn stmt(s:&mut Stmt)->Result<(),String>{use Stmt::*;match s{Let(_,_,e)|LetMut(_,_,e)|Assign(_,e)|DerefAssign(_,e)|FieldAssign(_,_,e)|Expr(e)|Return(Some(e))=>expr(e)?,Compound(a,_,b)=>{expr(a)?;expr(b)?;},IndexAssign(_,v,e)=>{for a in v{expr(a)?;}expr(e)?;},While(e,v)=>{expr(e)?;for s in v{stmt(s)?;}},If(e,a,b)=>{expr(e)?;for s in a.iter_mut().chain(b){stmt(s)?;}},_=>{}}Ok(())}
pub fn fold(p:&mut Program)->Result<(),String>{for f in &mut p.functions{for s in &mut f.statements{stmt(s)?;}if let Some(e)=&mut f.tail{expr(e)?;}}Ok(())}
