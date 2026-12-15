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
        report.record(unresolved, &flags);
        flags
    }
}

#[derive(Default)]
pub struct FlagReport {
    declarations: usize,
    unresolved: bool,
    skipped: std::collections::BTreeSet<String>,
}

impl FlagReport {
    fn record(&mut self, unresolved: bool, flags: &FlagSet) {
        self.declarations += 1;
        self.unresolved |= unresolved;
        self.skipped.extend(flags.skipped.iter().cloned());
    }

    pub fn finish(self, summary: &mut FlagSet) {
        summary.ambiguous = self.declarations > 1 && self.unresolved;
        for token in self.skipped {
            if !summary.skipped.contains(&token) {
                summary.skipped.push(token);
            }
        }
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
