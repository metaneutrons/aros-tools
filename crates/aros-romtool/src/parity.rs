//! Differential qualification of two actual native core/package pairs.
//! Compare symbol addresses and relocation offsets independently of symbol indices.
//! Preserve the multiplicity of relocation types and their symbolic targets.
use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{bail, ensure, Context, Result};
use object::{
    Object, ObjectSection, ObjectSegment, ObjectSymbol, RelocationTarget, SectionFlags,
    SegmentFlags,
};

type Inventory = BTreeMap<String, usize>;

fn record(items: &mut Inventory, fact: String) {
    *items.entry(fact).or_default() += 1;
}

fn compare(label: &str, reference: &Inventory, candidate: &Inventory) -> Result<()> {
    let mut differences = Vec::new();
    let mut count = 0;
    for key in reference
        .keys()
        .chain(candidate.keys().filter(|k| !reference.contains_key(*k)))
    {
        let a = reference.get(key).copied().unwrap_or_default();
        let b = candidate.get(key).copied().unwrap_or_default();
        if a != b {
            count += 1;
            if differences.len() < 12 {
                differences.push(format!("{key} {a} -> {b}"));
            }
        }
    }
    ensure!(
        count == 0,
        "{label}: {count} differences, first {}: {}",
        differences.len(),
        differences.join(", ")
    );
    Ok(())
}

// objcopy names binary input symbols after the absolute input path.
// Normalize only the triplet whose range contains the exact package bytes.
fn package_prefix<'a>(file: &object::File<'a>, package: &[u8]) -> Result<&'a str> {
    let mut found = None;
    for symbol in file.symbols() {
        let name = symbol.name()?;
        if !name.starts_with("_binary_") {
            continue;
        }
        let Some(prefix) = name.strip_suffix("_start") else {
            continue;
        };
        let Some(index) = symbol.section_index() else {
            continue;
        };
        let section = file.section_by_index(index)?;
        let size = package.len() as u64;
        if section.data_range(symbol.address(), size)? != Some(package) {
            continue;
        }
        ensure!(
            file.symbol_by_name(&format!("{prefix}_size")).is_some_and(
                |s| s.address() == size && s.section() == object::SymbolSection::Absolute
            ),
            "bad package size symbol"
        );
        let end = symbol
            .address()
            .checked_add(size)
            .context("package address overflow")?;
        ensure!(
            file.symbol_by_name(&format!("{prefix}_end"))
                .is_some_and(|s| s.address() == end && s.section_index() == Some(index)),
            "bad package end symbol"
        );
        ensure!(
            found.replace(prefix).is_none(),
            "ambiguous embedded package"
        );
    }
    found.context("no package start symbol matched embedded bytes")
}

fn inspect(bytes: &[u8], package: Option<&[u8]>) -> Result<Inventory> {
    let file = object::File::parse(bytes)?;
    let core = package.is_some();
    let prefix = package
        .map(|data| package_prefix(&file, data))
        .transpose()?;
    let mut facts = Inventory::new();
    let expected = if core {
        object::ObjectKind::Executable
    } else {
        object::ObjectKind::Relocatable
    };
    ensure!(
        file.format() == object::BinaryFormat::Elf && file.kind() == expected,
        "wrong ELF role"
    );
    record(
        &mut facts,
        format!(
            "{:?} {:?} {:?}",
            file.architecture(),
            file.endianness(),
            file.flags()
        ),
    );
    if core {
        record(&mut facts, format!("entry {:#x}", file.entry()));
        let mut executable = false;
        let mut writable = false;
        let mut end = 0;
        for (i, segment) in file.segments().enumerate() {
            let SegmentFlags::Elf { p_flags, .. } = segment.flags() else {
                bail!("not ELF")
            };
            let p_flags = p_flags.0;
            ensure!(
                p_flags & 3 != 3 && segment.address() >= end,
                "RWX or overlapping segment"
            );
            ensure!(
                segment.data()?.len() as u64 <= segment.size(),
                "segment exceeds memory"
            );
            end = segment
                .address()
                .checked_add(segment.size())
                .context("segment overflow")?;
            executable |= p_flags & 1 != 0 && (segment.address()..end).contains(&file.entry());
            writable |= p_flags & 2 != 0;
            record(
                &mut facts,
                format!(
                    "LOAD {i} {:#x} {p_flags} {} {} {}",
                    segment.address(),
                    segment.align(),
                    segment.size(),
                    segment.file_range().1
                ),
            );
        }
        ensure!(
            executable && writable,
            "missing executable entry or writable data"
        );
    }
    for symbol in file.symbols().filter(|s| s.is_global() || s.is_weak()) {
        let original = symbol.name()?;
        let name = match prefix.and_then(|p| original.strip_prefix(p)) {
            Some("_start") => "_binary_PACKAGE_start",
            Some("_end") => "_binary_PACKAGE_end",
            Some("_size") => "_binary_PACKAGE_size",
            _ => original,
        };
        ensure!(
            !symbol.is_undefined() || symbol.is_weak(),
            "unresolved {name}"
        );
        let home = match symbol.section_index() {
            Some(index) => file.section_by_index(index)?.name()?.to_owned(),
            None => format!("{:?}", symbol.section()),
        };
        if name == "__resident_entry" {
            ensure!(
                home == ".text" && symbol.address() == 0,
                "displaced resident entry"
            );
        }
        record(
            &mut facts,
            format!(
                "symbol {name} {:?} {home} addr={} size={} weak={}",
                symbol.kind(),
                symbol.address(),
                symbol.size(),
                symbol.is_weak()
            ),
        );
    }
    inspect_sections(&file, &mut facts)?;
    Ok(facts)
}

