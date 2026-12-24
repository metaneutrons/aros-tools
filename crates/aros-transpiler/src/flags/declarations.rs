//! Declaration-local compiler state shared by all build macro families.
use super::{
    attach_conditional, collect_flags_at_in, condition_tag, conditionally_replaced_before,
    unconditional_scope, FlagSet, VarScope,
};
use std::path::Path;

pub struct DeclarationFlags<'a> {
    joined: &'a str,
    scope: &'a VarScope,
    unconditional: Option<VarScope>,
    options: FlagSet,
    tagged: bool,
    configured_nostdlib: bool,
}

impl<'a> DeclarationFlags<'a> {
    pub fn new(
        joined: &'a str,
        scope: &'a VarScope,
        profiled: bool,
        options: FlagSet,
        dirs: &crate::dirs::DirVars,
    ) -> Self {
        Self {
            joined,
            scope,
            unconditional: (!profiled).then(|| unconditional_scope(joined)),
            options,
            configured_nostdlib: profiled && dirs.configures_nostdlib(),
            tagged: joined.lines().any(|text| condition_tag(text).is_some()),
        }
    }

    pub fn scope(&self) -> &VarScope {
        self.unconditional.as_ref().unwrap_or(self.scope)
    }

    pub fn at(
        &self,
        inv: &crate::parser::Invocation,
        dir: &Path,
        report: &mut FlagReport,
        imports: Option<&crate::includes::ImportedPaths>,
        compiler_scope: Option<(&VarScope, usize)>,
    ) -> FlagSet {
        let line = inv.line;
        let scope = self.scope();
        // Even without a profile, an undecidable replacement invalidates
        // the previous value. Keep the uncertainty from the original scope.
        let unresolved = ["USER_CPPFLAGS", "USER_CFLAGS", "USER_CXXFLAGS"]
            .iter()
            .any(|key| {
                conditionally_replaced_before(self.scope, key, line)
                    && self.scope.frozen_raw_at(key, line).is_none()
            });
        let bindings = if unresolved { self.scope } else { scope };
        // The aligned configuration owns compilation only. Keep the
        // physical recipe's link flags, options and diagnostic position.
        let mut flags = if let Some((compiler, at)) = compiler_scope {
            let inputs = super::compiler_flags_at(compiler, at, Some(dir));
            // The complete configuration decides which references are open.
            let physical = super::compiler_flags_at(bindings, line, Some(dir));
            report.resolved.extend(
                physical
                    .skipped
                    .into_iter()
                    .filter(|token| !inputs.skipped.contains(token)),
            );
            super::finish_flags(inputs, bindings, line, Some(dir))
        } else {
            collect_flags_at_in(bindings, line, Some(dir))
        };
        report.projected.clear();
        if let Some(paths) = imports.filter(|_| !flags.skipped.is_empty()) {
            let previous = flags.skipped.clone();
            if compiler_scope.is_none() {
                report.projected =
                    paths.resolve_compiler_references(&mut flags, bindings, line, dir);
            }
            if inv.name.starts_with("build_module") {
                let pending = flags.skipped.clone();
                paths.resolve_link_directory(&mut flags, bindings, line, dir);
                for token in pending.into_iter().filter(|t| !flags.skipped.contains(t)) {
                    report.projected.push((
                        token,
                        FlagSet {
                            link_options: flags.link_options.clone(),
                            ..FlagSet::default()
                        },
                    ));
                }
            }
            report
                .resolved
                .extend(previous.into_iter().filter(|t| !flags.skipped.contains(t)));
        }
        if matches!(inv.name.as_str(), "build_module" | "build_module_library") {
            apply_module_runtime(&mut flags, bindings, line, self.configured_nostdlib, report);
        }
        if self.tagged {
            attach_conditional(&mut flags, self.joined, scope, line);
        }
        let opts = &self.options;
        // A selected scope already incorporates its local make.opts.
        if self.unconditional.is_some() {
            flags.defines.extend_from_slice(&opts.defines);
            flags
                .compile_options
                .extend_from_slice(&opts.compile_options);
        }
        flags.arch_defines.extend_from_slice(&opts.arch_defines);
        flags
            .arch_compile_options
            .extend_from_slice(&opts.arch_compile_options);
        for (src, dst) in [
            (&opts.link_options, &mut flags.link_options),
            (&opts.spec_switches, &mut flags.spec_switches),
        ] {
            for option in src {
                if !dst.contains(option) {
                    dst.push(option.clone());
                }
            }
        }
        if matches!(inv.name.as_str(), "build_module" | "build_module_library") {
            append_c_definitions(&inv.args, &mut flags);
        }
        report.record(line, unresolved, &flags);
        flags
    }
}

