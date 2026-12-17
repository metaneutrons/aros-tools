//! Versioned Mesa 26.3 capability facade and profile policy.

use super::{inventory_stems, CompileContract};
use crate::ast::{
    ModuleType, PythonGeneratorJob, PythonOutputsDecl, PythonPackageDecl, TargetDefinition,
};
use crate::capability::profile::{describe, LlvmAbi};
use crate::capability::{require_file_fingerprint, require_file_fingerprint_one_of};
use crate::fetch::FetchDecl;
use crate::fingerprints::fingerprint;
use crate::parser::TargetContext;
use std::path::Path;

pub(crate) const SSE41_MMAKE: &str = "mesa3d-linklib-mesa-sse41";

// The inventories use static strings, so join paths at compile time.
macro_rules! mesa_version {
    () => {
        "26.3.0"
    };
}
pub(crate) use mesa_version;
macro_rules! mesa_path {
    (source, $suffix:literal) => {
        concat!(
            "${AROS_PORTS_DIR}/mesa/mesa-",
            $crate::capability::mesa::mesa26::mesa_version!(),
            $suffix
        )
    };
    (generated, $suffix:literal) => {
        concat!(
            "${AROS_BUILD_DIR}/gen/workbench/libs/mesa/",
            $crate::capability::mesa::mesa26::mesa_version!(),
            $suffix
        )
    };
}
pub(crate) use mesa_path;
const PATCH: &str = concat!(
    "${AROS_SOURCE_DIR}/workbench/libs/mesa/mesa-",
    mesa_version!(),
    "-aros.diff"
);
pub(crate) const PACKAGE_VERSION: &str = concat!("PACKAGE_VERSION=\"", mesa_version!(), "\"");
mod llvm_links;
pub(crate) use llvm_links::apply_llvm_links;
mod archive;
mod compile;
#[cfg(test)]
pub(crate) use compile::compile_contract;
pub(crate) use compile::{common_defines, source_compile_contract};
mod generators;
use generators::job;
pub(crate) use generators::{
    parse_compiler, parse_core, parse_galliumaux, parse_glapi, parse_mesautil, parse_v3d,
    v3d_lane_is_absent, validate_empty_sse41,
};
mod sources;
use fetches::{verified_python_packages, verify_mesa_fetch};
pub(crate) use sources::{archive_sources, glapi_sources, module_sources, runtime_module_name};
use sources::{has_archive_sources, LLVMPPIPE_SOURCE_NAMES};
use sources::{target_identity, Mesa26Target};
pub(crate) mod vulkan;

pub(crate) const VERSION: &str = mesa_version!();
pub(crate) const SOURCE_ROOT: &str = mesa_path!(source, "");
pub(crate) const BUILD_ROOT: &str = mesa_path!(generated, "");
pub(crate) const GLAPI_DIR: &str = "workbench/libs/mesa/libglapi";
pub(crate) const GLAPI_MMAKE: &str = "mesa3d-linklib-glapi";
pub(crate) const PRIVATE_LIBDIR: &str = concat!("${AROS_BUILD_DIR}/gen/lib/mesa", mesa_version!());
pub(crate) fn generated_order(
    targets: &[TargetDefinition],
    target: Option<&TargetContext>,
) -> Vec<crate::ast::MetaTargetRule> {
    if !matches!(profile(target), Ok(Some(_))) {
        return Vec::new();
    }
    targets
        .iter()
        .filter_map(|t| {
            let identity = target_identity(&t.dir_path, &t.mmake_name)?;
            let dependencies = match identity {
                Mesa26Target::GalliumVmLibrary => vec![
                    "workbench-libs-llvm",
                    "mesa3d-linklib-compiler-generated",
                    "mesa3d-linklib-mesa-generated",
                    "mesa3d-linklib-mesautil-generated",
                ],
                Mesa26Target::V3dLinkLibrary => vec![
                    "linklibs-gallium_v3d-generated",
                    "mesa3d-linklib-compiler-generated",
                    "mesa3d-linklib-mesautil-generated",
                ],
                _ => return None,
            };
            Some(crate::ast::MetaTargetRule {
                name: t.mmake_name.clone(),
                dependencies: dependencies.into_iter().map(str::to_owned).collect(),
            })
        })
        .collect()
}

pub(crate) fn profile(target: Option<&TargetContext>) -> Result<Option<&'static str>, String> {
    let Some(target) = target else {
        return Ok(None);
    };
    if target.mesa_version.as_deref() != Some(VERSION) {
        return Ok(None);
    }
    match LlvmAbi::selected(target) {
        Some(abi @ (LlvmAbi::Pc | LlvmAbi::ArmHard | LlvmAbi::Aarch64)) => Ok(Some(abi.cpu())),
        _ => Err(format!(
            "Mesa 26.3.0 capability does not support target profile {}",
            describe(target)
        )),
    }
}

mod fetches;
pub(crate) use fetches::reviewed_fetches;

#[cfg(test)]
#[path = "mesa26_tests.rs"]
mod tests;
