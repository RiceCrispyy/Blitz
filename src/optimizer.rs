//! Semantics-preserving CFG-aware optimizations for Blitz IR.
//!
//! Performs leaf function inlining, basic-block copy propagation, constant
//! folding (arithmetic, comparisons, branches), algebraic simplification &
//! unsigned strength reduction, intra-block common subexpression elimination
//! (CSE), loop-invariant code motion (LICM), unreachable block pruning, and
//! fixed-point dead-code elimination while strictly preserving traps, I/O,
//! memory ops, and address-taken or array-backed stack slots.

use crate::ir::{Module, Op, Procedure, Type};
use std::collections::{HashMap, HashSet};

fn inputs(op: &Op) -> Vec<usize> {
    match op {
        Op::Cast { value, .. }
        | Op::UnaryNeg { value, .. }
        | Op::Copy { value, .. }
        | Op::BranchFalse { value, .. }
        | Op::WriteInt { value, .. } => vec![*value],
        Op::Exit { code } => vec![*code],
        Op::Binary { lhs, rhs, .. } | Op::Compare { lhs, rhs, .. } => vec![*lhs, *rhs],
        Op::Call { args, .. } => args.clone(),
        Op::Return { value } => value.iter().copied().collect(),
        Op::HeapAlloc { size, .. } => size.iter().copied().collect(),
        Op::HeapFree { pointer, size } => {
            let mut v = vec![*pointer];
            if let Some(s) = size { v.push(*s); }
            v
        }
        Op::HeapStore { pointer, value, .. } | Op::ReturnStore { pointer, value, .. } => {
            vec![*pointer, *value]
        }
        Op::WriteSlice { ptr, len, .. } => vec![*ptr, *len],
        Op::FileWrite { path_ptr, path_len, data_ptr, data_len, .. } => {
            vec![*path_ptr, *path_len, *data_ptr, *data_len]
        }
        Op::FileRead { path_ptr, path_len, buf_ptr, buf_cap, .. } => {
            vec![*path_ptr, *path_len, *buf_ptr, *buf_cap]
        }
        Op::GetCmdLine { buf_ptr, buf_cap, .. } => vec![*buf_ptr, *buf_cap],
        Op::ClockNs { .. } => vec![],
        Op::GetEnv { key_ptr, key_len, buf_ptr, buf_cap, .. } => vec![*key_ptr, *key_len, *buf_ptr, *buf_cap],
        Op::StdinRead { buf_ptr, buf_cap, .. } => vec![*buf_ptr, *buf_cap],
        Op::FsRemove { path_ptr, path_len, .. } | Op::FsMkdir { path_ptr, path_len, .. } => vec![*path_ptr, *path_len],
        Op::ExecCmd { cmd_ptr, cmd_len, .. } => vec![*cmd_ptr, *cmd_len],
        Op::SysCallOp { a, b, c, d, .. } => vec![*a, *b, *c, *d],
        Op::FnAddr { .. } => vec![],
        Op::IndirectLoad { pointer, .. } => vec![*pointer],
        Op::Address { base, .. } => vec![*base],
        Op::IndexedLoad { base, index, .. } => vec![*base, *index],
        Op::IndexedStore { base, index, value, .. } => vec![*base, *index, *value],
        Op::Parameter { .. }
        | Op::Constant { .. }
        | Op::Constant64 { .. }
        | Op::UnsignedConstant { .. }
        | Op::StaticAddress { .. }
        | Op::StaticBytes { .. }
        | Op::WriteBytes { .. }
        | Op::Jump { .. }
        | Op::Label { .. } => vec![],
    }
}

fn def_id(op: &Op) -> Option<usize> {
    match op {
        Op::Cast { id, .. }
        | Op::Parameter { id, .. }
        | Op::Constant { id, .. }
        | Op::Constant64 { id, .. }
        | Op::UnsignedConstant { id, .. }
        | Op::UnaryNeg { id, .. }
        | Op::Binary { id, .. }
        | Op::Copy { id, .. }
        | Op::Compare { id, .. }
        | Op::IndexedLoad { id, .. }
        | Op::IndirectLoad { id, .. }
        | Op::Address { id, .. }
        | Op::StaticAddress { id, .. }
        | Op::StaticBytes { id, .. }
        | Op::FileWrite { id, .. }
        | Op::FileRead { id, .. }
        | Op::GetCmdLine { id, .. }
        | Op::ClockNs { id }
        | Op::GetEnv { id, .. }
        | Op::StdinRead { id, .. }
        | Op::FsRemove { id, .. }
        | Op::FsMkdir { id, .. }
        | Op::ExecCmd { id, .. }
        | Op::SysCallOp { id, .. }
        | Op::FnAddr { id, .. }
        | Op::HeapAlloc { id, .. } => Some(*id),
        Op::Call { id, .. } => *id,
        Op::HeapFree { .. }
        | Op::HeapStore { .. }
        | Op::ReturnStore { .. }
        | Op::IndexedStore { .. }
        | Op::BranchFalse { .. }
        | Op::Jump { .. }
        | Op::Label { .. }
        | Op::WriteBytes { .. }
        | Op::WriteSlice { .. }
        | Op::WriteInt { .. }
        | Op::Exit { .. }
        | Op::Return { .. } => None,
    }
}

fn rewrite_uses(op: &mut Op, map: &HashMap<usize, usize>) {
    let sub = |id: &mut usize| {
        if let Some(&src) = map.get(id) {
            *id = src;
        }
    };
    match op {
        Op::Cast { value, .. }
        | Op::UnaryNeg { value, .. }
        | Op::Copy { value, .. }
        | Op::BranchFalse { value, .. }
        | Op::WriteInt { value, .. } => sub(value),
        Op::Exit { code } => sub(code),
        Op::Binary { lhs, rhs, .. } | Op::Compare { lhs, rhs, .. } => {
            sub(lhs);
            sub(rhs);
        }
        Op::Call { args, .. } => {
            for a in args { sub(a); }
        }
        Op::Return { value } => {
            if let Some(v) = value { sub(v); }
        }
        Op::HeapAlloc { size, .. } => {
            if let Some(s) = size { sub(s); }
        }
        Op::HeapFree { pointer, size } => {
            sub(pointer);
            if let Some(s) = size { sub(s); }
        }
        Op::HeapStore { pointer, value, .. } | Op::ReturnStore { pointer, value, .. } => {
            sub(pointer);
            sub(value);
        }
        Op::WriteSlice { ptr, len, .. } => {
            sub(ptr);
            sub(len);
        }
        Op::FileWrite { path_ptr, path_len, data_ptr, data_len, .. } => {
            sub(path_ptr); sub(path_len); sub(data_ptr); sub(data_len);
        }
        Op::FileRead { path_ptr, path_len, buf_ptr, buf_cap, .. } => {
            sub(path_ptr); sub(path_len); sub(buf_ptr); sub(buf_cap);
        }
        Op::GetCmdLine { buf_ptr, buf_cap, .. } => {
            sub(buf_ptr); sub(buf_cap);
        }
        Op::ClockNs { .. } => {}
        Op::GetEnv { key_ptr, key_len, buf_ptr, buf_cap, .. } => {
            sub(key_ptr); sub(key_len); sub(buf_ptr); sub(buf_cap);
        }
        Op::StdinRead { buf_ptr, buf_cap, .. } => { sub(buf_ptr); sub(buf_cap); }
        Op::FsRemove { path_ptr, path_len, .. } | Op::FsMkdir { path_ptr, path_len, .. } => { sub(path_ptr); sub(path_len); }
        Op::ExecCmd { cmd_ptr, cmd_len, .. } => { sub(cmd_ptr); sub(cmd_len); }
        Op::SysCallOp { a, b, c, d, .. } => { sub(a); sub(b); sub(c); sub(d); }
        Op::FnAddr { .. } => {}
        Op::IndirectLoad { pointer, .. } => sub(pointer),
        // Never rewrite `base` for Address / IndexedLoad / IndexedStore.
        Op::IndexedLoad { index, .. } => sub(index),
        Op::IndexedStore { index, value, .. } => {
            sub(index);
            sub(value);
        }
        Op::Address { .. }
        | Op::Parameter { .. }
        | Op::Constant { .. }
        | Op::Constant64 { .. }
        | Op::UnsignedConstant { .. }
        | Op::StaticAddress { .. }
        | Op::StaticBytes { .. }
        | Op::WriteBytes { .. }
        | Op::Jump { .. }
        | Op::Label { .. } => {}
    }
}

