//! The Nouveau DRM and Gallium lanes.
//!
//! Two `%build_module` declarations whose source lists are Make manifests of
//! 840 and 109 files, read rather than globbed, plus a compile contract whose
//! flags and includes the mmakefile decides. Both inventories are parsed and
//! checked semantically, including their source counts and materializability.

use super::manifest_inventory;
use crate::ast::{ModuleType, TargetDefinition};
// Nouveau Gallium compiles Mesa sources, so it shares the Mesa compile
// contract and base defines. The coupling is real rather than accidental, and
// it now reads as one capability using another rather than as two families
// sharing a file.
use super::mesa::mesa26;
use super::mesa::CompileContract;
use crate::parser::TargetContext;
use crate::sources::EvaluatedSources;
use std::path::Path;

const NOUVEAU_DRM_DIR: &str = "workbench/hidds/nvgfx";
pub(crate) const DRM_MMAKE: &str = "hidd-nvgfx-drm";
const NOUVEAU_DRM_SOURCE_MANIFEST: &str = "workbench/hidds/nvgfx/sources.drm.mak";
const NOUVEAU_DRM_CORE_SOURCE_COUNT: usize = 79;
const NOUVEAU_DRM_NVIDIA_SOURCE_COUNT: usize = 761;
const NOUVEAU_DRM_TOTAL_SOURCE_COUNT: usize =
    NOUVEAU_DRM_CORE_SOURCE_COUNT + NOUVEAU_DRM_NVIDIA_SOURCE_COUNT;
const NOUVEAU_DRM_SOURCE_PREFIX: &str = "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx";
pub(crate) const GALLIUM_MMAKE: &str = "hidd-nvgfx-gallium";
const NOUVEAU26_GALLIUM_C_SOURCE_COUNT: usize = 83;
const NOUVEAU26_GALLIUM_CXX_SOURCE_COUNT: usize = 26;
const NOUVEAU26_GALLIUM_SOURCE_PREFIX: &str =
    "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/gallium/drivers/nouveau";

/// Selects the three profiles for which the DRM-side Nouveau source snapshot
/// was audited.  The archive has no architecture-specific source lane, but a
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

fn verify_recipe(root: &Path) -> Result<(), String> {
    for (path, key) in [
        ("workbench/hidds/nvgfx/mmakefile.src", "nvgfx-recipe"),
        (NOUVEAU_DRM_SOURCE_MANIFEST, "nvgfx-drm-inventory"),
    ] {
        super::require_file_fingerprint(
            root,
            path,
            crate::fingerprints::fingerprint(key)?,
            "Nouveau",
        )?;
    }
    Ok(())
}

/// Loads the two literal source inventories kept with the Nouveau DRM port.
/// This deliberately does not broaden the local-Make include parser: the
/// capability owns these named, literal inventories and nothing else in the
/// surrounding mixed DRM/Gallium makefile.
pub(crate) fn drm_sources(
    root: &Path,
    relative_dir: &Path,
    mmake: &str,
    target: Option<&TargetContext>,
) -> std::result::Result<Option<EvaluatedSources>, String> {
    if relative_dir != Path::new(NOUVEAU_DRM_DIR) || mmake != DRM_MMAKE {
        return Ok(None);
    }
    nouveau_current_profile(target)?;

    let core = manifest_inventory(root, NOUVEAU_DRM_SOURCE_MANIFEST, "AROS_DRM_CORE_SOURCES")?;
    let nvidia = manifest_inventory(root, NOUVEAU_DRM_SOURCE_MANIFEST, "AROS_DRM_NVIDIA_SOURCES")?;
    if core.len() != NOUVEAU_DRM_CORE_SOURCE_COUNT
        || nvidia.len() != NOUVEAU_DRM_NVIDIA_SOURCE_COUNT
    {
        return Err(format!(
            "{NOUVEAU_DRM_SOURCE_MANIFEST} source inventory has {} core and {} NVIDIA entries, expected {NOUVEAU_DRM_CORE_SOURCE_COUNT} and {NOUVEAU_DRM_NVIDIA_SOURCE_COUNT}",
            core.len(),
            nvidia.len()
        ));
    }

    let mut sources = EvaluatedSources {
        declared: true,
        ..EvaluatedSources::default()
    };
    for source in core.into_iter().chain(nvidia) {
        let physical_source = root.join(NOUVEAU_DRM_DIR).join(format!("{source}.c"));
        if !physical_source.is_file() {
            return Err(format!(
                "{NOUVEAU_DRM_SOURCE_MANIFEST} declares missing C source {}",
                physical_source.display()
            ));
        }
        sources
            .c
            .push(format!("{NOUVEAU_DRM_SOURCE_PREFIX}/{source}"));
    }
    if sources.c.len() != NOUVEAU_DRM_TOTAL_SOURCE_COUNT {
        return Err(format!(
            "{NOUVEAU_DRM_SOURCE_MANIFEST} materialized {} C sources, expected {NOUVEAU_DRM_TOTAL_SOURCE_COUNT}",
            sources.c.len()
        ));
    }
    Ok(Some(sources))
}

