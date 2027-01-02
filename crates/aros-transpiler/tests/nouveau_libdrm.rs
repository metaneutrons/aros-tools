mod common;

use aros_transpiler::{
    ModuleType, TargetContext, collect_mmakefile_fetches_with_context, dirs::DirVars,
    parse_mmakefile_with_dirs_and_context_and_fetches,
};
use std::path::PathBuf;

const LIBDRM_SOURCES: &[&str] = &["libdrm/arosdrm", "libdrm/nouveau/nouveau"];

fn source_root() -> PathBuf {
    common::source_root()
}

fn target_context(cpu: &str, platform: &str, float_abi: &str) -> TargetContext {
    TargetContext {
        cpu: Some(cpu.to_owned()),
        platform: Some(platform.to_owned()),
        family: Some(String::new()),
        variant: Some(String::new()),
        toolchain: Some("llvm".to_owned()),
        mesa_version: Some("26.3.0".to_owned()),
        cpu32: Some(if cpu == "x86_64" { "i386" } else { "" }.to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(float_abi.to_owned()),
        ..TargetContext::default()
    }
}

#[test]
fn production_nouveau_libdrm_is_exact_for_all_current_architectures() {
    let root = source_root();
    let dirs = DirVars::load(&root);
    let mmakefile = root.join("workbench/hidds/nvgfx/mmakefile.src");

    for (cpu, platform, float_abi) in [
        ("x86_64", "pc", ""),
        ("arm", "raspi", "hard"),
        ("aarch64", "raspi", ""),
        ("riscv64", "opensbi", ""),
    ] {
        let context = target_context(cpu, platform, float_abi);
        let fetches = collect_mmakefile_fetches_with_context(
            &root.join("workbench/libs/mesa/mmakefile.src"),
            &root,
            &context,
        )
        .unwrap();
        let parsed = parse_mmakefile_with_dirs_and_context_and_fetches(
            &mmakefile, &root, &dirs, &context, &fetches,
        )
        .unwrap_or_else(|error| panic!("{cpu}: parse Nouveau: {error:#}"));

        assert!(
            parsed
                .skipped_local_make_includes
                .iter()
                .all(|issue| !issue.contains("sources.drm.mak")),
            "{cpu}: {:#?}",
            parsed.skipped_local_make_includes
        );
        assert!(
            parsed
                .skipped_programs
                .iter()
                .all(|issue| !issue.contains("hidd-nvgfx-libdrm")),
            "{cpu}: {:#?}",
            parsed.skipped_programs
        );

        let target = parsed
            .targets
            .iter()
            .find(|target| target.mmake_name == "hidd-nvgfx-libdrm")
            .unwrap_or_else(|| panic!("{cpu}: missing libdrm target: {:#?}", parsed.targets));
        assert_eq!(target.target_name, "nouveau_libdrm", "{cpu}");
        assert_eq!(target.module_type, ModuleType::LinkLib, "{cpu}");
        // The native recipe sets srcdir explicitly. Check its relocatable
        // owner as well as the ordered, module-relative source inventory.
        assert_eq!(
            target.dir_path,
            std::path::Path::new("workbench/hidds/nvgfx")
        );
        let prefix = "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/";
        assert_eq!(
            target.source_files,
            LIBDRM_SOURCES
                .iter()
                .map(|source| format!("{prefix}{source}"))
                .collect::<Vec<_>>(),
            "{cpu}"
        );
        for source in LIBDRM_SOURCES {
            assert!(
                root.join(&target.dir_path)
                    .join(source)
                    .with_extension("c")
                    .is_file(),
                "{cpu}: missing {source}.c"
            );
        }

        assert_eq!(
            target.include_dirs,
            [
                "${AROS_SDK_INCLUDE_DIR}/aros/posixc",
                "${AROS_SDK_INCLUDE_DIR}/aros/stdc",
                "${AROS_SDK_INCLUDE_DIR}/drm",
                "${AROS_SDK_INCLUDE_DIR}/drm/uapi",
                "${AROS_SDK_INCLUDE_DIR}/drm/uapi/drm",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include/uapi",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/drm/nouveau/include",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/drm",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include/libdrm/nouveau",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/libdrm",
                "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src",
                "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/include",
                "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/nouveau/headers",
                "${CMAKE_BINARY_DIR}/gen/workbench/libs/mesa/26.3.0/src",
                "${CMAKE_BINARY_DIR}/gen/workbench/libs/mesa/26.3.0/src/util",
            ],
            "{cpu}"
        );
        // Ordered GNU Make expansion of the imported configuration followed
        // by the recipe's local append. Check the entire list, including
        // CPU-specific options and the absence of later DRM-only settings.
        let mut expected = vec![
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
            "HAVE_GFX_COMPUTE",
            "XXH_FORCE_ALIGN_CHECK=0",
            "XXH_FORCE_MEMORY_ACCESS=0",
            "VIDEO_CODEC_VC1DEC=0",
            "VIDEO_CODEC_H264DEC=0",
            "VIDEO_CODEC_H264ENC=0",
            "VIDEO_CODEC_H265DEC=0",
            "VIDEO_CODEC_H265ENC=0",
            "VIDEO_CODEC_AV1DEC=0",
            "VIDEO_CODEC_AV1ENC=0",
            "VIDEO_CODEC_VP9DEC=0",
            "VIDEO_CODEC_MPEG12DEC=0",
            "VIDEO_CODEC_JPEGDEC=0",
            "UTIL_ARCH_LITTLE_ENDIAN=1",
            "UTIL_ARCH_BIG_ENDIAN=0",
        ];
        match cpu {
            "arm" => expected.push("MISSING_64BIT_ATOMICS"),
            "x86_64" => expected.extend(["USE_X86_64_ASM", "USE_SSE41"]),
            _ => {}
        }
        expected.extend([
            "MAPI_MODE_GLAPI",
            "MAPI_MODE_UTIL",
            "NDEBUG",
            "PACKAGE_VERSION=\"26.3.0\"",
            "NOUVEAU_USE_UTIL_LIST",
        ]);
        assert_eq!(target.defines, expected, "{cpu}");
        assert!(target.undefines.is_empty());
        assert_eq!(
            target.compile_options,
            [
                "-std=gnu11",
                "-fno-strict-aliasing",
                "AROS_PROBE:C:-fno-math-errno",
                "AROS_PROBE:C:-fno-trapping-math",
                "AROS_PROBE:C:-fvisibility=hidden",
                "AROS_PROBE:C:-fmerge-constants",
                "$<$<COMPILE_LANGUAGE:CXX>:-std=c++17>",
                "AROS_PROBE:CXX:-flifetime-dse=1",
                "AROS_PROBE:CXX:-fno-math-errno",
                "AROS_PROBE:CXX:-fno-trapping-math",
                "AROS_PROBE:CXX:-fvisibility=hidden",
                "AROS_PROBE:CXX:-fmerge-constants"
            ],
            "{cpu}"
        );
        assert!(target.linklib_output_dir.is_none(), "{cpu}");
        assert!(!target.canonical_linklib_output, "{cpu}");
        assert!(target.canonical_linklib_eligible, "{cpu}");
    }
}

#[test]
fn acpi_option_adds_its_sources_and_define_to_the_drm_archive() {
    let root = source_root();
    let mut context = target_context("x86_64", "pc", "");
    context
        .make_variables
        .insert("NVGFX_ACPI".into(), "yes".into());
    let fetches = collect_mmakefile_fetches_with_context(
        &root.join("workbench/libs/mesa/mmakefile.src"),
        &root,
        &context,
    )
    .unwrap();
    let parsed = parse_mmakefile_with_dirs_and_context_and_fetches(
        &root.join("workbench/hidds/nvgfx/mmakefile.src"),
        &root,
        &DirVars::load(&root),
        &context,
        &fetches,
    )
    .unwrap();
    let target = |name: &str| {
        parsed
            .targets
            .iter()
            .find(|target| target.mmake_name == name)
            .unwrap_or_else(|| panic!("missing {name}: {:#?}", parsed.skipped_programs))
    };
    let drm = target("hidd-nvgfx-drm");
    assert!(drm.defines.contains(&"CONFIG_ACPI".to_owned()));
    for source in [
        "drm-compat/linux_acpi",
        "drm-compat/linux_acpi_bridge",
        "drm/nouveau/nouveau_acpi",
    ] {
        assert!(
            drm.source_files.iter().any(|path| path.ends_with(source)),
            "{source}"
        );
    }
    assert!(
        !target("hidd-nvgfx-libdrm")
            .defines
            .contains(&"CONFIG_ACPI".to_owned())
    );
}

#[test]
fn configured_nouveau_graph_reaches_driver_and_selected_vulkan_dependency() {
    let root = source_root();
    let dirs = DirVars::load(&root);
    for rust in ["yes", "no"] {
        let mut context = target_context("x86_64", "pc", "");
        context.target_rust = Some(rust.to_owned());
        let fetches = collect_mmakefile_fetches_with_context(
            &root.join("workbench/libs/mesa/mmakefile.src"),
            &root,
            &context,
        )
        .unwrap();
        let mut edges = std::collections::BTreeSet::new();
        for path in [
            "workbench/hidds/nvgfx",
            "workbench/hidds/nvgfx/nvk",
            "workbench/libs/mesa/libnak",
        ] {
            let parsed = parse_mmakefile_with_dirs_and_context_and_fetches(
                &root.join(path).join("mmakefile.src"),
                &root,
                &dirs,
                &context,
                &fetches,
            )
            .unwrap();
            for rule in parsed.meta_rules {
                for dep in rule.dependencies {
                    edges.insert((rule.name.clone(), dep));
                }
            }
        }
        let has = |from: &str, to: &str| edges.contains(&(from.to_owned(), to.to_owned()));
        for (from, to) in [
            ("workbench-hidds-nvgfx", "hidd-nvgfx-mesa26.3.0"),
            ("hidd-nvgfx-mesa26.3.0", "hidd-nvgfx-${AROS_TARGET_CPU}"),
            ("hidd-nvgfx-x86_64", "hidd-nvgfx"),
            ("hidd-nvgfx", "hidd-nvgfx-libdrm"),
            ("hidd-nvgfx", "hidd-nvgfx-drm"),
            ("hidd-nvgfx", "hidd-nvgfx-gallium"),
            ("hidd-nvgfx-nvk-yes", "hidd-nvgfx-nvk"),
            ("hidd-nvgfx-nvk", "mesa3d-linklib-nak"),
            ("mesa3d-linklib-nak-yes", "mesa3d-linklib-nak"),
        ] {
            assert!(has(from, to), "{from} -> {to}");
        }
        for (from, prefix) in [
            ("hidd-nvgfx", "hidd-nvgfx-nvk"),
            ("mesa3dgl-linklibs", "mesa3d-linklib-nak"),
        ] {
            for suffix in ["yes", "no"] {
                assert_eq!(has(from, &format!("{prefix}-{suffix}")), suffix == rust);
            }
        }
    }
}
