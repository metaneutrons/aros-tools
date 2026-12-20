//! The library-version markers, and why they have to become data.
//!
//! `AROS_LIBREQ(bname, ver)` emits `__aros_libreq_<bname>.<ver>` as a weak
//! absolute symbol whose value is the version
//! (`compiler/include/aros/symbolsets.h:158`). The code does not read that
//! symbol. genmodule's generated `InitLib` reads the *unversioned* name as
//! memory:
//!
//! ```text
//! movzwl 0x26(%rdx), %eax          ; SysBase->lib_Version
//! cmpl   %eax, (%rip)              ; R_X86_64_PC32 __aros_libreq_SysBase - 4
//! ```
//!
//! `collect_libs` (`tools/collect-aros/backend-generic.c:64`) and `emit_libs`
//! (`gensets.c:167`) are what connect the two: the second linker pass emits
//! `PROVIDE(__aros_libreq_<base> = .); LONG(<version>)`, so the unversioned name
//! becomes the address of a word holding the required version.
//!
//! Without it nothing defines the unversioned symbol, the operand address is 0,
//! and the check faults with CR2=0 -- which is exactly where this build's boot
//! stopped once the symbol sets worked. 1210 of 1238 built artefacts reference a
//! marker, so this is the whole tree.
//!
//! One deliberate divergence. The reference prepends a node per `nm` line and
//! `PROVIDE` binds the name to the first one emitted, so where several
//! requirements for one base meet in a single link -- the kickstart has SysBase
//! at 0, 33, 36 and 50 -- which version wins is symbol-table order. The maximum
//! is what the check actually needs, because it has to satisfy every
//! requirement, so that is what this takes. A base with more than one version in
//! one link is logged after verifying the emitted words and bindings.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use anyhow::{ensure, Context, Result};
use aros_common::elf::{Binding, Home, Object, Symbol};

const PREFIX: &str = "__aros_libreq_";

/// One base's version requirement, resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    /// The unversioned symbol name, e.g. `__aros_libreq_SysBase`.
    pub symbol: String,
    /// The version to publish.
    pub version: u32,
}

/// Whether a symbol is one the reference's `nm` filter would accept.
///
/// It takes `A`, `W` and `V` -- a global or weak *absolute* -- for the versioned
/// form, and `w`, a weak *undefined*, for a bare reference with no stated
/// version. A local absolute is `a` and is not accepted, which matters: the
/// kickstart's members have had their markers localised by the time the
/// kickstart itself is linked (`scripts/kickstart/localise-symbols.py` covers
/// `__aros_lib*`), and each member already carries its own definition from its
/// own pass. Re-publishing them at the kickstart level would bind one member's
/// requirement to another's.
fn eligible(symbol: &Symbol) -> bool {
    if !symbol.name.starts_with(PREFIX) {
        return false;
    }
    match symbol.home {
        Home::Absolute => symbol.binding != Binding::Local,
        Home::Undefined => symbol.binding == Binding::Weak,
        Home::Section(_) | Home::Reserved(_) => false,
    }
}

/// Keep successful reductions separate from entries the linker cannot represent.
#[derive(Debug, Default)]
pub struct Collection {
    pub requirements: Vec<Requirement>,
    pub skipped: Vec<String>,
    pub merged: Vec<String>,
}

pub fn discover_for_layout(symbols: &[Symbol], layout: crate::sets::Layout) -> Collection {
    let mut collection = Collection::default();
    let mut seen: BTreeMap<String, Vec<u32>> = BTreeMap::new();

    for symbol in symbols.iter().filter(|symbol| eligible(symbol)) {
        let rest = &symbol.name[PREFIX.len()..];
        // The first dot after the prefix separates the base from the version;
        // a library base name never contains one.
        let (base, version) = if let Some((base, suffix)) = rest.split_once('.') {
            if let Ok(version) = suffix.parse::<u32>() {
                (base, version)
            } else {
                collection
                    .skipped
                    .push(format!("{}: `{suffix}` is not a version", symbol.name));
                continue;
            }
        } else {
            (rest, 0)
        };
        if base.is_empty() {
            collection
                .skipped
                .push(format!("{}: no library base in the name", symbol.name));
            continue;
        }
        seen.entry(format!("{PREFIX}{base}"))
            .or_default()
            .push(version);
    }

    // collect-aros prepends nm records. KOBJs retain every marker,
    // including the bare weak reference alongside an explicit .0.
    // Order versions numerically so the first PROVIDE always binds the
    // strongest requirement, even for .9 and .10.
    let kernel = matches!(layout, crate::sets::Layout::Kernel);
    let mut groups: Vec<_> = seen.into_iter().collect();
    if kernel {
        groups.reverse();
    }
    for (symbol, mut versions) in groups {
        versions.sort_unstable();
        if kernel {
            collection
                .requirements
                .extend(versions.iter().rev().map(|&version| Requirement {
                    symbol: symbol.clone(),
                    version,
                }));
        }
        versions.dedup();
        let version = *versions.last().unwrap_or(&0);
        // Reported only when two or more *stated* requirements meet, which is
        // where the choice is a choice. `[0, 36]` is the ordinary shape --
        // genmodule emits AROS_LIBREQ(base, 0) for a caller that names no
        // minimum -- and reporting it would bury the real cases: across the
        // tree it accounts for 2529 of the 2529 lines this used to print.
        if versions.iter().filter(|version| **version != 0).count() > 1 {
            collection.merged.push(format!(
                "{symbol}: {versions:?} are all required here, publishing {version}"
            ));
        }
        if !kernel {
            collection
                .requirements
                .push(Requirement { symbol, version });
        }
    }
    collection
}

