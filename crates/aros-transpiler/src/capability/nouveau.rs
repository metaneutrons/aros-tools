//! The Nouveau Gallium lane.
//!
//! `hidd-nvgfx-drm` and `hidd-nvgfx-libdrm` are ordinary link libraries and
//! take the generic path. The Gallium archive compiles Mesa sources with flags
//! from `mesa.cfg`, which the generic evaluator cannot read yet, so its compile
//! contract is written out here. Only the recipe block those flags were taken
//! from is bound; the rest of the shared mmakefile may change freely.

use super::{manifest_inventory, normalized_make_capability_block};
use crate::ast::{ModuleType, TargetDefinition};
// Nouveau Gallium compiles Mesa sources, so it shares the Mesa compile
// contract and base defines.
use super::mesa::mesa26;
use super::mesa::CompileContract;
use crate::parser::TargetContext;
use crate::sources::EvaluatedSources;
use std::path::Path;

const NOUVEAU_DIR: &str = "workbench/hidds/nvgfx";
const NOUVEAU_RECIPE: &str = "workbench/hidds/nvgfx/mmakefile.src";
pub(crate) const GALLIUM_MMAKE: &str = "hidd-nvgfx-gallium";
const NOUVEAU26_GALLIUM_SOURCE_PREFIX: &str =
    mesa26::mesa_path!(source, "/src/gallium/drivers/nouveau");

/// Selects the profiles for which the Nouveau Gallium archive was audited.  The archive has no architecture-specific source lane, but a
/// concrete profile is still required so unsupported configurations cannot
/// silently inherit this closed capability.
fn nouveau_current_profile(
    target: Option<&TargetContext>,
) -> std::result::Result<&'static str, String> {
    let Some(profile) = target else {
        return Err("Nouveau archive capability requires a concrete target profile".to_owned());
    };
    super::profile::LlvmAbi::require(profile, "Nouveau archive capability")
        .map(super::profile::LlvmAbi::cpu)
}

/// Binds the Gallium recipe: its include list, source selection and
/// `%build_linklib`, up to the next declaration's `USER_INCLUDES`. The source
/// inventories above it are read from the mmakefile and need no pin.
fn verify_gallium_recipe(root: &Path) -> Result<(), String> {
    let content = aros_common::read_source(&root.join(NOUVEAU_RECIPE))
        .map_err(|error| format!("cannot read {NOUVEAU_RECIPE}: {error}"))?;
    let block = normalized_make_capability_block(&content, "USER_INCLUDES", "USER_INCLUDES")
        .ok_or_else(|| format!("{NOUVEAU_RECIPE} has no delimited Gallium recipe"))?;
    let expected = crate::fingerprints::fingerprint("nvgfx-gallium-recipe")?;
    let actual = aros_common::sha256_bytes(block.as_bytes()).to_string();
    if actual == expected {
        return Ok(());
    }
    Err(format!(
        "Nouveau: unsupported upstream recipe drift in the Gallium block of {NOUVEAU_RECIPE} (expected fingerprint {expected}, found {actual}); the transpiler capability must be reviewed and updated"
    ))
}

/// Loads the reviewed Mesa 26 Nouveau Gallium source lanes.  The upstream
/// `Makefile.sources` lives below the fetched port tree and cannot be read on
/// a cold configure, so the AROS port keeps this versioned, literal inventory
/// beside the declaring mmakefile.  It deliberately names only extensionless
/// stems: the C/C++ lane is the declaration's source-language authority.
pub(crate) fn gallium_sources(
    root: &Path,
    relative_dir: &Path,
    mmake: &str,
    target: Option<&TargetContext>,
) -> std::result::Result<Option<EvaluatedSources>, String> {
    if relative_dir != Path::new(NOUVEAU_DIR) || mmake != GALLIUM_MMAKE {
        return Ok(None);
    }
    nouveau_current_profile(target)?;

    if target.and_then(|profile| profile.mesa_version.as_deref()) != Some(mesa26::VERSION) {
        return Ok(None);
    }
    verify_gallium_recipe(root)?;
    let c = manifest_inventory(root, NOUVEAU_RECIPE, "C_SOURCES")?;
    let cxx = manifest_inventory(root, NOUVEAU_RECIPE, "NV50_CODEGEN_SOURCES")?;
    let materialize = |sources: Vec<String>, suffix: &str, language: &str| {
        sources
            .into_iter()
            .map(|source| {
                source
                    .strip_suffix(suffix)
                    .map(|stem| format!("{NOUVEAU26_GALLIUM_SOURCE_PREFIX}/{stem}"))
                    .ok_or_else(|| {
                        format!(
                            "Mesa 26.3.0 Nouveau {language} inventory entry lacks {suffix}: {source}"
                        )
                    })
            })
            .collect::<std::result::Result<Vec<_>, _>>()
    };
    Ok(Some(EvaluatedSources {
        c: materialize(c, ".c", "C")?,
        cxx: materialize(cxx, ".cpp", "C++")?,
        declared: true,
        ..EvaluatedSources::default()
    }))
}

