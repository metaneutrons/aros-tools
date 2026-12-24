//! One admission boundary for the Mesa source inventories. Compile inputs
//! and unclaimed declarations always use the ordinary evaluation paths.
use super::mesa::mesa26;
use crate::{parser::TargetContext, sources::EvaluatedSources};
use std::path::Path;

pub(crate) mod admission;
pub(crate) use mesa26::{
    apply_llvm_links, generated_order, module_sources, reviewed_fetches, runtime_module_name,
};

pub(crate) struct ArchivePlan {
    pub(crate) sources: Option<EvaluatedSources>,
    pub(crate) allow_empty: bool,
    pub(crate) private_dir: Option<&'static str>,
}

pub(crate) struct Rejection {
    pub(crate) diagnostic: String,
    pub(crate) skipped: String,
}

pub(crate) fn archive_plan(
    root: &Path,
    rel_dir: &Path,
    mmake: &str,
    target: Option<&TargetContext>,
) -> Result<ArchivePlan, Rejection> {
    let sources =
        mesa26::archive_sources(root, rel_dir, mmake, target).map_err(|reason| Rejection {
            diagnostic: format!("Mesa 26 glapi capability: {reason}"),
            skipped: format!("Mesa 26 glapi linklib skipped: {reason}"),
        })?;
    let selected = target.and_then(|t| t.mesa_version.as_deref()) == Some(mesa26::VERSION);
    Ok(ArchivePlan {
        private_dir: sources.is_some().then_some(mesa26::PRIVATE_LIBDIR),
        allow_empty: sources.is_some() && selected && mmake == mesa26::SSE41_MMAKE,
        sources,
    })
}
