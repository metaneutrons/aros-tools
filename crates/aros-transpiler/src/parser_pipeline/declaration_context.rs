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

impl DeclarationInputs<'_> {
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
        let sources = crate::parser::evaluate_macro_sources(args, vars, context)?;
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
}
