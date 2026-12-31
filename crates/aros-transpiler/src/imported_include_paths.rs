//! Positional projection of imported directory aliases for compiler includes.
use super::{
    VarScope, include_operand, scoped_include_tokens, substitute_inline_scoped_impl, to_cmake_path,
};
use std::path::Path;

/// Aligned, read-only fragment projection. Paths and compiler references
/// require independent proofs. Never import an entire declaration scope.
pub struct ImportedPaths<'a> {
    joined: String,
    states: Vec<crate::make_vars::ConditionalTruth>,
    scope: VarScope,
    compiler_owner: Option<std::path::PathBuf>,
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
        use crate::make_vars::{ConditionalTruth, collect_port_scope};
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
        // An include alias alone cannot authorize an unrelated compiler
        // prefix. The fragments which assign compiler flags have to belong
        // together, and one of them has to supply the preprocessor flags.
        let assigns = |fragment: &crate::local_make_includes::IncludedLocalMakeFragment,
                       names: &[&str]| {
            fragment
                .assigned_variables
                .iter()
                .any(|key| names.contains(&key.as_str()))
        };
        let providers: Vec<_> = candidate
            .fragments
            .iter()
            .filter(|fragment| {
                assigns(fragment, &["USER_CPPFLAGS", "USER_CFLAGS", "USER_CXXFLAGS"])
            })
            .collect();
        let compiler_owner = providers
            .first()
            .and_then(|fragment| fragment.path.parent())
            .filter(|directory| {
                providers
                    .iter()
                    .all(|fragment| fragment.path.parent() == Some(directory))
                    && providers
                        .iter()
                        .any(|fragment| assigns(fragment, &["USER_CPPFLAGS"]))
            })
            .map(Path::to_owned);
        Some(Self {
            joined,
            states,
            scope,
            compiler_owner,
            lines,
            owners,
        })
    }

    /// Evaluate a declaration's compile inputs in the complete configuration
    /// supplied by the owner of its fetched headers, exactly as Make does at
    /// this declaration. Where its sources come from is a separate question.
    /// Every include has to resolve and every port path needs that one owner.
    pub(crate) fn owner_compiler_scope(
        &self,
        line: usize,
        rel_dir: &Path,
    ) -> Option<(&VarScope, usize, super::IncludeSet)> {
        let owner = self.compiler_owner.as_ref()?;
        let at = *self.lines.get(&line)?;
        let includes = super::collect_includes_at(&self.joined, &self.scope, at, rel_dir);
        if !includes.unresolved.is_empty() {
            return None;
        }
        let owns = |path: &str, fetch| {
            crate::collector::owns_fetched_source(path, std::slice::from_ref(fetch))
        };
        let ports: Vec<_> = includes
            .dirs
            .iter()
            .filter(|path| path.starts_with("${AROS_PORTS_DIR}/"))
            .collect();
        let mut providers = self
            .owners
            .iter()
            .filter(|fetch| ports.iter().any(|path| owns(path, fetch)));
        let fetch = providers.next()?;
        (providers.next().is_none()
            && fetch.dir == *owner
            && ports.iter().all(|path| owns(path, fetch)))
        .then_some((&self.scope, at, includes))
    }

    /// The aligned declaration with its complete recipe text and line states.
    pub(crate) fn declaration(
        &self,
        line: usize,
    ) -> Option<(
        &str,
        &VarScope,
        &[crate::make_vars::ConditionalTruth],
        usize,
    )> {
        let at = *self.lines.get(&line)?;
        Some((&self.joined, &self.scope, &self.states, at))
    }

    /// Expose the aligned declaration for diagnostics only. A rejected
    /// import must never supply compiler inputs through this projection.
    pub(crate) fn diagnostic_scope(
        &self,
        line: usize,
    ) -> Option<(&VarScope, usize, &[crate::fetch::FetchDecl])> {
        Some((&self.scope, *self.lines.get(&line)?, self.owners))
    }

    pub(crate) fn resolve_compiler_references(
        &self,
        flags: &mut crate::flags::FlagSet,
        plain: &VarScope,
        line: usize,
        dir: &Path,
    ) -> Vec<(String, crate::flags::FlagSet)> {
        self.lines.get(&line).map_or_else(Vec::new, |at| {
            crate::flags::declarations::project_references(
                flags,
                plain,
                line,
                &self.scope,
                *at,
                dir,
            )
        })
    }

    /// Admit only a resolved private -L operand. The order and identities
    /// of all other link arguments must still match the original declaration.
    pub(crate) fn resolve_link_directory(
        &self,
        flags: &mut crate::flags::FlagSet,
        plain: &VarScope,
        line: usize,
        rel_dir: &Path,
    ) {
        let Some(&at) = self.lines.get(&line) else {
            return;
        };
        let name = "USER_LDFLAGS";
        let Some(raw) = plain.raw_at(name, line) else {
            return;
        };
        let Some(expanded) = self.scope.raw_at(name, at) else {
            return;
        };
        let expanded = if plain.only_appended_before(name, line) {
            crate::flags::expand_scoped(
                &expanded,
                &self.scope,
                self.scope.flag_binding_line(name, at),
                name,
                8,
            )
        } else {
            expanded
        };
        let mut left = raw.split_whitespace();
        let mut right = expanded.split_whitespace();
        let mut changed = None;
        loop {
            match (left.next(), right.next()) {
                (None, None) => break,
                (Some(a), Some(b)) if a == b => {}
                (Some(a), Some(b))
                    if changed.is_none()
                        && a.starts_with("-L$(")
                        && b.starts_with("-L$(GENDIR)/")
                        && self.matches_alias(&a[2..], &b[2..])
                        && self.permitted(&b[2..], rel_dir) =>
                {
                    changed = Some(a);
                }
                _ => return,
            }
        }
        let Some(operand) = changed else {
            return;
        };
        let collect = |scope: &VarScope, line| {
            crate::flags::collect_named_link_flags_at(scope, line, name, Some(rel_dir))
        };
        let original = collect(plain, line);
        let imported = collect(&self.scope, at);
        let private = |s: &String| s.starts_with("-L${AROS_BUILD_DIR}/gen/");
        if !flags.link_options.starts_with(&original.link_options)
            || original.spec_switches != imported.spec_switches
            || imported
                .skipped
                .iter()
                .any(|s| !original.skipped.contains(s))
            || original.link_options.iter().any(private)
            || imported.link_options.iter().filter(|s| private(s)).count() != 1
            || !imported
                .link_options
                .iter()
                .filter(|s| !private(s))
                .eq(&original.link_options)
        {
            return;
        }
        flags.skipped.retain(|t| t != operand);
        flags
            .link_options
            .splice(..original.link_options.len(), imported.link_options);
    }

    pub(super) fn resolve(
        &self,
        tokens: &mut Vec<String>,
        name: &str,
        line: usize,
        rel_dir: &Path,
    ) {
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
        if !frozen
            .split_whitespace()
            .eq(candidate.iter().map(String::as_str))
        {
            return;
        }
        if tokens.len() != candidate.len() {
            if name == "USER_INCLUDES" && self.inherited_paths(tokens, &candidate, rel_dir) {
                *tokens = candidate;
            }
            return;
        }
        let (mut local_path, mut imported_path) = (false, false);
        for (original, expanded) in tokens.iter_mut().zip(candidate) {
            if self.replacement(
                original,
                &expanded,
                &mut local_path,
                &mut imported_path,
                rel_dir,
            ) {
                *original = expanded;
            }
        }
    }

    fn replacement(
        &self,
        original: &str,
        expanded: &str,
        left: &mut bool,
        right: &mut bool,
        rel_dir: &Path,
    ) -> bool {
        let (Some(before), Some(raw)) = (
            include_operand(original, left),
            include_operand(expanded, right),
        ) else {
            return false;
        };
        // Preserve the distinction between an attached -I and a separate operand.
        original.len() - before.len() == expanded.len() - raw.len()
            && self.matches_alias(before, raw)
            && self.permitted(raw, rel_dir)
    }

    // A += assignment may inherit preceding directories and a later
    // include may append more. Align by the first non-attached operand,
    // preserving the entire local sequence, not merely its resolved subset.
    fn inherited_paths(&self, local: &[String], candidate: &[String], rel_dir: &Path) -> bool {
        let anchor = |tokens: &[String]| {
            tokens
                .iter()
                .position(|t| !t.starts_with("-I") || t == "-I")
        };
        let Some(start) = anchor(candidate).and_then(|at| at.checked_sub(anchor(local)?)) else {
            return false;
        };
        let Some(middle) = candidate.get(start..start + local.len()) else {
            return false;
        };
        let mut extra = candidate[..start]
            .iter()
            .chain(&candidate[start + local.len()..]);
        if !extra.all(|token| {
            token.strip_prefix("-I").is_some_and(|path| {
                path == "$(AROS_INCLUDES)"
                    || (path.starts_with("$(PORTSDIR)/") && self.permitted(path, rel_dir))
            })
        }) {
            return false;
        }
        let (mut left, mut right) = (false, false);
        for (original, expanded) in local.iter().zip(middle) {
            if !self.replacement(original, expanded, &mut left, &mut right, rel_dir)
                && original != expanded
            {
                return false;
            }
        }
        !left && !right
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
        testing::{TempTree, target_context},
    };
    use std::fs;

    fn translate(config: &str, input: &str) -> Vec<Vec<String>> {
        declarations(config, input)
            .into_iter()
            .map(|t| t.include_dirs)
            .collect()
    }
    fn parse_tree(files: &[(&str, &str)], input: &str) -> crate::ast::ParsedMmakefile {
        let tree = TempTree::new();
        let directory = tree.0.join("fixture");
        fs::create_dir_all(&directory).unwrap();
        for path in ["config", "elsewhere"] {
            fs::create_dir_all(tree.0.join(path)).unwrap();
        }
        fs::write(directory.join("demo.c"), "int demo;").unwrap();
        for (path, text) in files {
            fs::write(tree.0.join(path), text).unwrap();
        }
        let file = directory.join("mmakefile.src");
        fs::write(&file, input).unwrap();
        parse_mmakefile_with_dirs_and_context(
            &file,
            &tree.0,
            &DirVars::load(&tree.0),
            &target_context("x86_64", "pc", ""),
        )
        .unwrap()
    }

    fn declarations(config: &str, input: &str) -> Vec<crate::ast::TargetDefinition> {
        let parsed = parse_tree(&[("fixture/paths.cfg", config)], input);
        assert!(!parsed.targets.is_empty(), "{:?}", parsed.skipped_programs);
        parsed.targets
    }

    #[test]
    fn unassigned_names_are_empty_unless_a_configuration_template_names_them() {
        let input = r"include $(SRCDIR)/config/aros.cfg
%fetch mmake=owned-fetch archive=owned destination=$(PORTSDIR)/owned
include $(SRCDIR)/$(CURDIR)/paths.cfg
NAMES := demo.c $(NOWHERE_SOURCES)
SOURCES := $(addprefix $(OWNED)/,$(NAMES:.c=))
USER_INCLUDES := -I$(PORTSDIR)/owned/headers
%build_linklib mmake=app libname=app files=$(SOURCES)
";
        let parse = |features: &str| {
            let mut files: Vec<(&str, &str)> = [
                "config/aros.cfg",
                "config/make.cfg.in",
                "config/make.defaults.in",
                "config/build.cfg.in",
                "config/compiler.cfg.in",
                "config/host.cfg.in",
                "config/target.cfg.in",
                "configure.in",
            ]
            .map(|path| (path, ""))
            .to_vec();
            files.push(("config/features.in", features));
            files.push((
                "fixture/paths.cfg",
                "OWNED := $(PORTSDIR)/owned\nUSER_CPPFLAGS := -DOWNER\n",
            ));
            parse_tree(&files, input)
        };
        let parsed = parse("");
        let [target] = parsed.targets.as_slice() else {
            panic!("{:?}", parsed.skipped_programs);
        };
        assert_eq!(target.source_files.len(), 1);
        assert!(parsed.partial_source_lists.is_empty());
        assert_eq!(target.defines, ["OWNER"]);
        // A template which names the variable may give it a value.
        let parsed = parse("AC_SUBST(NOWHERE_SOURCES)\n");
        assert!(parsed.targets.is_empty(), "{:?}", parsed.targets);
        assert_eq!(parsed.skipped_programs.len(), 1);
    }

    #[test]
    fn compiler_fragments_of_one_owner_form_one_scope() {
        let input = r"%fetch mmake=owned-fetch archive=owned destination=$(PORTSDIR)/owned
include $(SRCDIR)/$(CURDIR)/paths.cfg
include $(SRCDIR)/$(CURDIR)/more.cfg
USER_INCLUDES := -I$(PORTSDIR)/owned/headers
%build_linklib mmake=app libname=app files=demo
";
        let files = [
            ("fixture/paths.cfg", "USER_CPPFLAGS := -DOWNER\n"),
            ("fixture/more.cfg", "USER_CPPFLAGS += -DMORE\n"),
        ];
        let parsed = parse_tree(&files, input);
        assert_eq!(parsed.targets[0].defines, ["OWNER", "MORE"]);
        // An archive whose sources stay unknown rules out the file-wide scope.
        let input = format!("{input}%build_linklib mmake=other libname=other files=$(UNKNOWN)\n");
        let parsed = parse_tree(&files, &input);
        assert_eq!(parsed.targets[0].defines, ["OWNER", "MORE"]);
        let foreign = input.replace("$(CURDIR)/more.cfg", "elsewhere/more.cfg");
        let parsed = parse_tree(
            &[
                files[0],
                ("elsewhere/more.cfg", "USER_CPPFLAGS += -DMORE\n"),
            ],
            &foreign,
        );
        assert!(
            parsed.targets[0].defines.is_empty(),
            "{:?}",
            parsed.targets[0].defines
        );
    }

    #[test]
    fn owner_compilation_requires_a_unique_provider() {
        let config =
            "USER_CPPFLAGS := -DOWNER\nUSER_CFLAGS := -fno-common\nUSER_LDFLAGS := -lforeign\n";
        let input = r"%fetch mmake=owned-fetch archive=owned destination=$(PORTSDIR)/owned
include $(SRCDIR)/$(CURDIR)/paths.cfg
USER_INCLUDES := -I$(PORTSDIR)/owned/headers
USER_CPPFLAGS += -DLOCAL
%build_linklib mmake=app libname=app files=demo
";
        let target = declarations(config, input).remove(0);
        assert_eq!(target.defines, ["OWNER", "LOCAL"]);
        assert_eq!(target.compile_options, ["-fno-common"]);
        assert!(target.link_options.is_empty());
        // A local `:=` replaces one inherited variable and leaves the others.
        let target = declarations(config, &input.replace("+=", ":=")).remove(0);
        assert_eq!(target.defines, ["LOCAL"]);
        assert_eq!(target.compile_options, ["-fno-common"]);
        for rejected in [
            input.replace("owned/headers", "other/headers"),
            format!(
                "%fetch mmake=second-fetch archive=second destination=$(PORTSDIR)/owned\n{input}"
            ),
        ] {
            let target = declarations(config, &rejected).remove(0);
            assert_eq!(target.defines, ["LOCAL"], "{rejected}");
            assert!(target.compile_options.is_empty());
            assert!(target.link_options.is_empty());
        }
    }

    #[test]
    fn imports_fill_only_local_appends_and_keep_frozen_boundaries() {
        let config = "USER_CPPFLAGS = -DUNRELATED\nUSER_CFLAGS := -fno-common\nEXTRA := -DFROM_FRAGMENT\nprivate := $(GENDIR)/private\n";
        let include = "include $(SRCDIR)/$(CURDIR)/paths.cfg";
        let declaration = r#"%build_module mmake=demo modname=demo modtype=library files="demo""#;
        let input = format!(
            "{include}\nUSER_CPPFLAGS += -DBEFORE $(EXTRA) -DAFTER\nUSER_LDFLAGS += -L$(private)\n{declaration}\n"
        );
        let target = declarations(config, &input).remove(0);
        assert_eq!(target.defines, ["BEFORE", "FROM_FRAGMENT", "AFTER"]);
        assert!(target.compile_options.is_empty());
        assert_eq!(target.link_options, ["-L${AROS_BUILD_DIR}/gen/private"]);
        let late = format!(
            "USER_CPPFLAGS := $(EXTRA)\nUSER_LDFLAGS := -L$(private)\n{include}\n{declaration}\n"
        );
        let target = declarations("EXTRA := -DLATE\nprivate := $(GENDIR)/late\n", &late).remove(0);
        assert!(target.defines.is_empty());
        assert!(target.link_options.is_empty());
    }

    #[test]
    fn link_search_import_may_only_fill_the_local_private_directory() {
        let input = r#"include $(SRCDIR)/$(CURDIR)/paths.cfg
USER_LDFLAGS := -L$(private) -Wl,--whole-archive -lx -Wl,--no-whole-archive
%build_module mmake=demo modname=demo modtype=library files="demo"
"#;
        let options = |cfg: &str| declarations(cfg, input).remove(0).link_options;
        assert_eq!(
            options("private := $(GENDIR)/lib/project\n"),
            [
                "-L${AROS_BUILD_DIR}/gen/lib/project",
                "--whole-archive",
                "-lx",
                "--no-whole-archive"
            ]
        );
        for bad in [
            "private := $(GENDIR)/../bad\n",
            "private := $(GENDIR)/lib -ly\n",
            "private := /outside\n",
        ] {
            assert!(
                options(bad)
                    .iter()
                    .all(|w| !w.starts_with("-L") && w != "-ly")
            );
        }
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
    fn inherited_search_directories_require_ownership_and_an_unchanged_local_sequence() {
        let input = r"%fetch mmake=owned-fetch archive=owned destination=$(PORTSDIR)/owned
include $(SRCDIR)/$(CURDIR)/paths.cfg
USER_INCLUDES += -iquote $(base)/headers -I$(SRCDIR)/local
%build_linklib mmake=app libname=app files=app
";
        let config = "base := $(PORTSDIR)/owned\nUSER_INCLUDES := -I$(base)/first\n";
        let paths = translate(config, input);
        assert_eq!(
            paths[0],
            [
                "${AROS_PORTS_DIR}/owned/first",
                "${AROS_PORTS_DIR}/owned/headers",
                "${AROS_SOURCE_DIR}/local"
            ]
        );
        for injected in [
            "-I/tmp/host",
            "-I$(PORTSDIR)/foreign",
            "-DNEW",
            "-I$(base)/../escape",
        ] {
            let paths = translate(&config.replace("-I$(base)/first", injected), input);
            assert_eq!(paths[0], ["${AROS_SOURCE_DIR}/local"], "{injected}");
        }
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
