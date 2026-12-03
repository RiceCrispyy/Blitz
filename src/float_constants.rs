//! Constant floating-point expressions, evaluated at the declared IEEE width.
use crate::frontend::{Expr, Stmt, Program};
#[derive(Clone, Copy, PartialEq, Eq)]
enum Width { F32, F64 }
fn literal(s:&str)->Option<(&str,Option<Width>)>{
    if s.starts_with("0x")||s.starts_with("0o")||s.starts_with("0b"){return None;}
    if let Some(s)=s.strip_suffix("f32"){Some((s,Some(Width::F32)))}
    else if let Some(s)=s.strip_suffix("f64"){Some((s,Some(Width::F64)))}
    else if s.contains('.')||s.contains('e')||s.contains('E'){if s.ends_with("usize")||s.ends_with("isize"){None}else{Some((s,None))}}else{None}
}
fn width(e:&Expr)->Result<Option<Width>,String>{use Expr::*;match e{
    Integer(s)=>Ok(literal(s).and_then(|(_,w)|w)),Neg(a)=>width(a),
    Binary(_,a,b)=>{let (a,b)=(width(a)?,width(b)?);if a.is_some()&&b.is_some()&&a!=b{return Err("mixed floating-point widths".into())}Ok(a.or(b))},_=>Ok(None)}}
fn value(e:&Expr,w:Width)->Result<Option<f64>,String>{use Expr::*;match e{
    Integer(s)=>{let Some((s,explicit))=literal(s) else{return Ok(None)};if explicit.is_some_and(|x|x!=w){return Err("mixed floating-point widths".into())}let s=s.replace('_',"");Ok(Some(match w{Width::F32=>s.parse::<f32>().map_err(|_|"invalid f32 literal")? as f64,Width::F64=>s.parse::<f64>().map_err(|_|"invalid f64 literal")?}))},
    Neg(a)=>Ok(value(a,w)?.map(|x|-x)),
    Binary(op,a,b)=>{let (Some(a),Some(b))=(value(a,w)?,value(b,w)?)else{return Ok(None)};macro_rules! calc{($a:expr,$b:expr)=>{match op {'+'=>$a+$b,'-'=>$a-$b,'*'=>$a*$b,'/'=>$a/$b,'%'=>$a%$b,_=>return Err("invalid floating-point operator".into())}}}Ok(Some(match w{Width::F32=>calc!(a as f32,b as f32) as f64,Width::F64=>calc!(a,b)}))},_=>Ok(None)}}
fn expr(e:&mut Expr)->Result<(),String>{use Expr::*;match e{
    Cast(a,t)=>{if !matches!(t.as_str(),"f32"|"f64") {if let Some(v)=value(a,width(a)?.unwrap_or(Width::F64))?{let n=match t.as_str(){"i8"=>format!("{}i8",v as i8),"i16"=>format!("{}i16",v as i16),"i32"=>format!("{}i32",v as i32),"i64"=>format!("{}i64",v as i64),"isize"=>format!("{}isize",v as i64),"u8"=>format!("{}u8",v as u8),"u16"=>format!("{}u16",v as u16),"u32"=>format!("{}u32",v as u32),"u64"=>format!("{}u64",v as u64),"usize"=>format!("{}usize",v as u64),_=>return Err("unsupported constant float cast target".into())};*e=if let Some(n)=n.strip_prefix('-'){Neg(Box::new(Integer(n.into())))}else{Integer(n)};return Ok(())}}expr(a)?;},
    Compare(op,a,b)=>{let (wa,wb)=(width(a)?,width(b)?);if wa.is_some()&&wb.is_some()&&wa!=wb{return Err("mixed floating-point widths".into())}let w=wa.or(wb).unwrap_or(Width::F64);if let (Some(a),Some(b))=(value(a,w)?,value(b,w)?){*e=Bool(match op.as_str(){"=="=>a==b,"!="=>a!=b,"<"=>a<b,"<="=>a<=b,">"=>a>b,">="=>a>=b,_=>return Err("invalid floating-point comparison".into())});return Ok(())}expr(a)?;expr(b)?;},
    Integer(_) => {},
    Binary(_,a,b)|Logical(_,a,b)=>{expr(a)?;expr(b)?;},If(a,b,c)=>{expr(a)?;expr(b)?;expr(c)?;},Neg(a)|Not(a)|Repeat(a,_)=>expr(a)?,Array(v)|Call(_,v)|Index(_,v)=>{for a in v{expr(a)?;}},Record(_,v)=>{for (_,a) in v{expr(a)?;}},_=>{}
}Ok(())}
fn stmt(s:&mut Stmt)->Result<(),String>{use Stmt::*;match s{Let(_,_,e)|LetMut(_,_,e)|Assign(_,e)|DerefAssign(_,e)|FieldAssign(_,_,e)|Expr(e)|Return(Some(e))=>expr(e)?,Compound(a,_,b)=>{expr(a)?;expr(b)?;},IndexAssign(_,v,e)=>{for a in v{expr(a)?;}expr(e)?;},While(e,v)=>{expr(e)?;for s in v{stmt(s)?;}},If(e,a,b)=>{expr(e)?;for s in a.iter_mut().chain(b){stmt(s)?;}},_=>{}}Ok(())}
pub fn fold(p:&mut Program)->Result<(),String>{for f in &mut p.functions{for s in &mut f.statements{stmt(s)?;}if let Some(e)=&mut f.tail{expr(e)?;}}Ok(())}