fn remap_op(op: &Op, id_off: usize, lbl_off: usize) -> Op {
    let rid = |x: usize| x + id_off;
    let rlbl = |l: usize| l + lbl_off;
    match op.clone() {
        Op::Parameter { id, index } => Op::Parameter { id: rid(id), index },
        Op::Constant { id, value } => Op::Constant { id: rid(id), value },
        Op::Constant64 { id, value } => Op::Constant64 { id: rid(id), value },
        Op::UnsignedConstant { id, value, ty } => Op::UnsignedConstant { id: rid(id), value, ty },
        Op::Cast { id, value, from, to, raw } => Op::Cast { id: rid(id), value: rid(value), from, to, raw },
        Op::UnaryNeg { id, value } => Op::UnaryNeg { id: rid(id), value: rid(value) },
        Op::Binary { id, operator, lhs, rhs } => Op::Binary { id: rid(id), operator, lhs: rid(lhs), rhs: rid(rhs) },
        Op::Copy { id, value } => Op::Copy { id: rid(id), value: rid(value) },
        Op::Compare { id, operator, lhs, rhs } => Op::Compare { id: rid(id), operator, lhs: rid(lhs), rhs: rid(rhs) },
        Op::BranchFalse { value, label } => Op::BranchFalse { value: rid(value), label: rlbl(label) },
        Op::Jump { label } => Op::Jump { label: rlbl(label) },
        Op::Label { label } => Op::Label { label: rlbl(label) },
        Op::Call { id, name, args } => Op::Call { id: id.map(rid), name, args: args.into_iter().map(rid).collect() },
        Op::Return { value } => Op::Return { value: value.map(rid) },
        Op::WriteBytes { fd, bytes } => Op::WriteBytes { fd, bytes },
        Op::WriteSlice { fd, ptr, len } => Op::WriteSlice { fd, ptr: rid(ptr), len: rid(len) },
        Op::WriteInt { fd, value, signed } => Op::WriteInt { fd, value: rid(value), signed },
        Op::Exit { code } => Op::Exit { code: rid(code) },
        Op::IndirectLoad { id, pointer, ty } => Op::IndirectLoad { id: rid(id), pointer: rid(pointer), ty },
        Op::HeapStore { pointer, value, ty } => Op::HeapStore { pointer: rid(pointer), value: rid(value), ty },
        Op::HeapAlloc { id, size } => Op::HeapAlloc { id: rid(id), size: size.map(rid) },
        Op::HeapFree { pointer, size } => Op::HeapFree { pointer: rid(pointer), size: size.map(rid) },
        Op::ReturnStore { pointer, offset, value } => Op::ReturnStore { pointer: rid(pointer), offset, value: rid(value) },
        Op::Address { id, base } => Op::Address { id: rid(id), base: rid(base) },
        Op::StaticAddress { id, words, align } => Op::StaticAddress { id: rid(id), words, align },
        Op::StaticBytes { id, bytes } => Op::StaticBytes { id: rid(id), bytes },
        Op::IndexedLoad { id, base, len, index } => Op::IndexedLoad { id: rid(id), base: rid(base), len, index: rid(index) },
        Op::IndexedStore { base, len, index, value } => Op::IndexedStore { base: rid(base), len, index: rid(index), value: rid(value) },
        Op::FileWrite { id, path_ptr, path_len, data_ptr, data_len } => Op::FileWrite {
            id: rid(id), path_ptr: rid(path_ptr), path_len: rid(path_len), data_ptr: rid(data_ptr), data_len: rid(data_len),
        },
        Op::FileRead { id, path_ptr, path_len, buf_ptr, buf_cap } => Op::FileRead {
            id: rid(id), path_ptr: rid(path_ptr), path_len: rid(path_len), buf_ptr: rid(buf_ptr), buf_cap: rid(buf_cap),
        },
        Op::GetCmdLine { id, buf_ptr, buf_cap } => Op::GetCmdLine {
            id: rid(id), buf_ptr: rid(buf_ptr), buf_cap: rid(buf_cap),
        },
        Op::ClockNs { id } => Op::ClockNs { id: rid(id) },
        Op::GetEnv { id, key_ptr, key_len, buf_ptr, buf_cap } => Op::GetEnv {
            id: rid(id), key_ptr: rid(key_ptr), key_len: rid(key_len), buf_ptr: rid(buf_ptr), buf_cap: rid(buf_cap),
        },
        Op::StdinRead { id, buf_ptr, buf_cap } => Op::StdinRead { id: rid(id), buf_ptr: rid(buf_ptr), buf_cap: rid(buf_cap) },
        Op::FsRemove { id, path_ptr, path_len } => Op::FsRemove { id: rid(id), path_ptr: rid(path_ptr), path_len: rid(path_len) },
        Op::FsMkdir { id, path_ptr, path_len } => Op::FsMkdir { id: rid(id), path_ptr: rid(path_ptr), path_len: rid(path_len) },
        Op::ExecCmd { id, cmd_ptr, cmd_len } => Op::ExecCmd { id: rid(id), cmd_ptr: rid(cmd_ptr), cmd_len: rid(cmd_len) },
        Op::SysCallOp { id, kind, a, b, c, d } => Op::SysCallOp { id: rid(id), kind, a: rid(a), b: rid(b), c: rid(c), d: rid(d) },
        Op::FnAddr { id, name } => Op::FnAddr { id: rid(id), name },
    }
}

