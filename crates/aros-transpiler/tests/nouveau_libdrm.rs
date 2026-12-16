mod common;

use aros_transpiler::{
    dirs::DirVars, parse_mmakefile_with_dirs_and_context, ModuleType, TargetContext,
};
use std::path::PathBuf;

const LIBDRM_SOURCES: &[&str] = &[
    "libdrm/arosdrm",
    "libdrm/arosdrmmode",
    "libdrm/nouveau/nouveau",
];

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
        let parsed = parse_mmakefile_with_dirs_and_context(&mmakefile, &root, &dirs, &context)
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
        assert_eq!(target.target_name, "libdrm_nouveau", "{cpu}");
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
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include/uapi",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/drm/nouveau/include",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/drm",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/include/libdrm/nouveau",
                "${AROS_SOURCE_DIR}/workbench/hidds/nvgfx/libdrm",
            ],
            "{cpu}"
        );
        assert_eq!(target.defines, ["NOUVEAU_USE_UTIL_LIST"], "{cpu}");
        assert!(
            target.compile_options.is_empty(),
            "{cpu}: {:#?}",
            target.compile_options
        );
        assert!(target.linklib_output_dir.is_none(), "{cpu}");
        assert!(!target.canonical_linklib_output, "{cpu}");
        assert!(target.canonical_linklib_eligible, "{cpu}");
    }
}
