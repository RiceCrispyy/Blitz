//! Zero-dependency macOS Mach-O 64-bit relocatable object (`.o`) emitter.
//!
//! Produces standard Apple `MH_OBJECT` files for both `x86_64-apple-darwin`
//! (`CPU_TYPE_X86_64`, `X86_64_RELOC_BRANCH`) and `aarch64-apple-darwin`
//! (`CPU_TYPE_ARM64`, `ARM64_RELOC_BRANCH26`) with `__TEXT,__text`,
//! `LC_SEGMENT_64`, `LC_SYMTAB`, `nlist_64`, and Apple leading-underscore
//! global/extern symbol tables.

use std::collections::HashMap;

pub const MH_MAGIC_64: u32 = 0xfeed_facf;
pub const CPU_TYPE_X86_64: u32 = 0x0100_0007;
pub const CPU_TYPE_ARM64: u32 = 0x0100_000c;
pub const CPU_SUBTYPE_X86_64_ALL: u32 = 3;
pub const CPU_SUBTYPE_ARM64_ALL: u32 = 0;
pub const MH_OBJECT: u32 = 1;
pub const MH_EXECUTE: u32 = 2;
pub const MH_NOUNDEFS: u32 = 0x1;
pub const MH_PIE: u32 = 0x0020_0000;
pub const MH_SUBSECTIONS_VIA_SYMBOLS: u32 = 0x0000_2000;

const LC_SYMTAB: u32 = 0x02;
const LC_SEGMENT_64: u32 = 0x19;
const LC_MAIN: u32 = 0x8000_0028;
const S_ATTR_PURE_INSTRUCTIONS: u32 = 0x8000_0000;
const S_ATTR_SOME_INSTRUCTIONS: u32 = 0x0000_0400;
const N_UNDF_EXT: u8 = 0x01; // N_EXT | N_UNDF
const N_SECT_EXT: u8 = 0x0f; // N_EXT | N_SECT
const RELOC_BRANCH: u32 = 2; // X86_64_RELOC_BRANCH == 2, ARM64_RELOC_BRANCH26 == 2

fn push_u16(out: &mut Vec<u8>, v: u16) { out.extend_from_slice(&v.to_le_bytes()); }
fn push_u32(out: &mut Vec<u8>, v: u32) { out.extend_from_slice(&v.to_le_bytes()); }
fn push_u64(out: &mut Vec<u8>, v: u64) { out.extend_from_slice(&v.to_le_bytes()); }

fn push_fixed16(out: &mut Vec<u8>, s: &str) {
    let mut buf = [0u8; 16];
    let bytes = s.as_bytes();
    let n = bytes.len().min(16);
    buf[..n].copy_from_slice(&bytes[..n]);
    out.extend_from_slice(&buf);
}

fn align_up(v: usize, align: usize) -> usize {
    (v + align - 1) & !(align - 1)
}

