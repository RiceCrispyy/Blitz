//! Semantics-preserving local optimizations for Blitz's experimental integer IR.
//! Optimizations deliberately leave division/remainder that could trap intact.
use crate::ir::{Module, Op, Type};
use std::collections::{HashMap, HashSet};

fn inputs(op:&Op)->Vec<usize>{match op {
    Op::Cast{value,..}|Op::UnaryNeg{value,..}=>vec![*value],
    Op::Binary{lhs,rhs,..}=>vec![*lhs,*rhs],
    Op::Call{args,..}=>args.clone(),
    Op::Return{value}=>value.iter().copied().collect(),
    _=>vec![],
}}
fn id(op:&Op)->Option<usize>{match op {
    Op::Cast{id,..}|Op::Parameter{id,..}|Op::Constant{id,..}|Op::Constant64{id,..}|Op::UnsignedConstant{id,..}|Op::UnaryNeg{id,..}|Op::Binary{id,..}=>Some(*id),
    Op::Call{id,..}=>*id,_=>None,
}}
fn safe_bin(op:char,a:i32,b:i32)->Option<i32>{match op {
    '<'=>u32::try_from(b).ok().and_then(|n|a.checked_shl(n)), '>'=>u32::try_from(b).ok().and_then(|n|a.checked_shr(n)), '&'=>Some(a&b),'|'=>Some(a|b),'^'=>Some(a^b),'+'=>a.checked_add(b),'-'=>a.checked_sub(b),'*'=>a.checked_mul(b),
    '/'=>a.checked_div(b),'%'=>a.checked_rem(b),_=>None,
}}

#[derive(Clone, Copy)]
enum Constant { Narrow(i32), Wide(i64), U32(u32), U64(u64), Usize(u64), Isize(i64) }
impl Constant {
    fn cast(self,to:Type)->Option<Self>{let v=match self{Self::Narrow(v)=>v as u64,Self::Wide(v)|Self::Isize(v)=>v as u64,Self::U32(v)=>v as u64,Self::U64(v)|Self::Usize(v)=>v};Some(match to{Type::I32=>Self::Narrow(v as i32),Type::I64=>Self::Wide(v as i64),Type::Isize=>Self::Isize(v as i64),Type::U32=>Self::U32(v as u32),Type::U64=>Self::U64(v),Type::Usize=>Self::Usize(v),_=>return None})}
    fn neg(self)->Option<Self>{match self {
        Self::Narrow(v)=>v.checked_neg().map(Self::Narrow),
        Self::Wide(v)=>v.checked_neg().map(Self::Wide),Self::Isize(v)=>v.checked_neg().map(Self::Isize),
        Self::U32(_)|Self::U64(_)|Self::Usize(_)=>None,
    }}
    fn bin(self,op:char,rhs:Self)->Option<Self>{match (self,rhs) {
        (Self::Isize(a),Self::Isize(b))=>Self::Wide(a).bin(op,Self::Wide(b)).and_then(|v|v.cast(Type::Isize)),
        (Self::Narrow(a),Self::Narrow(b))=>safe_bin(op,a,b).map(Self::Narrow),
        (Self::Wide(a),Self::Wide(b))=>match op {
            '<'=>u32::try_from(b).ok().and_then(|n|a.checked_shl(n)), '>'=>u32::try_from(b).ok().and_then(|n|a.checked_shr(n)), '&'=>Some(a&b),'|'=>Some(a|b),'^'=>Some(a^b),'+'=>a.checked_add(b),'-'=>a.checked_sub(b),'*'=>a.checked_mul(b),
            '/'=>a.checked_div(b),'%'=>a.checked_rem(b),_=>None,
        }.map(Self::Wide),
        (Self::U32(a),Self::U32(b))=>match op {
            '<'=>u32::try_from(b).ok().and_then(|n|a.checked_shl(n)), '>'=>u32::try_from(b).ok().and_then(|n|a.checked_shr(n)), '&'=>Some(a&b),'|'=>Some(a|b),'^'=>Some(a^b),'+'=>a.checked_add(b),'-'=>a.checked_sub(b),'*'=>a.checked_mul(b),
            '/'=>a.checked_div(b),'%'=>a.checked_rem(b),_=>None,
        }.map(Self::U32),
        (Self::U64(a),Self::U64(b))=>match op {
            '<'=>u32::try_from(b).ok().and_then(|n|a.checked_shl(n)), '>'=>u32::try_from(b).ok().and_then(|n|a.checked_shr(n)), '&'=>Some(a&b),'|'=>Some(a|b),'^'=>Some(a^b),'+'=>a.checked_add(b),'-'=>a.checked_sub(b),'*'=>a.checked_mul(b),
            '/'=>a.checked_div(b),'%'=>a.checked_rem(b),_=>None,
        }.map(Self::U64),
        (Self::Usize(a),Self::Usize(b))=>match op {
            '<'=>u32::try_from(b).ok().and_then(|n|a.checked_shl(n)), '>'=>u32::try_from(b).ok().and_then(|n|a.checked_shr(n)), '&'=>Some(a&b),'|'=>Some(a|b),'^'=>Some(a^b),'+'=>a.checked_add(b),'-'=>a.checked_sub(b),'*'=>a.checked_mul(b),'/'=>a.checked_div(b),'%'=>a.checked_rem(b),_=>None,
        }.map(Self::Usize),
        _=>None,
    }}
    fn op(self,id:usize)->Op{match self {
        Self::Narrow(value)=>Op::Constant{id,value},
        Self::Wide(value)=>Op::Constant64{id,value},
        Self::U32(value)=>Op::UnsignedConstant{id,value:u64::from(value),ty:Type::U32},
        Self::U64(value)=>Op::UnsignedConstant{id,value,ty:Type::U64},
        Self::Isize(value)=>Op::UnsignedConstant{id,value:value as u64,ty:Type::Isize},
        Self::Usize(value)=>Op::UnsignedConstant{id,value,ty:Type::Usize},
    }}
}

