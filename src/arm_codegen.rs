//! Register-only AArch64 leaf backend. Unsupported IR fails closed.
use crate::ir::{Module,Op,Type};

fn leaf(module: &Module) -> Result<Vec<u8>, String> {
    let p = module.procedures.iter().find(|p| p.name == "main").ok_or("missing main")?;
    if !p.params.is_empty() || p.result != Type::I32 { return Err("ARM64 requires fn main() -> i32".into()); }
    let mut words = Vec::<u32>::new();
    let reg = |id: usize| -> Result<u32,String> { if id < 15 { Ok(id as u32 + 1) } else { Err("ARM64 leaf register capacity exceeded (15 values)".into()) } };
    for op in &p.operations {
        match *op {
            Op::Constant{id,value} => { let d=reg(id)?; let v=value as u32; words.push(0x52800000 | ((v&65535)<<5) | d); if v>>16!=0 {words.push(0x72a00000 | ((v>>16)<<5) | d);} },
            Op::UnaryNeg{id,value} => words.push(0x4b0003e0 | (reg(value)?<<16) | reg(id)?),
            Op::Binary{id,operator,lhs,rhs} => {let base=match operator {'&'=>0x0a000000,'|'=>0x2a000000,'^'=>0x4a000000,'+'=>0x0b000000,'-'=>0x4b000000,'*'=>0x1b007c00,_=>return Err(format!("unsupported ARM64 operator {operator}"))}; words.push(base | (reg(rhs)?<<16) | (reg(lhs)?<<5) | reg(id)?);},
            Op::Copy{id,value} => words.push(0x0b0003e0 | (reg(value)?<<16) | reg(id)?),
            Op::Return{value:Some(v)} => {words.push(0x0b0003e0 | (reg(v)?<<16)); words.push(0xd65f03c0);},
            _ => return Err(format!("unsupported ARM64 IR: {op:?}")),
        }
    }
    if words.last()!=Some(&0xd65f03c0) {return Err("missing ARM64 return".into());}
    Ok(words.into_iter().flat_map(u32::to_le_bytes).collect())
}

// Wide stack slots descend with ID, matching native pointer element order.
fn indexed_address(words:&mut Vec<u32>,base:usize,len:usize,index:usize,slots:usize,wide:bool,index_wide:bool)->Result<(),String>{
    if len==0 || len>base+1 || base>=slots || index>=slots || len>65535 {return Err("invalid ARM64 array layout".into());}
    words.push((if wide {0xf94003e9}else{0xb94003e9})|(((if wide {slots-1-index}else{index}) as u32)<<10));
    if wide && !index_wide {words.push(0x0b0903e9);} // LDR W9, [SP, index slot]
    words.push(0x5280000a|((len as u32)<<5)); // MOVZ W10, length
    words.extend([if index_wide {0xeb0a013f}else{0x6b0a013f},0x54000043,0xd4200000]); // CMP; B.LO +8; BRK
    words.extend([0x0b090129,0x0b090129]); // multiply index by four
    if wide {words.push(0x0b090129);}
    words.push(0x910003eb|(((if wide {slots-1-base}else{base}) as u32*if wide {8}else{4})<<10)); // ADD X11, SP, base offset
    words.push(if wide{0x8b09016b}else{0xcb09016b}); // adjust by index stride
    Ok(())
}

/// Use stack frames for larger routines and calls; retain compact leaf encoding.
pub fn compile(module: &Module) -> Result<Vec<u8>, String> {
    generate(module, false).map(|v|v.0)
}

/// Static Linux AArch64 executable: call main, then exit using syscall 93.
pub fn executable(module:&Module)->Result<Vec<u8>,String>{
    let body=compile(module)?;
    // BL main; MOVZ X8,#93; SVC #0; BRK #0. Relative calls in body remain valid.
    let mut code:Vec<u8>=[0x94000004u32,0xd2800ba8,0xd4000001,0xd4200000].into_iter().flat_map(u32::to_le_bytes).collect();
    code.extend(body);
    Ok(crate::native::static_elf(code,183))
}

pub fn object(module: &Module) -> Result<Vec<u8>, String> {
    let (text, symbols, calls)=generate(module,true)?;
    crate::native::arm_object(text,symbols,calls)
}

/// Emit a macOS `aarch64-apple-darwin` Mach-O 64-bit relocatable object file.
pub fn macho_object(module: &Module) -> Result<Vec<u8>, String> {
    let (text, symbols, calls) = generate(module, true)?;
    crate::macho::emit_macho64(&text, &symbols, &[], &calls, true)
}

