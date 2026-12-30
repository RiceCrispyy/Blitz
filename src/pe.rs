//! Zero-linker Windows x86-64 PE32+ (console `.exe`) image emitter.
//!
//! Emits a position-independent 64-bit Windows executable with `.text` and
//! `.idata` sections importing `ExitProcess`, `VirtualAlloc`, `VirtualFree`,
//! `GetStdHandle`, and `WriteFile` from `KERNEL32.dll`.

pub const IAT_EXIT_PROCESS: usize = 0;
pub const IAT_VIRTUAL_ALLOC: usize = 1;
pub const IAT_VIRTUAL_FREE: usize = 2;
pub const IAT_GET_STD_HANDLE: usize = 3;
pub const IAT_WRITE_FILE: usize = 4;
pub const IAT_CREATE_FILE_A: usize = 5;
pub const IAT_READ_FILE: usize = 6;
pub const IAT_CLOSE_HANDLE: usize = 7;
pub const IAT_GET_COMMAND_LINE_A: usize = 8;
pub const IAT_GET_TICK_COUNT_64: usize = 9;
pub const IAT_GET_ENV_VAR_A: usize = 10;
pub const IAT_DELETE_FILE_A: usize = 11;
pub const IAT_CREATE_DIRECTORY_A: usize = 12;
pub const IAT_CREATE_PROCESS_A: usize = 13;
pub const IAT_WAIT_FOR_SINGLE_OBJECT: usize = 14;
pub const IAT_GET_EXIT_CODE_PROCESS: usize = 15;
pub const IAT_SLEEP: usize = 16;
pub const IAT_REMOVE_DIRECTORY_A: usize = 17;
pub const IAT_MOVE_FILE_A: usize = 18;
pub const IAT_GET_CURRENT_DIRECTORY_A: usize = 19;
pub const IAT_CREATE_PIPE: usize = 20;
pub const IAT_SET_HANDLE_INFORMATION: usize = 21;
pub const IAT_CREATE_THREAD: usize = 22;
pub const IAT_GET_FILE_ATTRIBUTES_A: usize = 23;
pub const IAT_GET_FILE_SIZE_EX: usize = 24;
pub const IAT_GET_SYSTEM_TIME_AS_FILE_TIME: usize = 25;
pub const BASE_IMPORT_COUNT: usize = IMPORTS.len();

const IMPORTS: [&str; 26] = [
    "ExitProcess",
    "VirtualAlloc",
    "VirtualFree",
    "GetStdHandle",
    "WriteFile",
    "CreateFileA",
    "ReadFile",
    "CloseHandle",
    "GetCommandLineA",
    "GetTickCount64",
    "GetEnvironmentVariableA",
    "DeleteFileA",
    "CreateDirectoryA",
    "CreateProcessA",
    "WaitForSingleObject",
    "GetExitCodeProcess",
    "Sleep",
    "RemoveDirectoryA",
    "MoveFileA",
    "GetCurrentDirectoryA",
    "CreatePipe",
    "SetHandleInformation",
    "CreateThread",
    "GetFileAttributesA",
    "GetFileSizeEx",
    "GetSystemTimeAsFileTime",
];

const FILE_ALIGN: usize = 0x200;
const SECT_ALIGN: usize = 0x1000;
const TEXT_RVA: u32 = 0x1000;
const IMAGE_BASE: u64 = 0x0000_0001_4000_0000;

fn align_up(value: usize, align: usize) -> usize {
    (value + align - 1) & !(align - 1)
}
fn put_u16(out: &mut Vec<u8>, v: u16) { out.extend_from_slice(&v.to_le_bytes()); }
fn put_u32(out: &mut Vec<u8>, v: u32) { out.extend_from_slice(&v.to_le_bytes()); }
fn put_u64(out: &mut Vec<u8>, v: u64) { out.extend_from_slice(&v.to_le_bytes()); }

