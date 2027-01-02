mod common;

use aros_transpiler::dirs::DirVars;
use aros_transpiler::{
    ConfigureBuildDecl, DependencyGraph, TargetContext, generate_cmake,
    parse_mmakefile_with_dirs_and_context,
};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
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

fn declarations_for(
    root: &Path,
    dirs: &DirVars,
    context: &TargetContext,
) -> (
    Vec<aros_transpiler::ast::ExternalCMakeDecl>,
    ConfigureBuildDecl,
) {
    let parse = |file: &str| {
        parse_mmakefile_with_dirs_and_context(&root.join(file), root, dirs, context)
            .unwrap_or_else(|reason| panic!("{file}: {reason}"))
    };
    let adf = parse("tools/ADFlib/mmakefile.src");
    let wireless = parse("workbench/network/WirelessManager/wpa_supplicant/mmakefile.src");
    for parsed in [&adf, &wireless] {
        assert!(
            parsed.capability_errors.is_empty(),
            "{:?}",
            parsed.capability_errors
        );
        assert!(
            parsed
                .skipped_programs
                .iter()
                .all(|d| !d.contains("%build_with_")),
            "{:?}",
            parsed.skipped_programs
        );
    }
    assert_eq!(adf.fetches.len(), 1);
    assert_eq!(adf.fetches[0].archive, "v0.10.7");
    assert_eq!(
        adf.fetches[0].checksums,
        "v0.10.7.tar.gz=sha256:7670749f3da56c6321ec14a879f69ed12e8c6cb57fcced70f20926c67b4367d6"
    );
    assert_eq!(
        adf.fetches[0].patches,
        "adflib-0.10.7-aros.diff:ADFlib-0.10.7:-f,-p1"
    );
    assert_eq!(wireless.configure_builds.len(), 1);
    assert_eq!(adf.external_cmake.len(), 2);
    (
        adf.external_cmake,
        wireless.configure_builds.into_iter().next().unwrap(),
    )
}

#[test]
fn configure_contracts_are_exact_for_every_current_architecture() {
    let root = root();
    let dirs = DirVars::load(&root);
    let mut profiles = Vec::new();

    for (cpu, platform, float_abi) in [
        ("x86_64", "pc", ""),
        ("arm", "raspi", "hard"),
        ("aarch64", "raspi", ""),
        ("riscv64", "opensbi", ""),
    ] {
        let declarations =
            declarations_for(&root, &dirs, &target_context(cpu, platform, float_abi));

        profiles.push(declarations);
    }

    assert!(profiles.windows(2).all(|pair| pair[0] == pair[1]));
    let (libs, wireless) = &profiles[0];
    assert_eq!(wireless.mmake_name, "workbench-network-wirelessmanager");
    assert_eq!(libs[0].mmake_name, "host-adflib");
    assert!(libs[0].host_build);
    assert_eq!(libs[0].install_prefix, "${AROS_BUILD_DIR}/hosttools");
    assert_eq!(libs[1].mmake_name, "linklib-adflib");
    assert!(!libs[1].host_build);
    assert_eq!(libs[1].install_prefix, "${AROS_BUILD_DIR}/SYS/Developer");
    assert_eq!(libs[1].provider_target, "linklib-adflib-external-adf");
    for product in libs {
        assert_eq!(product.fetch_target, "host-adflib-fetch");
        assert_eq!(product.provided_library, "adf");
        assert_eq!(
            product.library_products,
            [format!("{}/lib/libadf.a", product.install_prefix)]
        );
        assert_eq!(product.header_products.len(), 30);
        assert_eq!(
            product
                .header_products
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            30
        );
        for header in [
            "adflib.h",
            "adf_dev_driver.h",
            "adf_dev_drivers.h",
            "adf_env.h",
        ] {
            assert!(
                product
                    .header_products
                    .contains(&format!("{}/include/adf/{header}", product.install_prefix))
            );
        }
        assert_eq!(product.build_targets, ["adf"]);
        assert_eq!(product.install_subdir.as_deref(), Some("src"));
    }
    assert_eq!(
        wireless.input_manifest,
        "${AROS_CMAKE_ENGINE_DIR}/manifests/wirelessmanager-configure.inputs"
    );
    assert_eq!(wireless.mode, "wirelessmanager");
    assert_eq!(wireless.private_products.len(), 3);
    assert_eq!(wireless.dependency_targets, ["linklibs-mui"]);
    assert_eq!(
        wireless.install_products,
        ["${AROS_BUILD_DIR}/SYS/C/WirelessManager"]
    );
}

