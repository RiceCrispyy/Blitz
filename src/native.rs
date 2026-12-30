//! Blitz's experimental, rustc-free x86-64 System V code generator.
//!
//! Target: ELF64 relocatable objects on x86_64 Linux.  Supported language:
//! Blitz IR's small i32/unit subset, register and stack arguments, no Rust std.
//! Executables are emitted directly as static ELF64 images.
use crate::ir::{self, Module, Op, Procedure, Type};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug)]
struct Reloc { offset: u64, name: String }

#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetOs { Linux, Windows, WindowsObj }
impl TargetOs {
    fn is_windows(self) -> bool { matches!(self, Self::Windows | Self::WindowsObj) }
}

#[derive(Default)]
struct Code { bytes: Vec<u8>, relocs: Vec<Reloc>, iat_relocs: Vec<(u64, usize)>, registers: HashMap<usize,u8> }
impl Code {
    fn put(&mut self, b: &[u8]) { self.bytes.extend_from_slice(b); }
    fn dword(&mut self, value: i32) { self.put(&value.to_le_bytes()); }
    fn call_iat(&mut self, slot: usize) {
        self.put(&[0xff, 0x15]);
        let offset = self.bytes.len() as u64;
        self.dword(0);
        self.iat_relocs.push((offset, slot));
    }
    fn mem(&mut self, op: u8, register: u8, id: usize) -> Result<(),String> {
        if let Some(&r) = self.registers.get(&id) {
            // REX.B selects r10d/r11d as the register-direct r/m operand.
            self.put(&[0x41, op, 0xc0 | (register << 3) | (r & 7)]);
            return Ok(());
        }
        let disp = slot(id)?;
        self.put(&[op, 0x80 | (register << 3) | 5]);
        self.dword(disp);
        Ok(())
    }
    fn load_eax(&mut self, id: usize) -> Result<(),String> { self.mem(0x8b,0,id) }
    fn load_ecx(&mut self, id: usize) -> Result<(),String> { self.mem(0x8b,1,id) }
    fn store_eax(&mut self,id:usize) -> Result<(),String> { self.mem(0x89,0,id) }
    fn load_arg(&mut self,reg:u8,id:usize)->Result<(),String> {
        // SysV argument regs are edi, esi, edx, ecx, r8d, r9d.
        let enc=[7,6,2,1,0,1][reg as usize];
        if reg>=4 {self.put(&[0x44]);}
        self.mem(0x8b,enc,id)
    }
    fn call(&mut self,name:&str) {
        self.put(&[0xe8]);
        let offset=self.bytes.len() as u64;
        self.dword(0);
        self.relocs.push(Reloc{offset,name:name.to_owned()});
    }
}
fn slot(id:usize)->Result<i32,String>{
    let bytes=(id as u64+1).checked_mul(4).ok_or("stack slot offset overflow")?;
    if bytes>i32::MAX as u64 {return Err("stack frame too large".into());}
    Ok(-(bytes as i32))
}
fn destination(op:&Op)->Option<usize>{match op {
    Op::Cast{id,..}|Op::Parameter{id,..}|Op::Constant{id,..}|Op::UnaryNeg{id,..}|Op::Binary{id,..}=>Some(*id),
    Op::IndexedLoad{id,..}|Op::Compare{id,..}|Op::Copy{id,..}=>Some(*id),
    Op::StaticAddress{id,..}|Op::StaticBytes{id,..}|Op::FileWrite{id,..}|Op::FileRead{id,..}|Op::GetCmdLine{id,..}|Op::ClockNs{id}|Op::GetEnv{id,..}|Op::StdinRead{id,..}|Op::FsRemove{id,..}|Op::FsMkdir{id,..}|Op::ExecCmd{id,..}|Op::SysCallOp{id,..}|Op::FnAddr{id,..}|Op::HeapAlloc{id,..}|Op::Address{id,..}|Op::IndirectLoad{id,..}=>Some(*id),Op::Call{id,..}=>*id,_=>None,
}}
// Linear-scan allocation for straight-line leaf functions only. r10/r11
// are caller-saved and never used by our arithmetic or argument encoders.
fn allocate(p: &Procedure) -> HashMap<usize,u8> {
    if p.operations.iter().any(|op| matches!(op, Op::IndexedStore{..}|Op::IndexedLoad{..}|Op::Call{..}|Op::Copy{..}|Op::BranchFalse{..}|Op::Jump{..}|Op::Label{..})) { return HashMap::new(); }
    let mut last = HashMap::new();
    for (i,op) in p.operations.iter().enumerate() {
        match op {
            Op::UnaryNeg{value,..}|Op::Return{value:Some(value)} => {last.insert(*value,i);},
            Op::Binary{lhs,rhs,..}|Op::Compare{lhs,rhs,..} => {last.insert(*lhs,i);last.insert(*rhs,i);},
            _=>{}
        }
    }
    let mut active: Vec<(usize,u8)> = Vec::new();
    let mut result = HashMap::new();
    for (i,op) in p.operations.iter().enumerate() {
        active.retain(|(end,_)| *end>=i);
        if let Some(id)=destination(op) {
            if let Some(r)=[10,11].into_iter().find(|r| !active.iter().any(|(_,used)| used==r)) {
                result.insert(id,r);
                active.push((*last.get(&id).unwrap_or(&i),r));
            }
        }
    }
    result
}
fn outgoing_bytes(count:usize, registers:usize)->Result<i32,String>{
    let bytes=count.saturating_sub(registers).checked_mul(8).and_then(|n|n.checked_add(15)).ok_or("argument area overflow")? & !15;
    i32::try_from(bytes).map_err(|_|"argument area too large".into())
}
fn compile_function(p:&Procedure)->Result<Code,String>{
    let registers=allocate(p);
    let n=p.operations.iter().filter_map(destination).filter(|id| !registers.contains_key(id)).max().map(|v|v+1).unwrap_or(0);
    let stack_bytes = n.checked_mul(4).and_then(|v|v.checked_add(15)).map(|v|v & !15)
        .ok_or("stack frame overflow")?;
    if stack_bytes>i32::MAX as usize {return Err("stack frame too large".into());}
    let mut c=Code { registers, ..Code::default() };
    // System V AMD64: stack aligned to 16 bytes after prologue.
    c.put(&[0x55,0x48,0x89,0xe5]); // push rbp; mov rbp,rsp
    if stack_bytes>0 {c.put(&[0x48,0x81,0xec]);c.dword(stack_bytes as i32);}
    let mut labels=HashMap::new();let mut jumps=Vec::new();
    for op in &p.operations {
        match op {
            Op::IndexedStore{base,len,index,value}=>{c.load_eax(*index)?;c.put(&[0x3d]);c.dword(i32::try_from(*len).map_err(|_|"array too large")?);c.put(&[0x72,0x02,0x0f,0x0b]);c.load_ecx(*value)?;c.put(&[0x89,0x8c,0x85]);c.dword(slot(*base)?);}
            Op::IndexedLoad{id,base,len,index}=>{c.load_eax(*index)?;c.put(&[0x3d]);c.dword(i32::try_from(*len).map_err(|_|"array too large")?);c.put(&[0x72,0x02,0x0f,0x0b]); // unsigned below skips ud2; negative indices trap
                // Array slots are allocated in reverse ID order, so addresses ascend.
                c.put(&[0x8b,0x84,0x85]);c.dword(slot(*base)?); // mov eax,[rbp+rax*4+disp32]
                c.store_eax(*id)?;}
            Op::Compare{id,operator,lhs,rhs}=>{c.load_eax(*lhs)?;c.load_ecx(*rhs)?;c.put(&[0x39,0xc8]);let cc=match operator.as_str(){"=="=>0x94,"!="=>0x95,"<"=>0x9c,"<="=>0x9e,">"=>0x9f,">="=>0x9d,_=>return Err("invalid comparison".into())};c.put(&[0x0f,cc,0xc0,0x0f,0xb6,0xc0]);c.store_eax(*id)?;}
            Op::Copy{id,value}=>{c.load_eax(*value)?;c.store_eax(*id)?;}
            Op::BranchFalse{value,label}=>{c.load_eax(*value)?;c.put(&[0x85,0xc0,0x0f,0x84]);jumps.push((c.bytes.len(),*label));c.dword(0);}
            Op::Jump{label}=>{c.put(&[0xe9]);jumps.push((c.bytes.len(),*label));c.dword(0);}
            Op::Label{label}=>{labels.insert(*label,c.bytes.len());}
            Op::Parameter{id,index}=>{
                if *index>=6 {c.put(&[0x8b,0x85]);c.dword(i32::try_from(16+(*index-6)*8).map_err(|_|"argument offset overflow")?);c.store_eax(*id)?;continue;}
                let r=&[7,6,2,1,0,1][*index];
                if *index>=4 {
                    c.put(&[0x44,0x89,0xc0 | (*r << 3)]); // mov eax,r8d/r9d
                    c.store_eax(*id)?;
                } else { c.mem(0x89,*r,*id)?; }
            }
            Op::WriteBytes{..}|Op::WriteSlice{..}|Op::WriteInt{..}|Op::FileWrite{..}|Op::FileRead{..}|Op::GetCmdLine{..}|Op::ClockNs{..}|Op::GetEnv{..}|Op::StdinRead{..}|Op::FsRemove{..}|Op::FsMkdir{..}|Op::ExecCmd{..}|Op::SysCallOp{..}|Op::FnAddr{..}|Op::Exit{..}|Op::StaticAddress{..}|Op::StaticBytes{..}|Op::HeapAlloc{..}|Op::HeapFree{..}|Op::HeapStore{..}|Op::IndirectLoad{..}|Op::Address{..}|Op::ReturnStore{..}|Op::Cast{..}|Op::UnsignedConstant{..}|Op::Constant64{..}=>return Err("unsupported wide constant".into()),
            Op::Constant{id,value}=>{c.put(&[0xb8]);c.dword(*value);c.store_eax(*id)?;}
            Op::UnaryNeg{id,value}=>{c.load_eax(*value)?;c.put(&[0xf7,0xd8]);c.store_eax(*id)?;}
            Op::Binary{id,operator,lhs,rhs}=>{
                c.load_eax(*lhs)?;c.load_ecx(*rhs)?;
                match operator {
                    '<'|'>'=>{c.put(&[0x83,0xf9,32,0x72,0x02,0x0f,0x0b,0xd3,if *operator=='<'{0xe0}else{0xf8}]);},
                    '&'=>c.put(&[0x21,0xc8]),'|'=>c.put(&[0x09,0xc8]),'^'=>c.put(&[0x31,0xc8]),'+'=>c.put(&[0x01,0xc8]), // add eax,ecx
                    '-'=>c.put(&[0x29,0xc8]), // sub eax,ecx
                    '*'=>c.put(&[0x0f,0xaf,0xc1]), // imul eax,ecx
                    '/'=>c.put(&[0x99,0xf7,0xf9]), // cdq; idiv ecx
                    '%'=>c.put(&[0x99,0xf7,0xf9,0x89,0xd0]), // remainder in edx
                    _=>return Err(format!("unsupported operator {operator}")),
                }
                c.store_eax(*id)?;
            }
            Op::Call{id,name,args}=>{
                let extra=outgoing_bytes(args.len(),6)?;
                if extra>0 {c.put(&[0x48,0x81,0xec]);c.dword(extra);}
                for (i,arg) in args.iter().skip(6).enumerate(){c.load_eax(*arg)?;c.put(&[0x48,0x89,0x84,0x24]);c.dword((i*8) as i32);}
                for (index,arg) in args.iter().take(6).enumerate(){c.load_arg(index as u8,*arg)?;}
                c.call(name);
                if extra>0 {c.put(&[0x48,0x81,0xc4]);c.dword(extra);}
                if let Some(id)=id {c.store_eax(*id)?;}
            }
            Op::Return{value}=>{
                if let Some(value)=value {c.load_eax(*value)?;} else {c.put(&[0x31,0xc0]);}
                c.put(&[0xc9,0xc3]); // leave; ret
            }
        }
    }
    for (offset,label) in jumps {let target=*labels.get(&label).ok_or("missing branch label")?;let disp=i32::try_from(target as i128-offset as i128-4).map_err(|_|"branch displacement overflow")?;c.bytes[offset..offset+4].copy_from_slice(&disp.to_le_bytes());}
    Ok(c)
}

// Wide modules use callee-saved linear-scan register allocation (r12..r15)
// for hot non-pinned integer/pointer values, spilling remaining values to
// 8-byte aligned stack slots below the saved registers.
fn allocate_wide(p: &Procedure, m: &Module) -> HashMap<usize, u8> {
    use std::collections::HashSet;
    let mut excluded = HashSet::new();
    let mut val_types = HashMap::<usize, Type>::new();
    let sigs: HashMap<&str, Type> = m
        .procedures
        .iter()
        .map(|pr| (pr.name.as_str(), pr.result))
        .chain(m.externs.iter().map(|e| (e.name.as_str(), e.result)))
        .collect();

    for (idx, op) in p.operations.iter().enumerate() {
        match op {
            Op::Parameter { id, index } => {
                if let Some(&t) = p.params.get(*index) { val_types.insert(*id, t); }
            }
            Op::Constant { id, .. } => { val_types.insert(*id, Type::I32); }
            Op::Constant64 { id, .. } => { val_types.insert(*id, Type::I64); }
            Op::UnsignedConstant { id, ty, .. } => { val_types.insert(*id, *ty); }
            Op::Cast { id, value, to, raw, .. } => {
                val_types.insert(*id, *to);
                if *raw { excluded.insert(*value); }
            }
            Op::Compare { id, .. } => { val_types.insert(*id, Type::Bool); }
            Op::UnaryNeg { id, value } | Op::Copy { id, value } => {
                if let Some(&t) = val_types.get(value) { val_types.insert(*id, t); }
            }
            Op::Binary { id, lhs, .. } => {
                if let Some(&t) = val_types.get(lhs) { val_types.insert(*id, t); }
            }
            Op::IndirectLoad { id, ty, .. } => { val_types.insert(*id, *ty); }
            Op::Address { id, base } => {
                val_types.insert(*id, Type::Usize);
                excluded.insert(*base);
                let mut cur = *base;
                let mut j = idx;
                while j > 0 {
                    j -= 1;
                    if let Op::UnsignedConstant { id: cid, value: 0, ty: Type::Usize } = p.operations[j] {
                        if cid == cur {
                            excluded.insert(cid);
                            if cur == 0 { break; }
                            cur -= 1;
                            continue;
                        }
                    }
                    break;
                }
            }
            Op::IndexedLoad { id, base, len, .. } => {
                if let Some(&t) = val_types.get(base) { val_types.insert(*id, t); }
                let start = base.saturating_sub(len.saturating_sub(1));
                for s in start..=*base { excluded.insert(s); }
            }
            Op::IndexedStore { base, len, .. } => {
                let start = base.saturating_sub(len.saturating_sub(1));
                for s in start..=*base { excluded.insert(s); }
            }
            Op::FileWrite { id, path_ptr, path_len, data_ptr, data_len } => {
                val_types.insert(*id, Type::Bool);
                excluded.extend([*path_ptr, *path_len, *data_ptr, *data_len]);
            }
            Op::FileRead { id, path_ptr, path_len, buf_ptr, buf_cap } => {
                val_types.insert(*id, Type::Isize);
                excluded.extend([*path_ptr, *path_len, *buf_ptr, *buf_cap]);
            }
            Op::GetCmdLine { id, buf_ptr, buf_cap } => {
                val_types.insert(*id, Type::Usize);
                excluded.extend([*buf_ptr, *buf_cap]);
            }
            Op::ClockNs { id } => {
                val_types.insert(*id, Type::U64);
            }
            Op::GetEnv { id, key_ptr, key_len, buf_ptr, buf_cap } => {
                val_types.insert(*id, Type::Isize);
                excluded.extend([*key_ptr, *key_len, *buf_ptr, *buf_cap]);
            }
            Op::StdinRead { id, buf_ptr, buf_cap } => {
                val_types.insert(*id, Type::Isize);
                excluded.extend([*buf_ptr, *buf_cap]);
            }
            Op::FsRemove { id, path_ptr, path_len } | Op::FsMkdir { id, path_ptr, path_len } => {
                val_types.insert(*id, Type::Bool);
                excluded.extend([*path_ptr, *path_len]);
            }
            Op::ExecCmd { id, cmd_ptr, cmd_len } => {
                val_types.insert(*id, Type::I32);
                excluded.extend([*cmd_ptr, *cmd_len]);
            }
            Op::SysCallOp { id, a, b, c, d, .. } => {
                val_types.insert(*id, Type::I64);
                excluded.extend([*a, *b, *c, *d]);
            }
            Op::FnAddr { id, .. } => {
                val_types.insert(*id, Type::Usize);
            }
            Op::StaticAddress { id, .. } | Op::StaticBytes { id, .. } | Op::HeapAlloc { id, .. } => {
                val_types.insert(*id, Type::Usize);
            }
            Op::Call { id: Some(id), name, .. } => {
                if let Some(&t) = sigs.get(name.as_str()) { val_types.insert(*id, t); }
            }
            _ => {}
        }
    }
    for (&id, &t) in &val_types {
        if matches!(t, Type::F32 | Type::F64) {
            excluded.insert(id);
        }
    }

    // Discover backward-edge loops `(header_idx, back_idx)`.
    let mut label_pos = HashMap::<usize, usize>::new();
    for (i, op) in p.operations.iter().enumerate() {
        if let Op::Label { label } = op { label_pos.insert(*label, i); }
    }
    let mut loops = Vec::<(usize, usize)>::new();
    for (i, op) in p.operations.iter().enumerate() {
        if let Op::Jump { label } | Op::BranchFalse { label, .. } = op {
            if let Some(&h) = label_pos.get(label) {
                if h < i { loops.push((h, i)); }
            }
        }
    }

    let mut first = HashMap::<usize, usize>::new();
    let mut last = HashMap::<usize, usize>::new();
    let mut first_def = HashMap::<usize, usize>::new();
    let mut first_use = HashMap::<usize, usize>::new();
    let mut def_count = HashMap::<usize, usize>::new();
    let mut use_count = HashMap::<usize, usize>::new();
    let mut weight = HashMap::<usize, u64>::new();

    for (i, op) in p.operations.iter().enumerate() {
        let depth = loops.iter().filter(|&&(h, b)| i >= h && i <= b).count().min(4) as u32;
        let w = 10u64.pow(depth);

        let def = match op {
            Op::Constant64 { id, .. } | Op::UnsignedConstant { id, .. } => Some(*id),
            _ => destination(op),
        };
        if let Some(id) = def {
            first.entry(id).or_insert(i);
            last.insert(id, i);
            first_def.entry(id).or_insert(i);
            *def_count.entry(id).or_insert(0) += 1;
            *weight.entry(id).or_insert(0) += w;
        }
        let uses: Vec<usize> = match op {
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
            Op::HeapStore { pointer, value, .. } | Op::ReturnStore { pointer, value, .. } => vec![*pointer, *value],
            Op::WriteSlice { ptr, len, .. } => vec![*ptr, *len],
            Op::IndirectLoad { pointer, .. } => vec![*pointer],
            Op::Address { base, .. } => vec![*base],
            Op::IndexedLoad { base, index, .. } => vec![*base, *index],
            Op::IndexedStore { base, index, value, .. } => vec![*base, *index, *value],
            _ => vec![],
        };
        for u in uses {
            first.entry(u).or_insert(i);
            last.insert(u, i);
            first_use.entry(u).or_insert(i);
            *use_count.entry(u).or_insert(0) += 1;
            *weight.entry(u).or_insert(0) += w;
        }
    }

    // Extend intervals across enclosing loops so values stay live across backedges.
    let mut intervals: Vec<(usize, usize, usize, u64)> = Vec::new();
    for (&id, &f) in &first {
        if excluded.contains(&id) { continue; }
        if def_count.get(&id).copied().unwrap_or(0) == 0 { continue; }
        if use_count.get(&id).copied().unwrap_or(0) == 0 { continue; }
        let mut s = f;
        let mut e = last[&id];
        let multi = def_count.get(&id).copied().unwrap_or(0) > 1
            || first_use.get(&id).copied().unwrap_or(usize::MAX) < first_def.get(&id).copied().unwrap_or(0);
        for _ in 0..=loops.len().min(4) {
            let (ps, pe) = (s, e);
            for &(h, b) in &loops {
                if s <= b && e >= h {
                    if s < h { e = e.max(b); }
                    if multi || e > b {
                        s = s.min(h);
                        e = e.max(b);
                    }
                }
            }
            if (s, e) == (ps, pe) { break; }
        }
        intervals.push((id, s, e, weight.get(&id).copied().unwrap_or(1)));
    }

    // Prioritize hottest (loop-weighted) values first, packing disjoint intervals into r12..r15.
    intervals.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| (a.2 - a.1).cmp(&(b.2 - b.1))).then_with(|| a.0.cmp(&b.0)));
    let mut occupied: [Vec<(usize, usize)>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let mut alloc = HashMap::new();
    const REGS: [u8; 4] = [12, 13, 14, 15];
    for (id, s, e, _) in intervals {
        for (ri, &reg) in REGS.iter().enumerate() {
            if occupied[ri].iter().all(|&(os, oe)| oe < s || e < os) {
                occupied[ri].push((s, e));
                alloc.insert(id, reg);
                break;
            }
        }
    }
    alloc
}

