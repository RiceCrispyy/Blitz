//! Zero-dependency WebAssembly 1.0 (`wasm32`) binary backend and built-in
//! MVP bytecode verifier/interpreter for Blitz IR.
//!
//! Emits standards-compliant `.wasm` modules (Type, Function, Memory, Global,
//! Export, Code, Data sections) supporting integers (8/16/32/64-bit signed &
//! unsigned), floats (`f32`/`f64`), arbitrary CFG control flow (`br_table`
//! structured dispatcher), direct calls, static data, shadow-stack arrays &
//! aggregate return buffers, and linear-memory heap allocation.

use crate::ir::{Module, Op, Procedure, Type};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValType {
    I32 = 0x7f,
    I64 = 0x7e,
    F32 = 0x7d,
    F64 = 0x7c,
}

fn wasm_type(t: Type) -> Option<ValType> {
    match t {
        Type::Unit => None,
        Type::I8 | Type::U8 | Type::I16 | Type::U16 | Type::I32 | Type::U32 | Type::Bool => Some(ValType::I32),
        Type::I64 | Type::U64 | Type::Isize | Type::Usize => Some(ValType::I64),
        Type::F32 => Some(ValType::F32),
        Type::F64 => Some(ValType::F64),
    }
}

fn is_unsigned(t: Type) -> bool {
    matches!(t, Type::U8 | Type::U16 | Type::U32 | Type::U64 | Type::Usize | Type::Bool)
}

fn is_64(t: Type) -> bool {
    matches!(t, Type::I64 | Type::U64 | Type::Isize | Type::Usize)
}

fn leb_u32(out: &mut Vec<u8>, mut v: u32) {
    loop {
        let mut byte = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 { byte |= 0x80; }
        out.push(byte);
        if v == 0 { break; }
    }
}

fn leb_i32(out: &mut Vec<u8>, mut v: i32) {
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        let done = (v == 0 && (byte & 0x40) == 0) || (v == -1 && (byte & 0x40) != 0);
        out.push(if done { byte } else { byte | 0x80 });
        if done { break; }
    }
}

fn leb_i64(out: &mut Vec<u8>, mut v: i64) {
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        let done = (v == 0 && (byte & 0x40) == 0) || (v == -1 && (byte & 0x40) != 0);
        out.push(if done { byte } else { byte | 0x80 });
        if done { break; }
    }
}

fn emit_section(out: &mut Vec<u8>, id: u8, payload: &[u8]) {
    out.push(id);
    leb_u32(out, payload.len() as u32);
    out.extend_from_slice(payload);
}

fn collect_pinned(ops: &[Op]) -> HashSet<usize> {
    let mut pinned = HashSet::new();
    for (idx, op) in ops.iter().enumerate() {
        match op {
            Op::Address { base, .. } => {
                pinned.insert(*base);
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
                let start = base.saturating_sub(len.saturating_sub(1));
                for s in start..=*base { pinned.insert(s); }
            }
            _ => {}
        }
    }
    pinned
}

fn infer_types(p: &Procedure, sigs: &HashMap<&str, Type>) -> HashMap<usize, Type> {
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
                if let Some(&t) = sigs.get(name.as_str()) { types.insert(*id, t); }
            }
            _ => {}
        }
    }
    types
}

/// Compile a Blitz IR module into a valid WebAssembly 1.0 (`.wasm`) binary.
pub fn compile_module(module: &Module) -> Result<Vec<u8>, String> {
    compile_module_inner(module, false)
}

/// Compile a Blitz IR module into a WASI (`wasm32-wasip1`) binary importing
/// `wasi_snapshot_preview1::{fd_write, proc_exit}` and exporting `_start` and `memory`.
pub fn compile_wasi_module(module: &Module) -> Result<Vec<u8>, String> {
    compile_module_inner(module, true)
}

fn compile_module_inner(module: &Module, wasi: bool) -> Result<Vec<u8>, String> {
    if module.procedures.is_empty() {
        return Err("wasm backend requires at least one procedure".into());
    }
    if !module.externs.is_empty() {
        return Err("wasm backend does not support native C extern functions yet".into());
    }
    if wasi && !module.procedures.iter().any(|p| p.name == "main") {
        return Err("wasi module requires a main function".into());
    }

    let import_count: u32 = if wasi { 4 } else { 0 };
    let sigs: HashMap<&str, Type> = module.procedures.iter().map(|p| (p.name.as_str(), p.result)).collect();
    let fn_indices: HashMap<&str, u32> = module
        .procedures
        .iter()
        .enumerate()
        .map(|(i, p)| (p.name.as_str(), import_count + i as u32))
        .collect();

    // Linear memory layout:
    //   0x0010..0x0080  WASI iovec + int-to-decimal scratch buffer
    //   0x0100..        Static data segment (StaticBytes & StaticAddress)
    //   0x40000         Shadow stack pointer $sp (grows downward)
    //   0x40000         Heap bump allocator $hp (grows upward)
    const DATA_BASE: u32 = 0x0100;
    const STACK_AND_HEAP_BASE: i32 = 0x40000;
    let mut static_data: Vec<u8> = Vec::new();

    // Helper: append static bytes with alignment and return linear memory address.
    let mut alloc_static = |bytes: &[u8], align: usize| -> u32 {
        let a = align.max(1);
        while (DATA_BASE as usize + static_data.len()) % a != 0 {
            static_data.push(0);
        }
        let addr = DATA_BASE + static_data.len() as u32;
        static_data.extend_from_slice(bytes);
        addr
    };

    // 1. Type Section
    let extra_types = if wasi { 5 } else { 0 }; // fd_write, proc_exit, clock_time_get, random_get, _start
    let mut type_sec = Vec::new();
    leb_u32(&mut type_sec, (module.procedures.len() + extra_types) as u32);
    if wasi {
        // Type 0: fd_write(i32, i32, i32, i32) -> i32
        type_sec.extend_from_slice(&[0x60, 4, 0x7f, 0x7f, 0x7f, 0x7f, 1, 0x7f]);
        // Type 1: proc_exit(i32) -> ()
        type_sec.extend_from_slice(&[0x60, 1, 0x7f, 0]);
        // Type 2: clock_time_get(i32, i64, i32) -> i32
        type_sec.extend_from_slice(&[0x60, 3, 0x7f, 0x7e, 0x7f, 1, 0x7f]);
        // Type 3: random_get(i32, i32) -> i32
        type_sec.extend_from_slice(&[0x60, 2, 0x7f, 0x7f, 1, 0x7f]);
    }
    for p in &module.procedures {
        type_sec.push(0x60); // func
        let params: Vec<ValType> = p.params.iter().filter_map(|&t| wasm_type(t)).collect();
        leb_u32(&mut type_sec, params.len() as u32);
        for vt in params { type_sec.push(vt as u8); }
        if let Some(rt) = wasm_type(p.result) {
            leb_u32(&mut type_sec, 1);
            type_sec.push(rt as u8);
        } else {
            leb_u32(&mut type_sec, 0);
        }
    }
    let start_type_idx = import_count + module.procedures.len() as u32;
    if wasi {
        // Type for _start() -> ()
        type_sec.extend_from_slice(&[0x60, 0, 0]);
    }

    // 2. Import Section (WASI only)
    let mut import_sec = Vec::new();
    if wasi {
        leb_u32(&mut import_sec, 4);
        for (fname, tidx) in [("fd_write", 0u32), ("proc_exit", 1u32), ("clock_time_get", 2u32), ("random_get", 3u32)] {
            let mname = b"wasi_snapshot_preview1";
            leb_u32(&mut import_sec, mname.len() as u32);
            import_sec.extend_from_slice(mname);
            leb_u32(&mut import_sec, fname.len() as u32);
            import_sec.extend_from_slice(fname.as_bytes());
            import_sec.push(0x00); // func import
            leb_u32(&mut import_sec, tidx);
        }
    }

    // 3. Function Section
    let mut func_sec = Vec::new();
    let total_defined_funcs = module.procedures.len() + usize::from(wasi);
    leb_u32(&mut func_sec, total_defined_funcs as u32);
    for i in 0..module.procedures.len() {
        leb_u32(&mut func_sec, import_count + i as u32);
    }
    if wasi {
        leb_u32(&mut func_sec, start_type_idx);
    }

    // 4. Memory Section (1 memory: min 16 pages = 1 MiB)
    let mut mem_sec = Vec::new();
    leb_u32(&mut mem_sec, 1);
    mem_sec.push(0x00); // limits: min only
    leb_u32(&mut mem_sec, 16);

    // 5. Global Section:
    //    Global 0: mut i32 ($sp = 0x40000)
    //    Global 1: mut i32 ($hp = 0x40000)
    let mut global_sec = Vec::new();
    leb_u32(&mut global_sec, 2);
    for init in [STACK_AND_HEAP_BASE, STACK_AND_HEAP_BASE] {
        global_sec.push(ValType::I32 as u8);
        global_sec.push(0x01); // mutable
        global_sec.push(0x41); // i32.const
        leb_i32(&mut global_sec, init);
        global_sec.push(0x0b); // end
    }

    // 6. Export Section: export "memory", optional "_start", + all procedures
    let mut export_sec = Vec::new();
    leb_u32(&mut export_sec, (1 + usize::from(wasi) + module.procedures.len()) as u32);
    leb_u32(&mut export_sec, 6);
    export_sec.extend_from_slice(b"memory");
    export_sec.push(0x02); // memory
    leb_u32(&mut export_sec, 0);
    if wasi {
        leb_u32(&mut export_sec, 6);
        export_sec.extend_from_slice(b"_start");
        export_sec.push(0x00); // func
        leb_u32(&mut export_sec, start_type_idx);
    }
    for (i, p) in module.procedures.iter().enumerate() {
        leb_u32(&mut export_sec, p.name.len() as u32);
        export_sec.extend_from_slice(p.name.as_bytes());
        export_sec.push(0x00); // func
        leb_u32(&mut export_sec, import_count + i as u32);
    }

    // 7. Code Section
    let mut code_sec = Vec::new();
    leb_u32(&mut code_sec, total_defined_funcs as u32);
    for p in &module.procedures {
        let body = compile_procedure(p, &sigs, &fn_indices, &mut alloc_static, wasi)?;
        leb_u32(&mut code_sec, body.len() as u32);
        code_sec.extend_from_slice(&body);
    }
    if wasi {
        let main_idx = fn_indices["main"];
        let main_ret = sigs["main"];
        let mut sbody = vec![0u8]; // 0 local decls
        sbody.push(0x10); leb_u32(&mut sbody, main_idx); // call main
        match wasm_type(main_ret) {
            Some(ValType::I32) => {}
            Some(ValType::I64) => sbody.push(0xa7), // i32.wrap_i64
            Some(ValType::F32 | ValType::F64) => { sbody.push(0x1a); sbody.push(0x41); leb_i32(&mut sbody, 0); }
            None => { sbody.push(0x41); leb_i32(&mut sbody, 0); }
        }
        sbody.push(0x10); leb_u32(&mut sbody, 1); // call proc_exit(code)
        sbody.push(0x0b); // end
        leb_u32(&mut code_sec, sbody.len() as u32);
        code_sec.extend_from_slice(&sbody);
    }

    // 8. Data Section (if any static data)
    let mut data_sec = Vec::new();
    if !static_data.is_empty() {
        leb_u32(&mut data_sec, 1);
        data_sec.push(0x00); // active segment, memory 0
        data_sec.push(0x41); // i32.const DATA_BASE
        leb_i32(&mut data_sec, DATA_BASE as i32);
        data_sec.push(0x0b); // end
        leb_u32(&mut data_sec, static_data.len() as u32);
        data_sec.extend_from_slice(&static_data);
    }

    // Assemble .wasm module
    let mut out = vec![0x00, b'a', b's', b'm', 0x01, 0x00, 0x00, 0x00];
    emit_section(&mut out, 1, &type_sec);
    if wasi {
        emit_section(&mut out, 2, &import_sec);
    }
    emit_section(&mut out, 3, &func_sec);
    emit_section(&mut out, 5, &mem_sec);
    emit_section(&mut out, 6, &global_sec);
    emit_section(&mut out, 7, &export_sec);
    emit_section(&mut out, 10, &code_sec);
    if !data_sec.is_empty() {
        emit_section(&mut out, 11, &data_sec);
    }
    Ok(out)
}

