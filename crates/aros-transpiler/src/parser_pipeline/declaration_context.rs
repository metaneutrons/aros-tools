//! Shared state handed to the build-macro declaration passes.
//!
//! The passes were consecutive loops of one function. The read-only scope
//! they share is `DeclarationInputs`; the accumulators they append to are
//! `DeclarationOutputs`. Splitting them out changes no evaluation order.

use std::path::PathBuf;

use super::{
    Diagnostic, FetchDecl, Invocation, MetaTargetRule, Path, Regex, TargetContext, TargetDefinition,
};

pub(super) type KobjInputsCapture<'a> =
    dyn Fn(&Invocation, &str) -> Option<crate::kobj_scoped_inputs::KobjScopedInputs> + 'a;

#[derive(Clone, Copy)]
pub(super) struct DeclarationInputs<'a> {
    pub(super) root: &'a Path,
    pub(super) dirs: &'a crate::dirs::DirVars,
    pub(super) target: Option<&'a TargetContext>,
    pub(super) rel_dir: &'a PathBuf,
    pub(super) relative_path: &'a PathBuf,
    pub(super) parent_dir: &'a Path,
    pub(super) states: Option<&'a [crate::make_vars::ConditionalTruth]>,
    pub(super) joined: &'a str,
    pub(super) scope: &'a crate::make_vars::VarScope,
    pub(super) flags: &'a crate::flags::DeclarationFlags<'a>,
    pub(super) imported_paths: Option<&'a crate::includes::ImportedPaths<'a>>,
    pub(super) invocations: &'a Vec<Invocation>,
    pub(super) fetches: &'a Vec<FetchDecl>,
    pub(super) re_libs: &'a Regex,
    pub(super) opts_arch_includes: &'a Vec<(String, String)>,
    pub(super) opts_include_dirs: &'a Vec<String>,
    pub(super) capture_kobj_inputs: &'a KobjInputsCapture<'a>,
}

pub(super) struct DeclarationOutputs<'a> {
    pub(super) flag_report: &'a mut crate::flags::FlagReport,
    pub(super) meta_rules: &'a mut Vec<MetaTargetRule>,
    pub(super) targets: &'a mut Vec<TargetDefinition>,
    pub(super) capability_errors: &'a mut Vec<Diagnostic>,
    pub(super) skipped_programs: &'a mut Vec<String>,
    pub(super) skipped_client_archives: &'a mut Vec<String>,
    pub(super) unresolved_output_paths: &'a mut Vec<String>,
    pub(super) partial_source_lists: &'a mut Vec<String>,
    pub(super) source_inventory_patterns: &'a mut Vec<String>,
    pub(super) source_inventory_needs: &'a mut Vec<crate::ast::SourceInventoryNeed>,
    pub(super) source_inventory_targets: &'a mut Vec<crate::ast::InventoryTargetIdentity>,
}

impl DeclarationOutputs<'_> {
    pub(super) const fn reborrow(&mut self) -> DeclarationOutputs<'_> {
        DeclarationOutputs {
            flag_report: &mut *self.flag_report,
            meta_rules: &mut *self.meta_rules,
            targets: &mut *self.targets,
            capability_errors: &mut *self.capability_errors,
            skipped_programs: &mut *self.skipped_programs,
            skipped_client_archives: &mut *self.skipped_client_archives,
            unresolved_output_paths: &mut *self.unresolved_output_paths,
            partial_source_lists: &mut *self.partial_source_lists,
            source_inventory_patterns: &mut *self.source_inventory_patterns,
            source_inventory_needs: &mut *self.source_inventory_needs,
            source_inventory_targets: &mut *self.source_inventory_targets,
        }
    }
}

