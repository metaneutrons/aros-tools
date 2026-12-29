mod common;

use aros_transpiler::{
    DependencyGraph, TargetContext, collect_mmakefile_fetches_with_context, dirs::DirVars,
    generate_cmake, parse_mmakefile_with_dirs_and_context_and_fetches,
};

fn mesa26_source_root() -> std::path::PathBuf {
    std::env::var_os("AROS_TEST_MESA26_SOURCE_ROOT")
        .map_or_else(common::source_root, std::path::PathBuf::from)
}

fn context(cpu: &str, platform: &str, cpu32: &str, float_abi: &str) -> TargetContext {
    TargetContext {
        cpu: Some(cpu.to_owned()),
        platform: Some(platform.to_owned()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some(cpu32.to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(float_abi.to_owned()),
        mesa_version: Some("26.3.0".to_owned()),
        ..TargetContext::default()
    }
}

#[test]
fn mesa26_egl_target_retains_the_full_upstream_core_and_local_backend() {
    let root = mesa26_source_root();
    for (cpu, platform, cpu32, float_abi) in [
        ("x86_64", "pc", "i386", ""),
        ("arm", "raspi", "", "hard"),
        ("aarch64", "raspi", "", ""),
    ] {
        let profile = context(cpu, platform, cpu32, float_abi);
        let fetches = collect_mmakefile_fetches_with_context(
            &root.join("workbench/libs/mesa/mmakefile.src"),
            &root,
            &profile,
        )
        .unwrap();
        let parsed = parse_mmakefile_with_dirs_and_context_and_fetches(
            &root.join("workbench/libs/egl/mmakefile.src"),
            &root,
            &DirVars::load(&root),
            &profile,
            &fetches,
        )
        .unwrap();
        assert!(parsed.capability_errors.is_empty(), "{cpu}: {parsed:#?}");
        let target = parsed
            .targets
            .iter()
            .find(|candidate| candidate.mmake_name == "workbench-libs-egl")
            .expect("Mesa 26 EGL library");
        assert_eq!(target.source_files.len(), 16, "{cpu}");
        assert!(
            target
                .source_files
                .iter()
                .any(|source| source.ends_with("/src/egl/main/eglsurface"))
        );
        assert!(
            target
                .include_dirs
                .contains(&"${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/egl/main".to_owned())
        );
    }
}

#[test]
fn mesa26_gallivm_and_llvmpipe_expose_active_llvm_order_edges_on_release_profiles() {
    let root = mesa26_source_root();
    for (cpu, platform, cpu32, float_abi) in [
        ("x86_64", "pc", "i386", ""),
        ("arm", "raspi", "", "hard"),
        ("aarch64", "raspi", "", ""),
    ] {
        let profile = context(cpu, platform, cpu32, float_abi);
        let fetches = collect_mmakefile_fetches_with_context(
            &root.join("workbench/libs/mesa/mmakefile.src"),
            &root,
            &profile,
        )
        .unwrap();
        let dirs = DirVars::load(&root);
        let gallivm = parse_mmakefile_with_dirs_and_context_and_fetches(
            &root.join("workbench/libs/mesa/libgalliumvm/mmakefile.src"),
            &root,
            &dirs,
            &profile,
            &fetches,
        )
        .unwrap();
        assert!(gallivm.capability_errors.is_empty(), "{cpu}: {gallivm:#?}");
        let gallivm_order = gallivm
            .meta_rules
            .iter()
            .find(|rule| rule.name == "mesa3d-linklib-galliumvm")
            .unwrap_or_else(|| panic!("{cpu}: missing Gallivm order edge: {gallivm:#?}"));
        assert!(
            gallivm_order
                .dependencies
                .contains(&"workbench-libs-llvm".to_owned())
        );

        let llvmpipe = parse_mmakefile_with_dirs_and_context_and_fetches(
            &root.join("workbench/libs/mesa/libllvmpipe/mmakefile.src"),
            &root,
            &dirs,
            &profile,
            &fetches,
        )
        .unwrap();
        assert!(
            llvmpipe.capability_errors.is_empty(),
            "{cpu}: {llvmpipe:#?}"
        );
        let llvmpipe_order = llvmpipe
            .meta_rules
            .iter()
            .find(|rule| rule.name == "mesa3d-linklib-llvmpipe")
            .unwrap_or_else(|| panic!("{cpu}: missing llvmpipe order edge: {llvmpipe:#?}"));
        assert!(
            llvmpipe_order
                .dependencies
                .contains(&"workbench-libs-llvm".to_owned())
        );
        assert!(
            llvmpipe_order
                .dependencies
                .contains(&"mesa3d-linklib-galliumvm".to_owned())
        );
    }
}

#[test]
fn mesa26_vc4_has_closed_driver_on_raspberry_pi_profiles() {
    let root = mesa26_source_root();
    let (_ports, dirs) = common::dirs_with_mesa(&root);
    for (cpu, float_abi) in [("arm", "hard"), ("aarch64", "")] {
        let profile = context(cpu, "raspi", "", float_abi);
        let fetches = collect_mmakefile_fetches_with_context(
            &root.join("workbench/libs/mesa/mmakefile.src"),
            &root,
            &profile,
        )
        .unwrap();
        let parsed = parse_mmakefile_with_dirs_and_context_and_fetches(
            &root.join("arch/arm-native/soc/broadcom/2708/hidd/vc4gallium/mmakefile.src"),
            &root,
            &dirs,
            &profile,
            &fetches,
        )
        .unwrap();
        assert!(parsed.capability_errors.is_empty(), "{cpu}: {parsed:#?}");
        let driver = parsed
            .targets
            .iter()
            .find(|candidate| candidate.mmake_name == "linklibs-gallium_vc4")
            .expect("VC4 driver archive");
        // The driver alone does not ask for the core table, its consumer does.
        let mut graph = DependencyGraph::new();
        graph.add_target(driver.clone());
        assert!(!generate_cmake(&graph).contains("aros_build_mesa26_gallium_core_api()"));
        let mut consumer = driver.clone();
        consumer.mmake_name = "consumer".to_owned();
        consumer.use_libs = vec!["galliumcoreapi".to_owned()];
        graph.add_target(consumer);
        assert!(generate_cmake(&graph).contains("aros_build_mesa26_gallium_core_api()"));
        assert_eq!(driver.source_files.len(), 43, "{cpu}: {driver:#?}");
        assert!(
            driver
                .source_files
                .iter()
                .any(|source| source.ends_with("/vc4_tiling_lt_neon"))
        );
        assert!(
            driver
                .source_files
                .iter()
                .any(|source| source.ends_with("/vc4_tiling_lt"))
        );
        assert!(driver.defines.contains(&"AROS_MESA_MAJOR=26".to_owned()));
        assert!(
            driver
                .include_dirs
                .contains(&"${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/gallium/drivers/vc4".to_owned())
        );
        let hidd = parsed
            .targets
            .iter()
            .find(|candidate| candidate.mmake_name == "hidd-vc4gallium")
            .expect("VC4 HIDD");
        assert!(
            hidd.source_files
                .iter()
                .all(|source| !source.contains("/src/gallium/drivers/vc4/"))
        );
        assert!(
            hidd.include_dirs
                .contains(&"${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/gallium/include".to_owned())
        );
        assert!(hidd.include_dirs.contains(
            &"${CMAKE_BINARY_DIR}/gen/workbench/libs/mesa/26.3.0/galliumglue".to_owned()
        ));
    }
}

#[test]
fn mesa26_gallium_hidd_resolves_current_pipe_headers() {
    let root = mesa26_source_root();
    let (_ports, dirs) = common::dirs_with_mesa(&root);
    let profile = context("aarch64", "raspi", "", "");
    let fetches = collect_mmakefile_fetches_with_context(
        &root.join("workbench/libs/mesa/mmakefile.src"),
        &root,
        &profile,
    )
    .unwrap();
    let parsed = parse_mmakefile_with_dirs_and_context_and_fetches(
        &root.join("workbench/hidds/gallium/mmakefile.src"),
        &root,
        &dirs,
        &profile,
        &fetches,
    )
    .unwrap();
    assert!(parsed.capability_errors.is_empty(), "{parsed:#?}");
    let hidd = parsed
        .targets
        .iter()
        .find(|candidate| candidate.mmake_name == "hidd-gallium")
        .expect("Gallium HIDD");
    assert!(
        hidd.include_dirs
            .contains(&"${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/gallium/include".to_owned())
    );
}
