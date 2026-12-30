// Equality constraints for scalar locals, collected before IR emission.
struct Inference<'a> {
    parent: Vec<usize>, types: Vec<Option<Type>>,
    bindings: HashMap<String,usize>, arrays: HashMap<String,usize>, shapes: HashMap<String,usize>, structs: HashMap<String,String>, declarations: HashMap<usize,usize>,
    signatures: &'a HashMap<String,(Vec<Type>,Type)>,
    records: &'a HashMap<String,HashMap<String,Type>>,
    record_returns: &'a HashMap<String,String>,
    return_shapes: &'a HashMap<String,Vec<usize>>,
    result: Type, indices: Vec<usize>, signed: Vec<usize>, floats: Vec<usize>,
}
impl Inference<'_> {
    fn node(&mut self, ty:Option<Type>)->usize {let n=self.parent.len();self.parent.push(n);self.types.push(ty);n}
    fn root(&mut self, mut n:usize)->usize {while self.parent[n]!=n {let p=self.parent[n];self.parent[n]=self.parent[p];n=self.parent[n];}n}
    fn join(&mut self,a:usize,b:usize)->Result<(),String>{let a=self.root(a);let b=self.root(b);if a!=b {if let (Some(x),Some(y))=(self.types[a],self.types[b]) {if x!=y{return Err(format!("conflicting inferred types: {x:?} vs {y:?}"));}}self.parent[b]=a;self.types[a]=self.types[a].or(self.types[b]);}Ok(())}
    fn anchor(&mut self,a:usize,t:Type)->Result<(),String>{let b=self.node(Some(t));self.join(a,b)}
    fn expr(&mut self,e:&Expr)->Result<usize,String>{
        let n=self.node(None);
        match e {
            Expr::Borrow(s,_) if s.contains('.')=>{let (name,f)=s.strip_prefix("$raw$").unwrap_or(s).split_once('.').unwrap();if let Some(t)=self.structs.get(name).and_then(|s|self.records.get(s)).and_then(|r|r.get(f)).copied(){self.anchor(n,t)?;}},
            Expr::Borrow(s,_) if s.contains('[')=>{let (name,_)=s.strip_prefix("$raw$").unwrap_or(s).split_once('[').unwrap();if let Some(&a)=self.arrays.get(name){self.join(n,a)?;}},
            Expr::Borrow(s,_)|Expr::Deref(s)|Expr::Name(s)=>{if let Some(&b)=self.bindings.get(s.strip_prefix("$raw$").or_else(||s.strip_prefix("$unsafe$")).or_else(||s.strip_prefix("$box_deref$")).unwrap_or(s)).or_else(||self.arrays.get(s.strip_prefix("$box_deref$").unwrap_or(s))){self.join(n,b)?;}},
            Expr::Integer(s)=>{if !s.starts_with("0x")&&!s.starts_with("0b")&&!s.starts_with("0o")&&!s.ends_with("size")&&(s.contains('.')||s.contains('e')||s.contains('E')){self.floats.push(n);}for t in ["f32","f64","i8","u8","i16","u16","i32","i64","u32","u64","usize","isize"] {if s.ends_with(t){self.anchor(n,Type::parse(t)?)?;break;}}},
            Expr::Bool(_)=>self.anchor(n,Type::Bool)?,
            Expr::Neg(v)=>{let a=self.expr(v)?;self.join(n,a)?;self.signed.push(n);},
            Expr::Not(v)=>{let a=self.expr(v)?;self.join(n,a)?;},
            Expr::Binary(_,a,b)=>{let a=self.expr(a)?;let b=self.expr(b)?;self.join(n,a)?;self.join(n,b)?;},
            Expr::Compare(_,a,b)=>{let a=self.expr(a)?;let b=self.expr(b)?;self.join(a,b)?;self.anchor(n,Type::Bool)?;},
            Expr::Logical(_,a,b)=>{for v in [a,b]{let x=self.expr(v)?;self.anchor(x,Type::Bool)?;}self.anchor(n,Type::Bool)?;},
            Expr::If(c,a,b)=>{let c=self.expr(c)?;self.anchor(c,Type::Bool)?;let a=self.expr(a)?;let b=self.expr(b)?;self.join(n,a)?;self.join(n,b)?;},
            Expr::Cast(v,t)=>{self.expr(v)?;self.anchor(n,Type::parse(t)?)?;},
            Expr::Call(s,args) if s.starts_with("$deref_call$")=>{let callee=s.trim_start_matches("$deref_call$");let sig=self.signatures.get(callee).cloned();for (i,v) in args.iter().enumerate(){let a=self.expr(v)?;if let Some(t)=sig.as_ref().and_then(|s|s.0.get(i)){self.anchor(a,*t)?;}}if let Some((_,t))=sig{self.anchor(n,t)?;}},
            Expr::Call(s,args) if s=="$box_new"=>{if args.len()!=1{return Err("Box::new expects one value".into());}let a=self.expr(&args[0])?;self.join(n,a)?;},
            Expr::Call(s,args) if s.starts_with("$heap$")=>{let (params,result)=heap_signature(s).ok_or("unknown heap intrinsic")?;if args.len()!=params.len(){return Err("heap intrinsic argument count mismatch".into());}for (v,t) in args.iter().zip(params){let a=self.expr(v)?;self.anchor(a,*t)?;}self.anchor(n,result)?;},
            Expr::Call(s,args) if s=="$static_bytes"=>{self.anchor(n,Type::Usize)?;},
            Expr::Call(s,args) if s=="$addr_of"=>{for v in args{let _=self.expr(v)?;}self.anchor(n,Type::Usize)?;},
            Expr::Call(s,args) if s=="$blitz_exit"=>{if let Some(v)=args.first(){let a=self.expr(v)?;self.anchor(a,Type::I32)?;}self.anchor(n,Type::Unit)?;},
            Expr::Call(s,args) if s=="$os_file_write"=>{for v in args{let a=self.expr(v)?;self.anchor(a,Type::Usize)?;}self.anchor(n,Type::Bool)?;},
            Expr::Call(s,args) if s=="$os_file_read"=>{for v in args{let a=self.expr(v)?;self.anchor(a,Type::Usize)?;}self.anchor(n,Type::Isize)?;},
            Expr::Call(s,args) if s=="$os_get_cmdline"=>{for v in args{let a=self.expr(v)?;self.anchor(a,Type::Usize)?;}self.anchor(n,Type::Usize)?;},
            Expr::Call(s,_) if s=="$os_clock_ns"=>{self.anchor(n,Type::U64)?;},
            Expr::Call(s,args) if s=="$os_get_env"=>{for v in args{let a=self.expr(v)?;self.anchor(a,Type::Usize)?;}self.anchor(n,Type::Isize)?;},
            Expr::Call(s,args) if s=="$os_stdin_read"=>{for v in args{let a=self.expr(v)?;self.anchor(a,Type::Usize)?;}self.anchor(n,Type::Isize)?;},
            Expr::Call(s,args) if s=="$os_fs_remove" || s=="$os_fs_mkdir"=>{for v in args{let a=self.expr(v)?;self.anchor(a,Type::Usize)?;}self.anchor(n,Type::Bool)?;},
            Expr::Call(s,args) if s=="$os_exec_cmd"=>{for v in args{let a=self.expr(v)?;self.anchor(a,Type::Usize)?;}self.anchor(n,Type::I32)?;},
            Expr::Call(s,args) if s=="$os_sys_op"=>{for (i,v) in args.iter().enumerate(){let a=self.expr(v)?;self.anchor(a,if i==0{Type::I32}else{Type::Usize})?;}self.anchor(n,Type::I64)?;},
            Expr::Call(s,_) if s=="$os_fn_addr"=>{self.anchor(n,Type::Usize)?;},
            Expr::Call(s,args) if s=="$str_slice"=>{for v in args{let a=self.expr(v)?;self.anchor(a,Type::Usize)?;}}
            Expr::Call(s,args) if s.starts_with("$pointer_")=>{let a=self.expr(&args[0])?;self.join(n,a)?;let b=self.expr(&args[1])?;self.anchor(b,if s=="$pointer_offset"{Type::Isize}else{Type::Usize})?;},
            Expr::Call(s,args)=>{let sig=self.signatures.get(s).cloned();for (i,v) in args.iter().enumerate(){let a=self.expr(v)?;if let Some(t)=sig.as_ref().and_then(|s|s.0.get(i)){self.anchor(a,*t)?;}}if let Some((_,t))=sig{self.anchor(n,t)?;}},
            Expr::Record(s,fields)=>{for (f,v) in fields{let a=self.expr(v)?;if let Some(t)=self.records.get(s).and_then(|r|r.get(f)){self.anchor(a,*t)?;}}},
            Expr::Repeat(v,_)=>{let a=self.expr(v)?;self.join(n,a)?;},
            Expr::Array(items)=>{for v in items{let a=self.expr(v)?;self.join(n,a)?;}},
            Expr::Index(name,i)=>{for v in i {let idx=self.expr(v)?;self.indices.push(idx); }if let Some(&a)=self.arrays.get(name){self.join(n,a)?;}}, Expr::Field(name,f)=>{if let Some(t)=self.structs.get(name).and_then(|s|self.records.get(s)).and_then(|r|r.get(f)).copied(){self.anchor(n,t)?;}},
            Expr::StringLit(_)|Expr::Path(..)|Expr::Match(..)|Expr::Block(..)|Expr::MethodCall(..)|Expr::BorrowTemp(..)|Expr::Closure{..}|Expr::Try(..)|Expr::Format(..)=>{},
        } Ok(n)
    }
    fn record_kind(&self,e:&Expr)->Option<String>{match e{Expr::Name(n)|Expr::Borrow(n,_)=>self.structs.get(n.strip_prefix("$box_deref$").unwrap_or(n)).cloned(),Expr::Record(r,..)=>Some(r.clone()),Expr::If(_,a,_)=>self.record_kind(a),Expr::Call(n,a) if n=="$box_new"&&a.len()==1=>self.record_kind(&a[0]),Expr::Call(n,_)=>self.record_returns.get(n).cloned(),_=>None}}
    fn rank(&self,e:&Expr)->usize{match e{Expr::Call(n,a) if n=="$box_new"&&a.len()==1=>self.rank(&a[0]),Expr::Call(n,_)=>self.return_shapes.get(n).map_or(0,Vec::len),Expr::Name(n)|Expr::Borrow(n,_)=>self.shapes.get(n.strip_prefix("$box_deref$").unwrap_or(n)).copied().unwrap_or(0),Expr::Index(n,i)=>self.shapes.get(n).copied().unwrap_or(0).saturating_sub(i.len()),Expr::Array(v)=>1+v.first().map(|e|self.rank(e)).unwrap_or(0),Expr::Repeat(v,_)=>1+self.rank(v),_=>0}}
    fn block(&mut self,stmts:&[Stmt])->Result<(),String>{let saved=self.bindings.clone();let arrays=self.arrays.clone();let shapes=self.shapes.clone();let structs=self.structs.clone();for s in stmts{match s{
        Stmt::Let(name,t,e)|Stmt::LetMut(name,t,e)=>{let a=self.expr(e)?;let rank=self.rank(e).max(t.as_deref().and_then(|t|t.strip_prefix("&'static [")).map(|t|format!("[{t}")).and_then(|t|array_annotation(&t).ok()).map(|(_,shape)|shape.len()).unwrap_or(0));let record=t.as_deref().and_then(|t|t.strip_prefix("&'static ")).filter(|t|self.records.contains_key(*t)).map(str::to_owned).or_else(||self.record_kind(e));self.shapes.remove(name);self.bindings.remove(name);self.arrays.remove(name);self.structs.remove(name);match e {_ if record.is_some()=>{self.structs.insert(name.clone(),record.unwrap());},_ if rank>0=>{if let Some(t)=t{let (element,_)=array_annotation(t.strip_prefix("Box<").and_then(|v|v.strip_suffix('>')).or_else(||t.strip_prefix("&'static ")).or_else(||t.strip_prefix("&mut ")).or_else(||t.strip_prefix('&')).unwrap_or(t))?;self.anchor(a,element)?;}self.arrays.insert(name.clone(),a);self.shapes.insert(name.clone(),rank);self.declarations.insert(e as *const Expr as usize,a);},Expr::Record(r,..)=>{self.structs.insert(name.clone(),r.clone());},_=>{if let Some(t)=t{let t=t.strip_prefix("Box<").and_then(|v|v.strip_suffix('>')).unwrap_or(t);self.anchor(a,Type::parse(if matches!(e,Expr::Borrow(..)|Expr::Call(..))||t.starts_with("&'static "){t.strip_prefix("&'static ").or_else(||t.strip_prefix("&mut ")).or_else(||t.strip_prefix('&')).or_else(||t.strip_prefix("*mut ")).or_else(||t.strip_prefix("*const ")).unwrap_or(t)}else{t})?)?;}self.bindings.insert(name.clone(),a);self.declarations.insert(e as *const Expr as usize,a);}}},
        Stmt::DerefAssign(name,e)|Stmt::Assign(name,e)=>{let a=self.expr(e)?;if let Some(&b)=self.bindings.get(name.strip_prefix("$unsafe$").unwrap_or(name)).or_else(||self.arrays.get(name)){self.join(a,b)?;}},
        Stmt::Compound(p,_,e)=>{let a=self.expr(p)?;let b=self.expr(e)?;self.join(a,b)?;},
        Stmt::Return(Some(e))=>{let a=self.expr(e)?;self.anchor(a,self.result)?;},
        Stmt::If(c,a,b)=>{let c=self.expr(c)?;self.anchor(c,Type::Bool)?;self.block(a)?;self.block(b)?;},
        Stmt::While(c,b)=>{let c=self.expr(c)?;self.anchor(c,Type::Bool)?;self.block(b)?;},
        Stmt::Expr(e)=>{self.expr(e)?;}, Stmt::FieldAssign(name,f,e)=>{let a=self.expr(e)?;if let Some(t)=self.structs.get(name).and_then(|s|self.records.get(s)).and_then(|r|r.get(f)).copied(){self.anchor(a,t)?;}},
        Stmt::IndexAssign(name,i,e)=>{for v in i {let idx=self.expr(v)?;self.indices.push(idx); }let a=self.expr(e)?;if let Some(&b)=self.arrays.get(name){self.join(a,b)?;}},
        Stmt::Print{args,..}=>{for a in args { if !matches!(a,Expr::StringLit(_)) { self.expr(a)?; } }},
        _=>{}
    }}self.bindings=saved;self.arrays=arrays;self.shapes=shapes;self.structs=structs;Ok(())}
}
fn infer_locals(f:&Function,signatures:&HashMap<String,(Vec<Type>,Type)>,records:&HashMap<String,HashMap<String,Type>>,return_shapes:&HashMap<String,Vec<usize>>,record_returns:&HashMap<String,String>)->Result<HashMap<usize,Type>,String>{
    let (params,result)=&signatures[&f.name];let mut i=Inference{parent:vec![],types:vec![],bindings:HashMap::new(),arrays:HashMap::new(),shapes:HashMap::new(),structs:HashMap::new(),declarations:HashMap::new(),signatures,records,return_shapes,record_returns,result:*result,indices:vec![],signed:vec![],floats:vec![]};
    for ((name,_),t) in f.params.iter().zip(params){let n=i.node(Some(*t));if let Some((_,annotation))=f.params.iter().find(|(p,_)|p==name){let annotation=boxed_inner(annotation).unwrap_or(annotation);let annotation=annotation.strip_prefix("&mut ").or_else(||annotation.strip_prefix('&')).unwrap_or(annotation);if records.contains_key(annotation){i.structs.insert(name.clone(),annotation.to_string());continue;}if annotation.starts_with('['){let (_,shape)=array_annotation(annotation)?;i.arrays.insert(name.clone(),n);i.shapes.insert(name.clone(),shape.len());continue;}}i.bindings.insert(name.clone(),n);}
    // Keep the outer scope visible to the tail expression.
    for s in &f.statements {i.block(std::slice::from_ref(s))?;if let Stmt::Let(name,t,e)|Stmt::LetMut(name,t,e)=s{let rank=i.rank(e).max(t.as_deref().and_then(|t|t.strip_prefix("&'static [")).map(|t|format!("[{t}")).and_then(|t|array_annotation(&t).ok()).map(|(_,shape)|shape.len()).unwrap_or(0));let record=t.as_deref().and_then(|t|t.strip_prefix("&'static ")).filter(|t|i.records.contains_key(*t)).map(str::to_owned).or_else(||i.record_kind(e));i.shapes.remove(name);i.bindings.remove(name);i.arrays.remove(name);i.structs.remove(name);match e {_ if record.is_some()=>{i.structs.insert(name.clone(),record.unwrap());},_ if rank>0=>{i.shapes.insert(name.clone(),rank);i.arrays.insert(name.clone(),i.declarations[&(e as *const Expr as usize)]);},_=>{i.bindings.insert(name.clone(),i.declarations[&(e as *const Expr as usize)]);}}}}

    if let Some(e)=&f.tail{let n=i.expr(e)?;i.anchor(n,*result)?;}
    
    for n in std::mem::take(&mut i.floats){let r=i.root(n);match i.types[r]{None=>i.types[r]=Some(Type::F64),Some(Type::F32|Type::F64)=>{},_=>return Err("floating-point literal requires float type".into())}}
    for n in std::mem::take(&mut i.signed){let r=i.root(n);if i.types[r].is_none(){i.types[r]=Some(Type::I32);}}
    for n in std::mem::take(&mut i.indices){let r=i.root(n);if i.types[r].is_none(){i.types[r]=Some(Type::Usize);}}
    let mut out=HashMap::new();for (key,n) in std::mem::take(&mut i.declarations){let r=i.root(n);if let Some(t)=i.types[r]{out.insert(key,t);}}Ok(out)
}
