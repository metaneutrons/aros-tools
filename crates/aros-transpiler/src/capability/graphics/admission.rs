//! Typed graphics admission results for the general parser pipeline.

use super::{mesa26, nouveau};
use crate::ast::{PythonOutputsDecl, TargetDefinition};
use crate::dirs::DirVars;
use crate::fetch::FetchDecl;
use crate::make_vars::VarScope;
use crate::parser::unique_mmake_owners;
use crate::parser::TargetContext;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub struct GeneratorContext<'a> {
    pub port_scope: Option<(&'a VarScope, &'a str)>,
    pub root: &'a Path,
    pub dirs: &'a DirVars,
    pub rel_dir: &'a Path,
    pub invocation_owners: &'a BTreeMap<String, usize>,
    pub targets: &'a [TargetDefinition],
    pub ownership_fetches: &'a [FetchDecl],
    pub target: Option<&'a TargetContext>,
}

#[derive(Clone, Copy)]
pub struct ValidationContext<'a> {
    pub dirs: &'a DirVars,
    pub root: &'a Path,
    pub rel_dir: &'a Path,
    pub invocation_owners: &'a BTreeMap<String, usize>,
    pub targets: &'a [TargetDefinition],
    pub ownership_fetches: &'a [FetchDecl],
    pub target: Option<&'a TargetContext>,
}

#[derive(Default)]
pub struct StageResult {
    pub outputs: Vec<PythonOutputsDecl>,
    pub failures: Vec<Failure>,
    pub removals: Vec<TargetRemoval>,
}

pub struct Failure {
    pub owners: Vec<String>,
    pub message: String,
    pub skipped_program: Option<String>,
}

pub enum TargetRemoval {
    Mmake(String),
    Directory(PathBuf),
}

/// Profile selection governs compilation independently of inventory checks.
/// An unknown profile is never evidence for exclusion.
pub fn excludes_directory(dir: &Path, target: Option<&TargetContext>) -> bool {
    mesa26::v3d_lane_is_absent(dir, target).unwrap_or(false)
}

/// Admits Mesa's audited generator products as one package-specific stage.
/// The caller remains responsible for applying graph removals and diagnostics.
pub fn admit_generators(context: GeneratorContext<'_>) -> StageResult {
    let GeneratorContext {
        port_scope,
        root,
        dirs,
        rel_dir,
        invocation_owners,
        targets,
        ownership_fetches,
        target,
    } = context;
    let mut result = StageResult::default();
    let Some(version) = target
        .and_then(|profile| profile.mesa_version.as_deref())
        .filter(|version| !version.is_empty())
    else {
        return result;
    };
    if version != mesa26::VERSION {
        if rel_dir == Path::new(mesa26::GLAPI_DIR) {
            result.failures.push(Failure {
                owners: unique_mmake_owners(invocation_owners, &[mesa26::GLAPI_MMAKE])
                    .unwrap_or_default(),
                message: format!(
                    "no verified generator outputs for requested Mesa version {version}"
                ),
                skipped_program: None,
            });
        }
        return result;
    }

    if let (Some((scope, joined)), Some(recipe)) = (port_scope, mesa26::vulkan::recipe(rel_dir)) {
        let make_context =
            crate::make_expr::MakeExprContext::new(scope, dirs, usize::MAX, root, rel_dir)
                .without_filesystem();
        match recipe.outputs(
            &make_context,
            joined,
            root,
            targets,
            ownership_fetches,
            target,
        ) {
            Ok(group) => result.outputs.push(group),
            Err(reason) => result.failures.push(Failure {
                owners: vec![recipe.consumer.to_owned()],
                message: reason.clone(),
                skipped_program: Some(format!("{}: {reason}", rel_dir.display())),
            }),
        }
    }

    match mesa26::parse_glapi(root, dirs, rel_dir, target, targets, ownership_fetches) {
        Ok(Some(declaration)) => result.outputs.push(declaration),
        Ok(None) => {}
        Err(reason) => result.failures.push(Failure {
            owners: unique_mmake_owners(invocation_owners, &["mesa3d-linklib-glapi"])
                .unwrap_or_default(),
            message: format!(
                "Mesa glapi generator no longer matches its closed capability: {reason}"
            ),
            skipped_program: Some(format!(
                "{}: Mesa glapi Python generator skipped: {reason}",
                rel_dir.display()
            )),
        }),
    }

    match mesa26::parse_mesautil(root, dirs, rel_dir, target, targets, ownership_fetches) {
        Ok(Some(declaration)) => result.outputs.push(declaration),
        Ok(None) => {}
        Err(reason) => result.failures.push(Failure {
            owners: unique_mmake_owners(
                invocation_owners,
                &["mesa3d-linklib-mesautil", "mesa3d-linklib-mesadevutil"],
            )
            .unwrap_or_default(),
            message: format!(
                "Mesa utility generator no longer matches its closed capability: {reason}"
            ),
            skipped_program: Some(format!(
                "{}: Mesa utility Python generator skipped: {reason}",
                rel_dir.display()
            )),
        }),
    }

    let archive_owner = match rel_dir.to_str() {
        Some("workbench/libs/mesa/libcompiler") => Some("mesa3d-linklib-compiler"),
        Some("workbench/libs/mesa/libgalliumaux") => Some("mesa3d-linklib-galliumauxiliary"),
        Some("workbench/libs/mesa/libmesa") => Some("mesa3d-linklib-mesa"),
        _ => None,
    };
    let archive_result = match archive_owner {
        Some("mesa3d-linklib-compiler") => {
            mesa26::parse_compiler(root, dirs, rel_dir, target, targets, ownership_fetches)
        }
        Some("mesa3d-linklib-galliumauxiliary") => {
            mesa26::parse_galliumaux(root, dirs, rel_dir, target, targets, ownership_fetches)
        }
        Some("mesa3d-linklib-mesa") => {
            mesa26::parse_core(root, dirs, rel_dir, target, targets, ownership_fetches)
        }
        _ => Ok(None),
    };
    match archive_result {
        Ok(Some(declaration)) => result.outputs.push(declaration),
        Ok(None) => {}
        Err(reason) => {
            if let Some(owner) = archive_owner {
                result.removals.push(TargetRemoval::Mmake(owner.to_owned()));
            }
            result.failures.push(Failure {
                owners: archive_owner
                    .and_then(|owner| unique_mmake_owners(invocation_owners, &[owner]))
                    .unwrap_or_default(),
                message: format!(
                    "Mesa archive/generator no longer matches its closed capability: {reason}"
                ),
                skipped_program: Some(format!(
                    "{}: Mesa archive/generator capability skipped: {reason}",
                    rel_dir.display()
                )),
            });
        }
    }

    if excludes_directory(rel_dir, target) {
        result
            .removals
            .push(TargetRemoval::Directory(rel_dir.to_path_buf()));
    }
    match mesa26::parse_v3d(root, dirs, rel_dir, target, targets, ownership_fetches) {
        Ok(Some(declaration)) => result.outputs.push(declaration),
        Ok(None) => {}
        Err(reason) => {
            result
                .removals
                .push(TargetRemoval::Mmake("linklibs-gallium_v3d".to_owned()));
            result.failures.push(Failure {
                owners: unique_mmake_owners(invocation_owners, &["linklibs-gallium_v3d"])
                    .unwrap_or_default(),
                message: format!(
                    "Mesa V3D archive/generators no longer match their closed capability: {reason}"
                ),
                skipped_program: Some(format!(
                    "{}: Mesa V3D archive/generator capability skipped: {reason}",
                    rel_dir.display()
                )),
            });
        }
    }

    result
}