#[test]
fn configure_contracts_generate_real_products_and_a_link_provider() {
    let root = root();
    let dirs = DirVars::load(&root);
    let declarations = declarations_for(&root, &dirs, &target_context("x86_64", "pc", ""));
    let mut graph = DependencyGraph::new();
    for declaration in declarations.0 {
        graph.add_external_cmake(declaration);
    }
    graph.add_configure_build(declarations.1);
    let cmake = generate_cmake(&graph);
    assert_eq!(cmake.matches("aros_build_configure(").count(), 1, "{cmake}");
    assert_eq!(
        cmake.matches("aros_build_external_cmake(").count(),
        2,
        "{cmake}"
    );
    assert_eq!(cmake.matches("    HOST_BUILD\n").count(), 1);
    assert!(cmake.contains("    MMAKE_ID host-adflib\n"));
    assert!(cmake.contains("    MMAKE_ID linklib-adflib\n"));
    assert!(cmake.contains("    PROVIDED_LIBRARY \"adf\""));
    assert!(
        cmake.contains(
            "    MMAKE_ID workbench-network-wirelessmanager\n    MODE \"wirelessmanager\""
        )
    );
    // The archive path is not spelled here: CMake asks linklibs-mui where it
    // writes, because a link library moves once a consumer names it.
    assert!(cmake.contains("    DEPENDENCY_TARGETS \"linklibs-mui\""));
    assert!(!cmake.contains("liblinklibs-mui.a"));
    assert!(cmake.contains(
        "\"${AROS_BUILD_DIR}/gen/configure/workbench/network/WirelessManager/source/wpa_supplicant/wpa_cli\""
    ));
    assert!(cmake.contains("\"${AROS_BUILD_DIR}/SYS/C/WirelessManager\""));
}

#[test]
fn configure_contracts_fail_closed_for_an_unapproved_profile() {
    let root = root();
    let dirs = DirVars::load(&root);
    let parsed = parse_mmakefile_with_dirs_and_context(
        &root.join("tools/ADFlib/mmakefile.src"),
        &root,
        &dirs,
        &target_context("arm", "raspi", "soft"),
    )
    .unwrap();

    assert!(parsed.configure_builds.is_empty());
    assert!(parsed.external_cmake.is_empty());
    for name in ["host-adflib", "linklib-adflib"] {
        assert!(
            parsed
                .capability_errors
                .iter()
                .any(|d| d.message.contains(name)
                    && d.message.contains("does not support target profile")),
            "{:?}",
            parsed.capability_errors
        );
    }
}

/// The recipe only calls `%fetch_and_build`. Its options come from the
/// templates, its version from the file that `configure.in` reads.
#[test]
fn a_package_of_the_target_system_is_read_from_the_templates() {
    let root = root();
    let dirs = DirVars::load(&root);
    let context = TargetContext {
        make_variables: aros_transpiler::configure_defaults(
            Some("x86_64"),
            Some("pc"),
            None,
            None,
            &root,
        ),
        ..target_context("x86_64", "pc", "")
    };
    let parsed = parse_mmakefile_with_dirs_and_context(
        &root.join("arch/all-pc/boot/grub2-aros/mmakefile.src"),
        &root,
        &dirs,
        &context,
    )
    .unwrap();
    let [build] = &parsed.configure_builds[..] else {
        panic!("{:?}", parsed.skipped_programs);
    };
    let version = std::fs::read_to_string(root.join("arch/all-pc/boot/grub2_def")).unwrap();
    assert_eq!(
        build.source_dir,
        format!("${{AROS_PORTS_DIR}}/grub/grub-{}", version.trim())
    );
    let package = build.package.as_ref().unwrap();
    for option in ["--host=x86_64-aros", "--with-platform=pc", "LIBS=-lpthread"] {
        assert!(
            package.configure_options.iter().any(|o| o == option),
            "{package:#?}"
        );
    }
    assert!(
        package
            .environment
            .contains(&"CC=${AROS_CONFIGURE_CC}".to_owned())
    );
    assert!(
        package
            .install_options
            .contains(&"bindir=${AROS_BUILD_DIR}/SYS/Extras/GNU".to_owned())
    );

    let mut graph = DependencyGraph::new();
    for rule in parsed.meta_rules {
        graph.add_meta_rule(rule);
    }
    graph.configure_builds = parsed.configure_builds;
    let cmake = generate_cmake(&graph);
    assert!(cmake.contains(
        "aros_configure_package(\n    MMAKE_ID grub2-aros--build_and_install-quick\n    \
             RECIPE_DIRECTORY \"arch/all-pc/boot/grub2-aros\"\n"
    ));
    assert!(cmake.contains("foreach(dep IN ITEMS \"grub2-aros--build_and_install-quick\""));
}
