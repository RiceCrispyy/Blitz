//! Blitz-owned, typed, SSA-like linear intermediate representation.
fn array_annotation(t:&str)->Result<(Type,Vec<usize>),String>{let (element,len)=t.strip_prefix('[').and_then(|s|s.strip_suffix(']')).and_then(|s|s.rsplit_once(';')).ok_or("expected array type annotation")?;let n=len.parse().map_err(|_|"invalid array length")?;let (ty,inner)=if element.starts_with('['){array_annotation(element)?}else{(Type::parse(element)?,vec![])};let mut shape=vec![n];shape.extend(inner);Ok((ty,shape))}
fn array_shape(e:&Expr)->Result<Vec<usize>,String>{match e{Expr::Array(v)=>{let first=v.first().ok_or("empty arrays unsupported")?;let inner=array_shape(first)?;for item in v{if array_shape(item)?!=inner{return Err("ragged array".into());}}let mut shape=vec![v.len()];shape.extend(inner);Ok(shape)},Expr::Repeat(v,n)=>{let mut shape=vec![*n];shape.extend(array_shape(v)?);Ok(shape)},_=>Ok(vec![])}}
// Prototype for the frontend's restricted i32/unit subset.
use crate::frontend::{self, Expr, Function, Stmt};
use std::collections::{BTreeSet, HashMap, HashSet};

// Parse Rust integer spellings without truncating or accepting unsupported suffixes.
fn integer_magnitude(text: &str) -> Result<u64, String> {
    let (digits, radix) = if let Some(s)=text.strip_prefix("0x") {(s,16)}
        else if let Some(s)=text.strip_prefix("0o") {(s,8)}
        else if let Some(s)=text.strip_prefix("0b") {(s,2)} else {(text,10)};
    let digits=digits.strip_suffix("i32").unwrap_or(digits);
    let digits=digits.replace('_', "");
    if digits.is_empty() || !digits.chars().all(|c|c.is_digit(radix)) { return Err(format!("invalid or unsupported integer literal '{text}'")); }
    u64::from_str_radix(&digits,radix).map_err(|_|format!("invalid or unsupported integer literal '{text}'"))
}
fn index_literal(text: &str) -> Result<usize,String> {
    if text.ends_with("i32") || text.strip_suffix("usize").is_some_and(|s|s.ends_with("i32")) { return Err("array literal index cannot have i32 suffix".into()); }
    usize::try_from(integer_magnitude(text.strip_suffix("usize").unwrap_or(text))?).map_err(|_|"array index exceeds host range".into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Type { I8, U8, I16, U16, I32, I64, Isize, U32, U64, Usize, F32, F64, Bool, Unit }
impl Type {
    fn parse(s: &str) -> Result<Self, String> {
        match s { "f32"=>Ok(Self::F32), "f64"=>Ok(Self::F64), "i8"=>Ok(Self::I8), "u8"=>Ok(Self::U8), "i16"=>Ok(Self::I16), "u16"=>Ok(Self::U16), "i32" => Ok(Self::I32), "i64" => Ok(Self::I64), "isize" => Ok(Self::Isize), "u32" => Ok(Self::U32), "u64" => Ok(Self::U64), "usize" => Ok(Self::Usize), "bool" => Ok(Self::Bool), "()" => Ok(Self::Unit), _ => Err(format!("unsupported type '{s}' (supported: i8, u8, i16, u16, i32, i64, u32, u64, usize, bool and implicit unit)")) }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    HeapAlloc {id:usize,size:Option<usize>},
    HeapFree {pointer:usize,size:Option<usize>},
    HeapStore {pointer:usize,value:usize,ty:Type},
    Address {id:usize, base:usize},
    StaticAddress {id:usize, words:Vec<u64>, align:usize},
    StaticBytes {id:usize, bytes:Vec<u8>},
    IndirectLoad {id:usize,pointer:usize,ty:Type},
    ReturnStore {pointer:usize, offset:usize, value:usize},
    Cast {id:usize,value:usize,from:Type,to:Type,raw:bool},
    IndexedStore {base:usize, len:usize, index:usize, value:usize},
    IndexedLoad {id:usize, base:usize, len:usize, index:usize},
    Compare {id:usize, operator:String, lhs:usize, rhs:usize},
    BranchFalse {value:usize, label:usize},
    Jump {label:usize},
    Label {label:usize},
    Copy {id:usize, value:usize},
    Parameter { id: usize, index: usize },
    Constant { id: usize, value: i32 },
    UnsignedConstant { id: usize, value: u64, ty: Type },
    Constant64 { id: usize, value: i64 },
    UnaryNeg { id: usize, value: usize },
    Binary { id: usize, operator: char, lhs: usize, rhs: usize },
    Call { id: Option<usize>, name: String, args: Vec<usize> },
    WriteBytes { fd: u8, bytes: Vec<u8> },
    WriteSlice { fd: u8, ptr: usize, len: usize },
    WriteInt { fd: u8, value: usize, signed: bool },
    FileWrite { id: usize, path_ptr: usize, path_len: usize, data_ptr: usize, data_len: usize },
    FileRead { id: usize, path_ptr: usize, path_len: usize, buf_ptr: usize, buf_cap: usize },
    GetCmdLine { id: usize, buf_ptr: usize, buf_cap: usize },
    ClockNs { id: usize },
    GetEnv { id: usize, key_ptr: usize, key_len: usize, buf_ptr: usize, buf_cap: usize },
    StdinRead { id: usize, buf_ptr: usize, buf_cap: usize },
    FsRemove { id: usize, path_ptr: usize, path_len: usize },
    FsMkdir { id: usize, path_ptr: usize, path_len: usize },
    ExecCmd { id: usize, cmd_ptr: usize, cmd_len: usize },
    SysCallOp { id: usize, kind: u8, a: usize, b: usize, c: usize, d: usize },
    FnAddr { id: usize, name: String },
    Exit { code: usize },
    Return { value: Option<usize> },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Procedure {
    pub name: String,
    pub source_line: u32,
    pub params: Vec<Type>,
    pub result: Type,
    pub operations: Vec<Op>,
    pub is_extern_c: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternDecl {
    pub name: String,
    pub params: Vec<Type>,
    pub result: Type,
    pub link_lib: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module { pub procedures: Vec<Procedure>, pub externs: Vec<ExternDecl> }

#[derive(Clone)]
enum Aggregate { Record(HashMap<String,(usize,Type)>,bool,String), Array(Vec<(usize,Type)>,bool,Vec<usize>) }
include!("inference.inc.rs");
// Reference signatures retain pointee types separately from physical pointer slots.
fn aggregate_reference(t:&str,records:&HashMap<String,HashMap<String,Type>>)->Result<Option<(String,bool)>,String>{
    let (inner,m)=if let Some(v)=t.strip_prefix("&mut "){(v,true)}else if let Some(v)=t.strip_prefix('&'){(v,false)}else{return Ok(None)};
    if records.contains_key(inner){return Ok(Some((inner.into(),m)));}
    if inner.starts_with('['){let (_,shape)=array_annotation(inner)?;if shape.contains(&0)||shape.iter().try_fold(1usize,|a,b|a.checked_mul(*b)).unwrap_or(usize::MAX)>256{return Err("invalid aggregate reference shape".into());}return Ok(Some((inner.into(),m)));}Ok(None)
}
fn aggregate_matches(a:&Aggregate,t:&str,m:bool)->Result<bool,String>{Ok(match a{Aggregate::Record(_,w,r)=>r==t&&(!m||*w),Aggregate::Array(v,w,s)=>t.starts_with('[')&&array_annotation(t)?==(v[0].1,s.clone())&&(!m||*w)})}
fn aggregate_slots(a:&Aggregate)->Vec<(usize,Type)>{match a{Aggregate::Record(v,..)=>{let mut k:Vec<_>=v.keys().collect();k.sort();k.into_iter().map(|k|v[k]).collect()},Aggregate::Array(v,..)=>v.clone()}}
// The current internal aggregate ABI stores one scalar in each aligned 8-byte
// slot. Preserve a recursive descriptor so nested field boundaries and offsets
// are checked in one place, rather than independently inferred by each caller.
// This is NOT a Rust repr(Rust) or repr(C) external-memory layout.
#[derive(Default)]
struct RecordStorageNode {
    children: std::collections::BTreeMap<String, RecordStorageNode>,
    scalar: Option<Type>,
}
#[derive(Debug)]
struct RecordStorageLayout {
    leaves: HashMap<String,(usize,Type)>,
    size: usize,
    align: usize,
}
fn align_storage(offset:usize,align:usize)->Result<usize,String>{
    if align==0||!align.is_power_of_two(){return Err("invalid aggregate alignment".into());}
    offset.checked_add(align-1).map(|v|v & !(align-1)).ok_or("aggregate layout overflow".into())
}
fn record_storage_node(node:&RecordStorageNode,prefix:&str,base:usize,out:&mut HashMap<String,(usize,Type)>)->Result<usize,String>{
    if let Some(t)=node.scalar {
        if !node.children.is_empty(){return Err("conflicting nested record fields".into());}
        if t==Type::Unit{return Err("unit record leaf unsupported".into());}
        let aligned=align_storage(base,8)?;
        if out.insert(prefix.into(),(aligned,t)).is_some(){return Err("duplicate record leaf".into());}
        return aligned.checked_add(8).ok_or("aggregate layout overflow".into());
    }
    if node.children.is_empty(){return Err("empty nested record layout".into());}
    let mut next=base;
    for (name,child) in &node.children {
        let field=if prefix.is_empty(){name.clone()}else{format!("{prefix}.{name}")};
        next=record_storage_node(child,&field,next,out)?;
    }
    align_storage(next,8)
}
fn record_storage_layout(name:&str,records:&HashMap<String,HashMap<String,Type>>)->Result<RecordStorageLayout,String>{
    let fields=records.get(name).ok_or("unknown record layout")?;
    if fields.is_empty()||fields.len()>256{return Err("invalid record layout".into());}
    let mut root=RecordStorageNode::default();
    for (path,t) in fields {
        let mut current=&mut root;
        for component in path.split('.') {
            if component.is_empty(){return Err("invalid nested record field".into());}
            if current.scalar.is_some(){return Err("conflicting nested record fields".into());}
            current=current.children.entry(component.into()).or_default();
        }
        if current.scalar.replace(*t).is_some()||!current.children.is_empty(){return Err("conflicting nested record fields".into());}
    }
    let mut leaves=HashMap::new();
    let size=record_storage_node(&root,"",0,&mut leaves)?;
    if leaves.len()>256{return Err("aggregate exceeds 256 slots".into());}
    Ok(RecordStorageLayout{leaves,size,align:8})
}
// Natural-byte offsets are used for boxed repr(C) record fields.
// By-value arguments and local record values still use Blitz scalar slots;
// this is not yet a C ABI for passing or returning whole records.
#[derive(Debug, PartialEq, Eq)]
struct RecordByteLayout {
    repr: frontend::RecordRepr,
    leaves: HashMap<String,(usize,Type)>,
    size: usize,
    align: usize,
}
fn scalar_byte_layout(ty:Type)->Result<(usize,usize),String>{
    match ty {
        Type::I8|Type::U8|Type::Bool=>Ok((1,1)),
        Type::I16|Type::U16=>Ok((2,2)),
        Type::I32|Type::U32|Type::F32=>Ok((4,4)),
        Type::I64|Type::U64|Type::Isize|Type::Usize|Type::F64=>Ok((8,8)),
        Type::Unit=>Err("unit record leaf unsupported".into()),
    }
}
fn record_byte_node(node:&RecordStorageNode,prefix:&str,base:usize,out:&mut HashMap<String,(usize,Type)>)->Result<(usize,usize),String>{
    if let Some(ty)=node.scalar {
        if !node.children.is_empty(){return Err("conflicting nested record fields".into());}
        let (size,align)=scalar_byte_layout(ty)?;
        let at=align_storage(base,align)?;
        if out.insert(prefix.to_string(),(at,ty)).is_some(){return Err("duplicate record leaf".into());}
        return Ok((at.checked_add(size).ok_or("aggregate byte layout overflow")?,align));
    }
    if node.children.is_empty(){return Err("empty nested record layout".into());}
    // Each nested record starts at its own alignment; its tail padding is
    // applied before the next sibling, not only at the outermost level.
    let mut cursor=base;
    let mut max_align=1;
    for (name,child) in &node.children {
        let field=if prefix.is_empty(){name.clone()}else{format!("{prefix}.{name}")};
        let child_align=record_byte_alignment(child)?;
        cursor=align_storage(cursor,child_align)?;
        let (end,align)=record_byte_node(child,&field,cursor,out)?;
        max_align=max_align.max(align);
        cursor=end;
    }
    Ok((align_storage(cursor,max_align)?,max_align))
}
fn record_byte_alignment(node:&RecordStorageNode)->Result<usize,String>{
    if let Some(ty)=node.scalar{return Ok(scalar_byte_layout(ty)?.1);}
    if node.children.is_empty(){return Err("empty nested record layout".into());}
    node.children.values().try_fold(1,|a,child|Ok(a.max(record_byte_alignment(child)?)))
}
fn record_byte_layout(name:&str,records:&HashMap<String,HashMap<String,Type>>)->Result<RecordByteLayout,String>{
    let fields=records.get(name).ok_or("unknown record layout")?;
    if fields.is_empty()||fields.len()>256{return Err("invalid record layout".into());}
    let mut root=RecordStorageNode::default();
    for (path,ty) in fields {
        let mut node=&mut root;
        for component in path.split('.') {
            if component.is_empty()||node.scalar.is_some(){return Err("invalid nested record field".into());}
            node=node.children.entry(component.to_string()).or_default();
        }
        if node.scalar.replace(*ty).is_some()||!node.children.is_empty(){return Err("conflicting nested record fields".into());}
    }
    let mut leaves=HashMap::new();
    let (size,align)=record_byte_node(&root,"",0,&mut leaves)?;
    if leaves.len()>256{return Err("aggregate exceeds 256 slots".into());}
    Ok(RecordByteLayout{repr:frontend::RecordRepr::Rust,leaves,size,align})
}
// Byte-layout validation in source field declaration order. This descriptor is
// intentionally separate from the internal register-slot ABI, whose ordering
// remains unchanged until byte-addressed aggregate lowering is implemented.
fn declared_record_byte_layout(name:&str,raw:&HashMap<String,Vec<(String,String)>>)->Result<RecordByteLayout,String>{
    fn walk(name:&str,raw:&HashMap<String,Vec<(String,String)>>,prefix:&str,base:usize,
        active:&mut HashSet<String>,leaves:&mut HashMap<String,(usize,Type)>)->Result<(usize,usize),String>{
        if !active.insert(name.into()){return Err("recursive record definition".into());}
        let fields=raw.get(name).ok_or("unknown record declaration")?;
        if fields.is_empty(){return Err("empty record declaration".into());}
        let mut cursor=base;
        let mut alignment=1usize;
        let mut seen=HashSet::new();
        for (field,ty) in fields {
            if !seen.insert(field)||field.is_empty()||field.contains('.') {return Err("duplicate or invalid record field".into());}
            let path=if prefix.is_empty(){field.clone()}else{format!("{prefix}.{field}")};
            if raw.contains_key(ty) {
                // The field's own alignment must be determined independently
                // of its offset, including for multiply nested structures.
                let nested_align=declared_record_alignment(ty,raw,&mut HashSet::new())?;
                cursor=align_storage(cursor,nested_align)?;
                let (end,got_align)=walk(ty,raw,&path,cursor,active,leaves)?;
                cursor=end;
                alignment=alignment.max(got_align);
            }else{
                let scalar=Type::parse(ty)?;
                let (size,align)=scalar_byte_layout(scalar)?;
                cursor=align_storage(cursor,align)?;
                if leaves.insert(path,(cursor,scalar)).is_some(){return Err("duplicate record leaf".into());}
                cursor=cursor.checked_add(size).ok_or("aggregate byte layout overflow")?;
                alignment=alignment.max(align);
            }
            if leaves.len()>256{return Err("aggregate exceeds 256 slots".into());}
        }
        active.remove(name);
        Ok((align_storage(cursor,alignment)?,alignment))
    }
    fn declared_record_alignment(name:&str,raw:&HashMap<String,Vec<(String,String)>>,
        active:&mut HashSet<String>)->Result<usize,String>{
        if !active.insert(name.into()){return Err("recursive record definition".into());}
        let fields=raw.get(name).ok_or("unknown record declaration")?;
        if fields.is_empty(){return Err("empty record declaration".into());}
        let mut align=1;
        for (_,ty) in fields {
            align=align.max(if raw.contains_key(ty){declared_record_alignment(ty,raw,active)?}
                else{scalar_byte_layout(Type::parse(ty)?)?.1});
        }
        active.remove(name);
        Ok(align)
    }
    let mut leaves=HashMap::new();
    let (size,align)=walk(name,raw,"",0,&mut HashSet::new(),&mut leaves)?;
    Ok(RecordByteLayout{repr:frontend::RecordRepr::Rust,leaves,size,align})
}
fn record_leaf_layout(name:&str,records:&HashMap<String,HashMap<String,Type>>)->Result<HashMap<String,(usize,Type)>,String>{
    let layout=record_storage_layout(name,records)?;
    // Validate the future byte-addressed representation at the same boundary.
    // This does not alter the current internal scalar-slot lowering.
    let bytes=record_byte_layout(name,records)?;
    if bytes.size==0||bytes.size>256*8||bytes.size%bytes.align!=0{return Err("invalid record byte layout".into());}
    if layout.size>256*8||layout.size%layout.align!=0{return Err("invalid record storage size or alignment".into());}
    Ok(layout.leaves)
}
fn boxed_inner(t:&str)->Option<&str>{t.strip_prefix("Box<").and_then(|v|v.strip_suffix('>'))}
fn box_layout(t:&str,records:&HashMap<String,HashMap<String,Type>>,bytes:&HashMap<String,RecordByteLayout>)->Result<Option<Aggregate>,String>{
    let Some(inner)=boxed_inner(t) else{return Ok(None)};
    if records.contains_key(inner){let leaves=if let Some(layout)=bytes.get(inner){layout.leaves.clone()}else{record_leaf_layout(inner,records)?};return Ok(Some(Aggregate::Record(leaves,false,inner.into())));}
    if inner.starts_with('['){let (t,shape)=array_annotation(inner)?;let count=shape.iter().try_fold(1usize,|a,b|a.checked_mul(*b)).unwrap_or(usize::MAX);if count==0||count>256||t==Type::Unit{return Err("invalid boxed array shape".into());}return Ok(Some(Aggregate::Array((0..count).map(|i|(i*8,t)).collect(),false,shape)));}Ok(None)
}
fn box_type(t:&str)->Result<Option<Type>,String>{if let Some(inner)=t.strip_prefix("Box<").and_then(|v|v.strip_suffix('>')){let t=Type::parse(inner)?;if t==Type::Unit{return Err("Box requires non-unit scalar".into());}Ok(Some(t))}else{Ok(None)}}
fn reference_type(t:&str)->Result<Option<(Type,bool)>,String>{
    if let Some(t)=t.strip_prefix("&mut "){Ok(Some((Type::parse(t)?,true)))}
    else if let Some(t)=t.strip_prefix('&'){Ok(Some((Type::parse(t)?,false)))}else{Ok(None)}
}
fn raw_pointer_type(t:&str)->Result<Option<(Type,bool)>,String>{
    if let Some(t)=t.strip_prefix("*mut "){Ok(Some((Type::parse(t)?,true)))}
    else if let Some(t)=t.strip_prefix("*const "){Ok(Some((Type::parse(t)?,false)))}else{Ok(None)}
}
fn pointer_parameter(t:&str)->Result<Option<(Type,bool)>,String>{Ok(reference_type(t)?.or(raw_pointer_type(t)?))}
// Enumerate declarations in lexical order, independent of expression lowering.
// All AST nodes remain borrowed from the same function during replay.
fn visit_local_declarations(stmts: &[Stmt], visit: &mut impl FnMut(&Stmt)) {
    for stmt in stmts {
        match stmt {
            Stmt::Let(..) | Stmt::LetMut(..) => visit(stmt),
            Stmt::If(_, yes, no) => {
                visit_local_declarations(yes, visit);
                visit_local_declarations(no, visit);
            }
            Stmt::While(_, body) => visit_local_declarations(body, visit),
            _ => {}
        }
    }
}

// Reserve the lexical instruction ID of every Box::new expression, including
// calls, returns, conditions, assignments and nested aggregate initializers.
// An allocation instruction can execute multiple times; the stable SSA site
// never asserts that the resulting concrete heap objects alias or are equal.
fn visit_heap_allocation_sites(stmts:&[Stmt],tail:Option<&Expr>,visit:&mut impl FnMut(&Expr)) {
    fn expr(e:&Expr,visit:&mut impl FnMut(&Expr)) {
        if matches!(e,Expr::Call(name,_) if name=="$box_new") {visit(e);}
        match e {
            Expr::Call(_,args)|Expr::Array(args)|Expr::Index(_,args)=>for arg in args {expr(arg,visit)},
            Expr::Record(_,fields)=>for (_,value) in fields {expr(value,visit)},
            Expr::Repeat(value,_)|Expr::Cast(value,_)|Expr::Neg(value)|Expr::Not(value)=>expr(value,visit),
            Expr::Logical(_,a,b)|Expr::Compare(_,a,b)|Expr::Binary(_,a,b)=>{expr(a,visit);expr(b,visit)},
            Expr::If(condition,yes,no)=>{expr(condition,visit);expr(yes,visit);expr(no,visit)},
            Expr::Borrow(..)|Expr::BorrowTemp(..)|Expr::Deref(..)|Expr::Field(..)|Expr::Bool(..)|Expr::Integer(..)|Expr::Name(..)|Expr::StringLit(..)|Expr::Path(..)|Expr::Match(..)|Expr::Block(..)|Expr::MethodCall(..)|Expr::Closure{..}|Expr::Try(..)|Expr::Format(..)=>{},
        }
    }
    fn statements(stmts:&[Stmt],visit:&mut impl FnMut(&Expr)) {
        for stmt in stmts {
            match stmt {
                Stmt::Let(_,_,e)|Stmt::LetMut(_,_,e)|Stmt::Assign(_,e)|Stmt::DerefAssign(_,e)|Stmt::FieldAssign(_,_,e)|Stmt::Expr(e)=>expr(e,visit),
                Stmt::Compound(a,_,b)=>{expr(a,visit);expr(b,visit)},
                Stmt::IndexAssign(_,indices,value)=>{for index in indices{expr(index,visit);}expr(value,visit)},
                Stmt::Return(Some(value))=>expr(value,visit),
                Stmt::While(condition,body)=>{expr(condition,visit);statements(body,visit)},
                Stmt::If(condition,yes,no)=>{expr(condition,visit);statements(yes,visit);statements(no,visit)},
                Stmt::Print{args,..}=>{for a in args{expr(a,visit);}},
                Stmt::Match(..)|Stmt::ForIn(..)|Stmt::LabeledWhile(..)|Stmt::BreakLabel(_)|Stmt::ContinueLabel(_)|Stmt::Return(None)|Stmt::Continue|Stmt::Break=>{},
            }
        }
    }
    statements(stmts,visit);
    if let Some(tail)=tail {expr(tail,visit)}
}

// Stable reassignment-site identities: a reference transfer may synthesize
// multiple origin alternatives but must never derive its loan name from a
// temporary SSA allocation or from predecessor enumeration order.
fn visit_reference_assignment_sites(stmts:&[Stmt],visit:&mut impl FnMut(&Stmt)) {
    for stmt in stmts {
        match stmt {
            Stmt::Assign(..)=>visit(stmt),
            Stmt::If(_,yes,no)=>{
                visit_reference_assignment_sites(yes,visit);
                visit_reference_assignment_sites(no,visit);
            },
            Stmt::While(_,body)=>visit_reference_assignment_sites(body,visit),
            _=>{},
        }
    }
}

// Walk source-level call arguments in a deterministic lexical order.  AST node
// addresses only identify sites within this function's lifetime; reserved SSA
// identifiers are independent of temporary expression evaluation and replay.
fn visit_call_argument_sites(stmts:&[Stmt], tail:Option<&Expr>, visit:&mut impl FnMut(&str,usize,&Expr)) {
    fn expression(e:&Expr, visit:&mut impl FnMut(&str,usize,&Expr)) {
        match e {
            Expr::Call(callee,args)=>{
                for (index,arg) in args.iter().enumerate() {
                    if matches!(arg,Expr::Borrow(..)|Expr::Name(..)){visit(callee,index,arg);}
                    expression(arg,visit);
                }
            }
            Expr::Index(_,indices)|Expr::Array(indices)=>for e in indices{expression(e,visit)},
            Expr::Record(_,fields)=>for (_,e) in fields{expression(e,visit)},
            Expr::Repeat(e,_)|Expr::Cast(e,_)|Expr::Neg(e)|Expr::Not(e)=>expression(e,visit),
            Expr::Binary(_,a,b)|Expr::Compare(_,a,b)|Expr::Logical(_,a,b)=>{expression(a,visit);expression(b,visit);},
            Expr::If(c,a,b)=>{expression(c,visit);expression(a,visit);expression(b,visit);},
            Expr::Bool(_)|Expr::Integer(_)|Expr::Name(_)|Expr::Deref(_)|Expr::Borrow(..)|Expr::BorrowTemp(..)|Expr::Field(..)|Expr::StringLit(..)|Expr::Path(..)|Expr::Match(..)|Expr::Block(..)|Expr::MethodCall(..)|Expr::Closure{..}|Expr::Try(..)|Expr::Format(..)=>{},
        }
    }
    fn statements(stmts:&[Stmt],visit:&mut impl FnMut(&str,usize,&Expr)){
        for stmt in stmts {
            match stmt {
                Stmt::Let(_,_,e)|Stmt::LetMut(_,_,e)|Stmt::Assign(_,e)|Stmt::DerefAssign(_,e)|Stmt::FieldAssign(_,_,e)|Stmt::Expr(e)=>expression(e,visit),
                Stmt::Compound(a,_,b)=>{expression(a,visit);expression(b,visit);},
                Stmt::IndexAssign(_,indices,value)=>{for e in indices{expression(e,visit);}expression(value,visit);},
                Stmt::Return(Some(e))=>expression(e,visit),
                Stmt::While(condition,body)=>{expression(condition,visit);statements(body,visit);},
                Stmt::If(condition,yes,no)=>{expression(condition,visit);statements(yes,visit);statements(no,visit);},
                Stmt::Print{args,..}=>{for a in args{expression(a,visit);}},
                Stmt::Match(..)|Stmt::ForIn(..)|Stmt::LabeledWhile(..)|Stmt::BreakLabel(_)|Stmt::ContinueLabel(_)|Stmt::Return(None)|Stmt::Break|Stmt::Continue=>{},
            }
        }
    }
    statements(stmts,visit);
    if let Some(tail)=tail {expression(tail,visit);}
}

// Determine unannotated aggregate borrow widths from preceding lexical
// declarations. Branches and loops get independent shadowing environments;
// this pass records only a width, never a physical or semantic loan identity.
fn inferred_aggregate_borrow_widths(
    stmts: &[Stmt],
    records: &HashMap<String,HashMap<String,Type>>,
    widths: &mut HashMap<usize,usize>,
    visible: &mut HashMap<String,usize>,
) {
    for stmt in stmts {
        match stmt {
            Stmt::Let(name, annotation, expr) | Stmt::LetMut(name, annotation, expr) => {
                if annotation.is_none() {
                    if let Expr::Borrow(target, _) = expr {
                        if let Some(count) = visible.get(target) {
                            widths.insert(stmt as *const Stmt as usize, *count);
                        }
                    }
                }
                let count = match expr {
                    Expr::Record(record, _) => records.get(record).map(|f|f.len()),
                    Expr::Array(..) | Expr::Repeat(..) => array_shape(expr).ok().and_then(|shape|
                        shape.iter().try_fold(1usize, |a,b|a.checked_mul(*b))),
                    Expr::Name(other) => visible.get(other).copied(),
                    _ => annotation.as_deref().and_then(|ty|
                        records.get(ty).map(|f|f.len()).or_else(||
                            array_annotation(ty).ok().and_then(|(_,shape)|
                                shape.iter().try_fold(1usize, |a,b|a.checked_mul(*b))))),
                };
                if let Some(count)=count { visible.insert(name.clone(),count); }
                else { visible.remove(name); }
            }
            Stmt::If(_, yes, no) => {
                inferred_aggregate_borrow_widths(yes,records,widths,&mut visible.clone());
                inferred_aggregate_borrow_widths(no,records,widths,&mut visible.clone());
            }
            Stmt::While(_, body) =>
                inferred_aggregate_borrow_widths(body,records,widths,&mut visible.clone()),
            _ => {}
        }
    }
}

fn has_borrows(stmts:&[Stmt])->bool {
    // Conditional reference arms create loans even though the outer
    // initializer is Expr::If rather than Expr::Borrow. Reserve the lexical
    // binding slot before lowering either arm, independently of temporaries.
    fn reference_initializer(expr:&Expr)->bool {
        match expr {
            Expr::Borrow(..)=>true,
            Expr::If(_,yes,no)=>reference_initializer(yes)||reference_initializer(no),
            _=>false,
        }
    }
    stmts.iter().any(|s|match s {
        Stmt::Let(_,_,expr)|Stmt::LetMut(_,_,expr)=>reference_initializer(expr),
        Stmt::If(_,a,b)=>has_borrows(a)||has_borrows(b),
        Stmt::While(_,b)=>has_borrows(b),
        _=>false,
    })
}
type ReferenceState = (
    HashMap<String,(usize,Type,bool,usize)>,
    HashMap<String,(String,bool)>,
    HashMap<String,usize>,
);

// Optional replay diagnostics: shared between cloned lowering passes, so
// cumulative counts distinguish identifiers ever observed from the current
// pass's active semantic state. This does not influence borrow decisions.
#[derive(Default)]
struct ProvenanceDiagnosticTotals {
    storage: HashSet<usize>,
    reference: HashSet<usize>,
    parent: HashSet<(String,String,bool)>,
    facts: BTreeSet<(usize,Option<(String,bool)>,Option<usize>,bool)>,
    allocated_ssa: HashSet<usize>,
    allocation_events: usize,
    // Largest canonical semantic-fact universe observed during replay. This
    // is diagnostic only: it does not impose a bound or affect lowering.
    max_join_identities: usize,
    // Replay convergence telemetry. These counters are diagnostic only and
    // deliberately do not alter the existing fixed safeguard or ownership
    // decisions.
    max_replay_passes: usize,
    replay_limit_hits: usize,
    // Monotonicity violations are diagnostic-only and never affect lowering.
    join_identity_monotonicity_violations: usize,
    join_identity_convergence_growth: usize,
    // Largest per-pass increase in canonical join identities. Diagnostic only.
    max_join_identity_growth: usize,
    // Number of replay passes that added no canonical join identities.
    // Diagnostic only; convergence still uses the existing `changed` flag.
    zero_growth_replay_passes: usize,
    // Number of replay passes that added at least one canonical join identity.
    // Diagnostic only; this does not affect replay behavior.
    growth_replay_passes: usize,
    // Largest number of newly joined provenance facts in one replay pass.
    // Diagnostic only; this does not affect replay behavior.
    max_newly_joined_facts: usize,
    // Largest live provenance binding set observed in one replay pass.
    // Diagnostic only; this does not affect replay behavior.
    max_live_bindings: usize,
    // Largest distinct live provenance-fact set observed in one replay pass.
    // Diagnostic only; this does not affect replay behavior.
    max_live_facts: usize,
}

#[derive(Clone)]
struct Lowerer<'a> {
    box_param_layouts: &'a HashMap<(String,usize),String>,
    box_return_layouts: &'a HashMap<String,String>,
    box_params: &'a HashMap<String,Vec<Option<Type>>>,
    box_returns: &'a HashMap<String,Type>,
    protected_boxes: HashSet<String>,
    // Runtime initialized-owner bits are mutable SSA slots. A conditional drop
    // clears its bit; scope cleanup tests the bit before freeing the allocation.
    box_drop_flags: HashMap<String,usize>,
    // A may-moved binding is unavailable to source operations, but its runtime
    // owner bit must survive until conditional scope cleanup.
    conditional_box_owners: HashSet<String>,
    box_slots: HashMap<String,(usize,Type,bool)>,
    box_layouts: HashMap<String,Aggregate>,
    boxes: HashMap<String,Option<(usize,Type,bool)>>,
    aggregate_returns: &'a HashMap<String,(String,bool,usize)>,
    aggregate_origin: HashSet<String>,
    aggregate_params: &'a HashMap<String,Vec<Option<(String,bool)>>>,
    raw_params: &'a HashSet<(String,usize)>,
    raw_returns: &'a HashSet<String>,
    inferred: HashMap<usize,Type>,
    records: &'a HashMap<String,HashMap<String,Type>>,
    record_declarations: &'a HashMap<String,HashMap<String,String>>,
    record_bytes: &'a HashMap<String,RecordByteLayout>,
    aggregates: HashMap<String,Aggregate>,
    signatures: &'a HashMap<String, (Vec<Type>, Type)>,
    parameter_shapes: &'a HashMap<String,Vec<Vec<usize>>>,
    return_shapes: &'a HashMap<String,Vec<usize>>,
    return_pointer: Option<usize>,
    record_params: &'a HashMap<String,Vec<Option<String>>>,
    record_returns: &'a HashMap<String,String>,
    name: &'a str,
    result: Type,
    variables: HashMap<String, (usize,Type,bool)>,
    borrowing: bool,
    tail_loan_uses: HashSet<String>,
    scalar_return_origin: HashSet<usize>,
    statics: &'a HashMap<String,crate::module_constants::StaticData>,
    static_aggregate_bindings: HashSet<String>,
    static_aggregate_returns: &'a HashMap<String,String>,
    static_returns: &'a HashMap<String,Type>,
    static_params: &'a HashSet<(String,usize)>,
    region_origins: &'a HashMap<String,Vec<usize>>,
    projection_return_origin: HashSet<String>,
    direct_return_fields: &'a HashMap<String,(usize,String)>,
    reference_returns: &'a HashMap<String,(Type,bool,usize)>,
    reference_params: &'a HashMap<String,Vec<Option<(Type,bool)>>>,
    references: HashMap<String,(usize,Type,bool,usize)>,
    mutable_reference_bindings: HashSet<String>,
    branch_reference_state: Option<ReferenceState>,
    join_loan_identities: JoinLoanIdentities,
    reborrows: HashMap<String,(String,bool)>,
    heap_field_loans: HashMap<String,usize>,
    aggregate_refs: HashMap<String,Aggregate>,
    // Reserved lexical scalar-local slots; AST addresses are lookup keys only.
    local_slots: std::rc::Rc<HashMap<usize,usize>>,
    // Stable lexical heap allocation instruction IDs. Runtime HeapAlloc still executes
    // for each dynamic instance; these are not abstract object-alias claims.
    heap_allocation_slots: std::rc::Rc<HashMap<usize,usize>>,
    // Lexically reserved aggregate leaves, stable across replay and temporary expressions.
    aggregate_local_slots: std::rc::Rc<HashMap<usize,Vec<usize>>>,
    // Independent lexical loan addresses for the two conditional arms.
    // These are stable across replay and never depend on evaluated temporaries.
    conditional_arm_slots: std::rc::Rc<HashMap<usize,(usize,usize)>>,
    // One replay-independent pointer slot for each leaf of an annotated
    // lexical aggregate borrow; separate borrow sites never share slots.
    aggregate_borrow_slots: std::rc::Rc<HashMap<usize,Vec<usize>>>,
    active_aggregate_borrow: Option<(usize,usize)>,
    // (pointer slot, loan token) for each direct/named call argument site.
    // Distinct lexical sites and argument positions are reserved separately.
    // (address creation ID, transfer site ID), fixed in lexical AST order.
    reference_assignment_slots: std::rc::Rc<HashMap<usize,(usize,usize)>>,
    call_argument_slots: std::rc::Rc<HashMap<usize,(usize,usize)>>,
    // Each directly borrowed aggregate ABI leaf has its own lexical pointer ID.
    call_aggregate_leaf_slots: std::rc::Rc<HashMap<usize,Vec<usize>>>,
    // Lexical creation-site identity for runtime selection of an aggregate-reference leaf.
    dynamic_projection_slots: std::rc::Rc<HashMap<usize,usize>>,
    active_dynamic_projection: Option<usize>,
    diagnostic_totals: std::rc::Rc<std::cell::RefCell<ProvenanceDiagnosticTotals>>,
    diagnostics_enabled: bool,
    next_id: usize,
    next_label: usize,
    loops: Vec<(usize,usize,HashSet<String>)>,
    // Branch exits bypass the normal body-exit snapshot. Preserve their
    // reference origins for the loop-header and post-loop joins.
    loop_reference_exits: Vec<Vec<(bool,ReferenceState)>>,
    // Ownership states on explicit loop edges; break feeds the exit, not the header.
    loop_box_exits: Vec<Vec<(bool,HashMap<String,Option<(usize,Type,bool)>>,HashSet<String>)>>,
    operations: Vec<Op>,
}
// Collect binding uses conservatively across branches and loop backedges.
fn loan_name(n:&str, live:&mut HashSet<String>){
    let n=n.strip_prefix("$unsafe$").unwrap_or(n);
    let n=n.strip_prefix("$raw$").unwrap_or(n);
    let n=n.strip_prefix("$box_deref$").unwrap_or(n);
    live.insert(n.split(['.', '[']).next().unwrap_or(n).to_owned());
}
fn loan_expr(e:&Expr,live:&mut HashSet<String>){match e{
    Expr::Name(n)|Expr::Deref(n)|Expr::Borrow(n,_)|Expr::Field(n,_)=>loan_name(n,live),
    Expr::Index(n,v)=>{loan_name(n,live);for e in v{loan_expr(e,live);}},
    Expr::Call(_,v)|Expr::Array(v)=>for e in v{loan_expr(e,live);},
    Expr::Record(_,v)=>for (_,e) in v{loan_expr(e,live);},
    Expr::Repeat(e,_)|Expr::Cast(e,_)|Expr::Neg(e)|Expr::Not(e)=>loan_expr(e,live),
    Expr::Binary(_,a,b)|Expr::Compare(_,a,b)|Expr::Logical(_,a,b)=>{loan_expr(a,live);loan_expr(b,live);},
    Expr::If(c,a,b)=>{loan_expr(c,live);loan_expr(a,live);loan_expr(b,live);},
    Expr::Integer(_)|Expr::Bool(_)|Expr::StringLit(_)|Expr::Path(..)|Expr::Match(..)|Expr::Block(..)|Expr::MethodCall(..)|Expr::BorrowTemp(..)|Expr::Closure{..}|Expr::Try(..)|Expr::Format(..)=>{},
}}
// Record the bindings read on each reachable branch, and whether any path
// reaches the enclosing continuation. Reads in terminating branches must not
// hold unrelated outer loans alive at the subsequent join.
#[derive(Default)]
struct LoanBranchEffects {
    reads: HashSet<String>,
    reaches_continuation: bool,
}
fn loan_branch_effects(statements:&[Stmt])->LoanBranchEffects {
    let mut effects=LoanBranchEffects { reaches_continuation:true, ..Default::default() };
    for stmt in statements {
        if !effects.reaches_continuation { break; }
        loan_stmt(stmt,&mut effects.reads);
        effects.reaches_continuation=match stmt {
            Stmt::Return(_)|Stmt::Break|Stmt::Continue=>false,
            Stmt::If(_,yes,no)=>loan_branch_effects(yes).reaches_continuation
                ||loan_branch_effects(no).reaches_continuation,
            _=>true,
        };
    }
    effects
}
// Compute reachable reference reads for each loop edge. A break-only read
// must still protect an outer loan at the loop header: rustc rejects writes
// through a competing branch when that loan was created before the loop.
// Merge states with the same edge to avoid exponential path enumeration.
#[derive(Default)]
struct LoopLoanEdges {
    // Fallthrough and continue both return to the loop condition; break and
    // return terminate the iteration. Track them separately so future region
    // analysis cannot accidentally confuse an exit use with a backedge use.
    fallthrough: HashSet<String>,
    continues: HashSet<String>,
    exits: HashSet<String>,
}
impl LoopLoanEdges {
    fn header_reads(&self)->HashSet<String> {
        // An outer borrow read on an exit path still constrains conflicting
        // writes earlier in the loop. Do not drop exit reads merely because
        // that edge does not return to the loop header.
        let mut reads=self.fallthrough.clone();
        reads.extend(self.continues.iter().cloned());
        reads.extend(self.exits.iter().cloned());
        reads
    }
}
// Each statement transfers a reference *value* on its own execution path.
// Alternative values from other iterations belong at the loop-header join,
// not in this assignment's state: otherwise overwritten origins reappear.
fn transfer_loop_alias_origins(
    name:&str, origins:HashSet<String>, _shadowed:&HashSet<String>,
    aliases:&mut HashMap<String,HashSet<String>>,
) {
    aliases.insert(name.to_owned(),origins);
}

fn loan_loop_edges(body:&[Stmt])->LoopLoanEdges {
    // A loop-local `let` shadows a binding at the loop header. Its initializer
    // may read the old value, but subsequent uses of the new binding cannot
    // extend an outer loan. Keep the shadow set per path: different arms of a
    // conditional may read different bindings even when they share a name.
    #[derive(Clone)]
    struct Path {
        edge: u8, // 0 = fallthrough, 1 = continue, 2 = break/return
        reads: HashSet<String>,
        shadowed: HashSet<String>,
        // A loop-local reference alias may read a header-visible loan even
        // though the alias itself is not visible at the loop header.
        aliases: HashMap<String,HashSet<String>>,
    }
    fn alias_origins(expr:&Expr,path:&Path)->HashSet<String> {
        match expr {
            Expr::Name(name)|Expr::Deref(name)|Expr::Borrow(name,_)=>{
                let mut names=HashSet::new();
                loan_name(name,&mut names);
                names.into_iter().flat_map(|name| {
                    if let Some(origins)=path.aliases.get(&name) {origins.clone()}
                    else if path.shadowed.contains(&name) {HashSet::new()}
                    else {HashSet::from([name])}
                }).collect()
            }
            Expr::If(_,yes,no)=>{
                let mut origins=alias_origins(yes,path);
                origins.extend(alias_origins(no,path));
                origins
            }
            _=>HashSet::new(),
        }
    }
    fn read_expr(expr:&Expr, path:&mut Path) {
        let mut names=HashSet::new();
        loan_expr(expr,&mut names);
        for name in names {
            if let Some(origins)=path.aliases.get(&name) {
                path.reads.extend(origins.iter().cloned());
            } else if !path.shadowed.contains(&name) {
                path.reads.insert(name);
            }
        }
    }
    fn paths(body:&[Stmt], initial:Path)->Vec<Path> {
        let mut states=vec![initial];
        for stmt in body {
            let mut next=Vec::new();
            for mut path in states {
                if path.edge!=0 { next.push(path); continue; }
                match stmt {
                    Stmt::Break=>{path.edge=2;next.push(path);}
                    Stmt::Continue=>{path.edge=1;next.push(path);}
                    Stmt::Return(value)=>{
                        if let Some(value)=value { read_expr(value,&mut path); }
                        path.edge=2;
                        next.push(path);
                    }
                    Stmt::If(cond,yes,no)=>{
                        read_expr(cond,&mut path);
                        for arm in [yes,no] {
                            for mut outcome in paths(arm,path.clone()) {
                                // Branch-local declarations cannot escape the
                                // join. An assignment to a header-visible
                                // reference, however, must carry its new
                                // origins even when it was not in the incoming
                                // local-alias map.
                                let branch_locals:HashSet<_>=outcome.shadowed
                                    .difference(&path.shadowed).cloned().collect();
                                outcome.shadowed=path.shadowed.clone();
                                // Each outcome is already a clone of this
                                // predecessor. Preserve its strong updates;
                                // restoring the incoming value here would
                                // resurrect references killed by reassignment.
                                for name in branch_locals {
                                    if let Some(old)=path.aliases.get(&name) {
                                        outcome.aliases.insert(name,old.clone());
                                    } else {outcome.aliases.remove(&name);}
                                }
                                next.push(outcome);
                            }
                        }
                    }
                    Stmt::Let(name,_,value)|Stmt::LetMut(name,_,value)=>{
                        read_expr(value,&mut path);
                        let origins=alias_origins(value,&path);
                        path.shadowed.insert(name.clone());
                        path.aliases.insert(name.clone(),origins);
                        next.push(path);
                    }
                    Stmt::Assign(name,value)=>{
                        // The current path receives the new value. The
                        // fixed-point header merge below retains alternatives
                        // from other iterations and from paths without writes.
                        read_expr(value,&mut path);
                        // Preserve the original conservative target read as
                        // well as the assignment's incoming origins.
                        if !path.shadowed.contains(name) {path.reads.insert(name.clone());}
                        let origins=alias_origins(value,&path);
                        transfer_loop_alias_origins(name,origins,&path.shadowed,&mut path.aliases);
                        next.push(path);
                    }
                    _=>{
                        let mut names=HashSet::new();
                        loan_stmt(stmt,&mut names);
                        // A compound, field, or index statement can read a
                        // loop-local reference alias. Resolve its header-visible
                        // origins rather than discarding it with the shadowed
                        // binding name; otherwise a use on a terminal edge can
                        // lose the loan that must survive that edge.
                        for name in names {
                            if let Some(origins)=path.aliases.get(&name) {
                                path.reads.extend(origins.iter().cloned());
                            } else if !path.shadowed.contains(&name) {
                                path.reads.insert(name);
                            }
                        }
                        next.push(path);
                    }
                }
            }
            // Preserve path-specific shadows, merging only paths that have the
            // same exit and visible binding set. Their read union is safe.
            let mut merged:Vec<Path>=Vec::new();
            for path in next {
                if let Some(other)=merged.iter_mut().find(|p|p.edge==path.edge && p.shadowed==path.shadowed && p.aliases==path.aliases) {
                    other.reads.extend(path.reads);
                } else {merged.push(path);}
            }
            states=merged;
        }
        states
    }
    let mut edges=LoopLoanEdges::default();
    // A monotone finite-height dataflow fixed point. Only fallthrough and
    // continue are backedges; break/return may contribute reads on their own
    // path but can never carry a value to a subsequent iteration.
    let mut header_aliases:HashMap<String,HashSet<String>>=HashMap::new();
    loop {
        let mut next_header=header_aliases.clone();
        for path in paths(body,Path{edge:0,reads:HashSet::new(),
            shadowed:HashSet::new(),aliases:header_aliases.clone()}) {
            match path.edge {
                0=>edges.fallthrough.extend(path.reads.iter().cloned()),
                1=>edges.continues.extend(path.reads.iter().cloned()),
                _=>edges.exits.extend(path.reads.iter().cloned()),
            }
            if path.edge!=2 {
                for (name,origins) in path.aliases {
                    if !path.shadowed.contains(&name) {
                        next_header.entry(name).or_default().extend(origins);
                    }
                }
            }
        }
        if next_header==header_aliases {break;}
        header_aliases=next_header;
    }
    edges
}
fn loan_loop_backedge_reads(body:&[Stmt])->HashSet<String> {
    loan_loop_edges(body).header_reads()
}
// Resolve the loop-header reference origins to a fixed point. Reborrow chains
// may include both a selected conditional binding and synthetic parent loans;
// a single predecessor lookup is insufficient when an alias is forwarded more
// than once before a `continue` backedge.
fn loop_carried_origin_closure(
    mut live:HashSet<String>, reborrows:&HashMap<String,(String,bool)>,
)->HashSet<String> {
    loop {
        let before=live.len();
        for (child,(parent,_)) in reborrows {
            if live.contains(child)
                || synthetic_loan_owner(child).is_some_and(|owner|live.contains(owner)) {
                live.insert(parent.clone());
                // A synthetic parent is owned by a source binding. Retain
                // that binding and all its possible sibling loans; otherwise
                // statement expiry can erase the parent on a later transfer.
                if let Some(owner)=synthetic_loan_owner(parent) {
                    live.insert(owner.to_owned());
                }
            }
        }
        if live.len()==before {break;}
    }
    live
}

fn loan_stmt(s:&Stmt,live:&mut HashSet<String>){match s{
    // A declaration creates its binding; it does not read an older loan with
    // the same name. Only the initializer contributes live reference origins.
    // This matters when computing per-arm liveness of nested conditionals.
    Stmt::Let(_,_,e)|Stmt::LetMut(_,_,e)=>loan_expr(e,live),
    Stmt::Assign(n,e)|Stmt::DerefAssign(n,e)|Stmt::FieldAssign(n,_,e)=>{loan_name(n,live);loan_expr(e,live);},
    Stmt::IndexAssign(n,v,e)=>{loan_name(n,live);for i in v{loan_expr(i,live);}loan_expr(e,live);},
    Stmt::Compound(a,_,b)=>{loan_expr(a,live);loan_expr(b,live);},
    Stmt::If(c,a,b)=>{
        loan_expr(c,live);
        live.extend(loan_branch_effects(a).reads);
        live.extend(loan_branch_effects(b).reads);
    },
    Stmt::While(c,b)=>{loan_expr(c,live);live.extend(loan_loop_backedge_reads(b));},
    Stmt::Return(Some(e))|Stmt::Expr(e)=>loan_expr(e,live),
    Stmt::Print{args,..}=>{for a in args{loan_expr(a,live);}},
    Stmt::Match(..)|Stmt::ForIn(..)|Stmt::LabeledWhile(..)|Stmt::BreakLabel(_)|Stmt::ContinueLabel(_)|Stmt::Return(None)|Stmt::Break|Stmt::Continue=>{},
}}
// Synthetic reference keys are owned by a source-level reference binding.
// They must not act as independent liveness roots across a conditional join.
fn synthetic_loan_owner(key:&str)->Option<&str>{
    key.strip_prefix("$aggregate$")
        .or_else(||key.strip_prefix("$region$"))
        .and_then(|rest|rest.rsplit_once('$').map(|(owner,_)|owner))
}
// A mutable projection must be backed by mutable loans along its entire
// known reborrow ancestry. Checking only the immediate edge misses a shared
// grandparent after a conditional or loop join. Stop at an unrecorded parent
// (an origin outside this scope), and use a visited set for cyclic metadata.
fn validate_mutable_parent_chain(
    parent:Option<&(String,bool)>, parents:&HashMap<String,(String,bool)>,
)->Result<(),String>{
    let mut visited=HashSet::new();
    let mut current=parent;
    while let Some((name,mutable))=current {
        if !mutable {return Err("mutable loop reference has shared ancestor loan".into());}
        if !visited.insert(name.clone()) {return Err("cyclic mutable loop reference ancestry".into());}
        current=parents.get(name);
    }
    Ok(())
}

// Collect possible reference origins from one loop predecessor. A synthetic
// aggregate alternative and its matching region entry describe *the same*
// alternative: retain the parent relation instead of dropping it at the loop
// join. Deduplication prevents repeated passes over a backedge from creating
// unbounded duplicate loan alternatives.
fn loop_predecessor_origins(
    name:&str, slot:usize, ty:Type, writable:bool,
    refs:&HashMap<String,(usize,Type,bool,usize)>,
    parents:&HashMap<String,(String,bool)>, offsets:&HashMap<String,usize>,
)->Result<Vec<(usize,Option<(String,bool)>,Option<usize>)>,String> {
    // Every reachable predecessor must carry the header-visible binding.
    // If it disappears, an empty origin set would silently discard a loan
    // and could make a conflicting mutation appear safe after the join.
    let &(pointer,t,m,o)=refs.get(name)
        .ok_or("loop-carried reference binding missing from predecessor")?;
    if pointer!=slot {return Err("loop-carried reference storage slot mismatch".into());}
    if t!=ty||m!=writable {return Err("loop-carried reference type mismatch".into());}
    let primary_parent=parents.get(name).cloned();
    if writable {validate_mutable_parent_chain(primary_parent.as_ref(),parents)?;}
    let mut origins=vec![(o,primary_parent,offsets.get(name).copied())];
    let prefix=format!("$aggregate${name}$");
    // HashMap iteration order must not select an arbitrary projected origin
    // as the representative at a later loop join. Keep predecessor ordering
    // stable across builds and across nested fixed-point iterations.
    let mut alternatives:Vec<_>=refs.iter()
        .filter_map(|(key,entry)|key.strip_prefix(&prefix).map(|suffix|(suffix,key,entry)))
        .collect();
    alternatives.sort_unstable_by(|a,b|a.0.cmp(b.0));
    for (suffix,key,&(pointer,t,m,o)) in alternatives {
            if pointer!=slot {return Err("loop-carried aggregate alternative storage slot mismatch".into());}
            if t!=ty||m!=writable {return Err("loop-carried aggregate alternative type mismatch".into());}
            let region=format!("$region${name}${suffix}");
            // The aggregate and region keys name the same projected loan.
            // An inconsistent offset cannot be resolved by preferring one
            // map entry: doing so could understate an overlapping borrow.
            if let (Some(aggregate_offset),Some(region_offset))=(offsets.get(key),offsets.get(&region)) {
                if aggregate_offset!=region_offset {
                    return Err("loop-carried projected reference offset mismatch".into());
                }
            }
            let parent=parents.get(&region).cloned();
            if writable {validate_mutable_parent_chain(parent.as_ref(),parents)?;}
            origins.push((o,parent,offsets.get(key).or_else(||offsets.get(&region)).copied()));
    }
    let mut seen=HashSet::new();
    origins.retain(|origin|seen.insert(origin.clone()));
    // Keep the primary origin first (assignment forwarding relies on it),
    // but canonicalize the remaining complete tuples, not synthetic key names.
    origins[1..].sort_unstable();
    Ok(origins)
}


// Reassignment from a named reference must forward *all* of its alternatives,
// not only their storage origins. Each projected alternative carries its own
// parent loan and byte offset; dropping either loses range-aware protection
// when the destination subsequently participates in a loop or branch join.
fn reference_assignment_source_alternatives(
    source:&str, slot:usize, ty:Type, writable:bool,
    refs:&HashMap<String,(usize,Type,bool,usize)>,
    parents:&HashMap<String,(String,bool)>, offsets:&HashMap<String,usize>,
)->Result<Vec<(usize,Option<(String,bool)>,Option<usize>)>,String>{
    Ok(loop_predecessor_origins(source,slot,ty,writable,refs,parents,offsets)?
        .into_iter().skip(1).collect())
}

// Semantic loan facts exclude synthetic key names and runtime pointer slots.
// The representative remains separate: it is used by existing lowering paths.
// For a fixed universe of origins, parents and offsets, subset inclusion is
// the order and union is the join. Each strict growth adds at least one fact.
// The replay-wide universe is not yet proven bounded independently of lowering,
// so the outer replay safeguard remains in place.
type LoanFact = (usize, Option<(String,bool)>, Option<usize>);
#[derive(Clone, Default, Debug, PartialEq, Eq)]
struct ProvenanceFacts(BTreeSet<LoanFact>);
#[cfg(test)]
thread_local! {
    static LOOP_REPLAY_PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
impl ProvenanceFacts {
    fn extend(&mut self, facts:impl IntoIterator<Item=LoanFact>) {
        self.0.extend(facts);
    }
    // A finite set-of-facts lattice for a fixed semantic fact universe.
    // The ordering describes possible loans, not chronological loan creation:
    // killing a dead loan can be monotone under this ordering even when it
    // reduces the number of facts in one concrete state.
    fn leq(&self, other:&Self)->bool { self.0.is_subset(&other.0) }
    fn join_assign(&mut self, other:&Self)->usize {
        let old=self.0.len();
        self.0.extend(other.0.iter().cloned());
        self.0.len()-old
    }
    fn grows_from(&self, previous:&Self)->Result<bool,String> {
        if !previous.leq(self) {
            return Err("loop provenance transfer lost an incoming loan fact".into());
        }
        Ok(self!=previous)
    }
    fn with_primary(mut self, primary:Option<LoanFact>)->Vec<LoanFact> {
        let mut result=Vec::new();
        if let Some(primary)=primary {
            self.0.remove(&primary);
            result.push(primary);
        }
        result.extend(self.0);
        result
    }
}

// A finite may-ownership domain for one lexical owner. Empty is unreachable.
// A nonempty set enumerates possible concrete ownership statuses; subset is
// the information order, union the least upper bound. For four concrete
// statuses this domain has 16 elements and maximum chain height five.
// Destruction and moving remain distinguishable from uninitialized storage.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum OwnerStatus { #[allow(dead_code)] Uninitialized, Available, Moved, #[allow(dead_code)] Destroyed }
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct OwnershipState(BTreeSet<OwnerStatus>);
impl OwnershipState {
    fn exact(status:OwnerStatus)->Self { Self(BTreeSet::from([status])) }
    #[allow(dead_code)]
    fn leq(&self,other:&Self)->bool { self.0.is_subset(&other.0) }
    fn join(&self,other:&Self)->Self { Self(self.0.union(&other.0).copied().collect()) }
    fn transfer(&self,from:OwnerStatus,to:OwnerStatus)->Self {
        Self(self.0.iter().map(|status|if *status==from {to}else{*status}).collect())
    }
    fn definitely_available(&self)->bool { self.0.len()==1 && self.0.contains(&OwnerStatus::Available) }
}
// Summarize the existing concrete per-binding Box ownership maps at control-
// flow joins. An absent/moved binding is not silently upgraded to available.
// This is a finite abstract *status* domain, not a heap allocation identity
// abstraction: slot and pointer equivalence must still be checked separately.
fn box_ownership_join(
    before:&HashMap<String,Option<(usize,Type,bool)>>,
    predecessors:&[(bool,&HashMap<String,Option<(usize,Type,bool)>>,&HashSet<String>)],
)->HashMap<String,OwnershipState>{
    before.keys().map(|name|{
        let mut merged=OwnershipState::default();
        for (ends,boxes,uncertain) in predecessors {
            if !ends {
                let available=OwnershipState::exact(OwnerStatus::Available);
                let moved=available.transfer(OwnerStatus::Available,OwnerStatus::Moved);
                let state=if uncertain.contains(name) {
                    // An uncertainty marker records that this predecessor
                    // still has a physical slot but may have consumed the
                    // source-level owner on an inner conditional path. Keep
                    // both alternatives even when a concrete slot is also
                    // present; otherwise the live binding below would
                    // incorrectly erase the Moved alternative.
                    available.join(&moved)
                } else if boxes.get(name).is_some_and(Option::is_some) {
                    // A concrete live binding represents a completed
                    // reinitialization on this predecessor.  An uncertainty
                    // marker may be retained for guarded cleanup while an
                    // inner conditional is being replayed, but must not turn
                    // this definite post-reinitialization state into a
                    // maybe-moved state.
                    available
                } else {
                    moved
                };
                merged=merged.join(&state);
            }
        }
        (name.clone(),merged)
    }).collect()
}

// Merge the provenance of branches that actually reach a conditional join.
// Reuse the predecessor validator so a nested projected alternative retains
// its own parent reborrow and byte offset rather than being flattened.
fn conditional_reference_join_origins(
    name:&str, slot:usize, ty:Type, writable:bool,
    arms:&[(bool,Option<ReferenceState>)],
)->Result<Vec<(usize,Option<(String,bool)>,Option<usize>)>,String>{
    let mut joined=ProvenanceFacts::default();
    let mut primary=None;
    for (terminated,state) in arms {
        if *terminated {continue;}
        let Some((refs,parents,offsets))=state else {continue};
        let origins=loop_predecessor_origins(name,slot,ty,writable,refs,parents,offsets)?;
        if primary.is_none(){primary=origins.first().cloned();}
        joined.extend(origins);
    }
    Ok(joined.with_primary(primary))
}

// Distinguish the fixed-point loop-header inputs from values reaching the
// post-loop exit. A continue edge feeds the header, while a break edge feeds
// only the exit; values from the header can also exit through a false loop
// condition. Keeping those transfers distinct prevents a break-only value
// from feeding the next iteration's provenance analysis.
#[derive(Default,Debug)]
struct LoopReferenceOrigins {
    header:Vec<(usize,Option<(String,bool)>,Option<usize>)>,
    exit:Vec<(usize,Option<(String,bool)>,Option<usize>)>,
}
fn loop_reference_origin_edges(
    name:&str,slot:usize,ty:Type,writable:bool,
    incoming:&ReferenceState, fallthrough:Option<&ReferenceState>,
    edges:&[(bool,ReferenceState)],
)->Result<LoopReferenceOrigins,String>{
    let incoming_facts=loop_predecessor_origins(name,slot,ty,writable,&incoming.0,&incoming.1,&incoming.2)?;
    let primary=incoming_facts.first().cloned();
    let mut header=ProvenanceFacts::default();
    header.extend(incoming_facts);
    let collect=|state:&ReferenceState|loop_predecessor_origins(name,slot,ty,writable,&state.0,&state.1,&state.2);
    if let Some(state)=fallthrough{header.extend(collect(state)?);}
    for (is_break,state) in edges {
        if !is_break{header.extend(collect(state)?);}
    }
    let header=header.with_primary(primary.clone());
    let mut exit=ProvenanceFacts::default();
    let mut header_facts=ProvenanceFacts::default();
    header_facts.extend(header.iter().cloned());
    exit.join_assign(&header_facts);
    for (is_break,state) in edges {
        if *is_break{exit.extend(collect(state)?);}
    }
    Ok(LoopReferenceOrigins{header,exit:exit.with_primary(primary)})
}


// Reify a loop-join alternative without losing a projected field's byte
// offset. These alternatives become predecessors of enclosing loop joins;
// recording the offset on the synthetic key is necessary for later range-
// aware conflict checks and for nested joins to retain the same provenance.
// Replace all metadata for one synthetic loan together. An absent parent or
// offset is meaningful: in particular an unknown span reserves the whole origin.
fn write_loan_alternative(
    alternative:String, region:String, slot:usize, ty:Type, writable:bool,
    origin:usize, parent:Option<(String,bool)>, offset:Option<usize>,
    refs:&mut HashMap<String,(usize,Type,bool,usize)>,
    parents:&mut HashMap<String,(String,bool)>, offsets:&mut HashMap<String,usize>,
) {
    refs.insert(alternative.clone(),(slot,ty,writable,origin));
    parents.remove(&region);
    offsets.remove(&alternative);
    offsets.remove(&region);
    if let Some(parent)=parent {parents.insert(region.clone(),parent);}
    if let Some(offset)=offset {offsets.insert(alternative,offset);offsets.insert(region,offset);}
}

// Intern complete facts for the lifetime of a function lowering. Cloned replay
// states share the table: a fact keeps its token even if it disappears and
// later returns. Parent names are opaque keys, never recursively expanded
// into the generated loan name. Tokens are not predecessor positions.
#[derive(Clone, Default)]
struct JoinLoanIdentities(
    std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<LoanFact,usize>>>,
    std::rc::Rc<std::cell::RefCell<Vec<LoopProvenanceUniverse>>>,
);
struct LoopUniverseGuard(JoinLoanIdentities);
impl Drop for LoopUniverseGuard {
    fn drop(&mut self) { self.0.end_loop_universe(); }
}
impl JoinLoanIdentities {
    fn begin_loop_universe(&self) -> LoopUniverseGuard {
        let facts=self.0.borrow().keys().cloned().collect();
        self.1.borrow_mut().push(LoopProvenanceUniverse{facts,frozen:false,violation:false,convergence_bound:None});
        LoopUniverseGuard(self.clone())
    }
    fn end_loop_universe(&self) {
        self.1.borrow_mut().pop();
    }
    #[cfg(test)]
    fn freeze_loop_universe(&self) {
        self.freeze_loop_universe_for(1,0);
    }
    fn freeze_loop_universe_for(&self, ref_count:usize, box_count:usize) {
        if let Some(universe)=self.1.borrow_mut().last_mut() {
            universe.frozen=true;
            // Once pass-0 discovery has completed, the combined
            // (ProvenanceFacts x OwnershipState) lattice has finite height:
            // at most |U| additions per carried mutable reference plus at most
            // 3 status transitions per Box owner, plus 1 confirming pass.
            let provenance_steps=universe.facts.len().saturating_mul(ref_count.max(1));
            let ownership_steps=box_count.saturating_mul(3);
            universe.convergence_bound=Some(provenance_steps.saturating_add(ownership_steps).saturating_add(1));
        }
    }
    fn loop_convergence_bound(&self)->Option<usize> {
        self.1.borrow().last().and_then(|u|u.convergence_bound)
    }
    fn loop_universe_violation(&self)->bool {
        self.1.borrow().iter().any(|u|u.violation)
    }
    fn identity_checked(&self, fact:LoanFact)->Result<usize,String> {
        {
            let mut universes=self.1.borrow_mut();
            for universe in universes.iter_mut() {
                if universe.frozen && !universe.facts.contains(&fact) {
                    universe.violation=true;
                    return Err(format!("loop provenance fact {fact:?} escaped frozen universe of size {}",universe.facts.len()));
                }
            }
            for universe in universes.iter_mut() {
                if !universe.frozen {
                    universe.facts.insert(fact.clone());
                }
            }
        }
        let mut facts=self.0.borrow_mut();
        let next=facts.len();
        Ok(*facts.entry(fact).or_insert(next))
    }
    #[cfg(test)]
    fn identity(&self, fact:LoanFact)->usize {
        match self.identity_checked(fact.clone()) {
            Ok(id)=>id,
            Err(_)=>{
                let mut facts=self.0.borrow_mut();
                let next=facts.len();
                *facts.entry(fact).or_insert(next)
            }
        }
    }
}

/// Loop-local guard for replay-created provenance identities. Stacked for nested
/// loops so an inner loop cannot clear or escape an enclosing frozen universe.
#[derive(Clone, Default)]
struct LoopProvenanceUniverse {
    facts:BTreeSet<LoanFact>,
    frozen:bool,
    violation:bool,
    convergence_bound:Option<usize>,
}

fn retain_loop_join_alternatives(
    identities:&JoinLoanIdentities, name:&str, start:usize, slot:usize, ty:Type, writable:bool,
    origins:Vec<(usize,Option<(String,bool)>,Option<usize>)>,
    refs:&mut HashMap<String,(usize,Type,bool,usize)>,
    parents:&mut HashMap<String,(String,bool)>,
    offsets:&mut HashMap<String,usize>,
) -> Result<(),String> {
    // Rebuilding a loop-header value is a replacement transfer, not an
    // append-only accumulation. A second convergence pass can have fewer
    // alternatives than the first; stale synthetic alternatives must not
    // survive and silently resurrect an origin that no predecessor carries.
    // Restrict cleanup to this loop's keys: enclosing/other loop joins and
    // conditional alternatives still belong to their respective regions.
    retain_join_alternatives(identities,name,&format!("loop{start}_"),slot,ty,writable,origins,refs,parents,offsets)
}

fn retain_join_alternatives(
    identities:&JoinLoanIdentities,name:&str,site:&str,slot:usize,ty:Type,writable:bool,
    origins:Vec<LoanFact>,refs:&mut HashMap<String,(usize,Type,bool,usize)>,
    parents:&mut HashMap<String,(String,bool)>,offsets:&mut HashMap<String,usize>,
) -> Result<(),String> {
    let aggregate_prefix=format!("$aggregate${name}${site}");
    let region_prefix=format!("$region${name}${site}");
    refs.retain(|key,_|!key.starts_with(&aggregate_prefix));
    parents.retain(|key,_|!key.starts_with(&region_prefix));
    offsets.retain(|key,_|!key.starts_with(&aggregate_prefix)
        && !key.starts_with(&region_prefix));
    for (origin,parent,offset) in origins.into_iter().collect::<BTreeSet<_>>() {
        let identity=identities.identity_checked((origin,parent.clone(),offset))?;
        let alternative=format!("{aggregate_prefix}{identity}");
        let region=format!("{region_prefix}{identity}");
        write_loan_alternative(alternative,region,slot,ty,writable,origin,parent,offset,refs,parents,offsets);
    }
    Ok(())
}

impl Lowerer<'_> {
    // Expire ordinary reference loans at statement boundaries. Outer loans remain
    // live inside nested control flow; raw aliases stay lexical. Aggregate loans follow their owning binding.
    fn expire_reference_loans(&mut self,live:HashSet<String>){
        let live=loop_carried_origin_closure(live,&self.reborrows);
        self.reborrows.retain(|child,_|if let Some(owner)=synthetic_loan_owner(child){live.contains(owner)}else{child.starts_with('$')||live.contains(child)});
        self.aggregate_refs.retain(|name,_|live.contains(name));
        self.static_aggregate_bindings.retain(|name|self.aggregate_refs.contains_key(name));
        self.references.retain(|name,_|{
            if let Some(rest)=name.strip_prefix("$aggregate$") {
                rest.rsplit_once('$').is_some_and(|(owner,_)|live.contains(owner))
            } else if let Some(rest)=name.strip_prefix("$region$") {
                // A region key is an implementation detail of a conditional
                // binding, not an independent root that keeps its loan alive.
                rest.rsplit_once('$').is_some_and(|(owner,_)|live.contains(owner))
            } else { name.starts_with('$') || live.contains(name) }
        });
        // Phantom field loans must expire together with the conditional alias
        // that owns them. A '$'-prefixed implementation key is not itself a
        // reason to keep an already-dead projected field loan alive.
        self.heap_field_loans.retain(|name,_|self.references.contains_key(name));
    }
    // Whole-aggregate references are bundles of scalar addresses. Returns may only originate from a matching input.
    fn aggregate_ref_place(&mut self,e:&Expr,write:bool)->Result<Option<(usize,Type)>,String>{
        let name=match e{Expr::Field(n,_)|Expr::Index(n,_)=>n,_=>return Ok(None)};
        if let Some(layout)=self.box_layouts.get(name).cloned(){
            let (base,_,mutable)=self.box_binding(name).ok_or("use of moved aggregate Box")?;
            if write&&!mutable{return Err("immutable aggregate Box".into());}
            if let (Aggregate::Array(values,_,shape),Expr::Index(_,indices))=(&layout,e){
                self.check_borrow_access(base,write)?;
                if indices.len()!=shape.len(){return Err("boxed array requires scalar projection".into());}
                let mut pointer=base;
                for (dimension,(expr,&len)) in indices.iter().zip(shape).enumerate(){
                    let stride=8*shape[dimension+1..].iter().product::<usize>();
                    if let Expr::Integer(k)=expr{let k=index_literal(k)?;if k>=len{return Err("boxed array index out of bounds".into());}pointer=self.heap_offset(pointer,k*stride);continue;}
                    let (index,t)=self.expression(expr)?;if self.box_binding(name).map(|v|v.0)!=Some(base){return Err("Box moved during index evaluation".into());}self.check_borrow_access(base,write)?;if !matches!(t,Type::I32|Type::Usize){return Err("invalid boxed array index type".into());}
                    // A checked indexed load from a contiguous offset table validates the entire
                    // index before deriving a heap address. Reverse allocation matches stack layout.
                    let mut table=0;for k in (0..len).rev(){table=self.usize_constant(k*stride);}
                    let offset=self.assign();self.operations.push(Op::IndexedLoad{id:offset,base:table,len,index});
                    let address=self.assign();self.operations.push(Op::Binary{id:address,operator:'+',lhs:pointer,rhs:offset});pointer=address;
                }
                return Ok(Some((pointer,values[0].1)));
            }
            let (offset,ty)=match (layout,e){
                (Aggregate::Record(fields,_,_),Expr::Field(_,f))=>*fields.get(f).ok_or("unknown boxed field")?,

                _=>return Err("invalid boxed aggregate projection".into())
            };self.check_heap_field_access(base,offset,ty,write)?;return Ok(Some((self.heap_offset(base,offset),ty)));
        }
        let a=if let Some(a)=self.aggregate_refs.get(name).cloned(){a}
            else if let Some(layout)=self.static_aggregate_layout(name)?{
                let base=self.static_address(name);self.heap_reference_layout(layout,base,false)
            }else{return Ok(None)};
        match (a,e){
            (Aggregate::Record(fields,m,_),Expr::Field(_,f))=>{if write&&!m{return Err("cannot write through shared aggregate reference".into());}let pair=*fields.get(f).ok_or("unknown borrowed field")?;self.check_projected_reference_access(name,pair.0,pair.1,write)?;Ok(Some(pair))},
            (Aggregate::Array(values,m,shape),Expr::Index(_,indices))=>{
                if write&&!m{return Err("cannot write through shared aggregate reference".into());}
                if indices.len()!=shape.len(){return Err("aggregate reference requires scalar projection".into());}
                if indices.iter().all(|e|matches!(e,Expr::Integer(_))){let mut flat=0;for (e,len) in indices.iter().zip(&shape){let Expr::Integer(k)=e else{unreachable!()};let k=index_literal(k)?;if k>=*len{return Err("array index out of bounds".into());}flat=flat*len+k;}self.check_reference_access(name,write)?;return Ok(Some(values[flat]));}
                self.check_reference_access(name,write)?;
                // References are bundles, not necessarily contiguous pointees. Build a contiguous
                // table of pointer-sized slots and select the address, never a copied pointee.
                let mut table=0;for (pointer,_) in values.iter().rev(){table=self.assign();self.operations.push(Op::Copy{id:table,value:*pointer});}
                let mut flat=self.usize_constant(0);
                for (expr,len) in indices.iter().zip(shape){
                    let index=if let Expr::Integer(k)=expr{let k=index_literal(k)?;if k>=len{return Err("array index out of bounds".into());}self.usize_constant(k)}else{
                        // Nested runtime projections are temporary expression
                        // sites, not the enclosing lexical projection site.
                        // Restore the enclosing slot only after the index is
                        // evaluated, so two live SSA pointers never share an ID.
                        let lexical_site=self.active_dynamic_projection.take();
                        let evaluated=self.expression(expr);
                        self.active_dynamic_projection=lexical_site;
                        let (index,t)=evaluated?;
                        if !matches!(t,Type::I32|Type::Usize){return Err("invalid borrowed array index type".into());}
                        let check=self.assign();self.operations.push(Op::IndexedLoad{id:check,base:table,len,index});
                        if t==Type::Usize{index}else{let id=self.assign();self.operations.push(Op::Cast{id,value:index,from:t,to:Type::Usize,raw:false});id}
                    };
                    let width=self.usize_constant(len);let mul=self.assign();self.operations.push(Op::Binary{id:mul,operator:'*',lhs:flat,rhs:width});flat=self.assign();self.operations.push(Op::Binary{id:flat,operator:'+',lhs:mul,rhs:index});
                }
                let pointer=self.active_dynamic_projection.and_then(|site|self.dynamic_projection_slots.get(&site).copied()).unwrap_or_else(||self.assign());self.operations.push(Op::IndexedLoad{id:pointer,base:table,len:values.len(),index:flat});Ok(Some((pointer,values[0].1)))
            },
            _=>Err("invalid aggregate reference projection".into())
        }
    }
    fn aggregate_ref_address(&mut self,name:&str,slot:usize,t:Type,m:bool)->Result<usize,String>{
        self.check_borrow_access(slot,m)?;
        let pointer=if let Some((site,index))=self.active_aggregate_borrow.as_mut(){
            let id=self.aggregate_borrow_slots.get(site).and_then(|slots|slots.get(*index)).copied();
            *index+=1;
            id.unwrap_or_else(||self.assign())
        }else{self.assign()};
        self.operations.push(Op::Address{id:pointer,base:slot});
        self.references.insert(format!("$aggregate${name}${slot}"),(pointer,t,m,slot));
        Ok(pointer)
    }
    fn heap_reference_layout(&mut self,layout:Aggregate,base:usize,m:bool)->Aggregate{
        match layout{Aggregate::Record(fields,_,record)=>{let mut keys:Vec<_>=fields.keys().cloned().collect();keys.sort();Aggregate::Record(keys.into_iter().map(|k|{let (offset,t)=fields[&k];(k,(self.heap_offset(base,offset),t))}).collect(),m,record)},Aggregate::Array(values,_,shape)=>Aggregate::Array(values.into_iter().map(|(offset,t)|(self.heap_offset(base,offset),t)).collect(),m,shape)}
    }
    // Immutable module statics use physical addresses in the executable's read-only
    // data. This layout must match module_constants::static_words exactly.
    fn static_aggregate_layout(&self,name:&str)->Result<Option<Aggregate>,String>{
        if self.variables.contains_key(name)||self.aggregates.contains_key(name)||self.references.contains_key(name)||self.aggregate_refs.contains_key(name)||self.boxes.contains_key(name){return Ok(None);}
        let Some(data)=self.statics.get(name) else{return Ok(None)};
        if data.ty=="i128"||data.ty=="u128" {
            let repr=format!("$wide_{}",data.ty);
            if self.records.contains_key(&repr) && data.words.len()==2 {
                return Ok(Some(Aggregate::Record(HashMap::from([
                    ("lo".into(),(0,Type::U64)),("hi".into(),(8,Type::U64))
                ]),false,repr)));
            }
        }
        if self.records.contains_key(&data.ty){
            let fields=record_leaf_layout(&data.ty,self.records)?;
            if fields.len()!=data.words.len(){return Err("static record layout mismatch".into());}
            return Ok(Some(Aggregate::Record(fields,false,data.ty.clone())));
        }
        if data.ty.starts_with('['){
            let (t,shape)=array_annotation(&data.ty)?;
            let len=shape.iter().try_fold(1usize,|a,n|a.checked_mul(*n)).ok_or("static array size overflow")?;
            if len!=data.words.len(){return Err("static array layout mismatch".into());}
            return Ok(Some(Aggregate::Array((0..len).map(|i|(i*8,t)).collect(),false,shape)));
        }
        Ok(None)
    }
    fn aggregate_type_layout(&self,inner:&str)->Result<Aggregate,String>{
        if self.records.contains_key(inner){
            return Ok(Aggregate::Record(record_leaf_layout(inner,self.records)?,false,inner.into()));
        }
        let (t,shape)=array_annotation(inner)?;
        let len=shape.iter().try_fold(1usize,|a,n|a.checked_mul(*n)).ok_or("aggregate size overflow")?;
        if len==0||len>256{return Err("unsupported aggregate size".into());}
        Ok(Aggregate::Array((0..len).map(|i|(i*8,t)).collect(),false,shape))
    }
    // Aggregate references return bundles of addresses through caller-owned slots.
    fn call_static_aggregate_result(&mut self,callee:&str,args:&[Expr])->Result<Aggregate,String>{
        let inner=self.static_aggregate_returns.get(callee).ok_or("expected static aggregate function")?.clone();
        let layout=self.aggregate_type_layout(&inner)?;
        let mut slots=Vec::new();for _ in 0..aggregate_slots(&layout).len(){let id=self.assign();self.operations.push(Op::UnsignedConstant{id,value:0,ty:Type::Usize});slots.push(id);}
        let base=slots.last().copied().ok_or("empty aggregate reference")?;
        let destination=self.assign();self.operations.push(Op::Address{id:destination,base});
        let mut inputs=self.call_inputs(callee,args)?;inputs.push(destination);
        self.operations.push(Op::Call{id:None,name:callee.into(),args:inputs});
        let mut slot_values=slots.into_iter().rev();
        Ok(match layout{
            Aggregate::Record(fields,_,record)=>{let mut keys:Vec<_>=fields.keys().cloned().collect();keys.sort();Aggregate::Record(keys.into_iter().map(|k|{let t=fields[&k].1;(k,(slot_values.next().unwrap(),t))}).collect(),false,record)},
            Aggregate::Array(fields,_,shape)=>Aggregate::Array(fields.into_iter().map(|(_,t)|(slot_values.next().unwrap(),t)).collect(),false,shape),
        })
    }
    // As for ordinary conditional expressions, an outer Box may not be
    // moved on only one control-flow path. Restore the guard on error too.
    fn conditional_static_aggregate(&mut self,e:&Expr,inner:&str)->Result<Aggregate,String>{
        let saved=self.protected_boxes.clone();self.protected_boxes.extend(self.boxes.keys().cloned());
        let result=self.static_aggregate_value(e,inner);self.protected_boxes=saved;result
    }
    fn conditional_static_scalar(&mut self,e:&Expr,expected:Type)->Result<usize,String>{
        let saved=self.protected_boxes.clone();self.protected_boxes.extend(self.boxes.keys().cloned());
        let result=self.static_scalar_return_pointer(e,expected);self.protected_boxes=saved;result
    }
    // Produce a typed bundle of immutable static addresses. Each conditional
    // arm writes the same result slots, never a pointer to a temporary bundle.
    fn static_aggregate_value(&mut self,expr:&Expr,inner:&str)->Result<Aggregate,String>{
        let alias=match expr{
            Expr::If(condition,yes,no)=>{
                let (test,ty)=self.expression(condition)?;
                if ty!=Type::Bool{return Err("static aggregate condition must be bool".into());}
                let layout=self.aggregate_type_layout(inner)?;
                let mut slots=Vec::new();
                for (_,t) in aggregate_slots(&layout){slots.push((self.assign(),t));}
                let otherwise=self.next_label;let end=otherwise+1;self.next_label+=2;
                self.operations.push(Op::BranchFalse{value:test,label:otherwise});
                let left=self.conditional_static_aggregate(yes,inner)?;
                for ((id,_),(value,_)) in slots.iter().zip(aggregate_slots(&left)){self.operations.push(Op::Copy{id:*id,value});}
                self.operations.push(Op::Jump{label:end});self.operations.push(Op::Label{label:otherwise});
                let right=self.conditional_static_aggregate(no,inner)?;
                for ((id,_),(value,_)) in slots.iter().zip(aggregate_slots(&right)){self.operations.push(Op::Copy{id:*id,value});}
                self.operations.push(Op::Label{label:end});
                match layout{
                    Aggregate::Record(fields,_,record)=>{let mut keys:Vec<_>=fields.keys().cloned().collect();keys.sort();Aggregate::Record(keys.into_iter().zip(slots).collect(),false,record)},
                    Aggregate::Array(_,_,shape)=>Aggregate::Array(slots,false,shape),
                }
            },
            Expr::Borrow(n,false)=>{
                if let Some((parent,layout))=self.static_projection_layout(n)? {
                    if self.static_aggregate_bindings.contains(&parent){self.check_reference_access(&parent,false)?;layout}
                    else {let base=self.static_address(&parent);self.heap_reference_layout(layout,base,false)}
                } else if let Some(parent)=n.strip_prefix("$box_deref$"){
                    if !self.static_aggregate_bindings.contains(parent){return Err("aggregate reborrow requires static provenance".into());}
                    self.check_reference_access(parent,false)?;
                    self.aggregate_refs.get(parent).cloned().ok_or("missing static aggregate reference")?
                }else{
                    let layout=self.static_aggregate_layout(n)?.ok_or("static aggregate requires static storage")?;
                    let base=self.static_address(n);self.heap_reference_layout(layout,base,false)
                }
            },
            Expr::Name(n) if self.static_aggregate_bindings.contains(n)=>{
                self.check_reference_access(n,false)?;
                self.aggregate_refs.get(n).cloned().ok_or("missing static aggregate reference")?
            },
            Expr::Call(n,args) if self.static_aggregate_returns.get(n).is_some_and(|t|t==inner)=>self.call_static_aggregate_result(n,args)?,
            _=>return Err("static aggregate requires proven immutable static storage in every branch".into()),
        };
        if !aggregate_matches(&alias,inner,false)?{return Err("static aggregate reference type mismatch".into());}
        Ok(alias)
    }
    fn bind_aggregate_ref(&mut self,name:&str,target:&str,annotation:Option<&str>,m:bool)->Result<bool,String>{
        if let Some(layout)=self.static_aggregate_layout(target)?{
            if m{return Err("cannot mutably borrow immutable static".into());}
            if let Some(t)=annotation{let (inner,mutable)=aggregate_reference(t,self.records)?.ok_or("expected static aggregate reference annotation")?;if mutable||!aggregate_matches(&layout,&inner,false)?{return Err("static aggregate reference type mismatch".into());}}
            let base=self.static_address(target);
            let alias=self.heap_reference_layout(layout,base,false);
            self.aggregate_refs.insert(name.into(),alias);
            self.static_aggregate_bindings.insert(name.into());
            return Ok(true);
        }

        if let Some(n)=target.strip_prefix("$box_deref$"){
            if let Some(parent)=self.aggregate_refs.get(n).cloned(){
                self.check_reference_access(n,m)?;
                let writable=match &parent{Aggregate::Record(_,w,_)|Aggregate::Array(_,w,_)=>*w};
                if m&&!writable{return Err("mutable reborrow of shared aggregate reference".into());}
                if let Some(t)=annotation{let (inner,mutable)=aggregate_reference(t,self.records)?.ok_or("expected aggregate reference annotation")?;if mutable!=m||!aggregate_matches(&parent,&inner,m)?{return Err("aggregate reborrow annotation mismatch".into());}}
                let alias=match parent{Aggregate::Record(v,_,r)=>Aggregate::Record(v,m,r),Aggregate::Array(v,_,shape)=>Aggregate::Array(v,m,shape)};
                if self.static_aggregate_bindings.contains(n){self.static_aggregate_bindings.insert(name.into());}self.aggregate_refs.insert(name.into(),alias);self.reborrows.insert(name.into(),(n.into(),m));return Ok(true);
            }
            if let Some(layout)=self.box_layouts.get(n).cloned(){
                // A boxed record bundle carries one address and scalar type per
                // leaf. The layout supplies physical byte offsets, while typed
                // indirect stores preserve each leaf's natural width.
                let (base,_,writable)=self.box_binding(n).ok_or("borrow of moved Box")?;
                if m&&!writable{return Err("mutable aggregate borrow requires mutable Box".into());}
                if let Some(t)=annotation{let inner=if m{t.strip_prefix("&mut ")}else{t.strip_prefix('&')}.ok_or("aggregate reference annotation mismatch")?;if !aggregate_matches(&layout,inner,false)?{return Err("aggregate reference annotation mismatch".into());}}
                self.check_borrow_access(base,m)?;
                let alias=self.heap_reference_layout(layout,base,m);
                for (pointer,t) in aggregate_slots(&alias){let key=format!("$aggregate${name}${pointer}");self.references.insert(key,(pointer,t,m,base));}
                self.aggregate_refs.insert(name.into(),alias);return Ok(true);
            }
        }
        let Some(a)=self.aggregates.get(target).cloned() else{return Ok(false)};
        let element=if let Some(t)=annotation {Some(if m{t.strip_prefix("&mut ")}else{t.strip_prefix('&')}.ok_or("aggregate reference annotation mismatch")?)}else{None};
        let alias=match a{
            Aggregate::Record(fields,writable,record)=>{if m&&!writable{return Err("mutable aggregate reference requires mutable storage".into());}if element.is_some_and(|t|t!=record){return Err("aggregate reference annotation mismatch".into());}let mut out=HashMap::new();let mut keys:Vec<_>=fields.keys().cloned().collect();keys.sort();for k in keys{let (slot,t)=fields[&k];out.insert(k,(self.aggregate_ref_address(name,slot,t,m)?,t));}Aggregate::Record(out,m,record)},
            Aggregate::Array(values,writable,shape)=>{if m&&!writable{return Err("mutable aggregate reference requires mutable storage".into());}if let Some(t)=element{if array_annotation(t)?!=(values[0].1,shape.clone()){return Err("aggregate reference annotation mismatch".into());}}let mut out=vec![];for (slot,t) in values{out.push((self.aggregate_ref_address(name,slot,t,m)?,t));}Aggregate::Array(out,m,shape)}
        };self.aggregate_refs.insert(name.into(),alias);Ok(true)
    }
    // Evaluate the RHS before resolving the destination, so a consuming call cannot
    // leave a stale heap address alive across the assignment.
    fn projected_assignment(&mut self,place:&Expr,expr:&Expr,operator:Option<char>)->Result<bool,String>{
        let name=match place{Expr::Field(n,_)|Expr::Index(n,_)=>n,_=>return Ok(false)};
        if !self.box_layouts.contains_key(name)&&!self.aggregate_refs.contains_key(name){return Ok(false);}
        let ty=self.hint(place).ok_or("invalid aggregate projection")?;
        let (rhs,rt)=self.contextual(expr,Some(ty))?;
        if rt!=ty{return Err("aggregate assignment type mismatch".into());}
        let (pointer,actual)=self.aggregate_ref_place(place,true)?.ok_or("missing aggregate projection")?;
        if actual!=ty{return Err("aggregate projection type mismatch".into());}
        let value=if let Some(op)=operator{let lhs=self.assign();self.operations.push(Op::IndirectLoad{id:lhs,pointer,ty});let id=self.assign();self.operations.push(arithmetic_op(id,op,lhs,rhs,ty)?);id}else{rhs};
        self.operations.push(Op::HeapStore{pointer,value,ty});Ok(true)
    }
    // Projected borrows resolve to stable, independently allocated scalar slots.
    fn borrow_place(&self, name:&str)->Result<(usize,Type,bool),String>{
        if let Some((n,f))=name.split_once('.') {if let Some(Aggregate::Record(fields,m,_))=self.aggregates.get(n){let (id,t)=fields.get(f).copied().ok_or("unknown borrowed field")?;return Ok((id,t,*m));}}
        if let Some((n,indices))=name.split_once('['){if let Some(Aggregate::Array(values,m,shape))=self.aggregates.get(n){let indices=indices.split('[').collect::<Vec<_>>();if indices.len()!=shape.len(){return Err("borrow requires scalar array element".into());}let mut flat=0;for (k,len) in indices.into_iter().zip(shape){let k=index_literal(k)?;if k>=*len{return Err("borrow index out of bounds".into());}flat=flat*len+k;}let (id,t)=values[flat];return Ok((id,t,*m));}}
        self.variables.get(name).copied().ok_or("reference requires a scalar local or scalar aggregate element".into())
    }
    // Box pointees already have a stable heap address. Their owning pointer slot is the borrow origin.
    fn static_type(&self,n:&str)->Option<Type>{if self.variables.contains_key(n)||self.aggregates.contains_key(n)||self.references.contains_key(n)||self.aggregate_refs.contains_key(n)||self.boxes.contains_key(n){return None;}self.statics.get(n).and_then(|d|Type::parse(&d.ty).ok())}
    // Describe a constant projection without emitting IR. Static arrays are
    // row-major; a prefix of indices selects a contiguous range of slots.
    fn static_projection_layout(&self, target: &str) -> Result<Option<(String,Aggregate)>,String> {
        let Some((name,indices))=target.split_once('[') else {return Ok(None)};
        let layout=if self.static_aggregate_bindings.contains(name) {
            self.aggregate_refs.get(name).cloned()
        } else { self.static_aggregate_layout(name)? };
        let Some(Aggregate::Array(values,_,shape))=layout else {return Ok(None)};
        let indices:Vec<_>=indices.split('[').collect();
        if indices.len()>=shape.len(){return Ok(None);}
        let mut flat=0usize;
        for (index,len) in indices.iter().zip(&shape){let index=index_literal(index)?;if index>=*len{return Err("static subarray projection out of bounds".into());}flat=flat.checked_mul(*len).and_then(|v|v.checked_add(index)).ok_or("static subarray projection overflow")?;}
        let remaining=shape[indices.len()..].to_vec();
        let count=remaining.iter().try_fold(1usize,|a,n|a.checked_mul(*n)).ok_or("static subarray size overflow")?;
        let start=flat.checked_mul(count).ok_or("static subarray projection overflow")?;
        let end=start.checked_add(count).ok_or("static subarray projection overflow")?;
        let slots=values.get(start..end).ok_or("static subarray projection out of bounds")?.to_vec();
        Ok(Some((name.into(),Aggregate::Array(slots,false,remaining))))
    }
    fn inferred_static_projection_scalar(&self,target:&str)->Result<Option<Type>,String>{
        let name=target.split(['.','[']).next().unwrap_or(target);
        if name==target{return Ok(None);}
        let layout=if self.static_aggregate_bindings.contains(name){self.aggregate_refs.get(name).cloned()}else{self.static_aggregate_layout(name)?};
        Ok(match layout {
            Some(Aggregate::Record(fields,_,record)) if !record.starts_with("$wide_") => target.split_once('.').and_then(|(_,field)|fields.get(field)).map(|v|v.1),
            Some(Aggregate::Array(values,_,shape)) if target.split_once('[').is_some_and(|(_,i)|i.split('[').count()==shape.len()) => values.first().map(|v|v.1),
            _=>None,
        })
    }
    // Scalar parameter origins are stable ABI identities, not the current
    // pointer slot. A joined binding may refer to several distinct inputs.
    // Unknown origins cannot prove a declared lifetime relationship.
    fn proven_return_scalar(&self,name:&str,ty:Type,writable:bool)->bool {
        let Some(&(slot,actual,mutable,_))=self.references.get(name) else{return false};
        if actual!=ty||mutable!=writable{return false;}
        loop_predecessor_origins(name,slot,ty,writable,&self.references,&self.reborrows,&self.heap_field_loans)
            .is_ok_and(|origins|origins.iter().all(|(origin,_,_)|
                self.scalar_return_origin.contains(origin)||(!writable&&*origin==STATIC_ORIGIN)))
    }
    // A static lifetime requires every possible backing origin to be static.
    fn proven_static_scalar(&self,name:&str)->bool {
        let Some(&(slot,ty,false,STATIC_ORIGIN))=self.references.get(name) else{return false};
        loop_predecessor_origins(name,slot,ty,false,&self.references,&self.reborrows,&self.heap_field_loans)
            .is_ok_and(|origins|origins.iter().all(|(origin,_,_)|*origin==STATIC_ORIGIN))
    }
    fn inferred_static_inner(&self, e: &Expr) -> Result<Option<String>, String> {
        fn scalar(t: Type) -> String { format!("{t:?}").to_ascii_lowercase() }
        fn aggregate(a: &Aggregate) -> String {
            match a {
                Aggregate::Record(_,_,r) => r.clone(),
                Aggregate::Array(v,_,shape) => shape.iter().rev().fold(scalar(v[0].1), |t,n| format!("[{t};{n}]")),
            }
        }
        Ok(match e {
            Expr::If(_,a,b) => match (self.inferred_static_inner(a)?,self.inferred_static_inner(b)?) {
                (Some(a),Some(b)) if a==b => Some(a),
                (Some(_),Some(_)) => return Err("conditional static reference type mismatch".into()),
                (Some(_),None)|(None,Some(_)) => return Err("conditional reference requires proven static provenance in every branch".into()),
                _ => None,
            },
            Expr::Borrow(n,false) => {
                if let Some(parent)=n.strip_prefix("$box_deref$") {
                    self.inferred_static_inner(&Expr::Name(parent.into()))?
                } else if let Some(t)=self.static_type(n) { Some(scalar(t)) }
                else if let Some(a)=self.static_aggregate_layout(n)? { Some(aggregate(&a)) }
                else if let Some((_,a))=self.static_projection_layout(n)? { Some(aggregate(&a)) }
                else { self.inferred_static_projection_scalar(n)?.map(scalar) }
            },
            Expr::Name(n) => {
                if let Some(r)=self.references.get(n).filter(|_|self.proven_static_scalar(n)) { Some(scalar(r.1)) }
                else if self.static_aggregate_bindings.contains(n) { self.aggregate_refs.get(n).map(aggregate) }
                else { None }
            },
            Expr::Call(n,_) => self.static_returns.get(n).copied().map(scalar).or_else(||self.static_aggregate_returns.get(n).cloned()),
            _ => None,
        })
    }
    // Reserved origin: immutable storage proven to outlive every function frame.
    // Unknown origins use usize::MAX; ordinary scalar inputs use stable ABI ids.
    // Evaluate each branch separately. A conditional reference has static
    // provenance only when *every* reachable value is independently proven
    // static; testing the annotation or only the selected branch is unsound.
    fn static_scalar_return_pointer(&mut self, expr:&Expr, expected:Type)->Result<usize,String>{
        match expr {
            Expr::If(condition,yes,no)=>{
                let (test,ty)=self.expression(condition)?;
                if ty!=Type::Bool{return Err("static reference condition must be bool".into());}
                let otherwise=self.next_label;
                let end=otherwise+1;
                self.next_label+=2;
                self.operations.push(Op::BranchFalse{value:test,label:otherwise});
                let left=self.conditional_static_scalar(yes,expected)?;
                let result=self.assign();
                self.operations.push(Op::Copy{id:result,value:left});
                self.operations.push(Op::Jump{label:end});
                self.operations.push(Op::Label{label:otherwise});
                let right=self.conditional_static_scalar(no,expected)?;
                self.operations.push(Op::Copy{id:result,value:right});
                self.operations.push(Op::Label{label:end});
                Ok(result)
            }
            Expr::Borrow(n,false) if self.static_type(n)==Some(expected)=>Ok(self.static_address(n)),
            Expr::Name(n) if self.proven_static_scalar(n)&&self.references[n].1==expected=>{
                self.check_reference_access(n,false)?;
                Ok(self.references[n].0)
            }
            Expr::Borrow(n,false) if n.strip_prefix("$box_deref$").is_some_and(|p|self.proven_static_scalar(p)&&self.references[p].1==expected)=>{
                let parent=n.strip_prefix("$box_deref$").unwrap();
                self.check_reference_access(parent,false)?;
                Ok(self.references[parent].0)
            }
            Expr::Call(n,args) if self.static_returns.get(n)==Some(&expected)=>{
                let inputs=self.call_inputs(n,args)?;
                let id=self.assign();
                self.operations.push(Op::Call{id:Some(id),name:n.clone(),args:inputs});
                Ok(id)
            }
            Expr::Borrow(target,false)=>{
                if let Some((pointer,actual))=self.direct_static_projection(target)?{
                    if actual==expected{return Ok(pointer);}
                    return Err("static scalar projection type mismatch".into());
                }
                if let Some((parent,pointer,actual,_))=self.projected_reborrow(target,false)?{
                    if matches!(self.aggregate_refs.get(&parent),Some(Aggregate::Record(_,_,r)) if r.starts_with("$wide_")){
                        return Err("wide scalar has no public reference fields".into());
                    }
                    if self.static_aggregate_bindings.contains(&parent)&&actual==expected{return Ok(pointer);}
                }
                Err("static scalar projection requires proven static storage and matching type".into())
            },
            _=>Err("static return requires proven immutable static storage in every branch".into()),
        }
    }
    fn direct_static_projection(&mut self,target:&str)->Result<Option<(usize,Type)>,String>{
        let (name,field,indices)=if let Some((name,field))=target.split_once('.'){
            (name,Some(field),None)
        }else if let Some((name,indices))=target.split_once('['){
            (name,None,Some(indices))
        }else{return Ok(None)};
        let Some(layout)=self.static_aggregate_layout(name)? else{return Ok(None)};
        let (offset,ty)=match (layout,field,indices){
            (Aggregate::Record(_,_,record),_,_) if record.starts_with("$wide_")=>return Err("wide scalar has no public reference fields".into()),
            (Aggregate::Record(fields,_,_),Some(field),None)=>*fields.get(field).ok_or("unknown static record field")?,
            (Aggregate::Array(values,_,shape),None,Some(indices))=>{
                let indices:Vec<_>=indices.split('[').collect();
                if indices.len()!=shape.len(){return Err("static reference requires scalar array projection".into());}
                let mut flat=0usize;
                for (index,len) in indices.into_iter().zip(shape){let index=index_literal(index)?;if index>=len{return Err("static array projection out of bounds".into());}flat=flat.checked_mul(len).and_then(|v|v.checked_add(index)).ok_or("static array projection overflow")?;}
                *values.get(flat).ok_or("static array projection out of bounds")?
            },
            _=>return Err("invalid static aggregate projection".into()),
        };
        let base=self.static_address(name);Ok(Some((self.heap_offset(base,offset),ty)))
    }
    fn static_address(&mut self,n:&str)->usize{let id=self.assign();self.operations.push(Op::Call{id:Some(id),name:format!("$static${n}"),args:vec![]});id}
    fn scalar_borrow_place(&mut self,target:&str)->Result<(usize,Type,bool,bool),String>{if let Some(t)=self.static_type(target){let p=self.static_address(target);return Ok((p,t,false,true));}if let Some(n)=target.strip_prefix("$box_deref$"){let (p,t,m)=self.box_binding(n).ok_or("borrow of moved or non-owned Box")?;if t==Type::Unit{return Err("whole aggregate Box borrow unsupported".into());}Ok((p,t,m,true))}else{let (base,t,m)=self.borrow_place(target)?;Ok((base,t,m,false))}}
    fn raw_value(&self,e:&Expr)->Option<(usize,Type)>{if let Expr::Name(n)=e{self.references.get(&format!("$raw${n}")).map(|r|(r.0,r.1))}else{None}}
    fn heap_allocation_identity(&mut self,site:&Expr)->usize {
        self.heap_allocation_slots.get(&(site as *const Expr as usize)).copied().unwrap_or_else(||self.assign())
    }
    fn heap_offset(&mut self,base:usize,offset:usize)->usize{if offset==0{return base;}let rhs=self.usize_constant(offset);let id=self.assign();self.operations.push(Op::Binary{id,operator:'+',lhs:base,rhs});id}
    fn aggregate_box_expr(&self,e:&Expr)->bool{match e{Expr::Name(n)=>self.box_layouts.contains_key(n),Expr::Call(n,_) if self.box_return_layouts.contains_key(n)=>true,Expr::Call(n,a) if n=="$box_new"&&a.len()==1=>self.is_record(&a[0])||self.is_array(&a[0])||matches!(a[0],Expr::Array(..)|Expr::Repeat(..)),_=>false}}
    fn aggregate_box_value(&mut self,e:&Expr,annotation:Option<&str>,hint:Option<Type>)->Result<(usize,Aggregate),String>{
        let (pointer,layout)=match e{
            Expr::Name(n)=>{let layout=self.box_layouts.get(n).cloned().ok_or("expected aggregate Box")?;let (p,_)=self.owned_value(e,Some(Type::Unit))?;(p,layout)},
            Expr::Call(n,_) if self.box_return_layouts.contains_key(n)=>{let layout=box_layout(&format!("Box<{}>",self.box_return_layouts[n]),self.records,self.record_bytes)?.ok_or("missing boxed return layout")?;let (p,_)=self.owned_value(e,Some(Type::Unit))?;(p,layout)},
            Expr::Call(n,a) if n=="$box_new"&&a.len()==1=>{
                let value=&a[0];
                let (layout,values)=if self.is_record(value){let (record,fields)=self.record_snapshot(value)?;let layout=box_layout(&format!("Box<{record}>"),self.records,self.record_bytes)?.ok_or("missing boxed record layout")?;let Aggregate::Record(offsets,_,_)=&layout else{unreachable!()};let mut keys:Vec<_>=fields.keys().cloned().collect();keys.sort();let values=keys.into_iter().map(|k|{let (v,t)=fields[&k];(offsets[&k].0,v,t)}).collect::<Vec<_>>();(layout,values)}else{
                    let (values,shape)=if self.is_array(value){self.array_snapshot(value)?}else{let shape=array_shape(value)?;if shape.is_empty()||shape.contains(&0)||shape.iter().try_fold(1usize,|a,b|a.checked_mul(*b)).unwrap_or(usize::MAX)>256{return Err("invalid boxed array size".into());}let element=annotation.map(array_annotation).transpose()?.map(|v|v.0).or(hint);(self.array_values(value,element)?,shape)};
                    if values.is_empty()||values.len()>256||values.iter().any(|v|v.1==Type::Unit||v.1!=values[0].1){return Err("invalid boxed array elements".into());}let layout=Aggregate::Array(values.iter().enumerate().map(|(i,v)|(i*8,v.1)).collect(),false,shape);(layout,values.into_iter().enumerate().map(|(i,(v,t))|(i*8,v,t)).collect())
                };
                if values.is_empty()||values.len()>256{return Err("invalid boxed aggregate size".into());}let p=self.heap_allocation_identity(e);self.operations.push(Op::HeapAlloc{id:p,size:None});for (offset,value,ty) in values{let pointer=self.heap_offset(p,offset);self.operations.push(Op::HeapStore{pointer,value,ty});}(p,layout)
            },_=>return Err("expected aggregate Box value".into())
        };if let Some(t)=annotation{if !aggregate_matches(&layout,t,false)?{return Err("aggregate Box type mismatch".into());}}Ok((pointer,layout))
    }
    fn same_box_layout(a:&Aggregate,b:&Aggregate)->bool{match(a,b){(Aggregate::Record(_,_,a),Aggregate::Record(_,_,b))=>a==b,(Aggregate::Array(a,_,sa),Aggregate::Array(b,_,sb))=>sa==sb&&a[0].1==b[0].1,_=>false}}
    fn owned_value(&mut self,e:&Expr,expected:Option<Type>)->Result<(usize,Type),String>{
        let (p,t)=match e {
            Expr::Name(n)=>{let protected=self.protected_boxes.contains(n);if protected&&self.loops.is_empty(){return Err("conditional move of outer Box unsupported".into());}let (p,declared,_)=self.box_binding(n).ok_or("use of moved or non-owned value")?;if expected.is_some_and(|v|v!=declared){return Err("Box type mismatch".into());}self.check_borrow_access(p,true)?;let (p,t,_)=self.boxes.get_mut(n).and_then(Option::take).ok_or("use of moved or non-owned value")?;self.set_box_initialized(n,false);if protected{self.conditional_box_owners.insert(n.clone());}(p,t)},
            Expr::Call(n,args) if n=="$box_new"=>{if args.len()!=1{return Err("Box::new expects one value".into());}let (v,t)=self.contextual(&args[0],expected)?;if t==Type::Unit{return Err("Box requires non-unit scalar".into());}let p=self.heap_allocation_identity(e);self.operations.push(Op::HeapAlloc{id:p,size:None});self.operations.push(Op::HeapStore{pointer:p,value:v,ty:t});(p,t)},
            Expr::Call(n,args) if self.box_returns.contains_key(n)=>{let t=self.box_returns[n];let args=self.call_inputs(n,args)?;let p=self.assign();self.operations.push(Op::Call{id:Some(p),name:n.clone(),args});(p,t)},
            _=>return Err("expected owned Box value".into()),
        };if expected.is_some_and(|v|v!=t){return Err("Box type mismatch".into());}Ok((p,t))
    }
    fn box_binding(&self,n:&str)->Option<(usize,Type,bool)>{
        let n=n.strip_prefix("$unsafe$").unwrap_or(n);
        if self.conditional_box_owners.contains(n){return None;}
        self.boxes.get(n).copied().flatten()
    }
    fn set_box_initialized(&mut self,name:&str,initialized:bool){
        if let Some(&flag)=self.box_drop_flags.get(name){
            let value=self.assign();
            self.operations.push(Op::Constant{id:value,value:i32::from(initialized)});
            self.operations.push(Op::Copy{id:flag,value});
        }
    }
    fn register_box_initialized(&mut self,name:&str){
        let flag=self.assign();
        self.operations.push(Op::Constant{id:flag,value:1});
        self.box_drop_flags.insert(name.to_string(),flag);
    }
    // Validate every reachable predecessor against the lexical owner slot,
    // independently of its abstract availability or cleanup obligation.
    fn box_flow_join(&self,before:&HashMap<String,Option<(usize,Type,bool)>>,
        predecessors:&[(bool,&HashMap<String,Option<(usize,Type,bool)>>,&HashSet<String>)],
    )->Result<HashMap<String,OwnershipState>,String>{
        for (ends,boxes,uncertain) in predecessors {
            if *ends {continue;}
            for name in before.keys() {
                match boxes.get(name) {
                    Some(Some(owner)) if self.box_slots.get(name)==Some(owner)=>{},
                    // A nested conditional may leave a freshly reinitialized
                    // owner carrying the branch-local value identity.  The
                    // lexical slot is the ownership identity that survives
                    // the join; accept only a concrete live value with the
                    // same declared type and mutability, and let
                    // `apply_box_ownership` restore that canonical slot.
                    Some(Some(owner)) if self.box_slots.get(name)
                        .is_some_and(|slot| slot.1==owner.1 && slot.2==owner.2)
                        && !self.box_slots.iter().any(|(other,slot)|
                            other!=name && slot.0==owner.0)=>{},
                    Some(None) if !uncertain.contains(name)=>{},
                    _=>return Err("control-flow Box ownership identities disagree".into()),
                }
            }
        }
        Ok(box_ownership_join(before,predecessors))
    }
    // Materialize a may-state without granting access to a maybe-moved owner.
    // A live alternative must retain its stable pointer slot for runtime drop.
    fn apply_box_ownership(&mut self,states:&HashMap<String,OwnershipState>)->Result<(),String>{
        for (name,state) in states {
            if state.0.is_empty(){continue;}
            let available=state.0.contains(&OwnerStatus::Available);
            let owner=if available {
                Some(*self.box_slots.get(name).ok_or("missing lexical Box owner slot")?)
            }else{None};
            if available && !state.definitely_available() {
                if !self.box_drop_flags.contains_key(name){
                    return Err("conditional Box consumption without runtime drop state unsupported".into());
                }
                self.conditional_box_owners.insert(name.clone());
            }else{
                self.conditional_box_owners.remove(name);
            }
            self.boxes.insert(name.clone(),owner);
        }
        Ok(())
    }
    fn consume_box_for_drop(&mut self,name:&str)->Result<usize,String>{
        let (pointer,_,_)=self.box_binding(name).ok_or("drop of moved or non-owned Box")?;
        self.check_borrow_access(pointer,true)?;
        self.boxes.get_mut(name).and_then(Option::take).ok_or("drop of moved or non-owned Box")?;
        self.set_box_initialized(name,false);
        Ok(pointer)
    }
    fn free_box_if_initialized(&mut self,name:&str,pointer:usize){
        if let Some(&flag)=self.box_drop_flags.get(name){
            let skip=self.next_label;self.next_label+=1;
            self.operations.push(Op::BranchFalse{value:flag,label:skip});
            self.operations.push(Op::HeapFree{pointer,size:None});
            self.operations.push(Op::Label{label:skip});
        }else{
            self.operations.push(Op::HeapFree{pointer,size:None});
        }
    }
    fn free_boxes_except(&mut self,keep:&HashSet<String>){
        let mut owners:Vec<_>=self.boxes.iter().filter(|(name,_)|!keep.contains(*name))
            .filter_map(|(name,value)|value.map(|v|(name.clone(),v.0))).collect();
        owners.sort_unstable_by(|a,b|b.1.cmp(&a.1));
        for (name,pointer) in owners {self.free_box_if_initialized(&name,pointer);}
    }
    // Lexical child loans suspend conflicting access through their immediate parent.
    fn check_reference_access(&self,name:&str,write:bool)->Result<(),String>{
        let name=name.strip_prefix("$unsafe$").unwrap_or(name);
        if self.reborrows.values().any(|(parent,exclusive)|parent==name&&(write||*exclusive)){return Err("conflicting access through reborrowed reference".into());}Ok(())
    }
    // A scalar child of an aggregate reserves only its selected address slot.
    // Whole children and dynamic projections conservatively reserve the entire parent.
    fn check_projected_reference_access(&self,name:&str,pointer:usize,ty:Type,write:bool)->Result<(),String>{
        for (child,(parent,exclusive)) in &self.reborrows {
            if parent!=name || !(write||*exclusive){continue;}
            let key=child.strip_prefix("$region$").map(|suffix|format!("$aggregate${suffix}"));
            let entry=self.references.get(child).or_else(||key.as_ref().and_then(|k|self.references.get(k)));
            let Some(&(slot,t,_,origin))=entry else{return Err("conflicting projected reborrow".into());};
            if slot==pointer{return Err("conflicting projected reborrow".into());}
            if self.aggregate_refs.get(name).is_some_and(|a|aggregate_slots(a).iter().any(|v|v.0==slot)){continue;}
            let span=self.heap_field_loans.get(child).or_else(||key.as_ref().and_then(|k|self.heap_field_loans.get(k))).map(|o|scalar_byte_layout(t).map(|(size,_)|(*o,size))).transpose()?;
            // A reassigned scalar has its own pointer slot; compare its backing
            // loan instead of assuming that every non-leaf slot aliases all fields.
            if origin==usize::MAX{return Err("conflicting projected reborrow".into());}
            let requested=self.projected_call_loans(name,pointer,ty,write)?;
            let mut prior=vec![(origin,span,*exclusive)];
            Self::reserve_call_loans(&mut prior,&requested).map_err(|_|"conflicting projected reborrow".to_string())?;
        }
        Ok(())
    }
    // Compare half-open byte spans, not just the starting field offsets.
    // A checked end is required: wrapping an end address would otherwise make
    // two overlapping projected loans appear disjoint.
    fn loan_byte_ranges_overlap(left:usize,left_size:usize,right:usize,right_size:usize)->Result<bool,String>{
        let left_end=left.checked_add(left_size).ok_or("heap field offset overflow")?;
        let right_end=right.checked_add(right_size).ok_or("heap field offset overflow")?;
        Ok(left<right_end && right<left_end)
    }
    fn check_heap_field_access(&self,base:usize,offset:usize,ty:Type,write:bool)->Result<(),String>{
        let size=scalar_byte_layout(ty)?.0;
        for (key,(_,borrowed_ty,exclusive,origin)) in &self.references {
            if *origin!=base || !(write||*exclusive) {continue;}
            // A whole-object loan has no field offset and overlaps every projection.
            let Some(&borrowed_offset)=self.heap_field_loans.get(key) else {
                return Err("conflicting heap field loan".into());
            };
            let borrowed_size=scalar_byte_layout(*borrowed_ty)?.0;
            if Self::loan_byte_ranges_overlap(offset,size,borrowed_offset,borrowed_size)? {
                return Err("conflicting heap field loan".into());
            }
        }
        Ok(())
    }
    fn heap_field_borrow(&mut self,target:&str,m:bool)->Result<Option<(usize,Type,usize,usize)>,String>{
        let Some((name,field))=target.split_once('.') else{return Ok(None)};
        let Some(Aggregate::Record(fields,_,_))=self.box_layouts.get(name) else{return Ok(None)};
        let (offset,t)=*fields.get(field).ok_or("unknown boxed field")?;
        let (base,_,writable)=self.box_binding(name).ok_or("borrow of moved Box")?;
        if m&&!writable{return Err("mutable borrow of immutable Box".into());}
        self.check_heap_field_access(base,offset,t,m)?;Ok(Some((self.heap_offset(base,offset),t,base,offset)))
    }
    // A scalar returned from an aggregate may select any leaf. Resolve the
    // aggregate's backing loans through its reborrow ancestry, not the newly
    // allocated result pointer. Unknown field selection reserves whole origins.
    fn aggregate_return_origins(&self, name:&str)->Result<Vec<usize>,String>{
        let mut current=name;
        let mut seen=HashSet::new();
        loop {
            if !seen.insert(current){return Err("cyclic aggregate return ancestry".into());}
            let prefix=format!("$aggregate${current}$");
            let mut origins:Vec<_>=self.references.iter().filter_map(|(key,r)|key.starts_with(&prefix).then_some(r.3)).collect();
            if !origins.is_empty(){origins.sort_unstable();origins.dedup();return Ok(origins);}
            if self.static_aggregate_bindings.contains(current){return Ok(vec![STATIC_ORIGIN]);}
            if let Some((parent,_))=self.reborrows.get(current){current=parent;continue;}
            // Aggregate parameters have no local backing loan entries.
            if self.aggregate_refs.contains_key(current){return Ok(vec![usize::MAX]);}
            return Err("missing aggregate return provenance".into());
        }
    }
    fn projected_reborrow(&mut self,target:&str,m:bool)->Result<Option<(String,usize,Type,usize)>,String>{
        let (name,place)=if let Some((n,f))=target.split_once('.') {(n,Expr::Field(n.into(),f.into()))}else if let Some((n,indices))=target.split_once('['){(n,Expr::Index(n.into(),indices.split('[').map(|k|Expr::Integer(k.into())).collect()))}else{return Ok(None)};
        if !self.aggregate_refs.contains_key(name){return Ok(None);}
        let (pointer,t)=self.aggregate_ref_place(&place,m)?.ok_or("missing reference projection")?;
        let loans=self.projected_call_loans(name,pointer,t,m)?;
        let base=loans.first().ok_or("missing projected storage origin")?.0;
        Ok(Some((name.into(),pointer,t,base)))
    }
    fn deref_binding(&self,n:&str)->Option<&(usize,Type,bool,usize)>{if let Some(n)=n.strip_prefix("$unsafe$"){self.references.get(&format!("$raw${n}")).or_else(||self.references.get(n))}else{self.references.get(n)}}
    fn check_borrow_access(&self,slot:usize,write:bool)->Result<(),String>{if self.references.values().any(|r|r.3==slot&&(write||r.2)){Err("conflicting access to borrowed storage".into())}else{Ok(())}}
    fn is_record(&self,e:&Expr)->bool {match e {
        Expr::Record(..)=>true,
        Expr::Name(n)=>matches!(self.aggregates.get(n),Some(Aggregate::Record(..))),
        Expr::Call(n,_)=>self.record_returns.contains_key(n),
        Expr::If(_,a,b)=>self.is_record(a)&&self.is_record(b),
        Expr::Field(n,path)=>{
            let Some(Aggregate::Record(_,_,root))=self.aggregates.get(n).or_else(||self.aggregate_refs.get(n)) else { return false; };
            let mut cur=root.as_str();
            for comp in path.split('.') {
                let Some(next)=self.record_declarations.get(cur).and_then(|f|f.get(comp)) else { return false; };
                if !self.record_declarations.contains_key(next) { return false; }
                cur=next.as_str();
            }
            true
        }
        _=>false
    }}
    // Expand nested record literals to the scalar-leaf representation used by the IR.
    // The parent record's declared nested type is checked before copying any slots;
    // sharing a leaf shape alone does not make two record types interchangeable.
    fn record_literal_leaves(&mut self, record:&str, fields:&[(String,Expr)], prefix:&str,
        declared:&HashMap<String,HashMap<String,String>>, out:&mut HashMap<String,(usize,Type)>) -> Result<(),String> {
        let expected=declared.get(record).ok_or("unknown nested struct")?;
        let mut seen=HashSet::new();
        for (field,expr) in fields {
            if !seen.insert(field.as_str()){return Err("duplicate nested struct field".into());}
            let annotation=expected.get(field).ok_or("unknown nested struct field")?;
            let path=format!("{prefix}{field}");
            if declared.contains_key(annotation) {
                match expr {
                    Expr::Record(actual,values) if actual==annotation => {
                        self.record_literal_leaves(actual,values,&format!("{path}."),declared,out)?;
                    }
                    Expr::Name(_) | Expr::Call(..) | Expr::Field(..) => {
                        let (actual,values)=self.record_snapshot(expr)?;
                        if &actual!=annotation{return Err("nested struct field type mismatch".into());}
                        for (leaf,value) in values {if out.insert(format!("{path}.{leaf}"),value).is_some(){return Err("duplicate nested leaf".into());}}
                    }
                    _=>return Err("nested struct field requires matching record".into()),
                }
            } else {
                let ty=Type::parse(annotation)?;
                let (value,actual)=self.contextual(expr,Some(ty))?;
                if actual!=ty||out.insert(path,(value,ty)).is_some(){return Err("nested struct field type mismatch".into());}
            }
        }
        if seen.len()!=expected.len(){return Err("missing nested struct fields".into());}
        Ok(())
    }
    // Every record owns independent scalar slots, including immutable bindings.
    fn record_snapshot(&mut self,e:&Expr)->Result<(String,HashMap<String,(usize,Type)>),String>{
        let (record,values)=match e {
            Expr::Name(n)=>match self.aggregates.get(n){Some(Aggregate::Record(v,_,r))=>(r.clone(),v.clone()),_=>return Err("expected struct value".into())},
            Expr::Field(n,path)=>{
                let (fields,root,is_ref)=if let Some(Aggregate::Record(f,_,r))=self.aggregates.get(n) {
                    (f.clone(),r.clone(),false)
                } else if let Some(Aggregate::Record(f,_,r))=self.aggregate_refs.get(n) {
                    self.check_reference_access(n,false)?;
                    (f.clone(),r.clone(),true)
                } else {
                    return Err("expected record projection".into());
                };
                let mut record=root;
                for component in path.split('.') {
                    let next=self.record_declarations.get(&record).and_then(|fields|fields.get(component)).ok_or("unknown record projection")?;
                    if !self.record_declarations.contains_key(next){return Err("expected nested record projection".into());}
                    record=next.clone();
                }
                let prefix=format!("{path}.");
                let mut values=HashMap::new();
                let mut keys:Vec<_>=fields.keys().filter(|k|k.starts_with(&prefix)).cloned().collect();
                keys.sort();
                for name in keys {
                    let leaf=name.strip_prefix(&prefix).unwrap().to_owned();
                    let (slot,ty)=fields[&name];
                    if is_ref {
                        let id=self.assign();
                        self.operations.push(Op::IndirectLoad{id,pointer:slot,ty});
                        values.insert(leaf,(id,ty));
                    } else {
                        values.insert(leaf,(slot,ty));
                    }
                }
                if values.len()!=self.records[&record].len(){return Err("incomplete nested record projection".into());}
                (record,values)
            },
            Expr::Record(r,fields)=>{let mut values=HashMap::new();self.record_literal_leaves(r,fields,"",self.record_declarations,&mut values)?;if values.len()!=self.records.get(r).ok_or("unknown struct")?.len(){return Err("invalid nested struct layout".into());}(r.clone(),values)},
            Expr::If(cond,yes,no)=>{
                let (cv,ct)=self.expression(cond)?;
                if ct!=Type::Bool{return Err("if condition must be bool".into());}
                let otherwise=self.next_label;let end=otherwise+1;self.next_label+=2;
                self.operations.push(Op::BranchFalse{value:cv,label:otherwise});
                let (r_yes,v_yes)=self.record_snapshot(yes)?;
                let mut keys:Vec<_>=v_yes.keys().cloned().collect();keys.sort();
                let mut merged=HashMap::new();
                for k in &keys{let (src,t)=v_yes[k];let dest=self.assign();self.operations.push(Op::Copy{id:dest,value:src});merged.insert(k.clone(),(dest,t));}
                self.operations.push(Op::Jump{label:end});
                self.operations.push(Op::Label{label:otherwise});
                let (r_no,v_no)=self.record_snapshot(no)?;
                if r_yes!=r_no{return Err("if branches must have matching struct types".into());}
                for k in &keys{let (src,t)=v_no[k];let (dest,dt)=merged[k];if t!=dt{return Err("if branch struct leaf mismatch".into());}self.operations.push(Op::Copy{id:dest,value:src});}
                self.operations.push(Op::Label{label:end});
                return Ok((r_yes,merged));
            }
            Expr::Call(n,args)=>{let r=self.record_returns.get(n).ok_or("expected struct return")?.clone();let mut keys:Vec<_>=self.records[&r].keys().cloned().collect();keys.sort();let mut inputs=self.call_inputs(n,args)?;let mut slots=vec![];for _ in &keys{let id=self.assign();self.operations.push(Op::UnsignedConstant{id,value:0,ty:Type::Usize});slots.push(id);}slots.reverse();let pointer=self.assign();self.operations.push(Op::Address{id:pointer,base:slots[0]});inputs.push(pointer);self.operations.push(Op::Call{id:None,name:n.clone(),args:inputs});let mut values=HashMap::new();for (k,slot) in keys.into_iter().zip(slots){let t=self.records[&r][&k];let id=self.assign();self.operations.push(Op::Cast{id,value:slot,from:Type::Usize,to:t,raw:true});values.insert(k,(id,t));}(r,values)},
            _=>return Err("expected struct value".into())
        };let mut out=HashMap::new();let mut keys:Vec<_>=values.keys().collect();keys.sort();for k in keys{let (value,t)=values[k];self.check_borrow_access(value,false)?;let id=self.assign();self.operations.push(Op::Copy{id,value});out.insert(k.clone(),(id,t));}Ok((record,out))
    }
    // Snapshot array values before writing any destination slots.
    fn array_source(&self,e:&Expr)->Option<(String,Vec<Expr>,Vec<usize>)>{
        let (name,indices)=match e{Expr::Name(n)=>(n,vec![]),Expr::Index(n,i)=>(n,i.clone()),_=>return None};
        match self.aggregates.get(name){Some(Aggregate::Array(_,_,shape)) if indices.len()<shape.len()=>Some((name.clone(),indices.clone(),shape[indices.len()..].to_vec())),_=>None}
    }
    fn is_array(&self,e:&Expr)->bool {self.array_source(e).is_some() || matches!(e,Expr::Call(n,_) if self.return_shapes.get(n).is_some_and(|s|!s.is_empty()))}
    fn array_snapshot(&mut self,e:&Expr)->Result<(Vec<(usize,Type)>,Vec<usize>),String>{
        if let Expr::Call(name,args)=e {let shape=self.return_shapes.get(name).cloned().ok_or("unknown function")?;if !shape.is_empty(){let ty=self.signatures[name].1;let mut inputs=self.call_inputs(name,args)?;let mut values=vec![];for _ in 0..shape.iter().product::<usize>(){let id=self.assign();self.operations.push(Op::UnsignedConstant{id,value:0,ty:Type::Usize});values.push((id,ty));}values.reverse();let pointer=self.assign();self.operations.push(Op::Address{id:pointer,base:values[0].0});inputs.push(pointer);self.operations.push(Op::Call{id:None,name:name.clone(),args:inputs});for (slot,_) in &mut values {let id=self.assign();self.operations.push(Op::Cast{id,value:*slot,from:Type::Usize,to:ty,raw:true});*slot=id;}return Ok((values,shape));}}
        let (name,indices,shape)=self.array_source(e).ok_or("expected array value")?;
        let mut out=vec![];
        // Evaluate each dynamic prefix once, then reuse its scalar slot via a temporary binding.
        let mut prefix=vec![];let mut temps=vec![];
        for e in indices{if matches!(e,Expr::Integer(_)){prefix.push(e);}else{let (id,ty)=self.expression(&e)?;let n=format!("$array_index_{id}");self.variables.insert(n.clone(),(id,ty,false));prefix.push(Expr::Name(n.clone()));temps.push(n);}}
        let result=(||{for flat in 0..shape.iter().product::<usize>(){let mut i=prefix.clone();let mut rem=flat;let mut suffix=vec![];for &dim in shape.iter().rev(){suffix.push(Expr::Integer((rem%dim).to_string()));rem/=dim;}i.extend(suffix.into_iter().rev());let (slot,ty,_)=self.array_place(&name,&i,false)?;let id=self.assign();self.operations.push(Op::Copy{id,value:slot});out.push((id,ty));}Ok((out,shape))})();
        for n in temps{self.variables.remove(&n);}result
    }
    fn array_write(&mut self,name:&str,indices:&[Expr],expr:&Expr)->Result<(),String>{
        let (dest,shape)=match self.aggregates.get(name){Some(Aggregate::Array(v,true,s))=>(v.clone(),s.clone()),_=>return Err("array assignment requires mutable array".into())};
        if indices.len()>=shape.len(){return Err("expected subarray destination".into());}
        let (values,source_shape)=if self.is_array(expr){self.array_snapshot(expr)?}else{let shape=array_shape(expr)?;let raw=self.array_values(expr,Some(dest[0].1))?;let mut values=vec![];for (slot,ty) in raw{let id=self.assign();self.operations.push(Op::Copy{id,value:slot});values.push((id,ty));}(values,shape)};
        if source_shape!=shape[indices.len()..]||values.iter().any(|v|v.1!=dest[0].1){return Err("array assignment shape or type mismatch".into());}
        let mut prefix=vec![];let mut temps=vec![];for e in indices{if matches!(e,Expr::Integer(_)){prefix.push(e.clone());}else{let (id,ty)=self.expression(e)?;let n=format!("$array_index_{id}");self.variables.insert(n.clone(),(id,ty,false));prefix.push(Expr::Name(n.clone()));temps.push(n);}}
        let result=(||{for (flat,(value,_)) in values.into_iter().enumerate(){let mut i=prefix.clone();let mut rem=flat;let mut suffix=vec![];for &dim in source_shape.iter().rev(){suffix.push(Expr::Integer((rem%dim).to_string()));rem/=dim;}i.extend(suffix.into_iter().rev());let (slot,_,indexed)=self.array_place(name,&i,true)?;if let Some((base,len,index))=indexed{self.operations.push(Op::IndexedStore{base,len,index,value});}else{self.operations.push(Op::Copy{id:slot,value});}}Ok(())})();for n in temps{self.variables.remove(&n);}result
    }
    fn array_values(&mut self,e:&Expr,hint:Option<Type>)->Result<Vec<(usize,Type)>,String>{match e{Expr::Array(items)=>{let mut out=vec![];for item in items{out.extend(self.array_values(item,hint)?);}Ok(out)},Expr::Repeat(item,n)=>{let v=self.array_values(item,hint)?;Ok(v.repeat(*n))},_=>Ok(vec![self.contextual(e,hint)?])}}
    fn array_place(&mut self,name:&str,indices:&[Expr],write:bool)->Result<(usize,Type,Option<(usize,usize,usize)>),String>{
        let (values,shape)=match self.aggregates.get(name){Some(Aggregate::Array(v,m,s)) if !write||*m=>(v.clone(),s.clone()),_=>return Err("invalid array or immutable assignment".into())};
        if indices.len()!=shape.len(){return Err("incorrect number of array indices".into());}
        if indices.iter().any(|e|!matches!(e,Expr::Integer(_))){for (slot,_) in &values{self.check_borrow_access(*slot,write)?;}}
        if shape.len()==1 && !matches!(indices[0],Expr::Integer(_)){let (index,t)=self.expression(&indices[0])?;if !matches!(t,Type::I32|Type::Usize){return Err("invalid array index type".into());}let id=self.assign();self.operations.push(Op::IndexedLoad{id,base:values[0].0,len:values.len(),index});return Ok((id,values[0].1,Some((values[0].0,values.len(),index))));}
        let mut flat=0usize;let mut dynamic=None;
        for (e,len) in indices.iter().zip(shape){
            if let Expr::Integer(k)=e{let k=index_literal(k)?;if k>=len{return Err("array index out of bounds".into());}if dynamic.is_none(){flat=flat*len+k;continue;}}
            let (mut idx,t)=self.expression(e)?;if !matches!(t,Type::I32|Type::Usize){return Err("invalid array index type".into());}
            // Reuse the backend's checked load to validate each dimension before flattening.
            let check=self.assign();self.operations.push(Op::IndexedLoad{id:check,base:values[0].0,len,index:idx});
            if t!=Type::Usize{let id=self.assign();self.operations.push(Op::Cast{id,value:idx,from:t,to:Type::Usize,raw:false});idx=id;}
            let prev=if let Some(id)=dynamic{id}else{self.usize_constant(flat)};let width=self.usize_constant(len);let mul=self.assign();self.operations.push(Op::Binary{id:mul,operator:'*',lhs:prev,rhs:width});let id=self.assign();self.operations.push(Op::Binary{id,operator:'+',lhs:mul,rhs:idx});dynamic=Some(id);
        }
        let ty=values[0].1;if let Some(index)=dynamic{let id=self.assign();self.operations.push(Op::IndexedLoad{id,base:values[0].0,len:values.len(),index});Ok((id,ty,Some((values[0].0,values.len(),index))))}else{self.check_borrow_access(values[flat].0,write)?;Ok((values[flat].0,ty,None))}
    }
    fn usize_constant(&mut self,n:usize)->usize{let id=self.assign();self.operations.push(Op::UnsignedConstant{id,value:n as u64,ty:Type::Usize});id}
    fn stabilize_aggregate_storage(&mut self, stmt:&Stmt, aggregate:Aggregate)->Aggregate {
        let Some(slots)=self.aggregate_local_slots.get(&(stmt as *const Stmt as usize)).cloned() else{return aggregate};
        if slots.len()!=aggregate_slots(&aggregate).len(){return aggregate;}
        match aggregate {
            Aggregate::Record(mut fields,writable,record)=>{
                let mut keys:Vec<_>=fields.keys().cloned().collect();keys.sort();
                for (key,id) in keys.into_iter().zip(slots){let (value,ty)=fields[&key];self.operations.push(Op::Copy{id,value});fields.insert(key,(id,ty));}
                Aggregate::Record(fields,writable,record)
            },
            Aggregate::Array(mut values,writable,shape)=>{
                // The native stack grows downward: array element zero owns the highest slot.
                for ((value,_),id) in values.iter_mut().zip(slots.into_iter().rev()){self.operations.push(Op::Copy{id,value:*value});*value=id;}
                Aggregate::Array(values,writable,shape)
            },
        }
    }
    fn call_argument_identity(&mut self, argument:&Expr, pointer:bool)->usize {
        if let Some((p,loan))=self.call_argument_slots.get(&(argument as *const Expr as usize)) {
            if pointer{*p}else{*loan}
        }else{self.assign()}
    }
    fn assign(&mut self) -> usize {
        let n=self.next_id;
        self.next_id+=1;
        if self.diagnostics_enabled {
            let mut tally=self.diagnostic_totals.borrow_mut();
            tally.allocated_ssa.insert(n);
            tally.allocation_events+=1;
        }
        n
    }
    // Discover explicit type anchors without evaluating expressions or emitting IR.
    fn hint(&self, e: &Expr) -> Option<Type> {
        match e {
            Expr::Integer(v) => ["f32","f64","i8","u8","i16","u16","i32","i64","u32","u64","usize","isize"].iter().find(|t|v.ends_with(**t)).and_then(|t|Type::parse(t).ok()),
            Expr::Deref(n) => self.box_binding(n).map(|v|v.1).or_else(||self.deref_binding(n).map(|v|v.1)),
            Expr::Name(n) => self.variables.get(n).map(|v|v.1),
            Expr::Field(n,f) => match self.aggregates.get(n).or_else(||self.aggregate_refs.get(n)).or_else(||self.box_layouts.get(n))? { Aggregate::Record(fields,_,_)=>fields.get(f).map(|v|v.1), _=>None },
            Expr::Index(n,_) => match self.aggregates.get(n).or_else(||self.aggregate_refs.get(n)).or_else(||self.box_layouts.get(n))? { Aggregate::Array(v,_,_)=>v.first().map(|v|v.1), _=>None },
            Expr::Call(n,_) if n=="$static_bytes" || n=="$addr_of" => Some(Type::Usize),
            Expr::Call(n,_) if n=="$blitz_exit" => Some(Type::Unit),
            Expr::Call(n,_) if n=="$os_file_write" => Some(Type::Bool),
            Expr::Call(n,_) if n=="$os_file_read" => Some(Type::Isize),
            Expr::Call(n,_) if n=="$os_get_cmdline" => Some(Type::Usize),
            Expr::Call(n,_) if n=="$os_clock_ns" => Some(Type::U64),
            Expr::Call(n,_) if n=="$os_get_env" => Some(Type::Isize),
            Expr::Call(n,_) if n=="$os_stdin_read" => Some(Type::Isize),
            Expr::Call(n,_) if n=="$os_fs_remove" || n=="$os_fs_mkdir" => Some(Type::Bool),
            Expr::Call(n,_) if n=="$os_exec_cmd" => Some(Type::I32),
            Expr::Call(n,_) if n=="$os_sys_op" => Some(Type::I64),
            Expr::Call(n,_) if n=="$os_fn_addr" => Some(Type::Usize),
            Expr::Call(n,_) if n.starts_with("$deref_call$") => {let callee=n.trim_start_matches("$deref_call$");self.static_returns.get(callee).copied().or_else(||self.reference_returns.get(callee).map(|r|r.0))},
            Expr::Call(n,_) => heap_signature(n).map(|s|s.1).or_else(||self.signatures.get(n).map(|v|v.1)),
            Expr::Cast(_,t) => Type::parse(t).ok(),
            Expr::Neg(v)|Expr::Not(v) => self.hint(v),
            Expr::Binary(_,a,b)|Expr::If(_,a,b) => self.hint(a).or_else(||self.hint(b)),
            Expr::Bool(_)|Expr::Compare(..)|Expr::Logical(..)=>Some(Type::Bool),
            _=>None,
        }
    }
    fn contextual(&mut self, e:&Expr, expected:Option<Type>) -> Result<(usize,Type),String> {
        let ty=expected.or_else(||self.hint(e));
        let suffix=match ty {Some(Type::F32)=>"f32",Some(Type::F64)=>"f64",Some(Type::I8)=>"i8",Some(Type::U8)=>"u8",Some(Type::I16)=>"i16",Some(Type::U16)=>"u16",Some(Type::I32)=>"i32",Some(Type::I64)=>"i64",Some(Type::Isize)=>"isize",Some(Type::U32)=>"u32",Some(Type::U64)=>"u64",Some(Type::Usize)=>"usize",_=>""};
        match e {
            Expr::Integer(v) if self.hint(e).is_none() && !suffix.is_empty() => self.expression(&Expr::Integer(format!("{v}{suffix}"))),
            Expr::Neg(v) if matches!(v.as_ref(),Expr::Integer(_)) && self.hint(v).is_none() && !suffix.is_empty() => {
                let Expr::Integer(n)=v.as_ref() else {unreachable!()};
                self.expression(&Expr::Neg(Box::new(Expr::Integer(format!("{n}{suffix}")))))
            }
            _=>self.expression_expected(e,ty),
        }
    }
    fn conditional_value(&mut self,e:&Expr,expected:Option<Type>)->Result<(usize,Type),String>{let saved=self.protected_boxes.clone();self.protected_boxes.extend(self.boxes.keys().cloned());let result=self.contextual(e,expected);self.protected_boxes=saved;result}
    fn expression(&mut self,e:&Expr)->Result<(usize,Type),String>{self.contextual(e,None)}
    fn heap_intrinsic(&mut self,name:&str,args:&[Expr])->Result<(usize,Type),String>{
        let (params,result)=heap_signature(name).ok_or("unknown heap intrinsic")?;
        if args.len()!=params.len(){return Err("heap intrinsic argument count mismatch".into());}
        let mut values=Vec::new();
        for (expr,ty) in args.iter().zip(params){let (id,actual)=self.contextual(expr,Some(*ty))?;if actual!=*ty{return Err("heap intrinsic argument type mismatch".into());}values.push(id);}
        let id=if result==Type::Unit{usize::MAX}else{self.assign()};
        let op=match name{
 "$heap$blitz_alloc"=>Op::HeapAlloc{id,size:None},
 "$heap$blitz_alloc_bytes"=>Op::HeapAlloc{id,size:Some(values[0])},
 "$heap$blitz_free"=>Op::HeapFree{pointer:values[0],size:None},
 "$heap$blitz_free_bytes"=>Op::HeapFree{pointer:values[0],size:Some(values[1])},
 n if n.starts_with("$heap$blitz_load_")=>Op::IndirectLoad{id,pointer:values[0],ty:result},
 n if n.starts_with("$heap$blitz_store_")=>Op::HeapStore{pointer:values[0],value:values[1],ty:params[1]},_=>unreachable!()};
        self.operations.push(op);Ok((id,result))
    }
    fn expression_expected(&mut self, expr: &Expr, expected:Option<Type>) -> Result<(usize,Type), String> {
        let function_name=self.name.to_owned();
        let err=|s: String| format!("function '{}': {s}", function_name);
        if let Some((pointer,ty))=self.aggregate_ref_place(expr,false)?{let id=self.assign();self.operations.push(Op::IndirectLoad{id,pointer,ty});return Ok((id,ty));}
        match expr {
            Expr::Borrow(..)=>Err("reference creation requires a local let binding".into()),
            Expr::Deref(n)=>{if self.conditional_box_owners.contains(n){return Err("conditionally consumed Box cannot be dereferenced".into());}if let Some((pointer,ty,_))=self.box_binding(n){if ty==Type::Unit{return Err("whole aggregate Box dereference unsupported".into());}self.check_borrow_access(pointer,false)?;let id=self.assign();self.operations.push(Op::IndirectLoad{id,pointer,ty});return Ok((id,ty));}self.check_reference_access(n,false)?;let (pointer,ty,_,_)=self.deref_binding(n).copied().ok_or("unknown local reference or raw pointer dereference outside unsafe")?;if ty==Type::Unit{return Err("wide raw pointer dereference requires typed wide lowering".into());}let id=self.assign();self.operations.push(Op::IndirectLoad{id,pointer,ty});Ok((id,ty))},
            Expr::Call(n,args) if n.starts_with("$deref_call$") => {
                let callee=n.trim_start_matches("$deref_call$");
                // A non-static reference return is sound to consume immediately: call_inputs
                // validates the input borrows, and no returned pointer escapes this
                // expression. The callee's return provenance is checked separately.
                let ty=self.static_returns.get(callee).copied()
                    .or_else(||self.reference_returns.get(callee).and_then(|r|
                        if self.raw_returns.contains(callee) {None} else {Some(r.0)}))
                    .ok_or("direct call dereference requires a safe scalar reference return")?;
                let inputs=self.call_inputs(callee,args)?;
                let pointer=self.assign();
                self.operations.push(Op::Call{id:Some(pointer),name:callee.into(),args:inputs});
                let id=self.assign();
                self.operations.push(Op::IndirectLoad{id,pointer,ty});
                Ok((id,ty))
            },
            Expr::Cast(v,t)=>{if let Some((pointer,_))=self.raw_value(v){if t!="usize"{return Err("raw pointer address cast requires usize".into());}return Ok((pointer,Type::Usize));}let (value,from)=self.expression(v)?;let to=Type::parse(t)?;if matches!(from,Type::Bool|Type::Unit)||matches!(to,Type::Bool|Type::Unit){return Err(err("cast requires integer types".into()));}let id=self.assign();self.operations.push(Op::Cast{id,value,from,to,raw:false});Ok((id,to))},
            Expr::Field(n,f)=>{let (slot,ty,mutable)=match self.aggregates.get(n){Some(Aggregate::Record(fields,m,_))=>{let (slot,ty)=fields.get(f).copied().ok_or_else(||err(format!("unknown field '{f}'")))?;(slot,ty,*m)},_=>return Err(err(format!("'{n}' is not a record")))};self.check_borrow_access(slot,false)?;if mutable{let id=self.assign();self.operations.push(Op::Copy{id,value:slot});Ok((id,ty))}else{Ok((slot,ty))}},
            Expr::Index(n,i)=>{let (slot,ty,indexed)=self.array_place(n,i,false)?;if indexed.is_some(){Ok((slot,ty))}else{let id=self.assign();self.operations.push(Op::Copy{id,value:slot});Ok((id,ty))}},
            Expr::Record(..)|Expr::Array(..)|Expr::Repeat(..)=>Err(err("aggregate literals require an immutable local binding".into())),
            Expr::StringLit(_)=>Err(err("string literal is only supported inside print!/println!/eprint!/eprintln!".into())),
            Expr::Path(..)|Expr::Match(..)|Expr::Block(..)|Expr::MethodCall(..)|Expr::BorrowTemp(..)|Expr::Closure{..}|Expr::Try(..)|Expr::Format(..)=>Err(err("unresolved high-level expression after desugaring".into())),
            Expr::Bool(v) => {let id=self.assign();self.operations.push(Op::Constant{id,value:i32::from(*v)});Ok((id,Type::Bool))}
            Expr::Not(v) => {let (lhs,ty)=self.contextual(v,expected)?;let rhs=self.assign();self.operations.push(match ty {Type::Bool=>Op::Constant{id:rhs,value:0},Type::I32=>Op::Constant{id:rhs,value:-1},Type::I64=>Op::Constant64{id:rhs,value:-1},Type::I8|Type::I16=>Op::UnsignedConstant{id:rhs,value:u32::MAX as u64,ty},Type::U8=>Op::UnsignedConstant{id:rhs,value:255,ty},Type::U16=>Op::UnsignedConstant{id:rhs,value:65535,ty},Type::Isize=>Op::UnsignedConstant{id:rhs,value:u64::MAX,ty},Type::U32=>Op::UnsignedConstant{id:rhs,value:u32::MAX as u64,ty},Type::U64|Type::Usize=>Op::UnsignedConstant{id:rhs,value:u64::MAX,ty},_=>return Err(err("not requires bool or integer".into()))});let id=self.assign();self.operations.push(if ty==Type::Bool {Op::Compare{id,operator:"==".into(),lhs,rhs}}else{Op::Binary{id,operator:'^',lhs,rhs}});Ok((id,ty))}
            Expr::Logical(op,a,b) => {
                let (value,ty)=self.expression(a)?;if ty!=Type::Bool{return Err(err("logical operands must be bool".into()));}
                let otherwise=self.next_label;let end=otherwise+1;self.next_label+=2;let id=self.assign();
                self.operations.push(Op::BranchFalse{value,label:otherwise});
                if op=="&&" {let (rhs,ty)=self.conditional_value(b,None)?;if ty!=Type::Bool{return Err(err("logical operands must be bool".into()));}self.operations.push(Op::Copy{id,value:rhs});}else{self.operations.push(Op::Constant{id,value:1});}
                self.operations.push(Op::Jump{label:end});self.operations.push(Op::Label{label:otherwise});
                if op=="||" {let (rhs,ty)=self.conditional_value(b,None)?;if ty!=Type::Bool{return Err(err("logical operands must be bool".into()));}self.operations.push(Op::Copy{id,value:rhs});}else{self.operations.push(Op::Constant{id,value:0});}
                self.operations.push(Op::Label{label:end});Ok((id,Type::Bool))
            }
            Expr::Compare(op,a,b) => {if let (Some((lhs,lt)),Some((rhs,rt)))=(self.raw_value(a),self.raw_value(b)){if lt!=rt||!matches!(op.as_str(),"=="|"!="){return Err("raw pointer comparison requires matching pointee types and equality operator".into());}let id=self.assign();self.operations.push(Op::Compare{id,operator:op.clone(),lhs,rhs});return Ok((id,Type::Bool));}let hint=self.hint(a).or_else(||self.hint(b));let (lhs,lt)=self.contextual(a,hint)?;let (rhs,rt)=self.contextual(b,Some(lt))?;if lt!=rt || (!matches!(lt,Type::I8|Type::U8|Type::I16|Type::U16|Type::I32|Type::I64|Type::Isize|Type::U32|Type::U64|Type::Usize|Type::F32|Type::F64) && !(lt==Type::Bool && matches!(op.as_str(),"=="|"!="))){return Err(err("invalid comparison operands".into()));}let id=self.assign();self.operations.push(Op::Compare{id,operator:op.clone(),lhs,rhs});Ok((id,Type::Bool))}
            Expr::If(cond,yes,no) => {let (value,ty)=self.expression(cond)?;if ty!=Type::Bool{return Err(err("if condition must be bool".into()));}let otherwise=self.next_label;let end=otherwise+1;self.next_label+=2;self.operations.push(Op::BranchFalse{value,label:otherwise});let (a,at)=self.conditional_value(yes,expected)?;let id=self.assign();if at!=Type::Unit{self.operations.push(Op::Copy{id,value:a});}self.operations.push(Op::Jump{label:end});self.operations.push(Op::Label{label:otherwise});let (b,bt)=self.conditional_value(no,Some(at))?;if at!=bt{return Err(err("if branches must have matching types".into()));}if bt!=Type::Unit{self.operations.push(Op::Copy{id,value:b});}self.operations.push(Op::Label{label:end});Ok((id,at))}
            Expr::Integer(v) => {
                if !v.starts_with("0x") && !v.starts_with("0b") && !v.starts_with("0o") && (v.ends_with("f32")||v.ends_with("f64")||v.contains('.')||v.contains('e')||v.contains('E')) && !v.ends_with("size") {
                    let (digits,t)=if let Some(d)=v.strip_suffix("f32"){(d,Type::F32)}else if let Some(d)=v.strip_suffix("f64"){(d,Type::F64)}else{(v.as_str(),expected.unwrap_or(Type::F64))};
                    let digits=digits.replace('_',"");let value=match t{Type::F32=>digits.parse::<f32>().map_err(|_|"invalid f32 literal")?.to_bits() as u64,Type::F64=>digits.parse::<f64>().map_err(|_|"invalid f64 literal")?.to_bits(),_=>return Err("float literal requires float type".into())};let id=self.assign();self.operations.push(Op::UnsignedConstant{id,value,ty:t});return Ok((id,t));
                }
                if let Some(d)=v.strip_suffix("isize"){let n=integer_magnitude(d)?;if n>i64::MAX as u64{return Err(err("isize literal out of range".into()));}let id=self.assign();self.operations.push(Op::UnsignedConstant{id,value:n,ty:Type::Isize});return Ok((id,Type::Isize));}
                for (suffix,ty,max) in [("i8",Type::I8,127),("u8",Type::U8,255),("i16",Type::I16,32767),("u16",Type::U16,65535),("u32",Type::U32,u32::MAX as u64),("u64",Type::U64,u64::MAX),("usize",Type::Usize,u64::MAX)] {
                    if let Some(digits)=v.strip_suffix(suffix) {
                        let n=if digits.ends_with("i32") {Err("invalid suffix".into())} else {integer_magnitude(digits)}.and_then(|n|if n<=max {Ok(n)}else{Err("out of range".into())}).map_err(|_|err(format!("invalid or out-of-range {suffix} literal '{v}'")))?;
                        let id=self.assign(); self.operations.push(Op::UnsignedConstant{id,value:n,ty}); return Ok((id,ty));
                    }
                }
                if let Some(digits)=v.strip_suffix("i64") {
                    let n=if digits.ends_with("i32") {Err("invalid suffix".into())} else {integer_magnitude(digits)}.and_then(|n|i64::try_from(n).map_err(|_|"out of range".into())).map_err(|_|err(format!("integer literal '{v}' exceeds i64 range")))?;
                    let id=self.assign(); self.operations.push(Op::Constant64{id,value:n}); return Ok((id,Type::I64));
                }
                let n=integer_magnitude(v).and_then(|n|i32::try_from(n).map_err(|_|"out of range".into())).map_err(|_|err(format!("integer literal '{v}' exceeds i32 range")))?;
                let id=self.assign(); self.operations.push(Op::Constant{id,value:n}); Ok((id,Type::I32))
            }
            Expr::Name(name) => {if let Some(t)=self.static_type(name){let pointer=self.static_address(name);let id=self.assign();self.operations.push(Op::IndirectLoad{id,pointer,ty:t});return Ok((id,t));}if self.references.contains_key(name)||self.references.contains_key(&format!("$raw${name}")){return Err("reference values cannot escape or be copied".into());}let (slot,ty,mutable)=self.variables.get(name).copied().ok_or_else(||{let hint=crate::frontend::suggest_similar(name,self.variables.keys().map(String::as_str)).unwrap_or_default();err(format!("unresolved variable '{name}'{hint}"))})?;if self.references.values().any(|r|r.3==slot && r.2){return Err("cannot read exclusively borrowed local".into());}if mutable{let id=self.assign();self.operations.push(Op::Copy{id,value:slot});Ok((id,ty))}else{Ok((slot,ty))}} ,
            Expr::Neg(value) => {
                if let Expr::Integer(v)=value.as_ref(){for (suffix,ty,n) in [("i8",Type::I8,128),("i16",Type::I16,32768)]{if v.strip_suffix(suffix).is_some_and(|d|integer_magnitude(d)==Ok(n)){let id=self.assign();self.operations.push(Op::UnsignedConstant{id,value:n,ty});return Ok((id,ty));}}}
                if let Expr::Integer(v)=value.as_ref(){if v.strip_suffix("isize").is_some_and(|d|integer_magnitude(d)==Ok(1u64<<63)){let id=self.assign();self.operations.push(Op::UnsignedConstant{id,value:1u64<<63,ty:Type::Isize});return Ok((id,Type::Isize));}}
                if let Expr::Integer(v)=value.as_ref() { if let Some(digits)=v.strip_suffix("i64") { if !digits.ends_with("i32") && integer_magnitude(digits)==Ok(1u64<<63) { let id=self.assign(); self.operations.push(Op::Constant64{id,value:i64::MIN}); return Ok((id,Type::I64)); } } }
                if matches!(value.as_ref(), Expr::Integer(v) if integer_magnitude(v)==Ok(2147483648)) {
                    let id=self.assign(); self.operations.push(Op::Constant{id,value:i32::MIN}); return Ok((id,Type::I32));
                }
                let (operand,ty)=self.contextual(value,expected)?;
                if !matches!(ty,Type::I8|Type::I16|Type::I32|Type::I64|Type::Isize|Type::F32|Type::F64) {return Err(err("unary '-' requires signed integer".into()));}
                let id=self.assign();self.operations.push(Op::UnaryNeg{id,value:operand});Ok((id,ty))
            }
            Expr::Binary(operator,left,right) => {
                let (lhs,l_ty)=self.contextual(left,expected.or_else(||self.hint(left)).or_else(||self.hint(right)))?;
                let (rhs,r_ty)=self.contextual(right,Some(l_ty))?;
                if l_ty!=r_ty || !matches!(l_ty,Type::I8|Type::U8|Type::I16|Type::U16|Type::I32|Type::I64|Type::Isize|Type::U32|Type::U64|Type::Usize|Type::F32|Type::F64) {return Err(err("arithmetic operands must have matching integer types".into()));}
                if matches!(l_ty,Type::F32|Type::F64)&&!matches!(operator,'+'|'-'|'*'|'/'|'%'){return Err("unsupported runtime float operator".into());}let id=self.assign();self.operations.push(arithmetic_op(id,*operator,lhs,rhs,l_ty)?);Ok((id,l_ty))
            }
            Expr::Call(name,args) if name=="$static_bytes"=>{
                let [Expr::StringLit(text)]=args.as_slice() else {return Err("internal $static_bytes requires string literal".into());};
                let id=self.assign();
                self.operations.push(Op::StaticBytes{id,bytes:text.as_bytes().to_vec()});
                Ok((id,Type::Usize))
            }
            Expr::Call(name,args) if name=="$blitz_exit"=>{
                let [code_expr]=args.as_slice() else {return Err("internal $blitz_exit expects 1 i32 argument".into());};
                let (code,ty)=self.contextual(code_expr,Some(Type::I32))?;
                if ty!=Type::I32 { return Err("internal $blitz_exit expects i32 exit code".into()); }
                self.operations.push(Op::Exit{code});
                Ok((usize::MAX,Type::Unit))
            }
            Expr::Call(name,args) if name=="$addr_of"=>{
                let [Expr::Name(var)] = args.as_slice() else { return Err("internal $addr_of expects a local variable name".into()); };
                let (base, _, _) = self.variables.get(var).copied().ok_or_else(|| format!("$addr_of: unknown scalar local '{var}'"))?;
                let id = self.assign();
                self.operations.push(Op::Address { id, base });
                Ok((id, Type::Usize))
            }
            Expr::Call(name,args) if name=="$os_file_write"=>{
                let [pp,pl,dp,dl]=args.as_slice() else {return Err("internal $os_file_write expects 4 usize arguments".into());};
                let (path_ptr,t0)=self.contextual(pp,Some(Type::Usize))?;
                let (path_len,t1)=self.contextual(pl,Some(Type::Usize))?;
                let (data_ptr,t2)=self.contextual(dp,Some(Type::Usize))?;
                let (data_len,t3)=self.contextual(dl,Some(Type::Usize))?;
                if [t0,t1,t2,t3].iter().any(|t|*t!=Type::Usize) { return Err("$os_file_write expects usize arguments".into()); }
                let id=self.assign();
                self.operations.push(Op::FileWrite{id,path_ptr,path_len,data_ptr,data_len});
                Ok((id,Type::Bool))
            }
            Expr::Call(name,args) if name=="$os_file_read"=>{
                let [pp,pl,bp,bc]=args.as_slice() else {return Err("internal $os_file_read expects 4 usize arguments".into());};
                let (path_ptr,t0)=self.contextual(pp,Some(Type::Usize))?;
                let (path_len,t1)=self.contextual(pl,Some(Type::Usize))?;
                let (buf_ptr,t2)=self.contextual(bp,Some(Type::Usize))?;
                let (buf_cap,t3)=self.contextual(bc,Some(Type::Usize))?;
                if [t0,t1,t2,t3].iter().any(|t|*t!=Type::Usize) { return Err("$os_file_read expects usize arguments".into()); }
                let id=self.assign();
                self.operations.push(Op::FileRead{id,path_ptr,path_len,buf_ptr,buf_cap});
                Ok((id,Type::Isize))
            }
            Expr::Call(name,args) if name=="$os_get_cmdline"=>{
                let [bp,bc]=args.as_slice() else {return Err("internal $os_get_cmdline expects 2 usize arguments".into());};
                let (buf_ptr,t0)=self.contextual(bp,Some(Type::Usize))?;
                let (buf_cap,t1)=self.contextual(bc,Some(Type::Usize))?;
                if t0!=Type::Usize || t1!=Type::Usize { return Err("$os_get_cmdline expects usize arguments".into()); }
                let id=self.assign();
                self.operations.push(Op::GetCmdLine{id,buf_ptr,buf_cap});
                Ok((id,Type::Usize))
            }
            Expr::Call(name,args) if name=="$os_clock_ns"=>{
                if !args.is_empty() { return Err("$os_clock_ns expects 0 arguments".into()); }
                let id=self.assign();
                self.operations.push(Op::ClockNs{id});
                Ok((id,Type::U64))
            }
            Expr::Call(name,args) if name=="$os_get_env"=>{
                let [kp,kl,bp,bc]=args.as_slice() else {return Err("internal $os_get_env expects 4 usize arguments".into());};
                let (key_ptr,t0)=self.contextual(kp,Some(Type::Usize))?;
                let (key_len,t1)=self.contextual(kl,Some(Type::Usize))?;
                let (buf_ptr,t2)=self.contextual(bp,Some(Type::Usize))?;
                let (buf_cap,t3)=self.contextual(bc,Some(Type::Usize))?;
                if [t0,t1,t2,t3].iter().any(|t|*t!=Type::Usize) { return Err("$os_get_env expects usize arguments".into()); }
                let id=self.assign();
                self.operations.push(Op::GetEnv{id,key_ptr,key_len,buf_ptr,buf_cap});
                Ok((id,Type::Isize))
            }
            Expr::Call(name,args) if name=="$os_stdin_read"=>{
                let [bp,bc]=args.as_slice() else {return Err("internal $os_stdin_read expects 2 usize arguments".into());};
                let (buf_ptr,t0)=self.contextual(bp,Some(Type::Usize))?;
                let (buf_cap,t1)=self.contextual(bc,Some(Type::Usize))?;
                if t0!=Type::Usize || t1!=Type::Usize { return Err("$os_stdin_read expects usize arguments".into()); }
                let id=self.assign();
                self.operations.push(Op::StdinRead{id,buf_ptr,buf_cap});
                Ok((id,Type::Isize))
            }
            Expr::Call(name,args) if name=="$os_fs_remove" || name=="$os_fs_mkdir"=>{
                let [pp,pl]=args.as_slice() else {return Err(format!("internal {name} expects 2 usize arguments"));};
                let (path_ptr,t0)=self.contextual(pp,Some(Type::Usize))?;
                let (path_len,t1)=self.contextual(pl,Some(Type::Usize))?;
                if t0!=Type::Usize || t1!=Type::Usize { return Err(format!("{name} expects usize arguments")); }
                let id=self.assign();
                self.operations.push(if name=="$os_fs_remove" { Op::FsRemove{id,path_ptr,path_len} } else { Op::FsMkdir{id,path_ptr,path_len} });
                Ok((id,Type::Bool))
            }
            Expr::Call(name,args) if name=="$os_exec_cmd"=>{
                let [cp,cl]=args.as_slice() else {return Err("internal $os_exec_cmd expects 2 usize arguments".into());};
                let (cmd_ptr,t0)=self.contextual(cp,Some(Type::Usize))?;
                let (cmd_len,t1)=self.contextual(cl,Some(Type::Usize))?;
                if t0!=Type::Usize || t1!=Type::Usize { return Err("$os_exec_cmd expects usize arguments".into()); }
                let id=self.assign();
                self.operations.push(Op::ExecCmd{id,cmd_ptr,cmd_len});
                Ok((id,Type::I32))
            }
            Expr::Call(name,args) if name=="$os_sys_op"=>{
                let [k_expr,a_expr,b_expr,c_expr,d_expr]=args.as_slice() else {return Err("internal $os_sys_op expects 5 arguments (kind, a, b, c, d)".into());};
                let Expr::Integer(ks)=k_expr else {return Err("$os_sys_op kind must be an integer literal".into());};
                let kind=u8::try_from(integer_magnitude(ks)?).map_err(|_|"$os_sys_op kind out of u8 range")?;
                let (a,t0)=self.contextual(a_expr,Some(Type::Usize))?;
                let (b,t1)=self.contextual(b_expr,Some(Type::Usize))?;
                let (c,t2)=self.contextual(c_expr,Some(Type::Usize))?;
                let (d,t3)=self.contextual(d_expr,Some(Type::Usize))?;
                if [t0,t1,t2,t3].iter().any(|t|*t!=Type::Usize) { return Err("$os_sys_op operands must be usize".into()); }
                let id=self.assign();
                self.operations.push(Op::SysCallOp{id,kind,a,b,c,d});
                Ok((id,Type::I64))
            }
            Expr::Call(name,args) if name=="$os_fn_addr"=>{
                let [Expr::Name(fn_name)]=args.as_slice() else {return Err("internal $os_fn_addr expects a function name".into());};
                if !self.signatures.contains_key(fn_name) { return Err(format!("$os_fn_addr: unknown function '{fn_name}'")); }
                let id=self.assign();
                self.operations.push(Op::FnAddr{id,name:fn_name.clone()});
                Ok((id,Type::Usize))
            }
            Expr::Call(name,args) if name.starts_with("$heap$")=>self.heap_intrinsic(name,args),
            Expr::Call(name,args) => {if self.box_returns.contains_key(name){return Err("owned result requires owned context".into());}if self.aggregate_returns.contains_key(name)||self.reference_returns.contains_key(name){return Err("reference return requires reference binding".into());}if self.record_returns.contains_key(name)||self.return_shapes.get(name).is_some_and(|s|!s.is_empty()){return Err(err("aggregate result requires aggregate context".into()));}let inputs=self.call_inputs(name,args)?;let result=self.signatures[name].1;let id=if result!=Type::Unit{Some(self.assign())}else{None};self.operations.push(Op::Call{id,name:name.clone(),args:inputs});Ok((id.unwrap_or(usize::MAX),result))}
        }
    }
    // Reserve all alternatives atomically: alternatives of one argument are
    // mutually exclusive, but each must be checked against earlier arguments.
    fn reserve_call_loans(used:&mut Vec<(usize,Option<(usize,usize)>,bool)>, loans:&[(usize,Option<(usize,usize)>,bool)])->Result<(),String>{
        for &(origin,span,exclusive) in loans {
            for &(prior,prior_span,prior_exclusive) in used.iter() {
                if origin!=prior || !(exclusive||prior_exclusive) {continue;}
                let overlap=match (span,prior_span){
                    (Some((a,n)),Some((b,m)))=>Self::loan_byte_ranges_overlap(a,n,b,m)?,
                    _=>true,
                };
                if overlap{return Err("conflicting reference arguments".into());}
            }
        }
        used.extend_from_slice(loans);Ok(())
    }
    // Resolve a projected aggregate leaf through its owning loan chain.
    // External aggregate parameters have independent ABI leaf pointers.
    fn projected_call_loans(&self, parent:&str, pointer:usize, ty:Type, exclusive:bool)->Result<Vec<(usize,Option<(usize,usize)>,bool)>,String>{
        let mut current=parent;
        let mut seen=HashSet::new();
        let size=scalar_byte_layout(ty)?.0;
        loop {
            if !seen.insert(current){return Err("cyclic aggregate call ancestry".into());}
            let prefix=format!("$aggregate${current}$");
            let mut loans:Vec<_>=self.references.iter().filter(|(key,r)|key.starts_with(&prefix)&&r.0==pointer).map(|(key,r)|(if r.3==usize::MAX{pointer}else{r.3},self.heap_field_loans.get(key).map(|o|(*o,size)),exclusive)).collect();
            if !loans.is_empty(){loans.sort_unstable();loans.dedup();return Ok(loans);}
            if let Some((ancestor,_))=self.reborrows.get(current){current=ancestor;continue;}
            let origins=self.aggregate_return_origins(current)?;
            return Ok(origins.into_iter().map(|origin|(if origin==usize::MAX{pointer}else{origin},None,exclusive)).collect());
        }
    }
    fn call_inputs(&mut self,name:&str,args:&[Expr])->Result<Vec<usize>,String>{
                let err=|s:String|s;
                let (parameter_types,_result)=self.signatures.get(name)
                    .ok_or_else(||err(format!("unknown function '{name}'")))?.clone();
                if parameter_types.len()!=args.len() {return Err(err(format!("call to '{name}' expects {} arguments, got {}",parameter_types.len(),args.len())));}
                let mut inputs=Vec::new();
                let mut used_refs=Vec::new();
                let mut temporary_borrows=Vec::new();let mut temporary_reborrows=Vec::new();
                for (i,(arg,expected)) in args.iter().zip(parameter_types).enumerate() {
                    if let Some(t)=self.box_params[name][i]{let p=if let Some(inner)=self.box_param_layouts.get(&(name.to_string(),i)){self.aggregate_box_value(arg,Some(inner),None)?.0}else{self.owned_value(arg,Some(t))?.0};inputs.push(p);continue;}
                    if let Some((element,writable))=self.aggregate_params[name][i].clone(){
                        if self.static_params.contains(&(name.to_string(),i)) {
                            if writable{return Err("mutable static aggregate arguments unsupported".into());}
                            let alias=self.static_aggregate_value(arg,&element)?;
                            inputs.extend(aggregate_slots(&alias).into_iter().map(|(pointer,_)|pointer));
                            continue;
                        }

                        if let Expr::Borrow(target,m)=arg{if let Some(n)=target.strip_prefix("$box_deref$"){
                            if let Some(alias)=self.aggregate_refs.get(n).cloned(){
                                if (writable&&!*m)||!aggregate_matches(&alias,&element,*m)?{return Err("aggregate reborrow argument mismatch".into());}
                                self.check_reference_access(n,*m)?;
                                let key=format!("$call_reborrow_{}",self.call_argument_identity(arg,false));self.reborrows.insert(key.clone(),(n.into(),*m));temporary_reborrows.push(key);
                                let mut loans=Vec::new();for (pointer,t) in aggregate_slots(&alias){loans.extend(self.projected_call_loans(n,pointer,t,*m)?);inputs.push(pointer);}loans.sort_unstable();loans.dedup();Self::reserve_call_loans(&mut used_refs,&loans)?;continue;
                            }
                            if let Some(layout)=self.box_layouts.get(n).cloned(){
                            // Project each leaf using the boxed byte layout;
                            // aggregate parameter slots retain the leaf types.
                            let (base,_,mutable)=self.box_binding(n).ok_or("borrow of moved Box")?;
                            if (writable&&!*m)||(*m&&!mutable)||!aggregate_matches(&layout,&element,false)?{return Err("aggregate Box borrow mismatch".into());}
                            self.check_borrow_access(base,*m)?;
                            Self::reserve_call_loans(&mut used_refs,&[(base,None,*m)])?;
                            let alias=self.heap_reference_layout(layout,base,*m);
                            // The heap offsets are runtime pointer computations; the ABI
                            // leaf identities belong to the lexical argument site, not to
                            // the order in which those computations allocate SSA values.
                            // Each leaf has its own identity, even when all leaves share
                            // one heap allocation and one conservative lifetime loan.
                            for (leaf,(computed,t)) in aggregate_slots(&alias).into_iter().enumerate(){
                                let pointer=if let Some(id)=self.call_aggregate_leaf_slots.get(&(arg as *const Expr as usize)).and_then(|ids|ids.get(leaf)).copied(){
                                    self.operations.push(Op::Copy{id,value:computed});id
                                }else{computed};
                                let key=format!("$call_borrow_{pointer}");
                                self.references.insert(key.clone(),(pointer,t,*m,base));
                                temporary_borrows.push(key);inputs.push(pointer);
                            }continue;
                        }}}
                        let (a,direct)=match arg{Expr::Borrow(n,m)=>{if writable&&!*m{return Err("mutable aggregate argument required".into());}(self.aggregates.get(n).cloned().ok_or("expected aggregate storage")?,Some(*m))},Expr::Name(n)=>{self.check_reference_access(n,writable)?;let key=format!("$call_reborrow_{}",self.call_argument_identity(arg,false));self.reborrows.insert(key.clone(),(n.clone(),writable));temporary_reborrows.push(key);(self.aggregate_refs.get(n).cloned().ok_or("expected aggregate reference")?,None)},_=>return Err("expected aggregate reference argument".into())};
                        if !aggregate_matches(&a,&element,writable||direct==Some(true))?{return Err("aggregate reference argument mismatch".into());}
                        let mut argument_loans=Vec::new();for (leaf,(slot,t)) in aggregate_slots(&a).into_iter().enumerate(){let (pointer,origin)=if let Some(m)=direct{self.check_borrow_access(slot,m)?;let p=self.call_aggregate_leaf_slots.get(&(arg as *const Expr as usize)).and_then(|ids|ids.get(leaf)).copied().unwrap_or_else(||self.assign());self.operations.push(Op::Address{id:p,base:slot});let key=format!("$call_borrow_{p}");self.references.insert(key.clone(),(p,t,m,slot));temporary_borrows.push(key);(p,slot)}else{(slot,slot)};
                            let exclusive=writable||direct==Some(true);if let Expr::Name(n)=arg{argument_loans.extend(self.projected_call_loans(n,pointer,t,exclusive)?);}else{argument_loans.push((origin,None,exclusive));}inputs.push(pointer);
                        }argument_loans.sort_unstable();argument_loans.dedup();Self::reserve_call_loans(&mut used_refs,&argument_loans)?;continue;
                    }
                    if let Some((element,writable))=self.reference_params[name][i]{
                        let raw=self.raw_params.contains(&(name.to_string(),i));
                        if self.static_params.contains(&(name.to_string(),i)){
                            if writable||raw{return Err("expected shared static reference parameter".into());}
                            let pointer=self.static_scalar_return_pointer(arg,element)?;
                            inputs.push(pointer);continue;
                        }
                        let (pointer,actual,mutable,base)=match arg {
                            Expr::Name(binding)=>{self.check_reference_access(binding,writable)?;let info=self.references.get(&if raw{format!("$raw${binding}")}else{binding.clone()}).copied().ok_or("expected matching reference or raw pointer argument")?;
                                if !raw{let key=format!("$call_reborrow_{}",self.call_argument_identity(arg,false));self.reborrows.insert(key.clone(),(binding.clone(),writable));temporary_reborrows.push(key);}info},
                            Expr::Borrow(binding,mutable)=>{
                                let target=if raw{binding.strip_prefix("$raw$").ok_or("expected raw address argument")?}else{if binding.starts_with("$raw$"){return Err("raw pointer cannot be passed as reference".into());}binding};
                                if !raw {if let Some((pointer,t,base,offset))=self.heap_field_borrow(target,*mutable)?{

                                    if t!=element||(writable&&!*mutable){return Err("reference argument type or mutability mismatch".into());}
                                    Self::reserve_call_loans(&mut used_refs,&[(base,Some((offset,scalar_byte_layout(t)?.0)),*mutable)])?;
                                    let key=format!("$call_borrow_{}",self.call_argument_identity(arg,false));self.references.insert(key.clone(),(pointer,t,*mutable,base));self.heap_field_loans.insert(key.clone(),offset);temporary_borrows.push(key);inputs.push(pointer);continue;
                                }}
                                if !raw {if let Some((parent,pointer,t,base))=self.projected_reborrow(target,*mutable)?{
                                    let loans=self.projected_call_loans(&parent,pointer,t,*mutable)?;
                                    Self::reserve_call_loans(&mut used_refs,&loans)?;
                                    let key=format!("$call_reborrow_{}",self.call_argument_identity(arg,false));let info=(pointer,t,*mutable,base);
                                    self.references.insert(key.clone(),info);self.reborrows.insert(key.clone(),(parent,*mutable));temporary_borrows.push(key.clone());temporary_reborrows.push(key);
                                    if t!=element||(writable&&!*mutable){return Err("reference argument type or mutability mismatch".into());}
                                    inputs.push(pointer);continue;
                                }}
                                if !raw {if let Some(parent)=target.strip_prefix("$box_deref$"){if let Some((pointer,t,source_mut,_base))=self.references.get(parent).copied(){
                                    self.check_reference_access(parent,*mutable)?;
                                    if *mutable&&!source_mut{return Err("mutable reborrow of shared reference".into());}
                                    let origins=loop_predecessor_origins(parent,pointer,t,source_mut,&self.references,&self.reborrows,&self.heap_field_loans)?;
                                    let size=scalar_byte_layout(t)?.0;
                                    let loans:Vec<_>=origins.into_iter().map(|(origin,_,offset)|(if origin==usize::MAX{pointer}else{origin},offset.map(|o|(o,size)),*mutable)).collect();
                                    Self::reserve_call_loans(&mut used_refs,&loans)?;
                                    let key=format!("$call_reborrow_{}",self.call_argument_identity(arg,false));self.reborrows.insert(key.clone(),(parent.into(),*mutable));temporary_reborrows.push(key);
                                    if t!=element||(writable&&!*mutable){return Err("reference argument type or mutability mismatch".into());}
                                    inputs.push(pointer);continue;
                                }}}

                                let (base,t,writable_local,heap)=self.scalar_borrow_place(target)?;
                                if *mutable&&!writable_local{return Err("mutable reference requires mutable local".into());}
                                if self.references.values().any(|r|r.3==base&&(*mutable||r.2)){return Err("conflicting argument borrow".into());}
                                let pointer=if heap{base}else{let p=self.call_argument_identity(arg,true);self.operations.push(Op::Address{id:p,base});p};
                                // A heap borrow reuses the owning pointer, so use a fresh identity for
                                // each temporary borrow, including nested argument evaluation.
                                let borrow_id=self.call_argument_identity(arg,false);let key=format!("$call_borrow_{borrow_id}");let info=(pointer,t,*mutable,base);
                                self.references.insert(key.clone(),info);temporary_borrows.push(key);info
                            },
                            _=>return Err("expected scalar reference argument".into()),
                        };
                        if actual!=element || (writable&&!mutable){return Err("reference argument type or mutability mismatch".into());}
                        if !raw {if let Expr::Name(binding)=arg {
                            let alternatives=loop_predecessor_origins(binding,pointer,actual,mutable,&self.references,&self.reborrows,&self.heap_field_loans)?;
                            let size=scalar_byte_layout(actual)?.0;
                            let loans:Vec<_>=alternatives.into_iter().map(|(origin,_parent,offset)|{
                                let origin=if origin==usize::MAX{pointer}else{origin};
                                (origin,offset.map(|o|(o,size)),writable)
                            }).collect();
                            Self::reserve_call_loans(&mut used_refs,&loans)?;
                            inputs.push(pointer);continue;
                        }}
                        Self::reserve_call_loans(&mut used_refs,&[(if base==usize::MAX{pointer}else{base},None,writable)])?;
                        inputs.push(pointer);continue;
                    }
                    if let Some(expected)=&self.record_params[name][i]{let (r,values)=self.record_snapshot(arg)?;if &r!=expected{return Err("struct argument type mismatch".into());}let mut keys:Vec<_>=values.keys().collect();keys.sort();inputs.extend(keys.into_iter().map(|k|values[k].0));continue;}
                    let shape=&self.parameter_shapes[name][i];
                    if shape.is_empty() && (self.is_array(arg)||matches!(arg,Expr::Array(..)|Expr::Repeat(..))){return Err(err("scalar argument required".into()));}
                    if !shape.is_empty(){let (values,dims)=if self.is_array(arg){self.array_snapshot(arg)?}else{(self.array_values(arg,Some(expected))?,array_shape(arg)?)};if &dims!=shape||values.iter().any(|v|v.1!=expected){return Err(err("array argument shape or type mismatch".into()));}inputs.extend(values.into_iter().map(|v|v.0));continue;}
                    let (id,actual)=self.contextual(arg,Some(expected))?;
                    if actual!=expected {return Err(err(format!("argument {} to '{name}' has type {actual:?}, expected {expected:?}",i+1)));}
                    inputs.push(id);
                }
                for key in temporary_borrows{self.references.remove(&key);self.heap_field_loans.remove(&key);}for key in temporary_reborrows{self.reborrows.remove(&key);}
                Ok(inputs)
    }
    fn aggregate_writable(a:&Aggregate)->bool {match a{Aggregate::Record(_,w,_)|Aggregate::Array(_,w,_)=>*w}}
    fn conditional_aggregate_candidate(&self,e:&Expr)->bool {match e {
        Expr::If(_,a,b)=>self.conditional_aggregate_candidate(a)&&self.conditional_aggregate_candidate(b),
        Expr::Name(n)=>self.aggregate_refs.contains_key(n),
        Expr::Borrow(n,_)=>self.aggregates.contains_key(n)||n.strip_prefix("$box_deref$").is_some_and(|n|self.aggregate_refs.contains_key(n)||self.box_layouts.contains_key(n)),
        _=>false,
    }}
    fn conditional_aggregate_arm(&mut self,e:&Expr,binding:&str)->Result<(String,bool),String>{
        match e {
            Expr::Name(n)=>{let m=Self::aggregate_writable(&self.aggregate_refs[n]);self.check_reference_access(n,m)?;Ok((n.clone(),m))},
            Expr::Borrow(target,m)=>{
                if let Some(n)=target.strip_prefix("$box_deref$"){if let Some(alias)=self.aggregate_refs.get(n){
                    if *m&&!Self::aggregate_writable(alias){return Err("mutable reborrow of shared aggregate reference".into());}
                    self.check_reference_access(n,*m)?;return Ok((n.to_owned(),*m));
                }}
                if !self.bind_aggregate_ref(binding,target,None,*m)?{return Err("invalid conditional aggregate storage".into());}
                Ok((binding.into(),*m))
            },
            Expr::If(..)=>{self.lower_conditional_aggregate(binding,e)?;Ok((binding.into(),Self::aggregate_writable(&self.aggregate_refs[binding])))},
            _=>Err("invalid conditional aggregate arm".into()),
        }
    }
    // Emit each arm inside its own runtime branch, while retaining conservative
    // compile-time reservations for all reachable backing allocations.
    fn lower_conditional_aggregate(&mut self,name:&str,e:&Expr)->Result<(),String>{
        let Expr::If(condition,yes,no)=e else{return Err("expected conditional aggregate".into());};
        let (test,t)=self.conditional_value(condition,None)?;if t!=Type::Bool{return Err("conditional aggregate condition must be bool".into());}
        let otherwise=self.next_label;let end=otherwise+1;self.next_label+=2;
        self.operations.push(Op::BranchFalse{value:test,label:otherwise});
        let entry_loans=(self.references.clone(),self.reborrows.clone(),self.heap_field_loans.clone());
        let (a,m)=self.conditional_aggregate_arm(yes,&format!("$conditional${name}${otherwise}_0"))?;
        let left=self.aggregate_refs[&a].clone();
        let l=aggregate_slots(&left);let mut slots=Vec::new();let mut loans=Vec::new();
        for (pointer,t) in l {let id=self.assign();slots.push((id,t));self.operations.push(Op::Copy{id,value:pointer});for (origin,span,_) in self.projected_call_loans(&a,pointer,t,m)?{loans.push((id,t,origin,span));}}
        self.operations.push(Op::Jump{label:end});self.operations.push(Op::Label{label:otherwise});
        // Sibling arms are mutually exclusive: validate each against the entry
        // loans, then retain the union for accesses after the join.
        let left_refs=std::mem::replace(&mut self.references,entry_loans.0);
        let left_parents=std::mem::replace(&mut self.reborrows,entry_loans.1);
        let left_offsets=std::mem::replace(&mut self.heap_field_loans,entry_loans.2);
        let (b,bm)=self.conditional_aggregate_arm(no,&format!("$conditional${name}${otherwise}_1"))?;
        let right=self.aggregate_refs[&b].clone();
        if m!=bm||!Self::same_box_layout(&left,&right){return Err("conditional aggregate reference mismatch".into());}
        for ((id,t),(pointer,_)) in slots.iter().zip(aggregate_slots(&right)){self.operations.push(Op::Copy{id:*id,value:pointer});for (origin,span,_) in self.projected_call_loans(&b,pointer,*t,m)?{loans.push((*id,*t,origin,span));}}
        // Existing keys must agree across siblings. A divergent entry cannot
        // be represented by overwriting one branch with the other.
        for (key, loan) in left_refs {
            if self.references.get(&key).is_some_and(|right| *right != loan) {
                return Err("conditional aggregate loan state mismatch".into());
            }
            self.references.insert(key, loan);
        }
        for (key, parent) in left_parents {
            if self.reborrows.get(&key).is_some_and(|right| *right != parent) {
                return Err("conditional aggregate parent state mismatch".into());
            }
            self.reborrows.insert(key, parent);
        }
        for (key, offset) in left_offsets {
            if self.heap_field_loans.get(&key).is_some_and(|right| *right != offset) {
                return Err("conditional aggregate offset state mismatch".into());
            }
            self.heap_field_loans.insert(key, offset);
        }
        // Repeated nested arms can select the same leaf and storage range.
        // Keep one reservation per identical alternative, in stable order.
        loans.sort_unstable_by_key(|(id, _, origin, span)| (*id, *origin, *span));
        loans.dedup();
        self.operations.push(Op::Label{label:end});
        for (i,(id,t,origin,span)) in loans.into_iter().enumerate(){let key=format!("$aggregate${name}${i}");self.references.insert(key.clone(),(id,t,m,origin));if let Some((offset,_))=span{self.heap_field_loans.insert(key,offset);}}
        for (i,parent) in [a,b].into_iter().enumerate(){self.reborrows.insert(format!("$region${name}${i}"),(parent,m));}
        let alias=match left{Aggregate::Record(fields,_,record)=>{let mut keys:Vec<_>=fields.into_keys().collect();keys.sort();Aggregate::Record(keys.into_iter().zip(slots).collect(),m,record)},Aggregate::Array(_,_,shape)=>Aggregate::Array(slots,m,shape)};
        self.aggregate_refs.insert(name.into(),alias);Ok(())
    }
    fn statements(&mut self, statements:&[Stmt], nested:bool, branch:bool, continuation:&HashSet<String>)->Result<(bool,HashMap<String,Option<(usize,Type,bool)>>),String>{
        let mut terminated=false;
        let mut declared=HashSet::new();
        let saved_protected=self.protected_boxes.clone();if nested&&!branch{self.protected_boxes.extend(self.boxes.keys().cloned());}
        let saved_boxes=if nested{Some(self.boxes.clone())}else{None};let saved_box_slots=if nested{Some(self.box_slots.clone())}else{None};let saved_box_layouts=if nested{Some(self.box_layouts.clone())}else{None};
        let saved_mutable_refs=if nested{Some(self.mutable_reference_bindings.clone())}else{None};
        let saved_refs=if nested{Some((self.references.clone(),self.aggregate_refs.clone(),self.reborrows.clone(),self.heap_field_loans.clone(),self.static_aggregate_bindings.clone()))}else{None};
        // One pass over each block computes the final statement mentioning each
        // binding. A loop/branch counts as a single indivisible outer statement.
        let mut last_use=HashMap::new();
        for (index,stmt) in statements.iter().enumerate(){let mut names=HashSet::new();loan_stmt(stmt,&mut names);for name in names{last_use.insert(name,index);}}
        // A reference from an enclosing scope remains live only if the
        // continuation can use it. Keeping every outer loan live throughout
        // an if-arm incorrectly rejects mutations after the final use in
        // that arm. A loop passes the names read on its backedge explicitly;
        // unrelated outer loans need not be held live merely because we are
        // inside a loop.
        let persistent:HashSet<String>=if let Some((refs,aggregates,_,_,_))=&saved_refs{
            refs.keys().chain(aggregates.keys())
                .filter(|name|continuation.contains(*name))
                .cloned().collect()
        }else{continuation.clone()};
        for (index,stmt) in statements.iter().enumerate() {
            let live=self.references.keys().chain(self.aggregate_refs.keys()).filter(|n|persistent.contains(*n)||last_use.get(*n).is_some_and(|i|*i>=index)).cloned().collect();
            self.expire_reference_loans(live);
            if terminated{return Err(format!("function '{}': unreachable statement after return",self.name));}
            match stmt {
                Stmt::Let(name,ty,expr)|Stmt::LetMut(name,ty,expr)=>{
                    if self.boxes.contains_key(name)||self.references.contains_key(name)||self.aggregate_refs.contains_key(name)||self.references.contains_key(&format!("$raw${name}")){return Err("owned or reference binding shadowing unsupported".into());}
                    let inferred_static = if ty.is_none() && (matches!(expr,Expr::If(..)) || matches!(expr,Expr::Borrow(n,false) if self.static_projection_layout(n)?.is_some() || self.inferred_static_projection_scalar(n)?.is_some())) {
                        self.inferred_static_inner(expr)?.map(|inner|format!("&'static {inner}"))
                    } else { None };
                    let static_annotation = ty.as_deref().or(inferred_static.as_deref());
                    // Static aggregate bindings carry a bundle of persistent
                    // addresses, never ordinary stack-frame addresses.
                    if let Some(inner)=static_annotation.and_then(|t|t.strip_prefix("&'static ")){
                        if aggregate_reference(&format!("&{inner}"),self.records)?.is_some(){
                            if matches!(stmt,Stmt::LetMut(..)){return Err("static aggregate reference binding must be immutable".into());}
                            if self.variables.contains_key(name)||self.aggregates.contains_key(name)||!declared.insert(name.clone()){return Err("duplicate static reference binding".into());}
                            let layout=self.static_aggregate_value(expr,inner)?;
                            self.aggregate_refs.insert(name.clone(),layout);
                            self.static_aggregate_bindings.insert(name.clone());
                            continue;
                        }
                    }
                    if let Some(inner)=static_annotation.and_then(|t|t.strip_prefix("&'static ")){
                        let expected=Type::parse(inner)?;
                        if expected==Type::Unit||matches!(stmt,Stmt::LetMut(..)){return Err("expected immutable non-unit scalar static reference binding".into());}
                        let pointer=self.static_scalar_return_pointer(expr,expected)?;
                        if self.variables.contains_key(name)||self.aggregates.contains_key(name)||!declared.insert(name.clone()){return Err("duplicate static reference binding".into());}
                        self.references.insert(name.clone(),(pointer,expected,false,STATIC_ORIGIN));continue;
                    }
                    let constructor=matches!(expr,Expr::Call(c,_) if c=="$box_new"||self.box_returns.contains_key(c));
                    let moving=matches!(expr,Expr::Name(n) if self.boxes.contains_key(n));
                    let annotation=ty.as_deref().and_then(|t|t.strip_prefix("Box<").and_then(|s|s.strip_suffix('>')));
                    if constructor||moving||annotation.is_some(){
                        if moving && matches!(expr,Expr::Name(n) if self.protected_boxes.contains(n)){return Err("conditional move of outer Box unsupported".into());}
                        if self.variables.contains_key(name)||self.aggregates.contains_key(name)||self.references.contains_key(name)||self.references.contains_key(&format!("$raw${name}"))||self.aggregate_refs.contains_key(name)||!declared.insert(name.clone()){return Err("duplicate owned binding".into());}
                        if ty.is_some()&&annotation.is_none(){return Err("expected Box<T> annotation".into());}
                        if self.aggregate_box_expr(expr){let (pointer,layout)=self.aggregate_box_value(expr,annotation,self.inferred.get(&(expr as *const Expr as usize)).copied())?;let slot=self.assign();self.operations.push(Op::Copy{id:slot,value:pointer});let binding=(slot,Type::Unit,matches!(stmt,Stmt::LetMut(..)));self.box_slots.insert(name.clone(),binding);self.boxes.insert(name.clone(),Some(binding));self.box_layouts.insert(name.clone(),layout);self.register_box_initialized(name);continue;}
                        let expected=annotation.map(Type::parse).transpose()?;
                        let (pointer,t)=self.owned_value(expr,expected.or_else(||self.inferred.get(&(expr as *const Expr as usize)).copied()))?;
                        let slot=self.assign();self.operations.push(Op::Copy{id:slot,value:pointer});let binding=(slot,t,matches!(stmt,Stmt::LetMut(..)));self.box_slots.insert(name.clone(),binding);self.boxes.insert(name.clone(),Some(binding));self.register_box_initialized(name);continue;
                    }
                    if !declared.insert(name.clone()) || (!nested && (self.variables.contains_key(name)||self.aggregates.contains_key(name))){return Err(format!("duplicate binding '{name}'"));}
                    if self.references.contains_key(name)||self.references.contains_key(&format!("$raw${name}"))||self.aggregate_refs.contains_key(name)||((matches!(expr,Expr::Borrow(..))||matches!(expr,Expr::Call(c,_) if self.reference_returns.contains_key(c)||self.aggregate_returns.contains_key(c)))&&(self.variables.contains_key(name)||self.aggregates.contains_key(name))){return Err("reference shadowing unsupported".into());}
                    if matches!(expr,Expr::If(..)) && self.conditional_aggregate_candidate(expr) {
                        if matches!(stmt,Stmt::LetMut(..)){return Err("mutable conditional aggregate binding unsupported".into());}
                        self.lower_conditional_aggregate(name,expr)?;
                        if let Some(annotation)=ty {
                            let (inner,mutable)=aggregate_reference(annotation,self.records)?.ok_or("expected aggregate reference annotation")?;
                            let alias=&self.aggregate_refs[name];
                            if mutable!=Self::aggregate_writable(alias)||!aggregate_matches(alias,&inner,mutable)?{return Err("conditional aggregate annotation mismatch".into());}
                        }
                        continue;
                    }
                    // A conditional local reference can select either an existing loan
                    // or a direct borrow. Preserve both origins regardless of the
                    // runtime-selected branch, so subsequent writes cannot invalidate
                    // either possible referent.
                    if let Expr::If(condition, yes, no)=expr {
                        let reference_arm = |arm: &Expr, arm_slot:Option<usize>, this: &mut Self| -> Result<Option<(usize,Type,bool,usize,Option<String>,Option<usize>)>,String> {
                            match arm {
                                Expr::Name(binding) => {
                                    let Some(&(pointer,element,mutable,origin))=this.references.get(binding) else {return Ok(None)};
                                    this.check_reference_access(binding,mutable)?;
                                    Ok(Some((pointer,element,mutable,origin,Some(binding.clone()),this.heap_field_loans.get(binding).copied())))
                                }
                                Expr::Borrow(target,mutable) => {
                                    // A conditional reborrow must keep the parent loan
                                    // suspended, just like an ordinary `let child = &*parent`.
                                    // Treating it as an independent direct borrow would
                                    // discard the original lifetime and alias provenance.
                                    if let Some(parent)=target.strip_prefix("$box_deref$") {
                                        if let Some(&(pointer,element,writable,origin))=this.references.get(parent) {
                                            this.check_reference_access(parent,*mutable)?;
                                            if *mutable && !writable {return Err("mutable reborrow of shared reference".into());}
                                            return Ok(Some((pointer,element,*mutable,origin,
                                                Some(parent.to_owned()),this.heap_field_loans.get(parent).copied())));
                                        }
                                    }
                                    if let Some((parent,pointer,element,origin))=this.projected_reborrow(target,*mutable)? {
                                        return Ok(Some((pointer,element,*mutable,origin,Some(parent),None)));
                                    }
                                    // Borrow the physical byte address of a boxed field.
                                    // Retain its owning allocation and field offset as a
                                    // conditional loan even if the other arm is selected.
                                    if let Some((pointer,element,base,offset))=this.heap_field_borrow(target,*mutable)? {
                                        return Ok(Some((pointer,element,*mutable,base,None,Some(offset))));
                                    }
                                    let (base,element,writable,heap)=this.scalar_borrow_place(target)?;
                                    if *mutable && !writable {return Err("mutable reference requires mutable local".into())}
                                    this.check_borrow_access(base,*mutable)?;
                                    let pointer=if heap {base} else {
                                        let id=arm_slot.unwrap_or_else(||this.assign());
                                        this.operations.push(Op::Address{id,base});id
                                    };
                                    let origin=if this.static_type(target).is_some(){STATIC_ORIGIN}else{base};
                                    Ok(Some((pointer,element,*mutable,origin,None,None)))
                                }
                                _=>Ok(None),
                            }
                        };
                        // Only handle known reference-shaped arms here. Non-reference
                        // conditions continue through normal expression lowering.
                        let left_reference=matches!(yes.as_ref(),Expr::Borrow(..)) || matches!(yes.as_ref(),Expr::Name(n) if self.references.contains_key(n));
                        let right_reference=matches!(no.as_ref(),Expr::Borrow(..)) || matches!(no.as_ref(),Expr::Name(n) if self.references.contains_key(n));
                        if left_reference && right_reference {
                            if matches!(stmt,Stmt::LetMut(..)){return Err("reference binding must be immutable".into());}
                            let arm_slots=self.conditional_arm_slots.get(&(stmt as *const Stmt as usize)).copied();
                            let (lp,lt,lm,lb,left_parent,left_offset)=reference_arm(yes,arm_slots.map(|v|v.0),self)?.ok_or("unsupported conditional reference origin")?;
                            let (rp,rt,rm,rb,right_parent,right_offset)=reference_arm(no,arm_slots.map(|v|v.1),self)?.ok_or("unsupported conditional reference origin")?;
                            // A named arm may itself be a previous conditional join.
                            // Collect *all* of its possible allocation origins before
                            // constructing the new binding; retaining only the tuple
                            // on the public name loses alternate heap-field loans.
                            // Preserve the immediate parent for every alternative. The
                            // parent itself retains its ancestor loans until the child expires.
                            let mut inherited=Vec::new();
                            for (parent,mutable) in [(left_parent.as_deref(),lm),(right_parent.as_deref(),rm)] {
                                if let Some(parent)=parent {
                                    if let Some(&(slot,element,writable,_))=self.references.get(parent) {
                                        for (origin,_,offset) in loop_predecessor_origins(parent,slot,element,writable,&self.references,&self.reborrows,&self.heap_field_loans)?.into_iter().skip(1) {
                                            inherited.push((origin,Some((parent.to_owned(),mutable)),offset));
                                        }
                                    }
                                }
                            }
                            let left=(lb,left_parent.clone().map(|p|(p,lm)),left_offset);
                            let right=(rb,right_parent.clone().map(|p|(p,rm)),right_offset);
                            inherited.retain(|entry|entry!=&left&&entry!=&right);
                            inherited.sort_unstable();
                            inherited.dedup();
                            if lt!=rt || lm!=rm {return Err("conditional reference type or mutability mismatch".into());}
                            if let Some(annotation)=ty {if reference_type(annotation)?!=Some((lt,lm)){return Err("conditional reference annotation mismatch".into());}}
                            let (predicate,ct)=self.expression(condition)?;
                            if ct!=Type::Bool{return Err("conditional reference condition must be bool".into());}
                            // A conditional reference binding is a lexical loan site.
                            // Reuse its pre-reserved slot so temporary expressions
                            // cannot change the identity used by parent-loan transfers.
                            let selected=self.local_slots.get(&(stmt as *const Stmt as usize))
                                .copied().unwrap_or_else(||self.assign());
                            let otherwise=self.next_label;self.next_label+=1;
                            let done=self.next_label;self.next_label+=1;
                            self.operations.push(Op::BranchFalse{value:predicate,label:otherwise});
                            self.operations.push(Op::Copy{id:selected,value:lp});
                            self.operations.push(Op::Jump{label:done});
                            self.operations.push(Op::Label{label:otherwise});
                            self.operations.push(Op::Copy{id:selected,value:rp});
                            self.operations.push(Op::Label{label:done});
                            self.references.insert(name.clone(),(selected,lt,lm,lb));
                            if let Some(offset)=left_offset {self.heap_field_loans.insert(name.clone(),offset);}
                            // The selected pointer may address either aggregate field.
                            // Keep a separate logical loan for the other branch: a
                            // single origin/offset would make conflict checks unsound.
                            if let Some(parent)=left.1.clone(){self.reborrows.insert(name.clone(),parent);}
                            if right!=left {
                                inherited.insert(0,right);
                            }
                            retain_join_alternatives(&self.join_loan_identities,&name,&format!("conditional{otherwise}_"),selected,lt,lm,inherited,
                                &mut self.references,&mut self.reborrows,&mut self.heap_field_loans)?;
                            continue;
                        }
                    }
                    if let Expr::Call(callee,args)=expr {
                        if callee.starts_with("$pointer_"){
                            if matches!(stmt,Stmt::LetMut(..))||self.variables.contains_key(name)||self.aggregates.contains_key(name){return Err("pointer offset requires new immutable binding".into());}
                            let [Expr::Name(source),offset]=args.as_slice() else{return Err("pointer offset requires named raw pointer".into());};
                            let (_,t,m,base)=self.references.get(&format!("$raw${source}")).copied().ok_or("expected raw pointer")?;
                            if let Some(annotation)=ty{if raw_pointer_type(annotation)?!=Some((t,m)){return Err("pointer offset annotation mismatch".into());}}
                            let (literal,negative)=match offset{Expr::Integer(n)=>(n,false),Expr::Neg(n) if callee=="$pointer_offset"=>{let Expr::Integer(n)=n.as_ref() else{return Err("pointer offset must be constant".into());};(n,true)},_=>return Err("pointer offset must be constant".into())};
                            let suffix=if callee=="$pointer_offset"{"isize"}else{"usize"};let magnitude=integer_magnitude(literal.strip_suffix(suffix).unwrap_or(literal))?;
                            let delta=i128::from(magnitude)*if negative||callee=="$pointer_sub"{-1}else{1};
                            let mut target=None;
                            for a in self.aggregates.values(){if let Aggregate::Array(values,_,shape)=a{if shape.len()!=1{continue;}if let Some(i)=values.iter().position(|v|v.0==base){let j=i as i128+delta;if j<0||j>=values.len() as i128{return Err("pointer offset outside array".into());}target=Some(values[j as usize].0);break;}}}
                            let target=target.ok_or("pointer offset requires known local one-dimensional array origin")?;
                            // Only native-width scalar arrays have the Rust element stride.
                            if !matches!(t,Type::I64|Type::U64|Type::Isize|Type::Usize|Type::F64){return Err("pointer offset requires 64-bit array elements".into());}
                            self.check_borrow_access(target,m)?;let pointer=self.assign();self.operations.push(Op::Address{id:pointer,base:target});self.references.insert(format!("$raw${name}"),(pointer,t,m,target));continue;
                        }
                        if let Some((inner,m,index))=self.aggregate_returns.get(callee).cloned(){
                            if self.static_aggregate_returns.get(callee)==Some(&inner){
                                if m||matches!(stmt,Stmt::LetMut(..)){return Err("static aggregate reference must be shared".into());}
                                if let Some(annotation)=ty{if aggregate_reference(annotation,self.records)?!=Some((inner.clone(),false)){return Err("static aggregate return annotation mismatch".into());}}
                                let alias=self.call_static_aggregate_result(callee,args)?;
                                self.aggregate_refs.insert(name.clone(),alias);
                                self.static_aggregate_bindings.insert(name.clone());continue;
                            }

                            if matches!(stmt,Stmt::LetMut(..)){return Err("aggregate reference requires immutable binding".into());}
                            if let Some(annotation)=ty{if aggregate_reference(annotation,self.records)?!=Some((inner.clone(),m)){return Err("aggregate reference return annotation mismatch".into());}}
                            let origins=self.region_origins.get(callee).cloned().unwrap_or_else(||vec![index]);
                            let mut sources=Vec::new();let mut parents=Vec::new();let mut layout=None;
                            for i in origins {
                                let source=match args.get(i).ok_or("missing aggregate reference argument")? {
                                    Expr::Borrow(target,writable)=>{
                                        if *writable!=m{return Err("aggregate reference return mutability mismatch".into());}
                                        if let Some(n)=target.strip_prefix("$box_deref$"){
                                            if let Some(a)=self.aggregate_refs.get(n){parents.push(n.to_string());a.clone()}
                                            else{let a=self.box_layouts.get(n).cloned().ok_or("expected aggregate Box")?;let (base,_,_)=self.box_binding(n).ok_or("borrow of moved Box")?;sources.push(aggregate_slots(&a).into_iter().map(|(_,t)|(base,t)).collect::<Vec<_>>());a}
                                        }else{let a=self.aggregates.get(target).cloned().ok_or("expected aggregate storage")?;sources.push(aggregate_slots(&a));a}
                                    },
                                    Expr::Name(n)=>{parents.push(n.clone());self.aggregate_refs.get(n).cloned().ok_or("expected aggregate reference")?},
                                    _=>return Err("unsupported aggregate reference source".into()),
                                };
                                if !aggregate_matches(&source,&inner,m)?{return Err("aggregate return source mismatch".into());}
                                layout=Some(source);
                            }
                            let source=layout.ok_or("missing aggregate reference origin")?;
                            let mut inputs=self.call_inputs(callee,args)?;
                            let mut slots=Vec::new();for _ in aggregate_slots(&source){let id=self.assign();self.operations.push(Op::UnsignedConstant{id,value:0,ty:Type::Usize});slots.push(id);}slots.reverse();
                            let pointer=self.assign();self.operations.push(Op::Address{id:pointer,base:slots[0]});inputs.push(pointer);self.operations.push(Op::Call{id:None,name:callee.clone(),args:inputs});
                            // A returned bundle may point into any candidate. Reserve every
                            // source conservatively; the parent links keep named aliases live.
                            for (origin,source) in sources.into_iter().enumerate(){for (offset,((base,t),&p)) in source.into_iter().zip(&slots).enumerate(){self.references.insert(format!("$aggregate${name}${origin}_{offset}"),(p,t,m,base));}}
                            for (i,parent) in parents.into_iter().enumerate(){self.reborrows.insert(format!("$region${name}${i}"),(parent,m));}
                            let mut pairs=aggregate_slots(&source).into_iter().zip(slots).map(|((_,t),pointer)|(pointer,t));
                            let alias=match source{Aggregate::Record(fields,_,r)=>{let mut keys:Vec<_>=fields.keys().cloned().collect();keys.sort();Aggregate::Record(keys.into_iter().zip(&mut pairs).collect(),m,r)},Aggregate::Array(_,_,shape)=>Aggregate::Array(pairs.collect(),m,shape)};
                            self.aggregate_refs.insert(name.clone(),alias);continue;
                        }
                    }
                    if let Expr::Call(callee,args)=expr {
                        if let Some(&(t,m,index))=self.reference_returns.get(callee){
                            let raw=self.raw_returns.contains(callee);
                            if matches!(stmt,Stmt::LetMut(..)){return Err("reference return requires immutable binding".into());}
                            if let Some(annotation)=ty{if (if raw{raw_pointer_type(annotation)?}else{reference_type(annotation)?})!=Some((t,m)){return Err("reference return annotation mismatch".into());}}
                            if self.static_returns.contains_key(callee){let inputs=self.call_inputs(callee,args)?;let pointer=self.assign();self.operations.push(Op::Call{id:Some(pointer),name:callee.clone(),args:inputs});self.references.insert(name.clone(),(pointer,t,false,STATIC_ORIGIN));continue;}
                            if let Some(origins)=self.region_origins.get(callee).cloned(){
                                // Keep every possible origin borrowed for the lifetime of the result.
                                let mut bases=Vec::new();let mut alternatives=Vec::new();
                                for i in origins {
                                    if self.aggregate_params[callee][i].is_some(){
                                        match args.get(i).ok_or("missing aggregate region argument")? {
                                            Expr::Borrow(target,writable)=>{
                                                if *writable!=m{return Err("aggregate region mutability mismatch".into());}
                                                if let Some(n)=target.strip_prefix("$box_deref$"){
                                                    if self.aggregate_refs.contains_key(n){for base in self.aggregate_return_origins(n)?{alternatives.push((base,Some((n.to_string(),m)),None));}}
                                                    else{let (base,_,_)=self.box_binding(n).ok_or("borrow of moved Box")?;bases.push(base);}
                                                }else{bases.extend(aggregate_slots(self.aggregates.get(target).ok_or("expected aggregate storage")?).into_iter().map(|v|v.0));}
                                            },
                                            Expr::Name(n)=>{if !self.aggregate_refs.contains_key(n){return Err("expected aggregate reference".into());}for base in self.aggregate_return_origins(n)?{alternatives.push((base,Some((n.clone(),m)),None));}},
                                            _=>return Err("unsupported aggregate region argument".into()),
                                        }
                                        continue;
                                    }
                                    match args.get(i).ok_or("missing region argument")? {
                                        Expr::Borrow(target,writable)=>{
                                            if *writable!=m{return Err("region union argument mismatch".into());}
                                            if let Some(parent)=target.strip_prefix("$box_deref$"){if let Some((slot,actual,writable,_))=self.references.get(parent).copied(){
                                                if actual!=t||(m&&!writable){return Err("region union argument mismatch".into());}
                                                for (origin,_,offset) in loop_predecessor_origins(parent,slot,actual,writable,&self.references,&self.reborrows,&self.heap_field_loans)?{alternatives.push((origin,Some((parent.into(),m)),offset));}continue;
                                            }}
                                            let mut offset=None;
                                            let (base,actual)=if let Some((_,actual,base,field_offset))=self.heap_field_borrow(target,*writable)?{offset=Some(field_offset);(base,actual)}
                                            else if let Some((parent,pointer,actual,_))=self.projected_reborrow(target,*writable)?{if actual!=t{return Err("region union argument mismatch".into());}for (base,span,_) in self.projected_call_loans(&parent,pointer,actual,*writable)?{alternatives.push((base,Some((parent.clone(),m)),span.map(|(offset,_)|offset)));}continue;}
                                            else{let (base,actual,_,_)=self.scalar_borrow_place(target)?;(base,actual)};
                                            if actual!=t{return Err("region union argument mismatch".into());}alternatives.push((base,None,offset));
                                        },
                                        Expr::Name(parent)=>{
                                            let (slot,actual,writable,_base)=self.references.get(parent).copied().ok_or("expected named reference argument")?;
                                            if actual!=t||(m&&!writable){return Err("region union argument mismatch".into());}
                                            for (origin,_,offset) in loop_predecessor_origins(parent,slot,actual,writable,&self.references,&self.reborrows,&self.heap_field_loans)? {alternatives.push((origin,Some((parent.clone(),m)),offset));}
                                        },
                                        _=>return Err("unsupported region union argument".into()),
                                    }
                                }
                                let inputs=self.call_inputs(callee,args)?;let pointer=self.assign();self.operations.push(Op::Call{id:Some(pointer),name:callee.clone(),args:inputs});
                                alternatives.extend(bases.into_iter().map(|base|(base,None,None)));
                                if alternatives.is_empty(){alternatives.push((pointer,None,None));}
                                let (base,parent,offset)=alternatives[0].clone();
                                self.references.insert(name.clone(),(pointer,t,m,base));
                                if let Some(parent)=parent{self.reborrows.insert(name.clone(),parent);}
                                if let Some(offset)=offset{self.heap_field_loans.insert(name.clone(),offset);}
                                for (i,(base,parent,offset)) in alternatives.into_iter().enumerate(){
                                    let key=format!("$aggregate${name}$union{i}");let region=format!("$region${name}$union{i}");
                                    self.references.insert(key.clone(),(pointer,t,m,base));
                                    if let Some(parent)=parent{self.reborrows.insert(region.clone(),parent);}
                                    if let Some(offset)=offset{self.heap_field_loans.insert(key,offset);self.heap_field_loans.insert(region,offset);}
                                }
                                continue;
                            }
                            let source=args.get(index).ok_or("missing reference argument")?;
                            if self.aggregate_params[callee][index].is_some(){
                                // Reserve the entire source aggregate until the returned scalar's
                                // last use. The callee may select different fields along branches.
                                let mut storage=Vec::new();let mut parent=None;
                                match source {
                                    Expr::Borrow(target,borrow_mut)=>{
                                        if *borrow_mut!=m{return Err("projected return borrow mutability mismatch".into());}
                                        if let Some(n)=target.strip_prefix("$box_deref$"){
                                            if self.aggregate_refs.contains_key(n){parent=Some(n.to_string());}
                                            else if let Some(layout)=self.box_layouts.get(n){let (base,_,_)=self.box_binding(n).ok_or("borrow of moved Box")?;storage.extend(aggregate_slots(layout).into_iter().take(1).map(|(_,t)|(base,t)));}
                                            else{return Err("expected aggregate reference source".into());}
                                        }else{storage=aggregate_slots(self.aggregates.get(target).ok_or("expected aggregate storage")?);}
                                    },
                                    Expr::Name(n)=>{if !self.aggregate_refs.contains_key(n){return Err("expected aggregate reference source".into());}self.check_reference_access(n,m)?;parent=Some(n.clone());},
                                    _=>return Err("unsupported projected reference source".into()),
                                }
                                let inputs=self.call_inputs(callee,args)?;let pointer=self.assign();self.operations.push(Op::Call{id:Some(pointer),name:callee.clone(),args:inputs});
                                // Only narrow the loan when the callee's direct-return summary
                                // identifies a concrete leaf of an existing aggregate reference.
                                if let (Some(parent),Some((_,field)))=(&parent,self.direct_return_fields.get(callee)) {
                                    if let Some(Aggregate::Record(fields,..))=self.aggregate_refs.get(parent) {
                                        let &(leaf,actual)=fields.get(field).ok_or("missing returned field")?;
                                        if actual!=t{return Err("returned field type mismatch".into());}
                                        let loans=self.projected_call_loans(parent,leaf,t,m)?;
                                        let &(base,span,_)=loans.first().ok_or("missing returned leaf storage")?;
                                        // Carry signature-wide storage reservations through the same
                                        // transfer domain as returned leaf provenance. A standalone
                                        // region edge would otherwise disappear when a reference is
                                        // copied or joined into another binding.
                                        let mut signature_origins=Vec::new();
                                        for (slot,ty) in aggregate_slots(self.aggregate_refs.get(parent).unwrap()) {
                                            signature_origins.extend(self.projected_call_loans(parent,slot,ty,m)?.into_iter().map(|(origin,_,_)|origin));
                                        }
                                        signature_origins.sort_unstable();
                                        signature_origins.dedup();
                                        for (i,origin) in signature_origins.into_iter().enumerate(){
                                            let suffix=format!("signature{i}");
                                            self.references.insert(format!("$aggregate${name}${suffix}"),(pointer,t,m,origin));
                                            self.reborrows.insert(format!("$region${name}${suffix}"),(parent.clone(),m));
                                        }
                                        self.references.insert(name.clone(),(pointer,t,m,base));
                                        self.reborrows.insert(name.clone(),(parent.clone(),m));
                                        // The signature borrows the entire aggregate, even when the
                                        // implementation returns a known leaf. Keep that lexical
                                        // restriction separate from the returned pointer provenance.
                                        self.reborrows.insert(format!("$region${name}$wholecall"),(parent.clone(),m));
                                        if let Some((offset,_))=span{self.heap_field_loans.insert(name.clone(),offset);}
                                        for (i,(origin,span,_)) in loans.into_iter().enumerate(){
                                            let key=format!("$aggregate${name}$leaf{i}");let region=format!("$region${name}$leaf{i}");
                                            self.references.insert(key.clone(),(pointer,t,m,origin));
                                            self.reborrows.insert(region.clone(),(parent.clone(),m));
                                            if let Some((offset,_))=span{self.heap_field_loans.insert(key,offset);self.heap_field_loans.insert(region,offset);}
                                        }
                                        continue;
                                    }
                                }
                                if let Some(ref parent)=parent {storage.extend(self.aggregate_return_origins(parent)?.into_iter().map(|base|(base,t)));}
                                let base=storage.first().map(|v|v.0).ok_or("missing aggregate return storage")?;
                                self.references.insert(name.clone(),(pointer,t,m,base));
                                for (base,ty) in storage{self.references.insert(format!("$aggregate${name}${base}"),(pointer,ty,m,base));if let Some(ref parent)=parent{self.reborrows.insert(format!("$region${name}${base}"),(parent.clone(),m));}}
                                if let Some(parent)=parent{self.reborrows.insert(name.clone(),(parent,m));}
                                continue;
                            }
                            let deref_source=if !raw {if let Expr::Borrow(target,writable)=source {if *writable!=m{return Err("returned reference borrow mutability mismatch".into());}target.strip_prefix("$box_deref$").filter(|p|self.references.contains_key(*p)).map(|p|Expr::Name(p.into()))}else{None}}else{None};
                            let source=deref_source.as_ref().unwrap_or(source);
                            let mut returned_parent=None;let mut returned_offset=None;let mut projected_origins=Vec::new();
                            let base=match source {
                                Expr::Borrow(target,borrow_mut)=>{
                                    if *borrow_mut!=m{return Err("returned reference borrow mutability mismatch".into());}
                                    let target=target.strip_prefix("$raw$").unwrap_or(target);
                                    if !raw{if let Some((_,_,base,offset))=self.heap_field_borrow(target,*borrow_mut)?{returned_offset=Some(offset);base}else if let Some((parent,pointer,actual,_))=self.projected_reborrow(target,*borrow_mut)?{if actual!=t{return Err("projected return argument mismatch".into());}projected_origins=self.projected_call_loans(&parent,pointer,actual,*borrow_mut)?;let &(base,span,_)=projected_origins.first().ok_or("missing projected return storage")?;returned_offset=span.map(|(offset,_)|offset);returned_parent=Some(parent);base}else{self.scalar_borrow_place(target)?.0}}
                                    else{self.scalar_borrow_place(target)?.0}
                                },
                                Expr::Name(binding)=>{let (_,_,mutable,base)=self.references.get(&if raw{format!("$raw${binding}")}else{binding.clone()}).copied().ok_or("expected reference argument")?;if raw&&mutable{return Err("returning a named mutable raw pointer is not supported".into());}base},
                                _=>return Err("unsupported returned reference origin".into()),
                            };
                            let alternatives=if !raw {if let Expr::Name(parent)=source {
                                let (slot,actual,writable,_)=self.references[parent];
                                loop_predecessor_origins(parent,slot,actual,writable,&self.references,&self.reborrows,&self.heap_field_loans)?
                            }else{Vec::new()}}else{Vec::new()};
                            let inputs=self.call_inputs(callee,args)?;let pointer=self.assign();self.operations.push(Op::Call{id:Some(pointer),name:callee.clone(),args:inputs});self.references.insert(if raw{format!("$raw${name}")}else{name.clone()},(pointer,t,m,base));
                            for (i,(origin,span,_)) in projected_origins.into_iter().skip(1).enumerate(){
                                let key=format!("$aggregate${name}$projection{i}");let region=format!("$region${name}$projection{i}");
                                self.references.insert(key.clone(),(pointer,t,m,origin));
                                if let Some(ref parent)=returned_parent{self.reborrows.insert(region.clone(),(parent.clone(),m));}
                                if let Some((offset,_))=span{self.heap_field_loans.insert(key,offset);self.heap_field_loans.insert(region,offset);}
                            }
                            if let Expr::Name(parent)=source {for (i,(origin,_,offset)) in alternatives.into_iter().skip(1).enumerate(){
                                let key=format!("$aggregate${name}$call{i}");let region=format!("$region${name}$call{i}");
                                self.references.insert(key.clone(),(pointer,t,m,origin));
                                self.reborrows.insert(region.clone(),(parent.clone(),m));
                                if let Some(offset)=offset{self.heap_field_loans.insert(key,offset);self.heap_field_loans.insert(region,offset);}
                            }}
                            if !raw{if let Expr::Name(parent)=source{returned_parent=Some(parent.clone());returned_offset=self.heap_field_loans.get(parent).copied();}if let Some(parent)=returned_parent{self.reborrows.insert(name.clone(),(parent,m));}if let Some(offset)=returned_offset{self.heap_field_loans.insert(name.clone(),offset);}}continue;
                        }
                    }
                    if let Expr::Borrow(target,mutable)=expr {
                        if matches!(stmt,Stmt::LetMut(..)){
                            if target.starts_with("$raw$"){return Err("mutable raw-pointer bindings are not supported".into());}
                            self.mutable_reference_bindings.insert(name.clone());
                        }
                        let raw=target.starts_with("$raw$");let target=target.strip_prefix("$raw$").unwrap_or(target);
                        // Runtime-indexed scalar borrows are unknown-range loans. A
                        // lexical pointer identity is separate from every possible
                        // element storage origin, so independent borrow sites never
                        // imply that runtime indices are disjoint.
                        if !raw {
                            if let Some((array,index))=target.split_once("[$dynamic$") {
                                if index.contains('[') {return Err("nested dynamic scalar borrows unsupported".into());}
                                let (values,shape,writable)=match self.aggregates.get(array) {
                                    Some(Aggregate::Array(values,writable,shape)) =>(values.clone(),shape.clone(),*writable),
                                    _=>return Err("runtime-indexed borrow requires local array storage".into()),
                                };
                                if shape.len()!=1 {return Err("runtime-indexed borrow requires one-dimensional scalar array".into());}
                                if *mutable && !writable {return Err("mutable reference requires mutable array".into());}
                                let index=index.strip_suffix(']').unwrap_or(index);
                                let (index_id,index_type)=self.expression(&Expr::Name(index.into()))?;
                                if !matches!(index_type,Type::I32|Type::Usize) {return Err("invalid array index type".into());}
                                for &(slot,_) in &values {self.check_borrow_access(slot,*mutable)?;}
                                let element=values[0].1;
                                if let Some(annotation)=ty {
                                    if reference_type(annotation)?!=Some((element,*mutable)) {
                                        return Err("runtime-indexed reference annotation mismatch".into());
                                    }
                                }
                                // IndexedLoad has a native bounds trap. Its table
                                // entries are element addresses, not element values.
                                let mut table=0;
                                for &(slot,_) in values.iter().rev() {
                                    table=self.assign();self.operations.push(Op::Address{id:table,base:slot});
                                }
                                let selected=self.assign();
                                self.operations.push(Op::IndexedLoad{id:selected,base:table,len:values.len(),index:index_id});
                                let pointer=self.local_slots.get(&(stmt as *const Stmt as usize)).copied()
                                    .unwrap_or_else(||self.assign());
                                self.operations.push(Op::Copy{id:pointer,value:selected});
                                self.references.insert(name.clone(),(pointer,element,*mutable,values[0].0));
                                // Every possible element remains reserved for the
                                // entire lifetime of this binding. Unknown offsets
                                // are intentionally *not* narrowed to one index.
                                for (i,&(origin,_)) in values.iter().enumerate().skip(1) {
                                    self.references.insert(format!("$aggregate${name}$dynamic{i}"),(pointer,element,*mutable,origin));
                                }
                                continue;
                            }
                        }
                        if !raw{if let Some(parent)=target.strip_prefix("$box_deref$"){if let Some((pointer,t,writable,base))=self.references.get(parent).copied(){
                            self.check_reference_access(parent,*mutable)?;
                            if *mutable&&!writable{return Err("mutable reborrow of shared reference".into());}
                            if let Some(annotation)=ty{if reference_type(annotation)?!=Some((t,*mutable)){return Err("reborrow annotation mismatch".into());}}
                            // A dereference reborrow inherits every possible storage origin,
                            // not merely the representative pointer's origin.
                            let origins=loop_predecessor_origins(parent,pointer,t,writable,
                                &self.references,&self.reborrows,&self.heap_field_loans)?;
                            self.references.insert(name.clone(),(pointer,t,*mutable,base));
                            if let Some(&offset)=self.heap_field_loans.get(parent){self.heap_field_loans.insert(name.clone(),offset);}
                            self.reborrows.insert(name.clone(),(parent.into(),*mutable));
                            for (index,(origin,_,offset)) in origins.into_iter().skip(1).enumerate(){
                                let suffix=format!("reborrow{index}");
                                let alternative=format!("$aggregate${name}${suffix}");
                                let region=format!("$region${name}${suffix}");
                                self.references.insert(alternative.clone(),(pointer,t,*mutable,origin));
                                self.reborrows.insert(region.clone(),(parent.into(),*mutable));
                                if let Some(offset)=offset {
                                    self.heap_field_loans.insert(alternative,offset);
                                    self.heap_field_loans.insert(region,offset);
                                }
                            }
                            continue;
                        }}}
                        if !raw{if let Some((pointer,t,base,offset))=self.heap_field_borrow(target,*mutable)?{
                            if let Some(annotation)=ty{if reference_type(annotation)?!=Some((t,*mutable)){return Err("heap field reference annotation mismatch".into());}}
                            self.references.insert(name.clone(),(pointer,t,*mutable,base));self.heap_field_loans.insert(name.clone(),offset);continue;
                        }}
                        if !raw{if let Some((parent,pointer,t,base))=self.projected_reborrow(target,*mutable)?{
                            if let Some(annotation)=ty{if reference_type(annotation)?!=Some((t,*mutable)){return Err("projected reference annotation mismatch".into());}}
                            let loans=self.projected_call_loans(&parent,pointer,t,*mutable)?;
                            self.references.insert(name.clone(),(pointer,t,*mutable,base));
                            if let Some((_,Some((offset,_)),_))=loans.first(){self.heap_field_loans.insert(name.clone(),*offset);}
                            for (i,(origin,span,_)) in loans.into_iter().skip(1).enumerate(){
                                let key=format!("$aggregate${name}$projection{i}");let region=format!("$region${name}$projection{i}");
                                self.references.insert(key.clone(),(pointer,t,*mutable,origin));self.reborrows.insert(region.clone(),(parent.clone(),*mutable));
                                if let Some((offset,_))=span{self.heap_field_loans.insert(key,offset);self.heap_field_loans.insert(region,offset);}
                            }
                            self.reborrows.insert(name.clone(),(parent,*mutable));continue;
                        }}
                        if raw && !*mutable && !self.variables.contains_key(target) && !self.aggregates.contains_key(target) && !self.references.contains_key(target) && !self.boxes.contains_key(target) {
                            if let Some(data)=self.statics.get(target) {
                                if data.ty=="i128"||data.ty=="u128" {
                                    if let Some(annotation)=ty {
                                        if annotation!=&format!("*const {}",data.ty){return Err("wide static raw pointer annotation mismatch".into());}
                                    }
                                    // A wide static raw pointer is opaque in this lowering.
                                    // It can be converted to usize for bytewise memory access,
                                    // but dereferencing as a scalar would truncate it.
                                    let pointer=self.static_address(target);
                                    self.references.insert(format!("$raw${name}"),(pointer,Type::Unit,false,STATIC_ORIGIN));
                                    continue;
                                }
                            }
                        }
                        if !raw {
                            self.active_aggregate_borrow=Some((stmt as *const Stmt as usize,0));
                            let aggregate_result=self.bind_aggregate_ref(name,target,ty.as_deref(),*mutable);
                            self.active_aggregate_borrow=None;
                            if aggregate_result?{continue;}
                        }
                        let (base,t,writable,heap)=self.scalar_borrow_place(target)?;
                        if let Some(annotation)=ty {let (prefix,element)=if raw{if let Some(t)=annotation.strip_prefix("*mut "){(true,t)}else if let Some(t)=annotation.strip_prefix("*const "){(false,t)}else{return Err("expected raw pointer annotation".into());}}else if let Some(t)=annotation.strip_prefix("&mut "){(true,t)}else if let Some(t)=annotation.strip_prefix('&'){(false,t)}else{return Err("expected reference annotation".into());};if prefix!=*mutable||Type::parse(element)?!=t{return Err("reference annotation mismatch".into());}}
                        if *mutable && !writable{return Err("mutable reference requires mutable local".into());}
                        if self.references.values().any(|r|r.3==base && (*mutable||r.2)){return Err("conflicting local borrow".into());}
                        // A lexical reference declaration owns an already reserved slot.
                        // Its semantic identity must not depend on temporaries
                        // emitted by preceding expression evaluation.
                        let pointer=if heap {base} else {
                            let id=self.local_slots.get(&(stmt as *const Stmt as usize)).copied()
                                .unwrap_or_else(||self.assign());
                            self.operations.push(Op::Address{id,base});id
                        };
                        let origin=if !raw&&self.static_type(target).is_some(){STATIC_ORIGIN}else{base};self.references.insert(if raw{format!("$raw${name}")}else{name.clone()},(pointer,t,*mutable,origin));continue;
                    }
                    if self.is_record(expr){let (record,values)=self.record_snapshot(expr)?;if let Some(rest)=name.strip_prefix("$destructure_"){let count=rest.split('_').next().and_then(|n|n.parse::<usize>().ok());let top_fields:HashSet<&str>=values.keys().filter_map(|k|k.split('.').next()).collect();if !record.starts_with("$tuple_")||count!=Some(top_fields.len()){return Err("tuple pattern arity mismatch".into());}}if ty.as_ref().is_some_and(|t|t!=&record){return Err(format!("struct annotation mismatch: expected {ty:?}, got {record}"));}self.variables.remove(name);let aggregate=self.stabilize_aggregate_storage(stmt,Aggregate::Record(values,matches!(stmt,Stmt::LetMut(..)),record));self.aggregates.insert(name.clone(),aggregate);continue;}
                    if name.starts_with("$destructure_"){return Err("expected tuple in destructuring".into());}if self.is_array(expr){let (mut values,shape)=self.array_snapshot(expr)?;if let Some(t)=ty{let (element,dims)=array_annotation(t)?;if dims!=shape||element!=values[0].1{return Err("array annotation mismatch".into());}}for v in values.iter_mut().rev(){let id=self.assign();self.operations.push(Op::Copy{id,value:v.0});v.0=id;}self.variables.remove(name);let aggregate=self.stabilize_aggregate_storage(stmt,Aggregate::Array(values,matches!(stmt,Stmt::LetMut(..)),shape));self.aggregates.insert(name.clone(),aggregate);continue;}
                    if matches!(expr,Expr::Record(..)|Expr::Array(..)|Expr::Repeat(..)) {
                        let mutable=matches!(stmt,Stmt::LetMut(..));
                        let aggregate=match expr {
                            Expr::Record(..)=>{let (record,values)=self.record_snapshot(expr)?;if ty.as_ref().is_some_and(|t|t!=&record){return Err(format!("struct annotation mismatch: expected {ty:?}, got {record}"));}Aggregate::Record(values,mutable,record)},
                            Expr::Array(..)|Expr::Repeat(..)=>{let shape=array_shape(expr)?;let count=shape.iter().try_fold(1usize,|a,b|a.checked_mul(*b)).ok_or("array size overflow")?;if count>256{return Err("array exceeds 256 scalar elements".into());}let hint=self.inferred.get(&(expr as *const Expr as usize)).copied();if let Some(t)=ty{let (_,dims)=array_annotation(t)?;if dims!=shape{return Err("array length mismatch".into());}}let mut values=self.array_values(expr,hint)?;if values.iter().any(|v|v.1==Type::Unit||v.1!=values[0].1){return Err("array element type mismatch".into());}for v in values.iter_mut().rev(){let id=self.assign();self.operations.push(Op::Copy{id,value:v.0});v.0=id;}Aggregate::Array(values,mutable,shape)},_=>unreachable!()};
                        self.variables.remove(name);let aggregate=self.stabilize_aggregate_storage(stmt,aggregate);self.aggregates.insert(name.clone(),aggregate);continue;
                    }
                    // A runtime projection of an aggregate reference creates a
                    // pointer-valued temporary. Give that pointer the lexical
                    // use-site identity rather than a replay-dependent SSA ID.
                    self.active_dynamic_projection=matches!(expr,Expr::Index(..))
                        .then_some(stmt as *const Stmt as usize);
                    let evaluated=self.contextual(expr,ty.as_deref().map(Type::parse).transpose()?.or_else(||self.inferred.get(&(expr as *const Expr as usize)).copied()));
                    self.active_dynamic_projection=None;
                    let (value,actual)=evaluated?;
                    self.aggregates.remove(name);
                    if actual==Type::Unit{return Err("unit values cannot be stored in a local".into());}
                    if let Some(t)=ty{if Type::parse(t)?!=actual{return Err(format!("type mismatch in let '{name}'"));}}
                    let mutable=matches!(stmt,Stmt::LetMut(..));
                    let id=if mutable || self.borrowing{let id=if self.borrowing {self.local_slots[&(stmt as *const Stmt as usize)]} else {self.assign()};self.operations.push(Op::Copy{id,value});id}else{value};
                    self.variables.insert(name.clone(),(id,actual,mutable));
                }
                Stmt::DerefAssign(n,e)=>{if self.conditional_box_owners.contains(n){return Err("conditionally consumed Box cannot be written".into());}if let Some((pointer,ty,mutable))=self.box_binding(n){if ty==Type::Unit{return Err("whole aggregate Box assignment unsupported".into());}if !mutable{return Err("immutable Box".into());}self.check_borrow_access(pointer,true)?;let (value,actual)=self.contextual(e,Some(ty))?;if self.box_binding(n).map(|v|v.0)!=Some(pointer){return Err("Box moved during assignment".into());}self.check_borrow_access(pointer,true)?;if actual!=ty{return Err("Box assignment type mismatch".into());}self.operations.push(Op::HeapStore{pointer,value,ty});continue;}self.check_reference_access(n,true)?;let (pointer,ty,mutable,_)=self.deref_binding(n).copied().ok_or("unknown local reference or raw pointer dereference outside unsafe")?;if !mutable{return Err("cannot write through shared reference".into());}let (value,actual)=self.contextual(e,Some(ty))?;if actual!=ty{return Err("reference assignment type mismatch".into());}self.operations.push(Op::HeapStore{pointer,value,ty});}
                Stmt::Compound(place,operator,expr)=>{
                    if self.projected_assignment(place,expr,Some(*operator))?{continue;}
                    // Primitive compound assignment evaluates RHS before the place.
                    let hint=self.hint(place);let (rhs,rt)=self.contextual(expr,hint)?;
                    let (slot,ty,indexed)=match place {
                        Expr::Name(name)=>{let (id,ty,m)=self.variables.get(name).copied().ok_or("unknown binding")?;if self.references.values().any(|r|r.3==id){return Err("cannot assign borrowed local".into());}if !m{return Err("compound assignment requires mutable binding".into());}(id,ty,None)},
                        Expr::Field(name,field)=>{match self.aggregates.get(name){Some(Aggregate::Record(fields,true,_))=>{let (id,ty)=fields.get(field).copied().ok_or("unknown field")?;self.check_borrow_access(id,true)?;(id,ty,None)},_=>return Err("compound assignment requires mutable record".into())}},
                        Expr::Index(name,index)=>self.array_place(name,index,true)?,
                        _=>return Err("invalid compound assignment target".into())
                    };
                    if ty!=rt || !matches!(ty,Type::I8|Type::U8|Type::I16|Type::U16|Type::I32|Type::I64|Type::Isize|Type::U32|Type::U64|Type::Usize|Type::F32|Type::F64){return Err("compound assignment requires matching numeric types".into());}
                    let id=self.assign();self.operations.push(arithmetic_op(id,*operator,slot,rhs,ty)?);
                    if let Some((base,len,index))=indexed{self.operations.push(Op::IndexedStore{base,len,index,value:id});}else{self.operations.push(Op::Copy{id:slot,value:id});}
                }
                Stmt::IndexAssign(name,index,expr)=>{if self.projected_assignment(&Expr::Index(name.clone(),index.clone()),expr,None)?{continue;}if matches!(self.aggregates.get(name),Some(Aggregate::Array(_,_,s)) if index.len()<s.len()){self.array_write(name,index,expr)?;continue;}let hint=match self.aggregates.get(name){Some(Aggregate::Array(v,true,_))=>v[0].1,_=>return Err("indexed assignment requires mutable array".into())};let (value,ty)=self.contextual(expr,Some(hint))?;if ty!=hint{return Err("array assignment type mismatch".into());}let (slot,_,indexed)=self.array_place(name,index,true)?;if let Some((base,len,index))=indexed{self.operations.push(Op::IndexedStore{base,len,index,value});}else{self.operations.push(Op::Copy{id:slot,value});}}
                Stmt::FieldAssign(name,field,expr)=>{
                    // A nested record field represents a range of scalar slots. Resolve
                    // its *declared* nominal type, rather than accepting equal leaf layouts.
                    if let Some(Aggregate::Record(dest,mutable,root))=self.aggregates.get(name).cloned(){
                        let mut record=root.clone();
                        let mut nested=true;
                        for component in field.split('.') {
                            let declared=self.record_declarations.get(&record).and_then(|f|f.get(component));
                            match declared {
                                Some(next) if self.record_declarations.contains_key(next)=>record=next.clone(),
                                _=>{nested=false;break;}
                            }
                        }
                        if nested {
                            if !mutable{return Err("nested record assignment requires mutable binding".into());}
                            let (source,values)=self.record_snapshot(expr)?;
                            if source!=record{return Err("nested record assignment nominal type mismatch".into());}
                            let prefix=format!("{field}.");
                            for (leaf,(value,ty)) in values {
                                let target=format!("{prefix}{leaf}");
                                let (slot,expected)=dest.get(&target).copied().ok_or("invalid nested record destination")?;
                                if ty!=expected{return Err("nested record assignment leaf mismatch".into());}
                                self.check_borrow_access(slot,true)?;
                                self.operations.push(Op::Copy{id:slot,value});
                            }
                            continue;
                        }
                    }
                    if self.projected_assignment(&Expr::Field(name.clone(),field.clone()),expr,None)?{continue;}let (id,ty)=match self.aggregates.get(name){Some(Aggregate::Record(fields,true,_))=>fields.get(field).copied().ok_or("unknown field")?,_=>return Err("field assignment requires mutable record".into())};self.check_borrow_access(id,true)?;let (value,actual)=self.contextual(expr,Some(ty))?;if ty!=actual{return Err("field assignment type mismatch".into());}self.operations.push(Op::Copy{id,value});}
                Stmt::Assign(name,expr)=>{
                    if let Some((slot,element,writable,old_origin))=self.references.get(name).copied(){
                        if !self.mutable_reference_bindings.contains(name){return Err("cannot reassign immutable reference binding".into());}
                        // Nested control-flow joins require a reference-value phi and
                        // predecessor-specific region sets. Reject them until that
                        // lowering exists, rather than silently forgetting origins.
                        // Loop-body transfers are joined back into the header below; branch
                        // transfers use the same predecessor-origin join as outer ifs.
                        if self.reborrows.iter().any(|(child,(parent,_))| parent==name && child!=name){
                            return Err("cannot reassign reference while a child reborrow remains live".into());
                        }
                        if matches!(expr,Expr::Name(source) if source==name){continue;}
                        let mut deref_alternatives=Vec::new();
                        let (pointer,ty,mutability,origin,parent,offset)=match expr{
                            Expr::Name(source)=>{
                                let (p,t,m,o)=self.references.get(source).copied().ok_or("reference assignment requires a reference source")?;
                                self.check_reference_access(source,m)?;
                                (p,t,m,o,if m {Some((source.clone(),true))} else {self.reborrows.get(source).cloned()},self.heap_field_loans.get(source).copied())
                            },
                            Expr::Borrow(target,m)=>{
                                if let Some(source)=target.strip_prefix("$box_deref$").filter(|n|self.references.contains_key(*n)){
                                    let (p,t,w,o)=self.references[source];
                                    if source==name{return Err("self reborrow assignment unsupported".into());}
                                    // The destination's previous loan ends when a direct
                                    // reborrow overwrites it. Ignore only that binding's
                                    // own loans, not those of any other live child.
                                    if self.reborrows.iter().any(|(child,(parent,exclusive))|
                                        parent==source && (*m||*exclusive) && child!=name
                                        && synthetic_loan_owner(child)!=Some(name.as_str())) {
                                        return Err("conflicting access through reborrowed reference".into());
                                    }
                                    if *m&&!w{return Err("mutable reborrow of shared reference".into());}
                                    deref_alternatives=loop_predecessor_origins(source,p,t,w,&self.references,&self.reborrows,&self.heap_field_loans)?
                                        .into_iter().skip(1).map(|(o,_,off)|(o,Some((source.to_string(),*m)),off)).collect();
                                    (p,t,*m,o,Some((source.to_string(),*m)),self.heap_field_loans.get(source).copied())
                                }else if let Some((parent,p,t,o))=self.projected_reborrow(target,*m)?{
                                    let loans=self.projected_call_loans(&parent,p,t,*m)?;
                                    let offset=loans.first().and_then(|(_,span,_)|span.map(|(off,_)|off));
                                    deref_alternatives=loans.into_iter().skip(1)
                                        .map(|(origin,span,_)|(origin,Some((parent.clone(),*m)),span.map(|(off,_)|off))).collect();
                                    (p,t,*m,o,Some((parent,*m)),offset)
                                }else if let Some((p,t,o,off))=self.heap_field_borrow(target,*m)?{
                                    (p,t,*m,o,None,Some(off))
                                }else{
                                    let (base,t,allowed,heap)=self.scalar_borrow_place(target)?;
                                    if *m&&!allowed{return Err("mutable reference requires mutable local".into());}
                                    self.check_borrow_access(base,*m)?;
                                    let p=if heap{base}else{
                                        let id=self.reference_assignment_slots.get(&(stmt as *const Stmt as usize))
                                            .map(|ids|ids.0).unwrap_or_else(||self.assign());
                                        self.operations.push(Op::Address{id,base});id
                                    };
                                    (p,t,*m,if self.static_type(target).is_some(){STATIC_ORIGIN}else{base},None,None)
                                }
                            },
                            _=>return Err("reference reassignment requires a borrow or named reference".into()),
                        };
                        if ty!=element||mutability!=writable{return Err("reference reassignment type or mutability mismatch".into());}
                        // Reassigning a reference must preserve the parent of every
                        // possible *old* value as well as those inherited from a
                        // named source. Otherwise an alternative origin can survive
                        // the loop join without its reborrow relationship.
                        let old_parent=self.reborrows.get(name).cloned();
                        // Reserve one stable identity regardless of the number of
                        // provenance alternatives discovered during loop replay.
                        let transfer_id=self.reference_assignment_slots
                            .get(&(stmt as *const Stmt as usize)).map(|ids|ids.1)
                            .unwrap_or_else(||self.assign());
                        let old_offset=self.heap_field_loans.get(name).copied();
                        if origin!=old_origin || old_offset!=offset
                            || old_parent!=parent {
                            let identity=self.join_loan_identities.identity_checked((old_origin,old_parent.clone(),old_offset))?;
                            let suffix=format!("previous{transfer_id}_{identity}");
                            let alternative=format!("$aggregate${name}${suffix}");
                            let region=format!("$region${name}${suffix}");
                            write_loan_alternative(alternative,region,slot,element,writable,old_origin,old_parent,old_offset,
                                &mut self.references,&mut self.reborrows,&mut self.heap_field_loans);
                        }
                        if let Expr::Name(source)=expr {
                            let (source_slot,_,_,_)=self.references.get(source).copied()
                                .ok_or("reference assignment source disappeared")?;
                            let extras=reference_assignment_source_alternatives(
                                source,source_slot,element,writable,
                                &self.references,&self.reborrows,&self.heap_field_loans)?;
                            deref_alternatives=extras;
                        }
                        {
                            for (o,inherited,projected_offset) in deref_alternatives {
                                let identity=self.join_loan_identities.identity_checked((o,inherited.clone(),projected_offset))?;
                                let new_suffix=format!("source{transfer_id}_{identity}");
                                let alternative=format!("$aggregate${name}${new_suffix}");
                                let region=format!("$region${name}${new_suffix}");
                                write_loan_alternative(alternative,region,slot,element,writable,o,inherited,projected_offset,
                                    &mut self.references,&mut self.reborrows,&mut self.heap_field_loans);
                            }
                        }
                        self.operations.push(Op::Copy{id:slot,value:pointer});
                        self.references.insert(name.clone(),(slot,element,writable,origin));
                        if let Some(parent)=parent{self.reborrows.insert(name.clone(),parent);}else{self.reborrows.remove(name);}
                        if let Some(offset)=offset{self.heap_field_loans.insert(name.clone(),offset);}else{self.heap_field_loans.remove(name);}
                        continue;
                    }
                    if let Some((slot,t,mutable))=self.box_slots.get(name).copied(){
                    if !mutable{return Err("assignment requires mutable Box".into());}
                    let live=self.boxes.get(name).is_some_and(Option::is_some);
                    if !live&&self.protected_boxes.contains(name)&&!self.loops.last().is_some_and(|(_,_,keep)|keep.contains(name)){return Err("conditional reinitialization of moved Box unsupported".into());}
                    if live{self.check_borrow_access(slot,true)?;}
                    let pointer=if t==Type::Unit{let expected=self.box_layouts[name].clone();let annotation=match &expected{Aggregate::Record(_,_,r)=>Some(r.as_str()),_=>None};let hint=match &expected{Aggregate::Array(v,..)=>Some(v[0].1),_=>None};let (pointer,layout)=self.aggregate_box_value(expr,annotation,hint)?;if !Self::same_box_layout(&expected,&layout){return Err("aggregate Box assignment type mismatch".into());}pointer}else{self.owned_value(expr,Some(t))?.0};
                    // Evaluate RHS first: it may consume the old value, including self-assignment.
                    if self.boxes.get(name).is_some_and(Option::is_some){
                        self.check_borrow_access(slot,true)?;
                        self.free_box_if_initialized(name,slot);
                    }
                    if pointer!=slot{self.operations.push(Op::Copy{id:slot,value:pointer});}
                    self.boxes.insert(name.clone(),Some((slot,t,mutable)));
                    self.conditional_box_owners.remove(name);
                    self.set_box_initialized(name,true);continue;
                }if let Some(Aggregate::Record(dest,mutable,record))=self.aggregates.get(name).cloned(){if !mutable{return Err("assignment requires mutable struct".into());}let (source,values)=self.record_snapshot(expr)?;if source!=record{return Err("struct assignment type mismatch".into());}let mut keys:Vec<_>=dest.keys().collect();keys.sort();for k in keys{self.check_borrow_access(dest[k].0,true)?;self.operations.push(Op::Copy{id:dest[k].0,value:values[k].0});}continue;}if matches!(self.aggregates.get(name),Some(Aggregate::Array(..))){self.array_write(name,&[],expr)?;continue;}let (id,ty,mutable)=self.variables.get(name).copied().ok_or_else(||{let hint=crate::frontend::suggest_similar(name,self.variables.keys().map(String::as_str)).unwrap_or_default();format!("unresolved variable '{name}'{hint}")})?;if self.references.values().any(|r|r.3==id){return Err("cannot assign borrowed local".into());}if !mutable{return Err(format!("cannot assign to immutable binding '{name}'"));}let (value,actual)=self.contextual(expr,Some(ty))?;if ty!=actual{return Err(format!("type mismatch in assignment to '{name}'"));}self.operations.push(Op::Copy{id,value});}
                Stmt::If(cond,yes,no)=>{
                    let (value,ty)=self.expression(cond)?;if ty!=Type::Bool{return Err("if condition must be bool".into());}
                    let otherwise=self.next_label;let end=otherwise+1;self.next_label+=2;
                    self.operations.push(Op::BranchFalse{value,label:otherwise});
                    let scope=self.variables.clone();let aggregates=self.aggregates.clone();
                    let allow_merge=self.loops.is_empty();
                    let mut after=continuation.clone();
                    for (name,&last) in &last_use {if last>index {after.insert(name.clone());}}
                    let yes_effects=loan_branch_effects(yes);
                    // A terminating branch inside a loop may reach `break` or
                    // `continue`. Its edge snapshot must retain outer
                    // reference bindings used by the loop header or exit.
                    // Only an ordinary non-loop terminal arm may discard the
                    // enclosing continuation at this point.
                    let yes_after=if yes_effects.reaches_continuation || !self.loops.is_empty() {after.clone()} else {HashSet::new()};
                    let prior_uncertain=self.conditional_box_owners.clone();
                    let entering_boxes=self.boxes.clone();
                    let (yes_ends,yes_boxes)=self.statements(yes,true,allow_merge,&yes_after)?;
                    let yes_uncertain=self.conditional_box_owners.clone();
                    self.conditional_box_owners=prior_uncertain.clone();
                    let yes_references=self.branch_reference_state.take();
                    self.variables=scope.clone();self.aggregates=aggregates.clone();
                    // Both arms start with the same ownership bindings. Keeping
                    // the first arm's consumed owners would miscompile the else
                    // arm, especially for Boxes declared in a loop iteration.
                    self.boxes=entering_boxes.clone();
                    if !yes_ends{self.operations.push(Op::Jump{label:end});}
                    self.operations.push(Op::Label{label:otherwise});
                    let no_effects=loan_branch_effects(no);
                    let no_after=if no_effects.reaches_continuation || !self.loops.is_empty() {after.clone()} else {HashSet::new()};
                    let (no_ends,no_boxes)=self.statements(no,true,allow_merge,&no_after)?;
                    let no_uncertain=self.conditional_box_owners.clone();
                    self.conditional_box_owners=prior_uncertain;
                    let no_references=self.branch_reference_state.take();
                    {
                        // Each arm lowered its pointer writes into the same stable
                        // binding slot. Only the compile-time provenance must be
                        // merged. Retain every feasible origin, including parent
                        // reborrows, under keys owned by the joined binding.
                        for name in self.mutable_reference_bindings.clone(){
                            let Some(&(slot,element,writable,_))=self.references.get(&name) else {continue};
                            let mut variants=conditional_reference_join_origins(
                                &name,slot,element,writable,
                                &[(yes_ends,yes_references.clone()),(no_ends,no_references.clone())],
                            )?;
                            if let Some(&(pointer,ty,m,origin))=self.references.get(&name){
                                if pointer!=slot || ty!=element || m!=writable {return Err("conditional reference slot mismatch".into());}
                                // The pre-join origin is relevant only for arms
                                // that do not reach the join, or when no branch
                                // changes the binding. The arm snapshots provide
                                // every reachable origin otherwise.
                                if variants.is_empty(){variants.push((origin,None,None));}
                            }
                            // The representative is itself a real alternative,
                            // not an origin paired with metadata from other paths.
                            self.reborrows.remove(&name);
                            self.heap_field_loans.remove(&name);
                            if let Some((origin,parent,offset))=variants.first(){
                                self.references.insert(name.clone(),(slot,element,writable,*origin));
                                if let Some(parent)=parent {self.reborrows.insert(name.clone(),parent.clone());}
                                if let Some(offset)=offset {self.heap_field_loans.insert(name.clone(),*offset);}
                            }
                            retain_join_alternatives(&self.join_loan_identities,&name,&format!("join{otherwise}_"),slot,element,writable,variants,
                                &mut self.references,&mut self.reborrows,&mut self.heap_field_loans)?;
                        }
                    }
                    let status=self.box_flow_join(&entering_boxes,&[
                        (yes_ends,&yes_boxes,&yes_uncertain),(no_ends,&no_boxes,&no_uncertain),
                    ])?;
                    self.apply_box_ownership(&status)?;
                    self.variables=scope;self.aggregates=aggregates;
                    self.operations.push(Op::Label{label:end});terminated=yes_ends&&no_ends;
                }
                Stmt::While(cond,body)=>{
                    let baseline=self.clone();
                    // Pre-reserved scalar slots are below next_id, but declarations
                    // in this body still cannot outlive the current iteration.
                    let mut iteration_slots=HashSet::new();
                    visit_local_declarations(body,&mut |stmt| {
                        if let Some(slot)=self.local_slots.get(&(stmt as *const Stmt as usize)) {
                            iteration_slots.insert(*slot);
                        }
                        if let Some(slots)=self.aggregate_local_slots.get(&(stmt as *const Stmt as usize)) {iteration_slots.extend(slots.iter().copied());}
                    });
                    let mut header=(self.references.clone(),self.reborrows.clone(),self.heap_field_loans.clone());
                    // Loop entry is a real predecessor: zero iterations are
                    // possible. Keep the finite ownership alternatives distinct
                    // from pointer/heap-slot equivalence.
                    let mut owner_header=self.box_flow_join(&baseline.boxes,&[
                        (false,&baseline.boxes,&baseline.conditional_box_owners),
                    ])?;
                    let mut converged=false;
                    let _loop_universe_guard=self.join_loan_identities.begin_loop_universe();
                    // Optional, bounded diagnostics of the semantic state.
                    // Instrumentation never affects the join or convergence test.
                    let trace_provenance=self.diagnostics_enabled;
                    // Replay lowering from the same allocation state. Only the
                    // final stable pass contributes runtime instructions.
                    let mut replay_passes=0usize;
                    let mut previous_join_identity_count=None;
                    let mut converged_join_identity_count=None;
                    for replay_pass in 0..128 {
                    // The first pass discovers the canonical universe. Once
                    // frozen, replay is explicitly bounded by |U| + 1; the
                    // surrounding 128-pass limit remains a defensive guard
                    // against implementation defects or non-monotone state.
                    if let Some(bound)=self.join_loan_identities.loop_convergence_bound() {
                        if replay_pass >= bound {
                            return Err(format!("loop provenance replay exceeded finite convergence bound {bound}"));
                        }
                    }
                    replay_passes=replay_pass+1;
                    let mut newly_joined_facts=0usize;
                    #[cfg(test)]
                    LOOP_REPLAY_PASSES.with(|passes|passes.set(passes.get()+1));
                    *self=baseline.clone();
                    (self.references,self.reborrows,self.heap_field_loans)=header.clone();
                    self.apply_box_ownership(&owner_header)?;
                    let mut changed=false;
                    let mut next_header=header.clone();
                    let start=self.next_label;let end=start+1;self.next_label+=2;self.operations.push(Op::Label{label:start});let (value,ty)=self.conditional_value(cond,None)?;if ty!=Type::Bool{return Err("while condition must be bool".into());}self.operations.push(Op::BranchFalse{value,label:end});let scope=self.variables.clone();let aggregates=self.aggregates.clone();
                    // The false-condition exit observes ownership after the
                    // predicate has been evaluated, not just the pre-test state.
                    let condition_boxes=self.boxes.clone();
                    let condition_uncertain=self.conditional_box_owners.clone();
                    // Every body iteration can be followed by another condition
                    // evaluation and body iteration. Preserve only references
                    // actually read on that cycle, plus those needed after exit.
                    let mut backedge=continuation.clone();
                    loan_expr(cond,&mut backedge);
                    let loop_edges=loan_loop_edges(body);
                    backedge.extend(loop_edges.header_reads());
                    // Bindings declared inside the loop are fresh on each
                    // iteration. Only references visible at the loop header
                    // can carry a loan across the backedge; intra-iteration
                    // uses are tracked by the body's last-use map.
                    backedge=loop_carried_origin_closure(backedge,&self.reborrows);
                    backedge.retain(|name| self.references.contains_key(name)
                        || self.aggregate_refs.contains_key(name));
                    self.loops.push((start,end,self.boxes.keys().cloned().collect()));
                    self.loop_reference_exits.push(Vec::new());
                    self.loop_box_exits.push(Vec::new());
                    let incoming_refs=self.references.clone();
                    let incoming_parents=self.reborrows.clone();
                    let incoming_offsets=self.heap_field_loans.clone();
                    let (returns,body_boxes)=self.statements(body,true,false,&backedge)?;
                    let body_uncertain=self.conditional_box_owners.clone();
                    let body_state=self.branch_reference_state.take();
                    self.loops.pop();
                    let edge_states=self.loop_reference_exits.pop().expect("loop edge snapshot stack");
                    let owner_edges=self.loop_box_exits.pop().expect("loop ownership edge snapshot stack");
                    // Normal and continue edges feed the header. The entry
                    // alternative is never removed; replay only adds facts.
                    let mut backedges=vec![(returns,&body_boxes,&body_uncertain)];
                    backedges.extend(owner_edges.iter().filter(|(is_break,_,_)|!*is_break)
                        .map(|(_,owners,uncertain)|(false,owners,uncertain)));
                    let backedge_states=self.box_flow_join(&baseline.boxes,&backedges)?;
                    for (name,edge) in backedge_states {
                        let current=owner_header.get(&name).cloned().unwrap_or_default();
                        let merged=current.join(&edge);
                        if merged!=current {owner_header.insert(name,merged);changed=true;}
                    }
                    // Only false-condition and break edges reach the exit.
                    // On the final replay the condition snapshot includes all
                    // converged header alternatives, including zero iterations.
                    let mut exits=vec![(false,&condition_boxes,&condition_uncertain)];
                    exits.extend(owner_edges.iter().filter(|(is_break,_,_)|*is_break)
                        .map(|(_,owners,uncertain)|(false,owners,uncertain)));
                    let exit_ownership=self.box_flow_join(&baseline.boxes,&exits)?;
                    self.apply_box_ownership(&exit_ownership)?;
                    // The loop can execute zero or many times. Preserve the
                    // header's incoming provenance along with every origin
                    // reachable on an iteration's backedge. Keep runtime
                    // pointer values in their stable binding slots.
                    {
                        let incoming=(incoming_refs,incoming_parents,incoming_offsets);
                        let mut names:Vec<_>=self.mutable_reference_bindings.iter().cloned().collect();
                        names.sort();
                        for name in names {
                            let Some(&(slot,ty,writable,_))=incoming.0.get(&name) else {continue};
                            // Fallthrough and continue edges feed the header;
                            // only break edges feed the exit directly. A later
                            // false condition lets header origins reach exit.
                            let joined=loop_reference_origin_edges(
                                &name,slot,ty,writable,&incoming,
                                if returns {None}else{body_state.as_ref()},
                                &edge_states,
                            )?;
                            // Storage allocated during this iteration cannot survive
                            // either a backedge or a loop exit. Reserved external/static
                            // origins are not frame allocation identities.
                            if joined.exit.iter().any(|(origin,_,_)| iteration_slots.contains(origin) || (*origin >= baseline.next_id && *origin < STATIC_ORIGIN)) {
                                return Err("loop-carried reference escapes iteration-local storage".into());
                            }
                            let previous=loop_predecessor_origins(&name,slot,ty,writable,&header.0,&header.1,&header.2)?;
                            let mut before=ProvenanceFacts::default();before.extend(previous);
                            let mut after=ProvenanceFacts::default();after.extend(joined.header.iter().cloned());
                            if after.grows_from(&before)? {
                                newly_joined_facts+=before.join_assign(&after);
                                changed=true;
                                retain_loop_join_alternatives(&self.join_loan_identities,&name,start,slot,ty,writable,joined.header,
                                    &mut next_header.0,&mut next_header.1,&mut next_header.2)?;
                            }
                            let origins=joined.exit;
                            self.reborrows.remove(&name);
                            self.heap_field_loans.remove(&name);
                            if let Some((origin,parent,offset))=origins.first(){
                                self.references.insert(name.clone(),(slot,ty,writable,*origin));
                                if let Some(parent)=parent {self.reborrows.insert(name.clone(),parent.clone());}
                                if let Some(offset)=offset {self.heap_field_loans.insert(name.clone(),*offset);}
                            }
                            retain_loop_join_alternatives(
                                &self.join_loan_identities,&name,start,slot,ty,writable,origins,
                                &mut self.references,&mut self.reborrows,&mut self.heap_field_loans,
                            )?;
                        }
                    }
                    self.variables=scope;self.aggregates=aggregates;
                    if !returns{self.operations.push(Op::Jump{label:start});}self.operations.push(Op::Label{label:end});
                    let join_identity_count_after=self.join_loan_identities.0.borrow().len();
                    if trace_provenance {
                        let mut totals=self.diagnostic_totals.borrow_mut();
                        totals.max_newly_joined_facts =
                            totals.max_newly_joined_facts.max(newly_joined_facts);
                        if let Some(previous)=previous_join_identity_count {
                            if join_identity_count_after<previous {
                                totals.join_identity_monotonicity_violations+=1;
                                eprintln!("blitz provenance replay identity universe decreased: loop={start} pass={} previous={} current={}",
                                    replay_pass+1,previous,join_identity_count_after);
                            } else {
                                let growth=join_identity_count_after.saturating_sub(previous);
                                totals.max_join_identity_growth=totals.max_join_identity_growth.max(growth);
                                if growth==0 {
                                    totals.zero_growth_replay_passes+=1;
                                } else {
                                    totals.growth_replay_passes+=1;
                                }
                            }
                        }
                        previous_join_identity_count=Some(join_identity_count_after);
                    }
                    if trace_provenance {
                        // Keep the maximum semantic identity count accurate
                        // across the full bounded replay.  The detailed per-
                        // pass sets remain capped below to keep diagnostics
                        // readable, but the aggregate maximum must not depend
                        // on whether convergence happened before pass 17.
                        let mut totals=self.diagnostic_totals.borrow_mut();
                        totals.max_join_identities=totals.max_join_identities.max(join_identity_count_after);
                    }
                    if trace_provenance {
                        let mut live_facts=HashSet::new();
                        for (key,(pointer,_,mutable,origin)) in &self.references {
                            live_facts.insert((*origin,self.reborrows.get(key).cloned(),self.heap_field_loans.get(key).copied(),*mutable,*pointer));
                        }
                        let mut totals=self.diagnostic_totals.borrow_mut();
                        totals.max_live_facts=totals.max_live_facts.max(live_facts.len());
                    }
                    if trace_provenance && replay_pass<16 {
                        let mut storage=HashSet::new();
                        let mut pointers=HashSet::new();
                        let mut facts=BTreeSet::new();
                        for (key,(pointer,_,mutable,origin)) in &self.references {
                            storage.insert(*origin);
                            pointers.insert(*pointer);
                            facts.insert((*origin,self.reborrows.get(key).cloned(),self.heap_field_loans.get(key).copied(),*mutable));
                        }
                        let mut totals=self.diagnostic_totals.borrow_mut();
                        totals.max_live_bindings=totals.max_live_bindings.max(self.references.len());
                        totals.storage.extend(storage.iter().copied());
                        totals.reference.extend(pointers.iter().copied());
                        totals.parent.extend(self.reborrows.iter().map(|(child,(parent,mutable))|
                            (child.clone(),parent.clone(),*mutable)));
                        totals.facts.extend(facts.iter().cloned());
                        eprintln!("blitz provenance loop={start} pass={} storage={} reference={} parent={} join={} facts={} new_facts={newly_joined_facts} cumulative_storage={} cumulative_reference={} cumulative_parent={} cumulative_join={} cumulative_facts={} cumulative_ssa={} allocation_events={} max_join_identities={}",
                            replay_pass+1,storage.len(),pointers.len(),self.reborrows.len(),
                            join_identity_count_after,facts.len(),
                            totals.storage.len(),totals.reference.len(),totals.parent.len(),
                            join_identity_count_after,totals.facts.len(),
                            totals.allocated_ssa.len(),totals.allocation_events,totals.max_join_identities);
                    } else if trace_provenance {
                        let mut totals=self.diagnostic_totals.borrow_mut();
                        totals.max_live_bindings=totals.max_live_bindings.max(self.references.len());
                    }
                    if !changed {
                        converged=true;
                        converged_join_identity_count=Some(join_identity_count_after);
                        break;
                    }
                    if self.join_loan_identities.loop_universe_violation() {
                        return Err("loop provenance fact escaped the pre-replay universe".into());
                    }
                    if replay_pass==0 {
                        self.join_loan_identities.freeze_loop_universe_for(
                            self.mutable_reference_bindings.len(),
                            owner_header.len(),
                        );
                    }
                    header=next_header;
                    }
                    drop(_loop_universe_guard);
                    if trace_provenance {
                        if let Some(converged_count)=converged_join_identity_count {
                            let current=self.join_loan_identities.0.borrow().len();
                            if current>converged_count {
                                let mut totals=self.diagnostic_totals.borrow_mut();
                                totals.join_identity_convergence_growth+=1;
                                    eprintln!("blitz provenance replay identity universe grew after convergence: converged={} current={}",
                                    converged_count,current);
                            }
                        }
                    }
                    if trace_provenance {
                        let mut totals=self.diagnostic_totals.borrow_mut();
                        totals.max_replay_passes=totals.max_replay_passes.max(replay_passes);
                        if !converged {totals.replay_limit_hits+=1;}
                        eprintln!("blitz provenance replay passes={} converged={converged} max_join_identities={} max_join_identity_growth={} max_newly_joined_facts={} max_live_bindings={} max_live_facts={} zero_growth_passes={} growth_passes={} limit_hits={} monotonicity_violations={} convergence_growth={}",
                            replay_passes,totals.max_join_identities,
                            totals.max_join_identity_growth,
                            totals.max_newly_joined_facts,
                            totals.max_live_bindings,
                            totals.max_live_facts,
                            totals.zero_growth_replay_passes,
                            totals.growth_replay_passes,
                            totals.replay_limit_hits,
                            totals.join_identity_monotonicity_violations,
                            totals.join_identity_convergence_growth);
                    }
                    if !converged{return Err("loop reference metadata did not converge after 128 replay passes".into());}
                }
                Stmt::Break|Stmt::Continue=>{let (start,end,keep)=self.loops.last().cloned().ok_or("break or continue outside loop")?;
                    let is_break=matches!(stmt,Stmt::Break);
                    self.loop_box_exits.last_mut().expect("active loop ownership edges")
                        .push((is_break,self.boxes.clone(),self.conditional_box_owners.clone()));
                    let state=(self.references.clone(),self.reborrows.clone(),self.heap_field_loans.clone());
                    self.loop_reference_exits.last_mut().expect("active loop reference edges")
                        .push((matches!(stmt,Stmt::Break),state));
                    self.free_boxes_except(&keep);self.operations.push(Op::Jump{label:if matches!(stmt,Stmt::Break){end}else{start}});terminated=true;}
                Stmt::Return(expr)=>{self.emit_return(expr.as_ref())?;terminated=true;}
                Stmt::Print{stderr,newline,format,args}=>{
                    let fd=if *stderr {2u8} else {1u8};
                    let mut segments:Vec<Vec<u8>>=vec![Vec::new()];
                    let bytes=format.as_bytes();
                    let mut k=0;
                    while k<bytes.len() {
                        if bytes[k]==b'{' {
                            if bytes.get(k+1)==Some(&b'{') { segments.last_mut().unwrap().push(b'{'); k+=2; }
                            else if bytes.get(k+1)==Some(&b'}') { segments.push(Vec::new()); k+=2; }
                            else { return Err("unsupported format specifier in print macro (use '{}' or '{{')".into()); }
                        } else if bytes[k]==b'}' {
                            if bytes.get(k+1)==Some(&b'}') { segments.last_mut().unwrap().push(b'}'); k+=2; }
                            else { return Err("unmatched '}' in print macro format string".into()); }
                        } else {
                            segments.last_mut().unwrap().push(bytes[k]);
                            k+=1;
                        }
                    }
                    let expected_args=segments.len()-1;
                    if expected_args!=args.len() {
                        return Err(format!("print macro format expects {expected_args} argument(s), got {}",args.len()));
                    }
                    if *newline { segments.last_mut().unwrap().push(b'\n'); }
                    for (idx,seg) in segments.into_iter().enumerate() {
                        if !seg.is_empty() {
                            self.operations.push(Op::WriteBytes{fd,bytes:seg});
                        }
                        if let Some(arg)=args.get(idx) {
                            if let Expr::StringLit(s)=arg {
                                if !s.is_empty() { self.operations.push(Op::WriteBytes{fd,bytes:s.as_bytes().to_vec()}); }
                            } else if let Expr::Call(name,sargs)=arg {
                                if name=="$str_slice" && sargs.len()==2 {
                                    let (ptr,pty)=self.expression(&sargs[0])?;
                                    let (len,lty)=self.expression(&sargs[1])?;
                                    if pty!=Type::Usize || lty!=Type::Usize { return Err("internal $str_slice expects usize ptr and len".into()); }
                                    self.operations.push(Op::WriteSlice{fd,ptr,len});
                                } else {
                                    let (val,ty)=self.expression(arg)?;
                                    match ty {
                                        Type::Bool=>{
                                            let fl=self.next_label; let el=fl+1; self.next_label+=2;
                                            self.operations.push(Op::BranchFalse{value:val,label:fl});
                                            self.operations.push(Op::WriteBytes{fd,bytes:b"true".to_vec()});
                                            self.operations.push(Op::Jump{label:el});
                                            self.operations.push(Op::Label{label:fl});
                                            self.operations.push(Op::WriteBytes{fd,bytes:b"false".to_vec()});
                                            self.operations.push(Op::Label{label:el});
                                        }
                                        Type::I8|Type::I16|Type::I32|Type::I64|Type::Isize=>{
                                            let wide_val=if matches!(ty,Type::I64|Type::Isize){val}else{let id=self.assign();self.operations.push(Op::Cast{id,value:val,from:ty,to:Type::I64,raw:false});id};
                                            self.operations.push(Op::WriteInt{fd,value:wide_val,signed:true});
                                        }
                                        Type::U8|Type::U16|Type::U32|Type::U64|Type::Usize=>{
                                            let wide_val=if matches!(ty,Type::U64|Type::Usize){val}else{let id=self.assign();self.operations.push(Op::Cast{id,value:val,from:ty,to:Type::U64,raw:false});id};
                                            self.operations.push(Op::WriteInt{fd,value:wide_val,signed:false});
                                        }
                                        _=>return Err("print macro currently supports integer, bool, and string arguments".into()),
                                    }
                                }
                            } else {
                                let (val,ty)=self.expression(arg)?;
                                match ty {
                                    Type::Bool=>{
                                        let fl=self.next_label; let el=fl+1; self.next_label+=2;
                                        self.operations.push(Op::BranchFalse{value:val,label:fl});
                                        self.operations.push(Op::WriteBytes{fd,bytes:b"true".to_vec()});
                                        self.operations.push(Op::Jump{label:el});
                                        self.operations.push(Op::Label{label:fl});
                                        self.operations.push(Op::WriteBytes{fd,bytes:b"false".to_vec()});
                                        self.operations.push(Op::Label{label:el});
                                    }
                                    Type::I8|Type::I16|Type::I32|Type::I64|Type::Isize=>{
                                        let wide_val=if matches!(ty,Type::I64|Type::Isize){val}else{let id=self.assign();self.operations.push(Op::Cast{id,value:val,from:ty,to:Type::I64,raw:false});id};
                                        self.operations.push(Op::WriteInt{fd,value:wide_val,signed:true});
                                    }
                                    Type::U8|Type::U16|Type::U32|Type::U64|Type::Usize=>{
                                        let wide_val=if matches!(ty,Type::U64|Type::Usize){val}else{let id=self.assign();self.operations.push(Op::Cast{id,value:val,from:ty,to:Type::U64,raw:false});id};
                                        self.operations.push(Op::WriteInt{fd,value:wide_val,signed:false});
                                    }
                                    _=>return Err("print macro currently supports integer, bool, and string literal arguments".into()),
                                }
                            }
                        }
                    }
                }
                Stmt::Match(..)|Stmt::ForIn(..)|Stmt::LabeledWhile(..)|Stmt::BreakLabel(_)|Stmt::ContinueLabel(_)=>return Err("unresolved high-level statement after desugaring".into()),
                Stmt::Expr(Expr::Call(n,args)) if n=="drop" && !self.signatures.contains_key(n) && args.len()==1=>{
                    let pointer=if let Expr::Name(owner)=&args[0] {
                        if self.boxes.contains_key(owner){
                            // Explicit destruction clears the runtime flag. A
                            // following edge preserves its moved alternative;
                            // later source access requires definite ownership.
                            self.consume_box_for_drop(owner)?
                        }
                        else if self.aggregate_box_expr(&args[0]){self.aggregate_box_value(&args[0],None,None)?.0}
                        else{self.owned_value(&args[0],None)?.0}
                    }else if self.aggregate_box_expr(&args[0]){self.aggregate_box_value(&args[0],None,None)?.0}
                    else{self.owned_value(&args[0],None)?.0};
                    self.operations.push(Op::HeapFree{pointer,size:None});
                },
                Stmt::Expr(expr @ Expr::Call(n,_)) if n=="$box_new"||self.box_returns.contains_key(n)=>{let pointer=if self.aggregate_box_expr(expr){self.aggregate_box_value(expr,None,None)?.0}else{self.owned_value(expr,None)?.0};self.operations.push(Op::HeapFree{pointer,size:None});},
                Stmt::Expr(expr)=>{if self.is_record(expr){self.record_snapshot(expr)?;}else if self.is_array(expr){self.array_snapshot(expr)?;}else{self.expression(expr)?;}}
            }
        }
        if !nested{self.expire_reference_loans(self.tail_loan_uses.clone());}
        let exit_boxes=self.boxes.iter().filter(|(n,_)|saved_boxes.as_ref().is_none_or(|b|b.contains_key(*n))).map(|(n,v)|(n.clone(),*v)).collect();
        if let Some(boxes)=saved_boxes{
            if !terminated{self.free_boxes_except(&boxes.keys().cloned().collect());}
            // Iteration-local and branch-local uncertainty cannot escape its
            // lexical owner scope. Retain uncertainty of outer owners only.
            self.conditional_box_owners.retain(|name|boxes.contains_key(name));
            self.boxes=boxes;
        }if let Some(slots)=saved_box_slots{self.box_slots=slots;}if let Some(layouts)=saved_box_layouts{self.box_layouts=layouts;}
        if nested && (branch || !self.loops.is_empty()) {
            self.branch_reference_state=Some((self.references.clone(),self.reborrows.clone(),self.heap_field_loans.clone()));
        }
        if let Some(mutables)=saved_mutable_refs{self.mutable_reference_bindings=mutables;}
        if let Some((refs,aggregates,reborrows,heap_field_loans,static_bindings))=saved_refs{self.references=refs;self.aggregate_refs=aggregates;self.reborrows=reborrows;self.heap_field_loans=heap_field_loans;self.static_aggregate_bindings=static_bindings;}
        self.protected_boxes=saved_protected;
        Ok((terminated,exit_boxes))
    }
    fn emit_return(&mut self, expr: Option<&Expr>) -> Result<(),String> {
        // A reference-returning conditional must validate each possible origin.
        // Emit one checked return per arm rather than selecting an unchecked
        // pointer and allowing the selected arm to erase its provenance.
        if (self.reference_returns.contains_key(self.name) && !self.static_returns.contains_key(self.name))
            || (self.aggregate_returns.contains_key(self.name) && !self.static_aggregate_returns.contains_key(self.name)) {
            if let Some(Expr::If(condition, yes, no)) = expr {
                let (predicate, ty) = self.expression(condition)?;
                if ty != Type::Bool { return Err("reference return condition must be bool".into()); }
                let otherwise = self.next_label;
                self.next_label += 1;
                self.operations.push(Op::BranchFalse { value: predicate, label: otherwise });
                self.emit_return(Some(yes))?;
                self.operations.push(Op::Label { label: otherwise });
                self.emit_return(Some(no))?;
                return Ok(());
            }
        }
        self.emit_return_value(expr)?;
        let ret=self.operations.pop().ok_or("missing return")?;
        self.free_boxes_except(&HashSet::new());self.operations.push(ret);Ok(())
    }
    fn emit_return_value(&mut self, expr: Option<&Expr>) -> Result<(),String> {
        if let Some(&t)=self.static_returns.get(self.name){
            let pointer=self.static_scalar_return_pointer(expr.ok_or("missing static reference return")?,t)?;
            self.operations.push(Op::Return{value:Some(pointer)});
            return Ok(());
        }
        if let Some(inner)=self.static_aggregate_returns.get(self.name){
            let pointer=self.return_pointer.ok_or("missing static aggregate return buffer")?;
            if let Some(Expr::Call(callee,args))=expr {
                if self.static_aggregate_returns.get(callee)!=Some(inner){return Err("static aggregate forwarding type mismatch".into());}
                let mut inputs=self.call_inputs(callee,args)?;inputs.push(pointer);
                self.operations.push(Op::Call{id:None,name:callee.clone(),args:inputs});
                self.operations.push(Op::Return{value:None});return Ok(());
            }
            let inner=inner.clone();
            let alias=self.static_aggregate_value(expr.ok_or("missing static aggregate return")?,&inner)?;
            for (offset,(value,_)) in aggregate_slots(&alias).into_iter().enumerate(){self.operations.push(Op::ReturnStore{pointer,offset,value});}
            self.operations.push(Op::Return{value:None});return Ok(());
        }
        if let Some(&t)=self.box_returns.get(self.name){let e=expr.ok_or("expected owned return")?;let p=if let Some(inner)=self.box_return_layouts.get(self.name){self.aggregate_box_value(e,Some(inner),None)?.0}else{self.owned_value(e,Some(t))?.0};self.operations.push(Op::Return{value:Some(p)});return Ok(());}
        if let Some((inner,m,_))=self.aggregate_returns.get(self.name){
            if let Some(Expr::Call(callee,args))=expr{
                let (other,mutable,index)=self.aggregate_returns.get(callee).ok_or("expected aggregate reference forwarding call")?;
                if other!=inner||mutable!=m{return Err("aggregate forwarding type mismatch".into());}
                for i in self.region_origins.get(callee).cloned().unwrap_or_else(||vec![*index]){
                    let Some(Expr::Name(n))=args.get(i) else{return Err("aggregate forwarding requires named input origins".into());};
                    if !self.aggregate_origin.contains(n){return Err("aggregate forwarding must originate from eligible input".into());}
                }
                let mut inputs=self.call_inputs(callee,args)?;inputs.push(self.return_pointer.ok_or("missing aggregate return storage")?);
                self.operations.push(Op::Call{id:None,name:callee.clone(),args:inputs});self.operations.push(Op::Return{value:None});return Ok(());
            }
            let Some(Expr::Name(n))=expr else{return Err("aggregate reference return must name input".into());};
            if !self.aggregate_origin.contains(n){return Err("aggregate reference return must originate from input".into());}
            self.check_reference_access(n,*m)?;let a=self.aggregate_refs.get(n).ok_or("missing aggregate input")?;
            if !aggregate_matches(a,inner,*m)?{return Err("aggregate reference return mismatch".into());}
            for (offset,(value,_)) in aggregate_slots(a).into_iter().enumerate(){self.operations.push(Op::ReturnStore{pointer:self.return_pointer.unwrap(),offset,value});}
            self.operations.push(Op::Return{value:None});return Ok(());
        }
        if let Some(&(t,m,_))=self.reference_returns.get(self.name){
            if let Some(Expr::Borrow(target,mutable))=expr {
                if !self.raw_returns.contains(self.name) && *mutable==m {
                    if let Some(parent)=target.strip_prefix("$box_deref$") {
                        if self.proven_return_scalar(parent,t,m) {
                            self.check_reference_access(parent,m)?;
                            self.operations.push(Op::Return{value:Some(self.references[parent].0)});
                            return Ok(());
                        }
                        return Err("dereference return must originate from matching input lifetime".into());
                    }
                    if !m && self.static_type(target)==Some(t) {
                        let pointer=self.static_address(target);
                        self.operations.push(Op::Return{value:Some(pointer)});
                        return Ok(());
                    }
                }
                let origin=target.split(['.','[']).next().unwrap_or("");
                if *mutable!=m||!self.projection_return_origin.contains(origin){return Err("projected return must originate from selected input lifetime".into());}
                let (parent,pointer,actual,_)=self.projected_reborrow(target,m)?.ok_or("expected scalar projection of input reference")?;
                if parent!=origin||actual!=t{return Err("projected return type or provenance mismatch".into());}
                self.operations.push(Op::Return{value:Some(pointer)});return Ok(());
            }
            if let Some(Expr::Call(callee,args))=expr{
                let &(other,mutable,index)=self.reference_returns.get(callee).ok_or("expected reference forwarding call")?;
                if self.static_returns.contains_key(callee)||self.raw_returns.contains(self.name)||self.raw_returns.contains(callee)||other!=t||mutable!=m{return Err("reference forwarding type mismatch".into());}
                for i in self.region_origins.get(callee).cloned().unwrap_or_else(||vec![index]){
                    let Some(Expr::Name(n))=args.get(i) else{return Err("reference forwarding requires named input origins".into());};
                    if self.aggregate_params[callee][i].is_some(){
                        if !self.projection_return_origin.contains(n){return Err("reference forwarding must originate from eligible aggregate input".into());}
                        continue;
                    }
                    if !self.proven_return_scalar(n,t,m){return Err("reference forwarding must originate from eligible input".into());}
                }
                let inputs=self.call_inputs(callee,args)?;let pointer=self.assign();self.operations.push(Op::Call{id:Some(pointer),name:callee.clone(),args:inputs});self.operations.push(Op::Return{value:Some(pointer)});return Ok(());
            }
            let Some(Expr::Name(n))=expr else{return Err("reference return must name the input reference".into());};
            self.check_reference_access(n,m)?;let (pointer,actual,mutable,base)=self.references.get(&if self.raw_returns.contains(self.name){format!("$raw${n}")}else{n.clone()}).copied().ok_or("expected reference return")?;
            if self.raw_returns.contains(self.name) {
                if base!=usize::MAX||!self.scalar_return_origin.contains(&pointer)||actual!=t||mutable!=m{return Err("raw return must originate from matching input pointer".into());}
            } else if !self.proven_return_scalar(n,t,m){return Err("reference return must originate from matching input lifetime".into());}
            self.operations.push(Op::Return{value:Some(pointer)});return Ok(());
        }
        if let Some(r)=self.record_returns.get(self.name){let (actual,values)=self.record_snapshot(expr.ok_or("expected struct return")?)?;if &actual!=r{return Err("struct return type mismatch".into());}let mut keys:Vec<_>=values.keys().collect();keys.sort();for (offset,k) in keys.into_iter().enumerate(){self.operations.push(Op::ReturnStore{pointer:self.return_pointer.unwrap(),offset,value:values[k].0});}self.operations.push(Op::Return{value:None});return Ok(());}
        if let Some(pointer)=self.return_pointer {let e=expr.ok_or("expected array return")?;let (values,shape)=if self.is_array(e){self.array_snapshot(e)?}else{let shape=array_shape(e)?;if shape!=self.return_shapes[self.name]{return Err("array return shape mismatch".into());}(self.array_values(e,Some(self.result))?,shape)};if shape!=self.return_shapes[self.name]||values.iter().any(|v|v.1!=self.result){return Err("array return shape or type mismatch".into());}for (offset,(value,_)) in values.into_iter().enumerate(){self.operations.push(Op::ReturnStore{pointer,offset,value});}self.operations.push(Op::Return{value:None});return Ok(());}

        match expr {
            Some(expr) => {
                let (value,actual)=self.contextual(expr,Some(self.result))?;
                if actual!=self.result {return Err(format!("function '{}': return type mismatch: expected {:?}, got {:?}",self.name,self.result,actual));}
                self.operations.push(Op::Return{value:if actual==Type::Unit{None}else{Some(value)}});
            }
            None => {
                if self.result!=Type::Unit {return Err(format!("function '{}': expected a return value",self.name));}
                self.operations.push(Op::Return{value:None});
            }
        }
        Ok(())
    }
}

pub fn lower(functions: &[Function]) -> Result<Module,String> { lower_records(functions,&[],&HashMap::new(),&HashMap::new(),&HashMap::new(),&HashMap::new()) }
fn arithmetic_op(id:usize,operator:char,lhs:usize,rhs:usize,ty:Type)->Result<Op,String>{
    if matches!(ty,Type::F32|Type::F64){if operator=='%'{return Ok(Op::Call{id:Some(id),name:if ty==Type::F32{"$blitz_frem32"}else{"$blitz_frem64"}.into(),args:vec![lhs,rhs]});}if !matches!(operator,'+'|'-'|'*'|'/'){return Err("invalid floating-point operator".into());}}
    Ok(Op::Binary{id,operator,lhs,rhs})
}
const STATIC_ORIGIN: usize = usize::MAX - 1;

fn lower_records(functions:&[Function],externs:&[frontend::ExternFn],records:&HashMap<String,HashMap<String,Type>>,record_declarations:&HashMap<String,HashMap<String,String>>,statics:&HashMap<String,crate::module_constants::StaticData>,record_bytes:&HashMap<String,RecordByteLayout>)->Result<Module,String>{
    let mut static_aggregate_returns=HashMap::new();
    let mut static_returns=HashMap::new();let mut static_params=HashSet::new();for f in functions{for (i,l) in f.param_lifetimes.iter().enumerate(){if l.as_deref()==Some("static"){if let Some((_,m))=aggregate_reference(&f.params[i].1,records)?{
                    if m{return Err("only shared static aggregate parameters supported".into());}
                }else{let (t,m)=reference_type(&f.params[i].1)?.ok_or("expected static reference parameter")?;if m||t==Type::Unit{return Err("only shared static reference parameters supported".into());}}
                static_params.insert((f.name.clone(),i));}}if f.result_lifetime.as_deref()==Some("static"){let annotation=f.result.as_deref().unwrap_or("");
        if let Some((inner,m))=aggregate_reference(annotation,records)?{
            if m||f.name=="main"{return Err("only shared static aggregate returns supported".into());}
            static_aggregate_returns.insert(f.name.clone(),inner);
        }else{
            let (t,m)=reference_type(annotation)?.ok_or("expected static reference")?;
            if m||f.name=="main"{return Err("only shared scalar static returns supported".into());}
            static_returns.insert(f.name.clone(),t);
        }}}
    let mut box_params=HashMap::new();let mut box_returns=HashMap::new();let mut box_param_layouts=HashMap::new();let mut box_return_layouts=HashMap::new();
    let mut region_origins=HashMap::new();let mut aggregate_returns=HashMap::new();let mut aggregate_params=HashMap::new();let mut raw_returns=HashSet::new();let mut raw_params=HashSet::new();let mut reference_returns=HashMap::new();let mut reference_params=HashMap::new();let mut record_params=HashMap::new();let mut record_returns=HashMap::new();let mut signatures=HashMap::new();let mut parameter_shapes=HashMap::new();let mut return_shapes=HashMap::new();
    for f in functions {
        let bp=f.params.iter().enumerate().map(|(i,(_,t))|{if box_layout(t,records,record_bytes)?.is_some(){box_param_layouts.insert((f.name.clone(),i),boxed_inner(t).unwrap().to_string());Ok(Some(Type::Unit))}else{box_type(t)}}).collect::<Result<Vec<_>,String>>()?;if f.name=="main"&&bp.iter().any(Option::is_some){return Err("main cannot accept Box".into());}box_params.insert(f.name.clone(),bp);if let Some(t)=&f.result{if let Some(t)=if box_layout(t,records,record_bytes)?.is_some(){box_return_layouts.insert(f.name.clone(),boxed_inner(t).unwrap().to_string());Some(Type::Unit)}else{box_type(t)?}{if f.name=="main"{return Err("main cannot return Box".into());}box_returns.insert(f.name.clone(),t);}}
        let mut names=HashSet::new();
        for (name,_) in &f.params {if !names.insert(name){return Err(format!("function '{}': duplicate parameter '{name}'",f.name));}}
        for (i,(_,t)) in f.params.iter().enumerate(){if raw_pointer_type(t)?.is_some(){raw_params.insert((f.name.clone(),i));}}
        let ap=f.params.iter().map(|(_,t)|aggregate_reference(t,records)).collect::<Result<Vec<_>,_>>()?;
        if f.name=="main"&&ap.iter().any(Option::is_some){return Err("main cannot accept references".into());}
        reference_params.insert(f.name.clone(),f.params.iter().zip(&ap).map(|((_,t),a)|if a.is_some(){Ok(None)}else{pointer_parameter(t)}).collect::<Result<Vec<_>,_>>()?);
        aggregate_params.insert(f.name.clone(),ap);
        if f.name=="main" && reference_params[&f.name].iter().any(Option::is_some){return Err("main cannot accept references".into());}
        record_params.insert(f.name.clone(),f.params.iter().map(|(_,t)|if records.contains_key(t){Some(t.clone())}else{None}).collect::<Vec<_>>());if let Some(t)=&f.result{if records.contains_key(t){if f.name=="main"{return Err("invalid main return".into());}record_returns.insert(f.name.clone(),t.clone());}}let mut params=vec![];let mut shapes=vec![];for (i,(_,ty)) in f.params.iter().enumerate(){let (t,shape)=if let Some((inner,_))=&aggregate_params[&f.name][i]{(if inner.starts_with('['){array_annotation(inner)?.0}else{Type::Unit},vec![])}else if let Some(t)=box_params[&f.name][i]{(t,vec![])}else if records.contains_key(ty){(Type::Unit,vec![])}else if ty.starts_with('['){array_annotation(ty)?}else if let Some((t,_))=pointer_parameter(ty)?{(t,vec![])}else{(Type::parse(ty)?,vec![])};if shape.iter().try_fold(1usize,|a,b|a.checked_mul(*b)).unwrap_or(usize::MAX)>256{return Err("array parameter too large".into());}params.push(t);shapes.push(shape);}parameter_shapes.insert(f.name.clone(),shapes);
        if let Some(annotation)=&f.result {
            // Named output regions accept input lifetimes that outlive them.
            // Elision still requires exactly one safe reference input. Multiple
            // possible scalar origins are retained conservatively at the caller.
            if let Some(inner)=static_aggregate_returns.get(&f.name){aggregate_returns.insert(f.name.clone(),(inner.clone(),false,usize::MAX));region_origins.insert(f.name.clone(),vec![]);}
            else if static_returns.contains_key(&f.name){reference_returns.insert(f.name.clone(),(static_returns[&f.name],false,usize::MAX));region_origins.insert(f.name.clone(),vec![]);}
            else if annotation.starts_with('&') {
                let mut eligible=HashSet::new();if let Some(l)=&f.result_lifetime{eligible.insert(l.clone());loop{let before=eligible.len();for (a,b) in &f.lifetime_bounds{if eligible.contains(b){eligible.insert(a.clone());}}if eligible.len()==before{break;}}}
                let candidates:Vec<_>=f.params.iter().enumerate().filter(|(i,(_,t))|t.starts_with('&')&&(f.result_lifetime.is_none()||f.param_lifetimes[*i].as_ref().is_some_and(|l|eligible.contains(l)))).map(|(i,_)|i).collect();
                if f.name=="main"||candidates.is_empty()||(f.result_lifetime.is_none()&&candidates.len()!=1){return Err("reference return requires an identifiable input lifetime".into());}
                if candidates.len()>1 {
                    if let Some((inner,m))=aggregate_reference(annotation,records)?{
                        if candidates.iter().any(|i|aggregate_params[&f.name][*i].as_ref()!=Some(&(inner.clone(),m))){return Err("multi-origin return requires matching aggregate inputs".into());}
                    }else if let Some((t,m))=reference_type(annotation)?{
                        if candidates.iter().any(|i|reference_params[&f.name][*i]!=Some((t,m)) && !aggregate_params[&f.name][*i].as_ref().is_some_and(|(_,w)|*w==m)){return Err("multi-origin return requires matching scalar inputs".into());}
                    }else{return Err("unsupported multi-origin return".into());}
                    region_origins.insert(f.name.clone(),candidates.clone());
                }
                let index=candidates[0];
                if let Some((inner,m))=aggregate_reference(annotation,records)? {
                    if aggregate_params[&f.name][index].as_ref()!=Some(&(inner.clone(),m)){return Err("aggregate reference return type or mutability mismatch".into());}
                    aggregate_returns.insert(f.name.clone(),(inner,m,index));
                }else if let Some((t,m))=reference_type(annotation)? {
                    if let Some((_,writable))=&aggregate_params[&f.name][index]{
                        if *writable!=m{return Err("projected reference return mutability must match input".into());}
                    }else if reference_params[&f.name][index]!=Some((t,m)){return Err("reference return type or mutability mismatch".into());}
                    reference_returns.insert(f.name.clone(),(t,m,index));
                }
            }else if let Some((t,m))=raw_pointer_type(annotation)? {
                raw_returns.insert(f.name.clone());
                let candidates:Vec<_>=reference_params[&f.name].iter().enumerate().filter_map(|(i,r)|if raw_params.contains(&(f.name.clone(),i)){r.map(|v|(i,v))}else{None}).collect();
                if f.name=="main"||candidates.len()!=1||candidates[0].1!=(t,m){return Err("raw pointer return requires exactly one matching pointer parameter".into());}
                reference_returns.insert(f.name.clone(),(t,m,candidates[0].0));
            }
        }
        let (result,shape)=match &f.result {Some(_) if box_returns.contains_key(&f.name)=>(box_returns[&f.name],vec![]),Some(_) if aggregate_returns.contains_key(&f.name)=>(if aggregate_returns[&f.name].0.starts_with('['){array_annotation(&aggregate_returns[&f.name].0)?.0}else{Type::Unit},vec![]),Some(ty) if ty.starts_with('[')=>array_annotation(ty)?,Some(ty) if records.contains_key(ty)=>(Type::Unit,vec![]),Some(ty)=>(if let Some((t,_))=pointer_parameter(ty)?{t}else{Type::parse(ty)?},vec![]),None=>(Type::Unit,vec![])};if !shape.is_empty()&&(f.name=="main"||shape.contains(&0)||shape.iter().try_fold(1usize,|a,b|a.checked_mul(*b)).unwrap_or(usize::MAX)>256){return Err("invalid array return shape".into());}return_shapes.insert(f.name.clone(),shape);
        if signatures.insert(f.name.clone(),(params,result)).is_some(){return Err(format!("duplicate function '{}'",f.name));}
    }
    let mut extern_decls=Vec::with_capacity(externs.len());
    for ext in externs {
        let mut params=Vec::with_capacity(ext.params.len());
        let mut ext_ref_params=Vec::with_capacity(ext.params.len());
        for (i,(_,ty)) in ext.params.iter().enumerate() {
            if let Some((pt,m))=raw_pointer_type(ty)? {
                raw_params.insert((ext.name.clone(),i));
                ext_ref_params.push(Some((pt,m)));
                params.push(pt);
            } else {
                let t=Type::parse(ty)?;
                if t==Type::Unit { return Err(format!("unsupported extern \"C\" parameter type '{ty}' in '{}'",ext.name)); }
                ext_ref_params.push(None);
                params.push(t);
            }
        }
        let result=match &ext.result {
            None => Type::Unit,
            Some(ty) => {
                if raw_pointer_type(ty)?.is_some() { Type::Usize }
                else { Type::parse(ty)? }
            }
        };
        let decl_params:Vec<Type>=ext.params.iter().enumerate().map(|(i,_)|if ext_ref_params[i].is_some(){Type::Usize}else{params[i]}).collect();
        if signatures.insert(ext.name.clone(),(params,result)).is_some() {
            return Err(format!("duplicate function or extern '{}'",ext.name));
        }
        box_params.insert(ext.name.clone(),vec![None;ext.params.len()]);
        aggregate_params.insert(ext.name.clone(),vec![None;ext.params.len()]);
        reference_params.insert(ext.name.clone(),ext_ref_params);
        record_params.insert(ext.name.clone(),vec![None;ext.params.len()]);
        parameter_shapes.insert(ext.name.clone(),vec![vec![];ext.params.len()]);
        return_shapes.insert(ext.name.clone(),vec![]);
        extern_decls.push(ExternDecl{name:ext.name.clone(),params:decl_params,result,link_lib:ext.link_lib.clone()});
    }
    let mut inference_records=record_returns.clone();let mut inference_shapes=return_shapes.clone();let mut inference_signatures=signatures.clone();
    for ((name,i),inner) in &box_param_layouts{if inner.starts_with('['){inference_signatures.get_mut(name).unwrap().0[*i]=array_annotation(inner)?.0;}}
    for (name,inner) in &box_return_layouts{if inner.starts_with('['){let (t,shape)=array_annotation(inner)?;inference_shapes.insert(name.clone(),shape);inference_signatures.get_mut(name).unwrap().1=t;}else{inference_records.insert(name.clone(),inner.clone());}}
    for (n,(inner,_,_)) in &aggregate_returns{if records.contains_key(inner){inference_records.insert(n.clone(),inner.clone());}else{inference_shapes.insert(n.clone(),array_annotation(inner)?.1);}}
    // A statement-free direct field return has exactly one possible leaf.
    // Do not infer summaries for arbitrary control flow or forwarding calls.
    let mut direct_return_fields=HashMap::new();
    for f in functions {
        if !f.statements.is_empty() || static_returns.contains_key(&f.name) {continue;}
        let Some(&(t,m,index))=reference_returns.get(&f.name) else{continue;};
        if region_origins.contains_key(&f.name){continue;}
        let Some(Expr::Borrow(target,writable))=&f.tail else{continue;};
        let Some((parent,field))=target.split_once('.') else{continue;};
        let Some((inner,mutable))=&aggregate_params[&f.name][index] else{continue;};
        if parent==f.params[index].0 && *writable==m && *mutable==m && records.get(inner).and_then(|fields|fields.get(field))==Some(&t) {
            direct_return_fields.insert(f.name.clone(),(index,field.to_owned()));
        }
    }
    let mut procedures=Vec::new();
    for f in functions {
        let (params,result)=signatures.get(&f.name).unwrap().clone();
        let mut boxes=HashMap::new();let mut box_layouts=HashMap::new();let mut scope=HashMap::new();let mut operations=Vec::new();let mut aggregates=HashMap::new();let mut physical=vec![];let mut references=HashMap::new();let mut aggregate_refs=HashMap::new();
        for (i,(name,_)) in f.params.iter().enumerate(){if let Some(t)=box_params[&f.name][i]{let index=physical.len();physical.push(Type::Usize);operations.push(Op::Parameter{id:index,index});boxes.insert(name.clone(),Some((index,t,false)));if let Some(inner)=box_param_layouts.get(&(f.name.clone(),i)){box_layouts.insert(name.clone(),box_layout(&format!("Box<{inner}>"),records,record_bytes)?.unwrap());}continue;}if let Some((inner,m))=&aggregate_params[&f.name][i]{let mut slot=|t:Type|{let index=physical.len();physical.push(Type::Usize);operations.push(Op::Parameter{id:index,index});(index,t)};let a=if let Some(fields)=records.get(inner){let mut keys:Vec<_>=fields.keys().cloned().collect();keys.sort();Aggregate::Record(keys.into_iter().map(|k|{let t=fields[&k];(k,slot(t))}).collect(),*m,inner.clone())}else{let (t,shape)=array_annotation(inner)?;Aggregate::Array((0..shape.iter().product::<usize>()).map(|_|slot(t)).collect(),*m,shape)};aggregate_refs.insert(name.clone(),a);continue;}if let Some((t,m))=reference_params[&f.name][i]{let index=physical.len();physical.push(Type::Usize);operations.push(Op::Parameter{id:index,index});references.insert(if raw_params.contains(&(f.name.clone(),i)){format!("$raw${name}")}else{name.clone()},(index,t,m,if static_params.contains(&(f.name.clone(),i)){STATIC_ORIGIN}else if raw_params.contains(&(f.name.clone(),i)){usize::MAX}else{index}));continue;}if let Some(r)=&record_params[&f.name][i]{let mut keys:Vec<_>=records[r].keys().cloned().collect();keys.sort();let mut values=HashMap::new();for k in keys{let t=records[r][&k];let index=physical.len();physical.push(t);operations.push(Op::Parameter{id:index,index});values.insert(k,(index,t));}aggregates.insert(name.clone(),Aggregate::Record(values,false,r.clone()));continue;}let shape=&parameter_shapes[&f.name][i];let ty=params[i];if shape.is_empty(){let index=physical.len();physical.push(ty);scope.insert(name.clone(),(index,ty,false));operations.push(Op::Parameter{id:index,index});}else{let start=physical.len();let count=shape.iter().product::<usize>();let mut values=vec![];for j in 0..count{let index=start+j;physical.push(ty);operations.push(Op::Parameter{id:start+count-1-j,index});values.push((start+count-1-j,ty));}aggregates.insert(name.clone(),Aggregate::Array(values,false,shape.clone()));}}
        let return_pointer=if return_shapes[&f.name].is_empty()&&!record_returns.contains_key(&f.name)&&!aggregate_returns.contains_key(&f.name){None}else{let id=physical.len();physical.push(Type::Usize);operations.push(Op::Parameter{id,index:id});Some(id)};
        let static_aggregate_bindings:HashSet<String>=f.params.iter().enumerate().filter(|(i,_)|static_params.contains(&(f.name.clone(),*i))&&aggregate_params[&f.name][*i].is_some()).map(|(_,p)|p.0.clone()).collect();
        let projection_return_origin=reference_returns.get(&f.name).map(|v|region_origins.get(&f.name).cloned().unwrap_or_else(||vec![v.2])).unwrap_or_default().into_iter().filter(|i|aggregate_params[&f.name][*i].is_some()).map(|i|f.params[i].0.clone()).collect();let scalar_return_origin=reference_returns.get(&f.name).map(|v|region_origins.get(&f.name).cloned().unwrap_or_else(||vec![v.2])).unwrap_or_default().into_iter().filter_map(|i|references.get(&if raw_returns.contains(&f.name){format!("$raw${}",f.params[i].0)}else{f.params[i].0.clone()}).map(|r|r.0)).collect();let box_slots=boxes.iter().filter_map(|(n,v)|v.map(|b|(n.clone(),b))).collect();let mut tail_loan_uses=HashSet::new();if let Some(e)=&f.tail{loan_expr(e,&mut tail_loan_uses);}let borrowing=aggregate_params.values().any(|v|v.iter().any(Option::is_some))||reference_params.values().any(|v|v.iter().any(Option::is_some))||has_borrows(&f.statements);
        let mut inferred_borrow_widths=HashMap::new();
        inferred_aggregate_borrow_widths(&f.statements,records,&mut inferred_borrow_widths,&mut HashMap::new());
        let mut next_id=physical.len();
        let mut local_slots=HashMap::new();let mut aggregate_local_slots=HashMap::new();
        let mut heap_allocation_slots=HashMap::new();
        // These are instruction/site IDs, not concrete allocation identities.
        // One instruction may execute repeatedly and allocate distinct objects.
        visit_heap_allocation_sites(&f.statements,f.tail.as_ref(),&mut |expr| {
            heap_allocation_slots.insert(expr as *const Expr as usize,next_id);
            next_id+=1;
        });
        let mut conditional_arm_slots=HashMap::new();let mut aggregate_borrow_slots=HashMap::new();let mut dynamic_projection_slots=HashMap::new();
        let mut call_argument_slots=HashMap::new();let mut call_aggregate_leaf_slots=HashMap::new();
        let mut reference_assignment_slots=HashMap::new();
        if borrowing {visit_reference_assignment_sites(&f.statements,&mut |stmt|{
            reference_assignment_slots.insert(stmt as *const Stmt as usize,(next_id,next_id+1));
            next_id+=2;
        });}

        if borrowing {visit_local_declarations(&f.statements,&mut |stmt| {
            let key=stmt as *const Stmt as usize;
            local_slots.insert(key,next_id);next_id+=1;
            if matches!(stmt,Stmt::Let(_,_,Expr::Index(..))|Stmt::LetMut(_,_,Expr::Index(..))) {
                dynamic_projection_slots.insert(key,next_id);next_id+=1;
            }
            let (annotation,expr)=match stmt {Stmt::Let(_,t,e)|Stmt::LetMut(_,t,e)=>(t.as_deref(),e),_=>unreachable!()};
            if let Expr::If(_,yes,no)=expr {
                if matches!(yes.as_ref(),Expr::Borrow(..)) || matches!(no.as_ref(),Expr::Borrow(..)) {
                    conditional_arm_slots.insert(key,(next_id,next_id+1));next_id+=2;
                }
            }
            // Reserve one pointer per leaf for both annotated and inferable
            // unannotated aggregate borrows. Only declaration shape determines
            // lexical reservation; evaluated temporary IDs cannot affect it.
            if matches!(expr,Expr::Borrow(..)) {
                let annotated=annotation.and_then(|t|aggregate_reference(t,records).ok().flatten())
                    .and_then(|(inner,_)|if let Some(fields)=records.get(&inner){Some(fields.len())}
                        else{array_annotation(&inner).ok().and_then(|(_,shape)|
                            shape.iter().try_fold(1usize,|a,b|a.checked_mul(*b)))});
                let count=annotated.or_else(||inferred_borrow_widths.get(&key).copied());
                if let Some(count)=count.filter(|n|*n>0 && *n<=256) {
                    aggregate_borrow_slots.insert(key,(next_id..next_id+count).collect());
                    next_id+=count;
                }
            }
            // Preallocate known aggregate leaves without changing their physical layout.
            let count=match expr {
                Expr::Record(name,_)=>records.get(name).map(|fields|fields.len()),
                Expr::Array(..)|Expr::Repeat(..)=>array_shape(expr).ok().and_then(|shape|shape.iter().try_fold(1usize,|a,b|a.checked_mul(*b))),
                Expr::Call(name,_)=>record_returns.get(name).and_then(|r|records.get(r)).map(|fields|fields.len()).or_else(||return_shapes.get(name).filter(|s|!s.is_empty()).and_then(|s|s.iter().try_fold(1usize,|a,b|a.checked_mul(*b)))),
                _=>annotation.and_then(|t|records.get(t).map(|fields|fields.len()).or_else(||array_annotation(t).ok().and_then(|(_,shape)|shape.iter().try_fold(1usize,|a,b|a.checked_mul(*b))))),
            };
            if let Some(count)=count.filter(|n|*n>0 && *n<=256){aggregate_local_slots.insert(key,(next_id..next_id+count).collect());next_id+=count;}
        });}
        visit_call_argument_sites(&f.statements,f.tail.as_ref(),&mut |callee,index,arg| {
            let site=arg as *const Expr as usize;
            call_argument_slots.insert(site,(next_id,next_id+1));
            next_id+=2;
            // Reserve physical leaf pointer IDs in lexical call-argument order.
            // A distinct leaf is not an assertion of disjoint backing storage.
            if let Some((inner,_))=aggregate_params.get(callee)
                .and_then(|params|params.get(index)).and_then(|p|p.as_ref()) {
                if matches!(arg,Expr::Borrow(..)) {
                    let count=records.get(inner).map(|record|record.len())
                        .or_else(||array_annotation(inner).ok().map(|(_,shape)|shape.iter().product()));
                    if let Some(count)=count.filter(|n|*n>0 && *n<=256) {
                        call_aggregate_leaf_slots.insert(site,(next_id..next_id+count).collect());
                        next_id+=count;
                    }
                }
            }
        });
        let mut l=Lowerer{statics,static_aggregate_bindings,static_aggregate_returns:&static_aggregate_returns,static_returns:&static_returns,static_params:&static_params,region_origins:&region_origins,scalar_return_origin,projection_return_origin,direct_return_fields:&direct_return_fields,tail_loan_uses,box_layouts,box_slots,boxes,box_param_layouts:&box_param_layouts,box_return_layouts:&box_return_layouts,box_params:&box_params,box_returns:&box_returns,protected_boxes:HashSet::new(),box_drop_flags:HashMap::new(),conditional_box_owners:HashSet::new(),aggregate_returns:&aggregate_returns,aggregate_origin:aggregate_returns.get(&f.name).map(|v|region_origins.get(&f.name).cloned().unwrap_or_else(||vec![v.2])).unwrap_or_default().into_iter().map(|i|f.params[i].0.clone()).collect(),aggregate_params:&aggregate_params,raw_returns:&raw_returns,raw_params:&raw_params,reference_returns:&reference_returns,record_params:&record_params,record_returns:&record_returns,return_pointer,return_shapes:&return_shapes,inferred:infer_locals(f,&inference_signatures,records,&inference_shapes,&inference_records).map_err(|e|format!("{e} in `{}`",f.name))?,records,record_declarations,record_bytes,aggregates,signatures:&signatures,parameter_shapes:&parameter_shapes,name:&f.name,result,variables:scope,references,mutable_reference_bindings:HashSet::new(),branch_reference_state:None,join_loan_identities:JoinLoanIdentities::default(),reborrows:HashMap::new(),heap_field_loans:HashMap::new(),aggregate_refs,reference_params:&reference_params,borrowing,heap_allocation_slots:std::rc::Rc::new(heap_allocation_slots),local_slots:std::rc::Rc::new(local_slots),aggregate_local_slots:std::rc::Rc::new(aggregate_local_slots),conditional_arm_slots:std::rc::Rc::new(conditional_arm_slots),aggregate_borrow_slots:std::rc::Rc::new(aggregate_borrow_slots),active_aggregate_borrow:None,reference_assignment_slots:std::rc::Rc::new(reference_assignment_slots),call_argument_slots:std::rc::Rc::new(call_argument_slots),call_aggregate_leaf_slots:std::rc::Rc::new(call_aggregate_leaf_slots),dynamic_projection_slots:std::rc::Rc::new(dynamic_projection_slots),active_dynamic_projection:None,diagnostic_totals:std::rc::Rc::new(std::cell::RefCell::new(ProvenanceDiagnosticTotals::default())),diagnostics_enabled:std::env::var_os("BLITZ_PROVENANCE_DIAGNOSTICS").is_some(),next_id,next_label:0,loops:Vec::new(),loop_reference_exits:Vec::new(),loop_box_exits:Vec::new(),operations};
        let initial_continuation=l.tail_loan_uses.clone();let (terminated,_)=l.statements(&f.statements,false,false,&initial_continuation)?;
        if terminated {
            if f.tail.is_some() {return Err(format!("function '{}': unreachable tail expression",f.name));}
        } else {
            l.emit_return(f.tail.as_ref())?;
        }
        procedures.push(Procedure{name:f.name.clone(),source_line:f.source_line,params:physical,result:if return_pointer.is_some(){Type::Unit}else if reference_returns.contains_key(&f.name)||box_returns.contains_key(&f.name){Type::Usize}else{result},operations:l.operations,is_extern_c:f.is_extern_c});
    }
    for (ty,name) in [("f32","$blitz_frem32"),("f64","$blitz_frem64")] {
        if procedures.iter().any(|p|p.operations.iter().any(|op|matches!(op,Op::Call{name:n,..} if n==name))) {
            // Internal helper uses exact power-of-two scaling and subtraction; no libm dependency.
            let source=format!("fn frem(a:{ty},b:{ty})->{ty}{{let z=0.0{ty};if a-a!=z || b!=b || b==z {{return z/z;}} let mut x=if a<z{{-a}}else{{a}};let y=if b<z{{-b}}else{{b}};if x<y || x==z{{return a;}}let mut d=y;while d<=x-d{{d=d+d;}}while d>y{{if x>=d{{x=x-d;}}d=d/2.0{ty};}}if x>=y{{x=x-y;}}if a<z{{-x}}else{{x}}}}");
            let parsed=frontend::parse_program(&source)?;let mut helper=lower_records(&parsed.functions,&[],&HashMap::new(),&HashMap::new(),&HashMap::new(),&HashMap::new())?.procedures.remove(0);helper.name=name.into();procedures.push(helper);
        }
    }
    let mut names:Vec<_>=statics.keys().collect();names.sort();for n in names{procedures.push(Procedure{name:format!("$static${n}"),source_line:0,params:vec![],result:Type::Usize,operations:vec![Op::StaticAddress{id:0,words:statics[n].words.clone(),align:statics[n].align},Op::Return{value:Some(0)}],is_extern_c:false});}
    Ok(Module{procedures,externs:extern_decls})
}

// Private heap intrinsics: zero-filled mappings and explicitly typed scalar access.
fn heap_signature(name:&str)->Option<(&'static [Type],Type)>{Some(match name{
    "$heap$blitz_alloc"=>(&[],Type::Usize),
    "$heap$blitz_alloc_bytes"=>(&[Type::Usize],Type::Usize),
    "$heap$blitz_free_bytes"=>(&[Type::Usize,Type::Usize],Type::Unit),
    "$heap$blitz_free"=>(&[Type::Usize],Type::Unit),
    "$heap$blitz_load_u64"=>(&[Type::Usize],Type::U64),
    "$heap$blitz_store_u64"=>(&[Type::Usize,Type::U64],Type::Unit),
    "$heap$blitz_load_i8"=>(&[Type::Usize],Type::I8),
    "$heap$blitz_store_i8"=>(&[Type::Usize,Type::I8],Type::Unit),
    "$heap$blitz_load_u8"=>(&[Type::Usize],Type::U8),
    "$heap$blitz_store_u8"=>(&[Type::Usize,Type::U8],Type::Unit),
    "$heap$blitz_load_i16"=>(&[Type::Usize],Type::I16),
    "$heap$blitz_store_i16"=>(&[Type::Usize,Type::I16],Type::Unit),
    "$heap$blitz_load_u16"=>(&[Type::Usize],Type::U16),
    "$heap$blitz_store_u16"=>(&[Type::Usize,Type::U16],Type::Unit),
    "$heap$blitz_load_i32"=>(&[Type::Usize],Type::I32),
    "$heap$blitz_store_i32"=>(&[Type::Usize,Type::I32],Type::Unit),
    "$heap$blitz_load_u32"=>(&[Type::Usize],Type::U32),
    "$heap$blitz_store_u32"=>(&[Type::Usize,Type::U32],Type::Unit),
    "$heap$blitz_load_i64"=>(&[Type::Usize],Type::I64),
    "$heap$blitz_store_i64"=>(&[Type::Usize,Type::I64],Type::Unit),
    "$heap$blitz_load_isize"=>(&[Type::Usize],Type::Isize),
    "$heap$blitz_store_isize"=>(&[Type::Usize,Type::Isize],Type::Unit),
    "$heap$blitz_load_usize"=>(&[Type::Usize],Type::Usize),
    "$heap$blitz_store_usize"=>(&[Type::Usize,Type::Usize],Type::Unit),
    "$heap$blitz_load_f32"=>(&[Type::Usize],Type::F32),
    "$heap$blitz_store_f32"=>(&[Type::Usize,Type::F32],Type::Unit),
    "$heap$blitz_load_f64"=>(&[Type::Usize],Type::F64),
    "$heap$blitz_store_f64"=>(&[Type::Usize,Type::F64],Type::Unit),
    _=>return None,
})}
pub fn compile_source(source:&str)->Result<Module,String>{
    compile_program(frontend::parse_program(source)?)
}
pub fn compile_file(path:&std::path::Path)->Result<Module,String>{
    compile_program(frontend::parse_file(path)?)
}
pub fn compile_file_with_deps(path:&std::path::Path,deps:&[(String,std::path::PathBuf)])->Result<Module,String>{
    compile_program(frontend::parse_file_with_deps(path,deps)?)
}
pub fn compile_file_with_config(
    path:&std::path::Path,
    deps:&[(String,std::path::PathBuf)],
    config:&frontend::CompileConfig,
)->Result<(Module,Vec<std::path::PathBuf>),String>{
    let (prog,files)=frontend::parse_file_with_config(path,deps,config)?;
    Ok((compile_program(prog)?,files))
}
pub fn compile_program(mut program:frontend::Program)->Result<Module,String>{{crate::mono::monomorphize(&mut program)?;crate::desugar::desugar(&mut program)?;let statics=crate::module_constants::expand(&mut program)?;crate::float_constants::fold(&mut program)?;crate::wide_constants::fold(&mut program)?;crate::wide_runtime::lower(&mut program)?;let mut raw=HashMap::new();let mut reprs=HashMap::new();for r in program.records{if r.fields.is_empty()||raw.contains_key(&r.name){return Err("empty or duplicate struct".into());}reprs.insert(r.name.clone(),r.repr);raw.insert(r.name,r.fields);}
    fn flatten(name:&str,raw:&HashMap<String,Vec<(String,String)>>,active:&mut HashSet<String>)->Result<HashMap<String,Type>,String>{
        if !active.insert(name.to_owned()){return Err("recursive record definition".into());}
        let fields=raw.get(name).ok_or("unknown record")?;
        let mut result=HashMap::new();let mut seen=HashSet::new();
        for (field,ty) in fields{
            if !seen.insert(field){return Err("duplicate struct field".into());}
            if raw.contains_key(ty){for (leaf,t) in flatten(ty,raw,active)?{
                if result.insert(format!("{field}.{leaf}"),t).is_some(){return Err("duplicate nested field".into());}
            }}else{let t=Type::parse(ty)?;if t==Type::Unit{return Err("unit struct field".into());}result.insert(field.clone(),t);}
            if result.len()>256{return Err("record layout exceeds 256 slots".into());}
        }
        active.remove(name);Ok(result)
    }
    let declarations:HashMap<String,HashMap<String,String>>=raw.iter().map(|(name,fields)|(name.clone(),fields.iter().cloned().collect())).collect();
    let mut records=HashMap::new();let mut record_bytes=HashMap::new();for name in raw.keys(){let flattened=flatten(name,&raw,&mut HashSet::new())?;let mut declared=declared_record_byte_layout(name,&raw)?;declared.repr=reprs[name].clone();if declared.leaves.len()!=flattened.len()||declared.size>256*8{return Err("declared record byte layout mismatch".into());}if declared.repr==frontend::RecordRepr::C {record_bytes.insert(name.clone(),declared);}records.insert(name.clone(),flattened);}
    lower_records(&program.functions,&program.externs,&records,&declarations,&statics,&record_bytes)}}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn loop_edge_reads_keep_break_loans_and_ignore_unreachable() {
        let body=vec![Stmt::If(
            Expr::Name("flag".into()),
            vec![Stmt::Expr(Expr::Deref("break_only".into())),Stmt::Break],
            vec![Stmt::Expr(Expr::Deref("loop_carried".into())),Stmt::Continue]
        )];
        let live=loan_loop_backedge_reads(&body);
        assert!(live.contains("flag"));
        assert!(live.contains("loop_carried"));
        assert!(live.contains("break_only"));
        let exit=vec![Stmt::If(Expr::Bool(true),vec![Stmt::Break],vec![Stmt::Return(None)])];
        assert!(loan_loop_backedge_reads(&exit).is_empty());
        let truncated=vec![Stmt::Break,Stmt::Expr(Expr::Deref("unreachable".into()))];
        assert!(!loan_loop_backedge_reads(&truncated).contains("unreachable"));
    }
    #[test] fn repr_c_nested_layout_metadata(){
        let source="#[repr(C)] struct Inner { small: u8, large: i64 } #[repr(C)] struct Outer { prefix: u16, child: Inner, end: u8 } fn main()->i32 { let x=Outer { prefix:1, child: Inner { small:2, large:3 }, end:4 }; x.child.large as i32 + x.end as i32 }";
        let program=frontend::parse_program(source).unwrap();
        assert_eq!(program.records[0].repr,frontend::RecordRepr::C);
        assert_eq!(program.records[1].repr,frontend::RecordRepr::C);
        let raw:HashMap<_,_>=program.records.iter().map(|r|(r.name.clone(),r.fields.clone())).collect();
        let mut layout=declared_record_byte_layout("Outer",&raw).unwrap();
        layout.repr=program.records[1].repr.clone();
        assert_eq!(layout.repr,frontend::RecordRepr::C);
        assert_eq!((layout.size,layout.align),(32,8));
        assert_eq!(layout.leaves["prefix"].0,0);
        assert_eq!(layout.leaves["child.small"].0,8);
        assert_eq!(layout.leaves["child.large"].0,16);
        assert_eq!(layout.leaves["end"].0,24);
        assert!(compile_source(source).is_ok());
    }
    #[test] fn repr_attributes_reject_unsupported_forms(){
        for prefix in ["#[repr(packed)]", "#[repr(align(8))]", "#[repr(Rust)]", "#[inline]", "#[repr(C, packed)]", "#[repr(C)] #[repr(C)]"] {
            let src=format!("{prefix} struct A {{ x: i32 }} fn main()->i32 {{ 0 }}");
            assert!(compile_source(&src).is_err(),"unexpected acceptance of {prefix}");
        }
        assert!(compile_source("#[repr(C)] fn main()->i32 { 0 }").is_err());
    }
    #[test] fn integer_spellings(){
        for text in ["0x2a", "0b101010", "0o52", "4_2i32"] { assert_eq!(integer_magnitude(text),Ok(42)); }
        for text in ["0x", "0b2", "42u64", "0o8", "0x_i32", "0x1u64"] { assert!(compile_source(&format!("fn f()->i32{{{text}}}")).is_err()); }
        assert!(compile_source("fn f()->i32{0x80000000}").is_err());
        assert!(compile_source("fn f()->i32{-0x80000000i32}").is_ok());
        assert!(compile_source("fn f()->i32{let a=[1];a[0i32]}").is_err());
    }
    #[test] fn lowering_calls_and_precedence(){
        let m=compile_source("fn twice(x:i32)->i32{x*2} fn main()->i32{let v=twice(3+4);v}").unwrap();
        assert_eq!(m.procedures.len(),2);
        assert_eq!(m.procedures[1].operations.last(),Some(&Op::Return{value:Some(3)}));
        assert!(m.procedures[1].operations.iter().any(|op|matches!(op,Op::Call{name,..} if name=="twice")));
    }
    #[test] fn reject_bad_programs(){
        for input in [
            "fn f()->i32{unknown}","fn f()->i32{1+nope}","fn f()->i32{g(1)}",
            "fn g(x:i32)->i32{x} fn f()->i32{g()}","fn f()->i32{return;}",
            "fn f()->i32{1} fn f()->i32{2}","fn f(x:i32,x:i32)->i32{x}",
            "fn f()->i32{let x=1;let x=2;x}","fn f()->i32{2147483648}",
            "fn f()->u8{256}","fn f()->i32{return 1;2}",
            "fn g(){} fn f()->i32{g()}","fn f()->i32{let x=g();x} fn g(){}",
        ] {assert!(compile_source(input).is_err(),"should reject {input}");}
    }
    #[test] fn accept_unit_and_forward_calls(){
        let m=compile_source("fn main(){other();return;} fn other(){let x:i32=-3;}").unwrap();
        assert_eq!(m.procedures.len(),2);
        assert_eq!(m.procedures[0].operations.last(),Some(&Op::Return{value:None}));
    }
}

impl Module {
    /// Unsigned IR must not reach signed-only machine code or optimization.
    pub fn has_unsigned_values(&self) -> bool {
        self.procedures.iter().any(|p| matches!(p.result,Type::I8|Type::I16|Type::U8|Type::U16|Type::U32|Type::U64|Type::Usize) || p.params.iter().any(|t|matches!(t,Type::I8|Type::I16|Type::U8|Type::U16|Type::U32|Type::U64|Type::Usize)) || p.operations.iter().any(|op|matches!(op,Op::UnsignedConstant{..})))
    }
    /// Detect signed wide values.
    pub fn has_wide_values(&self) -> bool {
        !self.externs.is_empty() || self.procedures.iter().any(|p| matches!(p.result,Type::I64|Type::Isize|Type::F32|Type::F64) || p.params.iter().any(|t|matches!(t,Type::I64|Type::Isize|Type::F32|Type::F64)) || p.operations.iter().any(|op| matches!(op,Op::WriteBytes{..}|Op::WriteSlice{..}|Op::WriteInt{..}|Op::FileWrite{..}|Op::FileRead{..}|Op::GetCmdLine{..}|Op::ClockNs{..}|Op::GetEnv{..}|Op::StdinRead{..}|Op::FsRemove{..}|Op::FsMkdir{..}|Op::ExecCmd{..}|Op::SysCallOp{..}|Op::FnAddr{..}|Op::Exit{..}|Op::StaticAddress{..}|Op::StaticBytes{..}|Op::HeapAlloc{..}|Op::HeapFree{..}|Op::HeapStore{..}|Op::Address{..}|Op::IndirectLoad{..}|Op::Constant64{..}|Op::Cast{..}|Op::UnsignedConstant{ty:Type::Isize,..})))
    }

}

#[cfg(test)]
mod wide_tests {
    use super::*;
    #[test]
    fn wide_ir_preserves_values_and_rejects_narrow_codegen() {
        let mut m=compile_source("fn f(x:i64)->i64{x+4294967296i64} fn g()->i64{-9223372036854775808i64}").unwrap();
        assert!(m.has_wide_values());
        assert!(m.procedures[0].operations.contains(&Op::Constant64{id:1,value:4294967296}));
        assert!(m.procedures[1].operations.contains(&Op::Constant64{id:0,value:i64::MIN}));
        let original=m.clone(); crate::optimizer::optimize(&mut m); assert_eq!(m,original);
        assert!(crate::native::object(&m).is_ok());
        assert!(crate::native::executable(&m).is_err());
        assert!(crate::arm_codegen::object(&m).is_ok());
        assert!(crate::arm_codegen::compile(&m).is_err());
        assert!(crate::arm_codegen::executable(&m).is_err());
        assert!(compile_source("fn f()->i64{9223372036854775808i64}").is_err());
        assert!(compile_source("fn f()->i64{1i64+2i32}").is_err());
        let m=compile_source("fn main()->i32{let x=4294967296i64; if x>1i64 {1}else{0}}").unwrap();
        assert!(crate::native::executable(&m).is_ok());
    }
}

#[cfg(test)]
mod unsigned_tests {
    use super::*;
    #[test]
    fn unsigned_ranges_and_backend_guards() {
        let mut m=compile_source("fn f(x:u32)->u32{x+0xffff_ffffu32} fn g()->u64{18_446_744_073_709_551_615u64} fn main()->i32{if g()>0u64{1}else{0}}").unwrap();
        assert!(m.has_unsigned_values());
        assert!(m.procedures[0].operations.contains(&Op::UnsignedConstant{id:1,value:u32::MAX as u64,ty:Type::U32}));
        assert!(m.procedures[1].operations.contains(&Op::UnsignedConstant{id:0,value:u64::MAX,ty:Type::U64}));
        let original=m.clone(); crate::optimizer::optimize(&mut m); assert_eq!(m,original);
        assert!(crate::native::object(&m).is_ok()); assert!(crate::native::executable(&m).is_ok());
        for result in [crate::arm_codegen::object(&m),crate::arm_codegen::compile(&m),crate::arm_codegen::executable(&m)] {assert!(result.is_ok());}
        for source in ["fn f()->u32{4294967296u32}","fn f()->u64{18446744073709551616u64}","fn f()->u32{-1u32}","fn f()->u64{1u64+1u32}","fn f()->u64{1i32u64}","fn f()->bool{1u32<1i32}"] {assert!(compile_source(source).is_err(),"{source}");}
        let m=compile_source("fn f(x:u32)->u32{x} fn main()->i32{0}").unwrap();
        assert!(crate::native::executable(&m).is_ok());
        let m=compile_source("fn main()->i32{let unused=1u64;0}").unwrap();
        assert!(crate::arm_codegen::compile(&m).is_ok());
    }
}

#[cfg(test)]
mod usize_tests {
    use super::*;
    #[test]
    fn pointer_sized_type_is_distinct_and_folds() {
        let mut m=compile_source("fn f()->usize{0xffff_ffff_ffff_ffffusize/3usize}").unwrap();
        assert_eq!(m.procedures[0].result,Type::Usize);
        crate::optimizer::optimize(&mut m);
        assert!(m.procedures[0].operations.iter().any(|op|matches!(op,Op::UnsignedConstant{value,ty:Type::Usize,..} if *value==u64::MAX/3)));
        for s in ["fn f()->usize{1u64}","fn f()->usize{1usize+1u64}","fn f()->usize{-1usize}","fn f()->usize{18446744073709551616usize}"] {assert!(compile_source(s).is_err(),"{s}");}
    }
}

#[cfg(test)]
mod record_storage_layout_tests {
    use super::*;
    #[test]
    fn nested_record_storage_offsets_are_aligned_and_ordered() {
        let mut records=HashMap::new();
        records.insert("Outer".to_string(),HashMap::from([
            ("tail".to_string(),Type::I64),
            ("middle.z".to_string(),Type::U8),
            ("middle.a.value".to_string(),Type::I16),
            ("head".to_string(),Type::Bool),
        ]));
        let layout=record_storage_layout("Outer",&records).unwrap();
        assert_eq!((layout.size,layout.align),(32,8));
        assert_eq!(layout.leaves["head"],(0,Type::Bool));
        assert_eq!(layout.leaves["middle.a.value"],(8,Type::I16));
        assert_eq!(layout.leaves["middle.z"],(16,Type::U8));
        assert_eq!(layout.leaves["tail"],(24,Type::I64));
        let Aggregate::Record(boxed,_,_)=box_layout("Box<Outer>",&records,&HashMap::new()).unwrap().unwrap() else{panic!("expected record")};
        assert_eq!(boxed,layout.leaves);
    }
    #[test]
    fn natural_byte_offsets_are_separate_from_internal_slots() {
        let mut records=HashMap::new();
        records.insert("Outer".into(),HashMap::from([
            ("tail".into(),Type::I64),
            ("middle.z".into(),Type::U8),
            ("middle.a.value".into(),Type::I16),
            ("head".into(),Type::Bool),
        ]));
        let slots=record_storage_layout("Outer",&records).unwrap();
        let bytes=record_byte_layout("Outer",&records).unwrap();
        assert_eq!((slots.size,slots.align),(32,8));
        assert_eq!((bytes.size,bytes.align),(16,8));
        assert_eq!(bytes.leaves["head"],(0,Type::Bool));
        assert_eq!(bytes.leaves["middle.a.value"],(2,Type::I16));
        assert_eq!(bytes.leaves["middle.z"],(4,Type::U8));
        assert_eq!(bytes.leaves["tail"],(8,Type::I64));
        // Nested record's trailing padding is included before following fields.
        records.insert("Trailing".into(),HashMap::from([
            ("a.x".into(),Type::I32),
            ("a.y".into(),Type::U8),
            ("b".into(),Type::U8),
        ]));
        let trailing=record_byte_layout("Trailing",&records).unwrap();
        assert_eq!((trailing.size,trailing.align),(12,4));
        assert_eq!(trailing.leaves["b"].0,8);
    }
    #[test]
    fn declaration_order_layout_keeps_nested_field_order_and_padding() {
        let raw=HashMap::from([
            ("Inner".into(),vec![("z".into(),"u8".into()),("a".into(),"i32".into())]),
            ("Outer".into(),vec![("tail".into(),"u8".into()),("inner".into(),"Inner".into()),("first".into(),"i16".into())]),
        ]);
        let layout=declared_record_byte_layout("Outer",&raw).unwrap();
        assert_eq!((layout.size,layout.align),(16,4));
        assert_eq!(layout.leaves["tail"],(0,Type::U8));
        assert_eq!(layout.leaves["inner.z"],(4,Type::U8));
        assert_eq!(layout.leaves["inner.a"],(8,Type::I32));
        assert_eq!(layout.leaves["first"],(12,Type::I16));
    }
    #[test]
    fn declared_byte_layout_validation_is_used_by_compiler() {
        let src="struct Inner { z:u8, a:i32 } struct Outer { tail:u8, inner:Inner, first:i16 } fn main()->i32 { let x=Outer { tail:1, inner:Inner { z:2, a:39 }, first:3 }; x.inner.a + x.first as i32 }";
        assert!(compile_source(src).is_ok());
    }
    #[test]
    fn declaration_order_layout_rejects_recursive_and_duplicate_records() {
        let mut raw=HashMap::from([
            ("A".into(),vec![("b".into(),"B".into())]),
            ("B".into(),vec![("a".into(),"A".into())]),
        ]);
        assert!(declared_record_byte_layout("A",&raw).is_err());
        raw.insert("A".into(),vec![("b".into(),"u8".into()),("b".into(),"i32".into())]);
        assert!(declared_record_byte_layout("A",&raw).is_err());
    }
    #[test]
    fn byte_layout_rejects_invalid_nested_paths() {
        let mut records=HashMap::new();
        for (name,fields) in [
            ("collision",vec![("a",Type::I32),("a.b",Type::U8)]),
            ("empty",vec![("a..b",Type::I32)]),
            ("unit",vec![("a",Type::Unit)]),
        ] {
            records.insert(name.into(),fields.into_iter().map(|(k,t)|(k.into(),t)).collect());
            assert!(record_byte_layout(name,&records).is_err(),"{name}");
        }
    }
    #[test]
    fn invalid_nested_layouts_are_rejected() {
        let mut records=HashMap::new();
        for (name,fields) in [
            ("collision",vec![("a",Type::I32),("a.b",Type::U8)]),
            ("empty",vec![("a..b",Type::I32)]),
            ("unit",vec![("a",Type::Unit)]),
        ] {
            records.insert(name.to_string(),fields.into_iter().map(|(k,t)|(k.to_string(),t)).collect());
            assert!(record_storage_layout(name,&records).is_err(),"{name}");
        }
    }
}

#[cfg(test)]
mod repr_c_boxed_byte_layout_tests {
    use super::*;
    #[test]
    fn natural_offsets_match_packed_heap_field_storage() {
        let source="#[repr(C)] struct Inner { small:u16, large:u32 } #[repr(C)] struct Outer { prefix:u8, inner:Inner, flag:bool, suffix:u8 } fn main()->i32{0}";
        let program=frontend::parse_program(source).unwrap();
        let raw:HashMap<_,_>=program.records.iter().map(|r|(r.name.clone(),r.fields.clone())).collect();
        let layout=declared_record_byte_layout("Outer",&raw).unwrap();
        assert_eq!((layout.size,layout.align),(16,4));
        for (name,at) in [("prefix",0),("inner.small",4),("inner.large",8),("flag",12),("suffix",13)] {
            assert_eq!(layout.leaves[name].0,at,"incorrect byte offset for {name}");
        }
    }
}

#[cfg(test)]
mod projected_loan_range_tests {
    use super::*;
    #[test]
    fn call_reservations_compare_all_alternatives_atomically() {
        let mut used=vec![];
        let reserve=Lowerer::reserve_call_loans;
        reserve(&mut used,&[(7,Some((0,2)),true),(7,Some((0,2)),true)]).unwrap();
        reserve(&mut used,&[(7,Some((4,4)),true)]).unwrap();
        let before=used.clone();
        assert!(reserve(&mut used,&[(8,None,false),(7,Some((1,2)),false)]).is_err());
        assert_eq!(used,before);
        assert!(reserve(&mut used,&[(7,None,false)]).is_err());
    }
    #[test]
    fn overlapping_and_adjacent_projected_spans() {
        let overlaps=Lowerer::loan_byte_ranges_overlap;
        assert_eq!(overlaps(0,2,2,4),Ok(false));
        assert_eq!(overlaps(2,2,3,4),Ok(true));
        assert_eq!(overlaps(4,4,0,4),Ok(false));
        assert_eq!(overlaps(4,4,0,5),Ok(true));
        assert_eq!(overlaps(2,4,2,4),Ok(true));
        assert!(overlaps(usize::MAX,2,0,4).is_err());
        assert!(overlaps(0,4,usize::MAX,2).is_err());
    }
}

#[cfg(test)]
#[test]
fn conditional_loan_liveness_excludes_declaration_names() {
    let mut live=HashSet::new();
    loan_stmt(&Stmt::Let("new_reference".into(),None,Expr::Borrow("parent.inner.small".into(),false)),&mut live);
    assert!(live.contains("parent"),"borrowed origin must remain live");
    assert!(!live.contains("new_reference"),"new binding must not become a phantom prior use");
    let mut nested=HashSet::new();
    loan_stmt(&Stmt::If(Expr::Bool(true),vec![Stmt::Let("branch_reference".into(),None,Expr::Name("parent".into()))],vec![]),&mut nested);
    assert!(nested.contains("parent"));
    assert!(!nested.contains("branch_reference"));
}

#[cfg(test)]
mod synthetic_loan_owner_tests {
    use super::synthetic_loan_owner;

    #[test]
    fn projected_and_conditional_loans_share_owner_liveness() {
        assert_eq!(synthetic_loan_owner("$aggregate$selected$inherited0"), Some("selected"));
        assert_eq!(synthetic_loan_owner("$aggregate$selected$17"), Some("selected"));
        assert_eq!(synthetic_loan_owner("$region$selected$1"), Some("selected"));
        assert_eq!(synthetic_loan_owner("$call_borrow_8"), None);
        assert_eq!(synthetic_loan_owner("ordinary"), None);
    }
}

#[cfg(test)]
mod loop_loan_edge_tests {
    use super::{loan_loop_edges,loop_carried_origin_closure, Expr, Stmt};
    use std::collections::{HashMap,HashSet};

    #[test]
    fn loop_projected_predecessors_validate_parent_mutability() {
        use super::{loop_predecessor_origins,Type};
        let mut refs=HashMap::new();
        refs.insert("selected".to_owned(),(4,Type::I32,true,17));
        refs.insert("$aggregate$selected$loop9_0".to_owned(),(4,Type::I32,true,23));
        let mut parents=HashMap::new();
        parents.insert("selected".to_owned(),("outer".to_owned(),false));
        assert!(loop_predecessor_origins("selected",4,Type::I32,true,&refs,&parents,&HashMap::new()).is_err());
        parents.insert("selected".to_owned(),("outer".to_owned(),true));
        parents.insert("$region$selected$loop9_0".to_owned(),("inner".to_owned(),false));
        assert!(loop_predecessor_origins("selected",4,Type::I32,true,&refs,&parents,&HashMap::new()).is_err());
        parents.insert("$region$selected$loop9_0".to_owned(),("inner".to_owned(),true));
        let valid=loop_predecessor_origins("selected",4,Type::I32,true,&refs,&parents,&HashMap::new()).unwrap();
        assert_eq!(valid.len(),2);
        assert_eq!(valid[1].1,Some(("inner".into(),true)));
        // Shared children can be derived from either a shared or mutable parent.
        refs.get_mut("selected").unwrap().2=false;
        refs.get_mut("$aggregate$selected$loop9_0").unwrap().2=false;
        parents.insert("$region$selected$loop9_0".to_owned(),("inner".to_owned(),false));
        assert_eq!(loop_predecessor_origins("selected",4,Type::I32,false,&refs,&parents,&HashMap::new()).unwrap().len(),2);
    }

    #[test]
    fn projected_mutable_origin_rejects_shared_ancestor_across_multiple_joins() {
        use super::{loop_predecessor_origins,Type};
        let mut refs=HashMap::from([
            ("carried".to_owned(),(5,Type::I32,true,11)),
            ("$aggregate$carried$loop9_0".to_owned(),(5,Type::I32,true,13)),
        ]);
        let mut parents=HashMap::from([
            ("carried".to_owned(),("first".to_owned(),true)),
            ("first".to_owned(),("root".to_owned(),true)),
            ("$region$carried$loop9_0".to_owned(),("middle".to_owned(),true)),
            ("middle".to_owned(),("shared".to_owned(),false)),
        ]);
        let error=loop_predecessor_origins("carried",5,Type::I32,true,
            &refs,&parents,&HashMap::new()).unwrap_err();
        assert!(error.contains("shared ancestor"),"{error}");
        parents.insert("middle".into(),("shared".into(),true));
        assert_eq!(loop_predecessor_origins("carried",5,Type::I32,true,
            &refs,&parents,&HashMap::new()).unwrap().len(),2);
        parents.insert("root".into(),("earlier_shared".into(),false));
        assert!(loop_predecessor_origins("carried",5,Type::I32,true,
            &refs,&parents,&HashMap::new()).is_err());
        // A cycle cannot establish valid mutable ancestry, even when all
        // recorded edges are mutable. Reject it rather than accepting a
        // partially validated chain at a fixed-point join.
        parents.insert("root".into(),("first".into(),true));
        let error=loop_predecessor_origins("carried",5,Type::I32,true,
            &refs,&parents,&HashMap::new()).unwrap_err();
        assert!(error.contains("cyclic"),"{error}");
        // A shared projected reference may legitimately descend from a
        // mutable source or a shared source, even through several joins.
        refs.get_mut("carried").unwrap().2=false;
        refs.get_mut("$aggregate$carried$loop9_0").unwrap().2=false;
        assert_eq!(loop_predecessor_origins("carried",5,Type::I32,false,
            &refs,&parents,&HashMap::new()).unwrap().len(),2);
        // Erroneous cyclic metadata must not hang convergence.
        parents.insert("root".into(),("first".into(),true));
        assert_eq!(loop_predecessor_origins("carried",5,Type::I32,false,
            &refs,&parents,&HashMap::new()).unwrap().len(),2);
    }

    #[test]
    fn loop_break_origins_do_not_flow_back_to_header() {
        use super::{loop_reference_origin_edges,ReferenceState,Type};
        fn state(origin:usize)->ReferenceState {
            let mut refs=HashMap::new();
            refs.insert("carried".into(),(5,Type::I32,false,origin));
            (refs,HashMap::new(),HashMap::new())
        }
        let incoming=state(11);
        let edges=vec![(false,state(13)),(true,state(17))];
        let joined=loop_reference_origin_edges("carried",5,Type::I32,false,&incoming,None,&edges).unwrap();
        assert_eq!(joined.header.len(),2);
        assert!(joined.header.iter().any(|entry|entry.0==11));
        assert!(joined.header.iter().any(|entry|entry.0==13));
        assert!(!joined.header.iter().any(|entry|entry.0==17));
        assert_eq!(joined.exit.len(),3);
        assert!(joined.exit.iter().any(|entry|entry.0==17));
        let joined=loop_reference_origin_edges("carried",5,Type::I32,false,&incoming,Some(&state(19)),&edges).unwrap();
        assert!(joined.header.iter().any(|entry|entry.0==19));
        assert_eq!(joined.exit.len(),4);
    }

    #[test]
    fn loop_join_retains_synthetic_alternative_parent_and_deduplicates() {
        use super::{loop_predecessor_origins,Type};
        let mut refs=HashMap::new();
        refs.insert("carried".into(),(5,Type::I32,false,11));
        refs.insert("$aggregate$carried$join3_0".into(),(5,Type::I32,false,13));
        refs.insert("$aggregate$carried$join3_1".into(),(5,Type::I32,false,13));
        let mut parents=HashMap::new();
        parents.insert("$region$carried$join3_0".into(),("parent".into(),false));
        parents.insert("$region$carried$join3_1".into(),("parent".into(),false));
        let offsets=HashMap::new();
        let origins=loop_predecessor_origins("carried",5,Type::I32,false,&refs,&parents,&offsets).unwrap();
        assert_eq!(origins.len(),2);
        assert!(origins.contains(&(11,None,None)));
        assert!(origins.contains(&(13,Some(("parent".into(),false)),None)));
        assert!(loop_predecessor_origins("carried",5,Type::I32,true,&refs,&parents,&offsets).is_err());
        // The slot is a stable runtime pointer location, not a provenance
        // alternative. Never join a shadowed or mismatched binding's slot.
        refs.insert("$aggregate$carried$join3_2".into(),(6,Type::I32,false,17));
        assert!(loop_predecessor_origins("carried",5,Type::I32,false,&refs,&parents,&offsets).is_err());
        refs.remove("$aggregate$carried$join3_2");
        refs.insert("carried".into(),(6,Type::I32,false,11));
        assert!(loop_predecessor_origins("carried",5,Type::I32,false,&refs,&parents,&offsets).is_err());
    }

    #[test]
    fn loop_join_rejects_missing_carried_binding_on_each_reachable_edge() {
        use super::{loop_reference_origin_edges,ReferenceState,Type};
        fn state(origin:Option<usize>)->ReferenceState {
            let mut refs=HashMap::new();
            if let Some(origin)=origin {
                refs.insert("carried".into(),(5,Type::I32,false,origin));
            }
            (refs,HashMap::new(),HashMap::new())
        }
        let incoming=state(Some(11));
        let missing=state(None);
        // A dropped reference must not silently lose its loan when an edge
        // merges into the next-iteration header or post-loop continuation.
        assert!(loop_reference_origin_edges("carried",5,Type::I32,false,&missing,None,&[]).is_err());
        assert!(loop_reference_origin_edges("carried",5,Type::I32,false,&incoming,Some(&missing),&[]).is_err());
        assert!(loop_reference_origin_edges("carried",5,Type::I32,false,&incoming,None,&[(false,missing.clone())]).is_err());
        assert!(loop_reference_origin_edges("carried",5,Type::I32,false,&incoming,None,&[(true,missing)]).is_err());
        let valid=loop_reference_origin_edges("carried",5,Type::I32,false,&incoming,None,&[]).unwrap();
        assert_eq!(valid.header.len(),1);
        assert_eq!(valid.exit.len(),1);
    }

    #[test]
    fn loop_join_retains_projected_alternative_offsets_and_checks_predecessor_slots() {
        use super::{loop_reference_origin_edges,ReferenceState,Type};
        fn state(slot:usize, origin:usize)->ReferenceState {
            let mut refs=HashMap::new();
            refs.insert("carried".into(),(slot,Type::I32,false,origin));
            (refs,HashMap::new(),HashMap::new())
        }
        let incoming=state(5,11);
        let mut projected=state(5,13);
        projected.0.insert("$aggregate$carried$join4_0".into(),(5,Type::I32,false,17));
        projected.1.insert("$region$carried$join4_0".into(),("owner".into(),false));
        projected.2.insert("$region$carried$join4_0".into(),8);
        let joined=loop_reference_origin_edges("carried",5,Type::I32,false,&incoming,Some(&projected),&[]).unwrap();
        assert!(joined.header.contains(&(17,Some(("owner".into(),false)),Some(8))));
        assert!(joined.exit.contains(&(17,Some(("owner".into(),false)),Some(8))));
        assert!(loop_reference_origin_edges("carried",5,Type::I32,false,&incoming,Some(&state(6,19)),&[]).is_err());
    }

    #[test]
    fn reassignment_temporary_identity_ignores_unrelated_allocations() {
        fn ids(padding:&str)->Vec<usize> {
            let source=format!("fn main()->i32{{{padding}let x=19;let y=23;let mut r=&x;r=&y;*r}} ");
            let module=super::compile_source(&source).expect("reference transfer compiles");
            module.procedures.iter().find(|p|p.name=="main").unwrap().operations.iter()
                .filter_map(|op|match op{super::Op::Address{id,..}=>Some(*id),_=>None}).collect()
        }
        assert_eq!(ids("let z=1;"),ids("let z=1+2+3;"),
            "reference assignment creation identities depend on unrelated temporaries");
    }

    #[test]
    fn loop_join_identity_survives_alternative_insertion() {
        use super::{retain_loop_join_alternatives,JoinLoanIdentities,Type};
        let identities=JoinLoanIdentities::default();
        let mut refs=HashMap::new();let mut parents=HashMap::new();let mut offsets=HashMap::new();
        let a=(13,Some(("parent".into(),true)),Some(8));
        let b=(17,Some(("other".into(),false)),None);
        retain_loop_join_alternatives(&identities,"r",42,5,Type::I32,false,vec![a.clone(),b.clone()],&mut refs,&mut parents,&mut offsets).unwrap();
        let old=(refs.clone(),parents.clone(),offsets.clone());
        retain_loop_join_alternatives(&identities,"r",42,5,Type::I32,false,vec![(11,None,None),b,a],&mut refs,&mut parents,&mut offsets).unwrap();
        for (key,value) in old.0 {assert_eq!(refs.get(&key),Some(&value),"changed loan {key}");}
        for (key,value) in old.1 {assert_eq!(parents.get(&key),Some(&value),"changed parent {key}");}
        for (key,value) in old.2 {assert_eq!(offsets.get(&key),Some(&value),"changed offset {key}");}
    }

    #[test]
    fn conditional_join_reuses_semantic_tokens_across_replays() {
        use super::{retain_join_alternatives,JoinLoanIdentities,Type};
        let identities=JoinLoanIdentities::default();
        let mut refs=HashMap::new();let mut parents=HashMap::new();let mut offsets=HashMap::new();
        let facts=vec![(13,Some(("parent".into(),true)),Some(8)),
            (13,Some(("parent".into(),false)),Some(8)),
            (13,Some(("parent".into(),true)),None),
            (13,Some(("other".into(),true)),Some(8)),
            (13,Some(("parent".into(),true)),Some(16))];
        for site in ["join42_","conditional43_"] {
            retain_join_alternatives(&identities,"r",site,5,Type::I32,false,facts.clone(),&mut refs,&mut parents,&mut offsets).unwrap();
            let original=(refs.clone(),parents.clone(),offsets.clone());
            let mut reversed=facts.clone();reversed.reverse();reversed.push(facts[0].clone());
            let replay=identities.clone();
            retain_join_alternatives(&replay,"r",site,5,Type::I32,false,reversed,&mut refs,&mut parents,&mut offsets).unwrap();
            assert_eq!(original,(refs.clone(),parents.clone(),offsets.clone()));
            assert_eq!(refs.keys().filter(|k|k.starts_with(&format!("$aggregate$r${site}"))).count(),5);
            retain_join_alternatives(&replay,"r",site,5,Type::I32,false,vec![(11,None,None)],&mut refs,&mut parents,&mut offsets).unwrap();
            retain_join_alternatives(&replay,"r",site,5,Type::I32,false,facts.clone(),&mut refs,&mut parents,&mut offsets).unwrap();
            assert_eq!(original,(refs.clone(),parents.clone(),offsets.clone()));
        }
        // A synthetic parent is an opaque interned fact component, not a
        // recursively expanded identity string. Distinct parents stay distinct.
        let a=identities.identity((13,Some(("$region$r$join42_0".into(),true)),None));
        let b=identities.identity((13,Some(("$region$r$join42_1".into(),true)),None));
        assert_ne!(a,b);
        assert_eq!(a,identities.clone().identity((13,Some(("$region$r$join42_0".into(),true)),None)));
    }

    #[test]
    fn nested_loop_join_keeps_each_projected_origin_offset() {
        use super::{loop_predecessor_origins,retain_loop_join_alternatives,JoinLoanIdentities,Type};
        let identities=JoinLoanIdentities::default();
        let mut refs=HashMap::new();
        let mut parents=HashMap::new();
        let mut offsets=HashMap::new();
        refs.insert("carried".into(),(5,Type::I32,false,11));
        let alternatives=vec![
            (11,None,Some(0)),
            (13,Some(("parent".into(),false)),Some(8)),
            (17,Some(("other".into(),false)),None),
        ];
        retain_loop_join_alternatives(
            &identities,"carried",42,5,Type::I32,false,alternatives,
            &mut refs,&mut parents,&mut offsets,
        ).unwrap();
        assert_eq!(offsets.get("$aggregate$carried$loop42_1"),Some(&8));
        assert_eq!(offsets.get("$region$carried$loop42_1"),Some(&8));
        assert!(!offsets.contains_key("$aggregate$carried$loop42_2"));
        let next=loop_predecessor_origins("carried",5,Type::I32,false,&refs,&parents,&offsets).unwrap();
        assert!(next.contains(&(13,Some(("parent".into(),false)),Some(8))));
        assert!(next.contains(&(17,Some(("other".into(),false)),None)));
        // An enclosing join must preserve the same offsets once more.
        let mut outer_refs=HashMap::new();
        outer_refs.insert("carried".into(),(5,Type::I32,false,11));
        let mut outer_parents=HashMap::new();
        let mut outer_offsets=HashMap::new();
        retain_loop_join_alternatives(&identities,"carried",43,5,Type::I32,false,next,
            &mut outer_refs,&mut outer_parents,&mut outer_offsets).unwrap();
        let nested=loop_predecessor_origins("carried",5,Type::I32,false,
            &outer_refs,&outer_parents,&outer_offsets).unwrap();
        assert!(nested.contains(&(13,Some(("parent".into(),false)),Some(8))));
    }

    #[test]
    fn loop_replacement_removes_only_obsolete_same_edge_origins() {
        use super::{loop_predecessor_origins,retain_loop_join_alternatives,JoinLoanIdentities,Type};
        let identities=JoinLoanIdentities::default();
        let mut refs=HashMap::from([("carried".into(),(5,Type::I32,false,11))]);
        let mut parents=HashMap::new();
        let mut offsets=HashMap::new();
        // A separate loop join must remain intact when loop 42 converges.
        refs.insert("$aggregate$carried$loop43_0".into(),(5,Type::I32,false,31));
        offsets.insert("$aggregate$carried$loop43_0".into(),24);
        retain_loop_join_alternatives(&identities,"carried",42,5,Type::I32,false,vec![
            (13,Some(("old_parent".into(),false)),Some(8)),
            (17,Some(("other_parent".into(),false)),Some(16)),
        ],&mut refs,&mut parents,&mut offsets).unwrap();
        // A new fixed-point pass replaces the former two alternatives with
        // just one. Neither its deleted parent nor its offset may remain.
        retain_loop_join_alternatives(&identities,"carried",42,5,Type::I32,false,vec![
            (19,Some(("new_parent".into(),false)),Some(4)),
        ],&mut refs,&mut parents,&mut offsets).unwrap();
        assert!(!refs.contains_key("$aggregate$carried$loop42_1"));
        assert!(!parents.contains_key("$region$carried$loop42_1"));
        assert!(!offsets.contains_key("$aggregate$carried$loop42_1"));
        assert!(!offsets.contains_key("$region$carried$loop42_1"));
        let token=identities.identity((19,Some(("new_parent".into(),false)),Some(4)));
        assert_eq!(parents.get(&format!("$region$carried$loop42_{token}")),
            Some(&("new_parent".into(),false)));
        assert_eq!(offsets.get(&format!("$aggregate$carried$loop42_{token}")),Some(&4));
        assert!(!refs.contains_key("$aggregate$carried$loop42_0"));
        assert!(!parents.contains_key("$region$carried$loop42_0"));
        assert!(!offsets.contains_key("$aggregate$carried$loop42_0"));
        assert_eq!(offsets.get("$aggregate$carried$loop43_0"),Some(&24));
        let origins=loop_predecessor_origins("carried",5,Type::I32,false,
            &refs,&parents,&offsets).unwrap();
        assert!(origins.contains(&(19,Some(("new_parent".into(),false)),Some(4))));
        assert!(!origins.iter().any(|entry|entry.0==13||entry.0==17));
        assert!(origins.iter().any(|entry|entry.0==31));
    }

    #[test]
    fn replacement_signature_loan_clears_stale_projection_metadata() {
        use super::{write_loan_alternative,loop_predecessor_origins,Type};
        let mut refs=HashMap::from([("r".into(),(5,Type::I32,true,11))]);
        let mut parents=HashMap::new();
        let mut offsets=HashMap::new();
        let key="$aggregate$r$source7_0";
        let region="$region$r$source7_0";
        write_loan_alternative(key.into(),region.into(),5,Type::I32,true,13,
            Some(("old".into(),true)),Some(8),&mut refs,&mut parents,&mut offsets);
        write_loan_alternative(key.into(),region.into(),5,Type::I32,true,19,
            None,None,&mut refs,&mut parents,&mut offsets);
        assert!(!parents.contains_key(region));
        assert!(!offsets.contains_key(key));
        assert!(!offsets.contains_key(region));
        assert_eq!(loop_predecessor_origins("r",5,Type::I32,true,&refs,&parents,&offsets).unwrap(),
            vec![(11,None,None),(19,None,None)]);
    }

    #[test]
    fn loop_predecessor_origins_have_stable_canonical_order() {
        use super::{loop_predecessor_origins,Type};
        // Insertion order varies between predecessor states, but an outer
        // join must always see identical ordered alternatives and offsets.
        let mut expected=None;
        for reverse in [false,true] {
            let mut refs=HashMap::new();
            refs.insert("carried".to_owned(),(5,Type::I32,false,11));
            let mut variants=vec![("a",31,24),("z",13,8),("m",19,16)];
            if reverse {variants.reverse();}
            let mut offsets=HashMap::new();
            for (suffix,origin,offset) in variants {
                let key=format!("$aggregate$carried${suffix}");
                refs.insert(key.clone(),(5,Type::I32,false,origin));
                offsets.insert(key,offset);
            }
            let actual=loop_predecessor_origins("carried",5,Type::I32,false,
                &refs,&HashMap::new(),&offsets).unwrap();
            assert_eq!(actual,vec![(11,None,None),(13,None,Some(8)),
                (19,None,Some(16)),(31,None,Some(24))]);
            if let Some(previous)=&expected {assert_eq!(&actual,previous);}
            expected=Some(actual);
        }
    }

    #[test]
    fn loop_alias_assignment_replaces_current_path_origins() {
        use super::transfer_loop_alias_origins;
        let mut aliases=HashMap::new();
        let local=HashSet::from(["selected".to_owned()]);
        aliases.insert("selected".to_owned(),HashSet::from(["old".to_owned()]));
        transfer_loop_alias_origins("selected",HashSet::from(["new".to_owned()]),&local,&mut aliases);
        assert_eq!(aliases["selected"],HashSet::from(["new".to_owned()]));
        // An assignment whose source cannot be resolved still replaces a
        // loop-local alias rather than silently retaining its old referent.
        transfer_loop_alias_origins("selected",HashSet::new(),&local,&mut aliases);
        assert!(aliases["selected"].is_empty());

        let outer=HashSet::new();
        transfer_loop_alias_origins("carried",HashSet::from(["next".to_owned()]),&outer,&mut aliases);
        assert_eq!(aliases["carried"],HashSet::from(["next".to_owned()]));
        transfer_loop_alias_origins("carried",HashSet::from(["last".to_owned()]),&outer,&mut aliases);
        assert_eq!(aliases["carried"],HashSet::from(["last".to_owned()]));
    }

    #[test]
    fn reference_reassignment_forwards_projection_offsets_and_parent_loans() {
        use super::{reference_assignment_source_alternatives,Type};
        let mut refs=HashMap::new();
        refs.insert("source".into(),(9,Type::I32,false,11));
        refs.insert("$aggregate$source$join2_0".into(),(9,Type::I32,false,17));
        refs.insert("$aggregate$source$join2_1".into(),(9,Type::I32,false,23));
        let mut parents=HashMap::new();
        parents.insert("$region$source$join2_0".into(),("first_parent".into(),false));
        parents.insert("$region$source$join2_1".into(),("second_parent".into(),false));
        let mut offsets=HashMap::new();
        offsets.insert("$aggregate$source$join2_0".into(),8);
        offsets.insert("$region$source$join2_0".into(),8);
        offsets.insert("$aggregate$source$join2_1".into(),16);
        offsets.insert("$region$source$join2_1".into(),16);
        let alternatives=reference_assignment_source_alternatives(
            "source",9,Type::I32,false,&refs,&parents,&offsets).unwrap();
        assert_eq!(alternatives,vec![
            (17,Some(("first_parent".into(),false)),Some(8)),
            (23,Some(("second_parent".into(),false)),Some(16)),
        ]);
        offsets.insert("$region$source$join2_1".into(),24);
        assert!(reference_assignment_source_alternatives(
            "source",9,Type::I32,false,&refs,&parents,&offsets)
            .unwrap_err().contains("offset mismatch"));
        offsets.insert("$region$source$join2_1".into(),16);
        assert!(reference_assignment_source_alternatives(
            "source",99,Type::I32,false,&refs,&parents,&offsets)
            .unwrap_err().contains("storage slot mismatch"));
    }

    #[test]
    fn ownership_domain_exhaustive_join_laws_and_transfer_monotonicity() {
        use super::{OwnerStatus as S,OwnershipState as O};
        let atoms=[S::Uninitialized,S::Available,S::Moved,S::Destroyed];
        let states:Vec<O>=(0..16).map(|mask|O(atoms.iter().enumerate()
            .filter_map(|(i,atom)|if mask&(1<<i)!=0{Some(*atom)}else{None}).collect())).collect();
        assert_eq!(states.len(),16);
        assert!(states[0].0.is_empty());
        assert!(states[2].definitely_available());
        let mut maximum_growth=states[0].clone();
        for atom in atoms { maximum_growth=maximum_growth.join(&O::exact(atom)); }
        assert_eq!(maximum_growth.0.len(),4);
        for a in &states {for b in &states {
            assert_eq!(a.join(b),b.join(a));
            assert_eq!(a.join(a),*a);
            assert!(a.leq(&a.join(b)) && b.leq(&a.join(b)));
            for c in &states {
                assert_eq!(a.join(&b.join(c)),a.join(b).join(c));
                if a.leq(b) {
                    assert!(a.transfer(S::Available,S::Moved).leq(&b.transfer(S::Available,S::Moved)));
                    assert!(a.transfer(S::Available,S::Destroyed).leq(&b.transfer(S::Available,S::Destroyed)));
                }
            }
        }}
    }

    #[test]
    fn conditional_box_drop_exactly_once_ir_trace() {
        use super::Op;
        use std::collections::{HashMap,HashSet};
        // Execute the actual lowered ownership operations with instrumented
        // allocation identities. Unlike a process exit code, this verifies
        // that every executed allocation is freed exactly once on each path.
        fn trace(source:&str,parameters:&[i64])->(usize,usize) {
            let module=super::compile_source(source).unwrap();
            let code=&module.procedures.iter().find(|p|p.name=="run").unwrap().operations;
            let labels:HashMap<_,_>=code.iter().enumerate().filter_map(|(i,op)|
                if let Op::Label{label}=op{Some((*label,i))}else{None}).collect();
            let mut slots=HashMap::<usize,i64>::new();
            let mut live=HashSet::<i64>::new();
            let (mut allocations,mut frees,mut pc)=(0,0,0);
            let mut ticks=0;
            while pc<code.len(){
                ticks+=1;assert!(ticks<5000,"nonterminating instrumented trace");
                match &code[pc] {
                    Op::Parameter{id,index}=>{slots.insert(*id,parameters[*index]);},
                    Op::Constant{id,value}=>{slots.insert(*id,i64::from(*value));},
                    Op::Copy{id,value}=>{let n=slots[value];slots.insert(*id,n);},
                    Op::HeapAlloc{id,..}=>{
                        allocations+=1;
                        let pointer=1000+allocations as i64;
                        assert!(live.insert(pointer));slots.insert(*id,pointer);
                    },
                    Op::HeapFree{pointer,..}=>{
                        let address=slots[pointer];
                        assert!(live.remove(&address),"double free or unknown heap owner {address}");
                        frees+=1;
                    },
                    Op::BranchFalse{value,label} if slots[value]==0=>{pc=labels[label];},
                    Op::Jump{label}=>{pc=labels[label];},
                    Op::Return{..}=>break,
                    Op::HeapStore{..}|Op::BranchFalse{..}|Op::Label{..}=>{},
                    other=>panic!("unexpected instruction in Box accounting test: {other:?}"),
                }
                pc+=1;
            }
            assert!(live.is_empty(),"leaked heap allocations: {live:?}");
            (allocations,frees)
        }
        let single="fn run(flag:bool)->i32{let a=Box::new(19i32);let b=Box::new(23i32);if flag{drop(a);}else{}42}";
        for flag in [0,1]{assert_eq!(trace(single,&[flag]),(2,2));}
        let nested="fn run(a:bool,b:bool)->i32{let x=Box::new(19i32);let y=Box::new(23i32);if a{if b{drop(x);}else{}}else{}42}";
        for a in [0,1]{for b in [0,1]{assert_eq!(trace(nested,&[a,b]),(2,2));}}
        let independent="fn run(a:bool,b:bool)->i32{let x=Box::new(19i32);let y=Box::new(23i32);if a{drop(x);}else{}if b{drop(y);}else{}42}";
        for a in [0,1]{for b in [0,1]{assert_eq!(trace(independent,&[a,b]),(2,2));}}
        let reassigned="fn run(flag:bool)->i32{let mut x=Box::new(19i32);if flag{drop(x);}else{}x=Box::new(42i32);42}";
        for flag in [0,1]{assert_eq!(trace(reassigned,&[flag]),(2,2));}
        let replaced_in_branch="fn run(flag:bool)->i32{let mut x=Box::new(19i32);if flag{drop(x);}else{x=Box::new(42i32);}42}";
        assert_eq!(trace(replaced_in_branch,&[0]),(2,2));
        assert_eq!(trace(replaced_in_branch,&[1]),(1,1));
        let both="fn run(flag:bool)->i32{let x=Box::new(42i32);if flag{drop(x);}else{drop(x);}42}";
        for flag in [0,1]{assert_eq!(trace(both,&[flag]),(1,1));}
        let early="fn run(flag:bool)->i32{let x=Box::new(19i32);let y=Box::new(23i32);if flag{drop(x);return 42;}else{}42}";
        for flag in [0,1]{assert_eq!(trace(early,&[flag]),(2,2));}

    }

    #[test]
    fn loop_local_conditional_box_consumption_and_cleanup() {
        // The Box is created anew each iteration. Its drop flag must govern
        // destruction on both arms, including the path that leaves the loop.
        let valid="fn main()->i32{let mut n=0;while n<2{let b=Box::new(19i32);if n==0{drop(b);}else{}n+=1;}42}";
        assert!(super::compile_source(valid).is_ok(),"loop-local conditional consumption: {:?}",super::compile_source(valid).err());
        let invalid="fn main()->i32{let mut n=0;while n<2{let b=Box::new(19i32);if n==0{drop(b);}else{}let x=*b;n+=1;}42}";
        assert!(super::compile_source(invalid).is_err(),"a potentially destroyed loop-local Box cannot be used");
    }

    #[test]
    fn conditional_box_ownership_in_loop_requires_path_join() {
        let invalid="fn main()->i32{let mut n=0;while n<1{let b=Box::new(19i32);if n==0{drop(b);}else{}n+=1;let value=*b;}42}";
        let error=super::compile_source(invalid).unwrap_err();
        assert!(error.contains("conditionally consumed Box"),"{error}");
    }

    #[test]
    fn conditional_box_drop_preserves_path_specific_ownership() {
        let valid = "fn run(flag:bool)->i32{let b=Box::new(42i32);if flag {drop(b);}else{}42} fn main()->i32{run(true)}";
        assert!(super::compile_source(valid).is_ok(), "valid single-arm Box consumption should compile");
        let invalid = "fn run(flag:bool)->i32{let b=Box::new(42i32);if flag {drop(b);}else{}*b} fn main()->i32{run(true)}";
        assert!(super::compile_source(invalid).is_err(), "possibly consumed Box cannot be dereferenced");
    }

    #[test]
    fn conditional_box_ownership_status_preserves_moved_alternative() {
        use super::{box_ownership_join,OwnerStatus as S,Type};
        use std::collections::HashMap;
        let initial=HashMap::from([("owner".to_string(),Some((1,Type::I32,true)))]);
        let moved=HashMap::from([("owner".to_string(),None)]);
        let certain=std::collections::HashSet::new();
        let uncertain=std::collections::HashSet::from(["owner".to_string()]);
        let joined=box_ownership_join(&initial,&[(false,&initial,&certain),(false,&moved,&certain)]);
        assert!(joined["owner"].0.contains(&S::Moved));
        assert!(joined["owner"].0.contains(&S::Available));
        assert!(!joined["owner"].definitely_available());
        assert_eq!(box_ownership_join(&initial,&[(false,&moved,&certain),(false,&initial,&certain)]),joined);
        assert_eq!(box_ownership_join(&initial,&[(true,&moved,&certain),(false,&initial,&certain)])["owner"].0.len(),1);
        assert!(box_ownership_join(&initial,&[(true,&moved,&certain),(false,&initial,&certain)])["owner"].definitely_available());
        assert_eq!(box_ownership_join(&initial,&[(false,&initial,&uncertain)]),joined);
        assert!(box_ownership_join(&initial,&[(true,&initial,&uncertain),(false,&initial,&certain)])["owner"].definitely_available());
    }

    #[test]
    fn provenance_fact_growth_is_strict_and_order_independent() {
        use super::ProvenanceFacts;
        let mut state=ProvenanceFacts::default();
        // A fixed universe with 256 distinct correlated facts has height 257.
        for i in 0..256 {
            let old=state.clone();
            state.extend([(i,Some((format!("parent{}",i%3),true)),Some(i*4))]);
            assert!(state.grows_from(&old).unwrap());
            assert!(old.grows_from(&state).is_err());
        }
        let old=state.clone();
        state.extend(old.0.iter().rev().cloned());
        assert!(!state.grows_from(&old).unwrap());
        let mut reverse=ProvenanceFacts::default();
        reverse.extend(old.0.iter().rev().cloned());
        assert_eq!(state,reverse);
        // A range-free reservation and a field-specific fact are distinct.
        state.extend([(0,Some(("parent0".into(),true)),None)]);
        assert!(state.grows_from(&old).unwrap());
    }

    #[test]
    fn provenance_domain_join_laws_with_parent_offsets_and_reservations() {
        use super::ProvenanceFacts;
        let facts=[
            (11,None,None),
            (11,Some(("owner_a".to_owned(),true)),Some(8)),
            (11,Some(("owner_b".to_owned(),false)),Some(16)),
            (13,Some(("$region$parent".to_owned(),true)),None),
            (17,Some(("$region$cycle".to_owned(),false)),Some(0)),
        ];
        // Bounded exhaustive combinations also model distinct heap owners,
        // projected fields, ancestry and a whole-origin lifetime reservation.
        let states:Vec<ProvenanceFacts>=(0..(1<<facts.len()))
            .map(|mask|{
                let mut state=ProvenanceFacts::default();
                state.extend(facts.iter().enumerate().filter_map(|(i,f)|
                    (mask&(1<<i)!=0).then(||f.clone())));
                state
            }).collect();
        for a in &states {
            for b in &states {
                let mut ab=a.clone();let new_ab=ab.join_assign(b);
                let mut ba=b.clone();ba.join_assign(a);
                assert_eq!(new_ab,ab.0.difference(&a.0).count());
                assert!(a.leq(&ab) && b.leq(&ab));
                assert_eq!(ab,ba,"join must be commutative");
                assert!(ab.0.is_superset(&a.0)&&ab.0.is_superset(&b.0));
                assert!(!ab.grows_from(&ab).unwrap(),"join must be idempotent");
                for c in &states {
                    let mut left=ab.clone();left.extend(c.0.iter().cloned());
                    let mut bc=b.clone();bc.extend(c.0.iter().cloned());
                    let mut right=a.clone();right.extend(bc.0.iter().cloned());
                    assert_eq!(left,right,"join must be associative");
                }
            }
        }
    }

    #[test]
    fn loop_join_transfer_monotone_for_finite_parent_alternatives() {
        use super::{JoinLoanIdentities,ProvenanceFacts,Type,
            loop_predecessor_origins,retain_loop_join_alternatives};
        let facts=[
            (13,Some(("parent_a".to_string(),true)),Some(8)),
            (17,Some(("parent_b".to_string(),false)),None),
            (19,Some(("parent_c".to_string(),true)),Some(16)),
        ];
        let mut outputs=Vec::new();
        let identities=JoinLoanIdentities::default();
        for mask in 0..(1<<facts.len()) {
            let mut refs=HashMap::from([("carried".to_string(),(5,Type::I32,false,11))]);
            let mut parents=HashMap::new();
            let mut offsets=HashMap::new();
            let selections=facts.iter().enumerate().filter_map(|(i,f)|
                (mask&(1<<i)!=0).then(||f.clone())).collect();
            retain_loop_join_alternatives(&identities,"carried",22,5,Type::I32,false,
                selections,&mut refs,&mut parents,&mut offsets).unwrap();
            let received=loop_predecessor_origins("carried",5,Type::I32,false,
                &refs,&parents,&offsets).unwrap();
            let mut output=ProvenanceFacts::default();
            output.extend(received);
            outputs.push(output);
        }
        for small in 0usize..(1<<facts.len()) {
            for large in 0usize..(1<<facts.len()) {
                if small & !large == 0 {
                    assert!(outputs[small].leq(&outputs[large]),
                        "loop transfer failed monotonicity for {small:b} <= {large:b}");
                }
            }
        }
        assert_eq!(identities.0.borrow().len(),facts.len(),
            "repeated semantic alternatives allocated extra join identities");
    }

    #[test]
    fn nested_loop_provenance_replay_measurement() {
        use super::{compile_source,LOOP_REPLAY_PASSES};
        let source=r#"fn run()->i32 {
            let a=7i32;let b=19i32;let c=42i32;
            let mut first=&a;let mut second=&b;let mut i=0i32;
            while i<2 {let mut j=0i32;while j<1 {first=second;second=&c;j+=1;}i+=1;}
            *first
        } fn main()->i32 {run()}"#;
        let mut counts=Vec::new();
        for _ in 0..3 {
            LOOP_REPLAY_PASSES.with(|p|p.set(0));
            let start=std::time::Instant::now();
            compile_source(source).unwrap();
            let count=LOOP_REPLAY_PASSES.with(|p|p.get());
            eprintln!("nested loop lowering: {count} replay passes (including nested passes), {:?}",start.elapsed());
            counts.push(count);
        }
        assert!(counts[0]>2);
        assert!(counts.iter().all(|count|*count==counts[0]));
    }

    #[test]
    fn conditional_join_canonicalizes_equivalent_predecessor_orders() {
        use super::{conditional_reference_join_origins,ReferenceState,Type};
        fn state(origin:usize,parent:&str,offset:usize)->ReferenceState {
            (HashMap::from([("carried".into(),(5,Type::I32,false,origin))]),
             HashMap::from([("carried".into(),(parent.into(),false))]),
             HashMap::from([("carried".into(),offset)]))
        }
        let a=state(11,"a",0);let b=state(19,"b",8);let c=state(13,"c",16);
        let join=|states:Vec<ReferenceState>|conditional_reference_join_origins(
            "carried",5,Type::I32,false,&states.into_iter().map(|s|(false,Some(s))).collect::<Vec<_>>()).unwrap();
        assert_eq!(join(vec![a.clone(),b.clone(),c.clone()]),join(vec![a,c,b.clone(),b]));
    }

    #[test]
    fn conditional_join_preserves_nested_projection_parent_and_offset() {
        use super::{conditional_reference_join_origins,Type};
        let mut first_refs=HashMap::new();
        let mut first_parents=HashMap::new();
        let mut first_offsets=HashMap::new();
        first_refs.insert("carried".into(),(5,Type::I32,false,11));
        first_refs.insert("$aggregate$carried$loop8_0".into(),(5,Type::I32,false,23));
        first_parents.insert("$region$carried$loop8_0".into(),("field_parent".into(),false));
        first_offsets.insert("$aggregate$carried$loop8_0".into(),16);
        first_offsets.insert("$region$carried$loop8_0".into(),16);
        let first=(first_refs,first_parents,first_offsets);
        let mut second_refs=HashMap::new();
        second_refs.insert("carried".into(),(5,Type::I32,false,37));
        let second=(second_refs,HashMap::new(),HashMap::new());
        let joined=conditional_reference_join_origins("carried",5,Type::I32,false,
            &[(false,Some(first.clone())),(false,Some(second.clone()))]).unwrap();
        assert_eq!(joined,vec![(11,None,None),(23,Some(("field_parent".into(),false)),Some(16)),(37,None,None)]);
        let only_first=conditional_reference_join_origins("carried",5,Type::I32,false,
            &[(false,Some(first)),(true,Some(second))]).unwrap();
        assert_eq!(only_first.len(),2);
        assert!(!only_first.iter().any(|origin|origin.0==37));
        let mut invalid_refs=HashMap::new();
        invalid_refs.insert("carried".into(),(99,Type::I32,false,1));
        assert!(conditional_reference_join_origins("carried",5,Type::I32,false,
            &[(false,Some((invalid_refs,HashMap::new(),HashMap::new())))])
            .unwrap_err().contains("storage slot mismatch"));
    }

    #[test]
    fn loop_join_rejects_conflicting_projected_offsets() {
        use super::{loop_predecessor_origins,Type};
        let mut refs=HashMap::new();
        let parents=HashMap::new();
        let mut offsets=HashMap::new();
        refs.insert("carried".into(),(5,Type::I32,false,11));
        refs.insert("$aggregate$carried$join0".into(),(5,Type::I32,false,13));
        offsets.insert("$aggregate$carried$join0".into(),8);
        offsets.insert("$region$carried$join0".into(),16);
        let error=loop_predecessor_origins("carried",5,Type::I32,false,&refs,&parents,&offsets).unwrap_err();
        assert!(error.contains("offset mismatch"),"{error}");
        offsets.insert("$region$carried$join0".into(),8);
        assert!(loop_predecessor_origins("carried",5,Type::I32,false,&refs,&parents,&offsets).unwrap()
            .contains(&(13,None,Some(8))));
        offsets.remove("$aggregate$carried$join0");
        assert!(loop_predecessor_origins("carried",5,Type::I32,false,&refs,&parents,&offsets).unwrap()
            .contains(&(13,None,Some(8))));
    }

    #[test]
    fn backedge_synthetic_parent_keeps_owner_and_sibling_loans_live() {
        let parents=HashMap::from([
            ("carried".into(),("$region$selected$0".into(),true)),
            ("$region$selected$0".into(),("first".into(),true)),
            ("$region$selected$1".into(),("second".into(),true)),
        ]);
        let live=loop_carried_origin_closure(HashSet::from(["carried".into()]),&parents);
        for name in ["selected","first","second"] {
            assert!(live.contains(name),"lost synthetic parent owner or alternative: {name}");
        }
    }

    #[test]
    fn backedge_origins_converge_through_multiple_parent_loans() {
        let mut parents=HashMap::new();
        parents.insert("third".into(),("second".into(),true));
        parents.insert("second".into(),("first".into(),true));
        parents.insert("first".into(),("owner".into(),true));
        parents.insert("$region$joined$0".into(),("third".into(),true));
        parents.insert("$region$joined$1".into(),("other".into(),true));
        let roots=loop_carried_origin_closure(HashSet::from(["joined".into()]),&parents);
        for name in ["joined","third","second","first","owner","other"] {
            assert!(roots.contains(name),"missing loop-carried origin {name}");
        }
        // A cyclic internal reborrow graph must converge, not loop forever.
        parents.insert("owner".into(),("first".into(),true));
        assert_eq!(loop_carried_origin_closure(roots.clone(),&parents),roots);
    }


    #[test]
    fn loop_local_aliases_preserve_header_origins_across_continue() {
        let body=vec![
            Stmt::Let("first".into(),None,Expr::Name("outer_ref".into())),
            Stmt::Let("second".into(),None,Expr::If(
                Box::new(Expr::Name("choice".into())),
                Box::new(Expr::Name("first".into())),
                Box::new(Expr::Name("other_ref".into())))),
            Stmt::Expr(Expr::Deref("second".into())),
            Stmt::Continue,
        ];
        let edges=loan_loop_edges(&body);
        assert!(edges.continues.contains("outer_ref"));
        assert!(edges.continues.contains("other_ref"));
        assert!(edges.continues.contains("choice"));
        assert!(!edges.continues.contains("first"));
        assert!(!edges.continues.contains("second"));
    }

    #[test]
    fn loop_terminal_compound_alias_read_tracks_outer_origin() {
        // Compound expressions are handled by the generic statement branch;
        // their local aliases still represent loans of the outer bindings.
        let body=vec![
            Stmt::Let("selected".into(),None,Expr::Name("outer_ref".into())),
            Stmt::Compound(Expr::Deref("selected".into()),'+',Expr::Name("delta".into())),
            Stmt::Continue,
        ];
        let edges=loan_loop_edges(&body);
        assert!(edges.continues.contains("outer_ref"));
        assert!(edges.continues.contains("delta"));
        assert!(!edges.continues.contains("selected"));
    }

    #[test]
    fn loop_local_reassignment_keeps_all_possible_origins() {
        let body=vec![
            Stmt::LetMut("alias".into(),None,Expr::Name("first_ref".into())),
            Stmt::If(Expr::Name("choice".into()),
                vec![Stmt::Assign("alias".into(),Expr::Name("second_ref".into()))],
                vec![]),
            Stmt::Expr(Expr::Deref("alias".into())),
            Stmt::Continue,
        ];
        let reads=loan_loop_edges(&body).continues;
        assert!(reads.contains("first_ref"));
        assert!(reads.contains("second_ref"));
        assert!(!reads.contains("alias"));
    }

    #[test]
    fn loop_header_reference_reassignment_preserves_both_predecessors() {
        let body=vec![
            Stmt::If(Expr::Name("select".into()),
                vec![Stmt::Assign("carried".into(),Expr::Name("alternate".into()))],
                vec![]),
            Stmt::Expr(Expr::Deref("carried".into())),
            Stmt::Continue,
        ];
        let reads=loan_loop_edges(&body).continues;
        assert!(reads.contains("carried"),"lost pre-loop origin");
        assert!(reads.contains("alternate"),"lost assigned origin");
        assert!(reads.contains("select"));
    }

    #[test]
    fn loop_value_fixed_point_carries_chain_through_continue_not_break() {
        // An earlier iteration makes `source` point at `remote`; a later
        // iteration copies it into `carried` and reads it on a continue.
        let body=vec![
            Stmt::If(Expr::Name("first_iteration".into()),
                vec![Stmt::Assign("source".into(),Expr::Name("remote".into())),Stmt::Continue],
                vec![]),
            Stmt::Assign("carried".into(),Expr::Name("source".into())),
            Stmt::Expr(Expr::Deref("carried".into())),
            Stmt::Continue,
        ];
        let edges=loan_loop_edges(&body);
        assert!(edges.continues.contains("remote"),"lost transferred remote origin");
        assert!(edges.continues.contains("source"),"lost pre-loop source origin");
        // A break-only assignment must not transfer an origin to a later
        // loop iteration.
        let break_body=vec![
            Stmt::If(Expr::Name("choose_break".into()),
                vec![Stmt::Assign("source".into(),Expr::Name("exit_only".into())),Stmt::Break],
                vec![]),
            Stmt::Assign("carried".into(),Expr::Name("source".into())),
            Stmt::Expr(Expr::Deref("carried".into())),
            Stmt::Continue,
        ];
        let break_edges=loan_loop_edges(&break_body);
        assert!(!break_edges.continues.contains("exit_only"));
        assert!(break_edges.exits.contains("exit_only"));
    }

    #[test]
    fn loop_local_shadow_does_not_extend_outer_loan() {
        let body=vec![
            Stmt::Let("outer_ref".into(),None,Expr::Name("unrelated".into())),
            Stmt::Expr(Expr::Deref("outer_ref".into())),
            Stmt::Continue,
        ];
        let edges=loan_loop_edges(&body);
        assert!(!edges.header_reads().contains("outer_ref"));
        assert!(edges.continues.contains("unrelated"));

        // The initializer observes the *old* binding before shadowing it.
        let initializer=vec![
            Stmt::Let("outer_ref".into(),None,Expr::Deref("outer_ref".into())),
            Stmt::Expr(Expr::Name("outer_ref".into())),
        ];
        assert!(loan_loop_edges(&initializer).fallthrough.contains("outer_ref"));
    }

    #[test]
    fn conditional_shadowing_is_path_local() {
        let body=vec![
            Stmt::If(Expr::Name("condition".into()),
                vec![Stmt::Let("outer_ref".into(),None,Expr::Name("replacement".into())),
                     Stmt::Expr(Expr::Deref("outer_ref".into())),Stmt::Continue],
                vec![Stmt::Expr(Expr::Deref("outer_ref".into())),Stmt::Break]),
            Stmt::Expr(Expr::Deref("outer_ref".into())),
        ];
        let edges=loan_loop_edges(&body);
        assert!(!edges.continues.contains("outer_ref"));
        assert!(edges.exits.contains("outer_ref"));
        assert!(edges.continues.contains("replacement"));
        assert!(!edges.fallthrough.contains("outer_ref"));
    }

    #[test]
    fn exit_and_backedge_references_remain_separate_but_protected() {
        let body=vec![Stmt::If(Expr::Name("condition".into()),
            vec![Stmt::Expr(Expr::Deref("exit_ref".into())),Stmt::Break],
            vec![Stmt::If(Expr::Name("skip".into()),
                vec![Stmt::Expr(Expr::Deref("continue_ref".into())),Stmt::Continue],
                vec![Stmt::Expr(Expr::Deref("fallthrough_ref".into()))])]),
            Stmt::Expr(Expr::Name("after_if".into()))];
        let edges=loan_loop_edges(&body);
        assert!(edges.exits.contains("exit_ref"));
        assert!(!edges.continues.contains("exit_ref"));
        assert!(!edges.fallthrough.contains("exit_ref"));
        assert!(edges.continues.contains("continue_ref"));
        assert!(!edges.fallthrough.contains("continue_ref"));
        assert!(edges.fallthrough.contains("fallthrough_ref"));
        assert!(!edges.continues.contains("after_if"));
        assert!(!edges.exits.contains("after_if"));
        assert!(edges.fallthrough.contains("after_if"));
        let header=edges.header_reads();
        for name in ["exit_ref","continue_ref","fallthrough_ref","condition","skip"] {
            assert!(header.contains(name),"missing protected loan origin {name}");
        }
    }
}

#[cfg(test)]
mod branch_loan_effect_tests {
    use super::{loan_branch_effects, Expr, Stmt};

    #[test]
    fn nested_termination_keeps_only_reachable_branch_origins() {
        let nested=Stmt::If(Expr::Bool(true),
            vec![Stmt::Return(Some(Expr::Name("left".into())))],
            vec![Stmt::Return(Some(Expr::Name("right".into())))],
        );
        let effects=loan_branch_effects(&[
            Stmt::Let("selected".into(),None,Expr::Name("parent".into())),
            nested,
            Stmt::Expr(Expr::Name("unreachable".into())),
        ]);
        assert!(!effects.reaches_continuation);
        for name in ["parent","left","right"] {
            assert!(effects.reads.contains(name),"missing reachable origin {name}");
        }
        assert!(!effects.reads.contains("selected"));
        assert!(!effects.reads.contains("unreachable"));

        let mixed=loan_branch_effects(&[Stmt::If(Expr::Bool(true),
            vec![Stmt::Return(Some(Expr::Name("left".into())))],
            vec![Stmt::Expr(Expr::Name("right".into()))],
        )]);
        assert!(mixed.reaches_continuation);
    }
}

#[cfg(test)]
mod replay_storage_identity_regression {
    #[test]
    fn conditional_arm_reference_identity_independent_of_temporary_order() {
        fn chosen_pointer(prefix:&str)->usize {
            let source=format!("fn main()->i32{{{prefix}let x=42;let y=7;let choice=true;let selected=if choice {{&x}}else{{&y}};*selected}}");
            let module=super::compile_source(&source).expect("conditional references must compile");
            let operations=&module.procedures[0].operations;
            let branches:Vec<_>=operations.iter().enumerate().filter_map(|(index,op)|
                matches!(op,super::Op::BranchFalse{..}).then_some(index)).collect();
            assert_eq!(branches.len(),1,"expected one conditional reference selection");
            match operations.get(branches[0]+1) {
                Some(super::Op::Copy{id,..})=>*id,
                other=>panic!("expected selected reference pointer copy, got {other:?}"),
            }
        }
        assert_eq!(chosen_pointer("let padding=1;"),chosen_pointer("let padding=1+2+3;"),
            "conditional reference creation site identity changed under unrelated temporary allocations");
    }
    #[test]
    fn conditional_arm_borrow_pointer_identities_are_stable() {
        fn pointers(prefix:&str)->Vec<(usize,usize)> {
            let source=format!("fn main()->i32{{{prefix}let x=42;let y=7;let flag=true;let chosen=if flag {{&x}} else {{&y}};*chosen}}");
            let module=super::compile_source(&source).expect("direct conditional borrows must compile");
            module.procedures[0].operations.iter().filter_map(|op| match op {
                super::Op::Address{id,base}=>Some((*id,*base)),_=>None,
            }).collect()
        }
        let simple=pointers("let padding=1;");
        let complex=pointers("let padding=1+2+3;");
        assert_eq!(simple.len(),2,"each arm must create an independent borrow");
        assert_ne!(simple[0].0,simple[1].0,"arm borrow sites must stay distinct");
        assert_eq!(simple,complex,"conditional arm borrow IDs changed under temporary allocation order");
    }

    #[test]
    fn conditional_nested_reborrow_sites_remain_distinct() {
        fn sites(prefix:&str)->Vec<usize> {
            let source=format!("fn main()->i32{{{prefix}let x=42;let y=7;let flag=true;let first=&x;let second=&y;let p=if flag {{&*first}}else{{&*second}};let q=if flag {{&*first}}else{{&*second}};*p+*q}}");
            let module=super::compile_source(&source).expect("nested shared reborrow sites must compile");
            let ops=&module.procedures[0].operations;
            ops.iter().enumerate().filter_map(|(i,op)| {
                if matches!(op,super::Op::BranchFalse{..}) {
                    match ops.get(i+1) { Some(super::Op::Copy{id,..})=>Some(*id),_=>None }
                } else {None}
            }).collect()
        }
        let first=sites("let padding=1;");
        let second=sites("let padding=1+2+3;");
        assert_eq!(first.len(),2,"expected two independent conditional reborrow sites");
        assert_ne!(first[0],first[1],"distinct lexical loan sites must stay distinct");
        assert_eq!(first,second,"nested reborrow loan identities changed with temporary allocation order");
    }

    #[test]
    fn projected_reborrow_creation_ids_ignore_unrelated_temporaries() {
        fn sites(prefix:&str)->Vec<(usize,usize)> {
            let source=format!("struct Pair{{a:i32,b:i32}} fn main()->i32{{{prefix}let mut p=Pair{{a:19,b:23}};let root:&mut Pair=&mut p;let child=&mut root.a;*child+root.b}}");
            let module=super::compile_source(&source).expect("projected record reborrow must compile");
            module.procedures[0].operations.iter().filter_map(|op|match op {
                super::Op::Address{id,base}=>Some((*id,*base)),_=>None
            }).collect()
        }
        let a=sites("let padding=1;");
        let b=sites("let padding=1+2+3;");
        assert!(!a.is_empty(),"expected reference-producing addresses");
        assert_eq!(a,b,"projected reborrow ancestry changed under unrelated temporary allocation");
    }

    #[test]
    fn dynamic_index_projection_site_ignores_temporary_allocation_order() {
        // A runtime index of an aggregate REFERENCE is already supported.
        // The distinct syntax &array[i] remains unsupported by the frontend.
        fn ids(prefix:&str)->Vec<usize>{
            let source=format!("fn main()->i32{{{prefix}let a=[19i32,23];let r=&a;let i=1usize;let x=r[i];x+19}}");
            let module=super::compile_source(&source).expect("runtime aggregate-reference index");
            module.procedures[0].operations.iter().filter_map(|op|match op {
                super::Op::IndexedLoad{id,..}=>Some(*id),_=>None
            }).collect()
        }
        let a=ids("let padding=1;");
        let b=ids("let padding=1+2+3;");
        assert_eq!(a.len(),2,"bounds-check and pointer-selection indexed loads");
        assert_eq!(a.last(),b.last(),"runtime projected pointer identity moved with temporary allocation order");
    }
    #[test]
    fn distinct_dynamic_projection_sites_keep_distinct_lexical_ids() {
        fn pointers(prefix:&str)->Vec<usize>{
            let source=format!("fn main()->i32{{{prefix}let a=[19i32,23];let r=&a;let i=1usize;let x=r[i];let y=r[i];x+y}}");
            let module=super::compile_source(&source).expect("independent runtime projection sites");
            module.procedures[0].operations.iter().filter_map(|op|match op {
                super::Op::IndexedLoad{id,..}=>Some(*id),_=>None
            }).collect()
        }
        let a=pointers("let padding=1;");
        let b=pointers("let padding=1+2+3;");
        assert_eq!(a.len(),4,"two dynamic selections each have a bound check and a pointer selection");
        assert_eq!(vec![a[1],a[3]],vec![b[1],b[3]],"runtime pointer selection sites changed identity");
        assert_ne!(a[1],a[3],"two separate dynamic projection sites must never share an identity");
    }
    #[test]
    fn nested_dynamic_projection_uses_distinct_internal_pointer_slots() {
        let source="fn main()->i32{let a=[19i32,23];let indices=[0usize,1usize];let r=&a;let s=&indices;let k=1usize;let selected=r[s[k]];selected+19}";
        let module=super::compile_source(source).expect("nested runtime array projection");
        let ids:Vec<_>=module.procedures[0].operations.iter().filter_map(|op|match op {
            super::Op::IndexedLoad{id,..}=>Some(*id),_=>None
        }).collect();
        assert_eq!(ids.len(),4,"two bounds checks and two pointer selections");
        assert_eq!(ids.iter().collect::<std::collections::HashSet<_>>().len(),ids.len(),
            "two nested projection operations must not reuse the same SSA pointer identity");
    }
    #[test]
    fn runtime_indexed_borrow_uses_stable_distinct_lexical_sites() {
        fn sites(prefix:&str)->Vec<usize> {
            let source=format!("fn main()->i32{{{prefix}let a=[19i32,23];let i=1usize;let first=&a[i];let second=&a[i];*first+*second-4}}");
            let module=super::compile_source(&source).expect("two shared runtime borrows");
            let ops=&module.procedures[0].operations;
            ops.windows(2).filter_map(|pair| match (&pair[0],&pair[1]) {
                (super::Op::IndexedLoad{id:selected,..},super::Op::Copy{id,value}) if selected==value=>Some(*id),
                _=>None
            }).collect()
        }
        let first=sites("let padding=1;");
        let reordered=sites("let padding=1+2+3;");
        assert_eq!(first.len(),2,"two lexical dynamic reference sites");
        assert_ne!(first[0],first[1],"distinct borrow sites may alias storage but must have distinct identities");
        assert_eq!(first,reordered,"lexical identity must not change with unrelated expression temporaries");
    }

    #[test]
    fn shared_runtime_indexed_scalar_borrow_matches_supported_reference_semantics() {
        let source="fn main()->i32{let a=[19i32,23];let i=1usize;let selected=&a[i];*selected+19}";
        let module=super::compile_source(source).expect("shared runtime-indexed scalar borrow must compile");
        assert!(module.procedures[0].operations.iter().any(|op|matches!(op,super::Op::IndexedLoad{..})),
            "runtime-indexed borrow must use a checked projection");
    }

    #[test]
    fn nested_dynamic_scalar_borrow_remains_conservatively_restricted() {
        let constant="fn main()->i32{let a=[19i32,23];let x=&a[1];*x+19}";
        assert!(super::compile_source(constant).is_ok());
        let dynamic="fn main()->i32{let a=[19i32,23];let i=1usize;let x=&a[i];*x+19}";
        assert!(super::compile_source(dynamic).is_ok(),"shared dynamic index should compile");
        let unsupported="fn main()->i32{let a=[[19i32,23],[3,4]];let i=1usize;let x=&a[i][0];*x}";
        assert!(super::compile_source(unsupported).is_err(),"nested dynamic scalar borrowing remains restricted");
    }

    #[test]
    fn inferred_aggregate_borrow_sites_ignore_temporary_order() {
        fn addresses(prefix:&str)->Vec<(usize,usize)> {
            let source=format!("struct Pair{{a:i32,b:i32}} fn main()->i32{{{prefix}let p=Pair{{a:19,b:23}};let q=Pair{{a:1,b:2}};let a=&p;let b=&q;a.a+b.b}}");
            let module=super::compile_source(&source).expect("inferred record borrow should compile");
            module.procedures[0].operations.iter().filter_map(|op|match op {
                super::Op::Address{id,base}=>Some((*id,*base)),_=>None
            }).collect()
        }
        let first=addresses("let padding=1;");
        let second=addresses("let padding=1+2+3;");
        assert_eq!(first.len(),4,"two inferred record loans create four leaves");
        assert_eq!(first,second,"inferred aggregate leaf pointer identities depend on unrelated temporaries");
        assert_eq!(first.iter().map(|(id,_)|*id).collect::<std::collections::HashSet<_>>().len(),4);
    }

    #[test]
    fn inferred_array_and_shadowed_aggregate_borrows_keep_lexical_ids() {
        fn addresses(prefix:&str)->Vec<(usize,usize)> {
            let source=format!("struct Pair{{a:i32,b:i32}} fn main()->i32{{{prefix}let a=[19i32,23];let root=&a;if true {{let a=[2i32,3];let inner=&a;let v=inner[0];}}let p=Pair{{a:1,b:2}};let borrowed=&p;root[0]+borrowed.b}}");
            let module=super::compile_source(&source).expect("inferred array and shadowed aggregate loans");
            module.procedures[0].operations.iter().filter_map(|op|match op {
                super::Op::Address{id,base}=>Some((*id,*base)),_=>None
            }).collect()
        }
        let a=addresses("let padding=1;");
        let b=addresses("let padding=1+2+3;");
        assert_eq!(a.len(),6,"three independent two-leaf borrows");
        assert_eq!(a,b,"inferred array and shadowed aggregate borrow IDs changed");
        assert_eq!(a.iter().map(|(id,_)|*id).collect::<std::collections::HashSet<_>>().len(),6);
        assert_eq!(a.iter().map(|(_,base)|*base).collect::<std::collections::HashSet<_>>().len(),6);
    }

    #[test]
    fn annotated_aggregate_borrow_sites_keep_distinct_stable_leaf_identities() {
        fn pointers(prefix:&str)->Vec<(usize,usize)> {
            let source=format!("struct Pair{{a:i32,b:i32}} fn main()->i32{{{prefix}let p=Pair{{a:19,b:23}};let q=Pair{{a:1,b:2}};let a:&Pair=&p;let b:&Pair=&q;let v=[3i32,4];let arr:&[i32;2]=&v;a.a+b.b+arr[0]}}");
            let module=super::compile_source(&source).expect("independent record and array reference sites compile");
            module.procedures[0].operations.iter().filter_map(|op|match op {
                super::Op::Address{id,base}=>Some((*id,*base)),_=>None
            }).collect()
        }
        let simple=pointers("let padding=1;");
        let complex=pointers("let padding=1+2+3;");
        assert_eq!(simple.len(),6,"two record references and one array reference each have two leaves");
        assert_eq!(simple,complex,"aggregate parent loan IDs changed with unrelated temporaries");
        assert_eq!(simple.iter().map(|(id,_)|id).collect::<std::collections::HashSet<_>>().len(),6,
            "independent leaf borrow sites must never be conflated");
        assert_eq!(simple.iter().map(|(_,base)|base).collect::<std::collections::HashSet<_>>().len(),6,
            "distinct aggregate storage leaves must remain distinguishable");
    }

    #[test]
    fn conditional_loop_and_nested_call_temporary_sites_are_stable() {
        fn borrow_sites(prefix:&str)->Vec<(usize,usize)> {
            let source=format!("fn take(a:&i32)->i32{{*a}} fn outer(x:i32)->i32{{x}} fn main()->i32{{{prefix}let x=42;let y=7;let mut i=0;while i<2{{if i==0{{take(&x);}}else{{take(&y);}}i+=1;}}outer(take(&x))}}");
            let module=super::compile_source(&source).expect("conditional loop call arguments compile");
            module.procedures.iter().find(|p|p.name=="main").unwrap().operations.iter()
                .filter_map(|op|match op{super::Op::Address{id,base}=>Some((*id,*base)),_=>None}).collect()
        }
        let first=borrow_sites("let padding=1;");
        let second=borrow_sites("let padding=1+2+3;");
        assert_eq!(first,second,"conditional and nested call loans must be replay independent");
        assert_eq!(first.len(),3);
        assert_eq!(first.iter().map(|(id,_)|*id).collect::<std::collections::HashSet<_>>().len(),3,
            "each independent syntactic borrow site must have a different pointer ID");
    }
    #[test]
    fn aggregate_call_leaves_are_distinct_across_sites_and_arrays() {
        fn addresses(padding:&str)->Vec<(usize,usize)> {
            let source=format!("struct Pair{{a:i32,b:i32}} fn sum(p:&Pair)->i32{{p.a+p.b}} fn arr(a:&[i32;2])->i32{{a[0]+a[1]}} fn main()->i32{{{padding}let p=Pair{{a:10,b:11}};let q=Pair{{a:9,b:10}};let a=[1i32,1];sum(&p)+sum(&q)+arr(&a)}}");
            let m=super::compile_source(&source).expect("two record calls and an array call compile");
            m.procedures.iter().find(|p|p.name=="main").unwrap().operations.iter()
                .filter_map(|op|match op{super::Op::Address{id,base}=>Some((*id,*base)),_=>None}).collect()
        }
        let a=addresses("let padding=1;");
        let b=addresses("let padding=1+2+3;");
        assert_eq!(a,b,"aggregate ABI leaf addresses must be stable across temporary allocations");
        assert_eq!(a.len(),6,"expected six aggregate leaf arguments");
        assert_eq!(a.iter().map(|v|v.0).collect::<std::collections::HashSet<_>>().len(),6,
            "different call sites and aggregate leaves require distinct pointer identities");
        assert_eq!(a.iter().map(|v|v.1).collect::<std::collections::HashSet<_>>().len(),6,
            "independent aggregate backing leaves must remain distinct");
    }
    #[test]
    fn boxed_aggregate_call_leaf_identities_ignore_unrelated_temporaries() {
        fn args(prefix:&str)->Vec<usize> {
            let src=format!("struct Pair{{a:i32,b:i32}} fn sum(p:&Pair)->i32{{p.a+p.b}} fn main()->i32{{{prefix}let p=Box::new(Pair{{a:19,b:23}});sum(&*p)}}");
            let module=super::compile_source(&src).expect("supported boxed aggregate call");
            let main=module.procedures.iter().find(|p|p.name=="main").unwrap();
            main.operations.iter().find_map(|op|match op {
                super::Op::Call{name,args,..} if name=="sum"=>Some(args.clone()),
                _=>None,
            }).expect("aggregate call")
        }
        let first=args("let padding=1;");
        let second=args("let padding=1+2+3;");
        assert_eq!(first.len(),2);
        assert_ne!(first[0],first[1],"aggregate leaves must have distinct pointer values");
        assert_eq!(first,second,"unrelated temporaries changed boxed call leaf pointer identities");
    }
    #[test]
    fn aggregate_call_leaf_identities_ignore_unrelated_temporaries() {
        fn addresses(padding:&str)->Vec<(usize,usize)> {
            let source=format!("struct Pair{{a:i32,b:i32}} fn sum(p:&Pair)->i32{{p.a+p.b}} fn main()->i32{{{padding}let p=Pair{{a:19,b:23}};sum(&p)}}");
            let m=super::compile_source(&source).expect("aggregate direct call must compile");
            m.procedures.iter().find(|p|p.name=="main").unwrap().operations.iter()
                .filter_map(|op|match op{super::Op::Address{id,base}=>Some((*id,*base)),_=>None}).collect()
        }
        let a=addresses("let padding=1;");
        let b=addresses("let padding=1+2+3;");
        assert_eq!(a.len(),2,"expected one address per aggregate leaf");
        assert_ne!(a[0].0,a[1].0,"independent aggregate leaf pointer IDs must differ");
        assert_eq!(a,b,"unrelated temporaries changed aggregate call leaf pointer identities");
    }
    #[test]
    fn multiple_call_temporary_sites_remain_distinct_and_stable() {
        fn sites(prefix:&str)->Vec<(usize,usize)> {
            let source=format!("fn both(a:&i32,b:&i32)->i32{{*a+*b}} fn main()->i32{{{prefix}let x=19;let y=23;both(&x,&y)+both(&x,&y)}}");
            let module=super::compile_source(&source).expect("independent call arguments compile");
            module.procedures.iter().find(|p|p.name=="main").unwrap().operations.iter()
                .filter_map(|op|match op{super::Op::Address{id,base}=>Some((*id,*base)),_=>None}).collect()
        }
        let before=sites("let padding=1;");
        let after=sites("let padding=1+2+3;");
        assert_eq!(before,after,"call argument identities must not depend on unrelated temporaries");
        assert_eq!(before.len(),4,"each reference argument needs an address");
        assert_eq!(before.iter().map(|(id,_)|*id).collect::<std::collections::HashSet<_>>().len(),4,
            "distinct call sites and argument positions must not share loan pointers");
        assert_eq!(before.iter().map(|(_,base)|*base).collect::<std::collections::HashSet<_>>().len(),2,
            "same scalar storage passed twice must retain its physical origin");
    }
    #[test]
    fn call_site_temporary_reference_identity_independent_of_temporary_order() {
        fn addresses(prefix:&str)->Vec<(usize,usize)> {
            let source=format!("fn take(x:&i32)->i32{{*x}} fn main()->i32{{{prefix}let x=42; take(&x)}}");
            let module=super::compile_source(&source).expect("direct reference call argument compiles");
            module.procedures.iter().find(|p|p.name=="main").unwrap().operations.iter()
                .filter_map(|op|match op{super::Op::Address{id,base}=>Some((*id,*base)),_=>None}).collect()
        }
        let first=addresses("let padding=1;");
        let second=addresses("let padding=1+2+3;");
        assert_eq!(first.len(),1,"expected one direct temporary reference argument");
        assert_eq!(first,second,"unrelated temporary evaluation changed call-site loan pointer identity");
    }
    #[test]
    fn reference_creation_identity_independent_of_temporary_order() {
        // Compare the actual reference-producing IR identifiers.  These are
        // currently used as loan pointer slots by reference lowering.
        fn identities(prefix:&str)->Vec<(usize,usize)> {
            let source=format!("fn main()->i32{{{prefix} let x=42;let r=&x;let y=7;let s=&y;let a=*r;let b=*s;a+b}} ");
            let module=super::compile_source(&source).expect("nested shared reborrows compile");
            module.procedures[0].operations.iter().filter_map(|op|match op {
                super::Op::Address{id,base}=>Some((*id,*base)),_=>None
            }).collect()
        }
        let first=identities("let padding=1;");
        let second=identities("let padding=1+2+3;");
        assert!(first.len()>=2,"expected two independent reference creation sites");
        assert_eq!(first,second,"unrelated expression temporaries changed reference creation identities");
    }
    #[test]
    fn reference_creation_shadowed_branches_have_distinct_sites() {
        fn addresses(prefix:&str)->Vec<(usize,usize)> {
            let source=format!("fn main()->i32{{{prefix} let x=42;let r=&x;if true {{let x=7;let q=&x;let z=*q;}}else{{let x=8;let q=&x;let z=*q;}} *r}} ");
            let module=super::compile_source(&source).expect("branch-local shadowed borrows");
            module.procedures[0].operations.iter().filter_map(|op|match op {
                super::Op::Address{id,base}=>Some((*id,*base)),_=>None
            }).collect()
        }
        let first=addresses("let padding=1;");
        let second=addresses("let padding=1+2+3;");
        assert_eq!(first,second,"shadowed branch reference sites changed under unrelated temporary allocations");
        assert_eq!(first.len(),3,"expected one outer and two distinct branch-local loans");
        assert_eq!(first.iter().map(|(id,_)|*id).collect::<std::collections::HashSet<_>>().len(),3);
        assert_eq!(first.iter().map(|(_,base)|*base).collect::<std::collections::HashSet<_>>().len(),3);
    }

    #[test]
    fn aggregate_declaration_identity_independent_of_allocation_order() {
        fn bases(prefix: &str) -> Vec<usize> {
            let source = format!("struct Pair {{ a:i32,b:i32 }} fn main()->i32{{{prefix} let x=Pair{{a:20,b:22}}; let r=&x.a; let y=*r; if true {{let x=Pair{{a:7,b:8}}; let q=&x.a; let z=*q;}} let other=Pair{{a:22,b:20}}; let q=&other.a; y+*q}}");
            let module = super::compile_source(&source).expect("valid aggregate field borrows");
            module.procedures[0].operations.iter().filter_map(|op| match op {
                super::Op::Address {base, ..} => Some(*base), _ => None,
            }).collect()
        }
        let first = bases("let padding=1;");
        let second = bases("let padding=1+2+3;");
        assert_eq!(first.len(), 3);
        assert_eq!(first.iter().collect::<std::collections::HashSet<_>>().len(), 3);
        assert_eq!(first, second, "unrelated temporary allocation shifted aggregate storage");
    }

    #[test]
    fn nested_record_and_array_storage_is_stable() {
        fn bases(prefix:&str)->Vec<usize>{
            let source=format!("struct Inner{{a:i32,b:i32}} struct Outer{{head:Inner,tail:i32}} fn main()->i32{{{prefix} let outer=Outer{{head:Inner{{a:20,b:3}},tail:22}};let x=&outer.head.a;let v=[10i32,20,30];let y=&v[2];if true {{let outer=Outer{{head:Inner{{a:7,b:8}},tail:9}};let z=&outer.head.a;let w=*z;}} *x+*y}} ");
            let module=super::compile_source(&source).expect("nested and array borrows");
            module.procedures[0].operations.iter().filter_map(|op|match op {super::Op::Address{base,..}=>Some(*base),_=>None}).collect()
        }
        let first=bases("let padding=1;");
        let second=bases("let padding=1+2+3;");
        assert_eq!(first,second,"temporary expressions shifted nested aggregate or array storage");
        assert_eq!(first.iter().collect::<std::collections::HashSet<_>>().len(),3,"distinct borrowed declarations were conflated");
    }

    #[test]
    fn local_declaration_identity_independent_of_allocation_order() {
        // Read the actual backing slots emitted by production lowering.
        fn bases(prefix: &str) -> Vec<usize> {
            let source = format!("fn main()->i32{{{prefix} let x=42; let r=&x; let y=*r; if true {{let x=7; let q=&x; let z=*q;}} let other=9; let q=&other; y+*q}} ");
            let module = super::compile_source(&source).expect("valid local borrows");
            module.procedures[0].operations.iter().filter_map(|op| match op {
                super::Op::Address {base, ..} => Some(*base), _ => None,
            }).collect()
        }
        let first = bases("let padding=1;");
        let second = bases("let padding=1+2+3;");
        assert_eq!(first.len(), 3);
        assert_eq!(first.iter().collect::<std::collections::HashSet<_>>().len(), 3);
        assert_eq!(first, second, "unrelated temporary allocation shifted local storage");
    }
}

#[cfg(test)]
mod heap_allocation_identity_regression {
    use super::{compile_source,Op};
    #[test]
    fn boxed_allocation_sites_ignore_unrelated_temporary_order() {
        fn allocation_ids(prefix:&str)->Vec<usize> {
            let source=format!("fn main()->i32{{{prefix} let first=Box::new(19i32);let second=Box::new(23i32);*first+*second}}");
            let module=compile_source(&source).expect("valid independent owned heap allocations");
            module.procedures.iter().find(|p|p.name=="main").unwrap().operations.iter().filter_map(|op|match op{Op::HeapAlloc{id,..}=>Some(*id),_=>None}).collect()
        }
        let plain=allocation_ids("let padding=1;");
        let extra=allocation_ids("let padding=1+2+3;");
        assert_eq!(plain.len(),2);
        assert_ne!(plain[0],plain[1],"independent allocation sites cannot share an SSA ID");
        assert_eq!(plain,extra,"unrelated expression temporaries changed heap allocation-site identities");
    }
}

#[cfg(test)]
mod recursive_parent_identity_tests {
    use super::JoinLoanIdentities;
    #[test]
    fn repeated_parent_fact_transfers_do_not_create_fresh_tokens() {
        // Parent keys are opaque semantic names. Replaying the same chain
        // must reuse its existing tokens, including a cycle in the metadata.
        let ids=JoinLoanIdentities::default();
        let facts=[
            (7,Some(("root".to_string(),true)),None),
            (7,Some(("$region$child".to_string(),false)),Some(8)),
            (11,Some(("$region$cycle".to_string(),true)),None),
        ];
        let baseline:Vec<_>=facts.iter().cloned().map(|fact|ids.identity(fact)).collect();
        for _ in 0..512 {
            let replay:Vec<_>=facts.iter().rev().cloned().map(|fact|ids.identity(fact)).collect();
            assert_eq!(replay,baseline.iter().rev().copied().collect::<Vec<_>>());
            assert_eq!(ids.0.borrow().len(),facts.len());
        }
        assert_eq!(baseline.iter().copied().collect::<std::collections::HashSet<_>>().len(),facts.len());
    }
}

#[cfg(test)]
mod finite_replay_bound_tests {
    use super::JoinLoanIdentities;

    #[test]
    fn frozen_universe_exposes_explicit_cardinality_bound() {
        let ids=JoinLoanIdentities::default();
        ids.identity((3,None,None));
        let _guard=ids.begin_loop_universe();
        ids.identity((7,Some(("parent".into(),true)),Some(8)));
        ids.freeze_loop_universe();
        assert_eq!(ids.loop_convergence_bound(),Some(3));
        assert!(!ids.loop_universe_violation());
        ids.identity((11,None,None));
        assert!(ids.loop_universe_violation());
    }

    #[test]
    fn nested_loop_universe_stack_and_fail_closed_check() {
        let ids=JoinLoanIdentities::default();
        ids.identity((3,None,None));
        let outer=ids.begin_loop_universe();
        ids.identity((7,Some(("parent".into(),true)),Some(8)));
        ids.freeze_loop_universe_for(1,1);
        assert_eq!(ids.loop_convergence_bound(),Some(6));
        {
            let _inner=ids.begin_loop_universe();
            assert!(ids.identity_checked((7,Some(("parent".into(),true)),Some(8))).is_ok());
            // An inner loop cannot introduce a fact outside the frozen outer universe
            // and must fail closed before mutating the canonical table.
            let len_before=ids.0.borrow().len();
            assert!(ids.identity_checked((99,None,None)).is_err());
            assert_eq!(ids.0.borrow().len(),len_before);
            assert!(ids.loop_universe_violation());
        }
        // Outer universe bound remains intact after inner guard drops.
        assert_eq!(ids.loop_convergence_bound(),Some(6));
        drop(outer);
        assert_eq!(ids.loop_convergence_bound(),None);
    }
}

#[cfg(test)]
mod nested_heap_allocation_site_tests {
    use super::{compile_source,Op};
    // A Box created as a call argument is a distinct dynamic allocation on
    // every execution, but its compiler *instruction* is one lexical site.
    #[test]
    fn returned_heap_site_and_dynamic_call_instances_are_stable() {
        fn ids(prefix:&str)->Vec<usize>{
            let src=format!("fn create(x:i32)->Box<i32>{{{prefix}Box::new(x)}} fn main()->i32{{let first=create(19);let second=create(23);*first+*second}}");
            let module=compile_source(&src).expect("supported returned Box constructor");
            module.procedures.iter().find(|p|p.name=="create").unwrap().operations.iter().filter_map(|op|match op{Op::HeapAlloc{id,..}=>Some(*id),_=>None}).collect()
        }
        let first=ids("let pad=1;");
        let second=ids("let pad=1+2+3;");
        assert_eq!(first.len(),1);
        assert_eq!(first,second,"return-expression Box instruction identity depends on unrelated temporaries");
    }
    #[test]
    fn box_argument_site_ignores_unrelated_temporary_order() {
        fn ids(prefix:&str)->Vec<usize>{
            let source=format!("fn consume(x:Box<i32>)->i32{{*x}} fn main()->i32{{{prefix}consume(Box::new(19i32))+consume(Box::new(23i32))}}");
            let module=compile_source(&source).expect("supported Box argument allocation");
            module.procedures.iter().find(|p|p.name=="main").unwrap().operations.iter().filter_map(|op|match op{Op::HeapAlloc{id,..}=>Some(*id),_=>None}).collect()
        }
        let plain=ids("let padding=1;");
        let extra=ids("let padding=1+2+3;");
        assert_eq!(plain.len(),2);
        assert_ne!(plain[0],plain[1],"independent call sites require distinct SSA allocations");
        assert_eq!(plain,extra,"unrelated temporaries changed Box call argument identity");
    }
}

#[cfg(test)]
mod heap_parent_transfer_domain_tests {
    use super::{JoinLoanIdentities,Type,retain_loop_join_alternatives,loop_predecessor_origins};
    use std::collections::{HashMap,BTreeSet};
    #[test]
    fn repeated_real_loop_parent_transfers_reuse_semantic_tokens() {
        // Exercise the actual join transfer and predecessor reader, not just
        // direct calls to the semantic interning map.
        let identities=JoinLoanIdentities::default();
        let mut references=HashMap::from([("carried".to_string(),(5,Type::I32,true,11))]);
        let mut parents=HashMap::new();
        let mut offsets=HashMap::new();
        let facts=vec![(11,None,None),(13,Some(("owned_a".into(),true)),Some(8)),
            (17,Some(("owned_b".into(),true)),Some(16))];
        let expected:BTreeSet<_>=facts.iter().cloned().collect();
        for replay in 0..256 {
            let mut incoming=facts.clone();
            if replay%2==1 {incoming.reverse();}
            retain_loop_join_alternatives(&identities,"carried",42,5,Type::I32,true,
                incoming,&mut references,&mut parents,&mut offsets).unwrap();
            let observed=loop_predecessor_origins("carried",5,Type::I32,true,
                &references,&parents,&offsets).expect("valid independently owned mutable ancestry");
            assert_eq!(observed.into_iter().collect::<BTreeSet<_>>(),expected);
            assert_eq!(identities.0.borrow().len(),3,"equivalent loop transfer created synthetic identity growth at pass {replay}");
            assert_eq!(parents.len(),2,"each independent parent relation must survive");
        }
        // Cyclic mutable ancestry must remain a compile-time failure, not be
        // hidden by identity deduplication.
        parents.insert("owned_a".into(),("owned_a".into(),true));
        assert!(loop_predecessor_origins("carried",5,Type::I32,true,
            &references,&parents,&offsets).is_err());
    }
}