fn generate(module: &Module, object:bool) -> Result<(Vec<u8>,Vec<(String,u64,u64)>,Vec<(u64,String)>), String> {
    let wide = module.has_wide_values() || module.has_unsigned_values();
    if !wide && !object && module.procedures.len()==1 { if let Ok(code)=leaf(module) {return Ok((code,vec![],vec![]));} }
    let main=module.procedures.iter().find(|p|p.name=="main");
    if !object && !main.is_some_and(|p|p.params.is_empty() && p.result==Type::I32) {return Err("ARM64 requires fn main() -> i32".into());}
    if module.procedures.is_empty(){return Err("no functions".into());}
    let mut symbols=Vec::new();
    let mut words=Vec::<u32>::new(); let mut addresses=std::collections::HashMap::new(); let mut calls=Vec::new();
    for p in main.into_iter().chain(module.procedures.iter().filter(|p|p.name!="main")) {
        let start=words.len(); addresses.insert(p.name.clone(),start);
        let mut slots=0usize;
        for op in &p.operations {let id=match op {Op::StaticAddress{id,..}|Op::StaticBytes{id,..}|Op::FileWrite{id,..}|Op::FileRead{id,..}|Op::GetCmdLine{id,..}|Op::ClockNs{id}|Op::GetEnv{id,..}|Op::StdinRead{id,..}|Op::FsRemove{id,..}|Op::FsMkdir{id,..}|Op::ExecCmd{id,..}|Op::SysCallOp{id,..}|Op::FnAddr{id,..}|Op::HeapAlloc{id,..}|Op::IndirectLoad{id,..}|Op::Address{id,..}|Op::Cast{id,..}|Op::UnsignedConstant{id,..}|Op::Constant64{id,..}|Op::Constant{id,..}|Op::UnaryNeg{id,..}|Op::Binary{id,..}|Op::Copy{id,..}|Op::Parameter{id,..}|Op::Compare{id,..}|Op::IndexedLoad{id,..}=>Some(*id),Op::Call{id,..}=>*id,Op::WriteBytes{..}|Op::WriteSlice{..}|Op::WriteInt{..}|Op::Exit{..}|Op::HeapFree{..}|Op::HeapStore{..}|Op::ReturnStore{..}|Op::IndexedStore{..}|Op::Return{..}|Op::BranchFalse{..}|Op::Jump{..}|Op::Label{..}=>None};if let Some(id)=id {slots=slots.max(id+1);}}
        let frame=(slots*if wide {8}else{4}+8+15)&!15; if frame>4080 {return Err("ARM64 frame too large".into());}
        let lr=((frame-8)/8) as u32;
        words.push(0xd10003ff|((frame as u32)<<10)); words.push(0xf90003fe|(lr<<10));
        let slot_index=|id:usize| if wide{slots-1-id}else{id};
        let load_offset=|slot:usize,r:u32| (if wide {0xf94003e0}else{0xb94003e0})|((slot as u32)<<10)|r;
        let load=|id:usize,r:u32| load_offset(slot_index(id),r);
        let store=|id:usize,r:u32| (if wide {0xf90003e0}else{0xb90003e0})|((slot_index(id) as u32)<<10)|r;
        let mut labels=std::collections::HashMap::new();let mut branches=Vec::new();
        let mut types=std::collections::HashMap::new();
        for op in &p.operations {
            let ty=|id:&usize| types.get(id).copied().unwrap_or(Type::I32);
            let result=match op {Op::StaticAddress{id,..}|Op::StaticBytes{id,..}|Op::GetCmdLine{id,..}=>Some((*id,Type::Usize)),Op::FileWrite{id,..}|Op::FsRemove{id,..}|Op::FsMkdir{id,..}=>Some((*id,Type::Bool)),Op::FileRead{id,..}|Op::GetEnv{id,..}|Op::StdinRead{id,..}=>Some((*id,Type::Isize)),Op::ExecCmd{id,..}=>Some((*id,Type::I32)),Op::SysCallOp{id,..}=>Some((*id,Type::I64)),Op::FnAddr{id,..}=>Some((*id,Type::Usize)),Op::ClockNs{id}=>Some((*id,Type::U64)),Op::HeapAlloc{id,..}=>Some((*id,Type::Usize)),Op::IndirectLoad{id,ty,..}=>Some((*id,*ty)),Op::Address{id,..}=>Some((*id,Type::Usize)),Op::Cast{id,to,..}=>Some((*id,*to)),Op::Parameter{id,index}=>Some((*id,p.params[*index])),Op::UnsignedConstant{id,ty,..}=>Some((*id,*ty)),Op::Constant64{id,..}=>Some((*id,Type::I64)),Op::Constant{id,..}=>Some((*id,Type::I32)),Op::Copy{id,value}|Op::UnaryNeg{id,value}=>Some((*id,ty(value))),Op::Binary{id,lhs,..}=>Some((*id,ty(lhs))),Op::Compare{id,..}=>Some((*id,Type::Bool)),Op::IndexedLoad{id,base,..}=>Some((*id,ty(base))),Op::Call{id:Some(id),name,..}=>Some((*id,module.procedures.iter().find(|p|p.name==*name).ok_or("unknown callee")?.result)),_=>None};
            let sf=match op {Op::UnaryNeg{value,..}=>ty(value),Op::Binary{lhs,..}|Op::Compare{lhs,..}=>ty(lhs),_=>Type::I32};
            let bits=match sf{Type::I8|Type::U8=>8,Type::I16|Type::U16=>16,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64=>64,_=>32};
            let unsigned=matches!(sf,Type::U8|Type::U16|Type::U32|Type::U64|Type::Usize);
            let sf=if matches!(sf,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64) {0x80000000}else{0};
            match op {
            Op::UnsignedConstant{id,value,ty}=>{let w=matches!(ty,Type::Isize|Type::U64|Type::Usize|Type::F64);for i in 0..if w {4}else{2} {words.push((if i==0 {0x52800009}else{0x72800009})|(if w {0x80000000}else{0})|(i<<21)|((((value>>(i*16))&65535) as u32)<<5));}normalize_narrow(&mut words,*ty);words.push(store(*id,9));},
            Op::Parameter{id,index}=>{if *index>=8 {let off=frame+(*index-8)*8;let scale=if wide{8}else{4};if off/scale>4095{return Err("ARM64 incoming argument offset too large".into());}words.push((if wide{0xf94003e9}else{0xb94003e9})|(((off/scale) as u32)<<10));words.push(store(*id,9));}else if wide && !matches!(p.params[*index],Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64) {words.push(0x0b0003e9|((*index as u32)<<16));words.push(store(*id,9));}else{words.push(store(*id,*index as u32));}},
            Op::Constant64{id,value}=>{let v=*value as u64;for i in 0..4 {words.push((if i==0 {0xd2800009}else{0xf2800009})|(i<<21)|((((v>>(i*16))&65535) as u32)<<5));}words.push(store(*id,9));},
            Op::Constant{id,value}=>{let v=*value as u32;words.push(0x52800009|((v&65535)<<5));if v>>16!=0 {words.push(0x72a00009|((v>>16)<<5));}words.push(store(*id,9));},
            Op::Cast{id,value,from,to,raw}=>{words.push(load(*value,9));if !raw && (matches!(from,Type::F32|Type::F64)||matches!(to,Type::F32|Type::F64)){float_cast(&mut words,*from,*to)?;}else if matches!(from,Type::I8|Type::I16|Type::I32) && matches!(to,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64){words.push(0x93407d29);}else if matches!(from,Type::I8|Type::I16|Type::U8|Type::U16|Type::I32|Type::U32)||matches!(to,Type::I32|Type::U32){words.push(0x0b0903e9);}normalize_narrow(&mut words,*to);words.push(store(*id,9));},
            Op::Copy{id,value}=>{words.push(load(*value,9));words.push(store(*id,9));},
            Op::UnaryNeg{id,value}=>{words.push(load(*value,9));if matches!(ty(value),Type::F32|Type::F64){let b=if ty(value)==Type::F64{0x80400000}else{0};words.extend([0x1e270120|b,0x1e214000|(b&0x00400000),0x1e260009|b]);}else{words.push(0x4b0903e9|sf);}normalize_narrow(&mut words,ty(value));words.push(store(*id,9));},
            Op::Binary{id,operator,lhs,rhs}=>{words.push(load(*lhs,9));words.push(load(*rhs,10));if matches!(ty(lhs),Type::F32|Type::F64){let b=if ty(lhs)==Type::F64{0x80400000}else{0};let op=match operator{'+'=>0x1e212800,'-'=>0x1e213800,'*'=>0x1e210800,'/'=>0x1e211800,_=>return Err("unsupported float operator".into())};words.extend([0x1e270120|b,0x1e270141|b,op|(b&0x00400000),0x1e260009|b]);}else{let instruction=match operator {'<'|'>'=>{words.push(0x5280000b|(bits<<5));words.extend([0x6b0b015f|sf,0x54000043,0xd4200000]);if *operator=='<'{0x1aca2129}else if unsigned{0x1aca2529}else{0x1aca2929}},'&'=>0x0a0a0129,'|'=>0x2a0a0129,'^'=>0x4a0a0129,'+'=>0x0b0a0129,'-'=>0x4b0a0129,'*'=>0x1b0a7d29,'/'|'%'=>{if !unsigned && bits<32{let min=if bits==8{0xffffff80u32}else{0xffff8000u32};words.extend([0x5280000b|((min&65535)<<5),0x72bfffeb,0x6b0b013f,0x540000c1,0x529fffeb,0x72bfffeb,0x6b0b015f,0x54000041,0xd4200000]);}if unsigned {words.extend([0x3500004a|sf,0xd4200000]);if *operator=='%' {words.push(0x1aca092b|sf);0x1b0aa569}else{0x1aca0929}}else if sf!=0 {words.extend([0xb500004a,0xd4200000,0xd2f0000b,0xeb0b013f,0x54000101,0xd29fffeb,0xf2bfffeb,0xf2dfffeb,0xf2ffffeb,0xeb0b015f,0x54000041,0xd4200000]); /* skip overflow check when lhs != MIN */  if *operator=='%' {words.push(0x9aca0d2b);0x1b0aa569}else{0x1aca0d29}}else{words.extend([0x3500004a,0xd4200000,0x5280000b,0x72b0000b,0x6b0b013f,0x540000c1,0x529fffeb,0x72bfffeb,0x6b0b015f,0x54000041,0xd4200000]); if *operator=='%' {words.push(0x1aca0d2b);0x1b0aa569} else {0x1aca0d29}}},_=>return Err(format!("unsupported ARM64 operator {operator}"))};words.push(instruction|sf);}normalize_narrow(&mut words,ty(lhs));words.push(store(*id,9));},
            Op::Compare{id,operator,lhs,rhs}=>{words.push(load(*lhs,9));words.push(load(*rhs,10));let cond=if matches!(ty(lhs),Type::F32|Type::F64){let b=if ty(lhs)==Type::F64{0x80400000}else{0};words.extend([0x1e270120|b,0x1e270141|b,0x1e212000|(b&0x00400000)]);match operator.as_str(){"=="=>0,"!="=>1,"<"=>4,"<="=>9,">"=>12,">="=>10,_=>return Err("unsupported float comparison".into())}}else{words.push(0x6b0a013f|sf);match operator.as_str(){"=="=>0,"!="=>1,"<"=>if unsigned{3}else{11},"<="=>if unsigned{9}else{13},">"=>if unsigned{8}else{12},">="=>if unsigned{2}else{10},_=>return Err("unsupported comparison".into())}};words.extend([0x52800009,0x54000040|(cond^1),0x52800029]);words.push(store(*id,9));},
            Op::IndexedLoad{id,base,len,index}=>{
                indexed_address(&mut words,*base,*len,*index,slots,wide,ty(index)==Type::Usize)?;
                words.push(if wide {0xf9400169}else{0xb9400169}); // LDR W9, [X11]
                words.push(store(*id,9));
            },
            Op::IndexedStore{base,len,index,value}=>{
                indexed_address(&mut words,*base,*len,*index,slots,wide,ty(index)==Type::Usize)?;
                words.push(load(*value,9));
                words.push(if wide {0xf9000169}else{0xb9000169}); // STR W9, [X11]
            },
            Op::BranchFalse{value,label}=>{words.push(load(*value,9));branches.push((words.len(),*label,true));words.push(0x34000009);},
            Op::Jump{label}=>{branches.push((words.len(),*label,false));words.push(0x14000000);},
            Op::Label{label}=>{labels.insert(*label,words.len());},
            Op::HeapAlloc{id,size}=>{
                // AArch64 Linux mmap: x0..x5 arguments, x8 syscall 222.
                words.push(0xd2800000);words.push(if let Some(n)=size{load(*n,1)}else{0xd2820001});words.extend([0xd2800062,0xd2800443,0xd29fffe4,0xf2bfffe4,0xf2dfffe4,0xf2ffffe4,0xd2800005,0xd2801bc8,0xd4000001,0xeb1f001f,0x54000045,0xd4200000]);words.push(store(*id,0));
            }
            Op::HeapFree{pointer,size}=>{words.push(load(*pointer,0));words.push(if let Some(n)=size{load(*n,1)}else{0xd2820001});words.extend([0xd2801ae8,0xd4000001,0xb4000040,0xd4200000]);}
            Op::IndirectLoad{id,pointer,ty}=>{words.push(load(*pointer,11));words.push(if matches!(ty,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64){0xf9400169}else if matches!(ty,Type::I8|Type::U8|Type::Bool){0x39400169}else if matches!(ty,Type::I16|Type::U16){0x79400169}else{0xb9400169});normalize_narrow(&mut words,*ty);words.push(store(*id,9));},
            Op::HeapStore{pointer,value,ty}=>{words.push(load(*pointer,11));words.push(load(*value,9));words.push(match ty{Type::I8|Type::U8|Type::Bool=>0x39000169,Type::I16|Type::U16=>0x79000169,Type::I64|Type::U64|Type::Isize|Type::Usize|Type::F64=>0xf9000169,_=>0xb9000169});},
            Op::StaticAddress{id,words:data,align}=>{while (words.len()*4+8)%align!=0{words.push(0xd503201f);}words.push(0x10000049);words.push(0x14000000|(1+2*data.len()) as u32);for value in data{words.push(*value as u32);words.push((*value>>32) as u32);}words.push(store(*id,9));},
            Op::StaticBytes{id,bytes}=>{
                if bytes.is_empty() {
                    words.push(0xd2800009); // MOVZ X9, #0
                } else {
                    let word_count=(bytes.len()+3)/4;
                    words.push(0x10000049); // ADR X9, +8
                    words.push(0x14000000 | (1+word_count) as u32);
                    for chunk in bytes.chunks(4) {
                        let mut b=[0u8;4];
                        b[..chunk.len()].copy_from_slice(chunk);
                        words.push(u32::from_le_bytes(b));
                    }
                }
                words.push(store(*id,9));
            },
            Op::Address{id,base}=>{words.push(0x910003e9|((slot_index(*base) as u32*8)<<10));words.push(store(*id,9));},
            Op::ReturnStore{pointer,offset,value}=>{words.push(load(*pointer,11));words.push(load(*value,9));words.push(0x9100016b|((*offset as u32*8)<<10));words.push(0xf9000169);},
            Op::Call{id,name,args}=>{let extra=(args.len().saturating_sub(8)*8+15)&!15;if extra>4080{return Err("ARM64 outgoing argument area too large".into());}if extra>0{words.push(0xd10003ff|((extra as u32)<<10));}let scale=if wide{8}else{4};for (i,a) in args.iter().enumerate().skip(8){let slot=slot_index(*a)+extra/scale;if slot>4095{return Err("ARM64 outgoing argument offset too large".into());}words.push(load_offset(slot,9));words.push(0xf90003e9|(((i-8) as u32)<<10));}for (i,a) in args.iter().take(8).enumerate(){let slot=slot_index(*a)+extra/scale;if slot>4095{return Err("ARM64 outgoing argument offset too large".into());}words.push(load_offset(slot,i as u32));}calls.push((words.len(),name.clone()));words.push(0x94000000);if extra>0{words.push(0x910003ff|((extra as u32)<<10));}if let Some(id)=id{if wide && result.is_some_and(|(_,t)|!matches!(t,Type::I64|Type::Isize|Type::U64|Type::Usize|Type::F64)){words.push(0x0b0003e0);}words.push(store(*id,0));}},
            Op::WriteBytes{fd,bytes}=>{
                if !bytes.is_empty() {
                    let word_count=(bytes.len()+3)/4;
                    words.push(0x10000041); // ADR X1, +8
                    words.push(0x14000000 | (1+word_count) as u32); // B +(4 + word_count*4)
                    for chunk in bytes.chunks(4) {
                        let mut b=[0u8;4];
                        b[..chunk.len()].copy_from_slice(chunk);
                        words.push(u32::from_le_bytes(b));
                    }
                    words.push(0xd2800000 | (u32::from(*fd)<<5)); // MOVZ X0, #fd
                    let len=bytes.len() as u64;
                    words.push(0xd2800002 | (((len & 0xffff) as u32)<<5)); // MOVZ X2, len_lo
                    if len>>16 != 0 { words.push(0xf2a00002 | ((((len>>16) & 0xffff) as u32)<<5)); }
                    words.extend([0xd2800808,0xd4000001]); // MOVZ X8, #64; SVC #0
                }
            },
            Op::WriteSlice{fd,ptr,len}=>{
                words.push(load(*ptr,1));
                words.push(load(*len,2));
                words.push(0xb4000082); // CBZ X2, +16
                words.push(0xd2800000 | (u32::from(*fd)<<5));
                words.extend([0xd2800808,0xd4000001]);
            },
            Op::WriteInt{fd,value,signed}=>{
                words.push(load(*value,9));
                words.extend([0xd10083ff,0x910083e1,0x910083ed,0xd280000e]);
                if *signed {
                    words.extend([0xeb1f013f,0x5400006a,0xd280002e,0xcb0903e9]);
                }
                words.extend([
                    0xd280014a,
                    0x9aca092b,
                    0x9b0aa56c,
                    0x9100c18c,
                    0xd1000421,
                    0x3900002c,
                    0x91000169,
                    0xeb1f013f,
                    0x54ffff21,
                ]);
                if *signed {
                    words.extend([0xeb1f01df,0x54000080,0xd1000421,0xd28005ac,0x3900002c]);
                }
                words.push(0xcb0101a2); // SUB X2, X13, X1
                words.push(0xd2800000 | (u32::from(*fd)<<5));
                words.extend([0xd2800808,0xd4000001,0x910083ff]);
            },
            Op::Exit{code}=>{
                words.push(load(*code,0));
                words.extend([0xd2800ba8,0xd4000001,0xd4200000]); // MOVZ X8, #93; SVC #0; BRK #0
            },
            Op::FileWrite{id,..}=>{
                words.push(0xd2800009); // sandboxed VM: return false
                words.push(store(*id,9));
            },
            Op::FileRead{id,..}=>{
                words.push(0x92800009); // MOVN X9, #0 (-1)
                words.push(store(*id,9));
            },
            Op::GetCmdLine{id,..}=>{
                words.push(0xd2800009); // MOVZ X9, #0
                words.push(store(*id,9));
            },
            Op::ClockNs{id}=>{
                words.push(0xd2800009); // MOVZ X9, #0 (sandboxed)
                words.push(store(*id,9));
            },
            Op::GetEnv{id,..}|Op::StdinRead{id,..}|Op::ExecCmd{id,..}|Op::SysCallOp{id,..}=>{
                words.push(0x92800009); // MOVN X9, #0 (-1)
                words.push(store(*id,9));
            },
            Op::FsRemove{id,..}|Op::FsMkdir{id,..}|Op::FnAddr{id,..}=>{
                words.push(0xd2800009); // MOVZ X9, #0 (false/0)
                words.push(store(*id,9));
            },
            Op::Return{value}=>{if let Some(v)=value {words.push(load(*v,0));}words.push(0xf94003fe|(lr<<10));words.push(0x910003ff|((frame as u32)<<10));words.push(0xd65f03c0);},
        } if let Some((id,t))=result {types.insert(id,t);} }
        for (at,label,conditional) in branches {let delta=*labels.get(&label).ok_or("missing ARM64 label")? as i64-at as i64;let bits=if conditional{19}else{26};if !(-(1i64<<(bits-1))..(1i64<<(bits-1))).contains(&delta){return Err("ARM64 branch out of range".into());}words[at]|=((delta as u32)&((1u32<<bits)-1))<<if conditional{5}else{0};}
        symbols.push((p.name.clone(),start as u64*4,(words.len()-start) as u64*4));
    }
    let mut relocations=Vec::new();
    for (at,name) in calls {let target=*addresses.get(&name).ok_or("unknown ARM64 callee")?;if object {relocations.push((at as u64*4,name));continue;} let delta=target as i64-at as i64;if !(-(1<<25)..(1<<25)).contains(&delta){return Err("ARM64 call out of range".into());}words[at]|=(delta as u32)&0x03ffffff;}
    Ok((words.into_iter().flat_map(u32::to_le_bytes).collect(),symbols,relocations))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn leaf_arithmetic() {
        for (source,expected) in [("fn main()->i32 {let a=6;let b=7;a*b}",42u32),("fn main()->i32 { -2147483648 }",0x80000000),("fn main()->i32 {let a=2147483647;a+1}",0x80000000),("fn main()->i32 {let a=9;let mut b=3;b=a-b;-b}",(-6i32) as u32)] {
            let code=compile(&crate::ir::compile_source(source).unwrap()).unwrap();
            assert_eq!(crate::arm64::Cpu::default().run(&code,100).unwrap(),expected as u64);
        }
    }
    #[test] fn rejects_unsupported() {for s in ["fn main(a:i32)->i32 {a}"] {assert!(compile(&crate::ir::compile_source(s).unwrap()).is_err());}}
    #[test] fn stack_calls() {
        let source="fn twice(x:i32)->i32 {x*2} fn nested(x:i32)->i32 {twice(x)+twice(x+1)} fn main()->i32 {nested(10)}";
        let code=compile(&crate::ir::compile_source(source).unwrap()).unwrap();let mut cpu=crate::arm64::Cpu::default();assert_eq!(cpu.run(&code,1000),Ok(42));assert_eq!(cpu.sp,65536);
        let source=format!("fn main()->i32 {{{}}}",(0..40).map(|_|"1").collect::<Vec<_>>().join("+"));let code=compile(&crate::ir::compile_source(&source).unwrap()).unwrap();assert_eq!(crate::arm64::Cpu::default().run(&code,1000),Ok(40));
    }
    #[test] fn control_flow_and_division(){for (s,v) in [("fn main()->i32 {let mut i=0;let mut sum=0;while i<10 {i=i+1;if i==3 {continue;} if i>6 {break;} sum=sum+i;} sum}",18),("fn main()->i32 {if -2147483648<2147483647 {42} else {0}}",42),("fn main()->i32 {-17/5}",-3),("fn main()->i32 {-17%5}",-2),("fn main()->i32 {17%5}",2),("fn main()->i32 {if 4>=4 && 3!=2 {42} else {0}}",42)]{let code=compile(&crate::ir::compile_source(s).unwrap()).unwrap();assert_eq!(crate::arm64::Cpu::default().run(&code,10000).unwrap() as i32,v,"{s}");}for s in ["fn main()->i32 {1/0}","fn main()->i32 {-2147483648 / -1}"]{let code=compile(&crate::ir::compile_source(s).unwrap()).unwrap();assert!(crate::arm64::Cpu::default().run(&code,1000).is_err());}}
    #[test] fn dynamic_arrays(){
        for (s,v) in [("fn main()->i32 {let a=[10,20,30];let i=1;a[i]}",20),("fn main()->i32 {let mut a=[10,20,30];let i=2;a[i]=42;a[2]}",42),("fn main()->i32 {let mut a=[1,2,3];let mut i=0;while i<3 {a[i]=a[i]*2;i=i+1;} a[0]+a[1]+a[2]}",12)] {
            let code=compile(&crate::ir::compile_source(s).unwrap()).unwrap();assert_eq!(crate::arm64::Cpu::default().run(&code,10000),Ok(v),"{s}");
        }
        for i in [-1,3,2147483647] {for body in ["a[i]","a[i]=42;0"] {let s=format!("fn main()->i32 {{let mut a=[1,2,3];let i={i};{body}}}");let code=compile(&crate::ir::compile_source(&s).unwrap()).unwrap();assert!(crate::arm64::Cpu::default().run(&code,1000).unwrap_err().contains("trap"));}}
    }
    #[test] fn known_encoding() {let code=compile(&crate::ir::compile_source("fn main()->i32 {let a=6;let b=7;a*b}").unwrap()).unwrap(); assert_eq!(code,[0xc1,0,0x80,0x52,0xe2,0,0x80,0x52,0x23,0x7c,0x02,0x1b,0xe0,0x03,0x03,0x0b,0xc0,0x03,0x5f,0xd6]);}
}

