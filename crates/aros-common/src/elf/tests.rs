//! ELF identity, bounds and table counter-probes.

use super::*;

fn header(class: u8) -> Vec<u8> {
    let (size, size_offset) = if class == 1 { (52, 0x28) } else { (64, 0x34) };
    let mut bytes = vec![0; size];
    bytes[..4].copy_from_slice(b"\x7fELF");
    bytes[4] = class;
    bytes[5] = 1;
    bytes[6] = 1;
    bytes[0x14..0x18].copy_from_slice(&1_u32.to_le_bytes());
    bytes[size_offset..size_offset + 2].copy_from_slice(&(size as u16).to_le_bytes());
    bytes
}

fn section_table() -> Vec<u8> {
    let mut bytes = header(2);
    bytes.resize(64 + 3 * 64 + 1 + 24, 0);
    bytes[0x28..0x30].copy_from_slice(&64_u64.to_le_bytes());
    bytes[0x3a..0x3c].copy_from_slice(&64_u16.to_le_bytes());
    bytes[0x3c..0x3e].copy_from_slice(&3_u16.to_le_bytes());
    // A string table and a symbol table containing the mandatory null symbol.
    bytes[132..136].copy_from_slice(&SHT_STRTAB.to_le_bytes());
    bytes[152..160].copy_from_slice(&256_u64.to_le_bytes());
    bytes[160..168].copy_from_slice(&1_u64.to_le_bytes());
    bytes[196..200].copy_from_slice(&SHT_SYMTAB.to_le_bytes());
    bytes[216..224].copy_from_slice(&257_u64.to_le_bytes());
    bytes[224..232].copy_from_slice(&24_u64.to_le_bytes());
    bytes[232..236].copy_from_slice(&1_u32.to_le_bytes());
    bytes[248..256].copy_from_slice(&24_u64.to_le_bytes());
    bytes
}

#[test]
fn a_non_elf_or_truncated_or_big_endian_input_is_refused() {
    for bytes in [
        b"not an object".as_slice(),
        b"\x7fELF\x02\x01",
        b"\x7fELF\x02\x02",
    ] {
        assert!(read(bytes).is_err());
    }
}

#[test]
fn retains_the_aros_elf_identity() {
    let mut object = header(2);
    object[7] = OS_ABI_AROS;
    object[8] = AROS_ABI_VERSION;
    let parsed = read(&object).unwrap();
    assert_eq!(parsed.class, Class::Elf64);
    assert_eq!(parsed.os_abi, OS_ABI_AROS);
    assert_eq!(parsed.abi_version, AROS_ABI_VERSION);
}

#[test]
fn measures_machine_type_and_flags_for_both_widths() {
    for (class, flag_offset) in [(1, 0x24), (2, 0x30)] {
        let mut bytes = header(class);
        bytes[0x10..0x12].copy_from_slice(&2_u16.to_le_bytes());
        bytes[0x12..0x14].copy_from_slice(&243_u16.to_le_bytes());
        bytes[flag_offset..flag_offset + 4].copy_from_slice(&5_u32.to_le_bytes());
        let object = read(&bytes).unwrap();
        assert_eq!((object.kind, object.machine, object.flags), (2, 243, 5));
        bytes[0x12..0x14].copy_from_slice(&62_u16.to_le_bytes());
        bytes[flag_offset..flag_offset + 4].copy_from_slice(&3_u32.to_le_bytes());
        let different = read(&bytes).unwrap();
        assert_eq!((different.machine, different.flags), (62, 3));
    }
}

#[test]
fn retains_virtual_section_addresses_for_both_widths() {
    for class in [1, 2] {
        let mut bytes = header(class);
        let (header_size, stride, stride_offset, count_offset) = if class == 1 {
            (52_usize, 40_usize, 0x2e, 0x30)
        } else {
            (64, 64, 0x3a, 0x3c)
        };
        bytes.resize(header_size + 2 * stride, 0);
        bytes[stride_offset..stride_offset + 2].copy_from_slice(&(stride as u16).to_le_bytes());
        bytes[count_offset..count_offset + 2].copy_from_slice(&2_u16.to_le_bytes());
        if class == 1 {
            bytes[0x20..0x24].copy_from_slice(&(header_size as u32).to_le_bytes());
            let offset = header_size + stride + 0xc;
            bytes[offset..offset + 4].copy_from_slice(&0x4ff0_0100_u32.to_le_bytes());
        } else {
            bytes[0x28..0x30].copy_from_slice(&(header_size as u64).to_le_bytes());
            let offset = header_size + stride + 0x10;
            bytes[offset..offset + 8].copy_from_slice(&0x1_4ff00100_u64.to_le_bytes());
        }
        let parsed = read(&bytes).unwrap();
        assert_eq!(parsed.sections[0].address, 0);
        assert_eq!(
            parsed.sections[1].address,
            if class == 1 {
                0x4ff0_0100
            } else {
                0x1_4ff0_0100
            }
        );
    }
}