/// The script appends one aligned LONG per requirement at the end of the selected output section.
/// PROVIDE creates a symbol only when referenced. Check even the anonymous
/// words and require referenced bases to resolve to their own section offset.
pub fn verify_words(
    input: &Object,
    output: &Object,
    bytes: &[u8],
    requirements: &[Requirement],
    section_name: &str,
) -> Result<()> {
    ensure!(
        output.kind == 1 && output.machine == input.machine && output.class == input.class,
        "unexpected ELF identity after library collection"
    );
    let mut sections = output.sections.iter().filter(|s| s.name == section_name);
    let section = sections.next().context("missing set section")?;
    ensure!(
        sections.next().is_none() && section.kind == 1 && section.is_alloc(),
        "invalid set section"
    );
    let size = usize::try_from(section.size)?;
    let start = size
        .checked_sub(
            requirements
                .len()
                .checked_mul(4)
                .context("library table overflow")?,
        )
        .context("short set section")?;
    ensure!(start.is_multiple_of(4), "unaligned library requirements");
    let data = bytes
        .get(usize::try_from(section.offset)?..)
        .and_then(|b| b.get(..size))
        .context("truncated set section")?;
    let referenced: BTreeSet<_> = input
        .symbols
        .iter()
        .filter(|s| {
            s.home == Home::Undefined && s.binding != Binding::Local && s.name.starts_with(PREFIX)
        })
        .map(|s| s.name.as_str())
        .collect();
    // `ADD2LIBS(name, ver, ...)` defines the unversioned name itself
    // (`compiler/include/aros/symbolsets.h`). PROVIDE then does not fire, as
    // in the reference (`gensets.c`), and the module's own definition is the
    // one its InitLib check reads. The words are still emitted and checked.
    let explicit: BTreeSet<_> = input
        .symbols
        .iter()
        .filter(|s| {
            matches!(s.home, Home::Section(_))
                && s.binding != Binding::Local
                && s.name.starts_with(PREFIX)
                && !s.name[PREFIX.len()..].contains('.')
        })
        .map(|s| s.name.as_str())
        .collect();
    let mut bindings = BTreeMap::new();
    for symbol in output
        .symbols
        .iter()
        .filter(|s| s.binding != Binding::Local && s.name.starts_with(PREFIX))
    {
        ensure!(
            bindings.insert(symbol.name.as_str(), symbol).is_none(),
            "duplicate library symbol {}",
            symbol.name
        );
    }
    for (i, requirement) in requirements.iter().enumerate() {
        let offset = start + i * 4;
        let name = requirement.symbol.as_str();
        ensure!(
            data[offset..offset + 4] == requirement.version.to_le_bytes(),
            "incorrect minimum version for {name}"
        );
        // Later words are still checked above, but PROVIDE resolves once.
        if i > 0 && requirements[i - 1].symbol == name {
            ensure!(
                requirements[i - 1].version >= requirement.version,
                "weaker first binding for {name}"
            );
            continue;
        }
        if explicit.contains(name) {
            let binding = bindings
                .get(name)
                .with_context(|| format!("lost explicit definition of {name}"))?;
            ensure!(
                binding.home != Home::Section(section.index),
                "explicit definition of {name} was bound to the set section"
            );
            continue;
        }
        if let Some(binding) = bindings.get(name) {
            ensure!(
                binding.home == Home::Section(section.index)
                    && binding.value == u64::try_from(offset)?,
                "incorrect version binding for {name}"
            );
        } else {
            ensure!(
                !referenced.contains(name),
                "missing version binding for {name}"
            );
        }
    }
    Ok(())
}