/// Emit a macOS Mach-O 64-bit relocatable object file (`MH_OBJECT`).
///
/// - `text`: raw machine code bytes for `__TEXT,__text`
/// - `symbols`: `(name, offset, size)` for each defined global function
/// - `extern_names`: external undefined symbols referenced by `relocations`
/// - `relocations`: `(offset_in_text, target_symbol_name)` branch/call fixups
/// - `is_arm64`: `false` for `x86_64-apple-darwin`, `true` for `aarch64-apple-darwin`
pub fn emit_macho64(
    text: &[u8],
    symbols: &[(String, u64, u64)],
    extern_names: &[String],
    relocations: &[(u64, String)],
    is_arm64: bool,
) -> Result<Vec<u8>, String> {
    // 1. Build symbol table & string table with Apple's leading '_' convention.
    let mut strtab: Vec<u8> = vec![0];
    let mut sym_indices: HashMap<String, u32> = HashMap::new();
    let mut nlists: Vec<(u32, u8, u8, u16, u64)> = Vec::new();

    let mut add_str = |name: &str| -> Result<u32, String> {
        if !name.is_ascii() {
            return Err(format!("mach-o: non-ASCII symbol name '{name}'"));
        }
        let off = u32::try_from(strtab.len()).map_err(|_| "mach-o: string table overflow")?;
        strtab.push(b'_');
        strtab.extend_from_slice(name.as_bytes());
        strtab.push(0);
        Ok(off)
    };

    for (name, off, _size) in symbols {
        let idx = nlists.len() as u32;
        let strx = add_str(name)?;
        nlists.push((strx, N_SECT_EXT, 1, 0, *off));
        sym_indices.insert(name.clone(), idx);
    }
    for name in extern_names {
        if !sym_indices.contains_key(name) {
            let idx = nlists.len() as u32;
            let strx = add_str(name)?;
            nlists.push((strx, N_UNDF_EXT, 0, 0, 0));
            sym_indices.insert(name.clone(), idx);
        }
    }
    // Also register any relocation target not already in defined/extern tables.
    for (_, target) in relocations {
        if !sym_indices.contains_key(target) {
            let idx = nlists.len() as u32;
            let strx = add_str(target)?;
            nlists.push((strx, N_UNDF_EXT, 0, 0, 0));
            sym_indices.insert(target.clone(), idx);
        }
    }

    // 2. Build relocation_info entries (8 bytes each).
    let mut reloc_bytes: Vec<u8> = Vec::with_capacity(relocations.len() * 8);
    for (off, target) in relocations {
        let symnum = *sym_indices.get(target).ok_or_else(|| format!("mach-o: missing symbol '{target}'"))?;
        let r_addr = i32::try_from(*off).map_err(|_| "mach-o: relocation offset overflow")?;
        // r_symbolnum:24 | r_pcrel:1 (1) | r_length:2 (2 = 4 bytes) | r_extern:1 (1) | r_type:4 (RELOC_BRANCH=2)
        let r_info: u32 = (symnum & 0x00ff_ffff)
            | (1u32 << 24)
            | (2u32 << 25)
            | (1u32 << 27)
            | (RELOC_BRANCH << 28);
        reloc_bytes.extend_from_slice(&r_addr.to_le_bytes());
        push_u32(&mut reloc_bytes, r_info);
    }

    // 3. Compute exact file offsets.
    let header_size = 32usize;
    let seg_cmd_size = 72usize + 80usize; // segment_command_64 + 1 section_64
    let sym_cmd_size = 24usize;
    let sizeofcmds = seg_cmd_size + sym_cmd_size;
    let text_off = align_up(header_size + sizeofcmds, 16);
    let reloc_off = if relocations.is_empty() { 0 } else { align_up(text_off + text.len(), 8) };
    let sym_off = align_up(if relocations.is_empty() { text_off + text.len() } else { reloc_off + reloc_bytes.len() }, 8);
    let str_off = sym_off + nlists.len() * 16;

    // 4. Emit mach_header_64 (32 bytes).
    let mut out = Vec::with_capacity(str_off + strtab.len() + 16);
    push_u32(&mut out, MH_MAGIC_64);
    push_u32(&mut out, if is_arm64 { CPU_TYPE_ARM64 } else { CPU_TYPE_X86_64 });
    push_u32(&mut out, if is_arm64 { CPU_SUBTYPE_ARM64_ALL } else { CPU_SUBTYPE_X86_64_ALL });
    push_u32(&mut out, MH_OBJECT);
    push_u32(&mut out, 2); // ncmds
    push_u32(&mut out, sizeofcmds as u32);
    push_u32(&mut out, MH_SUBSECTIONS_VIA_SYMBOLS);
    push_u32(&mut out, 0); // reserved
    assert_eq!(out.len(), header_size);

    // 5. Emit LC_SEGMENT_64 (72 bytes) + __TEXT,__text section_64 (80 bytes).
    push_u32(&mut out, LC_SEGMENT_64);
    push_u32(&mut out, seg_cmd_size as u32);
    push_fixed16(&mut out, ""); // unnamed segment for MH_OBJECT
    push_u64(&mut out, 0); // vmaddr
    push_u64(&mut out, text.len() as u64); // vmsize
    push_u64(&mut out, text_off as u64); // fileoff
    push_u64(&mut out, text.len() as u64); // filesize
    push_u32(&mut out, 7); // maxprot = RWX
    push_u32(&mut out, 7); // initprot = RWX
    push_u32(&mut out, 1); // nsects
    push_u32(&mut out, 0); // flags

    push_fixed16(&mut out, "__text");
    push_fixed16(&mut out, "__TEXT");
    push_u64(&mut out, 0); // addr
    push_u64(&mut out, text.len() as u64); // size
    push_u32(&mut out, text_off as u32); // offset
    push_u32(&mut out, 4); // align = 2^4 = 16
    push_u32(&mut out, reloc_off as u32);
    push_u32(&mut out, relocations.len() as u32);
    push_u32(&mut out, S_ATTR_PURE_INSTRUCTIONS | S_ATTR_SOME_INSTRUCTIONS);
    push_u32(&mut out, 0); // reserved1
    push_u32(&mut out, 0); // reserved2
    push_u32(&mut out, 0); // reserved3

    // 6. Emit LC_SYMTAB (24 bytes).
    push_u32(&mut out, LC_SYMTAB);
    push_u32(&mut out, sym_cmd_size as u32);
    push_u32(&mut out, sym_off as u32);
    push_u32(&mut out, nlists.len() as u32);
    push_u32(&mut out, str_off as u32);
    push_u32(&mut out, strtab.len() as u32);
    assert_eq!(out.len(), header_size + sizeofcmds);

    // 7. Emit __text, relocations, nlist_64 table, and string table.
    out.resize(text_off, 0);
    out.extend_from_slice(text);
    if !reloc_bytes.is_empty() {
        out.resize(reloc_off, 0);
        out.extend_from_slice(&reloc_bytes);
    }
    out.resize(sym_off, 0);
    for (strx, ntype, nsect, ndesc, nval) in nlists {
        push_u32(&mut out, strx);
        out.push(ntype);
        out.push(nsect);
        push_u16(&mut out, ndesc);
        push_u64(&mut out, nval);
    }
    assert_eq!(out.len(), str_off);
    out.extend_from_slice(&strtab);
    Ok(out)
}