impl<'a> DeclarationInputs<'a> {
    pub(super) fn evaluate_sources(
        &self,
        args: &str,
        line: usize,
        vars: &std::collections::HashMap<String, Vec<String>>,
        context: &crate::MakeExprContext<'_>,
        supplied: Option<&[String]>,
    ) -> Result<crate::sources::EvaluatedSources, String> {
        if supplied.is_some() {
            return crate::parser::evaluate_macro_sources_with_files(args, vars, context, supplied);
        }
        let mut sources = crate::parser::evaluate_macro_sources(args, vars, context)?;
        // A single literal source copy needs no writable source checkout.
        if self.joined.contains("$(CP) $< $@") && crate::parser::macro_arg(args, "srcdir").is_none()
        {
            for stem in &mut sources.c {
                if !stem.contains('/')
                    && !self.parent_dir.join(format!("{stem}.c")).exists()
                    && let Some(path) = literal_source_copy(*self, stem)
                {
                    *stem = path;
                }
            }
        }
        if sources.diagnostics.is_empty() {
            return Ok(sources);
        }
        let Some(target) = self.target else {
            return Ok(sources);
        };
        let Some(files) = crate::parser::macro_arg(args, "files").and_then(|raw| {
            let prefix = self
                .joined
                .lines()
                .take(line)
                .collect::<Vec<_>>()
                .join("\n");
            crate::local_make_includes::source_constants::resolve(
                &raw,
                &prefix,
                self.parent_dir,
                self.rel_dir,
                target,
                self.scope,
                line,
            )
        }) else {
            return Ok(sources);
        };
        crate::parser::evaluate_macro_sources_with_files(args, vars, context, Some(&files))
    }

    pub(super) fn includes_at(&self, line: usize) -> crate::includes::IncludeSet {
        crate::includes::declaration_includes(
            self.joined,
            self.flags.scope(),
            line,
            self.rel_dir,
            self.imported_paths,
        )
    }