fn compile_procedure<F>(
    p: &Procedure,
    sigs: &HashMap<&str, Type>,
    fn_indices: &HashMap<&str, u32>,
    alloc_static: &mut F,
    wasi: bool,
) -> Result<Vec<u8>, String>
where
    F: FnMut(&[u8], usize) -> u32,
{
    let val_types = infer_types(p, sigs);
    let pinned = collect_pinned(&p.operations);
    let has_shadow = !pinned.is_empty();

    let max_id = val_types.keys().copied().max().unwrap_or(0);
    let frame_bytes: i32 = if has_shadow {
        (((max_id + 1) * 8 + 15) & !15) as i32
    } else {
        0
    };

    // Parameter locals are 0..param_count.
    let param_count = p.params.iter().filter(|&&t| wasm_type(t).is_some()).count() as u32;

    // Assign local indices to every non-pinned value ID (and special locals: $pc, $fp, $tmp32, $tmp64).
    let mut local_types: Vec<ValType> = Vec::new();
    let mut alloc_local = |vt: ValType| -> u32 {
        let idx = param_count + local_types.len() as u32;
        local_types.push(vt);
        idx
    };

    let mut id_local: HashMap<usize, u32> = HashMap::new();
    let mut ids: Vec<usize> = val_types.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        if !pinned.contains(&id) {
            if let Some(vt) = wasm_type(val_types[&id]) {
                id_local.insert(id, alloc_local(vt));
            }
        }
    }
    let fp_local = if has_shadow { Some(alloc_local(ValType::I32)) } else { None };
    let tmp32_a = alloc_local(ValType::I32);
    let tmp32_b = alloc_local(ValType::I32);
    let tmp64_a = alloc_local(ValType::I64);
    let tmp64_b = alloc_local(ValType::I64);

    // Split operations into basic blocks.
    struct Block<'a> {
        ops: Vec<&'a Op>,
    }
    let mut blocks: Vec<Block> = vec![Block { ops: Vec::new() }];
    let mut label_to_block: HashMap<usize, u32> = HashMap::new();
    for op in &p.operations {
        if let Op::Label { label } = op {
            if !blocks.last().unwrap().ops.is_empty() {
                blocks.push(Block { ops: Vec::new() });
            }
            label_to_block.insert(*label, (blocks.len() - 1) as u32);
        } else {
            blocks.last_mut().unwrap().ops.push(op);
            if matches!(op, Op::Jump { .. } | Op::BranchFalse { .. } | Op::Return { .. } | Op::Exit { .. }) {
                blocks.push(Block { ops: Vec::new() });
            }
        }
    }
    // Remove trailing empty block if unreachable.
    while blocks.len() > 1 && blocks.last().unwrap().ops.is_empty() {
        let last_idx = (blocks.len() - 1) as u32;
        if label_to_block.values().any(|&b| b == last_idx) {
            break;
        }
        blocks.pop();
    }

    let use_dispatch = blocks.len() > 1;
    let pc_local = if use_dispatch { Some(alloc_local(ValType::I32)) } else { None };

    let mut code = Vec::<u8>::new();

    // Shadow stack prologue: $fp = $sp - frame_bytes; $sp = $fp
    if let Some(fp) = fp_local {
        code.push(0x23); leb_u32(&mut code, 0); // global.get $sp
        code.push(0x41); leb_i32(&mut code, frame_bytes);
        code.push(0x6b); // i32.sub
        code.push(0x22); leb_u32(&mut code, fp); // local.tee $fp
        code.push(0x24); leb_u32(&mut code, 0);  // global.set $sp
    }

    // Slot offset in shadow frame: reverse-ID order matches Blitz IR `[base, base-1, ...]`.
    let slot_offset = |id: usize| -> u32 {
        ((max_id - id) * 8) as u32
    };

    let emit_get = |code: &mut Vec<u8>, id: usize| -> Result<(), String> {
        let t = *val_types.get(&id).ok_or_else(|| format!("wasm: unknown value type for id {id}"))?;
        let vt = wasm_type(t).ok_or("wasm: cannot load unit value")?;
        if let Some(&loc) = id_local.get(&id) {
            code.push(0x20); leb_u32(code, loc); // local.get
        } else {
            let fp = fp_local.ok_or("wasm: missing shadow frame")?;
            code.push(0x20); leb_u32(code, fp);
            match vt {
                ValType::I32 => { code.push(0x28); leb_u32(code, 2); leb_u32(code, slot_offset(id)); } // i32.load
                ValType::I64 => { code.push(0x29); leb_u32(code, 3); leb_u32(code, slot_offset(id)); } // i64.load
                ValType::F32 => { code.push(0x2a); leb_u32(code, 2); leb_u32(code, slot_offset(id)); } // f32.load
                ValType::F64 => { code.push(0x2b); leb_u32(code, 3); leb_u32(code, slot_offset(id)); } // f64.load
            }
        }
        Ok(())
    };

    let emit_set = |code: &mut Vec<u8>, id: usize| -> Result<(), String> {
        let t = *val_types.get(&id).ok_or_else(|| format!("wasm: unknown dest type for id {id}"))?;
        let vt = wasm_type(t).ok_or("wasm: cannot store unit value")?;
        // Mask/sign-extend narrow integer types so semantics match x86-64/ARM64.
        match t {
            Type::I8 => { code.push(0x41); leb_i32(code, 24); code.push(0x74); code.push(0x41); leb_i32(code, 24); code.push(0x75); }
            Type::U8 => { code.push(0x41); leb_i32(code, 0xff); code.push(0x71); }
            Type::I16 => { code.push(0x41); leb_i32(code, 16); code.push(0x74); code.push(0x41); leb_i32(code, 16); code.push(0x75); }
            Type::U16 => { code.push(0x41); leb_i32(code, 0xffff); code.push(0x71); }
            _ => {}
        }
        if let Some(&loc) = id_local.get(&id) {
            code.push(0x21); leb_u32(code, loc); // local.set
        } else {
            // Stack currently has [val]; we need [addr, val] for store -> save val in tmp!
            let fp = fp_local.ok_or("wasm: missing shadow frame")?;
            match vt {
                ValType::I32 => {
                    code.push(0x21); leb_u32(code, tmp32_a);
                    code.push(0x20); leb_u32(code, fp);
                    code.push(0x20); leb_u32(code, tmp32_a);
                    code.push(0x36); leb_u32(code, 2); leb_u32(code, slot_offset(id)); // i32.store
                }
                ValType::I64 => {
                    code.push(0x21); leb_u32(code, tmp64_a);
                    code.push(0x20); leb_u32(code, fp);
                    code.push(0x20); leb_u32(code, tmp64_a);
                    code.push(0x37); leb_u32(code, 3); leb_u32(code, slot_offset(id)); // i64.store
                }
                ValType::F32 => {
                    code.push(0xbc); // i32.reinterpret_f32
                    code.push(0x21); leb_u32(code, tmp32_a);
                    code.push(0x20); leb_u32(code, fp);
                    code.push(0x20); leb_u32(code, tmp32_a);
                    code.push(0x36); leb_u32(code, 2); leb_u32(code, slot_offset(id));
                }
                ValType::F64 => {
                    code.push(0xbd); // i64.reinterpret_f64
                    code.push(0x21); leb_u32(code, tmp64_a);
                    code.push(0x20); leb_u32(code, fp);
                    code.push(0x20); leb_u32(code, tmp64_a);
                    code.push(0x37); leb_u32(code, 3); leb_u32(code, slot_offset(id));
                }
            }
        }
        Ok(())
    };

    let emit_epilogue = |code: &mut Vec<u8>| {
        if let Some(fp) = fp_local {
            code.push(0x20); leb_u32(code, fp);
            code.push(0x41); leb_i32(code, frame_bytes);
            code.push(0x6a); // i32.add
            code.push(0x24); leb_u32(code, 0); // global.set $sp
        }
    };

    let num_blocks = blocks.len();
    if use_dispatch {
        let pc = pc_local.unwrap();
        code.push(0x41); leb_i32(&mut code, 0);
        code.push(0x21); leb_u32(&mut code, pc); // $pc = 0
        code.push(0x03); code.push(0x40); // loop $dispatch
        for _ in 0..num_blocks {
            code.push(0x02); code.push(0x40); // block $b_i
        }
        code.push(0x20); leb_u32(&mut code, pc); // local.get $pc
        code.push(0x0e); // br_table
        leb_u32(&mut code, num_blocks as u32);
        for i in 0..num_blocks {
            leb_u32(&mut code, i as u32);
        }
        leb_u32(&mut code, 0); // default
    }

    for (bi, block) in blocks.iter().enumerate() {
        if use_dispatch {
            code.push(0x0b); // end $b_bi
        }
        let dispatch_depth = (num_blocks - 1 - bi) as u32;
        let mut terminated = false;

        for op in &block.ops {
            match op {
                Op::Parameter { id, index } => {
                    // Map param index to Wasm parameter local index (skipping Unit params).
                    let wasm_param = p.params[..*index].iter().filter(|&&t| wasm_type(t).is_some()).count() as u32;
                    code.push(0x20); leb_u32(&mut code, wasm_param);
                    emit_set(&mut code, *id)?;
                }
                Op::Constant { id, value } => {
                    code.push(0x41); leb_i32(&mut code, *value);
                    emit_set(&mut code, *id)?;
                }
                Op::Constant64 { id, value } => {
                    code.push(0x42); leb_i64(&mut code, *value);
                    emit_set(&mut code, *id)?;
                }
                Op::UnsignedConstant { id, value, ty } => {
                    match wasm_type(*ty) {
                        Some(ValType::I32) => { code.push(0x41); leb_i32(&mut code, *value as i32); }
                        Some(ValType::I64) => { code.push(0x42); leb_i64(&mut code, *value as i64); }
                        Some(ValType::F32) => { code.push(0x43); code.extend_from_slice(&(*value as u32).to_le_bytes()); }
                        Some(ValType::F64) => { code.push(0x44); code.extend_from_slice(&value.to_le_bytes()); }
                        None => continue,
                    }
                    emit_set(&mut code, *id)?;
                }
                Op::Copy { id, value } => {
                    emit_get(&mut code, *value)?;
                    emit_set(&mut code, *id)?;
                }
                Op::UnaryNeg { id, value } => {
                    let t = val_types[value];
                    match t {
                        Type::F32 => { emit_get(&mut code, *value)?; code.push(0x8c); }
                        Type::F64 => { emit_get(&mut code, *value)?; code.push(0x9a); }
                        _ if is_64(t) => {
                            code.push(0x42); leb_i64(&mut code, 0);
                            emit_get(&mut code, *value)?;
                            code.push(0x7d); // i64.sub
                        }
                        _ => {
                            code.push(0x41); leb_i32(&mut code, 0);
                            emit_get(&mut code, *value)?;
                            code.push(0x6b); // i32.sub
                        }
                    }
                    emit_set(&mut code, *id)?;
                }
                Op::Binary { id, operator, lhs, rhs } => {
                    let t = val_types[lhs];
                    emit_get(&mut code, *lhs)?;
                    emit_get(&mut code, *rhs)?;
                    match t {
                        Type::F32 => {
                            code.push(match operator { '+' => 0x92, '-' => 0x93, '*' => 0x94, '/' => 0x95, _ => return Err("unsupported f32 op".into()) });
                        }
                        Type::F64 => {
                            code.push(match operator { '+' => 0xa0, '-' => 0xa1, '*' => 0xa2, '/' => 0xa3, _ => return Err("unsupported f64 op".into()) });
                        }
                        _ if is_64(t) => {
                            let u = is_unsigned(t);
                            code.push(match operator {
                                '+' => 0x7c, '-' => 0x7d, '*' => 0x7e,
                                '/' => if u { 0x80 } else { 0x7f },
                                '%' => if u { 0x82 } else { 0x81 },
                                '&' => 0x83, '|' => 0x84, '^' => 0x85,
                                '<' => 0x86,
                                '>' => if u { 0x88 } else { 0x87 },
                                _ => return Err(format!("wasm unsupported op '{operator}'")),
                            });
                        }
                        _ => {
                            let u = is_unsigned(t);
                            code.push(match operator {
                                '+' => 0x6a, '-' => 0x6b, '*' => 0x6c,
                                '/' => if u { 0x6e } else { 0x6d },
                                '%' => if u { 0x70 } else { 0x6f },
                                '&' => 0x71, '|' => 0x72, '^' => 0x73,
                                '<' => 0x74,
                                '>' => if u { 0x76 } else { 0x75 },
                                _ => return Err(format!("wasm unsupported op '{operator}'")),
                            });
                        }
                    }
                    emit_set(&mut code, *id)?;
                }
                Op::Compare { id, operator, lhs, rhs } => {
                    let t = val_types[lhs];
                    emit_get(&mut code, *lhs)?;
                    emit_get(&mut code, *rhs)?;
                    let op_byte = match t {
                        Type::F32 => match operator.as_str() {
                            "==" => 0x5b, "!=" => 0x5c, "<" => 0x5d, ">" => 0x5e, "<=" => 0x5f, ">=" => 0x60,
                            _ => return Err("wasm invalid compare".into()),
                        },
                        Type::F64 => match operator.as_str() {
                            "==" => 0x61, "!=" => 0x62, "<" => 0x63, ">" => 0x64, "<=" => 0x65, ">=" => 0x66,
                            _ => return Err("wasm invalid compare".into()),
                        },
                        _ if is_64(t) => {
                            let u = is_unsigned(t);
                            match operator.as_str() {
                                "==" => 0x51, "!=" => 0x52,
                                "<" => if u { 0x54 } else { 0x53 },
                                ">" => if u { 0x56 } else { 0x55 },
                                "<=" => if u { 0x58 } else { 0x57 },
                                ">=" => if u { 0x5a } else { 0x59 },
                                _ => return Err("wasm invalid compare".into()),
                            }
                        }
                        _ => {
                            let u = is_unsigned(t);
                            match operator.as_str() {
                                "==" => 0x46, "!=" => 0x47,
                                "<" => if u { 0x49 } else { 0x48 },
                                ">" => if u { 0x4b } else { 0x4a },
                                "<=" => if u { 0x4d } else { 0x4c },
                                ">=" => if u { 0x4f } else { 0x4e },
                                _ => return Err("wasm invalid compare".into()),
                            }
                        }
                    };
                    code.push(op_byte);
                    emit_set(&mut code, *id)?;
                }
                Op::Cast { id, value, from, to, raw } => {
                    emit_get(&mut code, *value)?;
                    let fv = wasm_type(*from).ok_or("wasm cast from unit")?;
                    let tv = wasm_type(*to).ok_or("wasm cast to unit")?;
                    if *raw {
                        match (fv, tv) {
                            (ValType::I64, ValType::I32) => code.push(0xa7), // i32.wrap_i64
                            (ValType::I32, ValType::I64) => code.push(0xad), // i64.extend_i32_u
                            (ValType::I64, ValType::F64) => code.push(0xbf), // f64.reinterpret_i64
                            (ValType::F64, ValType::I64) => code.push(0xbd), // i64.reinterpret_f64
                            (ValType::I64, ValType::F32) => { code.push(0xa7); code.push(0xbe); } // wrap + f32.reinterpret_i32
                            (ValType::F32, ValType::I64) => { code.push(0xbc); code.push(0xad); }
                            (ValType::I32, ValType::F32) => code.push(0xbe),
                            (ValType::F32, ValType::I32) => code.push(0xbc),
                            _ => {}
                        }
                    } else {
                        match (fv, tv) {
                            (ValType::I32, ValType::I64) => code.push(if is_unsigned(*from) { 0xad } else { 0xac }),
                            (ValType::I64, ValType::I32) => code.push(0xa7),
                            (ValType::I32, ValType::F32) => code.push(if is_unsigned(*from) { 0xb3 } else { 0xb2 }),
                            (ValType::I32, ValType::F64) => code.push(if is_unsigned(*from) { 0xb8 } else { 0xb7 }),
                            (ValType::I64, ValType::F32) => code.push(if is_unsigned(*from) { 0xb5 } else { 0xb4 }),
                            (ValType::I64, ValType::F64) => code.push(if is_unsigned(*from) { 0xba } else { 0xb9 }),
                            (ValType::F32, ValType::F64) => code.push(0xbb),
                            (ValType::F64, ValType::F32) => code.push(0xb6),
                            (ValType::F32, ValType::I32) => code.push(if is_unsigned(*to) { 0xa9 } else { 0xa8 }),
                            (ValType::F64, ValType::I32) => code.push(if is_unsigned(*to) { 0xab } else { 0xaa }),
                            (ValType::F32, ValType::I64) => code.push(if is_unsigned(*to) { 0xaf } else { 0xae }),
                            (ValType::F64, ValType::I64) => code.push(if is_unsigned(*to) { 0xb1 } else { 0xb0 }),
                            _ => {}
                        }
                    }
                    emit_set(&mut code, *id)?;
                }
                Op::Address { id, base } => {
                    let fp = fp_local.ok_or("wasm: Address without shadow frame")?;
                    code.push(0x20); leb_u32(&mut code, fp);
                    code.push(0x41); leb_i32(&mut code, slot_offset(*base) as i32);
                    code.push(0x6a); // i32.add
                    code.push(0xad); // i64.extend_i32_u
                    emit_set(&mut code, *id)?;
                }
                Op::StaticBytes { id, bytes } => {
                    let addr = alloc_static(bytes, 1);
                    code.push(0x42); leb_i64(&mut code, addr as i64);
                    emit_set(&mut code, *id)?;
                }
                Op::StaticAddress { id, words, align } => {
                    let mut raw = Vec::with_capacity(words.len() * 8);
                    for w in words { raw.extend_from_slice(&w.to_le_bytes()); }
                    let addr = alloc_static(&raw, *align);
                    code.push(0x42); leb_i64(&mut code, addr as i64);
                    emit_set(&mut code, *id)?;
                }
                Op::HeapAlloc { id, size } => {
                    // Bump-allocate from global $hp, aligned to 16 bytes.
                    code.push(0x23); leb_u32(&mut code, 1); // global.get $hp -> tmp32_a (result ptr)
                    code.push(0x22); leb_u32(&mut code, tmp32_a);
                    if let Some(sz) = size {
                        emit_get(&mut code, *sz)?;
                        code.push(0xa7); // i32.wrap_i64
                        code.push(0x41); leb_i32(&mut code, 15);
                        code.push(0x6a); // + 15
                        code.push(0x41); leb_i32(&mut code, !15i32);
                        code.push(0x71); // & !15
                    } else {
                        code.push(0x41); leb_i32(&mut code, 4096);
                    }
                    code.push(0x6a); // new_hp = old_hp + aligned_size
                    code.push(0x24); leb_u32(&mut code, 1); // global.set $hp
                    code.push(0x20); leb_u32(&mut code, tmp32_a);
                    code.push(0xad); // i64.extend_i32_u
                    emit_set(&mut code, *id)?;
                }
                Op::HeapFree { .. } => {
                    // Bump allocator no-op on free.
                }
                Op::IndirectLoad { id, pointer, ty } => {
                    emit_get(&mut code, *pointer)?;
                    code.push(0xa7); // i32.wrap_i64
                    match ty {
                        Type::I8 | Type::U8 | Type::Bool => { code.push(0x2d); leb_u32(&mut code, 0); leb_u32(&mut code, 0); } // i32.load8_u
                        Type::I16 | Type::U16 => { code.push(0x2f); leb_u32(&mut code, 1); leb_u32(&mut code, 0); } // i32.load16_u
                        Type::I32 | Type::U32 => { code.push(0x28); leb_u32(&mut code, 2); leb_u32(&mut code, 0); } // i32.load
                        Type::I64 | Type::U64 | Type::Isize | Type::Usize => { code.push(0x29); leb_u32(&mut code, 3); leb_u32(&mut code, 0); } // i64.load
                        Type::F32 => { code.push(0x2a); leb_u32(&mut code, 2); leb_u32(&mut code, 0); }
                        Type::F64 => { code.push(0x2b); leb_u32(&mut code, 3); leb_u32(&mut code, 0); }
                        Type::Unit => continue,
                    }
                    emit_set(&mut code, *id)?;
                }
                Op::HeapStore { pointer, value, ty } => {
                    emit_get(&mut code, *pointer)?;
                    code.push(0xa7); // i32.wrap_i64
                    emit_get(&mut code, *value)?;
                    match ty {
                        Type::I8 | Type::U8 | Type::Bool => { code.push(0x3a); leb_u32(&mut code, 0); leb_u32(&mut code, 0); } // i32.store8
                        Type::I16 | Type::U16 => { code.push(0x3b); leb_u32(&mut code, 1); leb_u32(&mut code, 0); } // i32.store16
                        Type::I32 | Type::U32 => { code.push(0x36); leb_u32(&mut code, 2); leb_u32(&mut code, 0); } // i32.store
                        Type::I64 | Type::U64 | Type::Isize | Type::Usize => { code.push(0x37); leb_u32(&mut code, 3); leb_u32(&mut code, 0); } // i64.store
                        Type::F32 => { code.push(0x38); leb_u32(&mut code, 2); leb_u32(&mut code, 0); }
                        Type::F64 => { code.push(0x39); leb_u32(&mut code, 3); leb_u32(&mut code, 0); }
                        Type::Unit => {}
                    }
                }
                Op::ReturnStore { pointer, offset, value } => {
                    let vt = val_types[value];
                    emit_get(&mut code, *pointer)?;
                    code.push(0xa7);
                    emit_get(&mut code, *value)?;
                    let byte_off = (*offset * 8) as u32;
                    match wasm_type(vt) {
                        Some(ValType::I32) => { code.push(0xad); code.push(0x37); leb_u32(&mut code, 3); leb_u32(&mut code, byte_off); }
                        Some(ValType::I64) => { code.push(0x37); leb_u32(&mut code, 3); leb_u32(&mut code, byte_off); }
                        Some(ValType::F32) => { code.push(0xbc); code.push(0xad); code.push(0x37); leb_u32(&mut code, 3); leb_u32(&mut code, byte_off); }
                        Some(ValType::F64) => { code.push(0x39); leb_u32(&mut code, 3); leb_u32(&mut code, byte_off); }
                        None => {}
                    }
                }
                Op::IndexedLoad { id, base, len, index } => {
                    let fp = fp_local.ok_or("wasm: IndexedLoad without shadow frame")?;
                    let idx_t = val_types[index];
                    emit_get(&mut code, *index)?;
                    if is_64(idx_t) { code.push(0xa7); }
                    code.push(0x22); leb_u32(&mut code, tmp32_b);
                    // Bounds check: if (u32)idx >= len { unreachable }
                    code.push(0x41); leb_i32(&mut code, *len as i32);
                    code.push(0x4f); // i32.ge_u
                    code.push(0x04); code.push(0x40); // if
                    code.push(0x00); // unreachable
                    code.push(0x0b); // end
                    // addr = $fp + slot_offset(base) + idx * 8
                    code.push(0x20); leb_u32(&mut code, fp);
                    code.push(0x20); leb_u32(&mut code, tmp32_b);
                    code.push(0x41); leb_i32(&mut code, 3);
                    code.push(0x74); // shl 3 (* 8)
                    code.push(0x6a); // add
                    match wasm_type(val_types[base]).ok_or("wasm unit array")? {
                        ValType::I32 => { code.push(0x28); leb_u32(&mut code, 2); leb_u32(&mut code, slot_offset(*base)); }
                        ValType::I64 => { code.push(0x29); leb_u32(&mut code, 3); leb_u32(&mut code, slot_offset(*base)); }
                        ValType::F32 => { code.push(0x2a); leb_u32(&mut code, 2); leb_u32(&mut code, slot_offset(*base)); }
                        ValType::F64 => { code.push(0x2b); leb_u32(&mut code, 3); leb_u32(&mut code, slot_offset(*base)); }
                    }
                    emit_set(&mut code, *id)?;
                }
                Op::IndexedStore { base, len, index, value } => {
                    let fp = fp_local.ok_or("wasm: IndexedStore without shadow frame")?;
                    let idx_t = val_types[index];
                    emit_get(&mut code, *index)?;
                    if is_64(idx_t) { code.push(0xa7); }
                    code.push(0x22); leb_u32(&mut code, tmp32_b);
                    code.push(0x41); leb_i32(&mut code, *len as i32);
                    code.push(0x4f); // i32.ge_u
                    code.push(0x04); code.push(0x40);
                    code.push(0x00);
                    code.push(0x0b);
                    code.push(0x20); leb_u32(&mut code, fp);
                    code.push(0x20); leb_u32(&mut code, tmp32_b);
                    code.push(0x41); leb_i32(&mut code, 3);
                    code.push(0x74);
                    code.push(0x6a);
                    emit_get(&mut code, *value)?;
                    match wasm_type(val_types[base]).ok_or("wasm unit array")? {
                        ValType::I32 => { code.push(0x36); leb_u32(&mut code, 2); leb_u32(&mut code, slot_offset(*base)); }
                        ValType::I64 => { code.push(0x37); leb_u32(&mut code, 3); leb_u32(&mut code, slot_offset(*base)); }
                        ValType::F32 => { code.push(0x38); leb_u32(&mut code, 2); leb_u32(&mut code, slot_offset(*base)); }
                        ValType::F64 => { code.push(0x39); leb_u32(&mut code, 3); leb_u32(&mut code, slot_offset(*base)); }
                    }
                }
                Op::Call { id, name, args } => {
                    let &callee_idx = fn_indices
                        .get(name.as_str())
                        .ok_or_else(|| format!("wasm: unknown callee '{name}'"))?;
                    for a in args {
                        emit_get(&mut code, *a)?;
                    }
                    code.push(0x10); leb_u32(&mut code, callee_idx); // call
                    if let Some(dst) = id {
                        if wasm_type(sigs[name.as_str()]).is_some() {
                            emit_set(&mut code, *dst)?;
                        }
                    } else if wasm_type(sigs[name.as_str()]).is_some() {
                        code.push(0x1a); // drop unused return value
                    }
                }
                Op::Jump { label } => {
                    let target = *label_to_block.get(label).ok_or("wasm: missing jump target")?;
                    code.push(0x41); leb_i32(&mut code, target as i32);
                    code.push(0x21); leb_u32(&mut code, pc_local.unwrap());
                    code.push(0x0c); leb_u32(&mut code, dispatch_depth); // br $dispatch
                    terminated = true;
                }
                Op::BranchFalse { value, label } => {
                    let target = *label_to_block.get(label).ok_or("wasm: missing branch target")?;
                    let fallthrough = (bi + 1) as i32;
                    emit_get(&mut code, *value)?;
                    code.push(0x45); // i32.eqz
                    code.push(0x04); code.push(0x40); // if (value == 0)
                    code.push(0x41); leb_i32(&mut code, target as i32);
                    code.push(0x21); leb_u32(&mut code, pc_local.unwrap());
                    code.push(0x05); // else
                    code.push(0x41); leb_i32(&mut code, fallthrough);
                    code.push(0x21); leb_u32(&mut code, pc_local.unwrap());
                    code.push(0x0b); // end
                    code.push(0x0c); leb_u32(&mut code, dispatch_depth); // br $dispatch
                    terminated = true;
                }
                Op::Return { value } => {
                    if let Some(v) = value {
                        if wasm_type(p.result).is_some() {
                            emit_get(&mut code, *v)?;
                        }
                    }
                    emit_epilogue(&mut code);
                    code.push(0x0f); // return
                    terminated = true;
                }
                Op::Exit { code: exit_val } => {
                    if wasi {
                        emit_get(&mut code, *exit_val)?;
                        if is_64(val_types[exit_val]) { code.push(0xa7); }
                        code.push(0x10); leb_u32(&mut code, 1); // call proc_exit
                    }
                    emit_epilogue(&mut code);
                    code.push(0x00); // unreachable trap
                    terminated = true;
                }
                Op::WriteBytes { fd, bytes } => {
                    if wasi && !bytes.is_empty() {
                        let addr = alloc_static(bytes, 1);
                        code.push(0x41); leb_i32(&mut code, 16);
                        code.push(0x41); leb_i32(&mut code, addr as i32);
                        code.push(0x36); leb_u32(&mut code, 2); leb_u32(&mut code, 0);
                        code.push(0x41); leb_i32(&mut code, 20);
                        code.push(0x41); leb_i32(&mut code, bytes.len() as i32);
                        code.push(0x36); leb_u32(&mut code, 2); leb_u32(&mut code, 0);
                        code.push(0x41); leb_i32(&mut code, i32::from(*fd));
                        code.push(0x41); leb_i32(&mut code, 16);
                        code.push(0x41); leb_i32(&mut code, 1);
                        code.push(0x41); leb_i32(&mut code, 24);
                        code.push(0x10); leb_u32(&mut code, 0); // fd_write
                        code.push(0x1a); // drop errno
                    }
                }
                Op::WriteSlice { fd, ptr, len } => {
                    if wasi {
                        code.push(0x41); leb_i32(&mut code, 16);
                        emit_get(&mut code, *ptr)?;
                        code.push(0xa7); // i32.wrap_i64
                        code.push(0x36); leb_u32(&mut code, 2); leb_u32(&mut code, 0);
                        code.push(0x41); leb_i32(&mut code, 20);
                        emit_get(&mut code, *len)?;
                        code.push(0xa7);
                        code.push(0x36); leb_u32(&mut code, 2); leb_u32(&mut code, 0);
                        code.push(0x41); leb_i32(&mut code, i32::from(*fd));
                        code.push(0x41); leb_i32(&mut code, 16);
                        code.push(0x41); leb_i32(&mut code, 1);
                        code.push(0x41); leb_i32(&mut code, 24);
                        code.push(0x10); leb_u32(&mut code, 0); // fd_write
                        code.push(0x1a);
                    }
                }
                Op::WriteInt { fd, value, signed } => {
                    if wasi {
                        emit_get(&mut code, *value)?;
                        if !is_64(val_types[value]) {
                            code.push(if *signed { 0xac } else { 0xad });
                        }
                        code.push(0x21); leb_u32(&mut code, tmp64_a);
                        code.push(0x41); leb_i32(&mut code, 0);
                        code.push(0x21); leb_u32(&mut code, tmp32_b); // is_neg = 0
                        if *signed {
                            code.push(0x20); leb_u32(&mut code, tmp64_a);
                            code.push(0x42); leb_i64(&mut code, 0);
                            code.push(0x53); // i64.lt_s
                            code.push(0x04); code.push(0x40); // if
                            code.push(0x41); leb_i32(&mut code, 1);
                            code.push(0x21); leb_u32(&mut code, tmp32_b);
                            code.push(0x42); leb_i64(&mut code, 0);
                            code.push(0x20); leb_u32(&mut code, tmp64_a);
                            code.push(0x7d); // i64.sub
                            code.push(0x21); leb_u32(&mut code, tmp64_a);
                            code.push(0x0b); // end
                        }
                        code.push(0x41); leb_i32(&mut code, 128);
                        code.push(0x21); leb_u32(&mut code, tmp32_a); // pos = 128
                        code.push(0x20); leb_u32(&mut code, tmp64_a);
                        code.push(0x42); leb_i64(&mut code, 0);
                        code.push(0x51); // i64.eq
                        code.push(0x04); code.push(0x40); // if n == 0
                        code.push(0x20); leb_u32(&mut code, tmp32_a);
                        code.push(0x41); leb_i32(&mut code, 1);
                        code.push(0x6b); // pos - 1
                        code.push(0x22); leb_u32(&mut code, tmp32_a);
                        code.push(0x41); leb_i32(&mut code, b'0' as i32);
                        code.push(0x3a); leb_u32(&mut code, 0); leb_u32(&mut code, 0);
                        code.push(0x05); // else
                        code.push(0x03); code.push(0x40); // loop
                        code.push(0x20); leb_u32(&mut code, tmp32_a);
                        code.push(0x41); leb_i32(&mut code, 1);
                        code.push(0x6b);
                        code.push(0x22); leb_u32(&mut code, tmp32_a);
                        code.push(0x20); leb_u32(&mut code, tmp64_a);
                        code.push(0x42); leb_i64(&mut code, 10);
                        code.push(0x82); // i64.rem_u
                        code.push(0xa7); // i32.wrap_i64
                        code.push(0x41); leb_i32(&mut code, b'0' as i32);
                        code.push(0x6a); // + '0'
                        code.push(0x3a); leb_u32(&mut code, 0); leb_u32(&mut code, 0);
                        code.push(0x20); leb_u32(&mut code, tmp64_a);
                        code.push(0x42); leb_i64(&mut code, 10);
                        code.push(0x80); // i64.div_u
                        code.push(0x22); leb_u32(&mut code, tmp64_a);
                        code.push(0x42); leb_i64(&mut code, 0);
                        code.push(0x52); // i64.ne
                        code.push(0x0d); leb_u32(&mut code, 0); // br_if loop
                        code.push(0x0b); // end loop
                        code.push(0x0b); // end if
                        if *signed {
                            code.push(0x20); leb_u32(&mut code, tmp32_b);
                            code.push(0x04); code.push(0x40);
                            code.push(0x20); leb_u32(&mut code, tmp32_a);
                            code.push(0x41); leb_i32(&mut code, 1);
                            code.push(0x6b);
                            code.push(0x22); leb_u32(&mut code, tmp32_a);
                            code.push(0x41); leb_i32(&mut code, b'-' as i32);
                            code.push(0x3a); leb_u32(&mut code, 0); leb_u32(&mut code, 0);
                            code.push(0x0b);
                        }
                        // iovec { pos, 128 - pos } at 0x0010
                        code.push(0x41); leb_i32(&mut code, 16);
                        code.push(0x20); leb_u32(&mut code, tmp32_a);
                        code.push(0x36); leb_u32(&mut code, 2); leb_u32(&mut code, 0);
                        code.push(0x41); leb_i32(&mut code, 20);
                        code.push(0x41); leb_i32(&mut code, 128);
                        code.push(0x20); leb_u32(&mut code, tmp32_a);
                        code.push(0x6b);
                        code.push(0x36); leb_u32(&mut code, 2); leb_u32(&mut code, 0);
                        code.push(0x41); leb_i32(&mut code, i32::from(*fd));
                        code.push(0x41); leb_i32(&mut code, 16);
                        code.push(0x41); leb_i32(&mut code, 1);
                        code.push(0x41); leb_i32(&mut code, 24);
                        code.push(0x10); leb_u32(&mut code, 0); // fd_write
                        code.push(0x1a);
                    }
                }
                Op::FileWrite { id, .. } => {
                    code.push(0x41); leb_i32(&mut code, 0);
                    emit_set(&mut code, *id)?;
                }
                Op::FileRead { id, .. } => {
                    code.push(0x42); leb_i64(&mut code, -1);
                    emit_set(&mut code, *id)?;
                }
                Op::GetCmdLine { id, .. } => {
                    code.push(0x42); leb_i64(&mut code, 0);
                    emit_set(&mut code, *id)?;
                }
                Op::ClockNs { id } => {
                    if wasi {
                        // clock_time_get(clock_id=1 MONOTONIC, precision=0, ret_ptr=32) -> drop errno; i64.load(32)
                        code.push(0x41); leb_i32(&mut code, 1);
                        code.push(0x42); leb_i64(&mut code, 0);
                        code.push(0x41); leb_i32(&mut code, 32);
                        code.push(0x10); leb_u32(&mut code, 2); // clock_time_get
                        code.push(0x1a);
                        code.push(0x41); leb_i32(&mut code, 32);
                        code.push(0x29); leb_u32(&mut code, 3); leb_u32(&mut code, 0); // i64.load
                    } else {
                        code.push(0x42); leb_i64(&mut code, 0);
                    }
                    emit_set(&mut code, *id)?;
                }
                Op::GetEnv { id, .. } | Op::StdinRead { id, .. } => {
                    code.push(0x42); leb_i64(&mut code, -1);
                    emit_set(&mut code, *id)?;
                }
                Op::FsRemove { id, .. } | Op::FsMkdir { id, .. } => {
                    code.push(0x41); leb_i32(&mut code, 0);
                    emit_set(&mut code, *id)?;
                }
                Op::ExecCmd { id, .. } => {
                    code.push(0x41); leb_i32(&mut code, -1);
                    emit_set(&mut code, *id)?;
                }
                Op::SysCallOp { id, kind, .. } => {
                    if wasi && *kind == 40 {
                        // clock_time_get(clock_id=0 REALTIME, precision=0, ret_ptr=32) -> ns / 1_000_000
                        code.push(0x41); leb_i32(&mut code, 0);
                        code.push(0x42); leb_i64(&mut code, 0);
                        code.push(0x41); leb_i32(&mut code, 32);
                        code.push(0x10); leb_u32(&mut code, 2); // clock_time_get
                        code.push(0x1a);
                        code.push(0x41); leb_i32(&mut code, 32);
                        code.push(0x29); leb_u32(&mut code, 3); leb_u32(&mut code, 0);
                        code.push(0x42); leb_i64(&mut code, 1_000_000);
                        code.push(0x80); // i64.div_u
                    } else if wasi && *kind == 41 {
                        // random_get(buf=32, len=8) -> i64.load(32)
                        code.push(0x41); leb_i32(&mut code, 32);
                        code.push(0x41); leb_i32(&mut code, 8);
                        code.push(0x10); leb_u32(&mut code, 3); // random_get
                        code.push(0x1a);
                        code.push(0x41); leb_i32(&mut code, 32);
                        code.push(0x29); leb_u32(&mut code, 3); leb_u32(&mut code, 0);
                    } else {
                        code.push(0x42); leb_i64(&mut code, -1);
                    }
                    emit_set(&mut code, *id)?;
                }
                Op::FnAddr { id, .. } => {
                    code.push(0x42); leb_i64(&mut code, 0);
                    emit_set(&mut code, *id)?;
                }
                Op::Label { .. } => {}
            }
        }

        if use_dispatch && !terminated {
            let next = (bi + 1) as i32;
            code.push(0x41); leb_i32(&mut code, next);
            code.push(0x21); leb_u32(&mut code, pc_local.unwrap());
            code.push(0x0c); leb_u32(&mut code, dispatch_depth);
        }
    }

    if use_dispatch {
        code.push(0x0b); // end loop
        if wasm_type(p.result).is_some() {
            code.push(0x00); // unreachable to satisfy result stack type
        }
    }
    code.push(0x0b); // end function

    // Pack local declarations (grouped by consecutive identical ValTypes).
    let mut local_decls: Vec<(u32, ValType)> = Vec::new();
    for vt in local_types {
        if let Some(last) = local_decls.last_mut() {
            if last.1 == vt {
                last.0 += 1;
                continue;
            }
        }
        local_decls.push((1, vt));
    }
    let mut body = Vec::new();
    leb_u32(&mut body, local_decls.len() as u32);
    for (cnt, vt) in local_decls {
        leb_u32(&mut body, cnt);
        body.push(vt as u8);
    }
    body.extend_from_slice(&code);
    let _ = (tmp64_b,);
    Ok(body)
}