#[cfg(test)]
#[test]
fn arm_elf_object() {
    let m=crate::ir::compile_source("fn twice(x:i32)->i32 {x*2} fn answer()->i32 {twice(21)}").unwrap();
    let b=object(&m).unwrap();
    assert_eq!(&b[..4],b"\x7fELF");
    assert_eq!(u16::from_le_bytes(b[16..18].try_into().unwrap()),1);
    assert_eq!(u16::from_le_bytes(b[18..20].try_into().unwrap()),183);
    let sh=u64::from_le_bytes(b[40..48].try_into().unwrap()) as usize;
    let rela=sh+2*64;
    let off=u64::from_le_bytes(b[rela+24..rela+32].try_into().unwrap()) as usize;
    assert_eq!(u64::from_le_bytes(b[rela+32..rela+40].try_into().unwrap()),24);
    assert_eq!(u64::from_le_bytes(b[off+8..off+16].try_into().unwrap()),(2u64<<32)|283);
    assert_eq!(&b[off+16..off+24],&[0;8]);
}

#[test]
fn arm_elf_executable() {
    for (s,expected) in [("fn main()->i32 {298}",42),("fn main()->i32 {-1}",255),("fn twice(x:i32)->i32 {x*2} fn main()->i32 {twice(21)}",42)] {
        let b=executable(&crate::ir::compile_source(s).unwrap()).unwrap();
        assert_eq!(crate::arm64::Cpu::default().run_elf(&b,1000),Ok(expected));
        let mut bad=b.clone();bad[18]=62;assert!(crate::arm64::Cpu::default().run_elf(&bad,1000).is_err());
        assert!(crate::arm64::Cpu::default().run_elf(&b[..100],1000).is_err());
        let mut bad=b.clone();bad[4100..4104].copy_from_slice(&0xd2800008u32.to_le_bytes());assert!(crate::arm64::Cpu::default().run_elf(&bad,1000).is_err());
    }
}

