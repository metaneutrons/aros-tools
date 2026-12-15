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
}

impl<'a> DeclarationFlags<'a> {
    pub fn new(joined: &'a str, scope: &'a VarScope, profiled: bool, options: FlagSet) -> Self {
        Self {
            joined,
            scope,
            unconditional: (!profiled).then(|| unconditional_scope(joined)),
            options,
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
        let mut flags = collect_flags_at_in(bindings, line, Some(dir));
        if let Some(paths) = imports.filter(|_| !flags.skipped.is_empty()) {
            let previous = flags.skipped.clone();
            paths.resolve_compiler_references(&mut flags, bindings, line, dir);
            if inv.name.starts_with("build_module") {
                paths.resolve_link_directory(&mut flags, bindings, line, dir);
            }
            report
                .resolved
                .extend(previous.into_iter().filter(|t| !flags.skipped.contains(t)));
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

#[derive(Default)]
pub struct FlagReport {
    declarations: usize,
    line: usize,
    unresolved: bool,
    skipped: std::collections::BTreeSet<String>,
    resolved: std::collections::BTreeSet<String>,
}

impl FlagReport {
    fn record(&mut self, line: usize, unresolved: bool, flags: &FlagSet) {
        self.line = line;
        self.declarations += 1;
        self.unresolved |= unresolved;
        self.skipped.extend(flags.skipped.iter().cloned());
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
        for token in self.skipped {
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
) {
    use super::{classify_compiler_words, expand_scoped, split_flags};
    let mut resolved = Vec::new();
    for key in ["USER_CPPFLAGS", "USER_CFLAGS", "USER_CXXFLAGS"] {
        let before = plain.raw_at(key, line).unwrap_or_default();
        let after = imported.raw_at(key, at).unwrap_or_default();
        let original = expand_scoped(&before, plain, line, key, 8);
        let candidate = expand_scoped(&after, imported, at, key, 8);
        if plain.conditionally_assigned_before(key, line)
            || imported.conditionally_assigned_before(key, at)
        {
            return;
        }
        if original == candidate {
            continue;
        }
        let mut words = split_flags(&candidate).into_iter();
        for word in split_flags(&original) {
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
                    return;
                }
                let mut probe = FlagSet::default();
                classify_compiler_words(&value, key, imported, at, Some(dir), &mut probe);
                if !probe.skipped.is_empty()
                    || (probe.defines.is_empty()
                        && probe.undefines.is_empty()
                        && probe.compile_options.is_empty())
                {
                    return;
                }
                resolved.push(word.to_owned());
            }
            if split_flags(&value)
                .into_iter()
                .any(|v| words.next() != Some(v))
            {
                return;
            }
        }
        if words.next().is_some() {
            return;
        }
    }
    if resolved.is_empty() {
        return;
    }
    let projected = collect_flags_at_in(imported, at, Some(dir));
    if projected.skipped.iter().any(|t| !flags.skipped.contains(t)) {
        return;
    }
    flags.defines = projected.defines;
    flags.undefines = projected.undefines;
    flags.compile_options = projected.compile_options;
    flags
        .skipped
        .retain(|t| !resolved.contains(t) || projected.skipped.contains(t));
}