// Module links already omit the driver's start files. Suppress only the
// implicit archives. Program startup and direct-linker arguments are separate.
fn apply_module_runtime(
    flags: &mut FlagSet,
    scope: &VarScope,
    line: usize,
    configured: bool,
    report: &mut FlagReport,
) {
    let Some(raw) = scope.raw_at("USER_LDFLAGS", line) else {
        return;
    };
    if scope.conditionally_assigned_before("USER_LDFLAGS", line) {
        return;
    }
    let expanded = super::expand_scoped(&raw, scope, line, "USER_LDFLAGS", 8);
    for token in super::split_flags(&expanded) {
        if !(token == "-nostdlib"
            || (configured
                && token == "$(NOSTDLIB_LDFLAGS)"
                && scope.unshadowed_configuration("NOSTDLIB_LDFLAGS", line)))
        {
            continue;
        }
        super::push_unique(&mut flags.spec_switches, "nostdlib".into());
        if !super::compiler_flags_at(scope, line, None)
            .skipped
            .iter()
            .any(|t| t == token)
        {
            flags.skipped.retain(|t| t != token);
            report.resolved.insert(token.into());
        }
    }
}

#[derive(Default)]
pub struct FlagReport {
    pending: Vec<String>,
    archive_only: std::collections::BTreeSet<String>,
    projected: Vec<(String, FlagSet)>,
    declarations: usize,
    line: usize,
    unresolved: bool,
    skipped: std::collections::BTreeSet<String>,
    resolved: std::collections::BTreeSet<String>,
}

fn represented(expected: &FlagSet, actual: &FlagSet) -> bool {
    [
        (&expected.defines, &actual.defines),
        (&expected.undefines, &actual.undefines),
        (&expected.compile_options, &actual.compile_options),
        (&expected.link_options, &actual.link_options),
    ]
    .into_iter()
    .all(|(required, emitted)| {
        let mut words = emitted.iter();
        required.iter().all(|word| words.any(|w| w == word))
    })
}

// A replacement command can already contain an imported group even when
// the whole assignment cannot be substituted. Prove each use separately
// against the selected language and its assignment-time bindings.
pub fn selected_group(
    token: &str,
    plain: &VarScope,
    line: usize,
    imported: &VarScope,
    at: usize,
) -> Option<FlagSet> {
    use super::{classify_compiler_words, expand_scoped, split_flags};
    crate::make_expr::simple_make_variable_reference(token)?;
    if plain
        .raw_at("USER_LDFLAGS", line)
        .is_some_and(|v| v.contains(token))
    {
        return None;
    }
    let mut group = FlagSet::default();
    for key in ["USER_CPPFLAGS", "USER_CFLAGS", "USER_CXXFLAGS"] {
        let binding = |scope: &VarScope, line| {
            if conditionally_replaced_before(scope, key, line) {
                scope.frozen_raw_at(key, line)
            } else {
                scope
                    .raw_at(key, line)
                    .map(|v| (v, scope.flag_binding_line(key, line)))
            }
        };
        let Some((raw, local)) = binding(plain, line) else {
            continue;
        };
        if !split_flags(&expand_scoped(&raw, plain, local, key, 8)).contains(&token) {
            continue;
        }
        let (source, boundary) = binding(imported, at)?;
        let expanded = expand_scoped(token, imported, boundary, key, 8);
        let args = split_flags(&expanded);
        let command = expand_scoped(&source, imported, boundary, key, 8);
        if args.is_empty()
            || !split_flags(&command)
                .windows(args.len())
                .any(|words| words == args)
            || !args
                .iter()
                .all(|w| w.starts_with("-D") || w.starts_with("$("))
        {
            return None;
        }
        classify_compiler_words(&expanded, key, imported, boundary, None, &mut group);
    }
    (group.skipped.is_empty()
        && group.undefines.is_empty()
        && (!group.defines.is_empty() || !group.compile_options.is_empty())
        && group.compile_options.iter().all(|v| is_warning_probe(v)))
    .then_some(group)
}

