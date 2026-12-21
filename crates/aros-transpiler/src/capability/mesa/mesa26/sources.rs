//! Mesa 26 source identities and source/module contracts.

use super::{
    fingerprint, profile, require_file_fingerprint, BUILD_ROOT, GLAPI_DIR, GLAPI_MMAKE,
    SOURCE_ROOT, SSE41_MMAKE,
};
use crate::parser::TargetContext;
use crate::sources::EvaluatedSources;
use std::path::Path;

pub(super) const LLVMPPIPE_SOURCE_NAMES: &[&str] = &[
    "lp_bld_alpha",
    "lp_bld_blend_aos",
    "lp_bld_blend",
    "lp_bld_blend_logicop",
    "lp_bld_depth",
    "lp_bld_interp",
    "lp_clear",
    "lp_context",
    "lp_cs_tpool",
    "lp_draw_arrays",
    "lp_fence",
    "lp_flush",
    "lp_jit",
    "lp_linear",
    "lp_linear_fastpath",
    "lp_linear_interp",
    "lp_linear_sampler",
    "lp_memory",
    "lp_perf",
    "lp_query",
    "lp_rast",
    "lp_rast_debug",
    "lp_rast_linear",
    "lp_rast_linear_fallback",
    "lp_rast_rect",
    "lp_rast_tri",
    "lp_scene",
    "lp_scene_queue",
    "lp_screen",
    "lp_setup",
    "lp_setup_analysis",
    "lp_setup_line",
    "lp_setup_point",
    "lp_setup_rect",
    "lp_setup_tri",
    "lp_setup_vbuf",
    "lp_state_blend",
    "lp_state_clip",
    "lp_state_derived",
    "lp_state_cs",
    "lp_state_fs",
    "lp_state_fs_analysis",
    "lp_state_fs_fastpath",
    "lp_state_fs_linear",
    "lp_state_fs_linear_llvm",
    "lp_state_gs",
    "lp_state_rasterizer",
    "lp_state_sampler",
    "lp_state_setup",
    "lp_state_so",
    "lp_state_surface",
    "lp_state_tess",
    "lp_state_vertex",
    "lp_state_vs",
    "lp_surface",
    "lp_tex_sample",
    "lp_texture",
    "lp_texture_handle",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mesa26Target {
    MesaSse41,
    GalliumHidd,
    GalliumLibrary,
    EglLibrary,
    V3dHidd,
    Vc4LinkLibrary,
    Vc4Hidd,
    V3dLinkLibrary,
    MesaGlLibrary,
    CompilerLibrary,
    GalliumAuxLibrary,
    MesaCoreLibrary,
    MesaUtilLibrary,
    MesaDevUtilLibrary,
    GalliumVmLibrary,
    GalliumDrawLlvmLibrary,
    GalliumTessLibrary,
    LlvmPipeLibrary,
    LlvmPipeHidd,
}

/// Return a Mesa 26 capability identity only for an exact source-directory /
/// MetaMake pair. These functions parse every source declaration in a target
/// graph; profile support must not be checked for unrelated declarations.
pub(super) fn target_identity(relative_dir: &Path, mmake: &str) -> Option<Mesa26Target> {
    match (relative_dir.to_str()?, mmake) {
        ("workbench/libs/mesa/libmesa", SSE41_MMAKE) => Some(Mesa26Target::MesaSse41),
        ("workbench/hidds/gallium", "hidd-gallium") => Some(Mesa26Target::GalliumHidd),
        ("workbench/libs/gallium", "workbench-libs-gallium") => Some(Mesa26Target::GalliumLibrary),
        ("workbench/libs/egl", "workbench-libs-egl") => Some(Mesa26Target::EglLibrary),
        (super::super::V3D_RELATIVE_DIR, "hidd-v3d") => Some(Mesa26Target::V3dHidd),
        ("arch/arm-native/soc/broadcom/2708/hidd/vc4gallium", "linklibs-gallium_vc4") => {
            Some(Mesa26Target::Vc4LinkLibrary)
        }
        ("arch/arm-native/soc/broadcom/2708/hidd/vc4gallium", "hidd-vc4gallium") => {
            Some(Mesa26Target::Vc4Hidd)
        }
        (super::super::V3D_RELATIVE_DIR, "linklibs-gallium_v3d") => {
            Some(Mesa26Target::V3dLinkLibrary)
        }
        ("workbench/libs/mesa", "mesa3dgl-library") => Some(Mesa26Target::MesaGlLibrary),
        ("workbench/libs/mesa/libcompiler", "mesa3d-linklib-compiler") => {
            Some(Mesa26Target::CompilerLibrary)
        }
        ("workbench/libs/mesa/libgalliumaux", "mesa3d-linklib-galliumauxiliary") => {
            Some(Mesa26Target::GalliumAuxLibrary)
        }
        ("workbench/libs/mesa/libmesa", "mesa3d-linklib-mesa") => {
            Some(Mesa26Target::MesaCoreLibrary)
        }
        ("workbench/libs/mesa/libmesautil", "mesa3d-linklib-mesautil") => {
            Some(Mesa26Target::MesaUtilLibrary)
        }
        ("workbench/libs/mesa/libmesautil", "mesa3d-linklib-mesadevutil") => {
            Some(Mesa26Target::MesaDevUtilLibrary)
        }
        ("workbench/libs/mesa/libgalliumvm", "mesa3d-linklib-galliumvm") => {
            Some(Mesa26Target::GalliumVmLibrary)
        }
        ("workbench/libs/mesa/libgalliumaux", "mesa3d-linklib-galliumdrawllvm") => {
            Some(Mesa26Target::GalliumDrawLlvmLibrary)
        }
        ("workbench/libs/mesa/libgalliumaux", "mesa3d-linklib-galliumtess") => {
            Some(Mesa26Target::GalliumTessLibrary)
        }
        ("workbench/libs/mesa/libllvmpipe", "mesa3d-linklib-llvmpipe") => {
            Some(Mesa26Target::LlvmPipeLibrary)
        }
        ("workbench/hidds/llvmpipe", "hidd-llvmpipe") => Some(Mesa26Target::LlvmPipeHidd),
        _ => None,
    }
}

pub(super) const fn has_archive_sources(target: Mesa26Target) -> bool {
    matches!(
        target,
        Mesa26Target::MesaSse41
            | Mesa26Target::EglLibrary
            | Mesa26Target::Vc4LinkLibrary
            | Mesa26Target::V3dLinkLibrary
            | Mesa26Target::CompilerLibrary
            | Mesa26Target::GalliumAuxLibrary
            | Mesa26Target::MesaCoreLibrary
            | Mesa26Target::MesaUtilLibrary
            | Mesa26Target::MesaDevUtilLibrary
            | Mesa26Target::GalliumVmLibrary
            | Mesa26Target::GalliumDrawLlvmLibrary
            | Mesa26Target::GalliumTessLibrary
            | Mesa26Target::LlvmPipeLibrary
    )
}

pub fn glapi_sources(
    root: &Path,
    relative_dir: &Path,
    mmake: &str,
    target: Option<&TargetContext>,
) -> Result<Option<EvaluatedSources>, String> {
    if relative_dir != Path::new(GLAPI_DIR) || mmake != GLAPI_MMAKE {
        return Ok(None);
    }
    if profile(target)?.is_none() {
        return Ok(None);
    }
    require_file_fingerprint(
        root,
        "workbench/libs/mesa/libglapi/mmakefile.src",
        fingerprint("mesa26-gl-dispatch-recipe")?,
        "Mesa 26.3.0 glapi",
    )?;
    require_file_fingerprint(
        root,
        "workbench/libs/mesa/mesa.cfg",
        fingerprint("mesa26-config")?,
        "Mesa 26.3.0 common flags",
    )?;
    Ok(Some(EvaluatedSources {
        c: vec![
            format!("{SOURCE_ROOT}/src/mesa/glapi/shared-glapi/core"),
            format!("{BUILD_ROOT}/src/mesa/glapi/shared-glapi/public_glapi_wrappers"),
        ],
        declared: true,
        ..EvaluatedSources::default()
    }))
}

pub fn runtime_module_name(
    root: &Path,
    relative_dir: &Path,
    mmake: &str,
    raw_name: &str,
    target: Option<&TargetContext>,
) -> Result<Option<String>, String> {
    if relative_dir != Path::new("workbench/libs/mesa")
        || mmake != "mesa3dgl-library"
        || profile(target)?.is_none()
    {
        return Ok(None);
    }
    require_file_fingerprint(
        root,
        "workbench/libs/mesa/mesa.cfg",
        fingerprint("mesa26-config")?,
        "Mesa 26 runtime module identity",
    )?;
    if raw_name != "mesa3dgl$(MESAGLBUILD)" {
        return Err(format!("unexpected Mesa 26 runtime modname: {raw_name}"));
    }
    // The reviewed recipe derives MESAGLBUILD as major-minor, not the full
    // archive version or an unresolved Make-variable token.
    Ok(Some("mesa3dgl26-3".to_owned()))
}

pub fn module_sources(
    root: &Path,
    relative_dir: &Path,
    mmake: &str,
    target: Option<&TargetContext>,
) -> Result<Option<EvaluatedSources>, String> {
    if relative_dir == Path::new("workbench/hidds/llvmpipe") && mmake == "hidd-llvmpipe" {
        if profile(target)?.is_none() {
            return Ok(None);
        }
        require_file_fingerprint(
            root,
            "workbench/hidds/llvmpipe/mmakefile.src",
            fingerprint("mesa26-llvmpipe-hidd-recipe")?,
            "Mesa 26 llvmpipe HIDD source closure",
        )?;
        require_file_fingerprint(
            root,
            "workbench/libs/mesa/mesa.cfg",
            fingerprint("mesa26-config")?,
            "Mesa 26 llvmpipe HIDD configuration",
        )?;
        return Ok(Some(EvaluatedSources {
            c: [
                "${AROS_SOURCE_DIR}/workbench/hidds/llvmpipe/llvmpipe_init".to_owned(),
                "${AROS_SOURCE_DIR}/workbench/hidds/llvmpipe/llvmpipe_galliumclass".to_owned(),
                "${AROS_SOURCE_DIR}/workbench/libs/mesa/emul_arosc".to_owned(),
            ]
            .to_vec(),
            declared: true,
            ..EvaluatedSources::default()
        }));
    }
    if relative_dir == Path::new("workbench/libs/egl") && mmake == "workbench-libs-egl" {
        archive_sources(root, relative_dir, mmake, target)
    } else {
        Ok(None)
    }
}

pub fn archive_sources(
    root: &Path,
    relative_dir: &Path,
    mmake: &str,
    target: Option<&TargetContext>,
) -> Result<Option<EvaluatedSources>, String> {
    super::archive::archive_sources(root, relative_dir, mmake, target)
}
