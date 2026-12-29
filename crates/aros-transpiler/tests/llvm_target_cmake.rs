mod common;

use aros_transpiler::{
    DependencyGraph, TargetContext, dirs::DirVars, generate_cmake,
    parse_mmakefile_with_dirs_and_context,
};

fn context() -> TargetContext {
    TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        mesa_version: Some("26.3.0".to_owned()),
        target_llvm_ver: Some("23.1.0".to_owned()),
        ..TargetContext::default()
    }
}

#[test]
fn target_llvm_has_real_closed_fetch_host_tool_and_component_products() {
    let root = common::source_root();
    let mut target = context();
    target.target_llvm_ver = None;
    let parsed = parse_mmakefile_with_dirs_and_context(
        &root.join("workbench/libs/llvm/mmakefile.src"),
        &root,
        &DirVars::load(&root),
        &target,
    )
    .unwrap();
    assert!(
        parsed.capability_errors.is_empty(),
        "{:#?}",
        parsed.capability_errors
    );
    let [declaration] = parsed.external_cmake.as_slice() else {
        panic!("missing real Target LLVM: {:#?}", parsed.skipped_programs);
    };
    assert_eq!(declaration.library_products.len(), 67);
    assert_eq!(declaration.build_targets.len(), 67);
    assert_eq!(declaration.header_products.len(), 8);
    assert!(
        !declaration
            .header_products
            .iter()
            .any(|path| path.ends_with("/Config/config.h"))
    );
    assert_eq!(declaration.install_components, ["llvm-headers"]);
    assert_eq!(declaration.host_tools, ["LLVM_TABLEGEN=llvm-tblgen"]);
    assert!(declaration.library_group);
    assert!(
        declaration
            .options
            .contains(&"-DLLVM_ENABLE_RTTI=ON".to_owned())
    );
    assert!(
        declaration
            .options
            .contains(&"-DCMAKE_DISABLE_PRECOMPILE_HEADERS=ON".to_owned())
    );
    assert_eq!(
        &declaration.options[3..6],
        [
            "-DLLVM_TARGETS_TO_BUILD=X86",
            "-DLLVM_DEFAULT_TARGET_TRIPLE=x86_64-unknown-aros",
            "-DLLVM_HOST_TRIPLE=x86_64-unknown-aros",
        ]
    );
    let [fetch] = parsed.fetches.as_slice() else {
        panic!("must own only the selected LLVM 23 source");
    };
    assert_eq!(fetch.archive, "llvm-project-23.1.0.src");
    assert!(
        fetch
            .checksums
            .contains("ab1f0e3ec52448c33e8782eaf0422504b87c7b016b22514653ee0d8fcee479ff")
    );
    assert_eq!(
        fetch.patches,
        "llvm-23.1.0.src-aros.diff:llvm-project-23.1.0.src/llvm:-p2"
    );
    assert!(!fetch.patches.contains("wildcard"));
    let mut graph = DependencyGraph::new();
    graph.add_external_cmake(declaration.clone());
    let cmake = generate_cmake(&graph);
    for required in [
        "LIBRARY_GROUP",
        "BUILD_TARGETS",
        "INSTALL_COMPONENTS",
        "HOST_TOOLS",
        "HOST_TOOL_OPTIONS",
        "libLLVMExecutionEngine.a",
        "libLLVMRuntimeDyld.a",
        "libLLVMPasses.a",
        "libLLVMHipStdPar.a",
    ] {
        assert!(
            cmake.contains(required),
            "missing generated contract {required}"
        );
    }
}

#[test]
fn target_llvm_rejects_an_explicit_unqualified_version_selector() {
    let root = common::source_root();
    let mut target = context();
    for version in ["11.0.0", "21.1.0"] {
        target.target_llvm_ver = Some(version.to_owned());
        let error = parse_mmakefile_with_dirs_and_context(
            &root.join("workbench/libs/llvm/mmakefile.src"),
            &root,
            &DirVars::load(&root),
            &target,
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains(&format!("unsupported TARGET_LLVM_VER={version}")),
            "{error}"
        );
    }
}

#[test]
fn target_llvm_rejects_changed_recipe_instead_of_emitting_empty_meta_success() {
    let root = common::source_root();
    let temp = tempfile::tempdir().unwrap();
    let relative = "workbench/libs/llvm/mmakefile.src";
    let destination = temp.path().join(relative);
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    let source = std::fs::read_to_string(root.join(relative)).unwrap();
    std::fs::write(
        &destination,
        format!("{source}\nLLVM_TARGET_CMAKEOPTIONS += -DLLVM_ENABLE_RTTI=OFF\n"),
    )
    .unwrap();
    let parsed = parse_mmakefile_with_dirs_and_context(
        &destination,
        temp.path(),
        &DirVars::load(temp.path()),
        &context(),
    )
    .unwrap();
    assert!(parsed.external_cmake.is_empty());
    assert!(
        parsed
            .capability_errors
            .iter()
            .any(|error| error.message.contains("unsupported upstream recipe drift"))
    );
    let mut graph = DependencyGraph::new();
    for rule in parsed.meta_rules {
        graph.add_meta_rule(rule);
    }
    assert!(
        graph
            .selected_dependency_closure(
                &["workbench-libs-llvm".into()],
                &context(),
                &parsed.capability_errors
            )
            .is_err()
    );
}