pub fn optimize(module:&mut Module){
    for p in &mut module.procedures {
        if p.operations.iter().any(|op|matches!(op,Op::CheckByteSlice{..}|Op::ByteSliceElement{..}|Op::StaticAddress{..}|Op::HeapAlloc{..}|Op::HeapFree{..}|Op::HeapStore{..}|Op::IndirectLoad{..}|Op::Address{..}|Op::ReturnStore{..}|Op::IndexedStore{..}|Op::IndexedLoad{..}|Op::BranchFalse{..}|Op::Compare{..}|Op::Copy{..}|Op::Jump{..}|Op::Label{..})){continue;}
        let mut constant=HashMap::<usize,Constant>::new();
        for op in &mut p.operations {
            let replacement=match op {
                Op::Constant{id,value}=>{constant.insert(*id,Constant::Narrow(*value));None},
                Op::Constant64{id,value}=>{constant.insert(*id,Constant::Wide(*value));None},
                Op::UnsignedConstant{id,value,ty}=>{
                    let v=match ty {Type::U32=>u32::try_from(*value).ok().map(Constant::U32),Type::U64=>Some(Constant::U64(*value)),Type::Usize=>Some(Constant::Usize(*value)),Type::Isize=>Some(Constant::Isize(*value as i64)),_=>None};
                    if let Some(v)=v {constant.insert(*id,v);} None
                },
                Op::Cast{id,value,to,..}=>constant.get(value).and_then(|v|v.cast(*to)).map(|v|(*id,v)),
                Op::UnaryNeg{id,value}=>constant.get(value).and_then(|v|v.neg()).map(|v|(*id,v)),
                Op::Binary{id,operator,lhs,rhs}=>constant.get(lhs).zip(constant.get(rhs)).and_then(|(a,b)|a.bin(*operator,*b)).map(|v|(*id,v)),
                _=>None,
            };
            if let Some((id,value))=replacement{*op=value.op(id);constant.insert(id,value);}
            else if let Some(id)=id(op) {if !matches!(op,Op::Constant{..}|Op::Constant64{..}|Op::UnsignedConstant{..}) {constant.remove(&id);}}
        }
        let mut live=HashSet::new();
        let mut kept=Vec::with_capacity(p.operations.len());
        for op in p.operations.drain(..).rev(){
            let keep=match &op {
                Op::Return{..}|Op::Call{..}|Op::WriteLiteral{..}=>true,
                Op::Binary{operator:'/'|'%'|'<'|'>',..}=>true, // may trap at runtime
                other=>id(other).is_some_and(|i|live.contains(&i)),
            };
            if keep {for input in inputs(&op){live.insert(input);}kept.push(op);}
        }
        kept.reverse();p.operations=kept;
    }
}

#[cfg(test)] mod tests {
    use super::*;
    use crate::ir;
    #[test] fn fold_and_remove_dead(){
        let mut m=ir::compile_source("fn main()->i32{let unused=2*7;3+4*5}").unwrap();
        optimize(&mut m);
        assert_eq!(m.procedures[0].operations,vec![Op::Constant{id:7,value:23},Op::Return{value:Some(7)}]);
    }
    #[test] fn wide_folding_and_traps(){
        let mut m=ir::compile_source("fn f()->i64{let unused=2i64*7i64;4294967296i64*3i64+5i64} fn g()->i64{let unused=8i64/0i64;let overflow=-9223372036854775808i64/-1i64;overflow}").unwrap();
        optimize(&mut m);
        assert_eq!(m.procedures[0].operations.len(),2);
        assert!(matches!(m.procedures[0].operations[0],Op::Constant64{value:12884901893,..}));
        assert_eq!(m.procedures[1].operations.iter().filter(|op|matches!(op,Op::Binary{operator:'/',..})).count(),2);
    }
    #[test] fn unsigned_folding_and_traps(){
        let mut m=ir::compile_source("fn a()->u32{let unused=7u32*8u32;4294967295u32/3u32+1u32} fn b()->u64{18446744073709551615u64/3u64+18446744073709551615u64%7u64} fn c()->u64{let unused=8u64/0u64;let unused2=9u64%0u64;18446744073709551615u64+1u64} fn d()->u32{0u32-1u32}").unwrap();
        optimize(&mut m);
        for (i,ty,value) in [(0,Type::U32,1431655766),(1,Type::U64,u64::MAX/3+u64::MAX%7)] {
            assert_eq!(m.procedures[i].operations.len(),2);
            assert!(matches!(m.procedures[i].operations[0],Op::UnsignedConstant{ty:t,value:v,..} if t==ty && v==value));
        }
        assert_eq!(m.procedures[2].operations.iter().filter(|op|matches!(op,Op::Binary{operator:'/'|'%'|'+',..})).count(),3);
        assert!(m.procedures[3].operations.iter().any(|op|matches!(op,Op::Binary{operator:'-',..})));
        let once=m.clone(); optimize(&mut m); assert_eq!(m,once);
    }
    #[test] fn retain_calls_and_trapping_division(){
        let mut m=ir::compile_source("fn f(x:i32)->i32{x} fn main()->i32{let unused=8/0;f(5)}").unwrap();
        optimize(&mut m);
        assert!(m.procedures[1].operations.iter().any(|op| matches!(op,Op::Binary{operator:'/',..})));
        assert!(m.procedures[1].operations.iter().any(|op| matches!(op,Op::Call{..})));
    }
}