// ---------------------------------------------------------------------------
// Built-in WebAssembly 1.0 Binary Decoder & MVP Interpreter (zero deps)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WasmVal {
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}
impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self { Self { data, pos: 0 } }
    fn byte(&mut self) -> Result<u8, String> {
        let &b = self.data.get(self.pos).ok_or("wasm: unexpected EOF")?;
        self.pos += 1;
        Ok(b)
    }
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(n).ok_or("wasm: length overflow")?;
        let slice = self.data.get(self.pos..end).ok_or("wasm: unexpected EOF")?;
        self.pos = end;
        Ok(slice)
    }
    fn u32(&mut self) -> Result<u32, String> {
        let mut res = 0u32;
        let mut shift = 0u32;
        loop {
            let b = self.byte()?;
            res |= u32::from(b & 0x7f) << shift;
            if b & 0x80 == 0 { return Ok(res); }
            shift += 7;
            if shift >= 35 { return Err("wasm: invalid u32 LEB128".into()); }
        }
    }
    fn i32(&mut self) -> Result<i32, String> {
        let mut res = 0i32;
        let mut shift = 0u32;
        loop {
            let b = self.byte()?;
            res |= i32::from(b & 0x7f) << shift;
            shift += 7;
            if b & 0x80 == 0 {
                if shift < 32 && (b & 0x40) != 0 { res |= !0i32 << shift; }
                return Ok(res);
            }
            if shift >= 35 { return Err("wasm: invalid i32 LEB128".into()); }
        }
    }
    fn i64(&mut self) -> Result<i64, String> {
        let mut res = 0i64;
        let mut shift = 0u32;
        loop {
            let b = self.byte()?;
            res |= i64::from(b & 0x7f) << shift;
            shift += 7;
            if b & 0x80 == 0 {
                if shift < 64 && (b & 0x40) != 0 { res |= !0i64 << shift; }
                return Ok(res);
            }
            if shift >= 70 { return Err("wasm: invalid i64 LEB128".into()); }
        }
    }
    fn val_type(&mut self) -> Result<ValType, String> {
        match self.byte()? {
            0x7f => Ok(ValType::I32),
            0x7e => Ok(ValType::I64),
            0x7d => Ok(ValType::F32),
            0x7c => Ok(ValType::F64),
            b => Err(format!("wasm: unknown valtype 0x{b:02x}")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WasiResult {
    pub exit_code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

struct WasiState {
    imports: Vec<(String, String)>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    exited: Option<i32>,
}

struct ParsedFunc {
    params: Vec<ValType>,
    results: Vec<ValType>,
    locals: Vec<ValType>,
    code: Vec<u8>,
}

/// Decode, validate headers/sections, and execute an exported function in a
/// compiled `.wasm` binary inside Blitz's built-in MVP interpreter.
pub fn exec_wasm(wasm: &[u8], export: &str, args: &[WasmVal], max_steps: usize) -> Result<Option<WasmVal>, String> {
    let (res, _) = exec_wasm_inner(wasm, export, args, max_steps)?;
    Ok(res)
}

/// Execute a WASI (`wasm32-wasip1`) `.wasm` module via its `_start` entry point,
/// capturing stdout, stderr, and the exit code passed to `proc_exit`.
pub fn exec_wasi(wasm: &[u8], max_steps: usize) -> Result<WasiResult, String> {
    let (_, wasi) = exec_wasm_inner(wasm, "_start", &[], max_steps)?;
    Ok(WasiResult {
        exit_code: wasi.exited.unwrap_or(0),
        stdout: wasi.stdout,
        stderr: wasi.stderr,
    })
}

fn exec_wasm_inner(
    wasm: &[u8],
    export: &str,
    args: &[WasmVal],
    max_steps: usize,
) -> Result<(Option<WasmVal>, WasiState), String> {
    let mut r = Reader::new(wasm);
    if r.bytes(8)? != [0x00, b'a', b's', b'm', 0x01, 0x00, 0x00, 0x00] {
        return Err("wasm: invalid magic or version".into());
    }
    let mut types: Vec<(Vec<ValType>, Vec<ValType>)> = Vec::new();
    let mut imports: Vec<(String, String)> = Vec::new();
    let mut func_type_idxs: Vec<u32> = Vec::new();
    let mut memory: Vec<u8> = Vec::new();
    let mut globals: Vec<WasmVal> = Vec::new();
    let mut exports: HashMap<String, u32> = HashMap::new();
    let mut funcs: Vec<ParsedFunc> = Vec::new();

    while r.pos < wasm.len() {
        let sec_id = r.byte()?;
        let sec_len = r.u32()? as usize;
        let sec_bytes = r.bytes(sec_len)?;
        let mut sr = Reader::new(sec_bytes);
        match sec_id {
            1 => {
                let n = sr.u32()?;
                for _ in 0..n {
                    if sr.byte()? != 0x60 { return Err("wasm: expected 0x60 functype".into()); }
                    let np = sr.u32()?;
                    let mut ps = Vec::new();
                    for _ in 0..np { ps.push(sr.val_type()?); }
                    let nr = sr.u32()?;
                    let mut rs = Vec::new();
                    for _ in 0..nr { rs.push(sr.val_type()?); }
                    types.push((ps, rs));
                }
            }
            2 => {
                let n = sr.u32()?;
                for _ in 0..n {
                    let ml = sr.u32()? as usize;
                    let mname = std::str::from_utf8(sr.bytes(ml)?).map_err(|_| "wasm: invalid UTF-8 import module")?.to_string();
                    let fl = sr.u32()? as usize;
                    let fname = std::str::from_utf8(sr.bytes(fl)?).map_err(|_| "wasm: invalid UTF-8 import name")?.to_string();
                    let kind = sr.byte()?;
                    if kind == 0x00 {
                        let _tidx = sr.u32()?;
                        imports.push((mname, fname));
                    } else {
                        return Err(format!("wasm: unsupported import kind 0x{kind:02x}"));
                    }
                }
            }
            3 => {
                let n = sr.u32()?;
                for _ in 0..n { func_type_idxs.push(sr.u32()?); }
            }
            5 => {
                let n = sr.u32()?;
                if n > 0 {
                    let flags = sr.byte()?;
                    let min_pages = sr.u32()? as usize;
                    if flags & 1 != 0 { let _ = sr.u32()?; }
                    memory = vec![0u8; min_pages * 65536];
                }
            }
            6 => {
                let n = sr.u32()?;
                for _ in 0..n {
                    let _vt = sr.val_type()?;
                    let _mut = sr.byte()?;
                    let init_op = sr.byte()?;
                    let val = match init_op {
                        0x41 => WasmVal::I32(sr.i32()?),
                        0x42 => WasmVal::I64(sr.i64()?),
                        _ => return Err("wasm: unsupported global init".into()),
                    };
                    if sr.byte()? != 0x0b { return Err("wasm: expected end in global init".into()); }
                    globals.push(val);
                }
            }
            7 => {
                let n = sr.u32()?;
                for _ in 0..n {
                    let nl = sr.u32()? as usize;
                    let name = std::str::from_utf8(sr.bytes(nl)?).map_err(|_| "wasm: invalid UTF-8 export")?.to_string();
                    let kind = sr.byte()?;
                    let idx = sr.u32()?;
                    if kind == 0x00 { exports.insert(name, idx); }
                }
            }
            10 => {
                let n = sr.u32()?;
                for i in 0..n as usize {
                    let blen = sr.u32()? as usize;
                    let body = sr.bytes(blen)?;
                    let mut br = Reader::new(body);
                    let ng = br.u32()?;
                    let mut locals = Vec::new();
                    for _ in 0..ng {
                        let c = br.u32()?;
                        let vt = br.val_type()?;
                        for _ in 0..c { locals.push(vt); }
                    }
                    let (params, results) = types[func_type_idxs[i] as usize].clone();
                    funcs.push(ParsedFunc { params, results, locals, code: body[br.pos..].to_vec() });
                }
            }
            11 => {
                let n = sr.u32()?;
                for _ in 0..n {
                    let _mode = sr.byte()?;
                    if sr.byte()? != 0x41 { return Err("wasm: expected i32.const data offset".into()); }
                    let off = sr.i32()? as usize;
                    if sr.byte()? != 0x0b { return Err("wasm: expected end in data offset".into()); }
                    let dlen = sr.u32()? as usize;
                    let data = sr.bytes(dlen)?;
                    if off + dlen > memory.len() { return Err("wasm: data segment out of bounds".into()); }
                    memory[off..off + dlen].copy_from_slice(data);
                }
            }
            _ => {}
        }
    }

    let &entry = exports.get(export).ok_or_else(|| format!("wasm: export '{export}' not found"))?;
    let mut steps = 0usize;
    let mut wasi = WasiState { imports, stdout: Vec::new(), stderr: Vec::new(), exited: None };
    let val = exec_func(&funcs, entry as usize, args, &mut memory, &mut globals, &mut wasi, &mut steps, max_steps)?;
    Ok((val, wasi))
}

#[derive(Clone, Copy)]
struct LabelFrame {
    is_loop: bool,
    start_pc: usize,
    end_pc: usize,
}

fn find_matching_block(code: &[u8], start: usize) -> Result<(usize, Option<usize>), String> {
    let mut r = Reader::new(code);
    r.pos = start;
    let mut depth = 0usize;
    let mut else_pc = None;
    while r.pos < code.len() {
        let op = r.byte()?;
        match op {
            0x02 | 0x03 | 0x04 => { let _ = r.byte()?; depth += 1; }
            0x05 => { if depth == 0 { else_pc = Some(r.pos); } }
            0x0b => {
                if depth == 0 { return Ok((r.pos, else_pc)); }
                depth -= 1;
            }
            0x0c | 0x0d | 0x10 | 0x20..=0x24 => { let _ = r.u32()?; }
            0x0e => {
                let n = r.u32()?;
                for _ in 0..=n { let _ = r.u32()?; }
            }
            0x28..=0x3e => { let _ = r.u32()?; let _ = r.u32()?; }
            0x41 => { let _ = r.i32()?; }
            0x42 => { let _ = r.i64()?; }
            0x43 => { let _ = r.bytes(4)?; }
            0x44 => { let _ = r.bytes(8)?; }
            _ => {}
        }
    }
    Err("wasm: unterminated block".into())
}

fn exec_func(
    funcs: &[ParsedFunc],
    func_idx: usize,
    args: &[WasmVal],
    mem: &mut [u8],
    globals: &mut [WasmVal],
    wasi: &mut WasiState,
    steps: &mut usize,
    max_steps: usize,
) -> Result<Option<WasmVal>, String> {
    let import_count = wasi.imports.len();
    if func_idx < import_count {
        let (mod_name, fn_name) = wasi.imports[func_idx].clone();
        if mod_name == "wasi_snapshot_preview1" && fn_name == "fd_write" {
            let (Some(WasmVal::I32(fd)), Some(WasmVal::I32(iovs)), Some(WasmVal::I32(iovs_len)), Some(WasmVal::I32(nwritten))) =
                (args.first(), args.get(1), args.get(2), args.get(3)) else {
                return Err("wasi: invalid fd_write arguments".into());
            };
            let mut total = 0u32;
            for i in 0..((*iovs_len).max(0) as usize) {
                let off = (*iovs as u32 as usize) + i * 8;
                if off + 8 > mem.len() { return Err("wasi: iovec out of bounds".into()); }
                let ptr = u32::from_le_bytes(mem[off..off + 4].try_into().unwrap()) as usize;
                let len = u32::from_le_bytes(mem[off + 4..off + 8].try_into().unwrap()) as usize;
                if ptr + len > mem.len() { return Err("wasi: fd_write buffer out of bounds".into()); }
                let slice = &mem[ptr..ptr + len];
                if *fd == 1 { wasi.stdout.extend_from_slice(slice); }
                else if *fd == 2 { wasi.stderr.extend_from_slice(slice); }
                total = total.wrapping_add(len as u32);
            }
            let nw = *nwritten as u32 as usize;
            if nw + 4 <= mem.len() {
                mem[nw..nw + 4].copy_from_slice(&total.to_le_bytes());
            }
            return Ok(Some(WasmVal::I32(0)));
        }
        if mod_name == "wasi_snapshot_preview1" && fn_name == "proc_exit" {
            let code = match args.first() { Some(WasmVal::I32(c)) => *c, _ => 0 };
            wasi.exited = Some(code);
            return Ok(None);
        }
        if mod_name == "wasi_snapshot_preview1" && fn_name == "clock_time_get" {
            let (Some(WasmVal::I32(_clk)), _, Some(WasmVal::I32(ret_ptr))) =
                (args.first(), args.get(1), args.get(2)) else {
                return Err("wasi: invalid clock_time_get arguments".into());
            };
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as u64;
            let off = *ret_ptr as u32 as usize;
            if off + 8 > mem.len() { return Err("wasi: clock_time_get pointer out of bounds".into()); }
            mem[off..off + 8].copy_from_slice(&nanos.to_le_bytes());
            return Ok(Some(WasmVal::I32(0)));
        }
        if mod_name == "wasi_snapshot_preview1" && fn_name == "random_get" {
            let (Some(WasmVal::I32(buf_ptr)), Some(WasmVal::I32(buf_len))) =
                (args.first(), args.get(1)) else {
                return Err("wasi: invalid random_get arguments".into());
            };
            let off = *buf_ptr as u32 as usize;
            let len = *buf_len as u32 as usize;
            if off + len > mem.len() { return Err("wasi: random_get buffer out of bounds".into()); }
            let mut seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as u64
                ^ ((std::process::id() as u64) << 32)
                ^ (*steps as u64).wrapping_mul(0x9e3779b97f4a7c15);
            for b in &mut mem[off..off + len] {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                *b = (seed & 0xff) as u8;
            }
            return Ok(Some(WasmVal::I32(0)));
        }
        return Err(format!("wasm: unsupported host import '{mod_name}::{fn_name}'"));
    }
    let f = &funcs[func_idx - import_count];
    let mut locals = Vec::with_capacity(f.params.len() + f.locals.len());
    for &a in args { locals.push(a); }
    for &vt in &f.locals {
        locals.push(match vt {
            ValType::I32 => WasmVal::I32(0),
            ValType::I64 => WasmVal::I64(0),
            ValType::F32 => WasmVal::F32(0.0),
            ValType::F64 => WasmVal::F64(0.0),
        });
    }
    let mut stack: Vec<WasmVal> = Vec::new();
    let mut frames: Vec<LabelFrame> = Vec::new();
    let mut r = Reader::new(&f.code);

    let pop_i32 = |s: &mut Vec<WasmVal>| -> Result<i32, String> { match s.pop() { Some(WasmVal::I32(v)) => Ok(v), _ => Err("wasm: expected i32".into()) } };
    let pop_i64 = |s: &mut Vec<WasmVal>| -> Result<i64, String> { match s.pop() { Some(WasmVal::I64(v)) => Ok(v), _ => Err("wasm: expected i64".into()) } };
    let pop_f32 = |s: &mut Vec<WasmVal>| -> Result<f32, String> { match s.pop() { Some(WasmVal::F32(v)) => Ok(v), _ => Err("wasm: expected f32".into()) } };
    let pop_f64 = |s: &mut Vec<WasmVal>| -> Result<f64, String> { match s.pop() { Some(WasmVal::F64(v)) => Ok(v), _ => Err("wasm: expected f64".into()) } };

    while r.pos < f.code.len() {
        *steps += 1;
        if *steps > max_steps { return Err("wasm: step limit exceeded".into()); }
        let op = r.byte()?;
        match op {
            0x00 => return Err("wasm: unreachable trap".into()),
            0x01 => {}
            0x02 | 0x03 => {
                let _bt = r.byte()?;
                let start_pc = r.pos;
                let (end_pc, _) = find_matching_block(&f.code, start_pc)?;
                frames.push(LabelFrame { is_loop: op == 0x03, start_pc, end_pc });
            }
            0x04 => {
                let _bt = r.byte()?;
                let cond = pop_i32(&mut stack)?;
                let start_pc = r.pos;
                let (end_pc, else_pc) = find_matching_block(&f.code, start_pc)?;
                if cond != 0 {
                    frames.push(LabelFrame { is_loop: false, start_pc, end_pc });
                } else if let Some(ep) = else_pc {
                    frames.push(LabelFrame { is_loop: false, start_pc: ep, end_pc });
                    r.pos = ep;
                } else {
                    r.pos = end_pc;
                }
            }
            0x05 => {
                let fr = frames.pop().ok_or("wasm: else without if")?;
                r.pos = fr.end_pc;
            }
            0x0b => {
                if frames.pop().is_none() {
                    break; // function end
                }
            }
            0x0c => {
                let depth = r.u32()? as usize;
                let target_idx = frames.len().checked_sub(1 + depth).ok_or("wasm: br depth out of bounds")?;
                let target = frames[target_idx];
                if target.is_loop {
                    frames.truncate(target_idx + 1);
                    r.pos = target.start_pc;
                } else {
                    frames.truncate(target_idx);
                    r.pos = target.end_pc;
                }
            }
            0x0d => {
                let depth = r.u32()? as usize;
                let cond = pop_i32(&mut stack)?;
                if cond != 0 {
                    let target_idx = frames.len().checked_sub(1 + depth).ok_or("wasm: br_if depth out of bounds")?;
                    let target = frames[target_idx];
                    if target.is_loop {
                        frames.truncate(target_idx + 1);
                        r.pos = target.start_pc;
                    } else {
                        frames.truncate(target_idx);
                        r.pos = target.end_pc;
                    }
                }
            }
            0x0e => {
                let n = r.u32()? as usize;
                let mut targets = Vec::with_capacity(n);
                for _ in 0..n { targets.push(r.u32()? as usize); }
                let default = r.u32()? as usize;
                let idx = pop_i32(&mut stack)? as u32 as usize;
                let depth = if idx < targets.len() { targets[idx] } else { default };
                let target_idx = frames.len().checked_sub(1 + depth).ok_or("wasm: br_table depth")?;
                let target = frames[target_idx];
                if target.is_loop {
                    frames.truncate(target_idx + 1);
                    r.pos = target.start_pc;
                } else {
                    frames.truncate(target_idx);
                    r.pos = target.end_pc;
                }
            }
            0x0f => break, // return
            0x10 => {
                let callee = r.u32()? as usize;
                let np = if callee < import_count {
                    match wasi.imports[callee].1.as_str() {
                        "fd_write" => 4,
                        "proc_exit" => 1,
                        "clock_time_get" => 3,
                        "random_get" => 2,
                        _ => 0,
                    }
                } else {
                    funcs[callee - import_count].params.len()
                };
                let start = stack.len().checked_sub(np).ok_or("wasm: stack underflow on call")?;
                let cargs: Vec<WasmVal> = stack.drain(start..).collect();
                if let Some(res) = exec_func(funcs, callee, &cargs, mem, globals, wasi, steps, max_steps)? {
                    stack.push(res);
                }
                if wasi.exited.is_some() {
                    return Ok(None);
                }
            }
            0x1a => { stack.pop(); }
            0x20 => { let idx = r.u32()? as usize; stack.push(locals[idx]); }
            0x21 => { let idx = r.u32()? as usize; locals[idx] = stack.pop().ok_or("wasm: local.set underflow")?; }
            0x22 => { let idx = r.u32()? as usize; let v = *stack.last().ok_or("wasm: local.tee underflow")?; locals[idx] = v; }
            0x23 => { let idx = r.u32()? as usize; stack.push(globals[idx]); }
            0x24 => { let idx = r.u32()? as usize; globals[idx] = stack.pop().ok_or("wasm: global.set underflow")?; }
            0x28..=0x2f => {
                let _align = r.u32()?;
                let off = r.u32()? as usize;
                let base = pop_i32(&mut stack)? as u32 as usize;
                let addr = base.checked_add(off).ok_or("wasm: mem addr overflow")?;
                match op {
                    0x28 => stack.push(WasmVal::I32(i32::from_le_bytes(mem[addr..addr + 4].try_into().unwrap()))),
                    0x29 => stack.push(WasmVal::I64(i64::from_le_bytes(mem[addr..addr + 8].try_into().unwrap()))),
                    0x2a => stack.push(WasmVal::F32(f32::from_le_bytes(mem[addr..addr + 4].try_into().unwrap()))),
                    0x2b => stack.push(WasmVal::F64(f64::from_le_bytes(mem[addr..addr + 8].try_into().unwrap()))),
                    0x2d => stack.push(WasmVal::I32(i32::from(mem[addr]))),
                    0x2f => stack.push(WasmVal::I32(i32::from(u16::from_le_bytes(mem[addr..addr + 2].try_into().unwrap())))),
                    _ => return Err(format!("wasm: unsupported load 0x{op:02x}")),
                }
            }
            0x36..=0x3b => {
                let _align = r.u32()?;
                let off = r.u32()? as usize;
                let val = stack.pop().ok_or("wasm: store val underflow")?;
                let base = pop_i32(&mut stack)? as u32 as usize;
                let addr = base.checked_add(off).ok_or("wasm: mem addr overflow")?;
                match (op, val) {
                    (0x36, WasmVal::I32(v)) => mem[addr..addr + 4].copy_from_slice(&v.to_le_bytes()),
                    (0x37, WasmVal::I64(v)) => mem[addr..addr + 8].copy_from_slice(&v.to_le_bytes()),
                    (0x38, WasmVal::F32(v)) => mem[addr..addr + 4].copy_from_slice(&v.to_le_bytes()),
                    (0x39, WasmVal::F64(v)) => mem[addr..addr + 8].copy_from_slice(&v.to_le_bytes()),
                    (0x3a, WasmVal::I32(v)) => mem[addr] = v as u8,
                    (0x3b, WasmVal::I32(v)) => mem[addr..addr + 2].copy_from_slice(&(v as u16).to_le_bytes()),
                    _ => return Err(format!("wasm: store mismatch 0x{op:02x}")),
                }
            }
            0x41 => { let v = r.i32()?; stack.push(WasmVal::I32(v)); }
            0x42 => { let v = r.i64()?; stack.push(WasmVal::I64(v)); }
            0x43 => { let b: [u8; 4] = r.bytes(4)?.try_into().unwrap(); stack.push(WasmVal::F32(f32::from_le_bytes(b))); }
            0x44 => { let b: [u8; 8] = r.bytes(8)?.try_into().unwrap(); stack.push(WasmVal::F64(f64::from_le_bytes(b))); }
            0x45 => { let a = pop_i32(&mut stack)?; stack.push(WasmVal::I32(i32::from(a == 0))); }
            0x46..=0x4f => {
                let b = pop_i32(&mut stack)?; let a = pop_i32(&mut stack)?;
                let res = match op {
                    0x46 => a == b, 0x47 => a != b,
                    0x48 => a < b, 0x49 => (a as u32) < (b as u32),
                    0x4a => a > b, 0x4b => (a as u32) > (b as u32),
                    0x4c => a <= b, 0x4d => (a as u32) <= (b as u32),
                    0x4e => a >= b, 0x4f => (a as u32) >= (b as u32),
                    _ => unreachable!(),
                };
                stack.push(WasmVal::I32(i32::from(res)));
            }
            0x51..=0x5a => {
                let b = pop_i64(&mut stack)?; let a = pop_i64(&mut stack)?;
                let res = match op {
                    0x51 => a == b, 0x52 => a != b,
                    0x53 => a < b, 0x54 => (a as u64) < (b as u64),
                    0x55 => a > b, 0x56 => (a as u64) > (b as u64),
                    0x57 => a <= b, 0x58 => (a as u64) <= (b as u64),
                    0x59 => a >= b, 0x5a => (a as u64) >= (b as u64),
                    _ => unreachable!(),
                };
                stack.push(WasmVal::I32(i32::from(res)));
            }
            0x5b..=0x60 => {
                let b = pop_f32(&mut stack)?; let a = pop_f32(&mut stack)?;
                let res = match op { 0x5b => a == b, 0x5c => a != b, 0x5d => a < b, 0x5e => a > b, 0x5f => a <= b, 0x60 => a >= b, _ => unreachable!() };
                stack.push(WasmVal::I32(i32::from(res)));
            }
            0x61..=0x66 => {
                let b = pop_f64(&mut stack)?; let a = pop_f64(&mut stack)?;
                let res = match op { 0x61 => a == b, 0x62 => a != b, 0x63 => a < b, 0x64 => a > b, 0x65 => a <= b, 0x66 => a >= b, _ => unreachable!() };
                stack.push(WasmVal::I32(i32::from(res)));
            }
            0x6a..=0x76 => {
                let b = pop_i32(&mut stack)?; let a = pop_i32(&mut stack)?;
                let res = match op {
                    0x6a => a.wrapping_add(b), 0x6b => a.wrapping_sub(b), 0x6c => a.wrapping_mul(b),
                    0x6d => a.checked_div(b).ok_or("wasm: i32.div_s trap")?,
                    0x6e => (a as u32).checked_div(b as u32).ok_or("wasm: i32.div_u trap")? as i32,
                    0x6f => if b == 0 { return Err("wasm: i32.rem_s trap".into()); } else { a.wrapping_rem(b) },
                    0x70 => (a as u32).checked_rem(b as u32).ok_or("wasm: i32.rem_u trap")? as i32,
                    0x71 => a & b, 0x72 => a | b, 0x73 => a ^ b,
                    0x74 => a.wrapping_shl(b as u32), 0x75 => a.wrapping_shr(b as u32), 0x76 => ((a as u32).wrapping_shr(b as u32)) as i32,
                    _ => unreachable!(),
                };
                stack.push(WasmVal::I32(res));
            }
            0x7c..=0x88 => {
                let b = pop_i64(&mut stack)?; let a = pop_i64(&mut stack)?;
                let res = match op {
                    0x7c => a.wrapping_add(b), 0x7d => a.wrapping_sub(b), 0x7e => a.wrapping_mul(b),
                    0x7f => a.checked_div(b).ok_or("wasm: i64.div_s trap")?,
                    0x80 => (a as u64).checked_div(b as u64).ok_or("wasm: i64.div_u trap")? as i64,
                    0x81 => if b == 0 { return Err("wasm: i64.rem_s trap".into()); } else { a.wrapping_rem(b) },
                    0x82 => (a as u64).checked_rem(b as u64).ok_or("wasm: i64.rem_u trap")? as i64,
                    0x83 => a & b, 0x84 => a | b, 0x85 => a ^ b,
                    0x86 => a.wrapping_shl(b as u32), 0x87 => a.wrapping_shr(b as u32), 0x88 => ((a as u64).wrapping_shr(b as u32)) as i64,
                    _ => unreachable!(),
                };
                stack.push(WasmVal::I64(res));
            }
            0x8c => { let a = pop_f32(&mut stack)?; stack.push(WasmVal::F32(-a)); }
            0x92..=0x95 => {
                let b = pop_f32(&mut stack)?; let a = pop_f32(&mut stack)?;
                stack.push(WasmVal::F32(match op { 0x92 => a + b, 0x93 => a - b, 0x94 => a * b, 0x95 => a / b, _ => unreachable!() }));
            }
            0x9a => { let a = pop_f64(&mut stack)?; stack.push(WasmVal::F64(-a)); }
            0xa0..=0xa3 => {
                let b = pop_f64(&mut stack)?; let a = pop_f64(&mut stack)?;
                stack.push(WasmVal::F64(match op { 0xa0 => a + b, 0xa1 => a - b, 0xa2 => a * b, 0xa3 => a / b, _ => unreachable!() }));
            }
            0xa7 => { let a = pop_i64(&mut stack)?; stack.push(WasmVal::I32(a as i32)); }
            0xa8 => { let a = pop_f32(&mut stack)?; stack.push(WasmVal::I32(a as i32)); }
            0xa9 => { let a = pop_f32(&mut stack)?; stack.push(WasmVal::I32(a as u32 as i32)); }
            0xaa => { let a = pop_f64(&mut stack)?; stack.push(WasmVal::I32(a as i32)); }
            0xab => { let a = pop_f64(&mut stack)?; stack.push(WasmVal::I32(a as u32 as i32)); }
            0xac => { let a = pop_i32(&mut stack)?; stack.push(WasmVal::I64(i64::from(a))); }
            0xad => { let a = pop_i32(&mut stack)?; stack.push(WasmVal::I64(i64::from(a as u32))); }
            0xae => { let a = pop_f32(&mut stack)?; stack.push(WasmVal::I64(a as i64)); }
            0xaf => { let a = pop_f32(&mut stack)?; stack.push(WasmVal::I64(a as u64 as i64)); }
            0xb0 => { let a = pop_f64(&mut stack)?; stack.push(WasmVal::I64(a as i64)); }
            0xb1 => { let a = pop_f64(&mut stack)?; stack.push(WasmVal::I64(a as u64 as i64)); }
            0xb2 => { let a = pop_i32(&mut stack)?; stack.push(WasmVal::F32(a as f32)); }
            0xb3 => { let a = pop_i32(&mut stack)?; stack.push(WasmVal::F32((a as u32) as f32)); }
            0xb4 => { let a = pop_i64(&mut stack)?; stack.push(WasmVal::F32(a as f32)); }
            0xb5 => { let a = pop_i64(&mut stack)?; stack.push(WasmVal::F32((a as u64) as f32)); }
            0xb6 => { let a = pop_f64(&mut stack)?; stack.push(WasmVal::F32(a as f32)); }
            0xb7 => { let a = pop_i32(&mut stack)?; stack.push(WasmVal::F64(f64::from(a))); }
            0xb8 => { let a = pop_i32(&mut stack)?; stack.push(WasmVal::F64(f64::from(a as u32))); }
            0xb9 => { let a = pop_i64(&mut stack)?; stack.push(WasmVal::F64(a as f64)); }
            0xba => { let a = pop_i64(&mut stack)?; stack.push(WasmVal::F64((a as u64) as f64)); }
            0xbb => { let a = pop_f32(&mut stack)?; stack.push(WasmVal::F64(f64::from(a))); }
            0xbc => { let a = pop_f32(&mut stack)?; stack.push(WasmVal::I32(a.to_bits() as i32)); }
            0xbd => { let a = pop_f64(&mut stack)?; stack.push(WasmVal::I64(a.to_bits() as i64)); }
            0xbe => { let a = pop_i32(&mut stack)?; stack.push(WasmVal::F32(f32::from_bits(a as u32))); }
            0xbf => { let a = pop_i64(&mut stack)?; stack.push(WasmVal::F64(f64::from_bits(a as u64))); }
            other => return Err(format!("wasm: unsupported opcode 0x{other:02x}")),
        }
    }

    if f.results.is_empty() {
        Ok(None)
    } else {
        Ok(stack.pop())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ir, optimizer};

    #[test]
    fn wasm32_arithmetic_loops_recursion_and_heap_vec() {
        let src = r#"
            fn fib(n: i32) -> i32 {
                if n <= 1 { n } else { fib(n - 1) + fib(n - 2) }
            }
            fn main() -> i32 {
                let mut v = vec![10i32, 20i32, 30i32];
                v.push(fib(7)); // 13
                let mut sum = 0;
                for x in &v { sum += x; }
                sum // 10 + 20 + 30 + 13 = 73
            }
        "#;
        let mut m = ir::compile_source(src).unwrap();
        optimizer::optimize(&mut m);
        let bytes = compile_module(&m).unwrap();
        assert_eq!(&bytes[..8], &[0x00, b'a', b's', b'm', 0x01, 0x00, 0x00, 0x00]);
        let res = exec_wasm(&bytes, "main", &[], 200_000).unwrap();
        assert_eq!(res, Some(WasmVal::I32(73)));
    }
}
