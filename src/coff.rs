//! Zero-dependency Windows x86-64 COFF relocatable object (`.obj`) and
//! standard `ar` static library archive (`.a` / `.lib`) emitters.

use std::collections::HashMap;

const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
const IMAGE_SCN_CNT_CODE: u32 = 0x0000_0020;
const IMAGE_SCN_ALIGN_16BYTES: u32 = 0x0050_0000;
const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;
const IMAGE_SCN_MEM_READ: u32 = 0x4000_0000;
const IMAGE_REL_AMD64_REL32: u16 = 0x0004;
const IMAGE_SYM_DTYPE_FUNCTION: u16 = 0x0020;
const IMAGE_SYM_CLASS_EXTERNAL: u8 = 2;

fn push_u16(out: &mut Vec<u8>, v: u16) { out.extend_from_slice(&v.to_le_bytes()); }
fn push_i16(out: &mut Vec<u8>, v: i16) { out.extend_from_slice(&v.to_le_bytes()); }
fn push_u32(out: &mut Vec<u8>, v: u32) { out.extend_from_slice(&v.to_le_bytes()); }

/// Emit a Microsoft PE/COFF x86-64 relocatable `.obj` file.
pub fn emit_coff64(
    text: &[u8],
    symbols: &[(String, u64, u64)],
    extern_names: &[String],
    relocations: &[(u64, String)],
) -> Result<Vec<u8>, String> {
    if text.is_empty() {
        return Err("COFF object requires non-empty .text section".into());
    }
    let text_size = u32::try_from(text.len()).map_err(|_| "COFF .text section too large")?;
    let n_relocs = u16::try_from(relocations.len()).map_err(|_| "too many COFF relocations")?;

    // Build symbol table and COFF string table (first 4 bytes hold total string-table size).
    let mut strtab = vec![0u8; 4];
    let mut sym_bytes = Vec::<u8>::new();
    let mut sym_indices = HashMap::<String, u32>::new();
    let mut next_sym = 0u32;

    let mut push_sym = |name: &str, value: u32, section: i16| -> Result<u32, String> {
        if !name.is_ascii() {
            return Err(format!("non-ASCII COFF symbol name '{name}'"));
        }
        let mut name_field = [0u8; 8];
        if name.len() <= 8 {
            name_field[..name.len()].copy_from_slice(name.as_bytes());
        } else {
            let off = u32::try_from(strtab.len()).map_err(|_| "COFF string table overflow")?;
            strtab.extend_from_slice(name.as_bytes());
            strtab.push(0);
            name_field[4..8].copy_from_slice(&off.to_le_bytes());
        }
        sym_bytes.extend_from_slice(&name_field);
        push_u32(&mut sym_bytes, value);
        push_i16(&mut sym_bytes, section);
        push_u16(&mut sym_bytes, IMAGE_SYM_DTYPE_FUNCTION);
        sym_bytes.push(IMAGE_SYM_CLASS_EXTERNAL);
        sym_bytes.push(0); // NumberOfAuxSymbols
        let idx = next_sym;
        next_sym += 1;
        Ok(idx)
    };

    for (name, off, _size) in symbols {
        let off32 = u32::try_from(*off).map_err(|_| "COFF symbol offset overflow")?;
        let idx = push_sym(name, off32, 1)?;
        sym_indices.insert(name.clone(), idx);
    }
    for name in extern_names {
        if !sym_indices.contains_key(name) {
            let idx = push_sym(name, 0, 0)?; // IMAGE_SYM_UNDEFINED = 0
            sym_indices.insert(name.clone(), idx);
        }
    }

    let strtab_len = u32::try_from(strtab.len()).map_err(|_| "COFF string table overflow")?;
    strtab[0..4].copy_from_slice(&strtab_len.to_le_bytes());

    let mut reloc_bytes = Vec::<u8>::with_capacity(relocations.len() * 10);
    for (offset, name) in relocations {
        let &sym_idx = sym_indices
            .get(name)
            .ok_or_else(|| format!("COFF relocation to undefined symbol '{name}'"))?;
        let va = u32::try_from(*offset).map_err(|_| "COFF relocation offset overflow")?;
        push_u32(&mut reloc_bytes, va);
        push_u32(&mut reloc_bytes, sym_idx);
        push_u16(&mut reloc_bytes, IMAGE_REL_AMD64_REL32);
    }

    // File layout:
    //   0..20   COFF File Header (20 bytes)
    //   20..60  .text Section Header (40 bytes)
    //   60..64  4-byte padding so .text starts on 16-byte boundary (offset 64)
    //   64..    .text raw data
    //   ...     COFF relocations (10 bytes each)
    //   ...     COFF symbol table (18 bytes each)
    //   ...     COFF string table
    const TEXT_RAW_OFF: u32 = 64;
    let reloc_off = if relocations.is_empty() { 0 } else { TEXT_RAW_OFF + text_size };
    let symtab_off = TEXT_RAW_OFF + text_size + reloc_bytes.len() as u32;

    let mut out = Vec::with_capacity(symtab_off as usize + sym_bytes.len() + strtab.len());

    // 1. COFF File Header (20 bytes)
    push_u16(&mut out, IMAGE_FILE_MACHINE_AMD64);
    push_u16(&mut out, 1); // NumberOfSections
    push_u32(&mut out, 0); // TimeDateStamp (deterministic)
    push_u32(&mut out, symtab_off);
    push_u32(&mut out, next_sym);
    push_u16(&mut out, 0); // SizeOfOptionalHeader
    push_u16(&mut out, 0); // Characteristics
    assert_eq!(out.len(), 20);

    // 2. Section Header: .text (40 bytes)
    out.extend_from_slice(b".text\0\0\0");
    push_u32(&mut out, 0); // VirtualSize (always 0 for object files)
    push_u32(&mut out, 0); // VirtualAddress
    push_u32(&mut out, text_size);
    push_u32(&mut out, TEXT_RAW_OFF);
    push_u32(&mut out, reloc_off);
    push_u32(&mut out, 0); // PointerToLinenumbers
    push_u16(&mut out, n_relocs);
    push_u16(&mut out, 0); // NumberOfLinenumbers
    push_u32(
        &mut out,
        IMAGE_SCN_CNT_CODE | IMAGE_SCN_ALIGN_16BYTES | IMAGE_SCN_MEM_EXECUTE | IMAGE_SCN_MEM_READ,
    );
    assert_eq!(out.len(), 60);

    // 3. Pad to 64 + emit .text + relocations + symbol table + string table
    out.resize(TEXT_RAW_OFF as usize, 0);
    out.extend_from_slice(text);
    out.extend_from_slice(&reloc_bytes);
    out.extend_from_slice(&sym_bytes);
    out.extend_from_slice(&strtab);

    Ok(out)
}