fn compile_wide(p:&Procedure,m:&Module,os:TargetOs)->Result<Code,String>{
    let mut types=HashMap::new();
    let reg_alloc = allocate_wide(p, m);
    let mut saved_regs: Vec<u8> = reg_alloc.values().copied().collect();
    saved_regs.sort_unstable();
    saved_regs.dedup();
    let saved_count = saved_regs.len();

    let mut c=Code::default();
    let n=p.operations.iter().filter_map(|op|match op {Op::Constant64{id,..}|Op::UnsignedConstant{id,..}=>Some(*id),_=>destination(op)}).max().map_or(0,|v|v+1);
    let total_slots = saved_count.checked_add(n).ok_or("frame overflow")?;
    let frame_total = total_slots.checked_mul(8).and_then(|v|v.checked_add(15)).ok_or("frame overflow")? & !15;
    let sub_bytes = frame_total.saturating_sub(saved_count * 8);

    c.put(&[0x55,0x48,0x89,0xe5]); // push rbp; mov rbp, rsp
    for &r in &saved_regs {
        c.put(&[0x41, 0x50 | (r & 7)]); // push r12..r15
    }
    if sub_bytes > 0 {
        c.put(&[0x48,0x81,0xec]);
        c.dword(i32::try_from(sub_bytes).map_err(|_|"frame too large")?);
    }
    let mem = |c:&mut Code,op:u8,r:u8,id:usize,wide:bool|->Result<(),String>{
        if op != 0x8d {
            if let Some(&alloc_r) = reg_alloc.get(&id) {
                let rex = 0x40 | if wide {8} else {0} | if r >= 8 {4} else {0} | if alloc_r >= 8 {1} else {0};
                c.put(&[rex, op, 0xc0 | ((r & 7) << 3) | (alloc_r & 7)]);
                return Ok(());
            }
        }
        let rex=0x40 | if wide {8}else{0} | if r>=8 {4}else{0};
        if rex!=0x40 {c.put(&[rex]);} c.put(&[op,0x85|((r&7)<<3)]);
        c.dword(-i32::try_from((saved_count + id + 1) * 8).map_err(|_|"slot overflow")?);Ok(())
    };
    let xmm_mem = |c:&mut Code,load:bool,xmm:u8,id:usize,double:bool|->Result<(),String>{
        // movsd/movss xmmR, [rbp - off] (0x10) or [rbp - off], xmmR (0x11)
        c.put(&[if double {0xf2} else {0xf3}, 0x0f, if load {0x10} else {0x11}, 0x85 | ((xmm & 7) << 3)]);
        c.dword(-i32::try_from((saved_count + id + 1) * 8).map_err(|_|"slot overflow")?);
        Ok(())
    };
    let regs=[7,6,2,1,8,9];let mut labels=HashMap::new();let mut jumps=Vec::new();
    for op in &p.operations {
        let ty=|id:&usize|types.get(id).copied().ok_or_else(||format!("unknown value type for v{id} in `{}`", p.name));
        let (id,t)=match op {
            Op::HeapAlloc{id,size}=>{
                match os {
                    TargetOs::Linux => {
                        // Linux mmap(NULL, length, PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS, -1, 0).
                        c.put(&[0x31,0xff]);if let Some(n)=size{mem(&mut c,0x8b,6,*n,true)?;}else{c.put(&[0xbe]);c.dword(4096);}c.put(&[0xba]);c.dword(3);c.put(&[0x41,0xba]);c.dword(0x22);c.put(&[0x49,0xc7,0xc0]);c.dword(-1);c.put(&[0x45,0x31,0xc9,0xb8]);c.dword(9);c.put(&[0x0f,0x05,0x48,0x85,0xc0,0x79,0x02,0x0f,0x0b]);
                    }
                    TargetOs::Windows | TargetOs::WindowsObj => {
                        // Win64 VirtualAlloc(NULL, size, MEM_COMMIT|MEM_RESERVE, PAGE_READWRITE).
                        c.put(&[0x31,0xc9]); // xor ecx, ecx
                        if let Some(n)=size { mem(&mut c,0x8b,2,*n,true)?; } else { c.put(&[0xba]); c.dword(4096); }
                        c.put(&[0x41,0xb8]); c.dword(0x3000); // mov r8d, 0x3000
                        c.put(&[0x41,0xb9]); c.dword(0x04);   // mov r9d, 0x04
                        c.put(&[0x53,0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x20]);
                        c.call_iat(crate::pe::IAT_VIRTUAL_ALLOC);
                        c.put(&[0x48,0x89,0xdc,0x5b,0x48,0x85,0xc0,0x75,0x02,0x0f,0x0b]);
                    }
                }
                (*id,Type::Usize)
            }
            Op::HeapFree{pointer,size}=>{
                match os {
                    TargetOs::Linux => {
                        mem(&mut c,0x8b,7,*pointer,true)?;if let Some(n)=size{mem(&mut c,0x8b,6,*n,true)?;}else{c.put(&[0xbe]);c.dword(4096);}c.put(&[0xb8]);c.dword(11);c.put(&[0x0f,0x05,0x48,0x85,0xc0,0x74,0x02,0x0f,0x0b]);
                    }
                    TargetOs::Windows | TargetOs::WindowsObj => {
                        // Win64 VirtualFree(ptr, 0, MEM_RELEASE).
                        mem(&mut c,0x8b,1,*pointer,true)?;
                        c.put(&[0x31,0xd2,0x41,0xb8]); c.dword(0x8000);
                        c.put(&[0x53,0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x20]);
                        c.call_iat(crate::pe::IAT_VIRTUAL_FREE);
                        c.put(&[0x48,0x89,0xdc,0x5b,0x85,0xc0,0x75,0x02,0x0f,0x0b]);
                    }
                }
                continue;
            }
            Op::IndirectLoad{id,pointer,ty:t}=>{mem(&mut c,0x8b,1,*pointer,true)?;if matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64){c.put(&[0x48,0x8b,0x01]);}else if matches!(t,Type::I8|Type::U8|Type::Bool){c.put(&[0x0f,0xb6,0x01]);}else if matches!(t,Type::I16|Type::U16){c.put(&[0x0f,0xb7,0x01]);}else{c.put(&[0x8b,0x01]);}(*id,*t)}
            Op::HeapStore{pointer,value,ty:t}=>{mem(&mut c,0x8b,1,*pointer,true)?;let wide=matches!(t,Type::I64|Type::U64|Type::Isize|Type::Usize|Type::F64);mem(&mut c,0x8b,0,*value,wide)?;c.put(if wide{&[0x48,0x89,0x01]}else if matches!(t,Type::I8|Type::U8|Type::Bool){&[0x88,0x01]}else if matches!(t,Type::I16|Type::U16){&[0x66,0x89,0x01]}else{&[0x89,0x01]});continue;}
            Op::WriteBytes{fd,bytes}=>{
                emit_write_bytes(&mut c,os,*fd,bytes)?;
                continue;
            }
            Op::WriteSlice{fd,ptr,len}=>{
                mem(&mut c,0x8b,6,*ptr,true)?; // mov rsi, [ptr]
                mem(&mut c,0x8b,2,*len,true)?; // mov rdx, [len]
                c.put(&[0x48,0x85,0xd2,0x0f,0x84]); // test rdx, rdx; jz skip
                let skip_at=c.bytes.len();
                c.dword(0);
                match os {
                    TargetOs::Linux => {
                        c.put(&[0xbf]); c.dword(i32::from(*fd)); // mov edi, fd
                        c.put(&[0xb8,1,0,0,0,0x0f,0x05]); // mov eax, 1; syscall
                    }
                    TargetOs::Windows | TargetOs::WindowsObj => {
                        c.put(&[0x89,0xd7]); // mov edi, edx
                        emit_win64_write(&mut c,*fd);
                    }
                }
                let disp=i32::try_from(c.bytes.len()-skip_at-4).map_err(|_|"write slice jump overflow")?;
                c.bytes[skip_at..skip_at+4].copy_from_slice(&disp.to_le_bytes());
                continue;
            }
            Op::WriteInt{fd,value,signed}=>{
                mem(&mut c,0x8b,0,*value,true)?;
                emit_write_int(&mut c,os,*fd,*signed)?;
                continue;
            }
            Op::FileWrite{id,path_ptr,path_len,data_ptr,data_len}=>{
                // Load args BEFORE touching callee-saved regs or rsp (rbp stays intact).
                c.put(&[0x53,0x41,0x54,0x41,0x55,0x41,0x56,0x41,0x57]); // push rbx, r12..r15
                mem(&mut c,0x8b,6,*path_ptr,true)?;  // rsi = path_ptr
                mem(&mut c,0x8b,1,*path_len,true)?;  // rcx = path_len
                mem(&mut c,0x8b,12,*data_ptr,true)?; // r12 = data_ptr
                mem(&mut c,0x8b,13,*data_len,true)?; // r13 = data_len
                emit_file_write(&mut c,os)?;
                c.put(&[0x41,0x5f,0x41,0x5e,0x41,0x5d,0x41,0x5c,0x5b]); // pop r15..r12, rbx
                (*id,Type::Bool)
            }
            Op::FileRead{id,path_ptr,path_len,buf_ptr,buf_cap}=>{
                c.put(&[0x53,0x41,0x54,0x41,0x55,0x41,0x56,0x41,0x57]);
                mem(&mut c,0x8b,6,*path_ptr,true)?;  // rsi = path_ptr
                mem(&mut c,0x8b,1,*path_len,true)?;  // rcx = path_len
                mem(&mut c,0x8b,12,*buf_ptr,true)?;  // r12 = buf_ptr
                mem(&mut c,0x8b,13,*buf_cap,true)?;  // r13 = buf_cap
                emit_file_read(&mut c,os)?;
                c.put(&[0x41,0x5f,0x41,0x5e,0x41,0x5d,0x41,0x5c,0x5b]);
                (*id,Type::Isize)
            }
            Op::GetCmdLine{id,buf_ptr,buf_cap}=>{
                c.put(&[0x53,0x41,0x54,0x41,0x55,0x41,0x56,0x41,0x57]);
                mem(&mut c,0x8b,12,*buf_ptr,true)?;  // r12 = buf_ptr
                mem(&mut c,0x8b,13,*buf_cap,true)?;  // r13 = buf_cap
                emit_get_cmdline(&mut c,os)?;
                c.put(&[0x41,0x5f,0x41,0x5e,0x41,0x5d,0x41,0x5c,0x5b]);
                (*id,Type::Usize)
            }
            Op::ClockNs{id}=>{
                emit_clock_ns(&mut c,os);
                (*id,Type::U64)
            }
            Op::GetEnv{id,key_ptr,key_len,buf_ptr,buf_cap}=>{
                c.put(&[0x53,0x41,0x54,0x41,0x55,0x41,0x56,0x41,0x57]);
                mem(&mut c,0x8b,6,*key_ptr,true)?;  // rsi = key_ptr
                mem(&mut c,0x8b,1,*key_len,true)?;  // rcx = key_len
                mem(&mut c,0x8b,12,*buf_ptr,true)?; // r12 = buf_ptr
                mem(&mut c,0x8b,13,*buf_cap,true)?; // r13 = buf_cap
                emit_get_env(&mut c,os)?;
                c.put(&[0x41,0x5f,0x41,0x5e,0x41,0x5d,0x41,0x5c,0x5b]);
                (*id,Type::Isize)
            }
            Op::StdinRead{id,buf_ptr,buf_cap}=>{
                c.put(&[0x53,0x41,0x54,0x41,0x55,0x41,0x56,0x41,0x57]);
                mem(&mut c,0x8b,12,*buf_ptr,true)?; // r12 = buf_ptr
                mem(&mut c,0x8b,13,*buf_cap,true)?; // r13 = buf_cap
                emit_stdin_read(&mut c,os)?;
                c.put(&[0x41,0x5f,0x41,0x5e,0x41,0x5d,0x41,0x5c,0x5b]);
                (*id,Type::Isize)
            }
            Op::FsRemove{id,path_ptr,path_len}=>{
                c.put(&[0x53,0x41,0x54,0x41,0x55,0x41,0x56,0x41,0x57]);
                mem(&mut c,0x8b,6,*path_ptr,true)?; // rsi = path_ptr
                mem(&mut c,0x8b,1,*path_len,true)?; // rcx = path_len
                emit_fs_path_op(&mut c,os,false)?;
                c.put(&[0x41,0x5f,0x41,0x5e,0x41,0x5d,0x41,0x5c,0x5b]);
                (*id,Type::Bool)
            }
            Op::FsMkdir{id,path_ptr,path_len}=>{
                c.put(&[0x53,0x41,0x54,0x41,0x55,0x41,0x56,0x41,0x57]);
                mem(&mut c,0x8b,6,*path_ptr,true)?; // rsi = path_ptr
                mem(&mut c,0x8b,1,*path_len,true)?; // rcx = path_len
                emit_fs_path_op(&mut c,os,true)?;
                c.put(&[0x41,0x5f,0x41,0x5e,0x41,0x5d,0x41,0x5c,0x5b]);
                (*id,Type::Bool)
            }
            Op::ExecCmd{id,cmd_ptr,cmd_len}=>{
                c.put(&[0x53,0x41,0x54,0x41,0x55,0x41,0x56,0x41,0x57]);
                mem(&mut c,0x8b,6,*cmd_ptr,true)?; // rsi = cmd_ptr
                mem(&mut c,0x8b,1,*cmd_len,true)?; // rcx = cmd_len
                emit_exec_cmd(&mut c,os)?;
                c.put(&[0x41,0x5f,0x41,0x5e,0x41,0x5d,0x41,0x5c,0x5b]);
                (*id,Type::I32)
            }
            Op::SysCallOp{id,kind,a,b,c:arg_c,d}=>{
                c.put(&[0x53,0x41,0x54,0x41,0x55,0x41,0x56,0x41,0x57]); // push rbx, r12..r15
                mem(&mut c,0x8b,0,*a,true)?;     c.put(&[0x50]); // push a
                mem(&mut c,0x8b,0,*b,true)?;     c.put(&[0x50]); // push b
                mem(&mut c,0x8b,0,*arg_c,true)?; c.put(&[0x50]); // push c
                mem(&mut c,0x8b,0,*d,true)?;     c.put(&[0x50]); // push d
                c.put(&[0x41,0x5f,0x41,0x5e,0x41,0x5d,0x41,0x5c]); // pop r15, r14, r13, r12
                emit_sys_op(&mut c,os,m,*kind)?;
                c.put(&[0x41,0x5f,0x41,0x5e,0x41,0x5d,0x41,0x5c,0x5b]);
                (*id,Type::I64)
            }
            Op::FnAddr{id,name}=>{
                c.put(&[0x48,0x8d,0x05]); // lea rax, [rip + disp32]
                c.relocs.push(Reloc{offset:c.bytes.len() as u64,name:name.clone()});
                c.dword(0);
                (*id,Type::Usize)
            }
            Op::Exit{code}=>{
                match os {
                    TargetOs::Linux => {
                        mem(&mut c,0x8b,7,*code,false)?; // mov edi, [code]
                        c.put(&[0xb8,60,0,0,0,0x0f,0x05,0x0f,0x0b]); // mov eax, 60; syscall; ud2
                    }
                    TargetOs::Windows | TargetOs::WindowsObj => {
                        mem(&mut c,0x8b,1,*code,false)?; // mov ecx, [code]
                        c.put(&[0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x20]);
                        c.call_iat(crate::pe::IAT_EXIT_PROCESS);
                        c.put(&[0x0f,0x0b]);
                    }
                }
                continue;
            }
            Op::StaticBytes{id,bytes}=>{
                if bytes.is_empty() {
                    c.put(&[0x31,0xc0]); // xor eax, eax
                } else {
                    let len=i32::try_from(bytes.len()).map_err(|_|"static string too large")?;
                    c.put(&[0x48,0x8d,0x05,5,0,0,0,0xe9]);
                    c.dword(len);
                    c.put(bytes);
                }
                (*id,Type::Usize)
            }
            Op::StaticAddress{id,words,align}=>{while (c.bytes.len()+12)%align!=0{c.put(&[0x90]);}c.put(&[0x48,0x8d,0x05,5,0,0,0,0xe9]);c.put(&((words.len()*8) as i32).to_le_bytes());for word in words{c.put(&word.to_le_bytes());}(*id,Type::Usize)}
            Op::Address{id,base}=>{mem(&mut c,0x8d,0,*base,true)?;(*id,Type::Usize)}
            Op::ReturnStore{pointer,offset,value}=>{mem(&mut c,0x8b,1,*pointer,true)?;mem(&mut c,0x8b,0,*value,matches!(ty(value)?,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;c.put(&[0x48,0x89,0x81]);c.dword((*offset*8) as i32);continue;}
            Op::Parameter{id,index}=>{
                let t=*p.params.get(*index).ok_or("invalid parameter")?;
                let w=matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64);
                if p.is_extern_c && os == TargetOs::Linux {
                    // System V AMD64 ABI: separate integer (6 regs) and SSE float (8 xmm regs) banks.
                    let mut gp=0usize; let mut fp=0usize; let mut stack_idx=0usize;
                    let mut loc=(0u8,0usize); // 0=gp, 1=fp, 2=stack
                    for (pi,&pt) in p.params.iter().enumerate() {
                        let cur=if matches!(pt,Type::F32|Type::F64) {
                            if fp<8 { let r=fp; fp+=1; (1,r) } else { let s=stack_idx; stack_idx+=1; (2,s) }
                        } else {
                            if gp<6 { let r=gp; gp+=1; (0,r) } else { let s=stack_idx; stack_idx+=1; (2,s) }
                        };
                        if pi==*index { loc=cur; break; }
                    }
                    match loc {
                        (0,r)=>{ mem(&mut c,0x89,regs[r],*id,w)?; }
                        (1,r)=>{ xmm_mem(&mut c,false,r as u8,*id,t==Type::F64)?; }
                        (_,s)=>{
                            if w{c.put(&[0x48]);}
                            c.put(&[0x8b,0x85]);
                            c.dword(i32::try_from(16+s*8).map_err(|_|"argument offset overflow")?);
                            mem(&mut c,0x89,0,*id,w)?;
                        }
                    }
                } else if p.is_extern_c && os.is_windows() {
                    // Win64 ABI: positional rcx/rdx/r8/r9 or xmm0..xmm3; stack args start at [rbp + 48].
                    let win_regs = [1u8, 2, 8, 9];
                    if *index < 4 {
                        if matches!(t, Type::F32 | Type::F64) {
                            xmm_mem(&mut c, false, *index as u8, *id, t == Type::F64)?;
                        } else {
                            mem(&mut c, 0x89, win_regs[*index], *id, w)?;
                        }
                    } else {
                        if w { c.put(&[0x48]); }
                        c.put(&[0x8b, 0x85]);
                        c.dword(i32::try_from(48 + (*index - 4) * 8).map_err(|_| "argument offset overflow")?);
                        mem(&mut c, 0x89, 0, *id, w)?;
                    }
                } else if *index<6 {
                    mem(&mut c,0x89,regs[*index],*id,w)?;
                } else {
                    if w{c.put(&[0x48]);}c.put(&[0x8b,0x85]);c.dword(i32::try_from(16+(*index-6)*8).map_err(|_|"argument offset overflow")?);mem(&mut c,0x89,0,*id,w)?;
                }
                types.insert(*id,t);continue;
            }
            Op::Constant{id,value}=>{c.put(&[0xb8]);c.dword(*value);(*id,Type::I32)}
            Op::Constant64{id,value}=>{c.put(&[0x48,0xb8]);c.put(&value.to_le_bytes());(*id,Type::I64)}
            Op::UnsignedConstant{id,value,ty}=>{if matches!(ty,Type::Isize|Type::U64|Type::Usize|Type::F64){c.put(&[0x48,0xb8]);c.put(&value.to_le_bytes());}else{c.put(&[0xb8]);c.put(&(*value as u32).to_le_bytes());}(*id,*ty)}
            Op::Cast{id,value,from,to,raw}=>{mem(&mut c,0x8b,0,*value,matches!(from,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;if !raw && (matches!(from,Type::F32|Type::F64)||matches!(to,Type::F32|Type::F64)){float_cast(&mut c,*from,*to)?;}else if matches!(from,Type::I8|Type::I16|Type::I32) && matches!(to,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64){c.put(&[0x48,0x63,0xc0]);}(*id,*to)}
            Op::Copy{id,value}=>{let t=ty(value)?;mem(&mut c,0x8b,0,*value,matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;(*id,t)}
            Op::UnaryNeg{id,value}=>{let t=ty(value)?;mem(&mut c,0x8b,0,*value,matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;if t==Type::F32{c.put(&[0x35]);c.dword(i32::MIN);}else if t==Type::F64{c.put(&[0x48,0x0f,0xba,0xf8,63]);}else{if matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize){c.put(&[0x48]);}c.put(&[0xf7,0xd8]);}(*id,t)}
            Op::Binary{id,operator,lhs,rhs}=>{let t=ty(lhs)?;let w=matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64);mem(&mut c,0x8b,0,*lhs,w)?;mem(&mut c,0x8b,1,*rhs,w)?;
                if matches!(t,Type::F32|Type::F64){let rex=if t==Type::F64{0x48}else{0x40};c.put(&[0x66,rex,0x0f,0x6e,0xc0,0x66,rex,0x0f,0x6e,0xc9]);let op=match operator{'+'=>0x58,'-'=>0x5c,'*'=>0x59,'/'=>0x5e,_=>return Err("unsupported float operator".into())};c.put(&[if t==Type::F64{0xf2}else{0xf3},0x0f,op,0xc1,0x66,rex,0x0f,0x7e,0xc0]);}else{if w && !matches!(operator,'/'|'%'|'<'|'>'){c.put(&[0x48]);}match operator {'<'|'>'=>{if w{c.put(&[0x48]);}c.put(&[0x83,0xf9,if w{64}else if matches!(t,Type::I8|Type::U8){8}else if matches!(t,Type::I16|Type::U16){16}else{32},0x72,0x02,0x0f,0x0b]);if w{c.put(&[0x48]);}c.put(&[0xd3,if *operator=='<'{0xe0}else if matches!(t,Type::U8|Type::U16|Type::U32|Type::U64|Type::Usize){0xe8}else{0xf8}]);},'&'=>c.put(&[0x21,0xc8]),'|'=>c.put(&[0x09,0xc8]),'^'=>c.put(&[0x31,0xc8]),'+'=>c.put(&[0x01,0xc8]),'-'=>c.put(&[0x29,0xc8]),'*'=>c.put(&[0x0f,0xaf,0xc1]),'/'|'%'=>{if matches!(t,Type::I8|Type::I16){c.put(&[0x3d]);c.dword(if t==Type::I8{-128}else{-32768});c.put(&[0x75,0x07,0x83,0xf9,0xff,0x75,0x02,0x0f,0x0b]);}if matches!(t,Type::U8|Type::U16|Type::U32|Type::U64|Type::Usize){c.put(&[0x31,0xd2]);if w{c.put(&[0x48]);}c.put(&[0xf7,0xf1]);}else{if w{c.put(&[0x48]);}c.put(&[0x99]);if w{c.put(&[0x48]);}c.put(&[0xf7,0xf9]);}if *operator=='%'{if w{c.put(&[0x48]);}c.put(&[0x89,0xd0]);}},_=>return Err("unsupported operator".into())}}(*id,t)}
            Op::Compare{id,operator,lhs,rhs}=>{let w=matches!(ty(lhs)?,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64);mem(&mut c,0x8b,0,*lhs,w)?;mem(&mut c,0x8b,1,*rhs,w)?;if matches!(ty(lhs)?,Type::F32|Type::F64){let t=ty(lhs)?;let rex=if t==Type::F64{0x48}else{0x40};c.put(&[0x66,rex,0x0f,0x6e,0xc0,0x66,rex,0x0f,0x6e,0xc9]);if t==Type::F64{c.put(&[0x66]);}c.put(&[0x0f,0x2e,0xc1]);let cc=match operator.as_str(){"=="=>0x94,"!="=>0x95,"<"=>0x92,"<="=>0x96,">"=>0x97,">="=>0x93,_=>return Err("invalid float comparison".into())};c.put(&[0x0f,cc,0xc0]);if matches!(operator.as_str(),"=="|"<"|"<="){c.put(&[0x0f,0x9b,0xc1,0x20,0xc8]);}else if operator=="!="{c.put(&[0x0f,0x9a,0xc1,0x08,0xc8]);}c.put(&[0x0f,0xb6,0xc0]);}else{if w{c.put(&[0x48]);}c.put(&[0x39,0xc8]);let unsigned=matches!(ty(lhs)?,Type::U8|Type::U16|Type::U32|Type::U64|Type::Usize);let cc=match operator.as_str(){"=="=>0x94,"!="=>0x95,"<"=>if unsigned{0x92}else{0x9c},"<="=>if unsigned{0x96}else{0x9e},">"=>if unsigned{0x97}else{0x9f},">="=>if unsigned{0x93}else{0x9d},_=>return Err("invalid comparison".into())};c.put(&[0x0f,cc,0xc0,0x0f,0xb6,0xc0]);}(*id,Type::Bool)}
            Op::Call{id,name,args}=>{
                if let Some(f)=m.procedures.iter().find(|f|f.name==*name) {
                    let extra=outgoing_bytes(args.len(),6)?;if extra>0{c.put(&[0x48,0x81,0xec]);c.dword(extra);}
                    for (i,a) in args.iter().enumerate().skip(6){mem(&mut c,0x8b,0,*a,matches!(f.params[i],Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;c.put(&[0x48,0x89,0x84,0x24]);c.dword(((i-6)*8) as i32);}
                    for (i,a) in args.iter().take(6).enumerate(){mem(&mut c,0x8b,regs[i],*a,matches!(f.params[i],Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;}
                    c.call(name);
                    if extra>0{c.put(&[0x48,0x81,0xc4]);c.dword(extra);}
                    if let Some(id)=id{(*id,f.result)}else{continue;}
                } else if let Some((ext_idx,ext))=m.externs.iter().enumerate().find(|(_,e)|e.name==*name) {
                    match os {
                        TargetOs::Linux => {
                            let mut gp_args=Vec::new();
                            let mut fp_args=Vec::new();
                            let mut stack_args=Vec::new();
                            for (i,a) in args.iter().enumerate() {
                                let pt=ext.params[i];
                                if matches!(pt,Type::F32|Type::F64) {
                                    if fp_args.len()<8 { fp_args.push((*a,pt)); } else { stack_args.push((*a,pt)); }
                                } else {
                                    if gp_args.len()<6 { gp_args.push((*a,pt)); } else { stack_args.push((*a,pt)); }
                                }
                            }
                            let extra=i32::try_from(((stack_args.len()*8)+15)&!15).map_err(|_|"FFI stack frame overflow")?;
                            if extra>0{c.put(&[0x48,0x81,0xec]);c.dword(extra);}
                            for (si,(a,pt)) in stack_args.iter().enumerate(){
                                mem(&mut c,0x8b,0,*a,matches!(pt,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;
                                c.put(&[0x48,0x89,0x84,0x24]);c.dword((si*8) as i32);
                            }
                            for (fi,(a,pt)) in fp_args.iter().enumerate(){
                                xmm_mem(&mut c,true,fi as u8,*a,*pt==Type::F64)?;
                            }
                            for (gi,(a,pt)) in gp_args.iter().enumerate(){
                                mem(&mut c,0x8b,regs[gi],*a,matches!(pt,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;
                            }
                            // SysV AMD64: AL holds number of vector register args for variadic safety.
                            c.put(&[0xb8]); c.dword(fp_args.len() as i32);
                            c.call(name);
                            if extra>0{c.put(&[0x48,0x81,0xc4]);c.dword(extra);}
                            if ext.result==Type::F64 { c.put(&[0x66,0x48,0x0f,0x7e,0xc0]); } // movq rax, xmm0
                            else if ext.result==Type::F32 { c.put(&[0x66,0x0f,0x7e,0xc0]); }  // movd eax, xmm0
                        }
                        TargetOs::Windows | TargetOs::WindowsObj => {
                            let win_regs=[1u8,2,8,9]; // rcx, rdx, r8, r9
                            let stack_args=args.len().saturating_sub(4);
                            let stack_bytes=i32::try_from(((32 + stack_args * 8) + 15) & !15).map_err(|_|"FFI stack frame overflow")?;
                            // Save rbx, align rsp to 16, allocate 32-byte Win64 shadow + stack args.
                            c.put(&[0x53,0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec]);
                            c.dword(stack_bytes);
                            for (i,a) in args.iter().enumerate().skip(4) {
                                mem(&mut c,0x8b,0,*a,matches!(ext.params[i],Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;
                                c.put(&[0x48,0x89,0x84,0x24]);
                                c.dword((32 + (i - 4) * 8) as i32);
                            }
                            for (i,a) in args.iter().take(4).enumerate() {
                                let pt=ext.params[i];
                                if matches!(pt,Type::F32|Type::F64) {
                                    xmm_mem(&mut c,true,i as u8,*a,pt==Type::F64)?;
                                } else {
                                    mem(&mut c,0x8b,win_regs[i],*a,matches!(pt,Type::I64|Type::Isize|Type::U64|Type::Usize))?;
                                }
                            }
                            if os == TargetOs::WindowsObj {
                                c.call(name);
                            } else {
                                c.call_iat(crate::pe::BASE_IMPORT_COUNT + ext_idx);
                            }
                            c.put(&[0x48,0x89,0xdc,0x5b]); // mov rsp, rbx; pop rbx
                            if ext.result==Type::F64 { c.put(&[0x66,0x48,0x0f,0x7e,0xc0]); } // movq rax, xmm0
                            else if ext.result==Type::F32 { c.put(&[0x66,0x0f,0x7e,0xc0]); }  // movd eax, xmm0
                        }
                    }
                    if let Some(id)=id{(*id,ext.result)}else{continue;}
                } else {
                    return Err(format!("unknown function '{name}'"));
                }
            }
            Op::Return{value}=>{
                if let Some(v)=value{
                    mem(&mut c,0x8b,0,*v,matches!(p.result,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;
                    if p.is_extern_c {
                        if p.result==Type::F64 { c.put(&[0x66,0x48,0x0f,0x6e,0xc0]); } // movq xmm0, rax
                        else if p.result==Type::F32 { c.put(&[0x66,0x0f,0x6e,0xc0]); }  // movd xmm0, eax
                    }
                } else {
                    c.put(&[0x31,0xc0]);
                }
                if saved_regs.is_empty() {
                    c.put(&[0xc9,0xc3]);
                } else {
                    let disp = -((saved_count as i8) * 8);
                    c.put(&[0x48, 0x8d, 0x65, disp as u8]); // lea rsp, [rbp - saved*8]
                    for &r in saved_regs.iter().rev() {
                        c.put(&[0x41, 0x58 | (r & 7)]); // pop r15..r12
                    }
                    c.put(&[0x5d, 0xc3]); // pop rbp; ret
                }
                continue;
            }
            Op::BranchFalse{value,label}=>{mem(&mut c,0x8b,0,*value,false)?;c.put(&[0x85,0xc0,0x0f,0x84]);jumps.push((c.bytes.len(),*label));c.dword(0);continue;}
            Op::Jump{label}=>{c.put(&[0xe9]);jumps.push((c.bytes.len(),*label));c.dword(0);continue;}
            Op::Label{label}=>{labels.insert(*label,c.bytes.len());continue;}
            Op::IndexedLoad{id,base,len,index}=>{
                let t=ty(base)?; let w=matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64);
                mem(&mut c,0x8b,0,*index,ty(index)?==Type::Usize)?;
                c.put(&[0x48,0x3d]);c.dword(i32::try_from(*len).map_err(|_|"array too large")?);c.put(&[0x72,0x02,0x0f,0x0b]);
                if w {c.put(&[0x48]);}c.put(&[0x8b,0x84,0xc5]);c.dword(-i32::try_from((saved_count + base + 1) * 8).map_err(|_|"slot overflow")?);(*id,t)
            }
            Op::IndexedStore{base,len,index,value}=>{
                let w=matches!(ty(base)?,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64);
                mem(&mut c,0x8b,0,*index,ty(index)?==Type::Usize)?;
                c.put(&[0x48,0x3d]);c.dword(i32::try_from(*len).map_err(|_|"array too large")?);c.put(&[0x72,0x02,0x0f,0x0b]);
                mem(&mut c,0x8b,1,*value,w)?;if w {c.put(&[0x48]);}c.put(&[0x89,0x8c,0xc5]);c.dword(-i32::try_from((saved_count + base + 1) * 8).map_err(|_|"slot overflow")?);continue;
            }
        };match t {Type::I8=>c.put(&[0x0f,0xbe,0xc0]),Type::U8=>c.put(&[0x0f,0xb6,0xc0]),Type::I16=>c.put(&[0x0f,0xbf,0xc0]),Type::U16=>c.put(&[0x0f,0xb7,0xc0]),_=>{}} mem(&mut c,0x89,0,id,matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;types.insert(id,t);
    }
    for (offset,label) in jumps{let target=*labels.get(&label).ok_or("missing label")?;let d=i32::try_from(target as i128-offset as i128-4).map_err(|_|"branch overflow")?;c.bytes[offset..offset+4].copy_from_slice(&d.to_le_bytes());}Ok(c)
}

fn push_u16(v:&mut Vec<u8>,n:u16){v.extend_from_slice(&n.to_le_bytes());}
fn push_u32(v:&mut Vec<u8>,n:u32){v.extend_from_slice(&n.to_le_bytes());}
fn push_u64(v:&mut Vec<u8>,n:u64){v.extend_from_slice(&n.to_le_bytes());}
fn align(v:&mut Vec<u8>,bytes:usize){while v.len()%bytes!=0 {v.push(0);}}
fn strtab_add(v:&mut Vec<u8>,s:&str)->Result<u32,String>{let i=u32::try_from(v.len()).map_err(|_|"string table too large")?;v.extend_from_slice(s.as_bytes());v.push(0);Ok(i)}
struct Section { name:u32, typ:u32, flags:u64, offset:u64, size:u64, link:u32, info:u32, alignment:u64, entsize:u64 }
fn section(out:&mut Vec<u8>,s:&Section){push_u32(out,s.name);push_u32(out,s.typ);push_u64(out,s.flags);push_u64(out,0);push_u64(out,s.offset);push_u64(out,s.size);push_u32(out,s.link);push_u32(out,s.info);push_u64(out,s.alignment);push_u64(out,s.entsize);}
fn symbol(out:&mut Vec<u8>,name:u32,info:u8,shndx:u16,value:u64,size:u64){push_u32(out,name);out.push(info);out.push(0);push_u16(out,shndx);push_u64(out,value);push_u64(out,size);}

/// Emit ELF64 ET_REL object with real x86-64 instructions and call relocations.
pub fn object(module:&Module)->Result<Vec<u8>,String>{
    object_inner(module, None)
}

/// Emit ELF64 ET_REL object with DWARF v4 `.debug_info`, `.debug_abbrev`, `.debug_str`, and `.debug_line` symbols.
pub fn object_with_debug(module: &Module, source_file: &str) -> Result<Vec<u8>, String> {
    object_inner(module, Some(source_file))
}

fn object_inner(module: &Module, debug_source: Option<&str>) -> Result<Vec<u8>, String> {
    if module.procedures.is_empty(){return Err("no functions to compile".into());}
    let mut text=Vec::new();let mut relocations=Vec::new();let mut symbols=Vec::new();let mut sym_lines=Vec::new();
    for p in &module.procedures {
        if !p.name.is_ascii() {return Err("non-ASCII external symbol names are not yet supported".into());}
        if p.operations.iter().any(|op|matches!(op,Op::StaticAddress{..})){align(&mut text,16);}
        let offset=text.len() as u64;
        let c=if module.has_wide_values() || module.has_unsigned_values() { compile_wide(p,module,TargetOs::Linux)? } else { compile_function(p)? };
        for r in c.relocs {relocations.push(Reloc{offset:r.offset+offset,name:r.name});}
        text.extend(c.bytes);
        symbols.push((p.name.clone(),offset,text.len() as u64-offset));
        sym_lines.push(p.source_line);
    }
    let extern_names:Vec<String>=module.externs.iter().map(|e|e.name.clone()).collect();
    elf_object(text,symbols,&sym_lines,&extern_names,relocations,62,4,-4,debug_source)
}

/// Emit a macOS Mach-O 64-bit relocatable object file (`x86_64-apple-darwin` or `aarch64-apple-darwin`).
pub fn macho_object(module: &Module, arm64: bool) -> Result<Vec<u8>, String> {
    if arm64 {
        return crate::arm_codegen::macho_object(module);
    }
    if module.procedures.is_empty() { return Err("no functions to compile".into()); }
    let mut text = Vec::new();
    let mut relocations = Vec::new();
    let mut symbols = Vec::new();
    for p in &module.procedures {
        if !p.name.is_ascii() { return Err("non-ASCII external symbol names are not yet supported".into()); }
        if p.operations.iter().any(|op| matches!(op, Op::StaticAddress { .. })) { align(&mut text, 16); }
        let offset = text.len() as u64;
        let c = if module.has_wide_values() || module.has_unsigned_values() {
            compile_wide(p, module, TargetOs::Linux)?
        } else {
            compile_function(p)?
        };
        for r in c.relocs { relocations.push((r.offset + offset, r.name)); }
        text.extend(c.bytes);
        symbols.push((p.name.clone(), offset, text.len() as u64 - offset));
    }
    let extern_names: Vec<String> = module.externs.iter().map(|e| e.name.clone()).collect();
    crate::macho::emit_macho64(&text, &symbols, &extern_names, &relocations, false)
}

/// Emit a standalone macOS x86-64 Mach-O `MH_EXECUTE` binary (`--emit macho-exe`).
pub fn macho_executable(module: &Module) -> Result<Vec<u8>, String> {
    if module.procedures.is_empty() { return Err("no functions to compile".into()); }
    let mut text = Vec::new();
    let mut entry_offset = 0u64;
    let mut found_main = false;
    let mut offsets: HashMap<String, usize> = HashMap::new();
    let mut pending_relocs: Vec<(usize, String)> = Vec::new();
    for p in &module.procedures {
        if p.operations.iter().any(|op| matches!(op, Op::StaticAddress { .. })) { align(&mut text, 16); }
        let offset = text.len();
        offsets.insert(p.name.clone(), offset);
        if p.name == "main" {
            entry_offset = offset as u64;
            found_main = true;
        }
        let c = if module.has_wide_values() || module.has_unsigned_values() {
            compile_wide(p, module, TargetOs::Linux)?
        } else {
            compile_function(p)?
        };
        for r in c.relocs { pending_relocs.push((r.offset as usize + offset, r.name)); }
        text.extend(c.bytes);
    }
    if !found_main { return Err("macho-exe requires a `main` function".into()); }
    for (site, name) in pending_relocs {
        let target = *offsets.get(&name).ok_or_else(|| format!("macho-exe: unresolved symbol '{name}'"))?;
        let rel = (target as isize - (site as isize + 4)) as i32;
        text[site..site + 4].copy_from_slice(&rel.to_le_bytes());
    }
    crate::macho::emit_macho64_executable(&text, entry_offset, false)
}

/// Emit a Windows x86-64 PE/COFF relocatable `.obj` file with Win64 ABI and COFF relocations.
pub fn coff_object(module: &Module) -> Result<Vec<u8>, String> {
    if module.procedures.is_empty() { return Err("no functions to compile".into()); }
    let mut text = Vec::new();
    let mut relocations = Vec::new();
    let mut symbols = Vec::new();
    for p in &module.procedures {
        if !p.name.is_ascii() { return Err("non-ASCII external symbol names are not yet supported".into()); }
        if p.operations.iter().any(|op| matches!(op, Op::StaticAddress { .. })) { align(&mut text, 16); }
        let offset = text.len() as u64;
        let c = compile_wide(p, module, TargetOs::WindowsObj)?;
        if !c.iat_relocs.is_empty() {
            return Err("COFF relocatable object does not support direct PE IAT runtime ops; link against C/Win32 externs".into());
        }
        for r in c.relocs { relocations.push((r.offset + offset, r.name)); }
        text.extend(c.bytes);
        symbols.push((p.name.clone(), offset, text.len() as u64 - offset));
    }
    let extern_names: Vec<String> = module.externs.iter().map(|e| e.name.clone()).collect();
    crate::coff::emit_coff64(&text, &symbols, &extern_names, &relocations)
}

/// Emit a standard `ar` static library archive (`.a` with ELF64 `.o`, or `.lib` with COFF `.obj`).
pub fn static_archive(module: &Module, coff: bool) -> Result<Vec<u8>, String> {
    let (member, obj) = if coff {
        ("blitz.obj", coff_object(module)?)
    } else {
        ("blitz.o", object(module)?)
    };
    let exported: Vec<String> = module.procedures.iter().map(|p| p.name.clone()).collect();
    crate::coff::emit_static_archive(member, &obj, &exported)
}

pub(crate) fn arm_object(text:Vec<u8>,symbols:Vec<(String,u64,u64)>,calls:Vec<(u64,String)>)->Result<Vec<u8>,String>{
    elf_object(text,symbols,&[],&[],calls.into_iter().map(|(offset,name)|Reloc{offset,name}).collect(),183,283,0,None)
}

fn push_uleb128(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 { b |= 0x80; }
        out.push(b);
        if v == 0 { break; }
    }
}

fn push_sleb128(out: &mut Vec<u8>, mut v: i64) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        let done = (v == 0 && (b & 0x40) == 0) || (v == -1 && (b & 0x40) != 0);
        out.push(if done { b } else { b | 0x80 });
        if done { break; }
    }
}

struct DwarfSections {
    debug_info: Vec<u8>,
    rela_debug_info: Vec<u8>,
    debug_abbrev: Vec<u8>,
    debug_str: Vec<u8>,
    debug_line: Vec<u8>,
    rela_debug_line: Vec<u8>,
}

fn build_dwarf_v4(source_file: &str, text_len: u64, symbols: &[(String, u64, u64)], sym_lines: &[u32]) -> DwarfSections {
    // 1. .debug_str
    let mut debug_str = Vec::new();
    let mut add_dstr = |s: &str| -> u32 {
        let off = debug_str.len() as u32;
        debug_str.extend_from_slice(s.as_bytes());
        debug_str.push(0);
        off
    };
    let prod_off = add_dstr(concat!("Blitz ", env!("CARGO_PKG_VERSION")));
    let src_off = add_dstr(source_file);
    let dir_off = add_dstr(".");
    let sym_str_offs: Vec<u32> = symbols.iter().map(|(n, _, _)| add_dstr(n)).collect();

    // 2. .debug_abbrev (CU = abbrev 1, subprogram = abbrev 2)
    let debug_abbrev = vec![
        // Abbrev 1: DW_TAG_compile_unit (0x11), DW_CHILDREN_yes (1)
        1, 0x11, 1,
        0x25, 0x0e, // DW_AT_producer, DW_FORM_strp
        0x13, 0x05, // DW_AT_language, DW_FORM_data2
        0x03, 0x0e, // DW_AT_name, DW_FORM_strp
        0x1b, 0x0e, // DW_AT_comp_dir, DW_FORM_strp
        0x11, 0x01, // DW_AT_low_pc, DW_FORM_addr
        0x12, 0x06, // DW_AT_high_pc, DW_FORM_data4 (offset from low_pc in DWARF v4)
        0x10, 0x17, // DW_AT_stmt_list, DW_FORM_sec_offset
        0, 0,
        // Abbrev 2: DW_TAG_subprogram (0x2e), DW_CHILDREN_no (0)
        2, 0x2e, 0,
        0x03, 0x0e, // DW_AT_name, DW_FORM_strp
        0x11, 0x01, // DW_AT_low_pc, DW_FORM_addr
        0x12, 0x06, // DW_AT_high_pc, DW_FORM_data4
        0x3a, 0x0b, // DW_AT_decl_file, DW_FORM_data1
        0x3b, 0x06, // DW_AT_decl_line, DW_FORM_data4
        0, 0,
        0, // end of abbrev table
    ];

    // 3. .debug_info + .rela.debug_info (R_X86_64_64 = type 1 targeting .text sym index 1)
    let mut cu_body = Vec::new();
    let mut rela_debug_info = Vec::new();
    push_u16(&mut cu_body, 4); // DWARF version 4
    push_u32(&mut cu_body, 0); // debug_abbrev_offset
    cu_body.push(8); // address_size = 8

    // DIE 1: compile_unit
    cu_body.push(1);
    push_u32(&mut cu_body, prod_off);
    push_u16(&mut cu_body, 0x001c); // DW_LANG_Rust
    push_u32(&mut cu_body, src_off);
    push_u32(&mut cu_body, dir_off);
    let cu_low_pc_off = 4 + cu_body.len() as u64;
    push_u64(&mut cu_body, 0);
    // R_X86_64_64 (1) referencing section symbol .text (sym index 1) + addend 0
    push_u64(&mut rela_debug_info, cu_low_pc_off);
    push_u64(&mut rela_debug_info, (1u64 << 32) | 1u64);
    rela_debug_info.extend_from_slice(&0i64.to_le_bytes());
    push_u32(&mut cu_body, text_len as u32);
    push_u32(&mut cu_body, 0); // stmt_list = 0

    // Child DIEs: subprograms
    for (idx, ((_, off, size), &name_off)) in symbols.iter().zip(sym_str_offs.iter()).enumerate() {
        cu_body.push(2);
        push_u32(&mut cu_body, name_off);
        let fn_low_pc_off = 4 + cu_body.len() as u64;
        push_u64(&mut cu_body, *off);
        push_u64(&mut rela_debug_info, fn_low_pc_off);
        push_u64(&mut rela_debug_info, (1u64 << 32) | 1u64);
        rela_debug_info.extend_from_slice(&(*off as i64).to_le_bytes());
        push_u32(&mut cu_body, *size as u32);
        cu_body.push(1); // decl_file = 1
        let dline = sym_lines.get(idx).copied().filter(|&l| l > 0).unwrap_or((idx + 1) as u32);
        push_u32(&mut cu_body, dline); // decl_line
    }
    cu_body.push(0); // end children of CU

    let mut debug_info = Vec::with_capacity(4 + cu_body.len());
    push_u32(&mut debug_info, cu_body.len() as u32);
    debug_info.extend_from_slice(&cu_body);

    // 4. .debug_line (DWARF v4 line number program) + .rela.debug_line
    let mut line_hdr = Vec::new();
    line_hdr.push(1); // minimum_instruction_length
    line_hdr.push(1); // maximum_operations_per_instruction
    line_hdr.push(1); // default_is_stmt
    line_hdr.push((-5i8) as u8); // line_base
    line_hdr.push(14); // line_range
    line_hdr.push(13); // opcode_base
    line_hdr.extend_from_slice(&[0, 1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 1]); // standard_opcode_lengths
    line_hdr.push(0); // include_directories (empty)
    line_hdr.extend_from_slice(source_file.as_bytes());
    line_hdr.push(0);
    line_hdr.push(0); // dir_idx
    line_hdr.push(0); // mtime
    line_hdr.push(0); // file size
    line_hdr.push(0); // end of file_names

    let mut line_prog = Vec::new();
    // DW_LNE_set_address (extended op 2, len 9) -> reloc at offset + 3
    let set_addr_reloc_in_prog = line_prog.len() + 3;
    line_prog.extend_from_slice(&[0x00, 0x09, 0x02]);
    push_u64(&mut line_prog, 0);

    let mut prev_pc = 0u64;
    let mut prev_line = 1i64;
    for (idx, (_, off, _)) in symbols.iter().enumerate() {
        let target_line = sym_lines.get(idx).copied().filter(|&l| l > 0).unwrap_or((idx + 1) as u32) as i64;
        if *off > prev_pc {
            line_prog.push(0x02); // DW_LNS_advance_pc
            push_uleb128(&mut line_prog, *off - prev_pc);
            prev_pc = *off;
        }
        if target_line != prev_line {
            line_prog.push(0x03); // DW_LNS_advance_line
            push_sleb128(&mut line_prog, target_line - prev_line);
            prev_line = target_line;
        }
        line_prog.push(0x01); // DW_LNS_copy
    }
    if text_len > prev_pc {
        line_prog.push(0x02); // DW_LNS_advance_pc
        push_uleb128(&mut line_prog, text_len - prev_pc);
    }
    line_prog.extend_from_slice(&[0x00, 0x01, 0x01]); // DW_LNE_end_sequence

    // Assemble .debug_line unit: unit_length(4) + version(2) + header_length(4) + line_hdr + line_prog
    let unit_len = 2 + 4 + line_hdr.len() + line_prog.len();
    let mut debug_line = Vec::with_capacity(4 + unit_len);
    push_u32(&mut debug_line, unit_len as u32);
    push_u16(&mut debug_line, 4); // DWARF v4
    push_u32(&mut debug_line, line_hdr.len() as u32);
    debug_line.extend_from_slice(&line_hdr);
    let prog_start_in_sec = debug_line.len();
    debug_line.extend_from_slice(&line_prog);

    let mut rela_debug_line = Vec::new();
    push_u64(&mut rela_debug_line, (prog_start_in_sec + set_addr_reloc_in_prog) as u64);
    push_u64(&mut rela_debug_line, (1u64 << 32) | 1u64); // R_X86_64_64 -> .text
    rela_debug_line.extend_from_slice(&0i64.to_le_bytes());

    DwarfSections { debug_info, rela_debug_info, debug_abbrev, debug_str, debug_line, rela_debug_line }
}

fn elf_object(text:Vec<u8>,symbols:Vec<(String,u64,u64)>,sym_lines:&[u32],extern_names:&[String],relocations:Vec<Reloc>,machine:u16,reloc_type:u64,addend:i64,debug_source:Option<&str>)->Result<Vec<u8>,String>{
    let mut strings=vec![0];let mut symtab=vec![];
    symbol(&mut symtab,0,0,0,0,0); // null
    symbol(&mut symtab,0,3,1,0,0); // local section symbol .text
    let mut indices=HashMap::new();
    let mut next_sym=2u64;
    for (name,off,size) in &symbols {
        let name_index=strtab_add(&mut strings,name)?;
        symbol(&mut symtab,name_index,0x12,1,*off,*size); // GLOBAL FUNC
        indices.insert(name.clone(),next_sym);
        next_sym+=1;
    }
    for name in extern_names {
        if !name.is_ascii() { return Err("non-ASCII extern symbol names are unsupported".into()); }
        if !indices.contains_key(name) {
            let name_index=strtab_add(&mut strings,name)?;
            symbol(&mut symtab,name_index,0x10,0,0,0); // GLOBAL NOTYPE SHN_UNDEF
            indices.insert(name.clone(),next_sym);
            next_sym+=1;
        }
    }
    let mut rela=Vec::new();
    for r in &relocations {
        let sym=indices.get(&r.name).ok_or_else(||format!("call to undefined function '{}'",r.name))?;
        push_u64(&mut rela,r.offset);
        push_u64(&mut rela,(sym<<32)|reloc_type);
        rela.extend_from_slice(&addend.to_le_bytes());
    }
    let dwarf = debug_source.map(|src| build_dwarf_v4(src, text.len() as u64, &symbols, sym_lines));
    let mut shstr=vec![0];
    let t=strtab_add(&mut shstr,".text")?;
    let rel=strtab_add(&mut shstr,".rela.text")?;
    let sym=strtab_add(&mut shstr,".symtab")?;
    let st=strtab_add(&mut shstr,".strtab")?;
    let sh=strtab_add(&mut shstr,".shstrtab")?;
    let gnu_stack=strtab_add(&mut shstr,".note.GNU-stack")?;
    let (d_info, d_rinfo, d_abbrev, d_str, d_line, d_rline) = if dwarf.is_some() {
        (
            strtab_add(&mut shstr, ".debug_info")?,
            strtab_add(&mut shstr, ".rela.debug_info")?,
            strtab_add(&mut shstr, ".debug_abbrev")?,
            strtab_add(&mut shstr, ".debug_str")?,
            strtab_add(&mut shstr, ".debug_line")?,
            strtab_add(&mut shstr, ".rela.debug_line")?,
        )
    } else {
        (0, 0, 0, 0, 0, 0)
    };
    let empty_stack: Vec<u8> = Vec::new();
    let mut out=vec![0;64];
    let mut sections=vec![Section{name:0,typ:0,flags:0,offset:0,size:0,link:0,info:0,alignment:0,entsize:0}];
    let mut emit_sec = |name: u32, typ: u32, flags: u64, bytes: &[u8], alignment: u64, link: u32, info: u32, entsize: u64| {
        align(&mut out, alignment as usize);
        let offset = out.len() as u64;
        out.extend_from_slice(bytes);
        sections.push(Section{name,typ,flags,offset,size:bytes.len() as u64,link,info,alignment,entsize});
    };
    emit_sec(t,1,6,&text,16,0,0,0);          // 1: .text
    emit_sec(rel,4,0,&rela,8,3,1,24);        // 2: .rela.text
    emit_sec(sym,2,0,&symtab,8,4,2,24);      // 3: .symtab
    emit_sec(st,3,0,&strings,1,0,0,0);       // 4: .strtab
    emit_sec(sh,3,0,&shstr,1,0,0,0);         // 5: .shstrtab
    emit_sec(gnu_stack,1,0,&empty_stack,1,0,0,0); // 6: .note.GNU-stack
    if let Some(ref dw) = dwarf {
        emit_sec(d_info, 1, 0, &dw.debug_info, 1, 0, 0, 0);          // 7: .debug_info
        emit_sec(d_rinfo, 4, 0, &dw.rela_debug_info, 8, 3, 7, 24);   // 8: .rela.debug_info
        emit_sec(d_abbrev, 1, 0, &dw.debug_abbrev, 1, 0, 0, 0);      // 9: .debug_abbrev
        emit_sec(d_str, 1, 0x30, &dw.debug_str, 1, 0, 0, 1);         // 10: .debug_str (SHF_MERGE|SHF_STRINGS)
        emit_sec(d_line, 1, 0, &dw.debug_line, 1, 0, 0, 0);          // 11: .debug_line
        emit_sec(d_rline, 4, 0, &dw.rela_debug_line, 8, 3, 11, 24);  // 12: .rela.debug_line
    }
    align(&mut out,8);
    let shoff=out.len() as u64;
    let shnum = sections.len() as u16;
    for s in &sections {section(&mut out,s);}
    let mut header=Vec::new();
    header.extend_from_slice(b"\x7fELF");header.extend_from_slice(&[2,1,1,0,0]);header.extend_from_slice(&[0;7]);
    push_u16(&mut header,1);push_u16(&mut header,machine);push_u32(&mut header,1);push_u64(&mut header,0);
    push_u64(&mut header,0);push_u64(&mut header,shoff);push_u32(&mut header,0);
    push_u16(&mut header,64);push_u16(&mut header,0);push_u16(&mut header,0);
    push_u16(&mut header,64);push_u16(&mut header,shnum);push_u16(&mut header,5);
    assert_eq!(header.len(),64);
    out[0..64].copy_from_slice(&header);
    Ok(out)
}

/// Emit a static ELF executable with a Linux syscall entry stub.
/// All internal calls use signed PC-relative displacements; no external linker.
pub fn executable(module: &Module) -> Result<Vec<u8>, String> {
    
    let main = module.procedures.iter().find(|p| p.name == "main").ok_or("native executable requires a main function")?;
    if !main.params.is_empty() || !matches!(main.result, Type::Unit | Type::I32) {
        return Err("native main must have no parameters and return () or i32".into());
    }
    // Align the initial stack, call main, pass eax to Linux exit(2).
    let mut code = Code::default();
    code.put(&[0x48,0x83,0xe4,0xf0]);
    code.call("main");
    code.put(&[0x89,0xc7,0xb8,60,0,0,0,0x0f,0x05,0x0f,0x0b]);
    let mut symbols = HashMap::new();
    for p in &module.procedures {
        if p.operations.iter().any(|op|matches!(op,Op::StaticAddress{..})){align(&mut code.bytes,16);}
        let start = code.bytes.len();
        if symbols.insert(p.name.clone(), start).is_some() { return Err("duplicate function symbol".into()); }
        let c = if module.has_wide_values() || module.has_unsigned_values() { compile_wide(p,module,TargetOs::Linux)? } else { compile_function(p)? };
        code.bytes.extend(c.bytes);
        for r in c.relocs { code.relocs.push(Reloc { offset: r.offset + start as u64, name: r.name }); }
    }
    for r in code.relocs {
        let target = *symbols.get(&r.name).ok_or_else(|| format!("undefined function '{}'", r.name))?;
        let displacement = i32::try_from(target as i128 - r.offset as i128 - 4).map_err(|_| "call displacement overflow")?;
        let offset = r.offset as usize;
        code.bytes[offset..offset+4].copy_from_slice(&displacement.to_le_bytes());
    }
    Ok(static_elf(code.bytes,62))
}

/// Emit a standalone Windows x86-64 PE32+ executable (no external linker).
pub fn pe_executable(module: &Module) -> Result<Vec<u8>, String> {
    let main = module.procedures.iter().find(|p| p.name == "main").ok_or("native executable requires a main function")?;
    if !main.params.is_empty() || !matches!(main.result, Type::Unit | Type::I32) {
        return Err("native main must have no parameters and return () or i32".into());
    }
    // Entry point: establish 16-byte aligned stack + 32-byte Win64 shadow space,
    // call internal `main`, then pass eax as exit code to KERNEL32!ExitProcess.
    let mut code = Code::default();
    code.put(&[0x55, 0x48, 0x89, 0xe5, 0x48, 0x83, 0xe4, 0xf0, 0x48, 0x83, 0xec, 0x20]);
    code.call("main");
    code.put(&[0x89, 0xc1]); // mov ecx, eax
    code.call_iat(crate::pe::IAT_EXIT_PROCESS);
    code.put(&[0x0f, 0x0b]); // ud2
    let mut symbols = HashMap::new();
    for p in &module.procedures {
        if p.operations.iter().any(|op| matches!(op, Op::StaticAddress{..})) { align(&mut code.bytes, 16); }
        let start = code.bytes.len();
        if symbols.insert(p.name.clone(), start).is_some() { return Err("duplicate function symbol".into()); }
        let c = if module.has_wide_values() || module.has_unsigned_values() {
            compile_wide(p, module, TargetOs::Windows)?
        } else {
            compile_function(p)?
        };
        code.bytes.extend(c.bytes);
        for r in c.relocs { code.relocs.push(Reloc { offset: r.offset + start as u64, name: r.name }); }
        for (off, slot) in c.iat_relocs { code.iat_relocs.push((off + start as u64, slot)); }
    }
    for r in code.relocs {
        let target = *symbols.get(&r.name).ok_or_else(|| format!("undefined function '{}'", r.name))?;
        let displacement = i32::try_from(target as i128 - r.offset as i128 - 4).map_err(|_| "call displacement overflow")?;
        let offset = r.offset as usize;
        code.bytes[offset..offset+4].copy_from_slice(&displacement.to_le_bytes());
    }
    let mut extra_imports: Vec<(String, String)> = module.externs.iter().map(|e| {
        let raw_lib = e.link_lib.as_deref().unwrap_or("KERNEL32.dll");
        let dll = if raw_lib.contains('.') { raw_lib.to_string() } else { format!("{raw_lib}.dll") };
        (dll, e.name.clone())
    }).collect();
    // Unused extra_imports slots are pruned automatically by pe::emit_pe64_with_imports.
    for fn_name in [
        "WSAStartup", "socket", "setsockopt", "bind", "listen",
        "accept", "connect", "recv", "send", "closesocket",
        "sendto", "recvfrom",
    ] {
        extra_imports.push(("WS2_32.dll".into(), fn_name.into()));
    }
    extra_imports.push(("ADVAPI32.dll".into(), "SystemFunction036".into()));
    crate::pe::emit_pe64_with_imports(code.bytes, &code.iat_relocs, &extra_imports)
}

pub(crate) fn static_elf(code:Vec<u8>,machine:u16)->Vec<u8> {
    const BASE: u64 = 0x400000;
    const TEXT: u64 = 4096;
    let size = TEXT + code.len() as u64;
    let mut out = b"\x7fELF".to_vec();
    out.extend_from_slice(&[2,1,1,0,0]); out.extend_from_slice(&[0;7]);
    push_u16(&mut out,2); push_u16(&mut out,machine); push_u32(&mut out,1);
    push_u64(&mut out,BASE+TEXT); push_u64(&mut out,64); push_u64(&mut out,0); push_u32(&mut out,0);
    push_u16(&mut out,64); push_u16(&mut out,56); push_u16(&mut out,2);
    push_u16(&mut out,0); push_u16(&mut out,0); push_u16(&mut out,0);
    // PT_LOAD: read/execute only. PT_GNU_STACK: read/write, not executable.
    push_u32(&mut out,1); push_u32(&mut out,5); push_u64(&mut out,0);
    push_u64(&mut out,BASE); push_u64(&mut out,BASE); push_u64(&mut out,size); push_u64(&mut out,size); push_u64(&mut out,4096);
    push_u32(&mut out,0x6474e551); push_u32(&mut out,6);
    for n in [0,0,0,0,0,16] { push_u64(&mut out,n); }
    out.resize(TEXT as usize,0); out.extend(code); out
}

pub fn compile(source:&str)->Result<Vec<u8>,String>{let module=ir::compile_source(source)?;object(&module)}

pub fn run(args:&[std::ffi::OsString])->Result<(),String>{
    if !cfg!(all(any(target_os="linux",target_os="windows"),target_arch="x86_64")) {return Err("native backend currently targets x86-64 Linux and Windows".into());}
    if args.is_empty(){return Err("usage: blitz native SOURCE.rs -o OUTPUT [--emit object|exe|pe|elf]".into());}
    let input=Path::new(&args[0]);
    let mut output=None;let mut emit="exe";let mut debug_info=false;
    let mut i=1;
    while i<args.len(){match args[i].to_str(){
        Some("-o") if i+1<args.len()=>{output=Some(std::path::PathBuf::from(&args[i+1]));i+=2;}
        Some("--emit") if i+1<args.len()=>{emit=args[i+1].to_str().ok_or("invalid emit mode")?;i+=2;}
        Some("-g") | Some("--debug")=>{debug_info=true;i+=1;}
        _=>return Err(format!("unexpected native option: {:?}",args[i])),
    }}
    if !matches!(emit,"exe"|"object"|"coff"|"elf-obj"|"elf-debug"|"macho"|"macho-arm64"|"macho-exe"|"archive"|"lib"|"pe"|"elf"|"wasm"|"wasi") {
        return Err("--emit must be 'exe', 'object', 'coff', 'elf-obj', 'elf-debug', 'macho', 'macho-arm64', 'macho-exe', 'archive', 'lib', 'pe', 'elf', 'wasm', or 'wasi'".into());
    }
    let output=output.ok_or("native requires -o OUTPUT")?;
    let mut module=ir::compile_file(input)?;
    if matches!(emit, "object" | "coff" | "elf-obj" | "elf-debug" | "macho" | "macho-arm64") {
        crate::optimizer::optimize_procedures(&mut module);
    } else {
        crate::optimizer::optimize(&mut module);
    }
    let is_pe = emit == "pe" || (emit == "exe" && cfg!(target_os = "windows"));
    let is_raw_artifact = matches!(emit, "object" | "coff" | "elf-obj" | "elf-debug" | "macho" | "macho-arm64" | "macho-exe" | "archive" | "lib" | "wasm" | "wasi");
    let src_name = input.file_name().and_then(|s| s.to_str()).unwrap_or("main.rs");
    let bytes = match emit {
        "coff" => coff_object(&module)?,
        "elf-debug" => object_with_debug(&module, src_name)?,
        "elf-obj" => if debug_info { object_with_debug(&module, src_name)? } else { object(&module)? },
        "macho" => macho_object(&module, false)?,
        "macho-arm64" => macho_object(&module, true)?,
        "macho-exe" => macho_executable(&module)?,
        "object" => if cfg!(target_os = "windows") && !debug_info { coff_object(&module)? } else if debug_info { object_with_debug(&module, src_name)? } else { object(&module)? },
        "archive" => static_archive(&module, cfg!(target_os = "windows"))?,
        "lib" => static_archive(&module, true)?,
        "wasm" => crate::wasm::compile_module(&module)?,
        "wasi" => crate::wasm::compile_wasi_module(&module)?,
        _ if is_pe => pe_executable(&module)?,
        _ => executable(&module)?,
    };
    if is_raw_artifact { std::fs::write(&output, bytes).map_err(|e| e.to_string())?; return Ok(()); }
    #[cfg(unix)] {
        use std::os::unix::fs::OpenOptionsExt;
        use std::io::Write;
        let mut temporary = output.clone();
        temporary.set_extension(format!("blitz-{}-{}.tmp", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o755).open(&temporary).map_err(|e| e.to_string())?;
        let result = file.write_all(&bytes).and_then(|_| { drop(file); std::fs::rename(&temporary, &output) });
        if result.is_err() { let _ = std::fs::remove_file(&temporary); }
        result.map_err(|e| e.to_string())?;
        println!("blitz: independently generated x86-64 machine code -> {}",output.display());
        Ok(())
    }
    #[cfg(not(unix))] {
        use std::io::Write;
        let mut temporary = output.clone();
        temporary.set_extension(format!("blitz-{}-{}.tmp", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temporary).map_err(|e| e.to_string())?;
        let result = file.write_all(&bytes).and_then(|_| {
            drop(file);
            if output.exists() { let _ = std::fs::remove_file(&output); }
            std::fs::rename(&temporary, &output)
        });
        if result.is_err() { let _ = std::fs::remove_file(&temporary); }
        result.map_err(|e| e.to_string())?;
        println!("blitz: independently generated x86-64 PE64 machine code -> {}",output.display());
        Ok(())
    }
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn elf_headers_and_relocations(){
        let b=compile("fn twice(x:i32)->i32{x*2} fn main()->i32{twice(5)}").unwrap();
        assert_eq!(&b[..4],b"\x7fELF");assert_eq!(u16::from_le_bytes(b[18..20].try_into().unwrap()),62);
        assert!(b.windows(5).any(|w|w==b"twice"));
        // .rela.text must contain a relocation for the call.
        assert!(b.windows(10).any(|w|w==b".rela.text"));
    }
    #[test] fn reject_undefined_external(){
        let mut m=ir::compile_source("fn main()->i32{1}").unwrap();
        m.procedures[0].operations.insert(0,Op::Call{id:None,name:"missing".into(),args:vec![]});
        assert!(object(&m).is_err());
    }
}

fn emit_win64_write(c:&mut Code,fd:u8) {
    // Expects buffer pointer in RSI and byte length in EDI (both Win64 callee-saved).
    let std_handle:i32 = if fd==1 { -11 } else { -12 };
    c.put(&[0x53,0x48,0x89,0xe3,0x48,0x83,0xec,0x40,0x48,0x83,0xe4,0xf0,0xb9]);
    c.dword(std_handle);
    c.call_iat(crate::pe::IAT_GET_STD_HANDLE);
    c.put(&[0x48,0x89,0xc1,0x48,0x89,0xf2,0x41,0x89,0xf8,0x4c,0x8d,0x4c,0x24,0x30,0x48,0xc7,0x44,0x24,0x20,0,0,0,0]);
    c.call_iat(crate::pe::IAT_WRITE_FILE);
    c.put(&[0x48,0x89,0xdc,0x5b]);
}

fn emit_write_bytes(c:&mut Code,os:TargetOs,fd:u8,bytes:&[u8])->Result<(),String> {
    if bytes.is_empty() { return Ok(()); }
    let len=i32::try_from(bytes.len()).map_err(|_|"write payload too large")?;
    // lea rsi, [rip+5]; jmp +len; <bytes>
    c.put(&[0x48,0x8d,0x35,5,0,0,0,0xe9]);
    c.dword(len);
    c.put(bytes);
    match os {
        TargetOs::Linux => {
            c.put(&[0xbf]); c.dword(i32::from(fd));
            c.put(&[0xba]); c.dword(len);
            c.put(&[0xb8,1,0,0,0,0x0f,0x05]);
        }
        TargetOs::Windows | TargetOs::WindowsObj => {
            c.put(&[0xbf]); c.dword(len);
            emit_win64_write(c,fd);
        }
    }
    Ok(())
}

fn emit_write_int(c:&mut Code,os:TargetOs,fd:u8,signed:bool)->Result<(),String> {
    // Expects 64-bit integer value in RAX.
    c.put(&[0x48,0x83,0xec,0x20]); // sub rsp, 32
    c.put(&[0x48,0x8d,0x74,0x24,0x20]); // lea rsi, [rsp + 32]
    c.put(&[0x45,0x31,0xc0]); // xor r8d, r8d
    if signed {
        c.put(&[0x48,0x85,0xc0,0x79,0x06,0x41,0xb0,0x01,0x48,0xf7,0xd8]);
    }
    c.put(&[0xb9,10,0,0,0]); // mov ecx, 10
    let loop_start=c.bytes.len();
    c.put(&[0x31,0xd2,0x48,0xf7,0xf1,0x80,0xc2,b'0',0x48,0xff,0xce,0x88,0x16,0x48,0x85,0xc0]);
    let rel=(loop_start as isize - (c.bytes.len() as isize + 2)) as i8;
    c.put(&[0x75,rel as u8]);
    if signed {
        c.put(&[0x45,0x84,0xc0,0x74,0x06,0x48,0xff,0xce,0xc6,0x06,b'-']);
    }
    c.put(&[0x48,0x8d,0x54,0x24,0x20,0x48,0x29,0xf2]); // lea rdx,[rsp+32]; sub rdx,rsi
    match os {
        TargetOs::Linux => {
            c.put(&[0xbf]); c.dword(i32::from(fd));
            c.put(&[0xb8,1,0,0,0,0x0f,0x05]);
        }
        TargetOs::Windows | TargetOs::WindowsObj => {
            c.put(&[0x89,0xd7]); // mov edi, edx
            emit_win64_write(c,fd);
        }
    }
    c.put(&[0x48,0x83,0xc4,0x20]); // add rsp, 32
    Ok(())
}

fn patch_rel32(c:&mut Code,at:usize,target:usize)->Result<(),String> {
    let d=i32::try_from(target as i128 - at as i128 - 4).map_err(|_|"jump displacement overflow")?;
    c.bytes[at..at+4].copy_from_slice(&d.to_le_bytes());
    Ok(())
}

fn emit_copy_cstr(c:&mut Code,fail_jumps:&mut Vec<usize>) {
    // rsi = src ptr, rcx = len; copies into [rsp + 64] with NUL terminator.
    c.put(&[0x48,0x81,0xf9,0xff,0x01,0x00,0x00,0x0f,0x83]); // cmp rcx, 511; jae fail
    fail_jumps.push(c.bytes.len());
    c.dword(0);
    c.put(&[0x48,0x8d,0x7c,0x24,0x40,0xfc,0xf3,0xa4,0xc6,0x07,0x00]); // lea rdi,[rsp+64]; cld; rep movsb; mov byte [rdi],0
}

fn emit_file_write(c:&mut Code,os:TargetOs)->Result<(),String> {
    // Expects rsi=path_ptr, rcx=path_len, r12=data_ptr, r13=data_len. Result bool in rax.
    c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec]);
    c.dword(640);
    let mut fail_jumps=Vec::new();
    emit_copy_cstr(c,&mut fail_jumps);
    let mut done_jumps=Vec::new();
    match os {
        TargetOs::Linux => {
            // openat(AT_FDCWD=-100, [rsp+64], O_WRONLY|O_CREAT|O_TRUNC=0x241, 0o644=0x1a4)
            c.put(&[0x48,0xc7,0xc7,0x9c,0xff,0xff,0xff,0x48,0x8d,0x74,0x24,0x40,0xba,0x41,0x02,0x00,0x00,0x41,0xba,0xa4,0x01,0x00,0x00,0xb8,0x01,0x01,0x00,0x00,0x0f,0x05]);
            c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0); // js fail
            c.put(&[0x49,0x89,0xc6]); // mov r14, rax (fd)
            let loop_top=c.bytes.len();
            c.put(&[0x4d,0x85,0xed,0x0f,0x84]); let j_ok=c.bytes.len(); c.dword(0); // test r13,r13; jz ok
            c.put(&[0x4c,0x89,0xf7,0x4c,0x89,0xe6,0x4c,0x89,0xea,0xb8,0x01,0x00,0x00,0x00,0x0f,0x05]); // write
            c.put(&[0x48,0x85,0xc0,0x0f,0x8e]); let j_err=c.bytes.len(); c.dword(0); // jle err
            c.put(&[0x49,0x01,0xc4,0x49,0x29,0xc5,0xe9]);
            let j_back=c.bytes.len(); c.dword(0);
            patch_rel32(c,j_back,loop_top)?;
            let ok_pos=c.bytes.len();
            patch_rel32(c,j_ok,ok_pos)?;
            c.put(&[0x41,0xbf,0x01,0x00,0x00,0x00,0xe9]); let j_close=c.bytes.len(); c.dword(0);
            let err_pos=c.bytes.len();
            patch_rel32(c,j_err,err_pos)?;
            c.put(&[0x45,0x31,0xff]); // xor r15d, r15d
            let close_pos=c.bytes.len();
            patch_rel32(c,j_close,close_pos)?;
            c.put(&[0x4c,0x89,0xf7,0xb8,0x03,0x00,0x00,0x00,0x0f,0x05,0x4c,0x89,0xf8,0xe9]);
            done_jumps.push(c.bytes.len()); c.dword(0);
        }
        TargetOs::Windows | TargetOs::WindowsObj => {
            // CreateFileA([rsp+64], GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS=2, 0x80, NULL)
            c.put(&[0x48,0x8d,0x4c,0x24,0x40,0xba,0x00,0x00,0x00,0x40,0x41,0xb8,0x01,0x00,0x00,0x00,0x45,0x31,0xc9]);
            c.put(&[0x48,0xc7,0x44,0x24,0x20,0x02,0x00,0x00,0x00,0x48,0xc7,0x44,0x24,0x28,0x80,0x00,0x00,0x00,0x48,0xc7,0x44,0x24,0x30,0x00,0x00,0x00,0x00]);
            c.call_iat(crate::pe::IAT_CREATE_FILE_A);
            c.put(&[0x48,0x83,0xf8,0xff,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
            c.put(&[0x49,0x89,0xc6]); // mov r14, rax
            c.put(&[0x4c,0x89,0xf1,0x4c,0x89,0xe2,0x45,0x89,0xe8,0x4c,0x8d,0x4c,0x24,0x38,0x48,0xc7,0x44,0x24,0x20,0x00,0x00,0x00,0x00]);
            c.call_iat(crate::pe::IAT_WRITE_FILE);
            c.put(&[0x85,0xc0,0x41,0x0f,0x95,0xc7,0x45,0x0f,0xb6,0xff]); // r15 = (eax != 0)
            c.put(&[0x4c,0x89,0xf1]);
            c.call_iat(crate::pe::IAT_CLOSE_HANDLE);
            c.put(&[0x4c,0x89,0xf8,0xe9]); done_jumps.push(c.bytes.len()); c.dword(0);
        }
    }
    let fail_pos=c.bytes.len();
    for j in fail_jumps { patch_rel32(c,j,fail_pos)?; }
    c.put(&[0x31,0xc0]); // xor eax, eax
    let done_pos=c.bytes.len();
    for j in done_jumps { patch_rel32(c,j,done_pos)?; }
    c.put(&[0x48,0x89,0xdc]); // mov rsp, rbx
    Ok(())
}

fn emit_file_read(c:&mut Code,os:TargetOs)->Result<(),String> {
    // Expects rsi=path_ptr, rcx=path_len, r12=buf_ptr, r13=buf_cap. Result isize in rax (-1 on err).
    c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec]);
    c.dword(640);
    let mut fail_jumps=Vec::new();
    emit_copy_cstr(c,&mut fail_jumps);
    let mut done_jumps=Vec::new();
    match os {
        TargetOs::Linux => {
            c.put(&[0x48,0xc7,0xc7,0x9c,0xff,0xff,0xff,0x48,0x8d,0x74,0x24,0x40,0x31,0xd2,0x45,0x31,0xd2,0xb8,0x01,0x01,0x00,0x00,0x0f,0x05]);
            c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
            c.put(&[0x49,0x89,0xc6,0x45,0x31,0xff]); // r14=fd, r15=0
            let loop_top=c.bytes.len();
            c.put(&[0x4d,0x39,0xef,0x0f,0x83]); let j_full=c.bytes.len(); c.dword(0); // cmp r15, r13; jae done
            c.put(&[0x4c,0x89,0xf7,0x4b,0x8d,0x34,0x3c,0x4c,0x89,0xea,0x4c,0x29,0xfa,0x31,0xc0,0x0f,0x05]); // read
            c.put(&[0x48,0x85,0xc0,0x0f,0x84]); let j_eof=c.bytes.len(); c.dword(0);
            c.put(&[0x48,0x85,0xc0,0x0f,0x88]); let j_err=c.bytes.len(); c.dword(0);
            c.put(&[0x49,0x01,0xc7,0xe9]); let j_back=c.bytes.len(); c.dword(0);
            patch_rel32(c,j_back,loop_top)?;
            let err_pos=c.bytes.len();
            patch_rel32(c,j_err,err_pos)?;
            c.put(&[0x49,0xc7,0xc7,0xff,0xff,0xff,0xff]); // r15 = -1
            let close_pos=c.bytes.len();
            patch_rel32(c,j_full,close_pos)?;
            patch_rel32(c,j_eof,close_pos)?;
            c.put(&[0x4c,0x89,0xf7,0xb8,0x03,0x00,0x00,0x00,0x0f,0x05,0x4c,0x89,0xf8,0xe9]);
            done_jumps.push(c.bytes.len()); c.dword(0);
        }
        TargetOs::Windows | TargetOs::WindowsObj => {
            // CreateFileA([rsp+64], GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING=3, 0x80, NULL)
            c.put(&[0x48,0x8d,0x4c,0x24,0x40,0xba,0x00,0x00,0x00,0x80,0x41,0xb8,0x01,0x00,0x00,0x00,0x45,0x31,0xc9]);
            c.put(&[0x48,0xc7,0x44,0x24,0x20,0x03,0x00,0x00,0x00,0x48,0xc7,0x44,0x24,0x28,0x80,0x00,0x00,0x00,0x48,0xc7,0x44,0x24,0x30,0x00,0x00,0x00,0x00]);
            c.call_iat(crate::pe::IAT_CREATE_FILE_A);
            c.put(&[0x48,0x83,0xf8,0xff,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
            c.put(&[0x49,0x89,0xc6,0x45,0x31,0xff]); // r14=handle, r15=0
            let loop_top=c.bytes.len();
            c.put(&[0x4d,0x39,0xef,0x0f,0x83]); let j_full=c.bytes.len(); c.dword(0);
            c.put(&[0x4c,0x89,0xf1,0x4b,0x8d,0x14,0x3c,0x4d,0x89,0xe8,0x4d,0x29,0xf8,0x4c,0x8d,0x4c,0x24,0x38,0x48,0xc7,0x44,0x24,0x20,0x00,0x00,0x00,0x00]);
            c.call_iat(crate::pe::IAT_READ_FILE);
            c.put(&[0x85,0xc0,0x0f,0x84]); let j_err=c.bytes.len(); c.dword(0);
            c.put(&[0x8b,0x44,0x24,0x38,0x85,0xc0,0x0f,0x84]); let j_eof=c.bytes.len(); c.dword(0);
            c.put(&[0x49,0x01,0xc7,0xe9]); let j_back=c.bytes.len(); c.dword(0);
            patch_rel32(c,j_back,loop_top)?;
            let close_pos=c.bytes.len();
            patch_rel32(c,j_full,close_pos)?;
            patch_rel32(c,j_err,close_pos)?;
            patch_rel32(c,j_eof,close_pos)?;
            c.put(&[0x4c,0x89,0xf1]);
            c.call_iat(crate::pe::IAT_CLOSE_HANDLE);
            c.put(&[0x4c,0x89,0xf8,0xe9]); done_jumps.push(c.bytes.len()); c.dword(0);
        }
    }
    let fail_pos=c.bytes.len();
    for j in fail_jumps { patch_rel32(c,j,fail_pos)?; }
    c.put(&[0x48,0xc7,0xc0,0xff,0xff,0xff,0xff]); // mov rax, -1
    let done_pos=c.bytes.len();
    for j in done_jumps { patch_rel32(c,j,done_pos)?; }
    c.put(&[0x48,0x89,0xdc]);
    Ok(())
}

fn emit_get_cmdline(c:&mut Code,os:TargetOs)->Result<(),String> {
    // Expects r12=buf_ptr, r13=buf_cap. Returns bytes written (usize) in rax.
    c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x40]);
    match os {
        TargetOs::Linux => {
            let path=b"/proc/self/cmdline\0";
            c.put(&[0x48,0x8d,0x35,5,0,0,0,0xe9]);
            c.dword(path.len() as i32);
            c.put(path);
            // openat(-100, rsi, 0, 0)
            c.put(&[0x48,0xc7,0xc7,0x9c,0xff,0xff,0xff,0x31,0xd2,0x45,0x31,0xd2,0xb8,0x01,0x01,0x00,0x00,0x0f,0x05]);
            c.put(&[0x48,0x85,0xc0,0x0f,0x88]); let j_fail=c.bytes.len(); c.dword(0);
            c.put(&[0x49,0x89,0xc6,0x45,0x31,0xff]); // r14=fd, r15=0
            let loop_top=c.bytes.len();
            c.put(&[0x4d,0x39,0xef,0x0f,0x83]); let j_full=c.bytes.len(); c.dword(0);
            c.put(&[0x4c,0x89,0xf7,0x4b,0x8d,0x34,0x3c,0x4c,0x89,0xea,0x4c,0x29,0xfa,0x31,0xc0,0x0f,0x05]);
            c.put(&[0x48,0x85,0xc0,0x0f,0x8e]); let j_eof=c.bytes.len(); c.dword(0);
            c.put(&[0x49,0x01,0xc7,0xe9]); let j_back=c.bytes.len(); c.dword(0);
            patch_rel32(c,j_back,loop_top)?;
            let close_pos=c.bytes.len();
            patch_rel32(c,j_full,close_pos)?;
            patch_rel32(c,j_eof,close_pos)?;
            c.put(&[0x4c,0x89,0xf7,0xb8,0x03,0x00,0x00,0x00,0x0f,0x05,0x4c,0x89,0xf8,0xe9]);
            let j_done=c.bytes.len(); c.dword(0);
            let fail_pos=c.bytes.len();
            patch_rel32(c,j_fail,fail_pos)?;
            c.put(&[0x31,0xc0]);
            let done_pos=c.bytes.len();
            patch_rel32(c,j_done,done_pos)?;
        }
        TargetOs::Windows | TargetOs::WindowsObj => {
            c.call_iat(crate::pe::IAT_GET_COMMAND_LINE_A);
            c.put(&[0x48,0x89,0xc6,0x45,0x31,0xff]); // rsi = cmdline ptr, r15 = 0
            let loop_top=c.bytes.len();
            c.put(&[0x4d,0x39,0xef,0x0f,0x83]); let j_end1=c.bytes.len(); c.dword(0); // cmp r15, r13; jae end
            c.put(&[0x42,0x0f,0xb6,0x04,0x3e,0x84,0xc0,0x0f,0x84]); // movzx eax, byte [rsi+r15]; test al,al; jz end
            let j_end2=c.bytes.len(); c.dword(0);
            c.put(&[0x43,0x88,0x04,0x3c,0x49,0xff,0xc7,0xe9]); // mov byte [r12+r15], al; inc r15; jmp loop_top
            let j_back=c.bytes.len(); c.dword(0);
            patch_rel32(c,j_back,loop_top)?;
            let end_pos=c.bytes.len();
            patch_rel32(c,j_end1,end_pos)?;
            patch_rel32(c,j_end2,end_pos)?;
            c.put(&[0x4c,0x89,0xf8]); // mov rax, r15
        }
    }
    c.put(&[0x48,0x89,0xdc]);
    Ok(())
}

fn emit_clock_ns(c:&mut Code,os:TargetOs) {
    match os {
        TargetOs::Linux => {
            // sub rsp, 32; mov edi, 1 (CLOCK_MONOTONIC); mov rsi, rsp; mov eax, 228; syscall
            c.put(&[0x48,0x83,0xec,0x20,0xbf,0x01,0x00,0x00,0x00,0x48,0x89,0xe6,0xb8,0xe4,0x00,0x00,0x00,0x0f,0x05]);
            // mov rax, [rsp]; imul rax, rax, 1_000_000_000; add rax, [rsp+8]; add rsp, 32
            c.put(&[0x48,0x8b,0x04,0x24,0x48,0x69,0xc0,0x00,0xca,0x9a,0x3b,0x48,0x03,0x44,0x24,0x08,0x48,0x83,0xc4,0x20]);
        }
        TargetOs::Windows | TargetOs::WindowsObj => {
            c.put(&[0x53,0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x20]);
            c.call_iat(crate::pe::IAT_GET_TICK_COUNT_64);
            // imul rax, rax, 1_000_000 (ms -> ns)
            c.put(&[0x48,0x69,0xc0,0x40,0x42,0x0f,0x00]);
            c.put(&[0x48,0x89,0xdc,0x5b]);
        }
    }
}

fn emit_get_env(c:&mut Code,os:TargetOs)->Result<(),String> {
    // Expects rsi=key_ptr, rcx=key_len, r12=buf_ptr, r13=buf_cap. Returns isize in rax (-1 if unset).
    c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec]);
    c.dword(640);
    match os {
        TargetOs::Linux => {
            c.put(&[0x48,0xc7,0xc0,0xff,0xff,0xff,0xff]); // Linux env::var reads /proc/self/environ
        }
        TargetOs::Windows | TargetOs::WindowsObj => {
            let mut fail_jumps = Vec::new();
            emit_copy_cstr(c, &mut fail_jumps);
            // GetEnvironmentVariableA(lpName=[rsp+64], lpBuffer=r12, nSize=r13d)
            c.put(&[0x48,0x8d,0x4c,0x24,0x40,0x4c,0x89,0xe2,0x45,0x89,0xe8]);
            c.call_iat(crate::pe::IAT_GET_ENV_VAR_A);
            c.put(&[0x85,0xc0,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
            c.put(&[0xe9]); let j_done = c.bytes.len(); c.dword(0);
            let fail_pos = c.bytes.len();
            for j in fail_jumps { patch_rel32(c, j, fail_pos)?; }
            c.put(&[0x48,0xc7,0xc0,0xff,0xff,0xff,0xff]);
            let done_pos = c.bytes.len();
            patch_rel32(c, j_done, done_pos)?;
        }
    }
    c.put(&[0x48,0x89,0xdc]);
    Ok(())
}

fn emit_stdin_read(c:&mut Code,os:TargetOs)->Result<(),String> {
    // Expects r12=buf_ptr, r13=buf_cap. Returns isize bytes read in rax (<=0 on EOF/err).
    match os {
        TargetOs::Linux => {
            // read(0, r12, r13)
            c.put(&[0x31,0xff,0x4c,0x89,0xe6,0x4c,0x89,0xea,0x31,0xc0,0x0f,0x05]);
        }
        TargetOs::Windows | TargetOs::WindowsObj => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x40]);
            c.put(&[0xb9,0xf6,0xff,0xff,0xff]); // mov ecx, -10 (STD_INPUT_HANDLE)
            c.call_iat(crate::pe::IAT_GET_STD_HANDLE);
            let mut fail_jumps = Vec::new();
            c.put(&[0x48,0x83,0xf8,0xff,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
            c.put(&[0x48,0x89,0xc1,0x4c,0x89,0xe2,0x45,0x89,0xe8,0x4c,0x8d,0x4c,0x24,0x30,0x48,0xc7,0x44,0x24,0x20,0,0,0,0]);
            c.call_iat(crate::pe::IAT_READ_FILE);
            c.put(&[0x85,0xc0,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
            c.put(&[0x8b,0x44,0x24,0x30,0xe9]); // mov eax, [rsp+0x30]; jmp done
            let j_done = c.bytes.len(); c.dword(0);
            let fail_pos = c.bytes.len();
            for j in fail_jumps { patch_rel32(c, j, fail_pos)?; }
            c.put(&[0x48,0xc7,0xc0,0xff,0xff,0xff,0xff]); // mov rax, -1
            let done_pos = c.bytes.len();
            patch_rel32(c, j_done, done_pos)?;
            c.put(&[0x48,0x89,0xdc]);
        }
    }
    Ok(())
}

fn emit_fs_path_op(c:&mut Code,os:TargetOs,is_mkdir:bool)->Result<(),String> {
    // Expects rsi=path_ptr, rcx=path_len. Returns bool in rax.
    c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec]);
    c.dword(640);
    let mut fail_jumps = Vec::new();
    emit_copy_cstr(c, &mut fail_jumps);
    match os {
        TargetOs::Linux => {
            if is_mkdir {
                // mkdirat(-100, [rsp+64], 0o755=0x1ed) -> SYS_mkdirat = 258 (0x102)
                c.put(&[0x48,0xc7,0xc7,0x9c,0xff,0xff,0xff,0x48,0x8d,0x74,0x24,0x40,0xba,0xed,0x01,0x00,0x00,0xb8,0x02,0x01,0x00,0x00,0x0f,0x05]);
            } else {
                // unlinkat(-100, [rsp+64], 0) -> SYS_unlinkat = 263 (0x107)
                c.put(&[0x48,0xc7,0xc7,0x9c,0xff,0xff,0xff,0x48,0x8d,0x74,0x24,0x40,0x31,0xd2,0xb8,0x07,0x01,0x00,0x00,0x0f,0x05]);
            }
            c.put(&[0x48,0x85,0xc0,0x0f,0x94,0xc0,0x0f,0xb6,0xc0,0xe9]);
        }
        TargetOs::Windows | TargetOs::WindowsObj => {
            c.put(&[0x48,0x8d,0x4c,0x24,0x40]); // lea rcx, [rsp+64]
            if is_mkdir {
                c.put(&[0x31,0xd2]); // xor edx, edx
                c.call_iat(crate::pe::IAT_CREATE_DIRECTORY_A);
            } else {
                c.call_iat(crate::pe::IAT_DELETE_FILE_A);
            }
            c.put(&[0x85,0xc0,0x0f,0x95,0xc0,0x0f,0xb6,0xc0,0xe9]);
        }
    }
    let j_done = c.bytes.len(); c.dword(0);
    let fail_pos = c.bytes.len();
    for j in fail_jumps { patch_rel32(c, j, fail_pos)?; }
    c.put(&[0x31,0xc0]);
    let done_pos = c.bytes.len();
    patch_rel32(c, j_done, done_pos)?;
    c.put(&[0x48,0x89,0xdc]);
    Ok(())
}

fn emit_exec_cmd(c:&mut Code,os:TargetOs)->Result<(),String> {
    // Expects rsi=cmd_ptr, rcx=cmd_len. Returns i32 exit code in eax (-1 on error).
    // Frame layout (1024 bytes):
    //   [rsp+0x00..0x50) Win64 shadow + stack args
    //   [rsp+0x80..0x280) 512-byte NUL-terminated command string
    //   [rsp+0x280..0x300) Win64 STARTUPINFOA (104 bytes)
    //   [rsp+0x300..0x320) Win64 PROCESS_INFORMATION (24 bytes)
    //   [rsp+0x320] exit code / wait status
    //   [rsp+0x330..0x350) Linux argv[4]
    c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec,0x00,0x04,0x00,0x00]);
    let mut fail_jumps = Vec::new();
    // Copy cmd into [rsp+0x80]
    c.put(&[0x48,0x81,0xf9,0xff,0x01,0x00,0x00,0x0f,0x83]);
    fail_jumps.push(c.bytes.len()); c.dword(0);
    c.put(&[0x48,0x8d,0xbc,0x24,0x80,0x00,0x00,0x00,0xfc,0xf3,0xa4,0xc6,0x07,0x00]);
    let j_done;
    match os {
        TargetOs::Linux => {
            // fork() -> SYS_fork = 57
            c.put(&[0xb8,57,0,0,0,0x0f,0x05]);
            c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0); // js fail
            c.put(&[0x0f,0x85]); let j_parent = c.bytes.len(); c.dword(0); // jnz parent
            // Child: execve("/bin/sh", ["/bin/sh", "-c", cmd, NULL], NULL)
            let sh_data = b"/bin/sh\0-c\0";
            c.put(&[0x48,0x8d,0x3d,5,0,0,0,0xe9]);
            c.dword(sh_data.len() as i32);
            c.put(sh_data);
            c.put(&[0x4c,0x8d,0x47,0x08]); // lea r8, [rdi+8] ("-c")
            c.put(&[0x4c,0x8d,0x8c,0x24,0x80,0x00,0x00,0x00]); // lea r9, [rsp+0x80]
            c.put(&[0x48,0x89,0xbc,0x24,0x30,0x03,0x00,0x00]); // [rsp+0x330] = rdi
            c.put(&[0x4c,0x89,0x84,0x24,0x38,0x03,0x00,0x00]); // [rsp+0x338] = r8
            c.put(&[0x4c,0x89,0x8c,0x24,0x40,0x03,0x00,0x00]); // [rsp+0x340] = r9
            c.put(&[0x48,0xc7,0x84,0x24,0x48,0x03,0x00,0x00,0,0,0,0]); // [rsp+0x348] = NULL
            c.put(&[0x48,0x8d,0xb4,0x24,0x30,0x03,0x00,0x00,0x31,0xd2,0xb8,59,0,0,0,0x0f,0x05]); // execve
            c.put(&[0xbf,127,0,0,0,0xb8,60,0,0,0,0x0f,0x05]); // _exit(127)
            // Parent: wait4(pid, &[rsp+0x320], 0, NULL)
            let parent_pos = c.bytes.len();
            patch_rel32(c, j_parent, parent_pos)?;
            c.put(&[0x48,0x89,0xc7,0x48,0x8d,0xb4,0x24,0x20,0x03,0x00,0x00,0x31,0xd2,0x45,0x31,0xd2,0xb8,61,0,0,0,0x0f,0x05]);
            c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
            c.put(&[0x8b,0x84,0x24,0x20,0x03,0x00,0x00,0xc1,0xe8,0x08,0x25,0xff,0x00,0x00,0x00,0xe9]);
            j_done = c.bytes.len(); c.dword(0);
        }
        TargetOs::Windows | TargetOs::WindowsObj => {
            // Zero [rsp+0x280..0x320) (20 qwords), set STARTUPINFOA.cb = 104
            c.put(&[0x48,0x8d,0xbc,0x24,0x80,0x02,0x00,0x00,0x31,0xc0,0xb9,0x14,0x00,0x00,0x00,0xfc,0xf3,0x48,0xab]);
            c.put(&[0xc7,0x84,0x24,0x80,0x02,0x00,0x00,104,0,0,0]);
            // CreateProcessA(NULL, [rsp+0x80], NULL, NULL, 0, 0, NULL, NULL, [rsp+0x280], [rsp+0x300])
            c.put(&[0x31,0xc9,0x48,0x8d,0x94,0x24,0x80,0x00,0x00,0x00,0x45,0x31,0xc0,0x45,0x31,0xc9]);
            c.put(&[0x48,0xc7,0x44,0x24,0x20,0,0,0,0,0x48,0xc7,0x44,0x24,0x28,0,0,0,0,0x48,0xc7,0x44,0x24,0x30,0,0,0,0,0x48,0xc7,0x44,0x24,0x38,0,0,0,0]);
            c.put(&[0x48,0x8d,0x84,0x24,0x80,0x02,0x00,0x00,0x48,0x89,0x44,0x24,0x40]);
            c.put(&[0x48,0x8d,0x84,0x24,0x00,0x03,0x00,0x00,0x48,0x89,0x44,0x24,0x48]);
            c.call_iat(crate::pe::IAT_CREATE_PROCESS_A);
            c.put(&[0x85,0xc0,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
            c.put(&[0x4c,0x8b,0xb4,0x24,0x00,0x03,0x00,0x00,0x4c,0x8b,0xbc,0x24,0x08,0x03,0x00,0x00]); // r14=hProc, r15=hThread
            c.put(&[0x4c,0x89,0xf1,0xba,0xff,0xff,0xff,0xff]);
            c.call_iat(crate::pe::IAT_WAIT_FOR_SINGLE_OBJECT);
            c.put(&[0x4c,0x89,0xf1,0x48,0x8d,0x94,0x24,0x20,0x03,0x00,0x00]);
            c.call_iat(crate::pe::IAT_GET_EXIT_CODE_PROCESS);
            c.put(&[0x4c,0x89,0xf9]); c.call_iat(crate::pe::IAT_CLOSE_HANDLE);
            c.put(&[0x4c,0x89,0xf1]); c.call_iat(crate::pe::IAT_CLOSE_HANDLE);
            c.put(&[0x8b,0x84,0x24,0x20,0x03,0x00,0x00,0xe9]);
            j_done = c.bytes.len(); c.dword(0);
        }
    }
    let fail_pos = c.bytes.len();
    for j in fail_jumps { patch_rel32(c, j, fail_pos)?; }
    c.put(&[0xb8,0xff,0xff,0xff,0xff]); // mov eax, -1
    let done_pos = c.bytes.len();
    patch_rel32(c, j_done, done_pos)?;
    c.put(&[0x48,0x89,0xdc]);
    Ok(())
}

fn emit_copy_cstr_at(c: &mut Code, disp32: i32, fail_jumps: &mut Vec<usize>) {
    // rsi = src ptr, rcx = len; copies into [rsp + disp32] with NUL terminator (max 511 bytes).
    c.put(&[0x48,0x81,0xf9,0xff,0x01,0x00,0x00,0x0f,0x83]); // cmp rcx, 511; jae fail
    fail_jumps.push(c.bytes.len());
    c.dword(0);
    c.put(&[0x48,0x8d,0xbc,0x24]); c.dword(disp32); // lea rdi, [rsp + disp32]
    c.put(&[0xfc,0xf3,0xa4,0xc6,0x07,0x00]); // cld; rep movsb; mov byte [rdi], 0
}

fn emit_sys_op(c: &mut Code, os: TargetOs, module: &Module, kind: u8) -> Result<(), String> {
    // Entry: r12=a, r13=b, r14=c, r15=d (all 64-bit). Returns i64 in rax.
    let ws2_base = crate::pe::BASE_IMPORT_COUNT + module.externs.len();
    let ws2_startup = ws2_base;
    let ws2_socket = ws2_base + 1;
    let ws2_setsockopt = ws2_base + 2;
    let ws2_bind = ws2_base + 3;
    let ws2_listen = ws2_base + 4;
    let ws2_accept = ws2_base + 5;
    let ws2_connect = ws2_base + 6;
    let ws2_recv = ws2_base + 7;
    let ws2_send = ws2_base + 8;
    let ws2_closesocket = ws2_base + 9;
    let ws2_sendto = ws2_base + 10;
    let ws2_recvfrom = ws2_base + 11;
    let advapi_rand = ws2_base + 12;

    match kind {
        // 1: sleep_ms(ms = r12) -> 0
        1 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x30]);
            match os {
                TargetOs::Linux => {
                    // sec = r12 / 1000, nsec = (r12 % 1000) * 1_000_000
                    c.put(&[0x4c,0x89,0xe0,0x31,0xd2,0xb9,0xe8,0x03,0x00,0x00,0x48,0xf7,0xf1]);
                    c.put(&[0x48,0x69,0xd2,0x40,0x42,0x0f,0x00]); // imul rdx, rdx, 1_000_000
                    c.put(&[0x48,0x89,0x04,0x24,0x48,0x89,0x54,0x24,0x08]);
                    c.put(&[0x48,0x89,0xe7,0x31,0xf6,0xb8,35,0,0,0,0x0f,0x05,0x31,0xc0]);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    c.put(&[0x44,0x89,0xe1]); // mov ecx, r12d
                    c.call_iat(crate::pe::IAT_SLEEP);
                    c.put(&[0x31,0xc0]);
                }
            }
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 2: fs_rmdir(path_ptr=r12, path_len=r13) -> 1 ok / 0 err
        2 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec]); c.dword(640);
            let mut fail_jumps = Vec::new();
            c.put(&[0x4c,0x89,0xe6,0x4c,0x89,0xe9]); // mov rsi, r12; mov rcx, r13
            emit_copy_cstr(c, &mut fail_jumps);
            match os {
                TargetOs::Linux => {
                    // unlinkat(-100, [rsp+64], AT_REMOVEDIR=0x200) -> 263
                    c.put(&[0x48,0xc7,0xc7,0x9c,0xff,0xff,0xff,0x48,0x8d,0x74,0x24,0x40,0xba,0x00,0x02,0x00,0x00,0xb8,0x07,0x01,0x00,0x00,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x94,0xc0,0x0f,0xb6,0xc0,0xe9]);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    c.put(&[0x48,0x8d,0x4c,0x24,0x40]);
                    c.call_iat(crate::pe::IAT_REMOVE_DIRECTORY_A);
                    c.put(&[0x85,0xc0,0x0f,0x95,0xc0,0x0f,0xb6,0xc0,0xe9]);
                }
            }
            let j_done = c.bytes.len(); c.dword(0);
            let fp = c.bytes.len(); for j in fail_jumps { patch_rel32(c, j, fp)?; }
            c.put(&[0x31,0xc0]);
            let dp = c.bytes.len(); patch_rel32(c, j_done, dp)?;
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 3: fs_rename(old_ptr=r12, old_len=r13, new_ptr=r14, new_len=r15) -> 1 ok / 0 err
        3 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec]); c.dword(1280);
            let mut fail_jumps = Vec::new();
            c.put(&[0x4c,0x89,0xe6,0x4c,0x89,0xe9]);
            emit_copy_cstr_at(c, 0x40, &mut fail_jumps);
            c.put(&[0x4c,0x89,0xf6,0x4c,0x89,0xf9]);
            emit_copy_cstr_at(c, 0x240, &mut fail_jumps);
            match os {
                TargetOs::Linux => {
                    // renameat(-100, [rsp+0x40], -100, [rsp+0x240]) -> SYS_renameat = 264 (0x108)
                    c.put(&[0x48,0xc7,0xc7,0x9c,0xff,0xff,0xff,0x48,0x8d,0x74,0x24,0x40,0x48,0xc7,0xc2,0x9c,0xff,0xff,0xff]);
                    c.put(&[0x4c,0x8d,0x94,0x24,0x40,0x02,0x00,0x00,0xb8,0x08,0x01,0x00,0x00,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x94,0xc0,0x0f,0xb6,0xc0,0xe9]);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    c.put(&[0x48,0x8d,0x4c,0x24,0x40,0x48,0x8d,0x94,0x24,0x40,0x02,0x00,0x00]);
                    c.call_iat(crate::pe::IAT_MOVE_FILE_A);
                    c.put(&[0x85,0xc0,0x0f,0x95,0xc0,0x0f,0xb6,0xc0,0xe9]);
                }
            }
            let j_done = c.bytes.len(); c.dword(0);
            let fp = c.bytes.len(); for j in fail_jumps { patch_rel32(c, j, fp)?; }
            c.put(&[0x31,0xc0]);
            let dp = c.bytes.len(); patch_rel32(c, j_done, dp)?;
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 4: get_cwd(buf_ptr=r12, buf_cap=r13) -> len or -1
        4 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x30]);
            let j_fail;
            match os {
                TargetOs::Linux => {
                    // getcwd(r12, r13) -> SYS_getcwd = 79 (returns length including NUL)
                    c.put(&[0x4c,0x89,0xe7,0x4c,0x89,0xee,0xb8,79,0,0,0,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x8e]); j_fail = c.bytes.len(); c.dword(0);
                    c.put(&[0x48,0xff,0xc8,0xe9]); // dec rax; jmp done
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    c.put(&[0x44,0x89,0xe9,0x4c,0x89,0xe2]); // mov ecx, r13d; mov rdx, r12
                    c.call_iat(crate::pe::IAT_GET_CURRENT_DIRECTORY_A);
                    c.put(&[0x85,0xc0,0x0f,0x84]); j_fail = c.bytes.len(); c.dword(0);
                    c.put(&[0x89,0xc0,0xe9]); // zero-extend eax to rax; jmp done
                }
            }
            let j_done = c.bytes.len(); c.dword(0);
            let fp = c.bytes.len(); patch_rel32(c, j_fail, fp)?;
            c.put(&[0x48,0xc7,0xc0,0xff,0xff,0xff,0xff]);
            let dp = c.bytes.len(); patch_rel32(c, j_done, dp)?;
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 5: exec_capture(cmd_ptr=r12, cmd_len=r13, out_ptr=r14, out_cap=r15) -> (code << 32) | len, or -1
        5 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec,0x00,0x04,0x00,0x00]); // sub rsp, 1024
            let mut fail_jumps = Vec::new();
            c.put(&[0x4c,0x89,0xe6,0x4c,0x89,0xe9]);
            emit_copy_cstr_at(c, 0x80, &mut fail_jumps);
            let j_done;
            match os {
                TargetOs::Linux => {
                    // pipe2(&[rsp+0x280], 0) -> SYS_pipe2 = 293 (0x125)
                    c.put(&[0x48,0x8d,0xbc,0x24,0x80,0x02,0x00,0x00,0x31,0xf6,0xb8,0x25,0x01,0x00,0x00,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    // fork() -> 57
                    c.put(&[0xb8,57,0,0,0,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x0f,0x85]); let j_parent = c.bytes.len(); c.dword(0);
                    // Child: close(rd); dup2(wr, 1); dup2(wr, 2); close(wr); execve("/bin/sh", ["/bin/sh", "-c", cmd, NULL], NULL)
                    c.put(&[0x8b,0xbc,0x24,0x80,0x02,0x00,0x00,0xb8,3,0,0,0,0x0f,0x05]); // close(rd)
                    c.put(&[0x8b,0xbc,0x24,0x84,0x02,0x00,0x00,0xbe,1,0,0,0,0xb8,33,0,0,0,0x0f,0x05]); // dup2(wr, 1)
                    c.put(&[0x8b,0xbc,0x24,0x84,0x02,0x00,0x00,0xbe,2,0,0,0,0xb8,33,0,0,0,0x0f,0x05]); // dup2(wr, 2)
                    c.put(&[0x8b,0xbc,0x24,0x84,0x02,0x00,0x00,0xb8,3,0,0,0,0x0f,0x05]); // close(wr)
                    let sh_data = b"/bin/sh\0-c\0";
                    c.put(&[0x48,0x8d,0x3d,5,0,0,0,0xe9]); c.dword(sh_data.len() as i32); c.put(sh_data);
                    c.put(&[0x4c,0x8d,0x47,0x08,0x4c,0x8d,0x8c,0x24,0x80,0x00,0x00,0x00]);
                    c.put(&[0x48,0x89,0xbc,0x24,0x30,0x03,0x00,0x00,0x4c,0x89,0x84,0x24,0x38,0x03,0x00,0x00,0x4c,0x89,0x8c,0x24,0x40,0x03,0x00,0x00,0x48,0xc7,0x84,0x24,0x48,0x03,0x00,0x00,0,0,0,0]);
                    c.put(&[0x48,0x8d,0xb4,0x24,0x30,0x03,0x00,0x00,0x31,0xd2,0xb8,59,0,0,0,0x0f,0x05]);
                    c.put(&[0xbf,127,0,0,0,0xb8,60,0,0,0,0x0f,0x05]);
                    // Parent
                    let ppos = c.bytes.len(); patch_rel32(c, j_parent, ppos)?;
                    c.put(&[0x48,0x89,0x84,0x24,0x00,0x03,0x00,0x00]); // [rsp+0x300] = pid
                    c.put(&[0x8b,0xbc,0x24,0x84,0x02,0x00,0x00,0xb8,3,0,0,0,0x0f,0x05]); // close(wr)
                    c.put(&[0x45,0x31,0xe4]); // r12 = total_read = 0
                    let rloop = c.bytes.len();
                    c.put(&[0x4d,0x39,0xfc,0x0f,0x83]); let j_full = c.bytes.len(); c.dword(0); // cmp r12, r15; jae rdone
                    c.put(&[0x8b,0xbc,0x24,0x80,0x02,0x00,0x00]); // mov edi, [rsp+0x280] (rd)
                    c.put(&[0x4b,0x8d,0x34,0x26]); // lea rsi, [r14 + r12]
                    c.put(&[0x4c,0x89,0xfa,0x4c,0x29,0xe2]); // mov rdx, r15; sub rdx, r12
                    c.put(&[0x31,0xc0,0x0f,0x05]); // SYS_read = 0
                    c.put(&[0x48,0x85,0xc0,0x0f,0x8e]); let j_eof = c.bytes.len(); c.dword(0);
                    c.put(&[0x49,0x01,0xc4,0xe9]); let j_back = c.bytes.len(); c.dword(0);
                    patch_rel32(c, j_back, rloop)?;
                    let rdone = c.bytes.len();
                    patch_rel32(c, j_full, rdone)?; patch_rel32(c, j_eof, rdone)?;
                    c.put(&[0x8b,0xbc,0x24,0x80,0x02,0x00,0x00,0xb8,3,0,0,0,0x0f,0x05]); // close(rd)
                    c.put(&[0x48,0x8b,0xbc,0x24,0x00,0x03,0x00,0x00,0x48,0x8d,0xb4,0x24,0x20,0x03,0x00,0x00,0x31,0xd2,0x45,0x31,0xd2,0xb8,61,0,0,0,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    // rax = ((wexitstatus << 32) | (r12 & 0xffffffff))
                    c.put(&[0x8b,0x84,0x24,0x20,0x03,0x00,0x00,0xc1,0xe8,0x08,0x25,0xff,0x00,0x00,0x00,0x48,0xc1,0xe0,0x20,0x4c,0x09,0xe0,0xe9]);
                    j_done = c.bytes.len(); c.dword(0);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    // SECURITY_ATTRIBUTES at [rsp+0x338]: nLength=24, lpSec=0, bInheritHandle=1
                    c.put(&[0xc7,0x84,0x24,0x38,0x03,0x00,0x00,24,0,0,0,0x48,0xc7,0x84,0x24,0x40,0x03,0x00,0x00,0,0,0,0,0xc7,0x84,0x24,0x48,0x03,0x00,0x00,1,0,0,0]);
                    // CreatePipe(&[rsp+0x328], &[rsp+0x330], &[rsp+0x338], 0)
                    c.put(&[0x48,0x8d,0x8c,0x24,0x28,0x03,0x00,0x00,0x48,0x8d,0x94,0x24,0x30,0x03,0x00,0x00,0x4c,0x8d,0x84,0x24,0x38,0x03,0x00,0x00,0x45,0x31,0xc9]);
                    c.call_iat(crate::pe::IAT_CREATE_PIPE);
                    c.put(&[0x85,0xc0,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    // SetHandleInformation([rsp+0x328], 1, 0)
                    c.put(&[0x48,0x8b,0x8c,0x24,0x28,0x03,0x00,0x00,0xba,1,0,0,0,0x45,0x31,0xc0]);
                    c.call_iat(crate::pe::IAT_SET_HANDLE_INFORMATION);
                    // Zero STARTUPINFOA+PROCESS_INFORMATION at [rsp+0x280..0x320)
                    c.put(&[0x48,0x8d,0xbc,0x24,0x80,0x02,0x00,0x00,0x31,0xc0,0xb9,0x14,0x00,0x00,0x00,0xfc,0xf3,0x48,0xab]);
                    c.put(&[0xc7,0x84,0x24,0x80,0x02,0x00,0x00,104,0,0,0]); // cb = 104
                    c.put(&[0xc7,0x84,0x24,0xbc,0x02,0x00,0x00,0x00,0x01,0x00,0x00]); // dwFlags = STARTF_USESTDHANDLES (0x100)
                    c.put(&[0x48,0x8b,0x84,0x24,0x30,0x03,0x00,0x00,0x48,0x89,0x84,0x24,0xd8,0x02,0x00,0x00,0x48,0x89,0x84,0x24,0xe0,0x02,0x00,0x00]); // hStdOutput & hStdError = hWrite
                    // CreateProcessA(NULL, [rsp+0x80], NULL, NULL, 1, 0, NULL, NULL, [rsp+0x280], [rsp+0x300])
                    c.put(&[0x31,0xc9,0x48,0x8d,0x94,0x24,0x80,0x00,0x00,0x00,0x45,0x31,0xc0,0x45,0x31,0xc9]);
                    c.put(&[0x48,0xc7,0x44,0x24,0x20,1,0,0,0,0x48,0xc7,0x44,0x24,0x28,0,0,0,0,0x48,0xc7,0x44,0x24,0x30,0,0,0,0,0x48,0xc7,0x44,0x24,0x38,0,0,0,0]);
                    c.put(&[0x48,0x8d,0x84,0x24,0x80,0x02,0x00,0x00,0x48,0x89,0x44,0x24,0x40]);
                    c.put(&[0x48,0x8d,0x84,0x24,0x00,0x03,0x00,0x00,0x48,0x89,0x44,0x24,0x48]);
                    c.call_iat(crate::pe::IAT_CREATE_PROCESS_A);
                    c.put(&[0x85,0xc0,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    // Close parent's hWrite so ReadFile terminates with EOF
                    c.put(&[0x48,0x8b,0x8c,0x24,0x30,0x03,0x00,0x00]);
                    c.call_iat(crate::pe::IAT_CLOSE_HANDLE);
                    // Read loop: r12 = total_read = 0
                    c.put(&[0x45,0x31,0xe4]);
                    let rloop = c.bytes.len();
                    c.put(&[0x4d,0x39,0xfc,0x0f,0x83]); let j_full = c.bytes.len(); c.dword(0);
                    c.put(&[0x48,0x8b,0x8c,0x24,0x28,0x03,0x00,0x00]); // rcx = hRead
                    c.put(&[0x4b,0x8d,0x14,0x26]); // rdx = r14 + r12
                    c.put(&[0x4d,0x89,0xf8,0x4d,0x29,0xe0]); // r8 = r15 - r12
                    c.put(&[0x4c,0x8d,0x8c,0x24,0x60,0x03,0x00,0x00]); // r9 = &[rsp+0x360]
                    c.put(&[0x48,0xc7,0x44,0x24,0x20,0,0,0,0]);
                    c.call_iat(crate::pe::IAT_READ_FILE);
                    c.put(&[0x85,0xc0,0x0f,0x84]); let j_err = c.bytes.len(); c.dword(0);
                    c.put(&[0x8b,0x84,0x24,0x60,0x03,0x00,0x00,0x85,0xc0,0x0f,0x84]); let j_eof = c.bytes.len(); c.dword(0);
                    c.put(&[0x49,0x01,0xc4,0xe9]); let j_back = c.bytes.len(); c.dword(0);
                    patch_rel32(c, j_back, rloop)?;
                    let rdone = c.bytes.len();
                    patch_rel32(c, j_full, rdone)?; patch_rel32(c, j_err, rdone)?; patch_rel32(c, j_eof, rdone)?;
                    c.put(&[0x48,0x8b,0x8c,0x24,0x28,0x03,0x00,0x00]); c.call_iat(crate::pe::IAT_CLOSE_HANDLE);
                    c.put(&[0x48,0x8b,0x8c,0x24,0x00,0x03,0x00,0x00,0xba,0xff,0xff,0xff,0xff]); c.call_iat(crate::pe::IAT_WAIT_FOR_SINGLE_OBJECT);
                    c.put(&[0x48,0x8b,0x8c,0x24,0x00,0x03,0x00,0x00,0x48,0x8d,0x94,0x24,0x20,0x03,0x00,0x00]); c.call_iat(crate::pe::IAT_GET_EXIT_CODE_PROCESS);
                    c.put(&[0x48,0x8b,0x8c,0x24,0x08,0x03,0x00,0x00]); c.call_iat(crate::pe::IAT_CLOSE_HANDLE);
                    c.put(&[0x48,0x8b,0x8c,0x24,0x00,0x03,0x00,0x00]); c.call_iat(crate::pe::IAT_CLOSE_HANDLE);
                    c.put(&[0x8b,0x84,0x24,0x20,0x03,0x00,0x00,0x48,0xc1,0xe0,0x20,0x4c,0x09,0xe0,0xe9]);
                    j_done = c.bytes.len(); c.dword(0);
                }
            }
            let fp = c.bytes.len(); for j in fail_jumps { patch_rel32(c, j, fp)?; }
            c.put(&[0x48,0xc7,0xc0,0xff,0xff,0xff,0xff]);
            let dp = c.bytes.len(); patch_rel32(c, j_done, dp)?;
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 6: fs_append(path_ptr=r12, path_len=r13, data_ptr=r14, data_len=r15) -> 1 ok / 0 err
        6 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec]); c.dword(640);
            let mut fail_jumps = Vec::new();
            c.put(&[0x4c,0x89,0xe6,0x4c,0x89,0xe9]);
            emit_copy_cstr(c, &mut fail_jumps);
            let mut done_jumps = Vec::new();
            match os {
                TargetOs::Linux => {
                    // openat(-100, [rsp+64], O_WRONLY|O_CREAT|O_APPEND=0x441, 0o644=0x1a4)
                    c.put(&[0x48,0xc7,0xc7,0x9c,0xff,0xff,0xff,0x48,0x8d,0x74,0x24,0x40,0xba,0x41,0x04,0x00,0x00,0x41,0xba,0xa4,0x01,0x00,0x00,0xb8,0x01,0x01,0x00,0x00,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x49,0x89,0xc4]); // r12 = fd
                    let loop_top = c.bytes.len();
                    c.put(&[0x4d,0x85,0xff,0x0f,0x84]); let j_ok = c.bytes.len(); c.dword(0);
                    c.put(&[0x4c,0x89,0xe7,0x4c,0x89,0xf6,0x4c,0x89,0xfa,0xb8,1,0,0,0,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x8e]); let j_err = c.bytes.len(); c.dword(0);
                    c.put(&[0x49,0x01,0xc6,0x49,0x29,0xc7,0xe9]); let j_back = c.bytes.len(); c.dword(0);
                    patch_rel32(c, j_back, loop_top)?;
                    let ok_pos = c.bytes.len(); patch_rel32(c, j_ok, ok_pos)?;
                    c.put(&[0x41,0xbd,1,0,0,0,0xe9]); let j_close = c.bytes.len(); c.dword(0);
                    let err_pos = c.bytes.len(); patch_rel32(c, j_err, err_pos)?;
                    c.put(&[0x45,0x31,0xed]);
                    let close_pos = c.bytes.len(); patch_rel32(c, j_close, close_pos)?;
                    c.put(&[0x4c,0x89,0xe7,0xb8,3,0,0,0,0x0f,0x05,0x4c,0x89,0xe8,0xe9]);
                    done_jumps.push(c.bytes.len()); c.dword(0);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    // CreateFileA([rsp+64], FILE_APPEND_DATA=4, FILE_SHARE_READ=1, NULL, OPEN_ALWAYS=4, 0x80, NULL)
                    c.put(&[0x48,0x8d,0x4c,0x24,0x40,0xba,4,0,0,0,0x41,0xb8,1,0,0,0,0x45,0x31,0xc9]);
                    c.put(&[0x48,0xc7,0x44,0x24,0x20,4,0,0,0,0x48,0xc7,0x44,0x24,0x28,0x80,0,0,0,0x48,0xc7,0x44,0x24,0x30,0,0,0,0]);
                    c.call_iat(crate::pe::IAT_CREATE_FILE_A);
                    c.put(&[0x48,0x83,0xf8,0xff,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x49,0x89,0xc4]); // r12 = hFile
                    c.put(&[0x4c,0x89,0xe1,0x4c,0x89,0xf2,0x45,0x89,0xf8,0x4c,0x8d,0x4c,0x24,0x38,0x48,0xc7,0x44,0x24,0x20,0,0,0,0]);
                    c.call_iat(crate::pe::IAT_WRITE_FILE);
                    c.put(&[0x85,0xc0,0x41,0x0f,0x95,0xc5,0x45,0x0f,0xb6,0xed]); // r13 = (eax != 0)
                    c.put(&[0x4c,0x89,0xe1]);
                    c.call_iat(crate::pe::IAT_CLOSE_HANDLE);
                    c.put(&[0x4c,0x89,0xe8,0xe9]); done_jumps.push(c.bytes.len()); c.dword(0);
                }
            }
            let fp = c.bytes.len(); for j in fail_jumps { patch_rel32(c, j, fp)?; }
            c.put(&[0x31,0xc0]);
            let dp = c.bytes.len(); for j in done_jumps { patch_rel32(c, j, dp)?; }
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 7: fs_stat_mode(path_ptr=r12, path_len=r13) -> 1=file, 2=dir, 0=missing
        7 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec]); c.dword(800);
            let mut fail_jumps = Vec::new();
            c.put(&[0x4c,0x89,0xe6,0x4c,0x89,0xe9]);
            emit_copy_cstr(c, &mut fail_jumps);
            let mut done_jumps = Vec::new();
            match os {
                TargetOs::Linux => {
                    // newfstatat(-100, [rsp+64], &[rsp+0x280], 0) -> SYS_newfstatat = 262 (0x106)
                    c.put(&[0x48,0xc7,0xc7,0x9c,0xff,0xff,0xff,0x48,0x8d,0x74,0x24,0x40,0x48,0x8d,0x94,0x24,0x80,0x02,0x00,0x00,0x45,0x31,0xd2,0xb8,0x06,0x01,0x00,0x00,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    // st_mode at [rsp+0x298] (0x280 + 24)
                    c.put(&[0x8b,0x84,0x24,0x98,0x02,0x00,0x00,0x25,0x00,0xf0,0x00,0x00]);
                    c.put(&[0x3d,0x00,0x80,0x00,0x00,0x75,0x0a,0xb8,1,0,0,0,0xe9]); done_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x3d,0x00,0x40,0x00,0x00,0x75,0x0a,0xb8,2,0,0,0,0xe9]); done_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x31,0xc0,0xe9]); done_jumps.push(c.bytes.len()); c.dword(0);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    c.put(&[0x48,0x8d,0x4c,0x24,0x40]);
                    c.call_iat(crate::pe::IAT_GET_FILE_ATTRIBUTES_A);
                    c.put(&[0x83,0xf8,0xff,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0xa9,0x10,0x00,0x00,0x00,0x74,0x0a,0xb8,2,0,0,0,0xe9]); done_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0xb8,1,0,0,0,0xe9]); done_jumps.push(c.bytes.len()); c.dword(0);
                }
            }
            let fp = c.bytes.len(); for j in fail_jumps { patch_rel32(c, j, fp)?; }
            c.put(&[0x31,0xc0]);
            let dp = c.bytes.len(); for j in done_jumps { patch_rel32(c, j, dp)?; }
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 8: fs_file_size(path_ptr=r12, path_len=r13) -> i64 size or -1
        8 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec]); c.dword(800);
            let mut fail_jumps = Vec::new();
            c.put(&[0x4c,0x89,0xe6,0x4c,0x89,0xe9]);
            emit_copy_cstr(c, &mut fail_jumps);
            let j_done;
            match os {
                TargetOs::Linux => {
                    c.put(&[0x48,0xc7,0xc7,0x9c,0xff,0xff,0xff,0x48,0x8d,0x74,0x24,0x40,0x48,0x8d,0x94,0x24,0x80,0x02,0x00,0x00,0x45,0x31,0xd2,0xb8,0x06,0x01,0x00,0x00,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    // st_size at [rsp+0x2b0] (0x280 + 48)
                    c.put(&[0x48,0x8b,0x84,0x24,0xb0,0x02,0x00,0x00,0xe9]);
                    j_done = c.bytes.len(); c.dword(0);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    c.put(&[0x48,0x8d,0x4c,0x24,0x40,0xba,0,0,0,0x80,0x41,0xb8,3,0,0,0,0x45,0x31,0xc9]);
                    c.put(&[0x48,0xc7,0x44,0x24,0x20,3,0,0,0,0x48,0xc7,0x44,0x24,0x28,0x80,0,0,0,0x48,0xc7,0x44,0x24,0x30,0,0,0,0]);
                    c.call_iat(crate::pe::IAT_CREATE_FILE_A);
                    c.put(&[0x48,0x83,0xf8,0xff,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x49,0x89,0xc6]); // r14 = hFile
                    c.put(&[0x4c,0x89,0xf1,0x48,0x8d,0x54,0x24,0x38]);
                    c.call_iat(crate::pe::IAT_GET_FILE_SIZE_EX);
                    c.put(&[0x41,0x89,0xc7]); // r15d = ok
                    c.put(&[0x4c,0x89,0xf1]);
                    c.call_iat(crate::pe::IAT_CLOSE_HANDLE);
                    c.put(&[0x45,0x85,0xff,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x48,0x8b,0x44,0x24,0x38,0xe9]);
                    j_done = c.bytes.len(); c.dword(0);
                }
            }
            let fp = c.bytes.len(); for j in fail_jumps { patch_rel32(c, j, fp)?; }
            c.put(&[0x48,0xc7,0xc0,0xff,0xff,0xff,0xff]);
            let dp = c.bytes.len(); patch_rel32(c, j_done, dp)?;
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 10: tcp_listen(port=r12) -> fd/SOCKET or -1 (binds 127.0.0.1:port)
        10 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec,0x40,0x02,0x00,0x00]); // 576 bytes
            let mut fail_jumps = Vec::new();
            // Build sockaddr_in at [rsp+0x30]: family=2, port_be, addr=127.0.0.1 (0x0100007f), zero[8]
            c.put(&[0x66,0xc7,0x44,0x24,0x30,0x02,0x00]); // sin_family = 2
            c.put(&[0x44,0x89,0xe0,0x66,0xc1,0xc0,0x08,0x66,0x89,0x44,0x24,0x32]); // rol ax, 8; sin_port
            c.put(&[0xc7,0x44,0x24,0x34,0x7f,0x00,0x00,0x01]); // 127.0.0.1
            c.put(&[0x48,0xc7,0x44,0x24,0x38,0,0,0,0]); // sin_zero
            c.put(&[0xc7,0x44,0x24,0x44,1,0,0,0]); // int one = 1 at [rsp+0x44]
            let j_done;
            match os {
                TargetOs::Linux => {
                    c.put(&[0xbf,2,0,0,0,0xbe,1,0,0,0,0x31,0xd2,0xb8,41,0,0,0,0x0f,0x05]); // socket(2,1,0)
                    c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x49,0x89,0xc5]); // r13 = fd
                    // setsockopt(fd, SOL_SOCKET=1, SO_REUSEADDR=2, &[rsp+0x44], 4) -> 54
                    c.put(&[0x4c,0x89,0xef,0xbe,1,0,0,0,0xba,2,0,0,0,0x4c,0x8d,0x54,0x24,0x44,0x41,0xb8,4,0,0,0,0xb8,54,0,0,0,0x0f,0x05]);
                    // bind(fd, &[rsp+0x30], 16) -> 49
                    c.put(&[0x4c,0x89,0xef,0x48,0x8d,0x74,0x24,0x30,0xba,16,0,0,0,0xb8,49,0,0,0,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    // listen(fd, 16) -> 50
                    c.put(&[0x4c,0x89,0xef,0xbe,16,0,0,0,0xb8,50,0,0,0,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x4c,0x89,0xe8,0xe9]); j_done = c.bytes.len(); c.dword(0);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    // WSAStartup(0x0202, &[rsp+0x60])
                    c.put(&[0xb9,0x02,0x02,0x00,0x00,0x48,0x8d,0x54,0x24,0x60]);
                    c.call_iat(ws2_startup);
                    // socket(AF_INET=2, SOCK_STREAM=1, IPPROTO_TCP=6)
                    c.put(&[0xb9,2,0,0,0,0xba,1,0,0,0,0x41,0xb8,6,0,0,0]);
                    c.call_iat(ws2_socket);
                    c.put(&[0x48,0x83,0xf8,0xff,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x49,0x89,0xc5]); // r13 = SOCKET
                    // setsockopt(s, SOL_SOCKET=0xffff, SO_REUSEADDR=4, &[rsp+0x44], 4)
                    c.put(&[0x4c,0x89,0xe9,0xba,0xff,0xff,0x00,0x00,0x41,0xb8,4,0,0,0,0x4c,0x8d,0x4c,0x24,0x44,0x48,0xc7,0x44,0x24,0x20,4,0,0,0]);
                    c.call_iat(ws2_setsockopt);
                    // bind(s, &[rsp+0x30], 16)
                    c.put(&[0x4c,0x89,0xe9,0x48,0x8d,0x54,0x24,0x30,0x41,0xb8,16,0,0,0]);
                    c.call_iat(ws2_bind);
                    c.put(&[0x85,0xc0,0x0f,0x85]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    // listen(s, 16)
                    c.put(&[0x4c,0x89,0xe9,0xba,16,0,0,0]);
                    c.call_iat(ws2_listen);
                    c.put(&[0x85,0xc0,0x0f,0x85]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x4c,0x89,0xe8,0xe9]); j_done = c.bytes.len(); c.dword(0);
                }
            }
            let fp = c.bytes.len(); for j in fail_jumps { patch_rel32(c, j, fp)?; }
            c.put(&[0x48,0xc7,0xc0,0xff,0xff,0xff,0xff]);
            let dp = c.bytes.len(); patch_rel32(c, j_done, dp)?;
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 11: tcp_accept(fd=r12) -> client_fd or -1
        11 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x30]);
            match os {
                TargetOs::Linux => {
                    c.put(&[0x4c,0x89,0xe7,0x31,0xf6,0x31,0xd2,0xb8,43,0,0,0,0x0f,0x05]);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    c.put(&[0x4c,0x89,0xe1,0x31,0xd2,0x45,0x31,0xc0]);
                    c.call_iat(ws2_accept);
                }
            }
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 12: tcp_connect(ip_host_u32=r12, port=r13) -> fd or -1
        12 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec,0x40,0x02,0x00,0x00]);
            let mut fail_jumps = Vec::new();
            c.put(&[0x66,0xc7,0x44,0x24,0x30,0x02,0x00]); // family = 2
            c.put(&[0x44,0x89,0xe8,0x66,0xc1,0xc0,0x08,0x66,0x89,0x44,0x24,0x32]); // port_be
            c.put(&[0x44,0x89,0xe0,0x0f,0xc8,0x89,0x44,0x24,0x34]); // bswap eax; sin_addr
            c.put(&[0x48,0xc7,0x44,0x24,0x38,0,0,0,0]);
            let j_done;
            match os {
                TargetOs::Linux => {
                    c.put(&[0xbf,2,0,0,0,0xbe,1,0,0,0,0x31,0xd2,0xb8,41,0,0,0,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x49,0x89,0xc6]); // r14 = fd
                    c.put(&[0x4c,0x89,0xf7,0x48,0x8d,0x74,0x24,0x30,0xba,16,0,0,0,0xb8,42,0,0,0,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x4c,0x89,0xf0,0xe9]); j_done = c.bytes.len(); c.dword(0);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    c.put(&[0xb9,0x02,0x02,0x00,0x00,0x48,0x8d,0x54,0x24,0x60]);
                    c.call_iat(ws2_startup);
                    c.put(&[0xb9,2,0,0,0,0xba,1,0,0,0,0x41,0xb8,6,0,0,0]);
                    c.call_iat(ws2_socket);
                    c.put(&[0x48,0x83,0xf8,0xff,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x49,0x89,0xc6]); // r14 = s
                    c.put(&[0x4c,0x89,0xf1,0x48,0x8d,0x54,0x24,0x30,0x41,0xb8,16,0,0,0]);
                    c.call_iat(ws2_connect);
                    c.put(&[0x85,0xc0,0x0f,0x85]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x4c,0x89,0xf0,0xe9]); j_done = c.bytes.len(); c.dword(0);
                }
            }
            let fp = c.bytes.len(); for j in fail_jumps { patch_rel32(c, j, fp)?; }
            c.put(&[0x48,0xc7,0xc0,0xff,0xff,0xff,0xff]);
            let dp = c.bytes.len(); patch_rel32(c, j_done, dp)?;
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 13: tcp_read(fd=r12, buf=r13, cap=r14) -> bytes read
        13 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x30]);
            match os {
                TargetOs::Linux => {
                    c.put(&[0x4c,0x89,0xe7,0x4c,0x89,0xee,0x4c,0x89,0xf2,0x31,0xc0,0x0f,0x05]);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    c.put(&[0x4c,0x89,0xe1,0x4c,0x89,0xea,0x45,0x89,0xf0,0x45,0x31,0xc9]);
                    c.call_iat(ws2_recv);
                    c.put(&[0x48,0x63,0xc0]); // movsxd rax, eax
                }
            }
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 14: tcp_write(fd=r12, buf=r13, len=r14) -> bytes written
        14 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x30]);
            match os {
                TargetOs::Linux => {
                    c.put(&[0x4c,0x89,0xe7,0x4c,0x89,0xee,0x4c,0x89,0xf2,0xb8,1,0,0,0,0x0f,0x05]);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    c.put(&[0x4c,0x89,0xe1,0x4c,0x89,0xea,0x45,0x89,0xf0,0x45,0x31,0xc9]);
                    c.call_iat(ws2_send);
                    c.put(&[0x48,0x63,0xc0]);
                }
            }
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 15: tcp_close(fd=r12) -> 0
        15 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x30]);
            match os {
                TargetOs::Linux => {
                    c.put(&[0x4c,0x89,0xe7,0xb8,3,0,0,0,0x0f,0x05,0x31,0xc0]);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    c.put(&[0x4c,0x89,0xe1]);
                    c.call_iat(ws2_closesocket);
                    c.put(&[0x31,0xc0]);
                }
            }
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 16: udp_bind(port=r12) -> fd/SOCKET or -1 (binds 127.0.0.1:port)
        16 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x81,0xec,0x40,0x02,0x00,0x00]);
            let mut fail_jumps = Vec::new();
            c.put(&[0x66,0xc7,0x44,0x24,0x30,0x02,0x00]);
            c.put(&[0x44,0x89,0xe0,0x66,0xc1,0xc0,0x08,0x66,0x89,0x44,0x24,0x32]);
            c.put(&[0xc7,0x44,0x24,0x34,0x7f,0x00,0x00,0x01]);
            c.put(&[0x48,0xc7,0x44,0x24,0x38,0,0,0,0]);
            c.put(&[0xc7,0x44,0x24,0x44,1,0,0,0]);
            let j_done;
            match os {
                TargetOs::Linux => {
                    c.put(&[0xbf,2,0,0,0,0xbe,2,0,0,0,0x31,0xd2,0xb8,41,0,0,0,0x0f,0x05]); // socket(AF_INET, SOCK_DGRAM, 0)
                    c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x49,0x89,0xc5]); // r13 = fd
                    c.put(&[0x4c,0x89,0xef,0xbe,1,0,0,0,0xba,2,0,0,0,0x4c,0x8d,0x54,0x24,0x44,0x41,0xb8,4,0,0,0,0xb8,54,0,0,0,0x0f,0x05]);
                    c.put(&[0x4c,0x89,0xef,0x48,0x8d,0x74,0x24,0x30,0xba,16,0,0,0,0xb8,49,0,0,0,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x88]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x4c,0x89,0xe8,0xe9]); j_done = c.bytes.len(); c.dword(0);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    c.put(&[0xb9,0x02,0x02,0x00,0x00,0x48,0x8d,0x54,0x24,0x60]);
                    c.call_iat(ws2_startup);
                    c.put(&[0xb9,2,0,0,0,0xba,2,0,0,0,0x41,0xb8,17,0,0,0]); // socket(2, SOCK_DGRAM=2, IPPROTO_UDP=17)
                    c.call_iat(ws2_socket);
                    c.put(&[0x48,0x83,0xf8,0xff,0x0f,0x84]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x49,0x89,0xc5]); // r13 = SOCKET
                    c.put(&[0x4c,0x89,0xe9,0xba,0xff,0xff,0x00,0x00,0x41,0xb8,4,0,0,0,0x4c,0x8d,0x4c,0x24,0x44,0x48,0xc7,0x44,0x24,0x20,4,0,0,0]);
                    c.call_iat(ws2_setsockopt);
                    c.put(&[0x4c,0x89,0xe9,0x48,0x8d,0x54,0x24,0x30,0x41,0xb8,16,0,0,0]);
                    c.call_iat(ws2_bind);
                    c.put(&[0x85,0xc0,0x0f,0x85]); fail_jumps.push(c.bytes.len()); c.dword(0);
                    c.put(&[0x4c,0x89,0xe8,0xe9]); j_done = c.bytes.len(); c.dword(0);
                }
            }
            let fp = c.bytes.len(); for j in fail_jumps { patch_rel32(c, j, fp)?; }
            c.put(&[0x48,0xc7,0xc0,0xff,0xff,0xff,0xff]);
            let dp = c.bytes.len(); patch_rel32(c, j_done, dp)?;
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 17: udp_send_local(fd=r12, port=r13, buf=r14, len=r15) -> bytes or -1
        17 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x60]);
            c.put(&[0x66,0xc7,0x44,0x24,0x38,0x02,0x00]); // family=2 at [rsp+0x38]
            c.put(&[0x44,0x89,0xe8,0x66,0xc1,0xc0,0x08,0x66,0x89,0x44,0x24,0x3a]); // port_be
            c.put(&[0xc7,0x44,0x24,0x3c,0x7f,0x00,0x00,0x01]); // 127.0.0.1
            c.put(&[0x48,0xc7,0x44,0x24,0x40,0,0,0,0]);
            match os {
                TargetOs::Linux => {
                    // sendto(rdi=r12, rsi=r14, rdx=r15, r10=0, r8=&[rsp+0x38], r9=16) -> 44
                    c.put(&[0x4c,0x89,0xe7,0x4c,0x89,0xf6,0x4c,0x89,0xfa,0x45,0x31,0xd2,0x4c,0x8d,0x44,0x24,0x38,0x41,0xb9,16,0,0,0,0xb8,44,0,0,0,0x0f,0x05]);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    // sendto(rcx=r12, rdx=r14, r8d=r15d, r9d=0, [rsp+0x20]=&[rsp+0x38], [rsp+0x28]=16)
                    c.put(&[0x4c,0x89,0xe1,0x4c,0x89,0xf2,0x45,0x89,0xf8,0x45,0x31,0xc9]);
                    c.put(&[0x48,0x8d,0x44,0x24,0x38,0x48,0x89,0x44,0x24,0x20,0x48,0xc7,0x44,0x24,0x28,16,0,0,0]);
                    c.call_iat(ws2_sendto);
                    c.put(&[0x48,0x63,0xc0]);
                }
            }
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 18: udp_recv(fd=r12, buf=r13, cap=r14) -> bytes or -1
        18 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x40]);
            match os {
                TargetOs::Linux => {
                    // recvfrom(rdi=r12, rsi=r13, rdx=r14, r10=0, r8=0, r9=0) -> 45
                    c.put(&[0x4c,0x89,0xe7,0x4c,0x89,0xee,0x4c,0x89,0xf2,0x45,0x31,0xd2,0x45,0x31,0xc0,0x45,0x31,0xc9,0xb8,45,0,0,0,0x0f,0x05]);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    // recvfrom(rcx=r12, rdx=r13, r8d=r14d, r9d=0, [rsp+0x20]=0, [rsp+0x28]=0)
                    c.put(&[0x4c,0x89,0xe1,0x4c,0x89,0xea,0x45,0x89,0xf0,0x45,0x31,0xc9,0x48,0xc7,0x44,0x24,0x20,0,0,0,0,0x48,0xc7,0x44,0x24,0x28,0,0,0,0]);
                    c.call_iat(ws2_recvfrom);
                    c.put(&[0x48,0x63,0xc0]);
                }
            }
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 20: atomic_load(ptr=r12) -> i64
        20 => {
            c.put(&[0x49,0x8b,0x04,0x24,0x0f,0xae,0xe8]); // mov rax, [r12]; lfence
            Ok(())
        }
        // 21: atomic_store(ptr=r12, val=r13) -> 0
        21 => {
            c.put(&[0x4c,0x89,0xe8,0x49,0x87,0x04,0x24,0x31,0xc0]); // mov rax, r13; xchg [r12], rax; xor eax, eax
            Ok(())
        }
        // 22: atomic_fetch_add(ptr=r12, delta=r13) -> old i64
        22 => {
            c.put(&[0x4c,0x89,0xe8,0xf0,0x49,0x0f,0xc1,0x04,0x24]); // mov rax, r13; lock xadd [r12], rax
            Ok(())
        }
        // 23: atomic_cmpxchg(ptr=r12, expected=r13, desired=r14) -> old i64
        23 => {
            c.put(&[0x4c,0x89,0xe8,0xf0,0x4d,0x0f,0xb1,0x34,0x24]); // mov rax, r13; lock cmpxchg [r12], r14
            Ok(())
        }
        // 30: thread_spawn(fn_ptr=r12, arg=r13, ctx_ptr=r14) -> handle_or_stack
        30 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x40]);
            match os {
                TargetOs::Linux => {
                    // mmap(NULL, 65536, PROT_RW=3, MAP_PRIV|ANON=0x22, -1, 0) -> SYS_mmap = 9
                    c.put(&[0x31,0xff,0xbe,0x00,0x00,0x01,0x00,0xba,3,0,0,0,0x41,0xba,0x22,0,0,0,0x49,0xc7,0xc0,0xff,0xff,0xff,0xff,0x45,0x31,0xc9,0xb8,9,0,0,0,0x0f,0x05]);
                    c.put(&[0x49,0x89,0xc7]); // mov r15, rax (stack_base)
                    c.put(&[0x49,0x8d,0xb7,0xf0,0xff,0x00,0x00]); // lea rsi, [r15 + 65536 - 16] (child_stack)
                    c.put(&[0x4c,0x89,0x36]); // mov [rsi], r14 (ctx_ptr on child stack top)
                    // clone(flags=0x01250f00, child_stack=rsi, ptid=0, ctid=r14+24, tls=0) -> SYS_clone = 56
                    c.put(&[0xbf,0x00,0x0f,0x25,0x01,0x31,0xd2,0x4d,0x8d,0x56,24,0x45,0x31,0xc0,0xb8,56,0,0,0,0x0f,0x05]);
                    c.put(&[0x48,0x85,0xc0,0x0f,0x85]); let j_parent = c.bytes.len(); c.dword(0);
                    // Child: rbx=[rsp] (ctx), rdi=[rbx+8] (arg), call [rbx], [rbx+16]=rax, SYS_exit(0)
                    c.put(&[0x48,0x8b,0x1c,0x24,0x48,0x8b,0x7b,0x08,0xff,0x13,0x48,0x89,0x43,0x10,0x31,0xff,0xb8,60,0,0,0,0x0f,0x05]);
                    let ppos = c.bytes.len(); patch_rel32(c, j_parent, ppos)?;
                    c.put(&[0x4c,0x89,0xf8]); // mov rax, r15 (stack_base)
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    // Inline Win64 thread trampoline (Blitz internal ABI passes 1st arg in rdi):
                    // push rbx; push rdi; sub rsp, 40; mov rbx, rcx; mov rdi, [rbx+8];
                    // call [rbx]; mov [rbx+16], rax; add rsp, 40; pop rdi; pop rbx; xor eax, eax; ret
                    let tramp: &[u8] = &[
                        0x53, 0x57, 0x48, 0x83, 0xec, 0x28,
                        0x48, 0x89, 0xcb, 0x48, 0x8b, 0x7b, 0x08,
                        0xff, 0x13, 0x48, 0x89, 0x43, 0x10,
                        0x48, 0x83, 0xc4, 0x28, 0x5f, 0x5b, 0x31, 0xc0, 0xc3,
                    ];
                    // lea r8, [rip+5]; jmp +tramp.len(); <tramp>
                    c.put(&[0x4c,0x8d,0x05,5,0,0,0,0xe9]);
                    c.dword(tramp.len() as i32);
                    c.put(tramp);
                    // CreateThread(NULL, 0, r8=tramp, r9=r14(ctx), 0, NULL)
                    c.put(&[0x31,0xc9,0x31,0xd2,0x4d,0x89,0xf1,0x48,0xc7,0x44,0x24,0x20,0,0,0,0,0x48,0xc7,0x44,0x24,0x28,0,0,0,0]);
                    c.call_iat(crate::pe::IAT_CREATE_THREAD);
                }
            }
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 31: thread_join(handle_or_stack=r12, ctx_ptr=r13) -> i64 result
        31 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x30]);
            match os {
                TargetOs::Linux => {
                    // Loop while [r13 + 24] != 0: futex(r13+24, FUTEX_WAIT=0, val, NULL) -> SYS_futex = 202
                    let wloop = c.bytes.len();
                    c.put(&[0x41,0x8b,0x55,24,0x85,0xd2,0x0f,0x84]); // mov edx, [r13+24]; test edx, edx; jz done
                    let j_done = c.bytes.len(); c.dword(0);
                    c.put(&[0x49,0x8d,0x7d,24,0x31,0xf6,0x45,0x31,0xd2,0xb8,202,0,0,0,0x0f,0x05,0xe9]);
                    let j_back = c.bytes.len(); c.dword(0);
                    patch_rel32(c, j_back, wloop)?;
                    let dpos = c.bytes.len(); patch_rel32(c, j_done, dpos)?;
                    // munmap(r12, 65536) -> SYS_munmap = 11
                    c.put(&[0x4c,0x89,0xe7,0xbe,0x00,0x00,0x01,0x00,0xb8,11,0,0,0,0x0f,0x05]);
                    // mov rax, [r13 + 16]
                    c.put(&[0x49,0x8b,0x45,16]);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    c.put(&[0x4c,0x89,0xe1,0xba,0xff,0xff,0xff,0xff]);
                    c.call_iat(crate::pe::IAT_WAIT_FOR_SINGLE_OBJECT);
                    c.put(&[0x4c,0x89,0xe1]);
                    c.call_iat(crate::pe::IAT_CLOSE_HANDLE);
                    c.put(&[0x49,0x8b,0x45,16]); // mov rax, [r13 + 16]
                }
            }
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 40: system_time_ms() -> Unix epoch milliseconds (i64)
        40 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x40]);
            match os {
                TargetOs::Linux => {
                    // clock_gettime(CLOCK_REALTIME=0, &[rsp+0x20]) -> 228
                    c.put(&[0x31,0xff,0x48,0x8d,0x74,0x24,0x20,0xb8,228,0,0,0,0x0f,0x05]);
                    // rax = [rsp+0x28] / 1_000_000 + [rsp+0x20] * 1000
                    c.put(&[0x48,0x8b,0x44,0x24,0x28,0x31,0xd2,0xb9,0x40,0x42,0x0f,0x00,0x48,0xf7,0xf1]); // rax = nsec / 1e6
                    c.put(&[0x48,0x8b,0x4c,0x24,0x20,0x48,0x69,0xc9,0xe8,0x03,0x00,0x00,0x48,0x01,0xc8]); // rax += sec * 1000
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    c.put(&[0x48,0x8d,0x4c,0x24,0x20]);
                    c.call_iat(crate::pe::IAT_GET_SYSTEM_TIME_AS_FILE_TIME);
                    // rax = ([rsp+0x20] - 116444736000000000) / 10000
                    c.put(&[0x48,0x8b,0x44,0x24,0x20]);
                    c.put(&[0x48,0xb9]); c.put(&116_444_736_000_000_000u64.to_le_bytes());
                    c.put(&[0x48,0x29,0xc8,0x31,0xd2,0xb9,0x10,0x27,0x00,0x00,0x48,0xf7,0xf1]);
                }
            }
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        // 41: os_random_u64() -> cryptographic OS entropy (i64/u64)
        41 => {
            c.put(&[0x48,0x89,0xe3,0x48,0x83,0xe4,0xf0,0x48,0x83,0xec,0x40]);
            c.put(&[0x48,0xc7,0x44,0x24,0x20,0,0,0,0]);
            match os {
                TargetOs::Linux => {
                    // getrandom(&[rsp+0x20], 8, 0) -> SYS_getrandom = 318 (0x13e)
                    c.put(&[0x48,0x8d,0x7c,0x24,0x20,0xbe,8,0,0,0,0x31,0xd2,0xb8,0x3e,0x01,0x00,0x00,0x0f,0x05]);
                    c.put(&[0x48,0x8b,0x44,0x24,0x20]);
                }
                TargetOs::Windows | TargetOs::WindowsObj => {
                    // RtlGenRandom (SystemFunction036)(&[rsp+0x20], 8)
                    c.put(&[0x48,0x8d,0x4c,0x24,0x20,0xba,8,0,0,0]);
                    c.call_iat(advapi_rand);
                    c.put(&[0x48,0x8b,0x44,0x24,0x20]);
                }
            }
            c.put(&[0x48,0x89,0xdc]);
            Ok(())
        }
        _ => Err(format!("unsupported SysCallOp kind {kind}")),
    }
}
fn float_cast(c:&mut Code,from:Type,to:Type)->Result<(),String>{
    use Type::*;
    let ff=matches!(from,F32|F64);let tf=matches!(to,F32|F64);
    if from==to{return Ok(());}
    if ff {c.put(&[0x66,if from==F64{0x48}else{0x40},0x0f,0x6e,0xc0]);}
    if ff&&tf {c.put(&[if from==F32{0xf3}else{0xf2},0x0f,0x5a,0xc0]);}
    else if tf {
        let prefix=if to==F32{0xf3}else{0xf2};
        if matches!(from,I8|I16|I32){c.put(&[0x48,0x63,0xc0]);}
        if matches!(from,U64|Usize){
            // For the upper half, round (x >> 1) | (x & 1), then double.
            c.put(&[0x48,0x85,0xc0,0x79,0x17,0x48,0x89,0xc1,0x83,0xe1,1,0x48,0xd1,0xe8,0x48,0x09,0xc8,prefix,0x48,0x0f,0x2a,0xc0,prefix,0x0f,0x58,0xc0,0xeb,5]);
        }
        c.put(&[prefix,0x48,0x0f,0x2a,0xc0]);
    } else {
        // Work at f64 width (widening f32 is exact). Compare against exclusive upper
        // and inclusive lower bounds before CVTTSD2SI, including NaN -> zero.
        if from==F32{c.put(&[0xf3,0x0f,0x5a,0xc0]);}
        let (bits,signed)=match to{I8=>(8,true),I16=>(16,true),I32=>(32,true),I64|Isize=>(64,true),U8=>(8,false),U16=>(16,false),U32=>(32,false),U64|Usize=>(64,false),_=>return Err("invalid float cast".into())};
        let upper=2f64.powi(bits-if signed{1}else{0});let lower=if signed{-upper}else{0.0};
        let max=if signed{((1u128<<(bits-1))-1) as u64}else{((1u128<<bits)-1) as u64};let min=if signed{(-(1i128<<(bits-1))) as u64}else{0};
        fn imm(c:&mut Code,v:u64){c.put(&[0x48,0xb8]);c.put(&v.to_le_bytes());}
        fn bound(c:&mut Code,v:f64){imm(c,v.to_bits());c.put(&[0x66,0x48,0x0f,0x6e,0xc8,0x66,0x0f,0x2e,0xc1]);}
        fn j(c:&mut Code,cc:u8)->usize{c.put(&[0x0f,cc]);let p=c.bytes.len();c.dword(0);p}
        fn end(c:&mut Code,p:usize){let d=(c.bytes.len() as i64-p as i64-4) as i32;c.bytes[p..p+4].copy_from_slice(&d.to_le_bytes());}
        c.put(&[0x66,0x0f,0x2e,0xc0]);let nan=j(c,0x8a);
        bound(c,upper);let high=j(c,0x83);bound(c,lower);let low=j(c,0x86);
        let mut done=vec![];
        if !signed&&bits==64{bound(c,2f64.powi(63));let small=j(c,0x82);c.put(&[0xf2,0x0f,0x5c,0xc1,0xf2,0x48,0x0f,0x2c,0xc0,0x48,0x0f,0xba,0xe8,63]);c.put(&[0xe9]);let p=c.bytes.len();c.dword(0);done.push(p);end(c,small);}
        c.put(&[0xf2,0x48,0x0f,0x2c,0xc0]);c.put(&[0xe9]);let p=c.bytes.len();c.dword(0);done.push(p);
        end(c,high);imm(c,max);c.put(&[0xe9]);let p=c.bytes.len();c.dword(0);done.push(p);
        end(c,low);imm(c,min);c.put(&[0xe9]);let p=c.bytes.len();c.dword(0);done.push(p);
        end(c,nan);c.put(&[0x31,0xc0]);for p in done{end(c,p);}return Ok(());
    }
    c.put(&[0x66,if to==F64{0x48}else{0x40},0x0f,0x7e,0xc0]);Ok(())
}