/// Wrap position-independent x86-64 `.text` bytes and RIP-relative IAT call
/// relocations `(disp32_offset_in_text, iat_slot)` into a runnable Windows PE32+ `.exe`.
pub fn emit_pe64(text: Vec<u8>, iat_relocs: &[(u64, usize)]) -> Result<Vec<u8>, String> {
    emit_pe64_with_imports(text, iat_relocs, &[])
}

/// Emit a PE32+ executable with the 5 base `KERNEL32.dll` imports plus arbitrary
/// extra `(dll_name, function_name)` imports starting at IAT slot `BASE_IMPORT_COUNT`.
pub fn emit_pe64_with_imports(
    mut text: Vec<u8>,
    iat_relocs: &[(u64, usize)],
    extra_imports: &[(String, String)],
) -> Result<Vec<u8>, String> {
    if text.is_empty() { return Err("empty PE64 text section".into()); }
    let text_vsize = u32::try_from(text.len()).map_err(|_| "PE64 text section too large")?;
    let text_raw_len = align_up(text.len(), FILE_ALIGN);
    let text_raw_size = u32::try_from(text_raw_len).map_err(|_| "PE64 text section too large")?;
    let idata_rva = TEXT_RVA
        .checked_add(u32::try_from(align_up(text.len(), SECT_ALIGN)).map_err(|_| "PE64 image too large")?)
        .ok_or("PE64 RVA overflow")?;

    // Group only actually referenced base + extra imports by DLL name while preserving slot indices.
    let mut used_slots = std::collections::HashSet::new();
    used_slots.insert(IAT_EXIT_PROCESS);
    for &(_, slot) in iat_relocs {
        used_slots.insert(slot);
    }
    let mut dll_groups: Vec<(String, Vec<(usize, String)>)> = vec![(
        "KERNEL32.dll".into(),
        IMPORTS
            .iter()
            .enumerate()
            .filter(|(i, _)| used_slots.contains(i))
            .map(|(i, n)| (i, (*n).to_string()))
            .collect(),
    )];
    for (idx, (dll, func)) in extra_imports.iter().enumerate() {
        let slot = BASE_IMPORT_COUNT + idx;
        if !used_slots.contains(&slot) {
            continue;
        }
        if let Some((_, list)) = dll_groups.iter_mut().find(|(d, _)| d.eq_ignore_ascii_case(dll)) {
            list.push((slot, func.clone()));
        } else {
            dll_groups.push((dll.clone(), vec![(slot, func.clone())]));
        }
    }
    let total_slots = BASE_IMPORT_COUNT + extra_imports.len();

    // Compute `.idata` layout:
    //   [0 .. dir_size)               : Import Directory Table (N descriptors + 1 null)
    //   [ilt_start .. iat_start)      : per-DLL ILTs (each null-terminated)
    //   [iat_start .. names_start)    : per-DLL IATs (each null-terminated)
    //   [names_start ..)              : DLL names + Hint/Name entries
    let dir_size = (dll_groups.len() + 1) * 20;
    let ilt_start = align_up(dir_size, 8);
    let mut cur = ilt_start;
    let mut ilt_offsets = Vec::with_capacity(dll_groups.len());
    for (_, funcs) in &dll_groups {
        ilt_offsets.push(cur);
        cur += (funcs.len() + 1) * 8;
    }
    let iat_start = cur;
    let mut iat_offsets = Vec::with_capacity(dll_groups.len());
    let mut slot_iat_off = vec![0usize; total_slots];
    for (_, funcs) in &dll_groups {
        iat_offsets.push(cur);
        for (pos, (slot, _)) in funcs.iter().enumerate() {
            slot_iat_off[*slot] = cur + pos * 8;
        }
        cur += (funcs.len() + 1) * 8;
    }
    let iat_total_size = cur - iat_start;
    let names_start = cur;

    let mut idata = vec![0u8; names_start];
    for (g_idx, (dll, funcs)) in dll_groups.iter().enumerate() {
        let dll_name_off = idata.len();
        idata.extend_from_slice(dll.as_bytes());
        idata.push(0);
        if idata.len() % 2 != 0 { idata.push(0); }

        for (pos, (_, func)) in funcs.iter().enumerate() {
            let off = idata.len();
            let rva = u64::from(idata_rva) + off as u64;
            put_u16(&mut idata, 0); // Hint
            idata.extend_from_slice(func.as_bytes());
            idata.push(0);
            if idata.len() % 2 != 0 { idata.push(0); }

            let ilt_pos = ilt_offsets[g_idx] + pos * 8;
            let iat_pos = iat_offsets[g_idx] + pos * 8;
            idata[ilt_pos..ilt_pos + 8].copy_from_slice(&rva.to_le_bytes());
            idata[iat_pos..iat_pos + 8].copy_from_slice(&rva.to_le_bytes());
        }

        let mut desc = Vec::with_capacity(20);
        put_u32(&mut desc, idata_rva + ilt_offsets[g_idx] as u32);
        put_u32(&mut desc, 0);
        put_u32(&mut desc, 0);
        put_u32(&mut desc, idata_rva + dll_name_off as u32);
        put_u32(&mut desc, idata_rva + iat_offsets[g_idx] as u32);
        idata[g_idx * 20..(g_idx + 1) * 20].copy_from_slice(&desc);
    }

    // Patch RIP-relative IAT call displacements in `.text`.
    for &(disp_off, slot) in iat_relocs {
        if slot >= total_slots { return Err("invalid PE64 IAT slot".into()); }
        let pos = usize::try_from(disp_off).map_err(|_| "PE64 relocation offset overflow")?;
        if pos + 4 > text.len() { return Err("PE64 relocation outside text section".into()); }
        let rip_after = i64::from(TEXT_RVA) + pos as i64 + 4;
        let target = i64::from(idata_rva) + slot_iat_off[slot] as i64;
        let disp = i32::try_from(target - rip_after).map_err(|_| "PE64 IAT displacement overflow")?;
        text[pos..pos + 4].copy_from_slice(&disp.to_le_bytes());
    }

    let idata_vsize = u32::try_from(idata.len()).map_err(|_| "PE64 idata too large")?;
    let idata_raw_len = align_up(idata.len(), FILE_ALIGN);
    let idata_raw_size = u32::try_from(idata_raw_len).map_err(|_| "PE64 idata too large")?;
    let size_of_image = idata_rva
        .checked_add(u32::try_from(align_up(idata.len(), SECT_ALIGN)).map_err(|_| "PE64 image too large")?)
        .ok_or("PE64 image size overflow")?;

    // Assemble Headers (padded to FILE_ALIGN = 0x200).
    let mut out = Vec::with_capacity(FILE_ALIGN + text_raw_len + idata_raw_len);
    // DOS Header (64 bytes): "MZ" + e_lfanew = 0x40
    let mut dos = [0u8; 64];
    dos[0] = b'M';
    dos[1] = b'Z';
    dos[0x3c..0x40].copy_from_slice(&0x40u32.to_le_bytes());
    out.extend_from_slice(&dos);

    // PE Signature
    out.extend_from_slice(b"PE\0\0");

    // COFF File Header (20 bytes)
    put_u16(&mut out, 0x8664); // Machine: AMD64
    put_u16(&mut out, 2);      // NumberOfSections: .text, .idata
    put_u32(&mut out, 0);      // TimeDateStamp
    put_u32(&mut out, 0);      // PointerToSymbolTable
    put_u32(&mut out, 0);      // NumberOfSymbols
    put_u16(&mut out, 240);    // SizeOfOptionalHeader (PE32+ with 16 data dirs)
    put_u16(&mut out, 0x0022); // EXECUTABLE_IMAGE | LARGE_ADDRESS_AWARE

    // Optional Header PE32+ (240 bytes)
    put_u16(&mut out, 0x020b);             // Magic: PE32+
    out.push(14); out.push(0);             // Linker version
    put_u32(&mut out, text_raw_size);      // SizeOfCode
    put_u32(&mut out, idata_raw_size);     // SizeOfInitializedData
    put_u32(&mut out, 0);                  // SizeOfUninitializedData
    put_u32(&mut out, TEXT_RVA);           // AddressOfEntryPoint
    put_u32(&mut out, TEXT_RVA);           // BaseOfCode
    put_u64(&mut out, IMAGE_BASE);         // ImageBase
    put_u32(&mut out, SECT_ALIGN as u32);  // SectionAlignment
    put_u32(&mut out, FILE_ALIGN as u32);  // FileAlignment
    put_u16(&mut out, 6); put_u16(&mut out, 0); // Major/Minor OS Version (Vista/Win7+)
    put_u16(&mut out, 0); put_u16(&mut out, 0); // Major/Minor Image Version
    put_u16(&mut out, 6); put_u16(&mut out, 0); // Major/Minor Subsystem Version
    put_u32(&mut out, 0);                  // Win32VersionValue
    put_u32(&mut out, size_of_image);      // SizeOfImage
    put_u32(&mut out, FILE_ALIGN as u32);  // SizeOfHeaders
    put_u32(&mut out, 0);                  // CheckSum
    put_u16(&mut out, 3);                  // Subsystem: WINDOWS_CUI (console)
    // HIGH_ENTROPY_VA | DYNAMIC_BASE | NX_COMPAT | TERMINAL_SERVER_AWARE
    put_u16(&mut out, 0x8160);
    put_u64(&mut out, 0x0010_0000);        // SizeOfStackReserve (1 MiB)
    put_u64(&mut out, 0x0001_0000);        // SizeOfStackCommit (64 KiB)
    put_u64(&mut out, 0x0010_0000);        // SizeOfHeapReserve (1 MiB)
    put_u64(&mut out, 0x0000_1000);        // SizeOfHeapCommit (4 KiB)
    put_u32(&mut out, 0);                  // LoaderFlags
    put_u32(&mut out, 16);                 // NumberOfRvaAndSizes

    // 16 Data Directories
    for idx in 0..16 {
        match idx {
            1 => { // Import Table
                put_u32(&mut out, idata_rva);
                put_u32(&mut out, dir_size as u32);
            }
            12 => { // IAT
                put_u32(&mut out, idata_rva + iat_start as u32);
                put_u32(&mut out, iat_total_size as u32);
            }
            _ => {
                put_u32(&mut out, 0);
                put_u32(&mut out, 0);
            }
        }
    }

    // Section Header 1: .text
    out.extend_from_slice(b".text\0\0\0");
    put_u32(&mut out, text_vsize);
    put_u32(&mut out, TEXT_RVA);
    put_u32(&mut out, text_raw_size);
    put_u32(&mut out, FILE_ALIGN as u32);
    put_u32(&mut out, 0); put_u32(&mut out, 0);
    put_u16(&mut out, 0); put_u16(&mut out, 0);
    put_u32(&mut out, 0x6000_0020); // CNT_CODE | MEM_EXECUTE | MEM_READ

    // Section Header 2: .idata
    out.extend_from_slice(b".idata\0\0");
    put_u32(&mut out, idata_vsize);
    put_u32(&mut out, idata_rva);
    put_u32(&mut out, idata_raw_size);
    put_u32(&mut out, (FILE_ALIGN + text_raw_len) as u32);
    put_u32(&mut out, 0); put_u32(&mut out, 0);
    put_u16(&mut out, 0); put_u16(&mut out, 0);
    put_u32(&mut out, 0xC000_0040); // CNT_INITIALIZED_DATA | MEM_READ | MEM_WRITE

    debug_assert!(out.len() <= FILE_ALIGN);
    out.resize(FILE_ALIGN, 0);

    // .text body
    out.extend_from_slice(&text);
    out.resize(FILE_ALIGN + text_raw_len, 0);

    // .idata body
    out.extend_from_slice(&idata);
    out.resize(FILE_ALIGN + text_raw_len + idata_raw_len, 0);

    Ok(out)
}
