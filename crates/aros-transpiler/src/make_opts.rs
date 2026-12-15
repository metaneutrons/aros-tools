//! Architecture option files pulled in with `-include .../make.opts`.
//!
//! A module can be tuned per architecture without touching its mmakefile:
//!
//! ```text
//! -include $(SRCDIR)/arch/all-$(ARCH)/timer/make.opts
//! -include $(SRCDIR)/arch/$(CPU)-$(ARCH)/timer/make.opts
//! ```
//!
//! `arch/all-pc/timer/make.opts` is the reason `struct TimerBase` has its
//! `tb_vblank_timerequest` field on PC: the file sets `-DUSE_VBLANK_EMU`, and
//! `rom/timer/timer_intern.h` declares the field under that guard. Skipping
//! these files makes the declaration vanish and `arch/all-pc/timer/timer_init.c`
//! fail to compile.
//!
//! The transpiler cannot know the target, so the paths are globbed against the
//! tree and each hit is tagged with the architecture it belongs to. CMake keeps
//! the tags that apply, the same arrangement as `%set_archincludes` and
//! `%build_archspecific`.
//!
//! Files containing Make conditionals are skipped and reported: the flag
//! collectors do not evaluate `ifeq`, so they would otherwise apply a branch
//! that was never taken. Three files in the tree are affected, all for hosted
//! ports.

use aros_common::read_source;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// One resolved `make.opts` file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MakeOptsFile {
    /// Architecture tag, or `None` for a file that always applies (one included
    /// through `$(CURDIR)`).
    pub tag: Option<String>,
    /// Path relative to the source root.
    pub path: String,
}

/// The architecture tags that apply to one target, most specific first.
///
/// Mirrors `AROS_ARCH_INCLUDE_TAGS` in cmake/AROS.cmake:1204, which is the
/// authority; the two must agree or a tagged flag applies on one side only.
#[must_use]
pub fn active_arch_tags(platform: Option<&str>, cpu: Option<&str>) -> Vec<String> {
    let mut tags = Vec::new();
    if let (Some(platform), Some(cpu)) = (platform, cpu) {
        if !platform.is_empty() && !cpu.is_empty() {
            tags.push(format!("{platform}-{cpu}"));
        }
    }
    for value in [platform, cpu].into_iter().flatten() {
        if !value.is_empty() {
            tags.push(value.to_owned());
        }
    }
    tags.push("native".to_owned());
    tags
}

/// Derives the architecture tag from an `arch/<a>-<b>` directory name.
///
/// Matches the tag forms used by `%set_archincludes`: a wildcard half drops out,
/// and a fully qualified directory becomes `<platform>-<cpu>`.
fn tag_from_arch_dir(dir: &str) -> Option<String> {
    let (a, b) = dir.split_once('-')?;
    if a.is_empty() || b.is_empty() {
        return None;
    }
    match (a, b) {
        ("all", other) | (other, "all") => Some(other.to_owned()),
        // Directories are <cpu>-<platform>, tags are <platform>-<cpu>.
        (cpu, platform) => Some(format!("{platform}-{cpu}")),
    }
}