/// The reviewed compile contract for the Mesa 26 Nouveau Gallium port.
/// Its C++ lane is intentionally an ordinary C++14 lane, not the tiny Mesa
/// compiler `cxx-compat/new` shim: Nouveau uses the real STL container API.
/// A target toolchain must therefore provide its own compatible C++ headers
/// and runtime before this archive can be built.
pub(crate) fn gallium_compile_contract(
    relative_dir: &Path,
    mmake: &str,
    target: Option<&TargetContext>,
) -> std::result::Result<Option<CompileContract>, String> {
    if relative_dir != Path::new(NOUVEAU_DIR) || mmake != GALLIUM_MMAKE {
        return Ok(None);
    }
    let profile = nouveau_current_profile(target)?;
    if target.and_then(|context| context.mesa_version.as_deref()) != Some(mesa26::VERSION) {
        return Ok(None);
    }
    let mut defines = mesa26::common_defines(profile);
    defines.extend([mesa26::PACKAGE_VERSION, "NOUVEAU_USE_UTIL_LIST"].map(str::to_owned));
    Ok(Some(CompileContract {
        defines,
        undefines: Vec::new(),
        includes: [
            "${AROS_SDK_INCLUDE_DIR}/aros/posixc",
            "${AROS_SDK_INCLUDE_DIR}/aros/stdc",
            mesa26::mesa_path!(source, "/src/gallium/include"),
            mesa26::mesa_path!(source, "/src/gallium/auxiliary"),
            mesa26::mesa_path!(source, "/include"),
            mesa26::mesa_path!(source, "/src"),
            mesa26::mesa_path!(source, "/src/mesa"),
            mesa26::mesa_path!(source, "/src/gallium/drivers/nouveau"),
            mesa26::mesa_path!(generated, "/src/compiler/nir"),
            mesa26::mesa_path!(source, "/src/gallium/drivers/nouveau/codegen"),
            mesa26::mesa_path!(generated, "/src/mesa/main"),
            mesa26::mesa_path!(generated, "/src"),
            mesa26::mesa_path!(generated, "/src/compiler"),
            mesa26::mesa_path!(generated, "/src/compiler/glsl"),
            mesa26::mesa_path!(generated, "/src/util"),
            mesa26::mesa_path!(generated, "/src/util/format"),
            mesa26::mesa_path!(source, "/src/compiler"),
            mesa26::mesa_path!(source, "/src/compiler/nir"),
            "${AROS_BUILD_DIR}/gen/workbench/libs/mesa/src/compiler/nir",
            mesa26::mesa_path!(source, "/src/nouveau/headers"),
            "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include/uapi",
            "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include/libdrm/nouveau",
            "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/libdrm",
            "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/libdrm/nouveau",
            "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include/uapi/drm",
            "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        options: [
            "$<$<COMPILE_LANGUAGE:C>:-std=gnu11>",
            "$<$<COMPILE_LANGUAGE:CXX>:-std=gnu++17>",
            "-fno-strict-aliasing",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
    }))
}

pub(crate) fn validate_gallium(
    root: &Path,
    relative_dir: &Path,
    target: Option<&TargetContext>,
    targets: &[TargetDefinition],
) -> std::result::Result<(), String> {
    if relative_dir != Path::new(NOUVEAU_DIR)
        || target.and_then(|profile| profile.mesa_version.as_deref()) != Some(mesa26::VERSION)
    {
        return Ok(());
    }
    let expected_sources = gallium_sources(root, relative_dir, GALLIUM_MMAKE, target)?
        .ok_or_else(|| format!("missing source capability for {GALLIUM_MMAKE}"))?;
    let expected_flags = gallium_compile_contract(relative_dir, GALLIUM_MMAKE, target)?
        .ok_or_else(|| format!("missing compile capability for {GALLIUM_MMAKE}"))?;
    let matching = targets
        .iter()
        .filter(|candidate| candidate.mmake_name == GALLIUM_MMAKE)
        .collect::<Vec<_>>();
    let [declaration] = matching.as_slice() else {
        return Err(format!(
            "requires exactly one {GALLIUM_MMAKE} declaration, found {}",
            matching.len()
        ));
    };
    let includes_match = declaration.include_dirs == expected_flags.includes;
    let exact = declaration.target_name == "gallium_nouveau"
        && declaration.module_type == ModuleType::LinkLib
        && !declaration.genmodule_only
        && !declaration.empty_archive
        && declaration.source_files == expected_sources.c
        && declaration.cxx_source_files == expected_sources.cxx
        && declaration.objc_source_files.is_empty()
        && declaration.asm_source_files.is_empty()
        && declaration.use_libs.is_empty()
        && declaration.dependencies.is_empty()
        && declaration.dir_path == relative_dir
        && declaration.target_dir.is_none()
        && !declaration.variant_32bit
        && declaration.link_libs.is_empty()
        && declaration.declared_mod_type.is_none()
        && declaration.mod_suffix.is_none()
        && declaration.linklib_name.is_none()
        && declaration.genmodule_linklibs.is_none()
        && declaration.linklib_output_dir.as_deref() == Some(mesa26::PRIVATE_LIBDIR)
        && !declaration.canonical_linklib_output
        && !declaration.canonical_linklib_eligible
        && declaration.compiler_flags.is_empty()
        && declaration.arch_modules.is_empty()
        && declaration.arch_includes.is_empty()
        && declaration.undefines.is_empty()
        && declaration.link_options.is_empty()
        && declaration.arch_sources.is_empty()
        && declaration.arch_defines.is_empty()
        && declaration.arch_compile_options.is_empty()
        && declaration.defines == expected_flags.defines
        && includes_match
        && declaration.compile_options == expected_flags.options;
    if !exact {
        return Err(
            "source, language, flag, include or canonical-output contract differs from the audited Nouveau Gallium capability"
                .to_owned(),
        );
    }
    Ok(())
}
