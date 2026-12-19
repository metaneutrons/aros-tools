//! Mesa 26 compile contracts.

use super::{
    profile, target_identity, CompileContract, Mesa26Target, GLAPI_DIR, GLAPI_MMAKE,
    PACKAGE_VERSION,
};
use crate::parser::TargetContext;
use std::path::Path;

struct LlvmCompileVersion {
    version: &'static str,
    have_define: String,
    include: String,
}

fn llvm_compile_version(target: &TargetContext) -> Result<LlvmCompileVersion, String> {
    use crate::capability::llvm::{require_supported_version, LLVM23_PREFIX, LLVM_VERSION};

    require_supported_version(target)?;
    let mut parts = LLVM_VERSION.split('.');
    let mut number = || {
        parts
            .next()
            .and_then(|v| v.parse::<u8>().ok())
            .ok_or("invalid LLVM release")
    };
    let (major, minor) = (number()?, number()?);
    Ok(LlvmCompileVersion {
        version: LLVM_VERSION,
        have_define: format!("HAVE_LLVM=0x{major:02x}{minor:02x}"),
        include: format!("{LLVM23_PREFIX}/include"),
    })
}

// The CMake backend builds generated headers separately from the source
// archives. Attach ordering only to an admitted archive in its owning recipe.
pub fn common_defines(profile: &str) -> Vec<String> {
    let mut defines = [
        "__STDC_CONSTANT_MACROS",
        "__STDC_FORMAT_MACROS",
        "__STDC_LIMIT_MACROS",
        "_GNU_SOURCE",
        "HAVE_PTHREAD",
        "HAVE_TIMESPEC_GET",
        "POSIXC_SLOWSTACK_VAARGS",
        "HAVE_ZLIB",
        "HAVE_FUNC_ATTRIBUTE_PACKED",
        "HAVE_OPENGL=1",
        "HAVE_OPENGL_ES_1=1",
        "HAVE_OPENGL_ES_2=1",
        "UTIL_ARCH_LITTLE_ENDIAN=1",
        "UTIL_ARCH_BIG_ENDIAN=0",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    if profile == "arm" {
        defines.push("MISSING_64BIT_ATOMICS".to_owned());
    }
    if profile == "x86_64" {
        defines.extend(["USE_X86_64_ASM", "USE_SSE41"].map(str::to_owned));
    }
    defines.extend(["MAPI_MODE_GLAPI", "MAPI_MODE_UTIL"].map(str::to_owned));
    // mesa.cfg applies MESA_DEBUG to all Mesa users. NIR debug entry points
    // must be selected consistently in the compiler and its consumers.
    defines.push("NDEBUG".to_owned());
    defines
}

fn common_includes() -> Vec<String> {
    [
        "${AROS_SDK_INCLUDE_DIR}/aros/posixc",
        "${AROS_SDK_INCLUDE_DIR}/aros/stdc",
        mesa_path!(source, "/include"),
        mesa_path!(source, "/include/GL"),
        mesa_path!(source, "/src"),
        mesa_path!(generated, "/src"),
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

const fn uses_llvm_contract(identity: Mesa26Target) -> bool {
    matches!(
        identity,
        Mesa26Target::GalliumVmLibrary
            | Mesa26Target::GalliumDrawLlvmLibrary
            | Mesa26Target::GalliumTessLibrary
            | Mesa26Target::LlvmPipeLibrary
            | Mesa26Target::LlvmPipeHidd
    )
}

fn llvm_compile_contract(
    profile: &str,
    identity: Mesa26Target,
    llvm: LlvmCompileVersion,
) -> CompileContract {
    let mut defines = common_defines(profile);
    defines.extend(
        [
            "DRAW_LLVM_AVAILABLE=1",
            "LLVM_AVAILABLE",
            "GALLIVM_USE_ORCJIT=0",
            "LLVM_IS_SHARED=0",
            PACKAGE_VERSION,
            "__AROS__",
        ]
        .map(str::to_owned),
    );
    defines.extend([
        llvm.have_define,
        format!("MESA_LLVM_VERSION_STRING=\"{}\"", llvm.version),
    ]);
    if identity == Mesa26Target::LlvmPipeLibrary {
        defines.push("GALLIUM_LLVMPIPE".to_owned());
    }

    let mut includes = common_includes();
    includes.extend(
        [
            mesa_path!(source, "/src/gallium/include"),
            mesa_path!(source, "/src/gallium/auxiliary"),
            mesa_path!(source, "/src/compiler/nir"),
            mesa_path!(generated, "/src"),
            mesa_path!(generated, "/src/compiler"),
            mesa_path!(generated, "/src/compiler/nir"),
        ]
        .map(str::to_owned),
    );
    includes.push(llvm.include);
    match identity {
        Mesa26Target::GalliumVmLibrary => includes
            .extend([mesa_path!(source, "/src/gallium/auxiliary/gallivm")].map(str::to_owned)),
        Mesa26Target::GalliumDrawLlvmLibrary | Mesa26Target::GalliumTessLibrary => includes.extend(
            [
                mesa_path!(source, "/src/gallium/auxiliary/util"),
                mesa_path!(source, "/src/gallium/auxiliary/indices"),
                mesa_path!(generated, "/src/gallium/auxiliary"),
                mesa_path!(generated, "/src/gallium/auxiliary/util"),
                mesa_path!(generated, "/src/gallium/auxiliary/indices"),
            ]
            .map(str::to_owned),
        ),
        Mesa26Target::LlvmPipeLibrary => includes.extend(
            [
                mesa_path!(source, "/src/gallium/auxiliary/util"),
                mesa_path!(source, "/src/gallium/auxiliary/indices"),
                mesa_path!(source, "/src/util"),
                mesa_path!(generated, "/src/mesa/main"),
            ]
            .map(str::to_owned),
        ),
        Mesa26Target::LlvmPipeHidd => includes.extend(
            [
                "${AROS_SOURCE_DIR}/workbench/hidds/llvmpipe",
                mesa_path!(source, "/src/gallium/drivers"),
                mesa_path!(source, "/src"),
                mesa_path!(source, "/include"),
                mesa_path!(source, "/src/compiler"),
                mesa_path!(generated, "/src/util"),
                mesa_path!(generated, "/src/util/format"),
            ]
            .map(str::to_owned),
        ),
        _ => {}
    }

    CompileContract {
        defines,
        undefines: Vec::new(),
        includes,
        options: vec![
            "$<$<COMPILE_LANGUAGE:C>:-std=gnu11>".to_owned(),
            "-fno-strict-aliasing".to_owned(),
        ],
    }
}

pub fn glapi_compile_contract(
    relative_dir: &Path,
    mmake: &str,
    target: Option<&TargetContext>,
) -> Result<Option<CompileContract>, String> {
    if relative_dir != Path::new(GLAPI_DIR) || mmake != GLAPI_MMAKE {
        return Ok(None);
    }
    let Some(profile) = profile(target)? else {
        return Ok(None);
    };
    let mut defines = common_defines(profile);
    defines.push("MAPI_MODE_SHARED_GLAPI".to_owned());
    let mut includes = common_includes();
    includes.extend(
        [
            mesa_path!(generated, "/src/mesa/glapi"),
            mesa_path!(source, "/src/mesa/glapi"),
            mesa_path!(generated, "/src/mesa/glapi/glapi"),
            mesa_path!(source, "/src/mesa"),
            mesa_path!(source, "/src/mesa/glapi/glapi"),
            mesa_path!(source, "/src/util"),
            mesa_path!(generated, "/src/mesa/glapi/shared-glapi"),
            "${AROS_SOURCE_DIR}/workbench/libs/mesa",
        ]
        .map(str::to_owned),
    );
    Ok(Some(CompileContract {
        defines,
        undefines: Vec::new(),
        includes,
        options: vec!["-std=gnu11".to_owned(), "-fno-strict-aliasing".to_owned()],
    }))
}

/// Include proven declaration-local flags from the same materialized port
/// layout in both the emitted target and the independent archive check.
pub fn source_compile_contract(
    root: &Path,
    dirs: &crate::dirs::DirVars,
    relative_dir: &Path,
    mmake: &str,
    target: Option<&TargetContext>,
) -> Result<Option<CompileContract>, String> {
    let Some(mut contract) = compile_contract(relative_dir, mmake, target)? else {
        // A pinned native invocation must prove the compilation profile before
        // a known Mesa declaration can supply runtime objects.
        if target.is_some_and(|ctx| ctx.native_producer_dir.is_some())
            && target_identity(relative_dir, mmake).is_some()
        {
            return Err(format!("no selected Mesa compile contract for {mmake}"));
        }
        return Ok(None);
    };
    if target_identity(relative_dir, mmake).is_some_and(uses_llvm_contract) {
        // GNU dialects predefine the bare target name, which can shadow
        // identifiers in the target headers. Preserve the native selection.
        let config = aros_common::read_source(&root.join("workbench/libs/mesa/mesa.cfg"))
            .map_err(|error| error.to_string())?;
        let joined = crate::parser::join_continuations(&config);
        let scope = crate::make_vars::collect_vars_with_context(
            &joined,
            target.ok_or("missing Mesa target context")?,
        );
        contract
            .options
            .push(crate::flags::declared_cxx_standard(&scope)?);
    }
    if let Some(selected) = target.filter(|_| dirs.materialized_path("AROS_PORTS_DIR").is_some()) {
        let identity = target_identity(relative_dir, mmake);
        let source_defines = matches!(
            identity,
            Some(Mesa26Target::MesaUtilLibrary | Mesa26Target::MesaDevUtilLibrary)
        );
        if identity.is_some_and(super::has_archive_sources) || mmake == GLAPI_MMAKE {
            let flags = crate::collector::port_declaration_flags(
                root,
                dirs,
                relative_dir,
                mmake,
                selected,
            )?;
            if source_defines {
                // Keep the source order, including definitions shared with the base contract.
                let mut definitions = flags.defines;
                for define in contract.defines {
                    if !definitions.contains(&define) {
                        definitions.push(define);
                    }
                }
                contract.defines = definitions;
            }
            for option in flags.compile_options {
                let scoped = if crate::flags::declarations::is_warning_probe(&option) {
                    option
                } else if source_defines && option.starts_with("-W") {
                    format!("$<$<COMPILE_LANGUAGE:C>:{option}>")
                } else {
                    continue;
                };
                if !contract.options.contains(&scoped) {
                    contract.options.push(scoped);
                }
            }
        }
    }
    Ok(Some(contract))
}

pub fn compile_contract(
    relative_dir: &Path,
    mmake: &str,
    target: Option<&TargetContext>,
) -> Result<Option<CompileContract>, String> {
    if let Some(contract) = glapi_compile_contract(relative_dir, mmake, target)? {
        return Ok(Some(contract));
    }
    let Some(identity) = target_identity(relative_dir, mmake) else {
        return Ok(None);
    };
    let Some(profile) = profile(target)? else {
        return Ok(None);
    };
    let llvm = target
        .filter(|target| target.toolchain.as_deref() == Some("llvm"))
        .map(llvm_compile_version)
        .transpose()?;
    if uses_llvm_contract(identity) {
        let llvm = llvm
            .ok_or_else(|| format!("Mesa 26 target {mmake} requires the LLVM toolchain context"))?;
        return Ok(Some(llvm_compile_contract(profile, identity, llvm)));
    }
    if matches!(
        identity,
        Mesa26Target::V3dHidd | Mesa26Target::V3dLinkLibrary
    ) && profile != "aarch64"
    {
        return Ok(None);
    }
    if identity == Mesa26Target::MesaSse41 {
        let defines = common_defines(profile);
        return Ok(Some(CompileContract {
            defines,
            undefines: Vec::new(),
            includes: common_includes(),
            options: vec!["-std=gnu11".to_owned(), "-fno-strict-aliasing".to_owned()],
        }));
    }
    let mut defines = common_defines(profile);
    let mut includes = common_includes();
    let mut options = vec![
        "$<$<COMPILE_LANGUAGE:C>:-std=gnu11>".to_owned(),
        "$<$<COMPILE_LANGUAGE:CXX>:-std=gnu++17>".to_owned(),
        "-fno-strict-aliasing".to_owned(),
    ];
    match identity {
        Mesa26Target::GalliumHidd => {
            includes.extend(
                [
                    mesa_path!(source, "/src/gallium/include"),
                    mesa_path!(source, "/src/gallium"),
                    "${AROS_SOURCE_DIR}/workbench/hidds/gallium",
                ]
                .map(str::to_owned),
            );
        }
        Mesa26Target::GalliumLibrary => {
            // workbench/libs/gallium/mmakefile.src: the library's own public
            // headers and the gallium auxiliary tree (util/u_inlines.h,
            // util/u_debug_describe.h) besides the Gallium API headers.
            includes.extend(
                [
                    "${AROS_SDK_INCLUDE_DIR}/gallium",
                    mesa_path!(source, "/src/gallium/include"),
                    mesa_path!(source, "/src/gallium/auxiliary"),
                ]
                .map(str::to_owned),
            );
        }
        Mesa26Target::EglLibrary => {
            defines.extend(
                [
                    "FEATURE_GL=1",
                    "_EGL_NATIVE_PLATFORM=_EGL_PLATFORM_AROS",
                    "_EGL_OS_AROS=1",
                    "HAVE_AROS_BACKEND",
                    "HAVE_SURFACELESS_PLATFORM",
                ]
                .map(str::to_owned),
            );
            includes.extend(
                [
                    mesa_path!(source, "/src/egl/main"),
                    mesa_path!(generated, "/src"),
                    mesa_path!(source, "/src/mesa/glapi"),
                    "${AROS_SOURCE_DIR}/workbench/libs/egl",
                ]
                .map(str::to_owned),
            );
        }
        Mesa26Target::V3dHidd if profile == "aarch64" => {
            defines.extend(["GCA_CONSUMER_MODULE", "AROS_MESA26_V3D=1"].map(str::to_owned));
            includes.extend(
                [
                    "${AROS_SOURCE_DIR}/arch/arm-native/soc/broadcom/2708/hidd/v3d/drm-stubs",
                    "${AROS_SOURCE_DIR}/arch/arm-native/soc/broadcom/2708/hidd/v3d",
                    mesa_path!(source, "/src/gallium/include"),
                    mesa_path!(source, "/src/gallium/auxiliary"),
                    mesa_path!(source, "/src/gallium/drivers/v3d"),
                    mesa_path!(source, "/src/broadcom"),
                    mesa_path!(source, "/src/broadcom/compiler"),
                    mesa_path!(source, "/src/compiler"),
                    mesa_path!(generated, "/src/compiler"),
                    mesa_path!(source, "/src/util"),
                    mesa_path!(generated, "/src/util"),
                ]
                .map(str::to_owned),
            );
        }
        Mesa26Target::Vc4LinkLibrary | Mesa26Target::Vc4Hidd
            if profile == "arm" || profile == "aarch64" =>
        {
            defines.extend(
                [
                    "GALLIUM_VC4",
                    "HAVE_STRUCT_TIMESPEC",
                    "GCA_CONSUMER_MODULE",
                    "AROS_MESA_MAJOR=26",
                ]
                .map(str::to_owned),
            );
            includes.extend([
                "${AROS_SOURCE_DIR}/arch/arm-native/soc/broadcom/2708/hidd/vc4gallium/drm_compat",
                "${AROS_SOURCE_DIR}/arch/arm-native/soc/broadcom/2708/hidd/vc4gallium",
                mesa_path!(source, "/src/gallium/include"),
                mesa_path!(source, "/src/gallium/auxiliary"),
                mesa_path!(source, "/src/gallium/drivers"),
                mesa_path!(source, "/src/gallium/drivers/vc4"),
                mesa_path!(source, "/src/broadcom"),
                mesa_path!(source, "/src/compiler"),
                mesa_path!(source, "/src/compiler/nir"),
                mesa_path!(generated, "/src/compiler"),
                mesa_path!(generated, "/src/compiler/nir"),
                mesa_path!(source, "/src/util"),
                mesa_path!(generated, "/src/util"),
                mesa_path!(generated, "/galliumcoreapi"),
                "${AROS_SOURCE_DIR}/arch/arm-native/soc/broadcom/2708/include",
            ].map(str::to_owned));
        }
        Mesa26Target::V3dLinkLibrary => {
            defines.extend(
                [
                    "USE_V3D_SIMULATOR=0",
                    "USING_V3D_SIMULATOR=0",
                    "using_v3d_simulator=0",
                    "V3D_BUILD_NEON",
                    "GCA_CONSUMER_MODULE",
                    "AROS_MESA26_V3D=1",
                ]
                .map(str::to_owned),
            );
            includes.extend(
                [
                    "${AROS_SOURCE_DIR}/arch/arm-native/soc/broadcom/2708/hidd/v3d/drm-stubs",
                    "${AROS_SOURCE_DIR}/arch/arm-native/soc/broadcom/2708/hidd/v3d",
                    "${AROS_BUILD_DIR}/gen/arch/arm-native/soc/broadcom/2708/hidd/v3d/cle-gen",
                    "${AROS_BUILD_DIR}/gen/arch/arm-native/soc/broadcom/2708/hidd/v3d/cle-gen/broadcom",
                    mesa_path!(source, "/src/broadcom/cle"),
                    mesa_path!(source, "/src/broadcom"),
                    mesa_path!(source, "/src/broadcom/compiler"),
                    mesa_path!(source, "/src/broadcom/common"),
                    mesa_path!(source, "/src/gallium/include"),
                    mesa_path!(source, "/src/gallium/auxiliary"),
                    mesa_path!(source, "/src/gallium/drivers"),
                    mesa_path!(source, "/src/gallium/drivers/v3d"),
                    mesa_path!(source, "/src/broadcom/clif"),
                    mesa_path!(source, "/src/broadcom/perfcntrs"),
                    mesa_path!(source, "/src/compiler"),
                    mesa_path!(generated, "/src/compiler"),
                    mesa_path!(source, "/src/compiler/nir"),
                    mesa_path!(generated, "/src/compiler/nir"),
                    mesa_path!(source, "/src/util"),
                    mesa_path!(generated, "/src/util"),
                ]
                .map(str::to_owned),
            );
            options.extend([
                "-UHAVE_VALGRIND".to_owned(),
                "-include".to_owned(),
                "${AROS_SOURCE_DIR}/arch/arm-native/soc/broadcom/2708/hidd/v3d/v3d_aros_override.h"
                    .to_owned(),
            ]);
        }
        Mesa26Target::MesaGlLibrary => {
            includes.extend(
                [
                    mesa_path!(source, "/src/mesa"),
                    mesa_path!(source, "/src/mesa/main"),
                    mesa_path!(source, "/src/mapi"),
                    mesa_path!(source, "/src/gallium/include"),
                    mesa_path!(source, "/src/gallium/auxiliary"),
                    mesa_path!(generated, "/src/mesa"),
                    mesa_path!(generated, "/src/compiler"),
                    "${AROS_SOURCE_DIR}/workbench/libs/mesa",
                ]
                .map(str::to_owned),
            );
            if profile == "arm" || profile == "aarch64" {
                includes.push(
                    "${AROS_SOURCE_DIR}/arch/arm-native/soc/broadcom/2708/hidd/vc4gallium"
                        .to_owned(),
                );
            }
        }
        Mesa26Target::CompilerLibrary => {
            includes.extend(
                [
                    mesa_path!(source, "/src/mesa"),
                    mesa_path!(source, "/src/mapi"),
                    mesa_path!(source, "/src/compiler"),
                    mesa_path!(source, "/src/compiler/glsl"),
                    mesa_path!(source, "/src/compiler/glsl/glcpp"),
                    mesa_path!(source, "/src/compiler/nir"),
                    mesa_path!(source, "/src/compiler/spirv"),
                    mesa_path!(generated, "/src/compiler"),
                    mesa_path!(generated, "/src/compiler/glsl"),
                    mesa_path!(generated, "/src/compiler/glsl/glcpp"),
                    mesa_path!(generated, "/src/compiler/nir"),
                    mesa_path!(generated, "/src/compiler/spirv"),
                    mesa_path!(source, "/src/gallium/include"),
                    mesa_path!(source, "/src/gallium/auxiliary"),
                ]
                .map(str::to_owned),
            );
        }
        Mesa26Target::GalliumAuxLibrary => {
            includes.extend(
                [
                    mesa_path!(source, "/src/gallium/include"),
                    mesa_path!(generated, "/src"),
                    mesa_path!(source, "/src/gallium/auxiliary"),
                    mesa_path!(source, "/src/gallium/auxiliary/util"),
                    mesa_path!(source, "/src/gallium/auxiliary/indices"),
                    mesa_path!(generated, "/src/gallium/auxiliary"),
                    mesa_path!(generated, "/src/gallium/auxiliary/driver_trace"),
                    mesa_path!(generated, "/src/gallium/auxiliary/util"),
                    mesa_path!(generated, "/src/gallium/auxiliary/indices"),
                    mesa_path!(generated, "/src/compiler"),
                    mesa_path!(generated, "/src/compiler/glsl"),
                    mesa_path!(source, "/src/compiler/nir"),
                    mesa_path!(generated, "/src/compiler/nir"),
                ]
                .map(str::to_owned),
            );
            if let Some(llvm) = llvm {
                includes.push(llvm.include);
            }
        }
        Mesa26Target::MesaCoreLibrary => {
            defines.extend([
                PACKAGE_VERSION.to_owned(),
                "PACKAGE_BUGREPORT=\"https://bugs.freedesktop.org/enter_bug.cgi?product=Mesa\""
                    .to_owned(),
            ]);
            includes.extend(
                [
                    mesa_path!(generated, "/src"),
                    mesa_path!(generated, "/src/mesa"),
                    mesa_path!(generated, "/src/mesa/main"),
                    mesa_path!(source, "/src/mapi"),
                    mesa_path!(generated, "/src/compiler"),
                    mesa_path!(generated, "/src/compiler/glsl"),
                    mesa_path!(source, "/src/compiler"),
                    mesa_path!(source, "/src/compiler/glsl"),
                    mesa_path!(generated, "/src/compiler/nir"),
                    mesa_path!(source, "/src/compiler/nir"),
                    mesa_path!(source, "/src/gallium/include"),
                    mesa_path!(source, "/src/mesa"),
                    mesa_path!(source, "/src/mesa/main"),
                    mesa_path!(source, "/src/gallium/auxiliary"),
                ]
                .map(str::to_owned),
            );
        }
        Mesa26Target::MesaUtilLibrary | Mesa26Target::MesaDevUtilLibrary => {
            defines.extend(
                [
                    "BLAKE3_NO_SSE2",
                    "BLAKE3_NO_SSE41",
                    "BLAKE3_NO_AVX2",
                    "BLAKE3_NO_AVX512",
                    "DETECT_OS_CYGWIN=1",
                    "DETECT_OS_POSIX=1",
                    "DETECT_OS_POSIX_LITE=1",
                    "HAVE_SYSCONF=1",
                ]
                .map(str::to_owned),
            );
            if identity == Mesa26Target::MesaDevUtilLibrary {
                defines.push("EMBEDDED_DEVICE".to_owned());
            }
            includes.extend(
                [
                    mesa_path!(source, "/src/util"),
                    mesa_path!(generated, "/src/util"),
                    mesa_path!(source, "/src/mesa"),
                    mesa_path!(source, "/src/mapi"),
                    mesa_path!(source, "/src/gallium/include"),
                    mesa_path!(source, "/src/gallium/auxiliary"),
                    mesa_path!(source, "/src/util/format"),
                    mesa_path!(generated, "/src/util/format"),
                    "${AROS_PORTS_DIR}/zlib/chromium-da752eb2a3660cf1bf8dac620f6380b89dd953a7",
                ]
                .map(str::to_owned),
            );
        }
        Mesa26Target::MesaSse41
        | Mesa26Target::V3dHidd
        | Mesa26Target::Vc4LinkLibrary
        | Mesa26Target::Vc4Hidd
        | Mesa26Target::GalliumVmLibrary
        | Mesa26Target::GalliumDrawLlvmLibrary
        | Mesa26Target::GalliumTessLibrary
        | Mesa26Target::LlvmPipeLibrary
        | Mesa26Target::LlvmPipeHidd => return Ok(None),
    }
    Ok(Some(CompileContract {
        defines,
        undefines: Vec::new(),
        includes,
        options,
    }))
}