fn raspi_context(cpu: &str, float_abi: &str) -> TargetContext {
    TargetContext {
        cpu: Some(cpu.to_owned()),
        platform: Some("raspi".to_owned()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some(String::new()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(float_abi.to_owned()),
        target_llvm_ver: Some("23.1.0".to_owned()),
        ..TargetContext::default()
    }
}

#[test]
fn raspi_target_llvm_owns_architecture_specific_complete_products() {
    let root = common::source_root();
    for (cpu, float_abi, backend, triple) in [
        ("arm", "hard", "ARM", "arm-unknown-aros"),
        ("aarch64", "", "AArch64", "aarch64-unknown-aros"),
    ] {
        let parsed = parse_mmakefile_with_dirs_and_context(
            &root.join("workbench/libs/llvm/mmakefile.src"),
            &root,
            &DirVars::load(&root),
            &raspi_context(cpu, float_abi),
        )
        .unwrap();
        assert!(
            parsed.capability_errors.is_empty(),
            "{:#?}",
            parsed.capability_errors
        );
        let [declaration] = parsed.external_cmake.as_slice() else {
            panic!("missing {backend} target LLVM provider");
        };
        let expected_count = 66;
        assert_eq!(declaration.build_targets.len(), expected_count);
        assert_eq!(declaration.library_products.len(), expected_count);
        assert_eq!(declaration.header_products.len(), 8);
        let manifest = if cpu == "arm" {
            include_str!("../llvm23-arm-static.components")
        } else {
            include_str!("../llvm23-aarch64-static.components")
        };
        let expected = manifest
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(str::to_owned)
            .collect::<Vec<_>>();
        assert_eq!(declaration.build_targets, expected);
        assert_eq!(
            declaration.library_products,
            expected
                .iter()
                .map(|name| {
                    format!("${{AROS_BUILD_DIR}}/gen/external-install/llvm23/lib/lib{name}.a")
                })
                .collect::<Vec<_>>()
        );
        for suffix in [
            "AsmParser",
            "CodeGen",
            "Desc",
            "Disassembler",
            "Info",
            "Utils",
        ] {
            let library = format!("LLVM{backend}{suffix}");
            assert!(
                declaration.build_targets.contains(&library),
                "missing {library}"
            );
            assert!(
                declaration
                    .library_products
                    .iter()
                    .any(|path| path.ends_with(&format!("/lib{library}.a")))
            );
        }
        assert!(
            !declaration
                .build_targets
                .iter()
                .any(|name| name.starts_with("LLVMX86"))
        );
        for option in [
            format!("-DLLVM_TARGETS_TO_BUILD={backend}"),
            format!("-DLLVM_DEFAULT_TARGET_TRIPLE={triple}"),
            format!("-DLLVM_HOST_TRIPLE={triple}"),
            "-DLLVM_ENABLE_RTTI=ON".to_owned(),
        ] {
            assert!(declaration.options.contains(&option), "missing {option}");
        }
        for header in ["llvm-c/Core.h", "llvm/Config/llvm-config.h"] {
            assert!(
                declaration
                    .header_products
                    .iter()
                    .any(|path| path.ends_with(header))
            );
        }
        assert_eq!(declaration.install_components, ["llvm-headers"]);
        assert_eq!(declaration.host_tools, ["LLVM_TABLEGEN=llvm-tblgen"]);
        assert!(declaration.library_group);
    }
}

#[test]
fn raspi_target_llvm_rejects_unqualified_version_and_selector_substitutions() {
    let root = common::source_root();
    let recipe = root.join("workbench/libs/llvm/mmakefile.src");
    for (cpu, float_abi) in [("arm", "hard"), ("aarch64", "")] {
        let mut target = raspi_context(cpu, float_abi);
        target.target_llvm_ver = Some("21.1.0".to_owned());
        let error =
            parse_mmakefile_with_dirs_and_context(&recipe, &root, &DirVars::load(&root), &target)
                .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("unsupported TARGET_LLVM_VER=21.1.0")
        );
    }
    for mut target in [
        raspi_context("arm", "soft"),
        raspi_context("aarch64", "hard"),
        raspi_context("riscv", ""),
    ] {
        // An unqualified tuple must not inherit the closed provider.
        target.target_llvm_ver = Some("23.1.0".to_owned());
        let parsed =
            parse_mmakefile_with_dirs_and_context(&recipe, &root, &DirVars::load(&root), &target)
                .unwrap();
        assert!(
            !parsed
                .external_cmake
                .iter()
                .any(|item| item.provided_library == "LLVM")
        );
    }
}

#[test]
fn target_llvm_rejects_drift_in_included_version_logic_and_patch() {
    let source = common::source_root();
    let recipe = "workbench/libs/llvm/mmakefile.src";
    let config = "workbench/libs/llvm/llvm-version.cfg";
    let patch = "tools/crosstools/llvm/llvm-23.1.0.src-aros.diff";
    for changed in [config, patch] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        for path in [recipe, config, patch] {
            let dest = root.join(path);
            std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
            let mut data = std::fs::read(source.join(path)).unwrap();
            if path == changed {
                data.extend_from_slice(b"\n# drift\n");
            }
            std::fs::write(dest, data).unwrap();
        }
        let parsed = parse_mmakefile_with_dirs_and_context(
            &root.join(recipe),
            root,
            &DirVars::load(root),
            &context(),
        )
        .unwrap();
        assert!(parsed.external_cmake.is_empty());
        assert!(
            parsed
                .capability_errors
                .iter()
                .any(|e| e.message.contains(changed)
                    && e.message.contains("unsupported upstream recipe drift"))
        );
    }
}
