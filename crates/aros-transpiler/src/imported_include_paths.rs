//! Positional projection of imported directory aliases for compiler includes.
use super::{
    include_operand, scoped_include_tokens, substitute_inline_scoped_impl, to_cmake_path, VarScope,
};
use std::path::Path;

/// Read-only path projection. Never lend the fragment's source lists, flags,
/// conditionals or macro arguments to the primary declaration scope.
pub struct ImportedPaths<'a> {
    scope: VarScope,
    lines: std::collections::BTreeMap<usize, usize>,
    owners: &'a [crate::fetch::FetchDecl],
}

impl<'a> ImportedPaths<'a> {
    pub(crate) fn aligned(
        candidate: &crate::local_make_includes::LocalMakeIncludeScan,
        target: &crate::TargetContext,
        dirs: &crate::dirs::DirVars,
        original: &str,
        owners: &'a [crate::fetch::FetchDecl],
    ) -> Option<Self> {
        use crate::make_vars::{collect_port_scope, ConditionalTruth};
        use crate::parser::{join_continuations, macro_invocations};
        if !target.native_configuration_inputs.is_empty()
            || candidate.fragments.is_empty()
            || !candidate.issues.is_empty()
            || candidate.options_scope_required
        {
            return None;
        }
        let joined = join_continuations(&candidate.expanded);
        // Match before filtering conditional branches. Two branches can
        // contain identical declarations at different positions.
        let plain = macro_invocations(original);
        let imported = macro_invocations(&joined);
        if plain.len() != imported.len() {
            return None;
        }
        let (scope, states) = collect_port_scope(&joined, target, dirs);
        let mut lines = std::collections::BTreeMap::new();
        for (left, right) in plain.iter().zip(imported) {
            if left.name != right.name || left.args != right.args {
                return None;
            }
            if states.get(right.line) == Some(&ConditionalTruth::True) {
                lines.insert(left.line, right.line);
            }
        }
        Some(Self {
            scope,
            lines,
            owners,
        })
    }

    pub(super) fn resolve(&self, tokens: &mut [String], name: &str, line: usize, rel_dir: &Path) {
        let Some(&at) = self.lines.get(&line) else {
            return;
        };
        let Some(candidate) = scoped_include_tokens(&self.scope, name, at) else {
            return;
        };
        // A simple assignment must not borrow a later definition. The path
        // history freezes missing locals at assignment time. Require both
        // expansions to agree, including nested bundles, before substituting.
        let Some(raw_flags) = self.scope.path_raw_at(name, at) else {
            return;
        };
        let frozen = substitute_inline_scoped_impl(
            &raw_flags,
            &self.scope,
            at,
            8,
            &mut vec![name.to_owned()],
            true,
        );
        if tokens.len() != candidate.len()
            || !frozen
                .split_whitespace()
                .eq(candidate.iter().map(String::as_str))
        {
            return;
        }
        let (mut local_path, mut imported_path) = (false, false);
        for (original, expanded) in tokens.iter_mut().zip(candidate) {
            let (Some(before), Some(raw)) = (
                include_operand(original, &mut local_path),
                include_operand(&expanded, &mut imported_path),
            ) else {
                continue;
            };
            // Preserve whether the path follows a separate switch or is
            // joined to -I. An imported flag bundle cannot change that shape.
            if original.len() - before.len() == expanded.len() - raw.len()
                && self.matches_alias(before, raw)
                && self.permitted(raw, rel_dir)
            {
                *original = expanded;
            }
        }
    }

    // Only fill a local alias. Keep the surrounding literal path and any
    // deferred roots (e.g. $(GENDIR)/$(CURDIR)/$(version)/include) intact.
    fn matches_alias(&self, before: &str, raw: &str) -> bool {
        before.match_indices("$(").any(|(start, _)| {
            let Some((alias, tail)) = before[start + 2..].split_once(')') else {
                return false;
            };
            self.scope.is_known_local(alias)
                && !super::is_deferred_path_var(alias)
                && alias != "CURDIR"
                && raw
                    .strip_prefix(&before[..start])
                    .and_then(|s| s.strip_suffix(tail))
                    .is_some_and(|s| !s.is_empty())
        })
    }

