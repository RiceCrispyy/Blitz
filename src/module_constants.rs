//! Module constant evaluation, before local inference and machine-code lowering.
use crate::frontend::{Expr,Function,Stmt,Program};
use std::collections::{HashMap,HashSet};

fn bounds(t:&str)->Option<(i128,i128)> {
    let (signed,bits)=match t {"i8"=>(true,8),"u8"=>(false,8),"i16"=>(true,16),"u16"=>(false,16),"i32"=>(true,32),"u32"=>(false,32),"i64"|"isize"=>(true,64),"u64"|"usize"=>(false,64),_=>return None};
    Some(if signed {(-(1i128<<(bits-1)),(1i128<<(bits-1))-1)}else{(0,(1i128<<bits)-1)})
}
fn checked(n:i128,t:&str)->Result<i128,String>{let (lo,hi)=bounds(t).ok_or("unsupported constant type")?;if n<lo||n>hi{Err(format!("constant overflow for {t}"))}else{Ok(n)}}
fn magnitude(s:&str,t:&str)->Result<i128,String>{
    let s=s.strip_suffix(t).unwrap_or(s).replace('_',"");
    let (digits,radix)=if let Some(d)=s.strip_prefix("0x"){(d,16)}else if let Some(d)=s.strip_prefix("0o"){(d,8)}else if let Some(d)=s.strip_prefix("0b"){(d,2)}else{(s.as_str(),10)};
    i128::from_str_radix(digits,radix).map_err(|_|"invalid constant integer or mismatched suffix".into())
}
struct Evaluator { defs:HashMap<String,(String,Expr)>, values:HashMap<String,Expr>, active:HashSet<String>, static_names:HashSet<String>, fns:HashMap<String,Function> }
impl Evaluator {
    fn get(&mut self,n:&str)->Result<Expr,String>{
        if self.static_names.contains(n){return Err(format!("static storage {n} cannot be used as a constant initializer"));}
        if let Some(v)=self.values.get(n){return Ok(v.clone());}
        if !self.active.insert(n.into()){return Err(format!("cyclic constant {n}"));}
        if self.active.len()>128{return Err("constant dependency depth limit".into());}
        let (t,e)=self.defs.get(n).cloned().ok_or_else(||format!("unknown constant {n}"))?;
        let result=if matches!(t.as_str(),"f32"|"f64"){let v=self.float(&e,&t)?;let lit=|x:f64|Expr::Integer(format!("{:e}{t}",x));if v.is_nan(){Expr::Binary('/',Box::new(lit(0.0)),Box::new(lit(0.0)))}else if v.is_infinite(){let a=lit(1.0);let a=if v.is_sign_negative(){Expr::Neg(Box::new(a))}else{a};Expr::Binary('/',Box::new(a),Box::new(lit(0.0)))}else if v.is_sign_negative(){Expr::Neg(Box::new(lit(-v)))}else{lit(v)}}else if t=="bool"{Expr::Bool(self.boolean(&e)?)}else if t=="i128"||t=="u128"{let v=self.wide(&e,&t)?;if t=="i128"&&(v as i128)<0{Expr::Neg(Box::new(Expr::Integer(format!("{}{t}",(v as i128).unsigned_abs()))))}else{Expr::Integer(format!("{v}{t}"))}}else{let v=self.integer(&e,&t)?;if v<0{Expr::Neg(Box::new(Expr::Integer(format!("{}{t}",-v))))}else{Expr::Integer(format!("{v}{t}"))}};
        self.active.remove(n);self.values.insert(n.into(),result.clone());Ok(result)
    }
    // Wide constants must use checked arithmetic, unlike runtime wrapping operations.
    fn wide(&mut self,e:&Expr,t:&str)->Result<u128,String>{
        let signed=t=="i128";
        let literal=|s:&str|->Result<u128,String>{
            let s=s.strip_suffix(t).unwrap_or(s).replace('_',"");
            let (d,r)=if let Some(d)=s.strip_prefix("0x"){(d,16)}else if let Some(d)=s.strip_prefix("0o"){(d,8)}else if let Some(d)=s.strip_prefix("0b"){(d,2)}else{(s.as_str(),10)};
            u128::from_str_radix(d,r).map_err(|_|"invalid wide constant literal or mismatched suffix".into())
        };
        match e {
            Expr::Integer(s)=>{let v=literal(s)?;if signed&&v>i128::MAX as u128{return Err("wide constant overflow".into());}Ok(v)},
            Expr::Name(n)=>{if self.defs.get(n).map(|d|d.0.as_str())!=Some(t){return Err("constant type mismatch".into());}let e=self.get(n)?;self.wide(&e,t)},
            Expr::Neg(a)=>{if !signed{return Err("unsigned constant negation".into());}if let Expr::Integer(s)=a.as_ref(){let v=literal(s)?;if v>(1u128<<127){return Err("wide constant overflow".into());}return Ok(v.wrapping_neg());}let v=self.wide(a,t)? as i128;v.checked_neg().map(|v|v as u128).ok_or("wide constant overflow".into())},
            Expr::Not(a)=>Ok(!self.wide(a,t)?),
            Expr::Binary(op,a,b)=>{let a=self.wide(a,t)?;let b=self.wide(b,t)?;
                let result=if signed {let (x,y)=(a as i128,b as i128);match op {'+'=>x.checked_add(y),'-'=>x.checked_sub(y),'*'=>x.checked_mul(y),'/'=>x.checked_div(y),'%'=>x.checked_rem(y),'&'=>Some(x&y),'|'=>Some(x|y),'^'=>Some(x^y),_=>return Err("unsupported wide constant operator".into())}.map(|v|v as u128)}else{match op {'+'=>a.checked_add(b),'-'=>a.checked_sub(b),'*'=>a.checked_mul(b),'/'=>a.checked_div(b),'%'=>a.checked_rem(b),'&'=>Some(a&b),'|'=>Some(a|b),'^'=>Some(a^b),_=>return Err("unsupported wide constant operator".into())}};
                result.ok_or("wide constant overflow or division by zero".into())},
            _=>Err("unsupported wide constant initializer".into())
        }
    }
    fn float(&mut self,e:&Expr,t:&str)->Result<f64,String>{
        let narrow=t=="f32";
        let v=match e {
            Expr::Integer(s)=>{let text=s.strip_suffix(t).unwrap_or(s);if !text.contains('.')&&!text.contains('e')&&!text.contains('E')&&text==s{return Err("expected floating constant literal".into());}let text=text.replace('_',"");if narrow{text.parse::<f32>().map_err(|_|"invalid f32 constant")? as f64}else{text.parse::<f64>().map_err(|_|"invalid f64 constant")?}},
            Expr::Name(n)=>{if self.defs.get(n).map(|d|d.0.as_str())!=Some(t){return Err("constant type mismatch".into());}let e=self.get(n)?;return self.float(&e,t);},
            Expr::Neg(a)=>-self.float(a,t)?,
            Expr::Binary(op,a,b)=>{let a=self.float(a,t)?;let b=self.float(b,t)?;macro_rules! calc{($a:expr,$b:expr)=>{match op {'+'=>$a+$b,'-'=>$a-$b,'*'=>$a*$b,'/'=>$a/$b,'%'=>$a%$b,_=>return Err("unsupported floating constant operator".into())}}}if narrow{calc!(a as f32,b as f32) as f64}else{calc!(a,b)}},
            _=>return Err("unsupported floating constant initializer".into())
        };Ok(v)
    }
    fn eval_const_expr(&mut self, e: &Expr, t: &str, locals: &HashMap<String, i128>, steps: &mut usize) -> Result<i128, String> {
        *steps += 1;
        if *steps > 10_000 { return Err("const fn evaluation step limit exceeded".into()); }
        match e {
            Expr::Integer(s) => magnitude(s, t),
            Expr::Bool(b) => Ok(i128::from(*b)),
            Expr::Name(n) => {
                if let Some(&v) = locals.get(n) { return Ok(v); }
                let val = self.get(n)?;
                self.integer(&val, t)
            }
            Expr::Neg(a) => self.eval_const_expr(a, t, locals, steps)?.checked_neg().ok_or("const fn overflow".into()),
            Expr::Not(a) => {
                let v = self.eval_const_expr(a, t, locals, steps)?;
                Ok(if v == 0 { 1 } else { 0 })
            }
            Expr::Cast(a, _) => self.eval_const_expr(a, t, locals, steps),
            Expr::Binary(op, a, b) => {
                let x = self.eval_const_expr(a, t, locals, steps)?;
                let y = self.eval_const_expr(b, t, locals, steps)?;
                match op {
                    '+' => x.checked_add(y),
                    '-' => x.checked_sub(y),
                    '*' => x.checked_mul(y),
                    '/' => x.checked_div(y),
                    '%' => x.checked_rem(y),
                    '&' => Some(x & y),
                    '|' => Some(x | y),
                    '^' => Some(x ^ y),
                    '<' => u32::try_from(y).ok().and_then(|s| x.checked_shl(s)),
                    '>' => u32::try_from(y).ok().and_then(|s| x.checked_shr(s)),
                    _ => return Err("unsupported const fn binary operator".into()),
                }.ok_or("const fn arithmetic overflow or division by zero".into())
            }
            Expr::Compare(op, a, b) => {
                let x = self.eval_const_expr(a, t, locals, steps)?;
                let y = self.eval_const_expr(b, t, locals, steps)?;
                let r = match op.as_str() {
                    "==" => x == y, "!=" => x != y, "<" => x < y, "<=" => x <= y, ">" => x > y, ">=" => x >= y,
                    _ => return Err("unsupported const fn comparison".into()),
                };
                Ok(i128::from(r))
            }
            Expr::Logical(op, a, b) => {
                let x = self.eval_const_expr(a, t, locals, steps)? != 0;
                if op == "&&" {
                    if !x { Ok(0) } else { Ok(i128::from(self.eval_const_expr(b, t, locals, steps)? != 0)) }
                } else if op == "||" {
                    if x { Ok(1) } else { Ok(i128::from(self.eval_const_expr(b, t, locals, steps)? != 0)) }
                } else {
                    Err("unsupported const fn logical operator".into())
                }
            }
            Expr::If(c, a, b) => {
                if self.eval_const_expr(c, t, locals, steps)? != 0 {
                    self.eval_const_expr(a, t, locals, steps)
                } else {
                    self.eval_const_expr(b, t, locals, steps)
                }
            }
            Expr::Call(fname, args) => {
                let mut evaled = Vec::with_capacity(args.len());
                for a in args { evaled.push(self.eval_const_expr(a, t, locals, steps)?); }
                self.call_const_fn(fname, &evaled, t, steps)
            }
            _ => Err("unsupported expression in const fn evaluation".into()),
        }
    }
    fn eval_const_stmts(&mut self, stmts: &[Stmt], t: &str, locals: &mut HashMap<String, i128>, steps: &mut usize) -> Result<Option<i128>, String> {
        for st in stmts {
            *steps += 1;
            if *steps > 10_000 { return Err("const fn evaluation step limit exceeded".into()); }
            match st {
                Stmt::Let(n, _, e) | Stmt::LetMut(n, _, e) => {
                    let v = self.eval_const_expr(e, t, locals, steps)?;
                    locals.insert(n.clone(), v);
                }
                Stmt::Assign(n, e) => {
                    let v = self.eval_const_expr(e, t, locals, steps)?;
                    locals.insert(n.clone(), v);
                }
                Stmt::Compound(Expr::Name(n), op, e) => {
                    let cur = *locals.get(n).ok_or("unknown local in const fn")?;
                    let rhs = self.eval_const_expr(e, t, locals, steps)?;
                    let nv = match op {
                        '+' => cur.checked_add(rhs), '-' => cur.checked_sub(rhs), '*' => cur.checked_mul(rhs),
                        '/' => cur.checked_div(rhs), '%' => cur.checked_rem(rhs),
                        '&' => Some(cur & rhs), '|' => Some(cur | rhs), '^' => Some(cur ^ rhs),
                        _ => None,
                    }.ok_or("const fn compound arithmetic overflow")?;
                    locals.insert(n.clone(), nv);
                }
                Stmt::If(c, yes, no) => {
                    let branch = if self.eval_const_expr(c, t, locals, steps)? != 0 { yes } else { no };
                    if let Some(rv) = self.eval_const_stmts(branch, t, locals, steps)? { return Ok(Some(rv)); }
                }
                Stmt::While(c, body) => {
                    while self.eval_const_expr(c, t, locals, steps)? != 0 {
                        if let Some(rv) = self.eval_const_stmts(body, t, locals, steps)? { return Ok(Some(rv)); }
                    }
                }
                Stmt::Return(Some(e)) => return Ok(Some(self.eval_const_expr(e, t, locals, steps)?)),
                Stmt::Expr(e) => { let _ = self.eval_const_expr(e, t, locals, steps)?; }
                _ => return Err("unsupported statement in const fn evaluation".into()),
            }
        }
        Ok(None)
    }
    fn call_const_fn(&mut self, fname: &str, args: &[i128], t: &str, steps: &mut usize) -> Result<i128, String> {
        let f = self.fns.get(fname).cloned().ok_or_else(|| format!("unknown const fn '{fname}'"))?;
        if f.params.len() != args.len() {
            return Err(format!("const fn '{fname}' expects {} argument(s), got {}", f.params.len(), args.len()));
        }
        let mut locals = HashMap::new();
        for ((pn, _), &val) in f.params.iter().zip(args.iter()) {
            locals.insert(pn.clone(), val);
        }
        if let Some(rv) = self.eval_const_stmts(&f.statements, t, &mut locals, steps)? {
            return Ok(rv);
        }
        if let Some(ref tail) = f.tail {
            return self.eval_const_expr(tail, t, &locals, steps);
        }
        Err(format!("const fn '{fname}' did not return a value"))
    }
    fn integer(&mut self,e:&Expr,t:&str)->Result<i128,String>{
        let v=match e {
            Expr::Integer(s)=>magnitude(s,t)?,
            Expr::Name(n)=>{if self.defs.get(n).map(|d|d.0.as_str())!=Some(t){return Err("constant type mismatch".into());}let e=self.get(n)?;return self.integer(&e,t);},
            Expr::Neg(a)=>{if bounds(t).is_none_or(|(lo,_)|lo==0){return Err("unsigned constant negation".into());}let v=if let Expr::Integer(s)=a.as_ref(){magnitude(s,t)?}else{self.integer(a,t)?};v.checked_neg().ok_or("constant overflow")?},
            Expr::Binary(op,a,b)=>{let a=self.integer(a,t)?;let b=self.integer(b,t)?;match op {'+'=>a.checked_add(b),'-'=>a.checked_sub(b),'*'=>a.checked_mul(b),'/'=>a.checked_div(b),'%'=>{if b== -1 && a==bounds(t).unwrap().0{return Err("constant remainder overflow".into());}a.checked_rem(b)},'&'=>Some(a&b),'|'=>Some(a|b),'^'=>Some(a^b),_=>return Err("unsupported constant operator".into())}.ok_or("constant arithmetic overflow or division by zero")?},
            Expr::Call(fname, args) => {
                let mut evaled = Vec::with_capacity(args.len());
                for a in args { evaled.push(self.integer(a, t)?); }
                let mut steps = 0usize;
                self.call_const_fn(fname, &evaled, t, &mut steps)?
            }
            Expr::If(..) => {
                let mut steps = 0usize;
                self.eval_const_expr(e, t, &HashMap::new(), &mut steps)?
            }
            _=>return Err("unsupported integer constant initializer".into())
        };checked(v,t)
    }
    fn boolean(&mut self,e:&Expr)->Result<bool,String>{match e{Expr::Bool(v)=>Ok(*v),Expr::Name(n)=>match self.get(n)?{Expr::Bool(v)=>Ok(v),_=>Err("constant type mismatch".into())},Expr::Not(a)=>Ok(!self.boolean(a)?),Expr::Logical(op,a,b)=>{let a=self.boolean(a)?;let b=self.boolean(b)?;match op.as_str(){"&&"=>Ok(a&&b),"||"=>Ok(a||b),_=>Err("unsupported constant logical operator".into())}},_=>Err("unsupported boolean constant initializer".into())}}
}
fn expr(e:&mut Expr,values:&HashMap<String,Expr>,locals:&HashSet<String>){use Expr::*;match e{
    Name(n) if !locals.contains(n)=>{if let Some(v)=values.get(n){*e=v.clone();}},
    Binary(_,a,b)|Logical(_,a,b)|Compare(_,a,b)=>{expr(a,values,locals);expr(b,values,locals);},If(a,b,c)=>{expr(a,values,locals);expr(b,values,locals);expr(c,values,locals);},Neg(a)|Not(a)|Cast(a,_)|Repeat(a,_)=>expr(a,values,locals),Array(v)|Call(_,v)|Index(_,v)=>{for a in v{expr(a,values,locals);}},Record(_,v)=>{for (_,a) in v{expr(a,values,locals);}},_=>{}}}