/// The script lines that publish the requirements.
///
/// `LONG` regardless of the ELF class, as `emit_libs` writes it: the generated
/// check reads the word with a 32-bit `cmpl`, so the width is the check's, not
/// the pointer's.
pub fn script(requirements: &[Requirement]) -> String {
    let mut out = String::new();
    for requirement in requirements {
        let _ = writeln!(out, "    . = ALIGN(4);");
        let _ = writeln!(out, "    PROVIDE({} = .);", requirement.symbol);
        let _ = writeln!(out, "    LONG({})", requirement.version);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn discover(symbols: &[Symbol]) -> Collection {
        discover_for_layout(symbols, crate::sets::Layout::Module)
    }

    #[test]
    fn kernel_keeps_all_words_with_strongest_binding_first() {
        let mut bare = absolute("__aros_libreq_SysBase");
        bare.home = Home::Undefined;
        let found = discover_for_layout(
            &[
                bare,
                absolute("__aros_libreq_SysBase.0"),
                absolute("__aros_libreq_SysBase.9"),
                absolute("__aros_libreq_SysBase.10"),
                absolute("__aros_libreq_KernelBase.4"),
            ],
            crate::sets::Layout::Kernel,
        );
        assert_eq!(
            found
                .requirements
                .iter()
                .map(|r| r.version)
                .collect::<Vec<_>>(),
            [10, 9, 0, 0, 4]
        );
    }

    fn absolute(name: &str) -> Symbol {
        Symbol {
            name: name.to_owned(),
            value: 0,
            size: 0,
            home: Home::Absolute,
            binding: Binding::Weak,
        }
    }

    #[test]
    fn the_highest_requirement_for_a_base_is_the_one_published() {
        let Collection {
            requirements: found,
            skipped,
            merged: reported,
        } = discover(&[
            absolute("__aros_libreq_SysBase.33"),
            absolute("__aros_libreq_SysBase.50"),
            absolute("__aros_libreq_SysBase.0"),
        ]);
        assert!(skipped.is_empty());
        assert_eq!(
            found,
            [Requirement {
                symbol: "__aros_libreq_SysBase".to_owned(),
                version: 50
            }]
        );
        assert_eq!(reported.len(), 1, "{reported:?}");
        assert!(reported[0].contains("publishing 50"), "{reported:?}");
    }

    #[test]
    fn the_ordinary_zero_and_one_version_pair_is_not_reported() {
        let collection = discover(&[
            absolute("__aros_libreq_DOSBase.0"),
            absolute("__aros_libreq_DOSBase.36"),
        ]);
        assert_eq!(collection.requirements[0].version, 36);
        assert!(collection.skipped.is_empty());
        assert!(collection.merged.is_empty());
    }

    #[test]
    fn a_bare_weak_reference_asks_for_version_zero() {
        let symbol = Symbol {
            name: "__aros_libreq_GfxBase".to_owned(),
            value: 0,
            size: 0,
            home: Home::Undefined,
            binding: Binding::Weak,
        };
        let collection = discover(&[symbol]);
        assert!(collection.skipped.is_empty());
        assert!(collection.merged.is_empty());
        assert_eq!(collection.requirements[0].version, 0);
        assert_eq!(collection.requirements[0].symbol, "__aros_libreq_GfxBase");
    }

    #[test]
    fn a_localised_marker_is_left_alone() {
        let mut symbol = absolute("__aros_libreq_SysBase.33");
        symbol.binding = Binding::Local;
        let collection = discover(&[symbol]);
        assert!(collection.requirements.is_empty());
        assert!(collection.skipped.is_empty());
        assert!(collection.merged.is_empty());
    }

    #[test]
    fn an_unrelated_symbol_is_ignored() {
        let collection = discover(&[absolute("__aros_set_INITLIB_cpu_Init")]);
        assert!(collection.requirements.is_empty());
        assert!(collection.skipped.is_empty());
        assert!(collection.merged.is_empty());
    }

    #[test]
    fn a_suffix_that_is_not_a_version_is_reported() {
        let collection = discover(&[absolute("__aros_libreq_SysBase.beta")]);
        assert!(collection.requirements.is_empty());
        assert_eq!(collection.skipped.len(), 1);
        assert!(collection.skipped[0].contains("not a version"));
    }

    #[test]
    fn merging_minima_never_hides_invalid_markers() {
        let collection = discover(&[
            absolute("__aros_libreq_SysBase.9"),
            absolute("__aros_libreq_SysBase.12"),
            absolute("__aros_libreq_SysBase.beta"),
            absolute("__aros_libreq_SysBase.4294967296"),
            absolute("__aros_libreq_SysBase.-1"),
        ]);
        assert_eq!(collection.skipped.len(), 3);
        assert_eq!(collection.merged.len(), 1);
        assert_eq!(collection.requirements[0].version, 12);
    }

    #[test]
    fn verified_table_requires_correct_words_and_bound_references() {
        use aros_common::elf::{Class, Section};
        let mut reference = absolute("__aros_libreq_B");
        reference.home = Home::Undefined;
        let input = Object {
            class: Class::Elf32,
            kind: 1,
            machine: 243,
            flags: 0,
            os_abi: 15,
            abi_version: 1,
            symbols: vec![
                reference.clone(),
                absolute("__aros_libreq_A.9"),
                absolute("__aros_libreq_A.12"),
                absolute("__aros_libreq_B.33"),
            ],
            sections: Vec::new(),
        };
        let requirements = discover(&input.symbols).requirements;
        let mut output = input.clone();
        output.sections.push(Section {
            index: 1,
            name: ".aros.sets".to_owned(),
            kind: 1,
            flags: 2,
            address: 0x1000,
            offset: 4,
            size: 12,
            align: 4,
            link: 0,
            entsize: 0,
        });
        reference.home = Home::Section(1);
        reference.value = 8;
        output.symbols = vec![reference];
        let mut bytes = [0, 0, 0, 0, 0, 0, 0, 0, 12, 0, 0, 0, 33, 0, 0, 0];
        let check = |object: &Object, bytes: &[u8]| {
            verify_words(&input, object, bytes, &requirements, ".aros.sets")
        };
        check(&output, &bytes).unwrap();
        assert!(check(&output, &bytes[..15]).is_err());
        bytes[8] = 9;
        assert!(check(&output, &bytes).is_err());
        bytes[8] = 12;
        output.symbols[0].value = 4;
        assert!(check(&output, &bytes).is_err());
        output.symbols.clear();
        assert!(check(&output, &bytes).is_err());
    }

    #[test]
    fn an_explicit_add2libs_definition_wins_over_provide() {
        use aros_common::elf::{Class, Section};
        // gallium_init.c: ADD2LIBS("dos.library", 0, ...) defines the bare
        // name in .rodata, while linked libamiga members require .36.
        let mut explicit = absolute("__aros_libreq_DOSBase");
        explicit.home = Home::Section(2);
        explicit.value = 0x38;
        let input = Object {
            class: Class::Elf64,
            kind: 1,
            machine: 62,
            flags: 0,
            os_abi: 15,
            abi_version: 1,
            symbols: vec![explicit.clone(), absolute("__aros_libreq_DOSBase.36")],
            sections: Vec::new(),
        };
        let requirements = discover(&input.symbols).requirements;
        assert_eq!(requirements.len(), 1);
        assert_eq!(requirements[0].version, 36);
        let mut output = input.clone();
        output.sections.push(Section {
            index: 1,
            name: ".aros.sets".to_owned(),
            kind: 1,
            flags: 2,
            address: 0x1000,
            offset: 0,
            size: 4,
            align: 4,
            link: 0,
            entsize: 0,
        });
        output.symbols = vec![explicit.clone()];
        let bytes = [36, 0, 0, 0];
        let check = |object: &Object, bytes: &[u8]| {
            verify_words(&input, object, bytes, &requirements, ".aros.sets")
        };
        check(&output, &bytes).unwrap();
        // The words are still checked.
        assert!(check(&output, &[35, 0, 0, 0]).is_err());
        // The definition may not disappear or end up on the word.
        output.symbols.clear();
        assert!(check(&output, &bytes).is_err());
        let mut moved = explicit;
        moved.home = Home::Section(1);
        moved.value = 0;
        output.symbols = vec![moved];
        assert!(check(&output, &bytes).is_err());
    }

    #[test]
    fn the_script_provides_the_name_and_the_word() {
        let text = script(&[Requirement {
            symbol: "__aros_libreq_SysBase".to_owned(),
            version: 50,
        }]);
        assert!(
            text.contains("PROVIDE(__aros_libreq_SysBase = .);"),
            "{text}"
        );
        assert!(text.contains("LONG(50)"), "{text}");
    }
}