/// Validates the Mesa empty SSE4.1 archive before the parser admits generator
/// outputs. A drift rejection includes the corresponding graph removal action.
pub fn validate_targets(context: ValidationContext<'_>) -> StageResult {
    let ValidationContext {
        dirs,
        root,
        rel_dir,
        invocation_owners,
        targets,
        ownership_fetches,
        target,
    } = context;
    let mut result = StageResult::default();
    if let Err(reason) =
        mesa26::validate_empty_sse41(root, dirs, rel_dir, target, targets, ownership_fetches)
    {
        result
            .removals
            .push(TargetRemoval::Mmake(mesa26::SSE41_MMAKE.to_owned()));
        result.failures.push(Failure {
            owners: unique_mmake_owners(invocation_owners, &[mesa26::SSE41_MMAKE])
                .unwrap_or_default(),
            message: format!(
                "Mesa SSE4.1 link library no longer matches its closed capability: {reason}"
            ),
            skipped_program: Some(format!(
                "{}: Mesa SSE4.1 link library skipped: {reason}",
                rel_dir.display()
            )),
        });
    }
    // Each validator inspects only its own declarations. Reject a drifted
    // inventory as a unit before the parser binds the remaining targets.
    for (owner, label, validate) in [
        (
            nouveau::DRM_MMAKE,
            "Nouveau DRM",
            nouveau::validate_drm as LinkValidator,
        ),
        (
            nouveau::GALLIUM_MMAKE,
            "Nouveau Gallium",
            nouveau::validate_gallium,
        ),
    ] {
        let owners: Vec<_> = targets
            .iter()
            .filter(|candidate| candidate.mmake_name == owner)
            .map(|candidate| candidate.mmake_name.clone())
            .collect();
        if owners.is_empty() {
            continue;
        }
        if let Err(reason) = validate(root, rel_dir, target, targets) {
            result.removals.push(TargetRemoval::Mmake(owner.to_owned()));
            result.failures.push(Failure {
                owners,
                message: format!(
                    "{label} link library no longer matches its closed capability: {reason}"
                ),
                skipped_program: Some(format!(
                    "{}: {label} link library skipped: {reason}",
                    rel_dir.display()
                )),
            });
        }
    }
    result
}

type LinkValidator =
    fn(&Path, &Path, Option<&TargetContext>, &[TargetDefinition]) -> Result<(), String>;