/// Emit a standalone macOS Mach-O 64-bit executable (`MH_EXECUTE`) with
/// `__PAGEZERO`, `__TEXT,__text`, and `LC_MAIN` entry point.
pub fn emit_macho64_executable(
    text: &[u8],
    entry_offset: u64,
    is_arm64: bool,
) -> Result<Vec<u8>, String> {
    let header_size = 32usize;
    let pagezero_size = 72usize;
    let text_seg_size = 72usize + 80usize;
    let main_cmd_size = 24usize;
    let sizeofcmds = pagezero_size + text_seg_size + main_cmd_size;
    let text_off = align_up(header_size + sizeofcmds, 16);
    let page_align = if is_arm64 { 0x4000usize } else { 0x1000usize };
    let file_end = align_up(text_off + text.len(), page_align);
    let vm_base: u64 = 0x1_0000_0000;

    let mut out = Vec::with_capacity(file_end);
    // Mach-O 64-bit header (32 bytes)
    push_u32(&mut out, MH_MAGIC_64);
    push_u32(&mut out, if is_arm64 { CPU_TYPE_ARM64 } else { CPU_TYPE_X86_64 });
    push_u32(&mut out, if is_arm64 { CPU_SUBTYPE_ARM64_ALL } else { CPU_SUBTYPE_X86_64_ALL });
    push_u32(&mut out, MH_EXECUTE);
    push_u32(&mut out, 3); // __PAGEZERO, __TEXT, LC_MAIN
    push_u32(&mut out, sizeofcmds as u32);
    push_u32(&mut out, MH_NOUNDEFS | MH_PIE);
    push_u32(&mut out, 0);

    // LC_SEGMENT_64: __PAGEZERO
    push_u32(&mut out, LC_SEGMENT_64);
    push_u32(&mut out, pagezero_size as u32);
    push_fixed16(&mut out, "__PAGEZERO");
    push_u64(&mut out, 0);
    push_u64(&mut out, vm_base);
    push_u64(&mut out, 0);
    push_u64(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);

    // LC_SEGMENT_64: __TEXT + __text section
    push_u32(&mut out, LC_SEGMENT_64);
    push_u32(&mut out, text_seg_size as u32);
    push_fixed16(&mut out, "__TEXT");
    push_u64(&mut out, vm_base);
    push_u64(&mut out, file_end as u64);
    push_u64(&mut out, 0);
    push_u64(&mut out, file_end as u64);
    push_u32(&mut out, 5); // R | X
    push_u32(&mut out, 5); // R | X
    push_u32(&mut out, 1); // nsects
    push_u32(&mut out, 0);

    // section_64: __text
    push_fixed16(&mut out, "__text");
    push_fixed16(&mut out, "__TEXT");
    push_u64(&mut out, vm_base + text_off as u64);
    push_u64(&mut out, text.len() as u64);
    push_u32(&mut out, text_off as u32);
    push_u32(&mut out, 4); // align = 2^4 = 16
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, S_ATTR_PURE_INSTRUCTIONS | S_ATTR_SOME_INSTRUCTIONS);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);

    // LC_MAIN (24 bytes)
    push_u32(&mut out, LC_MAIN);
    push_u32(&mut out, main_cmd_size as u32);
    push_u64(&mut out, text_off as u64 + entry_offset);
    push_u64(&mut out, 0);

    assert_eq!(out.len(), header_size + sizeofcmds);
    out.resize(text_off, 0);
    out.extend_from_slice(text);
    out.resize(file_end, 0);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_valid_macho_x86_64_and_arm64_objects() {
        let obj_x64 = emit_macho64(
            &[0xb8, 0x2a, 0x00, 0x00, 0x00, 0xc3],
            &[("answer".into(), 0, 6)],
            &["puts".into()],
            &[(1, "puts".into())],
            false,
        ).unwrap();
        assert_eq!(u32::from_le_bytes(obj_x64[0..4].try_into().unwrap()), MH_MAGIC_64);
        assert_eq!(u32::from_le_bytes(obj_x64[4..8].try_into().unwrap()), CPU_TYPE_X86_64);
        assert_eq!(u32::from_le_bytes(obj_x64[12..16].try_into().unwrap()), MH_OBJECT);
        assert!(obj_x64.windows(8).any(|w| w == b"_answer\0"));
        assert!(obj_x64.windows(6).any(|w| w == b"_puts\0"));

        let obj_arm = emit_macho64(
            &[0x40, 0x05, 0x80, 0x52, 0xc0, 0x03, 0x5f, 0xd6],
            &[("answer".into(), 0, 8)],
            &[],
            &[],
            true,
        ).unwrap();
        assert_eq!(u32::from_le_bytes(obj_arm[0..4].try_into().unwrap()), MH_MAGIC_64);
        assert_eq!(u32::from_le_bytes(obj_arm[4..8].try_into().unwrap()), CPU_TYPE_ARM64);

        let exe_x64 = emit_macho64_executable(&[0xb8, 0x2a, 0x00, 0x00, 0x00, 0xc3], 0, false).unwrap();
        assert_eq!(u32::from_le_bytes(exe_x64[0..4].try_into().unwrap()), MH_MAGIC_64);
        assert_eq!(u32::from_le_bytes(exe_x64[12..16].try_into().unwrap()), MH_EXECUTE);
        assert!(exe_x64.windows(10).any(|w| w == b"__PAGEZERO"));
        assert!(exe_x64.windows(6).any(|w| w == b"__TEXT"));

        let exe_arm = emit_macho64_executable(&[0x40, 0x05, 0x80, 0x52, 0xc0, 0x03, 0x5f, 0xd6], 0, true).unwrap();
        assert_eq!(u32::from_le_bytes(exe_arm[4..8].try_into().unwrap()), CPU_TYPE_ARM64);
        assert_eq!(u32::from_le_bytes(exe_arm[12..16].try_into().unwrap()), MH_EXECUTE);
    }
}
