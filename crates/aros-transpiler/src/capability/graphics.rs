//! One admission boundary for the Mesa and Nouveau families. Unclaimed
//! declarations retain the ordinary source and flag evaluation paths.
use super::{
    mesa::{mesa26, CompileContract},
    nouveau,
};
use crate::{
    dirs::DirVars, flags::FlagSet, includes::IncludeSet, parser::TargetContext,
    sources::EvaluatedSources,
};
use std::path::Path;

pub(crate) mod admission;
pub(crate) use mesa26::{
    apply_llvm_links, generated_order, module_sources, reviewed_fetches, runtime_module_name,
};

pub(crate) struct ArchivePlan {
    pub(crate) sources: Option<EvaluatedSources>,
    pub(crate) compile: Option<CompileContract>,
    pub(crate) allow_empty: bool,
    pub(crate) canonical: bool,
    pub(crate) private_dir: Option<&'static str>,
}

pub(crate) struct Rejection {
    pub(crate) diagnostic: String,
    pub(crate) skipped: Option<String>,
}

impl CompileContract {
    pub(crate) fn apply(self, flags: &mut FlagSet, includes: &mut IncludeSet) {
        flags.defines = self.defines;
        flags.undefines = self.undefines;
        flags.compile_options = self.options;
        flags.link_options.clear();
        includes.dirs = self.includes;
        includes.arch_modules.clear();
    }
}

pub(crate) fn archive_plan(
    root: &Path,
    dirs: &DirVars,
    rel_dir: &Path,
    mmake: &str,
    target: Option<&TargetContext>,
    declaration: &str,
) -> Result<ArchivePlan, Rejection> {
    let reject = |kind: &str, phase: &str, reason: String| {
        let detail = if phase == "compile" {
            "compile contract"
        } else {
            "archive capability"
        };
        Rejection {
            diagnostic: format!(
                "{declaration} no longer matches the {kind} {phase} capability: {reason}"
            ),
            skipped: Some(format!("{declaration} {kind} {detail} skipped: {reason}")),
        }
    };
    let mesa =
        mesa26::archive_sources(root, rel_dir, mmake, target).map_err(|reason| Rejection {
            diagnostic: format!("Mesa 26 glapi capability: {reason}"),
            skipped: Some(format!("Mesa 26 glapi linklib skipped: {reason}")),
        })?;
    let drm = nouveau::drm_sources(root, rel_dir, mmake, target)
        .map_err(|e| reject("Nouveau DRM", "archive", e))?;
    let gallium = nouveau::gallium_sources(root, rel_dir, mmake, target)
        .map_err(|e| reject("Nouveau Gallium", "archive", e))?;
    let selected = target.and_then(|t| t.mesa_version.as_deref()) == Some(mesa26::VERSION);
    let allow_empty = mesa.is_some() && selected && mmake == mesa26::SSE41_MMAKE;
    let private = mesa.is_some() || (gallium.is_some() && selected);
    let mesa_compile = mesa26::source_compile_contract(root, dirs, rel_dir, mmake, target)
        .map_err(|e| reject("Mesa", "compile", e))?;
    let drm_compile = nouveau::drm_compile_contract(root, rel_dir, mmake, target)
        .map_err(|e| reject("Nouveau DRM", "compile", e))?
        .map(|contract| CompileContract {
            defines: contract.defines,
            undefines: Vec::new(),
            options: contract.options,
            includes: contract.includes,
        });
    let compile = nouveau::gallium_compile_contract(rel_dir, mmake, target)
        .map_err(|e| reject("Nouveau Gallium", "compile", e))?
        .or(drm_compile)
        .or(mesa_compile);
    if allow_empty && compile.is_none() {
        return Err(Rejection {
            diagnostic: "Mesa 26 empty SSE4.1 compile contract is absent".to_owned(),
            skipped: None,
        });
    }
    Ok(ArchivePlan {
        canonical: drm.is_some() || gallium.is_some(),
        private_dir: private.then_some(mesa26::PRIVATE_LIBDIR),
        allow_empty,
        compile,
        sources: mesa.or(drm).or(gallium),
    })
}

pub(crate) fn apply_module_contract(
    root: &Path,
    dirs: &DirVars,
    rel_dir: &Path,
    mmake: &str,
    target: Option<&TargetContext>,
    flags: &mut FlagSet,
    includes: &mut IncludeSet,
) -> std::result::Result<bool, String> {
    let Some(contract) = mesa26::source_compile_contract(root, dirs, rel_dir, mmake, target)?
    else {
        return Ok(false);
    };
    contract.apply(flags, includes);
    Ok(true)
}