#[test]
fn validates_header_version_size_and_absent_table_consistency() {
    for class in [1, 2] {
        let (size_offset, stride_offset, count_offset, stride) = if class == 1 {
            (0x28, 0x2e, 0x30, 40_u16)
        } else {
            (0x34, 0x3a, 0x3c, 64_u16)
        };
        let mut bytes = header(class);
        bytes[stride_offset..stride_offset + 2].copy_from_slice(&stride.to_le_bytes());
        assert!(read(&bytes).is_ok(), "absent table may retain entry size");
        for offset in [6, 0x14, size_offset] {
            let mut invalid = bytes.clone();
            invalid[offset] = 0;
            assert!(read(&invalid).is_err(), "header offset {offset}");
        }
        bytes[count_offset] = 1;
        assert!(read(&bytes).is_err());
    }
}

#[test]
fn rejects_section_table_offsets_strides_and_counts_before_allocation() {
    assert_eq!(read(&section_table()).unwrap().sections.len(), 3);
    for offset in [u64::MAX, 280, 64] {
        let mut bytes = section_table();
        bytes[0x28..0x30].copy_from_slice(&offset.to_le_bytes());
        if offset == 64 {
            bytes[0x3a..0x3c].copy_from_slice(&63_u16.to_le_bytes());
        }
        assert!(read(&bytes).is_err());
    }
    for count in [u64::MAX, 65_537, 5] {
        let mut bytes = section_table();
        bytes[0x3c..0x3e].fill(0);
        bytes[96..104].copy_from_slice(&count.to_le_bytes());
        assert!(read(&bytes).is_err(), "extended section count {count}");
    }
    let mut extended = section_table();
    extended[0x3c..0x3e].fill(0);
    extended[96..104].copy_from_slice(&3_u64.to_le_bytes());
    assert_eq!(read(&extended).unwrap().sections.len(), 3);
}

#[test]
fn rejects_invalid_symbol_geometry_and_links_before_allocation() {
    assert_eq!(read(&section_table()).unwrap().symbols.len(), 1);
    for (at, value) in [
        (216, u64::MAX),
        (224, u64::MAX),
        (224, 23),
        (248, 0),
        (248, 1),
        (248, 25),
    ] {
        let mut bytes = section_table();
        bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
        assert!(read(&bytes).is_err(), "symbol geometry {at}:{value}");
    }
    let mut bytes = section_table();
    bytes[232..236].copy_from_slice(&3_u32.to_le_bytes());
    assert!(read(&bytes).is_err());
    bytes[232..236].copy_from_slice(&0_u32.to_le_bytes());
    assert!(read(&bytes).is_err(), "null section is not a string table");
}

#[test]
fn reserved_section_indices_require_extended_encoding() {
    for (offset, value) in [
        (0x3c, 0xff00_u16),
        (0x3c, 0xffff),
        (0x3e, 0xff00),
        (0x3e, 0xfffe),
    ] {
        let mut bytes = section_table();
        bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        assert!(
            read(&bytes)
                .unwrap_err()
                .to_string()
                .contains("extended encoding")
        );
    }
}