#[test]
fn wide_division_traps_and_arithmetic() {
 for (expr,expected) in [("-17i64%5i64",-2i64),("-17i64/5i64",-3),("4294967296i64*3i64",12884901888),("-9223372036854775808i64/2i64",-4611686018427387904)] {
 let m=crate::ir::compile_source(&format!("fn main()->i32{{if {expr}=={expected}i64 {{42}}else{{0}}}}")).unwrap();
 assert_eq!(crate::arm64::Cpu::default().run(&compile(&m).unwrap(),1000),Ok(42),"{expr}");
 }
 for expr in ["1i64/0i64","-9223372036854775808i64 / -1i64","-9223372036854775808i64 % -1i64"] {
 let m=crate::ir::compile_source(&format!("fn main()->i32{{let x={expr};0}}")).unwrap();assert!(crate::arm64::Cpu::default().run(&compile(&m).unwrap(),1000).unwrap_err().contains("trap"),"{expr}");
 }
}

#[test]
fn unsigned_division_traps_and_elf() {
    for ty in ["u32","u64"] {
        for op in ["/","%"] {
            let m=crate::ir::compile_source(&format!("fn main()->i32{{let x=1{ty}{op}0{ty};0}}")).unwrap();
            assert!(crate::arm64::Cpu::default().run(&compile(&m).unwrap(),1000).unwrap_err().contains("trap"));
        }
    }
    let m=crate::ir::compile_source("fn f(x:u64,y:u32)->u64{x/3u64} fn main()->i32{if f(18446744073709551615u64,7u32)==6148914691236517205u64{42}else{0}}").unwrap();
    assert_eq!(crate::arm64::Cpu::default().run_elf(&executable(&m).unwrap(),1000),Ok(42));
}

