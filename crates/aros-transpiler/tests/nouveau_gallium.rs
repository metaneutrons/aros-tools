mod common;

use aros_transpiler::{
    TargetContext, collect_mmakefile_fetches_with_context,
    parse_mmakefile_with_dirs_and_context_and_fetches,
};
use std::path::PathBuf;

const NOUVEAU_DIR: &str = "workbench/hidds/nvgfx";
fn mesa26_source_root() -> PathBuf {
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
fn mesa2630_nouveau_uses_the_versioned_private_archive_contract() {
    let root = mesa26_source_root();
    let (_ports, dirs) = common::dirs_with_mesa(&root);
    let mmakefile = root.join(NOUVEAU_DIR).join("mmakefile.src");
    let mesa_mmakefile = root.join("workbench/libs/mesa/mmakefile.src");
    let mut context = target_context("x86_64", "pc", "");
    context.mesa_version = Some("26.3.0".to_owned());
    let fetches = collect_mmakefile_fetches_with_context(&mesa_mmakefile, &root, &context)
        .expect("collect Mesa 26.3.0 fetch");
    let parsed = parse_mmakefile_with_dirs_and_context_and_fetches(
        &mmakefile, &root, &dirs, &context, &fetches,
    )
    .expect("parse Mesa 26.3.0 Nouveau Gallium");
    assert!(
        parsed
            .skipped_programs
            .iter()
            .all(|diagnostic| !diagnostic.contains("hidd-nvgfx-gallium")),
        "{:#?}",
        parsed.skipped_programs
    );
    assert!(
        parsed
            .partial_source_lists
            .iter()
            .all(|diagnostic| !diagnostic.contains("hidd-nvgfx-gallium")),
        "{:#?}",
        parsed.partial_source_lists
    );
    let target = parsed
        .targets
        .iter()
        .find(|target| target.mmake_name == "hidd-nvgfx-gallium")
        .unwrap_or_else(|| panic!("Mesa 26.3.0 Nouveau Gallium target: {parsed:#?}"));
    assert_eq!(target.source_files.len(), 83);
    assert_eq!(target.cxx_source_files.len(), 26);
    assert!(target.source_files.iter().all(|source| {
        source.starts_with("${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/gallium/drivers/nouveau/")
    }));
    assert!(target.cxx_source_files.iter().all(|source| {
        source.starts_with("${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/gallium/drivers/nouveau/")
    }));
    assert_eq!(
        target.linklib_output_dir.as_deref(),
        Some("${AROS_BUILD_DIR}/gen/lib/mesa26.3.0")
    );
    assert!(!target.canonical_linklib_output);
    assert!(!target.canonical_linklib_eligible);
    assert!(
        target
            .defines
            .contains(&"PACKAGE_VERSION=\"26.3.0\"".to_owned())
    );
    assert!(target.defines.contains(&"NOUVEAU_USE_UTIL_LIST".to_owned()));
    assert_eq!(target.defines.iter().filter(|d| *d == "NDEBUG").count(), 1);
    assert!(!target.undefines.iter().any(|d| d == "NDEBUG"));
    assert!(
        target
            .compile_options
            .contains(&"$<$<COMPILE_LANGUAGE:CXX>:-std=c++17>".to_owned())
    );
}