fn block(stmts:&mut [Stmt],values:&HashMap<String,Expr>,locals:&mut HashSet<String>){use Stmt::*;for s in stmts{match s{
    Let(n,_,e)|LetMut(n,_,e)=>{expr(e,values,locals);locals.insert(n.clone());},Assign(_,e)|DerefAssign(_,e)|FieldAssign(_,_,e)|Expr(e)|Return(Some(e))=>expr(e,values,locals),Compound(_,_,b)=>expr(b,values,locals),IndexAssign(_,v,e)=>{for a in v{expr(a,values,locals);}expr(e,values,locals);},While(e,v)=>{expr(e,values,locals);block(v,values,&mut locals.clone());},If(e,a,b)=>{expr(e,values,locals);block(a,values,&mut locals.clone());block(b,values,&mut locals.clone());},Print{args,..}=>{for a in args{expr(a,values,locals);}},_=>{}}}}
// Serialize constant aggregate initializers in the same eight-byte-per-element
// order used by Blitz's aggregate calling convention. Nested arrays are row-major.
fn static_words(ev:&mut Evaluator,e:&Expr,t:&str,records:&HashMap<String,Vec<(String,String)>>)->Result<Vec<u64>,String>{
    if let Some(inner)=t.strip_prefix('[').and_then(|s|s.strip_suffix(']')) {
        let (element,length)=inner.rsplit_once(';').ok_or("invalid static array annotation")?;
        let length=length.parse::<usize>().map_err(|_|"invalid static array length")?;
        if length==0 || length>256{return Err("invalid static array length".into());}
        let elements=match e {
            Expr::Array(v) if v.len()==length=>v.clone(),
            Expr::Repeat(v,n) if *n==length=>vec![v.as_ref().clone();length],
            _=>return Err("static array initializer shape mismatch".into()),
        };
        let mut data=Vec::new();for item in &elements{data.extend(static_words(ev,item,element,records)?);}
        if data.len()>256{return Err("static aggregate exceeds 256 slots".into());}
        return Ok(data);
    }
    if let Some(layout)=records.get(t){
        let Expr::Record(name,fields)=e else{return Err("expected static record initializer".into())};
        if name!=t||layout.len()!=fields.len(){return Err("static record initializer type mismatch".into());}
        let mut data=Vec::new();for (field,ty) in layout{
            let expr=fields.iter().find(|(n,_)|n==field).map(|(_,e)|e).ok_or("missing static record field")?;
            if fields.iter().filter(|(n,_)|n==field).count()!=1{return Err("duplicate static record field".into());}
            data.extend(static_words(ev,expr,ty,records)?);
        }
        if data.len()>256{return Err("static aggregate exceeds 256 slots".into());}
        return Ok(data);
    }
    if t=="i128"||t=="u128"{let bits=ev.wide(e,t)?;return Ok(vec![bits as u64,(bits>>64) as u64]);}
    let bits=match t{"bool"=>ev.boolean(e)? as u64,"f32"=>(ev.float(e,t)? as f32).to_bits() as u64,"f64"=>ev.float(e,t)?.to_bits(),_=>ev.integer(e,t)? as u64};
    Ok(vec![bits])
}
/// Persistent data uses little-endian eight-byte slots; wide scalars use two slots.
#[derive(Clone,Debug)]
pub struct StaticData { pub ty:String, pub words:Vec<u64>, pub align:usize }
pub fn expand(p:&mut Program)->Result<HashMap<String,StaticData>,String>{
    let fns_map: HashMap<String, Function> = p.functions.iter().map(|f| (f.name.clone(), f.clone())).collect();
    let mut ev=Evaluator{defs:HashMap::new(),values:HashMap::new(),active:HashSet::new(),static_names:p.statics.iter().cloned().collect(),fns:fns_map};
    for (n,t,e) in &p.constants{if p.functions.iter().any(|f|f.name==*n)||ev.defs.insert(n.clone(),(t.clone(),e.clone())).is_some(){return Err(format!("duplicate module value {n}"));}}
    // Static objects must remain addressable storage, not be substituted with constants.
    // Evaluate only ordinary constants for expression substitution.
    let static_names:HashSet<String>=p.statics.iter().cloned().collect();
    for n in ev.defs.keys().cloned().collect::<Vec<_>>(){if !static_names.contains(&n){ev.get(&n)?;}}
    let records:HashMap<String,Vec<(String,String)>>=p.records.iter().map(|r|{
        let mut fields=r.fields.clone();fields.sort_by(|a,b|a.0.cmp(&b.0));(r.name.clone(),fields)
    }).collect();
    let mut statics=HashMap::new();
    for n in &p.statics {
        let (t,e)=ev.defs[n].clone();
        let words=static_words(&mut ev,&e,&t,&records)?;
        let align=if t=="i128"||t=="u128"{16}else{8};
        statics.insert(n.clone(),StaticData{ty:t,words,align});
    }
    for f in &mut p.functions{let mut locals=f.params.iter().map(|(n,_)|n.clone()).collect();block(&mut f.statements,&ev.values,&mut locals);if let Some(e)=&mut f.tail{expr(e,&ev.values,&locals);}}
    Ok(statics)
}