fn normalize_narrow(words:&mut Vec<u32>,t:Type){let op=match t{Type::I8=>0x13001d29,Type::I16=>0x13003d29,Type::U8=>0x53001d29,Type::U16=>0x53003d29,_=>return};words.push(op);}

fn float_cast(w:&mut Vec<u32>,from:Type,to:Type)->Result<(),String>{
    use Type::*;if from==to{return Ok(());}let ff=matches!(from,F32|F64);let tf=matches!(to,F32|F64);
    let f=if from==F64{0x400000}else{0};let t=if to==F64{0x400000}else{0};
    if ff{w.push(0x1e270120|if from==F64{0x80400000}else{0});}
    if ff&&tf{w.push(if from==F32{0x1e22c000}else{0x1e624000});}
    else if tf{let wide=matches!(from,I64|Isize|U64|Usize);let unsigned=matches!(from,U8|U16|U32|U64|Usize);w.push(0x1e220120|t|if wide{0x80000000}else{0}|if unsigned{0x10000}else{0});}
    else{let wide=matches!(to,I64|Isize|U64|Usize);let unsigned=matches!(to,U8|U16|U32|U64|Usize);w.push(0x1e380009|f|if wide{0x80000000}else{0}|if unsigned{0x10000}else{0});
        // FCVT clamps to 32/64 bits; clamp narrower destinations before normalization.
        let bounds=match to{I8=>Some((-128i32,127i32)),I16=>Some((-32768,32767)),U8=>Some((0,255)),U16=>Some((0,65535)),_=>None};
        if let Some((lo,hi))=bounds{for (v,cond) in [(lo,if unsigned{2}else{10}),(hi,if unsigned{9}else{13})]{let v=v as u32;w.extend([0x5280000a|((v&65535)<<5),0x72a0000a|((v>>16)<<5),0x6b0a013f,0x54000040|cond,0x0b0a03e9]);}}return Ok(());
    }
    w.push(0x1e260009|if to==F64{0x80400000}else{0});Ok(())
}