pub(crate) struct NouveauDrmCompileContract {
    pub(crate) defines: Vec<String>,
    pub(crate) includes: Vec<String>,
    pub(crate) options: Vec<String>,
}

/// The compile inputs of the legacy `hidd-nvgfx-drm` target, written as an
/// explicit CMake contract so each source can be materialised on a cold tree.
///
/// The legacy target inherits the LLVM toolchain's normal-build `-O2` through
/// `OPTIMIZATION_CFLAGS`; it is not optional for this source snapshot.
/// `drm_edid.c` uses an `__always_inline` table lookup in a `BUILD_BUG_ON`,
/// which Clang cannot reduce at `-O0`.
pub(crate) fn drm_compile_contract(
    root: &Path,
    relative_dir: &Path,
    mmake: &str,
    target: Option<&TargetContext>,
) -> std::result::Result<Option<NouveauDrmCompileContract>, String> {
    if relative_dir != Path::new(NOUVEAU_DRM_DIR)
        || !matches!(mmake, DRM_MMAKE | "hidd-nvgfx-libdrm")
    {
        return Ok(None);
    }
    verify_recipe(root)?;
    let cpu = nouveau_current_profile(target)?;
    if target
        .and_then(|t| t.make_variables.get("NVGFX_ACPI"))
        .is_some_and(|v| v != "no")
    {
        return Err("unreviewed NVGFX_ACPI setting".to_owned());
    }
    if mmake == "hidd-nvgfx-libdrm" {
        return Ok(Some(NouveauDrmCompileContract {
            defines: vec!["NOUVEAU_USE_UTIL_LIST".into()],
            includes: [
                "${AROS_SDK_INCLUDE_DIR}/aros/posixc",
                "${AROS_SDK_INCLUDE_DIR}/aros/stdc",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include/uapi",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/drm/nouveau/include",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/drm",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include/libdrm/nouveau",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/libdrm",
            ]
            .map(str::to_owned)
            .to_vec(),
            options: Vec::new(),
        }));
    }
    let mut defines = [
        "__KERNEL__",
        "CONFIG_NOUVEAU_DEBUG=5",
        "CONFIG_NOUVEAU_DEBUG_DEFAULT=3",
        "CONFIG_DRM_NOUVEAU_GSP_DEFAULT=1",
    ]
    .map(str::to_owned)
    .to_vec();
    if cpu == "x86_64" {
        defines.push("CONFIG_X86".into());
    }
    Ok(Some(NouveauDrmCompileContract {
        defines,
        includes: [
            "${AROS_SDK_INCLUDE_DIR}/aros/posixc",
            "${AROS_SDK_INCLUDE_DIR}/aros/stdc",
            "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include",
            "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include/uapi",
            "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/drm",
            "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/drm/nouveau",
            "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/drm/nouveau/include",
            "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/drm/nouveau/include/nvkm",
            "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/drm/nouveau/nvkm",
            "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/drm/nouveau/nvkm/subdev/gsp",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        options: [
            "-O2",
            "-Wno-uninitialized",
            "-Wno-strict-aliasing",
            "-Wno-unused-but-set-variable",
            "-Wno-unused-variable",
            "-Wno-unused-function",
            "-Wno-missing-braces",
            "-std=gnu11",
            "-fno-strict-aliasing",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
    }))
}

pub(crate) fn validate_drm(
    root: &Path,
    relative_dir: &Path,
    target: Option<&TargetContext>,
    targets: &[TargetDefinition],
) -> std::result::Result<(), String> {
    if relative_dir != Path::new(NOUVEAU_DRM_DIR) {
        return Ok(());
    }
    let expected_sources = drm_sources(root, relative_dir, DRM_MMAKE, target)?
        .ok_or_else(|| format!("missing source capability for {DRM_MMAKE}"))?;
    let expected_flags = drm_compile_contract(root, relative_dir, DRM_MMAKE, target)?
        .ok_or_else(|| format!("missing compile capability for {DRM_MMAKE}"))?;
    let matching = targets
        .iter()
        .filter(|candidate| candidate.mmake_name == DRM_MMAKE)
        .collect::<Vec<_>>();
    let [declaration] = matching.as_slice() else {
        return Err(format!(
            "requires exactly one {DRM_MMAKE} declaration, found {}",
            matching.len()
        ));
    };
    let includes_match = declaration.include_dirs == expected_flags.includes;
    let exact = declaration.target_name == "drm_nouveau"
        && declaration.module_type == ModuleType::LinkLib
        && !declaration.genmodule_only
        && !declaration.empty_archive
        && declaration.source_files == expected_sources.c
        && declaration.cxx_source_files.is_empty()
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
        && declaration.linklib_output_dir.is_none()
        && declaration.canonical_linklib_output
        && declaration.canonical_linklib_eligible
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
            "source, language, flag, include or canonical-output contract differs from the audited Nouveau DRM capability"
                .to_owned(),
        );
    }
    Ok(())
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
    if relative_dir != Path::new(NOUVEAU_DRM_DIR) || mmake != GALLIUM_MMAKE {
        return Ok(None);
    }
    nouveau_current_profile(target)?;

    if target.and_then(|profile| profile.mesa_version.as_deref()) != Some(mesa26::VERSION) {
        return Ok(None);
    }
    verify_recipe(root)?;
    let c = manifest_inventory(root, "workbench/hidds/nvgfx/mmakefile.src", "C_SOURCES")?;
    let cxx = manifest_inventory(
        root,
        "workbench/hidds/nvgfx/mmakefile.src",
        "NV50_CODEGEN_SOURCES",
    )?;
    if c.len() != NOUVEAU26_GALLIUM_C_SOURCE_COUNT
        || cxx.len() != NOUVEAU26_GALLIUM_CXX_SOURCE_COUNT
    {
        return Err(format!(
            "Mesa 26.3.0 Nouveau inventory has {} C and {} C++ entries, expected {NOUVEAU26_GALLIUM_C_SOURCE_COUNT} and {NOUVEAU26_GALLIUM_CXX_SOURCE_COUNT}",
            c.len(),
            cxx.len()
        ));
    }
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
    if relative_dir != Path::new(NOUVEAU_DRM_DIR) || mmake != GALLIUM_MMAKE {
        return Ok(None);
    }
    let profile = nouveau_current_profile(target)?;
    if target.and_then(|context| context.mesa_version.as_deref()) != Some(mesa26::VERSION) {
        return Ok(None);
    }
    let mut defines = mesa26::common_defines(profile);
    defines.extend(["PACKAGE_VERSION=\"26.3.0\"", "NOUVEAU_USE_UTIL_LIST"].map(str::to_owned));
    Ok(Some(CompileContract {
        defines,
        undefines: Vec::new(),
        includes: [
            "${AROS_SDK_INCLUDE_DIR}/aros/posixc",
            "${AROS_SDK_INCLUDE_DIR}/aros/stdc",
            "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/gallium/include",
            "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/gallium/auxiliary",
            "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/include",
            "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src",
            "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/mesa",
            "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/gallium/drivers/nouveau",
            "${AROS_BUILD_DIR}/gen/workbench/libs/mesa/26.3.0/src/compiler/nir",
            "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/gallium/drivers/nouveau/codegen",
            "${AROS_BUILD_DIR}/gen/workbench/libs/mesa/26.3.0/src/mesa/main",
            "${AROS_BUILD_DIR}/gen/workbench/libs/mesa/26.3.0/src",
            "${AROS_BUILD_DIR}/gen/workbench/libs/mesa/26.3.0/src/compiler",
            "${AROS_BUILD_DIR}/gen/workbench/libs/mesa/26.3.0/src/compiler/glsl",
            "${AROS_BUILD_DIR}/gen/workbench/libs/mesa/26.3.0/src/util",
            "${AROS_BUILD_DIR}/gen/workbench/libs/mesa/26.3.0/src/util/format",
            "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/compiler",
            "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/compiler/nir",
            "${AROS_BUILD_DIR}/gen/workbench/libs/mesa/src/compiler/nir",
            "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/nouveau/headers",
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
    if relative_dir != Path::new(NOUVEAU_DRM_DIR)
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