/// Turns a Make path into a glob pattern, or `None` if it cannot be handled.
///
/// `$(SRCDIR)` and `$(CURDIR)` resolve; the target parameters become `*` so the
/// pattern can be matched against the tree.
fn to_glob_at(
    raw: &str,
    root: &Path,
    rel_dir: &str,
    local: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let mut out = String::with_capacity(raw.len() + 16);
    let mut rest = raw;
    while let Some(start) = rest.find("$(") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let end = after.find(')')?;
        match &after[..end] {
            "SRCDIR" | "TOP" => out.push_str(&root.to_string_lossy()),
            "CURDIR" => out.push_str(rel_dir),
            // Target parameters: matched against the tree instead of guessed.
            "ARCH"
            | "CPU"
            | "FAMILY"
            | "AROS_TARGET_VARIANT"
            | "AROS_TARGET_ARCH"
            | "AROS_TARGET_PLATFORM"
            | "AROS_TARGET_CPU" => out.push('*'),
            name => {
                let value = local(name)?;
                // Local assignments are literal path fragments. In particular
                // they may not inject a glob, an absolute path or traversal.
                let path =
                    crate::genmodule_header_rules::safe_relative_directory(Path::new(&value))
                        .ok()?;
                if path.is_empty() || path != value {
                    return None;
                }
                out.push_str(&path);
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    // A variant directory may be absent, which leaves an empty path element.
    Some(out.replace("//", "/"))
}

/// Reads the `-include` lines of one `mmakefile.src` and resolves them.
///
/// Returns the files that apply plus, for reporting, the patterns that could
/// not be resolved and the files skipped for holding conditionals.
#[must_use]
pub fn collect_make_opts(
    content: &str,
    rel_dir: &Path,
    root: &Path,
) -> (Vec<MakeOptsFile>, Vec<String>) {
    let mut joined = crate::parser::join_continuations(content);
    collect_joined_make_opts(&mut joined, rel_dir, root, false)
}

// Fold literal appends to the same flag variable onto one logical line.
// This keeps the original declaration positions and Make's assignment order,
// including later replacements. Do not collapse different variable flavours.
fn literal_flag_appends(body: &str) -> Option<String> {
    use crate::make_vars::{strip_make_comment, variable_assignment, AssignmentKind};
    let joined = crate::parser::join_continuations(body);
    let mut variable = None;
    let mut values = Vec::new();
    for line in joined.lines() {
        if strip_make_comment(line).trim().is_empty() {
            continue;
        }
        let (name, value, kind) = variable_assignment(line)?;
        if kind != AssignmentKind::Append
            || !matches!(name, "USER_CPPFLAGS" | "USER_CFLAGS" | "USER_CXXFLAGS")
            || variable.is_some_and(|previous| name != previous)
            || value.contains(['$', '`', ';', '\\'])
            || line.starts_with('\t')
        {
            return None;
        }
        variable = Some(name);
        values.push(value);
    }
    Some(format!("{} += {}", variable?, values.join(" ")))
}

pub(crate) fn collect_joined_make_opts(
    joined: &mut String,
    rel_dir: &Path,
    root: &Path,
    positional: bool,
) -> (Vec<MakeOptsFile>, Vec<String>) {
    let rel = rel_dir.to_string_lossy().replace('\\', "/");
    let mut out: Vec<MakeOptsFile> = Vec::new();
    let mut skipped = Vec::new();

    if !joined.contains("make.opts") {
        return (out, skipped);
    }
    let mut projections = Vec::new();
    let (scope, states) = crate::make_vars::collect_vars_impl(joined, None);
    for (index, line) in joined.lines().enumerate() {
        if line.starts_with('\t') {
            continue;
        }
        let trimmed = line.trim();
        let Some(raw) = trimmed
            .strip_prefix("-include ")
            .or_else(|| trimmed.strip_prefix("include "))
        else {
            continue;
        };
        let raw = raw.trim();
        if !raw.ends_with("make.opts") {
            continue;
        }

        let local = |name: &str| {
            if states[index] != crate::make_vars::ConditionalTruth::True
                || scope.conditionally_assigned_before(name, index)
            {
                return None;
            }
            scope.path_raw_at(name, index)
        };
        let Some(pattern) = to_glob_at(raw, root, &rel, local) else {
            skipped.push(format!("{rel}: {raw}"));
            continue;
        };

        let Ok(paths) = glob::glob(&pattern) else {
            skipped.push(format!("{rel}: {raw}"));
            continue;
        };

        for entry in paths.flatten() {
            let Ok(rel_path) = entry.strip_prefix(root) else {
                continue;
            };
            let rel_str = rel_path.to_string_lossy().replace('\\', "/");

            // The flag collectors do not evaluate conditionals, so a file that
            // has any would be applied unconditionally. Skip and report.
            let Ok(path) = aros_common::canonical_source_file(root, rel_path) else {
                skipped.push(format!("{rel_str}: not an owned source file"));
                continue;
            };
            if let Ok(body) = read_source(&path) {
                if body.lines().any(|l| {
                    let t = l.trim_start();
                    t.starts_with("ifeq")
                        || t.starts_with("ifneq")
                        || t.starts_with("ifdef")
                        || t.starts_with("ifndef")
                }) {
                    skipped.push(format!("{rel_str}: contains Make conditionals"));
                    continue;
                }
                if positional
                    && !pattern.contains(['*', '?', '['])
                    && states[index] == crate::make_vars::ConditionalTruth::True
                    && !rel_str.starts_with("arch/")
                {
                    if let Some(flags) = literal_flag_appends(&body) {
                        projections.push((index, flags));
                        continue;
                    }
                }
            } else {
                skipped.push(format!("{rel_str}: cannot read option file"));
                continue;
            }

            // The tag comes from the arch/<a>-<b> element, when there is one.
            let mut comps = rel_str.split('/');
            let tag = if comps.next() == Some("arch") {
                comps.next().and_then(tag_from_arch_dir)
            } else {
                None
            };

            if !out.iter().any(|f| f.path == rel_str) {
                out.push(MakeOptsFile { tag, path: rel_str });
            }
        }
    }

    if !projections.is_empty() {
        let mut lines: Vec<_> = joined.lines().collect();
        for (index, flags) in &projections {
            lines[*index] = flags;
        }
        let trailing = if joined.ends_with('\n') { "\n" } else { "" };
        *joined = lines.join("\n") + trailing;
    }
    (out, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_glob(raw: &str, root: &Path, rel_dir: &str) -> Option<String> {
        to_glob_at(raw, root, rel_dir, |_| None)
    }

    #[test]
    fn local_directory_is_bound_at_the_include_line() {
        let tree = tempfile::tempdir().unwrap();
        let root = tree.path();
        for path in ["one", "two"] {
            std::fs::create_dir(root.join(path)).unwrap();
            std::fs::write(root.join(path).join("make.opts"), "USER_CPPFLAGS += -DTEST").unwrap();
        }
        let include = "-include $(SRCDIR)/$(DIR)/make.opts";
        let source = format!("{include}\nDIR := one\n{include}\nDIR := two\n{include}");
        let (files, skipped) = collect_make_opts(&source, Path::new("example"), root);
        assert_eq!(
            files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(),
            ["one/make.opts", "two/make.opts"]
        );
        assert_eq!(skipped.len(), 1);
        for binding in [
            "DIR := *",
            "DIR := ../one",
            "DIR := /one",
            "DIR := one\nifdef SWITCH\nDIR := two\nendif",
            "DIR := one\nifdef SWITCH",
            "DIR := $(shell echo one)",
        ] {
            let (files, skipped) =
                collect_make_opts(&format!("{binding}\n{include}"), Path::new("example"), root);
            assert!(files.is_empty(), "{binding}");
            assert_eq!(skipped.len(), 1, "{binding}");
        }
    }

    #[test]
    fn exact_flag_appends_reach_only_the_following_declarations() {
        let tree = tempfile::tempdir().unwrap();
        let root = tree.path();
        std::fs::create_dir(root.join("shared")).unwrap();
        std::fs::write(
            root.join("shared/make.opts"),
            "USER_CPPFLAGS += -DONE\nUSER_CPPFLAGS += -DTWO\n",
        )
        .unwrap();
        let source = "DIR := shared\nUSER_CPPFLAGS := -DBEFORE\n-include $(SRCDIR)/$(DIR)/make.opts\nUSER_CPPFLAGS := -DAFTER\n";
        let mut joined = source.to_owned();
        let (remaining, skipped) =
            collect_joined_make_opts(&mut joined, Path::new("example"), root, true);
        assert!(remaining.is_empty() && skipped.is_empty());
        assert_eq!(source.lines().count(), joined.lines().count());
        let scope = crate::make_vars::collect_vars(&joined);
        let defines = |line| crate::flags::collect_flags_at(&scope, line).defines;
        assert_eq!(defines(2), ["BEFORE"]);
        assert_eq!(defines(3), ["BEFORE", "ONE", "TWO"]);
        assert_eq!(defines(4), ["AFTER"]);
        for unsupported in [
            "USER_CPPFLAGS := -DOTHER",
            "USER_CPPFLAGS += $(UNKNOWN)",
            "USER_CFLAGS += -g\nUSER_CPPFLAGS += -DA",
        ] {
            assert!(literal_flag_appends(unsupported).is_none());
        }
    }

    #[test]
    fn tag_derivation_matches_the_set_archincludes_forms() {
        assert_eq!(tag_from_arch_dir("all-pc").as_deref(), Some("pc"));
        assert_eq!(tag_from_arch_dir("x86_64-all").as_deref(), Some("x86_64"));
        assert_eq!(tag_from_arch_dir("all-native").as_deref(), Some("native"));
        // Directories read <cpu>-<platform>, tags read <platform>-<cpu>.
        assert_eq!(tag_from_arch_dir("x86_64-pc").as_deref(), Some("pc-x86_64"));
        assert_eq!(
            tag_from_arch_dir("m68k-amiga").as_deref(),
            Some("amiga-m68k")
        );
        assert_eq!(tag_from_arch_dir("noseparator"), None);
    }

    #[test]
    fn target_parameters_become_wildcards() {
        let root = Path::new("/src");
        let g = to_glob(
            "$(SRCDIR)/arch/all-$(ARCH)/timer/make.opts",
            root,
            "rom/timer",
        );
        assert_eq!(g.as_deref(), Some("/src/arch/all-*/timer/make.opts"));

        let g = to_glob(
            "$(SRCDIR)/arch/$(CPU)-$(ARCH)/kernel/make.opts",
            root,
            "rom/kernel",
        );
        assert_eq!(g.as_deref(), Some("/src/arch/*-*/kernel/make.opts"));
    }

    #[test]
    fn curdir_resolves_to_the_declaring_directory() {
        let g = to_glob(
            "$(SRCDIR)/$(CURDIR)/make.opts",
            Path::new("/src"),
            "rom/usb/pciusb",
        );
        assert_eq!(g.as_deref(), Some("/src/rom/usb/pciusb/make.opts"));
    }

    #[test]
    fn an_absent_variant_directory_collapses() {
        let g = to_glob(
            "$(SRCDIR)/arch/all-$(ARCH)/$(AROS_TARGET_VARIANT)/exec/make.opts",
            Path::new("/src"),
            "rom/exec",
        );
        // Both elements become wildcards; the doubled separator is folded away.
        assert_eq!(g.as_deref(), Some("/src/arch/all-*/*/exec/make.opts"));
    }

    #[test]
    fn an_unknown_variable_is_rejected() {
        assert!(to_glob("$(SOMETHING_ELSE)/make.opts", Path::new("/src"), "d").is_none());
    }

    #[test]
    fn non_make_opts_includes_are_ignored() {
        let (files, skipped) = collect_make_opts(
            "include $(SRCDIR)/config/aros.cfg\n",
            Path::new("rom/timer"),
            Path::new("/nonexistent"),
        );
        assert!(files.is_empty());
        assert!(skipped.is_empty());
    }

    #[test]
    fn active_tags_match_the_cmake_list_and_the_directory_tags() {
        // cmake/AROS.cmake:1204 builds exactly this order.
        assert_eq!(
            active_arch_tags(Some("pc"), Some("x86_64")),
            ["pc-x86_64", "pc", "x86_64", "native"]
        );
        // arch/all-pc/kernel/make.opts is tagged from its directory, and that
        // tag has to be in the list or its USER_LDFLAGS never applies.
        let tag = tag_from_arch_dir("all-pc").expect("all-pc");
        assert!(active_arch_tags(Some("pc"), Some("x86_64")).contains(&tag));
        // An absent half drops out rather than producing an empty tag.
        assert_eq!(active_arch_tags(Some("pc"), None), ["pc", "native"]);
        assert_eq!(active_arch_tags(None, None), ["native"]);
        assert_eq!(active_arch_tags(Some(""), Some("")), ["native"]);
    }
}