fn push_ar_header(out: &mut Vec<u8>, name: &str, size: usize) -> Result<(), String> {
    if name.len() > 16 {
        return Err(format!("archive member name '{name}' exceeds 16 bytes"));
    }
    let header = format!("{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n", name, "0", "0", "0", "100644", size);
    if header.len() != 60 {
        return Err("archive header length mismatch".into());
    }
    out.extend_from_slice(header.as_bytes());
    Ok(())
}

/// Emit a standard Unix/COFF `!<arch>\n` static library archive (`.a` / `.lib`)
/// with a big-endian `/` symbol index member followed by the object member.
pub fn emit_static_archive(
    member_name: &str,
    obj_bytes: &[u8],
    exported_symbols: &[String],
) -> Result<Vec<u8>, String> {
    let mut out = b"!<arch>\n".to_vec();

    // Calculate `/` symbol-table body length:
    //   4 bytes (big-endian count)
    // + 4 * count bytes (big-endian member offsets)
    // + sum(sym.len() + 1) NUL-terminated symbol names
    let sym_count = u32::try_from(exported_symbols.len()).map_err(|_| "too many archive symbols")?;
    let names_bytes: usize = exported_symbols.iter().map(|s| s.len() + 1).sum();
    let symtab_body_len = 4 + (exported_symbols.len() * 4) + names_bytes;
    let symtab_padded_len = (symtab_body_len + 1) & !1;
    let member_offset = u32::try_from(8 + 60 + symtab_padded_len)
        .map_err(|_| "archive member offset overflow")?;

    // Member 1: `/` symbol index
    push_ar_header(&mut out, "/", symtab_body_len)?;
    out.extend_from_slice(&sym_count.to_be_bytes());
    for _ in exported_symbols {
        out.extend_from_slice(&member_offset.to_be_bytes());
    }
    for s in exported_symbols {
        out.extend_from_slice(s.as_bytes());
        out.push(0);
    }
    if out.len() % 2 != 0 {
        out.push(b'\n');
    }
    assert_eq!(out.len(), member_offset as usize);

    // Member 2: object file
    let formatted_name = if member_name.ends_with('/') {
        member_name.to_string()
    } else {
        format!("{member_name}/")
    };
    push_ar_header(&mut out, &formatted_name, obj_bytes.len())?;
    out.extend_from_slice(obj_bytes);
    if out.len() % 2 != 0 {
        out.push(b'\n');
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coff64_header_relocations_and_long_symbols() {
        let text = vec![0x48, 0x83, 0xec, 0x28, 0xe8, 0, 0, 0, 0, 0x48, 0x83, 0xc4, 0x28, 0xc3];
        let syms = vec![("short_fn".to_string(), 0u64, text.len() as u64)];
        let externs = vec!["external_long_c_symbol".to_string()];
        let relocs = vec![(5u64, "external_long_c_symbol".to_string())];
        let obj = emit_coff64(&text, &syms, &externs, &relocs).unwrap();

        // Machine = AMD64, 1 section, 2 symbols
        assert_eq!(u16::from_le_bytes(obj[0..2].try_into().unwrap()), IMAGE_FILE_MACHINE_AMD64);
        assert_eq!(u16::from_le_bytes(obj[2..4].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(obj[12..16].try_into().unwrap()), 2);
        // .text section name
        assert_eq!(&obj[20..28], b".text\0\0\0");
        // Long external symbol appears in COFF string table
        assert!(obj.windows(22).any(|w| w == b"external_long_c_symbol"));
    }

    #[test]
    fn static_archive_layout_and_symbol_index() {
        let fake_obj = vec![0x7f, b'E', b'L', b'F', 2, 1, 1];
        let ar = emit_static_archive("mod.o", &fake_obj, &["alpha".into(), "beta".into()]).unwrap();
        assert_eq!(&ar[..8], b"!<arch>\n");
        assert_eq!(&ar[8..10], b"/ ");
        // Big-endian count = 2 at offset 68 (8 magic + 60 header)
        assert_eq!(u32::from_be_bytes(ar[68..72].try_into().unwrap()), 2);
        // Both symbols point to the object member header starting with "mod.o/"
        let off = u32::from_be_bytes(ar[72..76].try_into().unwrap()) as usize;
        assert_eq!(&ar[off..off + 6], b"mod.o/");
        assert_eq!(&ar[off + 60..off + 60 + fake_obj.len()], &fake_obj[..]);
    }
}
