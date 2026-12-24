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

#[derive(Default)]
struct Code { bytes: Vec<u8>, relocs: Vec<Reloc>, registers: HashMap<usize,u8> }
impl Code {
    fn put(&mut self, b: &[u8]) { self.bytes.extend_from_slice(b); }
    fn dword(&mut self, value: i32) { self.put(&value.to_le_bytes()); }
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
    fn write_literal(&mut self, stream: crate::frontend::OutputStream, bytes: &[u8]) -> Result<(), String> {
        if bytes.is_empty() { return Ok(()); }
        let length = i32::try_from(bytes.len()).map_err(|_| "output literal exceeds x86-64 size limit")?;

        fn fixup(c: &mut Code, offset: usize, target: usize) -> Result<(), String> {
            let displacement = i32::try_from(target as i128 - offset as i128 - 4)
                .map_err(|_| "output literal displacement overflow")?;
            c.bytes[offset..offset + 4].copy_from_slice(&displacement.to_le_bytes());
            Ok(())
        }
        fn branch(c: &mut Code, instruction: &[u8]) -> usize {
            c.put(instruction);
            let displacement = c.bytes.len();
            c.dword(0);
            displacement
        }

        self.put(&[0xbf]); self.dword(stream.fd()); // mov edi, fd
        let data = branch(self, &[0x48, 0x8d, 0x35]); // lea rsi, [rip + literal]
        self.put(&[0xba]); self.dword(length);       // mov edx, byte_count
        let attempt = self.bytes.len();
        self.put(&[0xb8, 1, 0, 0, 0, 0x0f, 0x05]); // write syscall
        self.put(&[0x48, 0x85, 0xc0]);               // test rax, rax
        let advanced = branch(self, &[0x0f, 0x8f]); // jg: kernel wrote at least one byte
        self.put(&[0x48, 0x83, 0xf8, 0xfc]);         // cmp rax, -EINTR
        let retry = branch(self, &[0x0f, 0x84]);     // je attempt
        // Non-retryable errors and no-progress writes fail, rather than
        // silently reporting success or hanging. No Rust panic machinery.
        self.put(&[0xbf, 1, 0, 0, 0, 0xb8, 60, 0, 0, 0, 0x0f, 0x05, 0x0f, 0x0b]);
        let advance = self.bytes.len();
        self.put(&[0x48, 0x01, 0xc6, 0x48, 0x29, 0xc2]); // rsi += rax; rdx -= rax
        let remaining = branch(self, &[0x0f, 0x85]); // jne attempt
        let skip_data = branch(self, &[0xe9]);
        let literal = self.bytes.len();
        self.put(bytes);
        let end = self.bytes.len();

        fixup(self, data, literal)?;
        fixup(self, advanced, advance)?;
        fixup(self, retry, attempt)?;
        fixup(self, remaining, attempt)?;
        fixup(self, skip_data, end)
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
    Op::ByteSliceElement{id,..}|Op::StaticAddress{id,..}|Op::HeapAlloc{id,..}|Op::Address{id,..}|Op::IndirectLoad{id,..}=>Some(*id),Op::Call{id,..}=>*id,_=>None,
}}
// Linear-scan allocation for straight-line leaf functions only. r10/r11
// are caller-saved and never used by our arithmetic or argument encoders.
fn allocate(p: &Procedure) -> HashMap<usize,u8> {
    // Linux syscall clobbers r11, one of our leaf register slots.
    if p.operations.iter().any(|op| matches!(op, Op::WriteLiteral{..}|Op::IndexedStore{..}|Op::IndexedLoad{..}|Op::Call{..}|Op::Copy{..}|Op::BranchFalse{..}|Op::Jump{..}|Op::Label{..})) { return HashMap::new(); }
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
            Op::WriteLiteral { stream, bytes } => c.write_literal(*stream, bytes)?,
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
            Op::CheckByteSlice{..}|Op::ByteSliceElement{..}|Op::StaticAddress{..}|Op::HeapAlloc{..}|Op::HeapFree{..}|Op::HeapStore{..}|Op::IndirectLoad{..}|Op::Address{..}|Op::ReturnStore{..}|Op::Cast{..}|Op::UnsignedConstant{..}|Op::Constant64{..}=>return Err("unsupported wide operation".into()),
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

// Wide modules use uniform eight-byte stack slots and explicit operand widths.
fn compile_wide(p:&Procedure,m:&Module)->Result<Code,String>{
    let mut types=HashMap::new();
    let mut c=Code::default();
    let n=p.operations.iter().filter_map(|op|match op {Op::Constant64{id,..}|Op::UnsignedConstant{id,..}=>Some(*id),_=>destination(op)}).max().map_or(0,|v|v+1);
    let frame=n.checked_mul(8).and_then(|v|v.checked_add(15)).ok_or("frame overflow")? & !15;
    c.put(&[0x55,0x48,0x89,0xe5,0x48,0x81,0xec]);c.dword(i32::try_from(frame).map_err(|_|"frame too large")?);
    fn mem(c:&mut Code,op:u8,r:u8,id:usize,wide:bool)->Result<(),String>{
        let rex=0x40 | if wide {8}else{0} | if r>=8 {4}else{0};
        if rex!=0x40 {c.put(&[rex]);} c.put(&[op,0x85|((r&7)<<3)]);
        c.dword(-i32::try_from((id+1)*8).map_err(|_|"slot overflow")?);Ok(())
    }
    let regs=[7,6,2,1,8,9];let mut labels=HashMap::new();let mut jumps=Vec::new();
    for op in &p.operations {
        let ty=|id:&usize|types.get(id).copied().ok_or("unknown value type");
        let (id,t)=match op {
            Op::CheckByteSlice { pointer, length } => {
                mem(&mut c, 0x8b, 0, *pointer, true)?;
                mem(&mut c, 0x8b, 1, *length, true)?;
                // length <= isize::MAX; accept null only for the empty C ABI value.
                c.put(&[0x48, 0x85, 0xc9, 0x79, 0x02, 0x0f, 0x0b]); // test rcx; jns; ud2
                c.put(&[0x74]); // jz skips the nonempty storage validation
                let empty_jump = c.bytes.len();
                c.put(&[0]);
                c.put(&[0x48, 0x85, 0xc0, 0x75, 0x02, 0x0f, 0x0b]); // test rax; jnz; ud2
                c.put(&[0x48, 0x01, 0xc8, 0x73, 0x02, 0x0f, 0x0b]); // add rax, rcx; jnc; ud2
                c.bytes[empty_jump] = u8::try_from(c.bytes.len() - empty_jump - 1)
                    .map_err(|_| "slice metadata branch is too large")?;
                continue;
            }
            Op::ByteSliceElement { id, pointer, length, index } => {
                mem(&mut c, 0x8b, 0, *index, true)?;
                mem(&mut c, 0x8b, 1, *length, true)?;
                // Unsigned 64-bit bounds check precedes every address calculation.
                c.put(&[0x48, 0x39, 0xc8, 0x72, 0x02, 0x0f, 0x0b]); // cmp rax, rcx; jb; ud2
                mem(&mut c, 0x8b, 1, *pointer, true)?;
                c.put(&[0x48, 0x01, 0xc8]); // add rax, rcx (one byte per element)
                (*id, Type::Usize)
            }
            Op::WriteLiteral { stream, bytes } => { c.write_literal(*stream, bytes)?; continue; }
            Op::HeapAlloc{id,size}=>{
                // Linux mmap(NULL, length, PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS, -1, 0).
                c.put(&[0x31,0xff]);if let Some(n)=size{mem(&mut c,0x8b,6,*n,true)?;}else{c.put(&[0xbe]);c.dword(4096);}c.put(&[0xba]);c.dword(3);c.put(&[0x41,0xba]);c.dword(0x22);c.put(&[0x49,0xc7,0xc0]);c.dword(-1);c.put(&[0x45,0x31,0xc9,0xb8]);c.dword(9);c.put(&[0x0f,0x05,0x48,0x85,0xc0,0x79,0x02,0x0f,0x0b]);(*id,Type::Usize)
            }
            Op::HeapFree{pointer,size}=>{mem(&mut c,0x8b,7,*pointer,true)?;if let Some(n)=size{mem(&mut c,0x8b,6,*n,true)?;}else{c.put(&[0xbe]);c.dword(4096);}c.put(&[0xb8]);c.dword(11);c.put(&[0x0f,0x05,0x48,0x85,0xc0,0x74,0x02,0x0f,0x0b]);continue;}
            Op::IndirectLoad{id,pointer,ty:t}=>{mem(&mut c,0x8b,1,*pointer,true)?;if matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64){c.put(&[0x48,0x8b,0x01]);}else if matches!(t,Type::I8|Type::U8|Type::Bool){c.put(&[0x0f,0xb6,0x01]);}else if matches!(t,Type::I16|Type::U16){c.put(&[0x0f,0xb7,0x01]);}else{c.put(&[0x8b,0x01]);}(*id,*t)}
            Op::HeapStore{pointer,value,ty:t}=>{mem(&mut c,0x8b,1,*pointer,true)?;let wide=matches!(t,Type::I64|Type::U64|Type::Isize|Type::Usize|Type::F64);mem(&mut c,0x8b,0,*value,wide)?;c.put(if wide{&[0x48,0x89,0x01]}else if matches!(t,Type::I8|Type::U8|Type::Bool){&[0x88,0x01]}else if matches!(t,Type::I16|Type::U16){&[0x66,0x89,0x01]}else{&[0x89,0x01]});continue;}
            Op::StaticAddress{id,words,align}=>{while (c.bytes.len()+12)%align!=0{c.put(&[0x90]);}c.put(&[0x48,0x8d,0x05,5,0,0,0,0xe9]);c.put(&((words.len()*8) as i32).to_le_bytes());for word in words{c.put(&word.to_le_bytes());}(*id,Type::Usize)}
            Op::Address{id,base}=>{mem(&mut c,0x8d,0,*base,true)?;(*id,Type::Usize)}
            Op::ReturnStore{pointer,offset,value}=>{mem(&mut c,0x8b,1,*pointer,true)?;mem(&mut c,0x8b,0,*value,matches!(ty(value)?,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;c.put(&[0x48,0x89,0x81]);c.dword((*offset*8) as i32);continue;}
            Op::Parameter{id,index}=>{let t=*p.params.get(*index).ok_or("invalid parameter")?;let w=matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64);if *index<6 {mem(&mut c,0x89,regs[*index],*id,w)?;}else{if w{c.put(&[0x48]);}c.put(&[0x8b,0x85]);c.dword(i32::try_from(16+(*index-6)*8).map_err(|_|"argument offset overflow")?);mem(&mut c,0x89,0,*id,w)?;}types.insert(*id,t);continue;}
            Op::Constant{id,value}=>{c.put(&[0xb8]);c.dword(*value);(*id,Type::I32)}
            Op::Constant64{id,value}=>{c.put(&[0x48,0xb8]);c.put(&value.to_le_bytes());(*id,Type::I64)}
            Op::UnsignedConstant{id,value,ty}=>{if matches!(ty,Type::Isize|Type::U64|Type::Usize|Type::F64){c.put(&[0x48,0xb8]);c.put(&value.to_le_bytes());}else{c.put(&[0xb8]);c.put(&(*value as u32).to_le_bytes());}(*id,*ty)}
            Op::Cast{id,value,from,to,raw}=>{mem(&mut c,0x8b,0,*value,matches!(from,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;if *from==Type::Bool{c.put(&[0x0f,0xb6,0xc0]);}else if !raw && (matches!(from,Type::F32|Type::F64)||matches!(to,Type::F32|Type::F64)){float_cast(&mut c,*from,*to)?;}else if matches!(from,Type::I8|Type::I16|Type::I32) && matches!(to,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64){c.put(&[0x48,0x63,0xc0]);}(*id,*to)}
            Op::Copy{id,value}=>{let t=ty(value)?;mem(&mut c,0x8b,0,*value,matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;(*id,t)}
            Op::UnaryNeg{id,value}=>{let t=ty(value)?;mem(&mut c,0x8b,0,*value,matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;if t==Type::F32{c.put(&[0x35]);c.dword(i32::MIN);}else if t==Type::F64{c.put(&[0x48,0x0f,0xba,0xf8,63]);}else{if matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize){c.put(&[0x48]);}c.put(&[0xf7,0xd8]);}(*id,t)}
            Op::Binary{id,operator,lhs,rhs}=>{let t=ty(lhs)?;let w=matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64);mem(&mut c,0x8b,0,*lhs,w)?;mem(&mut c,0x8b,1,*rhs,w)?;
                if matches!(t,Type::F32|Type::F64){let rex=if t==Type::F64{0x48}else{0x40};c.put(&[0x66,rex,0x0f,0x6e,0xc0,0x66,rex,0x0f,0x6e,0xc9]);let op=match operator{'+'=>0x58,'-'=>0x5c,'*'=>0x59,'/'=>0x5e,_=>return Err("unsupported float operator".into())};c.put(&[if t==Type::F64{0xf2}else{0xf3},0x0f,op,0xc1,0x66,rex,0x0f,0x7e,0xc0]);}else{if w && !matches!(operator,'/'|'%'|'<'|'>'){c.put(&[0x48]);}match operator {'<'|'>'=>{if w{c.put(&[0x48]);}c.put(&[0x83,0xf9,if w{64}else if matches!(t,Type::I8|Type::U8){8}else if matches!(t,Type::I16|Type::U16){16}else{32},0x72,0x02,0x0f,0x0b]);if w{c.put(&[0x48]);}c.put(&[0xd3,if *operator=='<'{0xe0}else if matches!(t,Type::U8|Type::U16|Type::U32|Type::U64|Type::Usize){0xe8}else{0xf8}]);},'&'=>c.put(&[0x21,0xc8]),'|'=>c.put(&[0x09,0xc8]),'^'=>c.put(&[0x31,0xc8]),'+'=>c.put(&[0x01,0xc8]),'-'=>c.put(&[0x29,0xc8]),'*'=>c.put(&[0x0f,0xaf,0xc1]),'/'|'%'=>{if matches!(t,Type::I8|Type::I16){c.put(&[0x3d]);c.dword(if t==Type::I8{-128}else{-32768});c.put(&[0x75,0x07,0x83,0xf9,0xff,0x75,0x02,0x0f,0x0b]);}if matches!(t,Type::U8|Type::U16|Type::U32|Type::U64|Type::Usize){c.put(&[0x31,0xd2]);if w{c.put(&[0x48]);}c.put(&[0xf7,0xf1]);}else{if w{c.put(&[0x48]);}c.put(&[0x99]);if w{c.put(&[0x48]);}c.put(&[0xf7,0xf9]);}if *operator=='%'{if w{c.put(&[0x48]);}c.put(&[0x89,0xd0]);}},_=>return Err("unsupported operator".into())}}(*id,t)}
            Op::Compare{id,operator,lhs,rhs}=>{let w=matches!(ty(lhs)?,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64);mem(&mut c,0x8b,0,*lhs,w)?;mem(&mut c,0x8b,1,*rhs,w)?;if matches!(ty(lhs)?,Type::F32|Type::F64){let t=ty(lhs)?;let rex=if t==Type::F64{0x48}else{0x40};c.put(&[0x66,rex,0x0f,0x6e,0xc0,0x66,rex,0x0f,0x6e,0xc9]);if t==Type::F64{c.put(&[0x66]);}c.put(&[0x0f,0x2e,0xc1]);let cc=match operator.as_str(){"=="=>0x94,"!="=>0x95,"<"=>0x92,"<="=>0x96,">"=>0x97,">="=>0x93,_=>return Err("invalid float comparison".into())};c.put(&[0x0f,cc,0xc0]);if matches!(operator.as_str(),"=="|"<"|"<="){c.put(&[0x0f,0x9b,0xc1,0x20,0xc8]);}else if operator=="!="{c.put(&[0x0f,0x9a,0xc1,0x08,0xc8]);}c.put(&[0x0f,0xb6,0xc0]);}else{if w{c.put(&[0x48]);}c.put(&[0x39,0xc8]);let unsigned=matches!(ty(lhs)?,Type::U8|Type::U16|Type::U32|Type::U64|Type::Usize);let cc=match operator.as_str(){"=="=>0x94,"!="=>0x95,"<"=>if unsigned{0x92}else{0x9c},"<="=>if unsigned{0x96}else{0x9e},">"=>if unsigned{0x97}else{0x9f},">="=>if unsigned{0x93}else{0x9d},_=>return Err("invalid comparison".into())};c.put(&[0x0f,cc,0xc0,0x0f,0xb6,0xc0]);}(*id,Type::Bool)}
            Op::Call{id,name,args}=>{let f=m.procedures.iter().find(|f|f.name==*name).ok_or("unknown function")?;let extra=outgoing_bytes(args.len(),6)?;if extra>0{c.put(&[0x48,0x81,0xec]);c.dword(extra);}for (i,a) in args.iter().enumerate().skip(6){mem(&mut c,0x8b,0,*a,matches!(f.params[i],Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;c.put(&[0x48,0x89,0x84,0x24]);c.dword(((i-6)*8) as i32);}for (i,a) in args.iter().take(6).enumerate(){mem(&mut c,0x8b,regs[i],*a,matches!(f.params[i],Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;}c.call(name);if extra>0{c.put(&[0x48,0x81,0xc4]);c.dword(extra);}if let Some(id)=id{(*id,f.result)}else{continue;}}
            Op::Return{value}=>{if let Some(v)=value{mem(&mut c,0x8b,0,*v,matches!(p.result,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64))?;}else{c.put(&[0x31,0xc0]);}c.put(&[0xc9,0xc3]);continue;}
            Op::BranchFalse{value,label}=>{mem(&mut c,0x8b,0,*value,false)?;c.put(&[0x85,0xc0,0x0f,0x84]);jumps.push((c.bytes.len(),*label));c.dword(0);continue;}
            Op::Jump{label}=>{c.put(&[0xe9]);jumps.push((c.bytes.len(),*label));c.dword(0);continue;}
            Op::Label{label}=>{labels.insert(*label,c.bytes.len());continue;}
            Op::IndexedLoad{id,base,len,index}=>{
                let t=ty(base)?; let w=matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64);
                mem(&mut c,0x8b,0,*index,ty(index)?==Type::Usize)?;
                c.put(&[0x48,0x3d]);c.dword(i32::try_from(*len).map_err(|_|"array too large")?);c.put(&[0x72,0x02,0x0f,0x0b]);
                if w {c.put(&[0x48]);}c.put(&[0x8b,0x84,0xc5]);c.dword(-i32::try_from((base+1)*8).map_err(|_|"slot overflow")?);(*id,t)
            }
            Op::IndexedStore{base,len,index,value}=>{
                let w=matches!(ty(base)?,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64);
                mem(&mut c,0x8b,0,*index,ty(index)?==Type::Usize)?;
                c.put(&[0x48,0x3d]);c.dword(i32::try_from(*len).map_err(|_|"array too large")?);c.put(&[0x72,0x02,0x0f,0x0b]);
                mem(&mut c,0x8b,1,*value,w)?;if w {c.put(&[0x48]);}c.put(&[0x89,0x8c,0xc5]);c.dword(-i32::try_from((base+1)*8).map_err(|_|"slot overflow")?);continue;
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
    
    if module.procedures.is_empty(){return Err("no functions to compile".into());}
    let mut text=Vec::new();let mut relocations=Vec::new();let mut symbols=Vec::new();
    for p in &module.procedures {
        if !p.name.is_ascii() {return Err("non-ASCII external symbol names are not yet supported".into());}
        if p.operations.iter().any(|op|matches!(op,Op::StaticAddress{..})){align(&mut text,16);}
        let offset=text.len() as u64;
        let c=if module.has_wide_values() || module.has_unsigned_values() { compile_wide(p,module)? } else { compile_function(p)? };
        for r in c.relocs {relocations.push(Reloc{offset:r.offset+offset,name:r.name});}
        text.extend(c.bytes);
        symbols.push((p.name.clone(),offset,text.len() as u64-offset));
    }
    elf_object(text,symbols,relocations,62,4,-4)
}

pub(crate) fn arm_object(text:Vec<u8>,symbols:Vec<(String,u64,u64)>,calls:Vec<(u64,String)>)->Result<Vec<u8>,String>{
    elf_object(text,symbols,calls.into_iter().map(|(offset,name)|Reloc{offset,name}).collect(),183,283,0)
}

fn elf_object(text:Vec<u8>,symbols:Vec<(String,u64,u64)>,relocations:Vec<Reloc>,machine:u16,reloc_type:u64,addend:i64)->Result<Vec<u8>,String>{
    let mut strings=vec![0];let mut symtab=vec![];
    symbol(&mut symtab,0,0,0,0,0); // null
    symbol(&mut symtab,0,3,1,0,0); // local section symbol .text
    let mut indices=HashMap::new();
    for (i,(name,off,size)) in symbols.iter().enumerate(){
        let name_index=strtab_add(&mut strings,name)?;
        symbol(&mut symtab,name_index,0x12,1,*off,*size); // GLOBAL FUNC
        indices.insert(name.clone(),(i+2) as u64);
    }
    let mut rela=Vec::new();
    for r in &relocations {
        let sym=indices.get(&r.name).ok_or_else(||format!("call to undefined function '{}'",r.name))?;
        push_u64(&mut rela,r.offset);
        push_u64(&mut rela,(sym<<32)|reloc_type);
        rela.extend_from_slice(&addend.to_le_bytes());
    }
    let mut shstr=vec![0];
    let t=strtab_add(&mut shstr,".text")?;
    let rel=strtab_add(&mut shstr,".rela.text")?;
    let sym=strtab_add(&mut shstr,".symtab")?;
    let st=strtab_add(&mut shstr,".strtab")?;
    let sh=strtab_add(&mut shstr,".shstrtab")?;
    let mut out=vec![0;64];
    let mut sections=vec![Section{name:0,typ:0,flags:0,offset:0,size:0,link:0,info:0,alignment:0,entsize:0}];
    for (name,typ,flags,bytes,alignment,link,info,entsize) in [
        (t,1,6,&text,16,0,0,0),
        (rel,4,0,&rela,8,3,1,24),
        (sym,2,0,&symtab,8,4,2,24),
        (st,3,0,&strings,1,0,0,0),
        (sh,3,0,&shstr,1,0,0,0),
    ] {
        align(&mut out,alignment as usize);
        let offset=out.len() as u64;
        out.extend_from_slice(bytes);
        sections.push(Section{name,typ,flags,offset,size:bytes.len() as u64,link,info,alignment,entsize});
    }
    align(&mut out,8);
    let shoff=out.len() as u64;
    for s in &sections {section(&mut out,s);}
    let mut header=Vec::new();
    header.extend_from_slice(b"\x7fELF");header.extend_from_slice(&[2,1,1,0,0]);header.extend_from_slice(&[0;7]);
    push_u16(&mut header,1);push_u16(&mut header,machine);push_u32(&mut header,1);push_u64(&mut header,0);
    push_u64(&mut header,0);push_u64(&mut header,shoff);push_u32(&mut header,0);
    push_u16(&mut header,64);push_u16(&mut header,0);push_u16(&mut header,0);
    push_u16(&mut header,64);push_u16(&mut header,6);push_u16(&mut header,5);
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
        let c = if module.has_wide_values() || module.has_unsigned_values() { compile_wide(p,module)? } else { compile_function(p)? };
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

// Both native output formats must protect the input, including aliases.
// Following symlinks and comparing (device, inode) also detects hard links,
// which a path or canonical-path comparison alone would miss.
#[cfg(unix)]
fn check_output(input: &Path, output: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;

    let source = input.metadata().map_err(|e| format!("{}: {e}", input.display()))?;
    match output.metadata() {
        Ok(dest) if dest.dev() == source.dev() && dest.ino() == source.ino() =>
            Err("output would overwrite source".into()),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", output.display())),
    }
}

pub fn run(args:&[std::ffi::OsString])->Result<(),String>{
    if !cfg!(all(target_os="linux",target_arch="x86_64")) {return Err("native backend currently targets Linux x86-64 only".into());}
    if args.is_empty(){return Err("usage: blitz native SOURCE.rs -o OUTPUT [--emit object|exe]".into());}
    let input=Path::new(&args[0]);
    let mut output=None;let mut emit="exe";
    let mut i=1;
    while i<args.len(){match args[i].to_str(){
        Some("-o") if i+1<args.len()=>{output=Some(std::path::PathBuf::from(&args[i+1]));i+=2;}
        Some("--emit") if i+1<args.len()=>{emit=args[i+1].to_str().ok_or("invalid emit mode")?;i+=2;}
        _=>return Err(format!("unexpected native option: {:?}",args[i])),
    }}
    if emit!="exe"&&emit!="object" {return Err("--emit must be 'exe' or 'object'".into());}
    let output=output.ok_or("native requires -o OUTPUT")?;
    #[cfg(unix)]
    check_output(input, &output)?;
    let source=std::fs::read_to_string(input).map_err(|e|format!("{}: {e}",input.display()))?;
    let mut module=ir::compile_source(&source)?;
    crate::optimizer::optimize(&mut module);
    let bytes = if emit == "object" { object(&module)? } else { executable(&module)? };
    if emit == "object" { std::fs::write(&output, bytes).map_err(|e| e.to_string())?; return Ok(()); }
    #[cfg(unix)] {
        use std::os::unix::fs::OpenOptionsExt;
        use std::io::Write;
        let mut temporary = output.clone();
        temporary.set_extension(format!("blitz-{}-{}.tmp", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o755).open(&temporary).map_err(|e| e.to_string())?;
        let result = file.write_all(&bytes).and_then(|_| { drop(file); std::fs::rename(&temporary, &output) });
        if result.is_err() { let _ = std::fs::remove_file(&temporary); }
        result.map_err(|e| e.to_string())?;
    }
    #[cfg(not(unix))] { return Err("native executable output requires Unix".into()); }
    println!("blitz: independently generated x86-64 machine code -> {}",output.display());
    Ok(())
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

// Values enter and leave in RAX. SSE conversions use the default nearest-even rounding.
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