#[test]
fn repeated_string_offsets_cannot_amplify_name_allocations() {
    let mut bytes = header(2);
    let payload = 64 + 13 * 64;
    bytes.resize(payload + 1026, b'a');
    bytes[64..payload].fill(0);
    bytes[0x28..0x30].copy_from_slice(&64_u64.to_le_bytes());
    bytes[0x3a..0x3c].copy_from_slice(&64_u16.to_le_bytes());
    bytes[0x3c..0x3e].copy_from_slice(&13_u16.to_le_bytes());
    bytes[0x3e..0x40].copy_from_slice(&1_u16.to_le_bytes());
    bytes[132..136].copy_from_slice(&SHT_STRTAB.to_le_bytes());
    bytes[152..160].copy_from_slice(&(payload as u64).to_le_bytes());
    bytes[160..168].copy_from_slice(&1026_u64.to_le_bytes());
    bytes[payload] = 0;
    *bytes.last_mut().unwrap() = 0;
    assert!(read(&bytes).is_ok());
    for index in 1..13 {
        bytes[64 + index * 64..68 + index * 64].copy_from_slice(&1_u32.to_le_bytes());
    }
    assert!(
        read(&bytes)
            .unwrap_err()
            .to_string()
            .contains("name allocation budget")
    );
}

#[test]
fn invalid_or_unterminated_names_fail_instead_of_becoming_empty() {
    let mut budget = NameBudget::new(64);
    assert_eq!(budget.read(b"\0valid\0", 1).unwrap(), "valid");
    assert!(budget.read(b"\0valid\0", 99).is_err());
    assert!(budget.read(b"\0unterminated", 1).is_err());
}

// Two symbols, one of which uses a section index beyond the 16-bit range.
// The index table is intentionally after the symbol table in both classes.
fn large_object(class: u8) -> Vec<u8> {
    let mut b = header(class);
    let (base, stride, sym, offset, size, link, entsize, shndx) = if class == 1 {
        b[0x20..0x24].copy_from_slice(&52_u32.to_le_bytes());
        b[0x2e..0x30].copy_from_slice(&40_u16.to_le_bytes());
        b[0x32..0x34].copy_from_slice(&SHN_XINDEX.to_le_bytes());
        (52, 40, 16, 16, 20, 24, 36, 14)
    } else {
        b[0x28..0x30].copy_from_slice(&64_u64.to_le_bytes());
        b[0x3a..0x3c].copy_from_slice(&64_u16.to_le_bytes());
        b[0x3e..0x40].copy_from_slice(&SHN_XINDEX.to_le_bytes());
        (64, 64, 24, 24, 32, 40, 56, 6)
    };
    let data = base + 65_538 * stride;
    let indices = data + 2 * sym;
    b.resize(indices + 9, 0);
    let mut word = |section, field, value: usize| {
        let start = base + section * stride + field;
        b[start..start + 4].copy_from_slice(&u32::try_from(value).unwrap().to_le_bytes());
    };
    word(0, size, 65_538);
    word(0, link, 65_537);
    word(1, 4, 2);
    word(1, link, 65_537);
    word(1, offset, data);
    word(1, size, 2 * sym);
    word(1, entsize, sym);
    word(2, 4, 18);
    word(2, link, 1);
    word(2, offset, indices);
    word(2, size, 8);
    word(2, entsize, 4);
    word(65_537, 4, 3);
    word(65_537, offset, indices + 8);
    word(65_537, size, 1);
    b[data + sym + shndx..data + sym + shndx + 2].copy_from_slice(&SHN_XINDEX.to_le_bytes());
    b[indices + 4..indices + 8].copy_from_slice(&65_536_u32.to_le_bytes());
    b
}

#[test]
fn extended_section_and_symbol_indices_round_trip_without_truncation() {
    for class in [1, 2] {
        let object = read(&large_object(class)).unwrap();
        assert_eq!(object.sections[65_537].index, 65_537);
        assert_eq!(object.symbols[1].home, Home::Section(65_536));
    }
}

#[test]
fn rejects_missing_misaligned_duplicate_or_inconsistent_symbol_indices() {
    let mut bytes = large_object(2);
    let end = bytes.len();
    for (offset, value) in [
        (196, 0u32),
        (232, 2),
        (248, 8),
        (224, 4),
        (216, u32::MAX),
        (end - 9, 1),
        (end - 5, 0),
        (end - 5, 65_538),
    ] {
        let saved = bytes[offset..offset + 4].to_vec();
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        assert!(read(&bytes).is_err(), "accepted {offset} = {value}");
        bytes[offset..offset + 4].copy_from_slice(&saved);
    }
    bytes.copy_within(192..256, 256);
    assert!(read(&bytes).is_err());
}