fn version_labels(data: &[u8], facts: &mut Inventory) -> Result<()> {
    // A resident tag may immediately follow a nonzero binary field.
    const MARKER: &[u8] = b"$VER: ";
    for (offset, _) in data
        .windows(MARKER.len())
        .enumerate()
        .filter(|(_, w)| *w == MARKER)
    {
        let bytes = data[offset + MARKER.len()..]
            .split(|b| matches!(b, 0 | 10 | 13))
            .next()
            .unwrap_or_default();
        let text = std::str::from_utf8(bytes)?;
        let label = text
            .rsplit_once(" (")
            .filter(|(_, date)| {
                date.strip_suffix(')').is_some_and(|date| {
                    date.split('.').count() == 3
                        && date.split('.').all(|part| {
                            !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit())
                        })
                })
            })
            .map_or(text, |(value, _)| value);
        record(facts, format!("version {label}"));
    }
    Ok(())
}

#[test]
fn resident_versions_preserve_platform_and_ignore_only_build_dates() {
    let mut facts = Inventory::new();
    version_labels(b"\xff\xff$VER: demo.library 41.4 (14.12.2026)\r\n\0$VER: demo.library 41.4\r\n\0$VER: demo.library 41.4 (platform)\0", &mut facts).unwrap();
    assert_eq!(facts["version demo.library 41.4"], 2);
    assert_eq!(facts["version demo.library 41.4 (platform)"], 1);
}

fn inspect_sections(file: &object::File<'_>, facts: &mut Inventory) -> Result<()> {
    for section in file.sections() {
        let SectionFlags::Elf { sh_flags, .. } = section.flags() else {
            bail!("not ELF")
        };
        if !sh_flags.contains(object::elf::SHF_ALLOC) {
            continue;
        }
        let name = section.name()?;
        version_labels(section.data()?, facts)?;
        record(
            facts,
            format!(
                "section {name} {} {:?} {} {}",
                sh_flags.0,
                section.kind(),
                section.size(),
                section.align()
            ),
        );
        for (offset, rel) in section.relocations() {
            ensure!(offset <= section.size(), "relocation past {name}");
            let target = match rel.target() {
                RelocationTarget::Symbol(idx) => {
                    let s = file.symbol_by_index(idx)?;
                    if s.is_local() {
                        if let Some(i) = s.section_index() {
                            file.section_by_index(i)?.name()?
                        } else {
                            s.name()?
                        }
                    } else {
                        s.name()?
                    }
                }
                RelocationTarget::Section(idx) => file.section_by_index(idx)?.name()?,
                RelocationTarget::Absolute => "ABS",
                _ => bail!("unknown relocation target"),
            };
            record(
                facts,
                format!(
                    "rel {name} {offset} {:?} {target} addend={}",
                    rel.flags(),
                    rel.addend()
                ),
            );
        }
    }
    Ok(())
}

fn read(key: &str) -> Result<Vec<u8>> {
    let path = PathBuf::from(std::env::var_os(key).with_context(|| format!("set {key}"))?);
    std::fs::read(&path).with_context(|| path.display().to_string())
}

#[test]
#[ignore = "requires independent native and CMake core ELFs and their embedded packages"]
fn native_parity() -> Result<()> {
    let mut builds = Vec::new();
    for label in ["METAMAKE", "CMAKE"] {
        let core = read(&format!("AROS_TEST_{label}_CORE"))?;
        let package = read(&format!("AROS_TEST_{label}_PACKAGE"))?;
        let members = crate::pkg::parse(&package)?;
        ensure!(!members.is_empty(), "empty {label} package");
        let matches = core
            .iter()
            .enumerate()
            .filter(|(i, b)| **b == package[0] && core[*i..].starts_with(&package))
            .count();
        ensure!(matches == 1, "{label} package occurs {matches} times");
        builds.push((inspect(&core, Some(&package))?, members));
    }
    let (a, b) = (&builds[0], &builds[1]);
    ensure!(a.1.len() == b.1.len(), "different member counts");
    let mut errors = Vec::new();
    if let Err(e) = compare("core", &a.0, &b.0) {
        errors.push(e.to_string());
    }
    for (x, y) in a.1.iter().zip(&b.1) {
        ensure!(
            x.path == y.path,
            "member order or name: {} vs {}",
            x.path,
            y.path
        );
        if let Err(e) = compare(&x.path, &inspect(&x.data, None)?, &inspect(&y.data, None)?) {
            errors.push(e.to_string());
        }
    }
    ensure!(errors.is_empty(), "{}", errors.join("\n"));
    Ok(())
}

#[test]
fn rejects_missing_and_duplicate_facts() {
    let one = Inventory::from([("edge".to_owned(), 1)]);
    let two = Inventory::from([("edge".to_owned(), 2)]);
    assert!(compare("duplicate", &one, &two).is_err());
    assert!(compare("missing", &two, &one).is_err());
    assert!(compare("added", &Inventory::new(), &one).is_err());
}