    fn permitted(&self, raw: &str, rel_dir: &Path) -> bool {
        let Some((root, tail)) = raw.split_once('/') else {
            return false;
        };
        if !matches!(root, "$(PORTSDIR)" | "$(SRCDIR)" | "$(GENDIR)")
            || !tail
                .split('/')
                .all(|part| part == "$(CURDIR)" || crate::dirs::literal_path_component(part))
        {
            return false;
        }
        let Ok(path) = to_cmake_path(raw, rel_dir) else {
            return false;
        };
        root != "$(PORTSDIR)" || crate::collector::owns_fetched_source(&path, self.owners)
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        dirs::DirVars,
        parser::parse_mmakefile_with_dirs_and_context,
        testing::{target_context, TempTree},
    };
    use std::fs;

    fn translate(config: &str, input: &str) -> Vec<Vec<String>> {
        let tree = TempTree::new();
        let directory = tree.0.join("fixture");
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("paths.cfg"), config).unwrap();
        let file = directory.join("mmakefile.src");
        fs::write(&file, input).unwrap();
        let parsed = parse_mmakefile_with_dirs_and_context(
            &file,
            &tree.0,
            &DirVars::load(&tree.0),
            &target_context("x86_64", "pc", ""),
        )
        .unwrap();
        parsed.targets.into_iter().map(|t| t.include_dirs).collect()
    }

    #[test]
    fn imports_obey_assignment_flavor_and_declaration_position() {
        let input = r"include $(SRCDIR)/$(CURDIR)/paths.cfg
USER_INCLUDES = -I$(base)/headers -iquote $(fixed)/private
%build_prog mmake=first progname=first files=one
base = $(GENDIR)/second
%build_prog mmake=second progname=second files=two
base = $(SRCDIR)/late
";
        let paths = translate("base = $(SRCDIR)/first\nfixed := $(base)\n", input);
        assert_eq!(paths.len(), 2);
        assert_eq!(
            paths[0],
            [
                "${AROS_SOURCE_DIR}/first/headers",
                "${AROS_SOURCE_DIR}/first/private"
            ]
        );
        assert_eq!(
            paths[1],
            [
                "${CMAKE_BINARY_DIR}/gen/second/headers",
                "${AROS_SOURCE_DIR}/first/private"
            ]
        );
    }

    #[test]
    fn only_a_matching_archive_can_supply_the_port_path() {
        let input = r"%fetch mmake=owned-fetch archive=owned destination=$(PORTSDIR)/owned
include $(SRCDIR)/$(CURDIR)/paths.cfg
USER_CPPFLAGS = -isystem $(base)/headers -I$(GENDIR)/$(CURDIR)/$(version)/generated
%build_linklib mmake=app libname=app files=app
";
        let paths = translate("base = $(PORTSDIR)/owned\nversion := 3.2\n", input);
        assert_eq!(
            paths[0],
            [
                "${AROS_PORTS_DIR}/owned/headers",
                "${CMAKE_BINARY_DIR}/gen/fixture/3.2/generated"
            ]
        );
        let paths = translate("base = $(PORTSDIR)/owned-other\nversion := 3.2\n", input);
        assert_eq!(paths[0], ["${CMAKE_BINARY_DIR}/gen/fixture/3.2/generated"]);
    }

    #[test]
    fn missing_owners_unsafe_paths_and_unknown_conditions_stay_unresolved() {
        let input = r"include $(SRCDIR)/$(CURDIR)/paths.cfg
USER_INCLUDES = -I$(base)/include -I$(SRCDIR)/kept
%build_prog mmake=app progname=app files=app
";
        for config in [
            "base = /tmp/host",
            "base = ../relative",
            "base = $(SRCDIR)/../escape",
            "base = $(GENDIR)/a;b",
            "base = ${AROS_SOURCE_DIR}/forged",
            "base = $(PORTSDIR)/unknown",
            "ifeq ($(SWITCH),yes)\nbase = $(GENDIR)/maybe\nendif",
            "base = $(GENDIR)/bad\nother := $(shell echo unsafe)",
        ] {
            let paths = translate(&format!("{config}\n"), input);
            assert_eq!(paths[0], ["${AROS_SOURCE_DIR}/kept"], "{config}");
        }
    }

    #[test]
    fn only_recursive_assignments_may_use_a_later_import() {
        let input = r"USER_INCLUDES := -I$(base)/early
USER_CPPFLAGS = -I$(base)/recursive
include $(SRCDIR)/$(CURDIR)/paths.cfg
%build_prog mmake=app progname=app files=app
";
        let paths = translate("base = $(GENDIR)/late\n", input);
        assert_eq!(paths[0], ["${CMAKE_BINARY_DIR}/gen/late/recursive"]);
    }
}