pub fn is_warning_probe(option: &str) -> bool {
    option.starts_with("AROS_PROBE:C:-Wno-") || option.starts_with("AROS_PROBE:CXX:-Wno-")
}

impl FlagReport {
    // A direct partial link cannot consume a driver switch. Record the
    // equivalent archive requirement only after the actual linker language
    // is known. A standalone program uses its separate driver path.
    pub(crate) fn bind_cxx_runtime(
        &mut self,
        target: &mut crate::ast::TargetDefinition,
        scope: &VarScope,
        dirs: &crate::dirs::DirVars,
    ) {
        use crate::ast::ModuleType;
        const LITERAL: &str = "-static-libstdc++";
        const CONFIGURED: &str = "$(TARGET_CXX_LDFLAGS)";
        let line = self.line;
        if !self
            .pending
            .iter()
            .any(|t| matches!(t.as_str(), LITERAL | CONFIGURED))
            || !matches!(
                scope.raw_at("AROS_TOOLCHAIN", 0).as_deref(),
                Some("gnu" | "llvm")
            )
            || scope.conditionally_assigned_before("USER_LDFLAGS", line)
            || target
                .driver_link_options
                .iter()
                .any(|o| o.starts_with("-Wl,-T,"))
            || target.spec_switches.iter().any(|s| s == "nostdlib")
        {
            return;
        }
        let Some(raw) = scope.raw_at("USER_LDFLAGS", line) else {
            return;
        };
        let expanded = super::expand_scoped(&raw, scope, line, "USER_LDFLAGS", 8);
        let words = super::split_flags(&expanded);
        if words.iter().any(|w| {
            matches!(
                *w,
                "-nostdlib" | "-nodefaultlibs" | "-nostdlib++" | "-shared-libstdc++"
            ) || w.starts_with("-stdlib=")
        }) {
            return;
        }
        let compiler = super::compiler_flags_at(scope, line, None);
        self.pending.retain(|token| {
            let input = token.as_str();
            if !(input == LITERAL
                || (input == CONFIGURED
                    && words.len() == 1
                    && dirs.configures_static_cxx()
                    && scope.unshadowed_configuration("TARGET_CXX_LDFLAGS", line)))
                || !words.contains(&input)
                || compiler.skipped.contains(token)
            {
                return true;
            }
            if target.module_type == ModuleType::LinkLib {
                // ar never links the runtime. Keep the diagnostic unless a
                // real link in the same file consumes the inherited option.
                self.archive_only.insert(token.clone());
                return false;
            }
            if matches!(
                target.module_type,
                ModuleType::Abi
                    | ModuleType::ModuleHeaders
                    | ModuleType::ProgramGroup
                    | ModuleType::Package
                    | ModuleType::Custom
            ) || (!target.always_cxx_link && target.cxx_source_files.is_empty())
            {
                return true;
            }
            super::push_unique(&mut target.spec_switches, "static-cxx".into());
            self.resolved.insert(token.clone());
            false
        });
    }

    /// Report a flag assignment which the declaration cannot represent.
    pub(crate) fn reject(&mut self, reference: String) {
        self.skipped.insert(reference);
    }