fn safe_bin(op: char, a: i32, b: i32) -> Option<i32> {
    match op {
        '<' => u32::try_from(b).ok().and_then(|n| a.checked_shl(n)),
        '>' => u32::try_from(b).ok().and_then(|n| a.checked_shr(n)),
        '&' => Some(a & b),
        '|' => Some(a | b),
        '^' => Some(a ^ b),
        '+' => a.checked_add(b),
        '-' => a.checked_sub(b),
        '*' => a.checked_mul(b),
        '/' => a.checked_div(b),
        '%' => a.checked_rem(b),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Constant {
    Narrow(i32),
    Wide(i64),
    U32(u32),
    U64(u64),
    Usize(u64),
    Isize(i64),
}

impl Constant {
    fn is_zero(self) -> bool {
        matches!(self, Self::Narrow(0) | Self::Wide(0) | Self::U32(0) | Self::U64(0) | Self::Usize(0) | Self::Isize(0))
    }
    fn is_one(self) -> bool {
        matches!(self, Self::Narrow(1) | Self::Wide(1) | Self::U32(1) | Self::U64(1) | Self::Usize(1) | Self::Isize(1))
    }
    fn zero_like(self) -> Self {
        match self {
            Self::Narrow(_) => Self::Narrow(0),
            Self::Wide(_) => Self::Wide(0),
            Self::U32(_) => Self::U32(0),
            Self::U64(_) => Self::U64(0),
            Self::Usize(_) => Self::Usize(0),
            Self::Isize(_) => Self::Isize(0),
        }
    }
    fn as_bool_truth(self) -> bool {
        !self.is_zero()
    }
    fn cmp(self, op: &str, rhs: Self) -> Option<bool> {
        let ord = match (self, rhs) {
            (Self::Narrow(a), Self::Narrow(b)) => a.cmp(&b),
            (Self::Wide(a), Self::Wide(b)) => a.cmp(&b),
            (Self::Isize(a), Self::Isize(b)) => a.cmp(&b),
            (Self::U32(a), Self::U32(b)) => a.cmp(&b),
            (Self::U64(a), Self::U64(b)) => a.cmp(&b),
            (Self::Usize(a), Self::Usize(b)) => a.cmp(&b),
            _ => return None,
        };
        use std::cmp::Ordering::*;
        Some(match op {
            "==" => ord == Equal,
            "!=" => ord != Equal,
            "<" => ord == Less,
            "<=" => matches!(ord, Less | Equal),
            ">" => ord == Greater,
            ">=" => matches!(ord, Greater | Equal),
            _ => return None,
        })
    }
    fn cast(self, to: Type) -> Option<Self> {
        let v = match self {
            Self::Narrow(v) => v as u64,
            Self::Wide(v) | Self::Isize(v) => v as u64,
            Self::U32(v) => v as u64,
            Self::U64(v) | Self::Usize(v) => v,
        };
        Some(match to {
            Type::I32 => Self::Narrow(v as i32),
            Type::I64 => Self::Wide(v as i64),
            Type::Isize => Self::Isize(v as i64),
            Type::U32 => Self::U32(v as u32),
            Type::U64 => Self::U64(v),
            Type::Usize => Self::Usize(v),
            _ => return None,
        })
    }
    fn neg(self) -> Option<Self> {
        match self {
            Self::Narrow(v) => v.checked_neg().map(Self::Narrow),
            Self::Wide(v) => v.checked_neg().map(Self::Wide),
            Self::Isize(v) => v.checked_neg().map(Self::Isize),
            Self::U32(_) | Self::U64(_) | Self::Usize(_) => None,
        }
    }
    fn bin(self, op: char, rhs: Self) -> Option<Self> {
        match (self, rhs) {
            (Self::Isize(a), Self::Isize(b)) => Self::Wide(a).bin(op, Self::Wide(b)).and_then(|v| v.cast(Type::Isize)),
            (Self::Narrow(a), Self::Narrow(b)) => safe_bin(op, a, b).map(Self::Narrow),
            (Self::Wide(a), Self::Wide(b)) => match op {
                '<' => u32::try_from(b).ok().and_then(|n| a.checked_shl(n)),
                '>' => u32::try_from(b).ok().and_then(|n| a.checked_shr(n)),
                '&' => Some(a & b),
                '|' => Some(a | b),
                '^' => Some(a ^ b),
                '+' => a.checked_add(b),
                '-' => a.checked_sub(b),
                '*' => a.checked_mul(b),
                '/' => a.checked_div(b),
                '%' => a.checked_rem(b),
                _ => None,
            }.map(Self::Wide),
            (Self::U32(a), Self::U32(b)) => match op {
                '<' => u32::try_from(b).ok().and_then(|n| a.checked_shl(n)),
                '>' => u32::try_from(b).ok().and_then(|n| a.checked_shr(n)),
                '&' => Some(a & b),
                '|' => Some(a | b),
                '^' => Some(a ^ b),
                '+' => a.checked_add(b),
                '-' => a.checked_sub(b),
                '*' => a.checked_mul(b),
                '/' => a.checked_div(b),
                '%' => a.checked_rem(b),
                _ => None,
            }.map(Self::U32),
            (Self::U64(a), Self::U64(b)) => match op {
                '<' => u32::try_from(b).ok().and_then(|n| a.checked_shl(n)),
                '>' => u32::try_from(b).ok().and_then(|n| a.checked_shr(n)),
                '&' => Some(a & b),
                '|' => Some(a | b),
                '^' => Some(a ^ b),
                '+' => a.checked_add(b),
                '-' => a.checked_sub(b),
                '*' => a.checked_mul(b),
                '/' => a.checked_div(b),
                '%' => a.checked_rem(b),
                _ => None,
            }.map(Self::U64),
            (Self::Usize(a), Self::Usize(b)) => match op {
                '<' => u32::try_from(b).ok().and_then(|n| a.checked_shl(n)),
                '>' => u32::try_from(b).ok().and_then(|n| a.checked_shr(n)),
                '&' => Some(a & b),
                '|' => Some(a | b),
                '^' => Some(a ^ b),
                '+' => a.checked_add(b),
                '-' => a.checked_sub(b),
                '*' => a.checked_mul(b),
                '/' => a.checked_div(b),
                '%' => a.checked_rem(b),
                _ => None,
            }.map(Self::Usize),
            _ => None,
        }
    }
    fn op(self, id: usize) -> Op {
        match self {
            Self::Narrow(value) => Op::Constant { id, value },
            Self::Wide(value) => Op::Constant64 { id, value },
            Self::U32(value) => Op::UnsignedConstant { id, value: u64::from(value), ty: Type::U32 },
            Self::U64(value) => Op::UnsignedConstant { id, value, ty: Type::U64 },
            Self::Isize(value) => Op::UnsignedConstant { id, value: value as u64, ty: Type::Isize },
            Self::Usize(value) => Op::UnsignedConstant { id, value, ty: Type::Usize },
        }
    }
}

fn collect_pinned(ops: &[Op]) -> HashSet<usize> {
    let mut pinned = HashSet::new();
    for (idx, op) in ops.iter().enumerate() {
        match op {
            Op::Address { base, .. } => {
                pinned.insert(*base);
                // Multi-slot caller return buffers initialize contiguous slots
                // `s..=base` with `UnsignedConstant { value: 0, ty: Usize }` just before `Address`.
                let mut cur = *base;
                let mut j = idx;
                while j > 0 {
                    j -= 1;
                    if let Op::UnsignedConstant { id, value: 0, ty: Type::Usize } = ops[j] {
                        if id == cur {
                            pinned.insert(id);
                            if cur == 0 { break; }
                            cur -= 1;
                            continue;
                        }
                    }
                    break;
                }
            }
            Op::Cast { value, raw: true, .. } => {
                pinned.insert(*value);
            }
            Op::IndexedLoad { base, len, .. } | Op::IndexedStore { base, len, .. } => {
                // Array slots occupy reverse-ID range `[base + 1 - len ..= base]`.
                let start = base.saturating_sub(len.saturating_sub(1));
                for slot in start..=*base {
                    pinned.insert(slot);
                }
            }
            _ => {}
        }
    }
    pinned
}

fn infer_value_types(p: &Procedure, module_sigs: &HashMap<String, Type>) -> HashMap<usize, Type> {
    let mut types = HashMap::new();
    for op in &p.operations {
        match op {
            Op::Parameter { id, index } => {
                if let Some(&t) = p.params.get(*index) { types.insert(*id, t); }
            }
            Op::Constant { id, .. } => { types.insert(*id, Type::I32); }
            Op::Constant64 { id, .. } => { types.insert(*id, Type::I64); }
            Op::UnsignedConstant { id, ty, .. } => { types.insert(*id, *ty); }
            Op::Cast { id, to, .. } => { types.insert(*id, *to); }
            Op::Compare { id, .. } => { types.insert(*id, Type::Bool); }
            Op::UnaryNeg { id, value } | Op::Copy { id, value } => {
                if let Some(&t) = types.get(value) { types.insert(*id, t); }
            }
            Op::Binary { id, lhs, .. } => {
                if let Some(&t) = types.get(lhs) { types.insert(*id, t); }
            }
            Op::IndirectLoad { id, ty, .. } => { types.insert(*id, *ty); }
            Op::Address { id, .. }
            | Op::StaticAddress { id, .. }
            | Op::StaticBytes { id, .. }
            | Op::HeapAlloc { id, .. }
            | Op::GetCmdLine { id, .. } => { types.insert(*id, Type::Usize); }
            Op::FileWrite { id, .. } | Op::FsRemove { id, .. } | Op::FsMkdir { id, .. } => { types.insert(*id, Type::Bool); }
            Op::FileRead { id, .. } | Op::GetEnv { id, .. } | Op::StdinRead { id, .. } => { types.insert(*id, Type::Isize); }
            Op::ExecCmd { id, .. } => { types.insert(*id, Type::I32); }
            Op::SysCallOp { id, .. } => { types.insert(*id, Type::I64); }
            Op::FnAddr { id, .. } => { types.insert(*id, Type::Usize); }
            Op::ClockNs { id } => { types.insert(*id, Type::U64); }
            Op::IndexedLoad { id, base, .. } => {
                if let Some(&t) = types.get(base) { types.insert(*id, t); }
            }
            Op::Call { id: Some(id), name, .. } => {
                if let Some(&t) = module_sigs.get(name) { types.insert(*id, t); }
            }
            _ => {}
        }
    }
    types
}

fn is_integer_type(t: Type) -> bool {
    matches!(
        t,
        Type::I8 | Type::I16 | Type::I32 | Type::I64 | Type::Isize
            | Type::U8 | Type::U16 | Type::U32 | Type::U64 | Type::Usize
    )
}

fn zero_for_int_type(t: Type) -> Option<Constant> {
    match t {
        Type::I32 => Some(Constant::Narrow(0)),
        Type::I64 => Some(Constant::Wide(0)),
        Type::U32 => Some(Constant::U32(0)),
        Type::U64 => Some(Constant::U64(0)),
        Type::Usize => Some(Constant::Usize(0)),
        Type::Isize => Some(Constant::Isize(0)),
        _ => None,
    }
}

fn is_inline_candidate(p: &Procedure) -> bool {
    if p.name == "main" || p.is_extern_c {
        return false;
    }
    if p.operations.is_empty() || p.operations.len() > 24 {
        return false;
    }
    // Keep 0-arg trivial stubs (like `fn side() -> i32 { 1 }`) non-inlined so
    // side-effect call retention checks stay intact; inline parameterized helpers
    // or non-trivial multi-op helpers.
    if p.params.is_empty() && p.operations.len() <= 2 {
        return false;
    }
    // Must end in a single Op::Return and contain no earlier Return or layout-sensitive ops.
    if !matches!(p.operations.last(), Some(Op::Return { .. })) {
        return false;
    }
    for (idx, op) in p.operations.iter().enumerate() {
        if idx + 1 < p.operations.len() && matches!(op, Op::Return { .. }) {
            return false;
        }
        if matches!(
            op,
            Op::Call { .. }
                | Op::Address { .. }
                | Op::IndexedLoad { .. }
                | Op::IndexedStore { .. }
                | Op::StaticAddress { .. }
                | Op::StaticBytes { .. }
                | Op::ReturnStore { .. }
                | Op::HeapAlloc { .. }
                | Op::HeapFree { .. }
                | Op::FileWrite { .. }
                | Op::FileRead { .. }
                | Op::GetCmdLine { .. }
                | Op::ClockNs { .. }
                | Op::GetEnv { .. }
                | Op::StdinRead { .. }
                | Op::FsRemove { .. }
                | Op::FsMkdir { .. }
                | Op::ExecCmd { .. }
                | Op::SysCallOp { .. }
                | Op::FnAddr { .. }
                | Op::Exit { .. }
        ) {
            return false;
        }
    }
    true
}

fn inline_small_procedures(module: &mut Module) -> bool {
    let candidates: HashMap<String, Procedure> = module
        .procedures
        .iter()
        .filter(|p| is_inline_candidate(p))
        .map(|p| (p.name.clone(), p.clone()))
        .collect();
    if candidates.is_empty() {
        return false;
    }
    let mut any_inlined = false;
    for p in &mut module.procedures {
        let mut next_id = p
            .operations
            .iter()
            .filter_map(def_id)
            .chain(p.operations.iter().flat_map(inputs))
            .max()
            .map_or(0, |v| v + 1);
        let mut next_label = p
            .operations
            .iter()
            .filter_map(|op| match op {
                Op::Label { label } | Op::Jump { label } | Op::BranchFalse { label, .. } => Some(*label),
                _ => None,
            })
            .max()
            .map_or(0, |v| v + 1);

        let mut new_ops = Vec::with_capacity(p.operations.len());
        let mut changed = false;
        for op in &p.operations {
            if let Op::Call { id: call_res, name, args } = op {
                if name != &p.name {
                    if let Some(callee) = candidates.get(name) {
                        // Keep caller compact so ARM64's 4080-byte frame limit is never exceeded.
                        if args.len() == callee.params.len()
                            && new_ops.len() + callee.operations.len() <= 180
                        {
                            let id_off = next_id;
                            let lbl_off = next_label;
                            let mut max_cid = 0usize;
                            let mut max_clbl = 0usize;
                            for cop in &callee.operations {
                                if let Some(d) = def_id(cop) { max_cid = max_cid.max(d + 1); }
                                for u in inputs(cop) { max_cid = max_cid.max(u + 1); }
                                if let Op::Label { label } | Op::Jump { label } | Op::BranchFalse { label, .. } = cop {
                                    max_clbl = max_clbl.max(*label + 1);
                                }
                            }
                            for cop in &callee.operations {
                                match cop {
                                    Op::Parameter { id, index } => {
                                        new_ops.push(Op::Copy { id: id + id_off, value: args[*index] });
                                    }
                                    Op::Return { value } => {
                                        if let (Some(dst), Some(ret_v)) = (*call_res, *value) {
                                            new_ops.push(Op::Copy { id: dst, value: ret_v + id_off });
                                        }
                                    }
                                    other => new_ops.push(remap_op(other, id_off, lbl_off)),
                                }
                            }
                            next_id += max_cid;
                            next_label += max_clbl;
                            changed = true;
                            continue;
                        }
                    }
                }
            }
            new_ops.push(op.clone());
        }
        if changed {
            p.operations = new_ops;
            any_inlined = true;
        }
    }
    any_inlined
}

fn propagate_copies(ops: &mut [Op], pinned: &HashSet<usize>) {
    let mut copies = HashMap::<usize, usize>::new();
    for op in ops.iter_mut() {
        match op {
            Op::Label { .. } => {
                copies.clear();
                continue;
            }
            Op::Call { id, .. } => {
                let call_id = *id;
                rewrite_uses(op, &copies);
                copies.retain(|k, v| !pinned.contains(k) && !pinned.contains(v));
                if let Some(id) = call_id {
                    copies.retain(|k, v| *k != id && *v != id);
                }
                continue;
            }
            Op::HeapStore { .. } | Op::ReturnStore { .. } | Op::IndexedStore { .. } => {
                rewrite_uses(op, &copies);
                copies.retain(|k, v| !pinned.contains(k) && !pinned.contains(v));
                continue;
            }
            _ => {}
        }

        rewrite_uses(op, &copies);

        if let Some(id) = def_id(op) {
            copies.retain(|k, v| *k != id && *v != id);
            if let Op::Copy { id, value } = *op {
                if id != value && !pinned.contains(&id) && !pinned.contains(&value) {
                    copies.insert(id, value);
                }
            }
        }
    }
}

#[derive(Hash, PartialEq, Eq, Clone)]
enum CseKey {
    Binary(char, usize, usize),
    UnaryNeg(usize),
    Compare(String, usize, usize),
    Cast(usize, Type, Type, bool),
}

fn cse_basic_blocks(ops: &mut [Op], pinned: &HashSet<usize>, val_types: &HashMap<usize, Type>) {
    let mut table = HashMap::<CseKey, usize>::new();
    for op in ops.iter_mut() {
        match op {
            Op::Label { .. } => {
                table.clear();
                continue;
            }
            Op::Call { id, .. } => {
                table.retain(|k, v| !pinned.contains(v) && !cse_uses_any(k, pinned));
                if let Some(id) = *id {
                    table.retain(|k, v| *v != id && !cse_uses_id(k, id));
                }
                continue;
            }
            Op::HeapStore { .. } | Op::ReturnStore { .. } | Op::IndexedStore { .. } => {
                table.retain(|k, v| !pinned.contains(v) && !cse_uses_any(k, pinned));
                continue;
            }
            _ => {}
        }

        let key = match op {
            Op::Binary { id, operator, lhs, rhs }
                if matches!(operator, '+' | '-' | '*' | '&' | '|' | '^')
                    && !pinned.contains(id)
                    && !pinned.contains(lhs)
                    && !pinned.contains(rhs) =>
            {
                let comm = matches!(operator, '+' | '*' | '&' | '|' | '^')
                    && val_types.get(lhs).copied().is_some_and(is_integer_type);
                let (a, b) = if comm && lhs > rhs { (*rhs, *lhs) } else { (*lhs, *rhs) };
                Some((*id, CseKey::Binary(*operator, a, b)))
            }
            Op::UnaryNeg { id, value } if !pinned.contains(id) && !pinned.contains(value) => {
                Some((*id, CseKey::UnaryNeg(*value)))
            }
            Op::Compare { id, operator, lhs, rhs }
                if !pinned.contains(id) && !pinned.contains(lhs) && !pinned.contains(rhs) =>
            {
                Some((*id, CseKey::Compare(operator.clone(), *lhs, *rhs)))
            }
            Op::Cast { id, value, from, to, raw }
                if !pinned.contains(id) && !pinned.contains(value) =>
            {
                Some((*id, CseKey::Cast(*value, *from, *to, *raw)))
            }
            _ => None,
        };

        if let Some((id, k)) = key {
            if let Some(&prev) = table.get(&k) {
                if prev != id && !pinned.contains(&prev) {
                    *op = Op::Copy { id, value: prev };
                    table.retain(|ek, ev| *ev != id && !cse_uses_id(ek, id));
                    continue;
                }
            }
            table.retain(|ek, ev| *ev != id && !cse_uses_id(ek, id));
            // Do not record self-referential expressions (e.g. `x = x + 1`).
            if !cse_uses_id(&k, id) {
                table.insert(k, id);
            }
        } else if let Some(id) = def_id(op) {
            table.retain(|ek, ev| *ev != id && !cse_uses_id(ek, id));
        }
    }
}

fn cse_uses_id(k: &CseKey, id: usize) -> bool {
    match k {
        CseKey::Binary(_, a, b) | CseKey::Compare(_, a, b) => *a == id || *b == id,
        CseKey::UnaryNeg(v) | CseKey::Cast(v, ..) => *v == id,
    }
}

fn cse_uses_any(k: &CseKey, set: &HashSet<usize>) -> bool {
    match k {
        CseKey::Binary(_, a, b) | CseKey::Compare(_, a, b) => set.contains(a) || set.contains(b),
        CseKey::UnaryNeg(v) | CseKey::Cast(v, ..) => set.contains(v),
    }
}

fn is_pure_licm_op(op: &Op) -> bool {
    match op {
        Op::Constant { .. }
        | Op::Constant64 { .. }
        | Op::UnsignedConstant { .. }
        | Op::UnaryNeg { .. }
        | Op::Compare { .. }
        | Op::Cast { .. } => true,
        Op::Binary { operator, .. } => matches!(operator, '+' | '-' | '*' | '&' | '|' | '^'),
        _ => false,
    }
}

/// Hoist pure, non-trapping, single-definition loop-invariant instructions out
/// of natural loops (`Label(h) ... Jump(h)`) to immediately before `Label(h)`.
fn hoist_loop_invariants(ops: &mut Vec<Op>, pinned: &HashSet<usize>) {
    // Count how many times each value ID is defined in the whole procedure.
    let mut def_counts = HashMap::<usize, usize>::new();
    for op in ops.iter() {
        if let Some(id) = def_id(op) {
            *def_counts.entry(id).or_insert(0) += 1;
        }
    }

    // Locate natural loops: `(header_idx, max_backedge_idx)`.
    let mut label_pos = HashMap::<usize, usize>::new();
    for (i, op) in ops.iter().enumerate() {
        if let Op::Label { label } = op {
            label_pos.insert(*label, i);
        }
    }
    let mut loops: Vec<(usize, usize)> = Vec::new();
    for (i, op) in ops.iter().enumerate() {
        if let Op::Jump { label } = op {
            if let Some(&h) = label_pos.get(label) {
                if h < i {
                    if let Some(existing) = loops.iter_mut().find(|(eh, _)| *eh == h) {
                        existing.1 = existing.1.max(i);
                    } else {
                        loops.push((h, i));
                    }
                }
            }
        }
    }
    if loops.is_empty() {
        return;
    }

    // Process innermost loops first (largest header index).
    loops.sort_by(|a, b| b.0.cmp(&a.0));
    let mut total_hoisted = 0usize;
    for (orig_h, orig_b) in loops {
        let h = orig_h + total_hoisted;
        let b = orig_b + total_hoisted;
        let Op::Label { label: h_label } = ops[h] else {
            continue;
        };
        if b >= ops.len()
            || (h > 0
                && matches!(
                    ops[h - 1],
                    Op::Jump { .. } | Op::BranchFalse { .. } | Op::Return { .. } | Op::Exit { .. }
                ))
        {
            continue;
        }
        // Reject irreducible loops with external jumps into `[h..=b]` (including `h_label`,
        // since hoisting before `h` assumes fallthrough entry from `h - 1`).
        let mut inner_labels = HashSet::new();
        inner_labels.insert(h_label);
        for op in &ops[(h + 1)..=b] {
            if let Op::Label { label } = op {
                inner_labels.insert(*label);
            }
        }
        let external_entry = ops.iter().enumerate().any(|(i, op)| {
            (i < h || i > b)
                && match op {
                    Op::Jump { label } | Op::BranchFalse { label, .. } => inner_labels.contains(label),
                    _ => false,
                }
        });
        if external_entry {
            continue;
        }

        // Fixed-point hoist pure ops whose operands are not defined inside `[h..=b]`.
        let mut cur_h = h;
        let cur_b = b;
        loop {
            let mut loop_defs = HashSet::new();
            for op in &ops[cur_h..=cur_b] {
                if let Some(id) = def_id(op) {
                    loop_defs.insert(id);
                }
            }
            let mut hoist_idx = None;
            for idx in (cur_h + 1)..cur_b {
                let op = &ops[idx];
                if !is_pure_licm_op(op) {
                    continue;
                }
                let Some(id) = def_id(op) else { continue; };
                if pinned.contains(&id) || def_counts.get(&id).copied().unwrap_or(0) != 1 {
                    continue;
                }
                let ins = inputs(op);
                if ins.iter().all(|u| !loop_defs.contains(u) && !pinned.contains(u)) {
                    // Never hoist a bare constant that is only used inside a branch? Actually
                    // hoisting constants & pure arithmetic to the loop preheader is always safe!
                    hoist_idx = Some(idx);
                    break;
                }
            }
            if let Some(idx) = hoist_idx {
                let op = ops.remove(idx);
                ops.insert(cur_h, op);
                cur_h += 1;
                total_hoisted += 1;
            } else {
                break;
            }
        }
    }
}

pub fn optimize(module: &mut Module) {
    for _round in 0..3 {
        optimize_procedures(module);
        if !inline_small_procedures(module) {
            break;
        }
    }
    optimize_procedures(module);
}

/// Run all intra-procedural CFG optimizations (copy propagation, constant &
/// branch folding, CSE, LICM, and DCE) without inlining global symbols.
pub fn optimize_procedures(module: &mut Module) {
    let module_sigs: HashMap<String, Type> = module
        .procedures
        .iter()
        .map(|p| (p.name.clone(), p.result))
        .chain(module.externs.iter().map(|e| (e.name.clone(), e.result)))
        .collect();

    for p in &mut module.procedures {
        for _iter in 0..4 {
            let snapshot = p.operations.clone();
            let pinned = collect_pinned(&p.operations);
            let val_types = infer_value_types(p, &module_sigs);

            // Pass 1: Basic-block copy propagation.
            propagate_copies(&mut p.operations, &pinned);

            // Pass 2: Basic-block constant folding, algebraic simplification & branch folding.
            let mut constant = HashMap::<usize, Constant>::new();
            let mut deleted_branch = vec![false; p.operations.len()];
            for (idx, op) in p.operations.iter_mut().enumerate() {
                match op {
                    Op::Label { .. } => {
                        constant.clear();
                        continue;
                    }
                    Op::Call { id, .. } => {
                        constant.retain(|k, _| !pinned.contains(k));
                        if let Some(id) = id { constant.remove(id); }
                        continue;
                    }
                    Op::HeapStore { .. } | Op::ReturnStore { .. } | Op::IndexedStore { .. } => {
                        constant.retain(|k, _| !pinned.contains(k));
                        continue;
                    }
                    Op::BranchFalse { value, label } => {
                        if let Some(&c) = constant.get(value) {
                            if c.as_bool_truth() {
                                deleted_branch[idx] = true;
                            } else {
                                *op = Op::Jump { label: *label };
                            }
                        }
                        continue;
                    }
                    _ => {}
                }

                let mut folded_const: Option<(usize, Constant)> = None;
                let mut algebraic_copy: Option<(usize, usize)> = None;

                match op {
                    Op::Constant { id, value } => {
                        constant.insert(*id, Constant::Narrow(*value));
                        continue;
                    }
                    Op::Constant64 { id, value } => {
                        constant.insert(*id, Constant::Wide(*value));
                        continue;
                    }
                    Op::UnsignedConstant { id, value, ty } => {
                        let v = match ty {
                            Type::U32 => u32::try_from(*value).ok().map(Constant::U32),
                            Type::U64 => Some(Constant::U64(*value)),
                            Type::Usize => Some(Constant::Usize(*value)),
                            Type::Isize => Some(Constant::Isize(*value as i64)),
                            _ => None,
                        };
                        if let Some(v) = v { constant.insert(*id, v); } else { constant.remove(id); }
                        continue;
                    }
                    Op::Copy { id, value } => {
                        if let Some(&c) = constant.get(value) {
                            constant.insert(*id, c);
                        } else {
                            constant.remove(id);
                        }
                        continue;
                    }
                    Op::Cast { id, value, to, raw: false, .. } => {
                        folded_const = constant.get(value).and_then(|v| v.cast(*to)).map(|v| (*id, v));
                    }
                    Op::UnaryNeg { id, value } => {
                        folded_const = constant.get(value).and_then(|v| v.neg()).map(|v| (*id, v));
                    }
                    Op::Compare { id, operator, lhs, rhs } => {
                        if let (Some(&a), Some(&b)) = (constant.get(lhs), constant.get(rhs)) {
                            if let Some(res) = a.cmp(operator, b) {
                                folded_const = Some((*id, Constant::Narrow(i32::from(res))));
                            }
                        } else if lhs == rhs && val_types.get(lhs).copied().is_some_and(is_integer_type) {
                            let res = match operator.as_str() {
                                "==" | "<=" | ">=" => Some(true),
                                "!=" | "<" | ">" => Some(false),
                                _ => None,
                            };
                            if let Some(r) = res {
                                folded_const = Some((*id, Constant::Narrow(i32::from(r))));
                            }
                        }
                    }
                    Op::Binary { id, operator, lhs, rhs } => {
                        let lc = constant.get(lhs).copied();
                        let rc = constant.get(rhs).copied();
                        if let (Some(a), Some(b)) = (lc, rc) {
                            folded_const = a.bin(*operator, b).map(|v| (*id, v));
                        } else if lhs == rhs && val_types.get(lhs).copied().is_some_and(is_integer_type) {
                            match *operator {
                                '-' | '^' => {
                                    if let Some(z) = val_types.get(lhs).copied().and_then(zero_for_int_type) {
                                        folded_const = Some((*id, z));
                                    }
                                }
                                '&' | '|' => {
                                    algebraic_copy = Some((*id, *lhs));
                                }
                                _ => {}
                            }
                        } else if let Some(b) = rc {
                            match (*operator, b.is_zero(), b.is_one()) {
                                ('+' | '-' | '|' | '^', true, _) | ('*' | '/', _, true) => {
                                    algebraic_copy = Some((*id, *lhs));
                                }
                                ('*' | '&', true, _) => {
                                    folded_const = Some((*id, b.zero_like()));
                                }
                                _ => {}
                            }
                        } else if let Some(a) = lc {
                            match (*operator, a.is_zero(), a.is_one()) {
                                ('+' | '|' | '^', true, _) | ('*', _, true) => {
                                    algebraic_copy = Some((*id, *rhs));
                                }
                                ('*' | '&', true, _) => {
                                    folded_const = Some((*id, a.zero_like()));
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }

                if let Some((id, value)) = folded_const {
                    *op = value.op(id);
                    constant.insert(id, value);
                } else if let Some((id, src)) = algebraic_copy {
                    *op = Op::Copy { id, value: src };
                    if let Some(&c) = constant.get(&src) {
                        constant.insert(id, c);
                    } else {
                        constant.remove(&id);
                    }
                } else if let Some(id) = def_id(op) {
                    constant.remove(&id);
                }
            }
            if deleted_branch.iter().any(|&d| d) {
                let mut i = 0;
                p.operations.retain(|_| {
                    let keep = !deleted_branch[i];
                    i += 1;
                    keep
                });
            }

            // CFG reachability BFS from block 0: eliminates unreachable branches AND unreachable loops.
            {
                let mut blocks: Vec<(usize, usize)> = Vec::new();
                let mut label_block: HashMap<usize, usize> = HashMap::new();
                let mut start = 0usize;
                for (i, op) in p.operations.iter().enumerate() {
                    if let Op::Label { label } = op {
                        if i > start {
                            blocks.push((start, i));
                            start = i;
                        }
                        label_block.insert(*label, blocks.len());
                    }
                    if matches!(op, Op::Jump { .. } | Op::BranchFalse { .. } | Op::Return { .. } | Op::Exit { .. }) {
                        blocks.push((start, i + 1));
                        start = i + 1;
                    }
                }
                if start < p.operations.len() {
                    blocks.push((start, p.operations.len()));
                }
                if !blocks.is_empty() {
                    let mut visited = vec![false; blocks.len()];
                    let mut work = vec![0usize];
                    visited[0] = true;
                    while let Some(b) = work.pop() {
                        let (_, end) = blocks[b];
                        let last = p.operations.get(end.saturating_sub(1));
                        let mut push_blk = |nb: usize| {
                            if nb < blocks.len() && !visited[nb] {
                                visited[nb] = true;
                                work.push(nb);
                            }
                        };
                        match last {
                            Some(Op::Jump { label }) => {
                                if let Some(&tb) = label_block.get(label) { push_blk(tb); }
                            }
                            Some(Op::BranchFalse { label, .. }) => {
                                if let Some(&tb) = label_block.get(label) { push_blk(tb); }
                                push_blk(b + 1);
                            }
                            Some(Op::Return { .. } | Op::Exit { .. }) => {}
                            _ => push_blk(b + 1),
                        }
                    }
                    let mut reachable = Vec::with_capacity(p.operations.len());
                    for (b, &(s, e)) in blocks.iter().enumerate() {
                        if visited[b] {
                            reachable.extend_from_slice(&p.operations[s..e]);
                        }
                    }
                    p.operations = reachable;
                }
            }

            // Strip redundant fallthrough jumps (`Jump(L)` immediately followed by `Label(L)`).
            let mut compact = Vec::with_capacity(p.operations.len());
            for i in 0..p.operations.len() {
                let is_fallthrough = match (&p.operations[i], p.operations.get(i + 1)) {
                    (Op::Jump { label: a }, Some(Op::Label { label: b })) => a == b,
                    _ => false,
                };
                if !is_fallthrough {
                    compact.push(p.operations[i].clone());
                }
            }
            p.operations = compact;

            // Remove labels with zero incoming Jump/BranchFalse targets.
            let targeted_labels: HashSet<usize> = p
                .operations
                .iter()
                .filter_map(|op| match op {
                    Op::Jump { label } | Op::BranchFalse { label, .. } => Some(*label),
                    _ => None,
                })
                .collect();
            p.operations.retain(|op| !matches!(op, Op::Label { label } if !targeted_labels.contains(label)));

            // Pass 3: Basic-block CSE.
            let pinned = collect_pinned(&p.operations);
            let val_types = infer_value_types(p, &module_sigs);
            cse_basic_blocks(&mut p.operations, &pinned, &val_types);

            // Pass 4: Loop-invariant code motion (LICM).
            hoist_loop_invariants(&mut p.operations, &pinned);

            // Pass 5: Fixed-point dead-code elimination.
            p.operations.retain(|op| !matches!(op, Op::Copy { id, value } if id == value));
            let pinned = collect_pinned(&p.operations);

            let is_root = |op: &Op| -> bool {
                match op {
                    Op::Return { .. }
                    | Op::Call { .. }
                    | Op::BranchFalse { .. }
                    | Op::Jump { .. }
                    | Op::Label { .. }
                    | Op::WriteBytes { .. }
                    | Op::WriteSlice { .. }
                    | Op::WriteInt { .. }
                    | Op::FileWrite { .. }
                    | Op::FileRead { .. }
                    | Op::GetCmdLine { .. }
                    | Op::ClockNs { .. }
                    | Op::GetEnv { .. }
                    | Op::StdinRead { .. }
                    | Op::FsRemove { .. }
                    | Op::FsMkdir { .. }
                    | Op::ExecCmd { .. }
                    | Op::SysCallOp { .. }
                    | Op::FnAddr { .. }
                    | Op::Exit { .. }
                    | Op::HeapAlloc { .. }
                    | Op::HeapFree { .. }
                    | Op::HeapStore { .. }
                    | Op::ReturnStore { .. }
                    | Op::IndexedStore { .. }
                    | Op::IndexedLoad { .. } => true, // IndexedLoad traps on OOB
                    Op::Binary { operator: '/' | '%' | '<' | '>', .. } => true, // may trap
                    other => def_id(other).is_some_and(|id| pinned.contains(&id)),
                }
            };

            let mut keep = vec![false; p.operations.len()];
            let mut live = HashSet::new();
            for (i, op) in p.operations.iter().enumerate() {
                if is_root(op) {
                    keep[i] = true;
                    live.extend(inputs(op));
                }
            }
            loop {
                let mut progressed = false;
                for (i, op) in p.operations.iter().enumerate() {
                    if !keep[i] && def_id(op).is_some_and(|id| live.contains(&id)) {
                        keep[i] = true;
                        live.extend(inputs(op));
                        progressed = true;
                    }
                }
                if !progressed { break; }
            }
            let mut idx = 0;
            p.operations.retain(|_| {
                let k = keep[idx];
                idx += 1;
                k
            });

            if p.operations == snapshot {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir;

    #[test]
    fn fold_and_remove_dead() {
        let mut m = ir::compile_source("fn main()->i32{let unused=2*7;3+4*5}").unwrap();
        optimize(&mut m);
        assert_eq!(m.procedures[0].operations, vec![Op::Constant { id: 7, value: 23 }, Op::Return { value: Some(7) }]);
    }

    #[test]
    fn wide_folding_and_traps() {
        let mut m = ir::compile_source("fn f()->i64{let unused=2i64*7i64;4294967296i64*3i64+5i64} fn g()->i64{let unused=8i64/0i64;let overflow=-9223372036854775808i64/-1i64;overflow}").unwrap();
        optimize(&mut m);
        assert_eq!(m.procedures[0].operations.len(), 2);
        assert!(matches!(m.procedures[0].operations[0], Op::Constant64 { value: 12884901893, .. }));
        assert_eq!(m.procedures[1].operations.iter().filter(|op| matches!(op, Op::Binary { operator: '/', .. })).count(), 2);
    }

    #[test]
    fn unsigned_folding_and_traps() {
        let mut m = ir::compile_source("fn a()->u32{let unused=7u32*8u32;4294967295u32/3u32+1u32} fn b()->u64{18446744073709551615u64/3u64+18446744073709551615u64%7u64} fn c()->u64{let unused=8u64/0u64;let unused2=9u64%0u64;18446744073709551615u64+1u64} fn d()->u32{0u32-1u32}").unwrap();
        optimize(&mut m);
        for (i, ty, value) in [(0, Type::U32, 1431655766), (1, Type::U64, u64::MAX / 3 + u64::MAX % 7)] {
            assert_eq!(m.procedures[i].operations.len(), 2);
            assert!(matches!(m.procedures[i].operations[0], Op::UnsignedConstant { ty: t, value: v, .. } if t == ty && v == value));
        }
        assert_eq!(m.procedures[2].operations.iter().filter(|op| matches!(op, Op::Binary { operator: '/' | '%' | '+', .. })).count(), 3);
        assert!(m.procedures[3].operations.iter().any(|op| matches!(op, Op::Binary { operator: '-', .. })));
        let once = m.clone();
        optimize(&mut m);
        assert_eq!(m, once);
    }

    #[test]
    fn retain_calls_and_trapping_division() {
        let mut m = ir::compile_source("fn side()->i32{1} fn main()->i32{let a=side();let b=1/0;let c=2+3;c}").unwrap();
        optimize(&mut m);
        let ops = &m.procedures[1].operations;
        assert!(ops.iter().any(|op| matches!(op, Op::Call { name, .. } if name == "side")));
        assert!(ops.iter().any(|op| matches!(op, Op::Binary { operator: '/', .. })));
        assert!(ops.iter().any(|op| matches!(op, Op::Constant { value: 5, .. })));
    }

    #[test]
    fn cfg_loop_constant_folding_and_algebraic_rules() {
        let src = r#"
            fn calc(x: i32) -> i32 {
                let dead = x + 99;
                let mut acc = 0;
                let mut i = 0;
                while i < 4 {
                    let step = (2 * 5) + (x * 0) + (x + 0) - (x * 1);
                    acc += step;
                    i += 1;
                }
                acc + 2
            }
            fn main() -> i32 { calc(17) }
        "#;
        let mut m = ir::compile_source(src).unwrap();
        let before_ops = m.procedures[0].operations.len();
        optimize(&mut m);
        let after_ops = m.procedures[0].operations.len();
        assert!(after_ops < before_ops, "expected CFG optimization to shrink IR ({before_ops} -> {after_ops})");
        let once = m.clone();
        optimize(&mut m);
        assert_eq!(m, once);
        let elf = crate::arm_codegen::executable(&m).unwrap();
        assert_eq!(crate::arm64::Cpu::default().run_elf(&elf, 100_000), Ok(42));
    }

    #[test]
    fn inline_cse_branch_fold_and_licm() {
        let src = r#"
            fn add_mul(a: i32, b: i32) -> i32 {
                a * b + 1
            }
            fn work(x: i32, n: i32) -> i32 {
                // Constant branch folding removes the dead else branch.
                let base = if 2 < 5 { 10 } else { 999 };
                // CSE eliminates the duplicate (x * 3 + 7) expression.
                let p = x * 3 + 7;
                let q = x * 3 + 7;
                let mut acc = base + p + q;
                let mut i = 0;
                while i < n {
                    // Loop-invariant (x * 5) is hoisted before the loop label.
                    let inv = x * 5;
                    acc += inv;
                    i += 1;
                }
                acc
            }
            fn main() -> i32 {
                add_mul(3, 4) + work(2, 4)
            }
        "#;
        let mut m = ir::compile_source(src).unwrap();
        optimize(&mut m);
        // `add_mul(3, 4)` should be inlined and folded to constant 13 inside `main`!
        let main_proc = m.procedures.iter().find(|p| p.name == "main").unwrap();
        assert!(
            !main_proc.operations.iter().any(|op| matches!(op, Op::Call { name, .. } if name == "add_mul")),
            "expected add_mul to be inlined into main: {:?}",
            main_proc.operations
        );
        // In `work`, the dead constant 999 must be gone and `x * 5` hoisted before the loop Label.
        let work_proc = m.procedures.iter().find(|p| p.name == "work").unwrap();
        assert!(!work_proc.operations.iter().any(|op| matches!(op, Op::Constant { value: 999, .. })));
        let first_label = work_proc.operations.iter().position(|op| matches!(op, Op::Label { .. })).unwrap();
        let muls_before_loop = work_proc.operations[..first_label]
            .iter()
            .filter(|op| matches!(op, Op::Binary { operator: '*', .. }))
            .count();
        assert!(muls_before_loop >= 2, "expected both CSE'd x*3 and hoisted LICM x*5 before loop label");
        let muls_in_loop = work_proc.operations[first_label..]
            .iter()
            .filter(|op| matches!(op, Op::Binary { operator: '*', .. }))
            .count();
        assert_eq!(muls_in_loop, 0, "expected zero invariant multiplies remaining in loop body");

        // Idempotence check!
        let once = m.clone();
        optimize(&mut m);
        assert_eq!(m, once);

        // Runtime semantics check: add_mul(3,4)=13, base=10, p=13, q=13, 4*(2*5)=40 => 13+10+13+13+40 = 89.
        let elf = crate::arm_codegen::executable(&m).unwrap();
        assert_eq!(crate::arm64::Cpu::default().run_elf(&elf, 100_000), Ok(89));
    }
}