    /// The declaration's include paths, with the scope of the port's owner
    /// for its compiler flags where that owner's configuration is complete.
    pub(super) fn owner_scope_at(
        &self,
        line: usize,
        rel_dir: &Path,
    ) -> (
        crate::includes::IncludeSet,
        Option<(&'a crate::make_vars::VarScope, usize)>,
    ) {
        let mut includes = self.includes_at(line);
        let owner = self
            .imported_paths
            .and_then(|paths| paths.owner_compiler_scope(line, rel_dir))
            .map(|(scope, at, directories)| {
                includes.dirs = directories.dirs;
                includes.quote_only = directories.quote_only;
                includes.after = directories.after;
                includes.unresolved.clear();
                (scope, at)
            });
        (includes, owner)
    }
}

/// Reads explicit host compiler flags from one concrete build macro.
///
/// Host defaults are supplied by CMake's `AROS_HOST_*FLAGS`, so an
/// unbound `HOST_CFLAGS`/`HOST_CPPFLAGS` reference contributes no additional
/// tokens here. A makefile-local assignment is still expanded at the
/// declaration line. `CROSSTOOLSDIR` is the historical host-tools prefix for
/// these native commands and maps to the host-tools build directory.
pub(super) fn host_compiler_options(
    args: &str,
    scope: &crate::make_vars::VarScope,
    dirs: &crate::dirs::DirVars,
    root: &Path,
    rel_dir: &Path,
    line: usize,
) -> Result<Vec<String>, String> {
    let lookup = |name: &str| match name {
        "CROSSTOOLSDIR" if scope.raw_at(name, line).is_none() => {
            Some("${AROS_HOST_TOOL_DIR}".to_owned())
        }
        "AROS_INCLUDES" if scope.raw_at(name, line).is_none() => {
            Some("${AROS_SDK_INCLUDE_DIR}".to_owned())
        }
        "HOST_CFLAGS" | "HOST_CPPFLAGS" | "HOST_CXXFLAGS" if scope.raw_at(name, line).is_none() => {
            Some(String::new())
        }
        _ => None,
    };
    let context =
        crate::MakeExprContext::new(scope, dirs, line, root, rel_dir).with_lookup(&lookup);
    let mut options = Vec::new();
    for key in ["cppflags", "cflags"] {
        let Some(raw) = crate::parser::macro_arg(args, key) else {
            continue;
        };
        let value = crate::make_expr::evaluate_make_expr(&raw, &context)
            .map_err(|error| format!("{key} cannot be resolved: {error}"))?;
        let tokens: Vec<&str> = value.split_whitespace().collect();
        let mut expects_value = false;
        for token in tokens {
            if token.is_empty()
                || token.contains("$(")
                || token.contains([';', '\\', '"', '\'', '`'])
                || token.chars().any(char::is_control)
            {
                return Err(format!("{key} contains an unsafe compiler argument"));
            }
            if expects_value {
                options.push(token.to_owned());
                expects_value = false;
                continue;
            }
            if !token.starts_with('-') {
                return Err(format!("{key} contains an unexpected argument `{token}`"));
            }
            options.push(token.to_owned());
            expects_value = matches!(
                token,
                "-I" | "-isystem"
                    | "-iquote"
                    | "-idirafter"
                    | "-include"
                    | "-imacros"
                    | "-isysroot"
                    | "-Xclang"
                    | "-Xpreprocessor"
                    | "-Xassembler"
                    | "-Xlinker"
                    | "-B"
                    | "-D"
                    | "-U"
                    | "-std"
                    | "-L"
                    | "-l"
                    | "-T"
                    | "-u"
            );
        }
        if expects_value {
            return Err(format!("{key} ends with an option missing its value"));
        }
    }
    Ok(options)
}

/// An explicit ldflags argument replaces the default HOST_LDFLAGS in build_prog.
/// Unknown host libraries remain explicit native linker operands. The graph
/// uses only declared host providers to add ordering edges and never substitutes
/// a target-ABI archive.
pub(super) fn host_link_options(
    explicit: Option<String>,
    scope: &crate::make_vars::VarScope,
    dirs: &crate::dirs::DirVars,
    root: &Path,
    rel_dir: &Path,
    line: usize,
) -> Result<Vec<String>, String> {
    let Some(raw) = explicit.or_else(|| scope.raw_at("HOST_LDFLAGS", line)) else {
        return Ok(Vec::new());
    };
    let lookup = |name: &str| match name {
        "CROSSTOOLSDIR" if scope.raw_at(name, line).is_none() => {
            Some("${AROS_HOST_TOOL_DIR}".to_owned())
        }
        _ => None,
    };
    let context =
        crate::MakeExprContext::new(scope, dirs, line, root, rel_dir).with_lookup(&lookup);
    let value = crate::make_expr::evaluate_make_expr(&raw, &context)
        .map_err(|error| format!("HOST_LDFLAGS cannot be resolved: {error}"))?;
    let mut options = Vec::new();
    let mut expects_value = false;
    for token in value.split_whitespace() {
        if token.is_empty()
            || token.contains("$(")
            || token.contains([';', '\\', '"', '\'', '`'])
            || token.chars().any(char::is_control)
        {
            return Err("HOST_LDFLAGS contains an unsafe linker argument".to_owned());
        }
        if expects_value {
            options.push(token.to_owned());
            expects_value = false;
            continue;
        }
        if !token.starts_with('-')
            && !token.starts_with('/')
            && !token.starts_with("${")
            && !token.starts_with("./")
            && !token.contains('/')
            && Path::new(token).extension().is_none_or(|ext| ext != "a")
        {
            return Err(format!(
                "HOST_LDFLAGS contains an unexpected argument `{token}`"
            ));
        }
        options.push(token.to_owned());
        expects_value = matches!(token, "-L" | "-l" | "-Xlinker" | "-T" | "-u");
    }
    if expects_value {
        return Err("HOST_LDFLAGS ends with an option missing its value".to_owned());
    }
    Ok(options)
}

fn literal_source_copy(inputs: DeclarationInputs<'_>, stem: &str) -> Option<String> {
    let output = format!("{stem}.c");
    let mut lines = inputs.joined.lines().enumerate().peekable();
    let mut found = None;
    while let Some((index, line)) = lines.next() {
        let Some((target, source)) = line.split_once(':') else {
            continue;
        };
        if target.trim() != output {
            continue;
        }
        if found.is_some()
            || inputs
                .states
                .is_some_and(|s| s.get(index) != Some(&crate::make_vars::ConditionalTruth::True))
        {
            return None;
        }
        let source = source.trim();
        // Make distinguishes C (.c) from C++ (.C).
        if Path::new(source).extension().and_then(|ext| ext.to_str()) != Some("c")
            || source.starts_with('/')
            || !source
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c))
        {
            return None;
        }
        let (_, recipe) = lines.next()?;
        if !recipe.starts_with('\t')
            || recipe.trim().trim_start_matches('@') != "$(CP) $< $@"
            || lines.peek().is_some_and(|(_, s)| s.starts_with('\t'))
        {
            return None;
        }
        let path = inputs.parent_dir.join(source).canonicalize().ok()?;
        if !path.is_file() {
            return None;
        }
        let root = inputs.root.canonicalize().ok()?;
        found = Some(format!(
            "${{AROS_SOURCE_DIR}}/{}",
            path.strip_prefix(root).ok()?.to_str()?.replace('\\', "/")
        ));
    }
    found
}