    pub(crate) fn check_archive(
        &mut self,
        actual: &FlagSet,
        plain: &VarScope,
        imports: Option<&crate::includes::ImportedPaths>,
    ) {
        self.check_projection(actual);
        let Some((scope, at, _)) = imports.and_then(|i| i.diagnostic_scope(self.line)) else {
            return;
        };
        self.pending.retain(|token| {
            if selected_group(token, plain, self.line, scope, at)
                .is_some_and(|g| represented(&g, actual))
            {
                self.resolved.insert(token.clone());
                false
            } else {
                true
            }
        });
    }

    /// An admitted capability may replace a declaration's compiler command.
    /// Resolution alone is insufficient if that command omits the result.
    pub(crate) fn check_projection(&mut self, actual: &FlagSet) {
        for (token, expected) in self.projected.drain(..) {
            if !represented(&expected, actual) {
                self.skipped.insert(token);
            }
        }
    }

    fn record(&mut self, line: usize, unresolved: bool, flags: &FlagSet) {
        self.line = line;
        self.declarations += 1;
        self.unresolved |= unresolved;
        self.skipped.extend(self.pending.drain(..));
        self.pending.clone_from(&flags.skipped);
    }

    pub fn finish(
        self,
        summary: &mut FlagSet,
        targets: &[crate::ast::TargetDefinition],
        scope: &VarScope,
        dirs: &crate::dirs::DirVars,
        root: &Path,
        dir: &Path,
    ) {
        summary.ambiguous = self.declarations > 1 && self.unresolved;
        // An unresolved use by any sibling is reintroduced below.
        summary.skipped.retain(|t| !self.resolved.contains(t));
        for token in self
            .skipped
            .into_iter()
            .chain(self.pending)
            .chain(self.archive_only.difference(&self.resolved).cloned())
        {
            if !summary.skipped.contains(&token) {
                summary.skipped.push(token);
            }
        }
        // The direct linker cannot take driver switches. Account for a
        // standalone program only when its actual driver command contains
        // the complete expanded argument. A sibling may still have lost it.
        let [program] = targets else {
            return;
        };
        let emitted = &program.driver_link_options;
        if self.declarations != 1
            || program.module_type != crate::ast::ModuleType::Program
            || !emitted.iter().any(|arg| arg.starts_with("-Wl,-T,"))
        {
            return;
        }
        let Some(raw) = scope.raw_at("USER_LDFLAGS", self.line) else {
            return;
        };
        let context = crate::make_expr::MakeExprContext::new(scope, dirs, self.line, root, dir);
        // An identical spelling may also have been dropped on compilation.
        // The driver can account only for its own link-side use.
        let compiler = super::compiler_flags_at(scope, self.line, Some(dir));
        let final_compiler = super::compiler_flags_at(scope, usize::MAX, Some(dir));
        summary.skipped.retain(|token| {
            compiler.skipped.contains(token)
                || final_compiler.skipped.contains(token)
                || !raw.split_whitespace().any(|arg| arg == token)
                || !crate::make_expr::evaluate_make_expr(token, &context)
                    .is_ok_and(|arg| super::is_driver_link_option(&arg) && emitted.contains(&arg))
        });
    }
}

// Module templates can extend the inherited C flags with literal definitions.
// Admit only complete lists and keep the extra options off C++/ASM sources.
fn append_c_definitions(args: &str, flags: &mut FlagSet) {
    let Some(value) = crate::parser::macro_arg(args, "cflags") else {
        return;
    };
    let mut words = value.split_whitespace();
    if !matches!(words.next(), Some("$(CFLAGS)" | "${CFLAGS}")) {
        return;
    }
    let tail = words.collect::<Vec<_>>();
    if tail.is_empty() || !tail.iter().all(|word| word.starts_with("-D")) {
        return;
    }
    let mut extra = Vec::new();
    for word in tail {
        let Some(def) = word
            .strip_prefix("-D")
            .filter(|d| {
                d.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'=' | b'-' | b'.'))
            })
            .and_then(super::simple_define)
        else {
            flags.skipped.push(value);
            return;
        };
        extra.push(format!("$<$<COMPILE_LANGUAGE:C>:-D{def}>"));
    }
    if crate::parser::macro_argument_names(args)
        .iter()
        .filter(|key| *key == "cflags")
        .count()
        != 1
    {
        flags.skipped.push(value);
        return;
    }
    flags.compile_options.extend(extra);
}

// Reconstruct the expanded compiler arguments from the original words.
// Accept only substitutions of unresolved references with classified
// options. An imported assignment that adds, removes or reorders other
// arguments must never supply a replacement compiler command.
pub fn project_references(
    flags: &mut FlagSet,
    plain: &VarScope,
    line: usize,
    imported: &VarScope,
    at: usize,
    dir: &Path,
) -> Vec<(String, FlagSet)> {
    use super::{classify_compiler_words, expand_scoped, split_flags};
    let mut evidence = Vec::new();
    let compiler = super::compiler_flags_with(plain, line, Some(dir), |key, before, original| {
        let (after, at) = if super::conditionally_replaced_before(imported, key, at) {
            imported.frozen_raw_at(key, at)?
        } else {
            (
                imported.raw_at(key, at)?,
                imported.flag_binding_line(key, at),
            )
        };
        // A recursive += may inherit an unrelated prefix. Only the exact
        // locally authored suffix is eligible, never the imported prefix.
        // Replacements and ?= still require full argument equality.
        let local = if plain.only_appended_before(key, line)
            && split_flags(&after).ends_with(&split_flags(before))
        {
            before
        } else {
            &after
        };
        let candidate = expand_scoped(local, imported, at, key, 8);
        if original == candidate {
            return None;
        }
        let mut resolved = Vec::new();
        let mut words = split_flags(&candidate).into_iter();
        for word in split_flags(original) {
            let value = expand_scoped(word, imported, at, key, 8);
            if value != word {
                if !flags.skipped.iter().any(|s| s == word)
                    || !(word.starts_with("-D")
                        || crate::make_expr::simple_make_variable_reference(word).is_some())
                    || !split_flags(&value)
                        .iter()
                        .all(|w| w.starts_with('-') || w.starts_with("$("))
                    || value.is_empty()
                {
                    return None;
                }
                let mut probe = FlagSet::default();
                classify_compiler_words(&value, key, imported, at, Some(dir), &mut probe);
                if !probe.skipped.is_empty()
                    || (probe.defines.is_empty()
                        && probe.undefines.is_empty()
                        && probe.compile_options.is_empty())
                {
                    return None;
                }
                resolved.push((word.to_owned(), probe));
            }
            if split_flags(&value)
                .into_iter()
                .any(|v| words.next() != Some(v))
            {
                return None;
            }
        }
        if words.next().is_some() {
            return None;
        }
        if resolved.is_empty() {
            return None;
        }
        evidence.extend(resolved);
        Some(candidate)
    });
    if evidence.is_empty() {
        return Vec::new();
    }
    let projected = super::finish_flags(compiler, plain, line, Some(dir));
    if projected.skipped.iter().any(|t| !flags.skipped.contains(t)) {
        return Vec::new();
    }
    *flags = projected;
    evidence
}

#[test]
fn command_replacement_keeps_unfulfilled_imports_visible() {
    let mut report = FlagReport::default();
    let mut emitted = FlagSet::default();
    let simple = crate::make_vars::collect_vars("USER_CPPFLAGS = $(VERSION) $(MODE)\n");
    let full = crate::make_vars::collect_vars(
        "VERSION := -DVERSION=3\nMODE := -DREADY -DUSE=1\nUSER_CPPFLAGS = $(VERSION) $(MODE)\n",
    );
    let mut original = super::collect_flags_at(&simple, usize::MAX);
    report.projected = project_references(
        &mut original,
        &simple,
        usize::MAX,
        &full,
        usize::MAX,
        Path::new("lib"),
    );
    assert_eq!(original.defines, ["VERSION=3", "READY", "USE=1"]);
    emitted.defines = vec!["READY".into(), "OTHER".into(), "USE=1".into()];
    report.check_projection(&emitted);
    assert_eq!(
        report.skipped.into_iter().collect::<Vec<_>>(),
        ["$(VERSION)"]
    );
}
