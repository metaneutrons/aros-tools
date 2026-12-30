//! Explicit local source probe, not a full graph or P4 payload qualification.

use aros_transpiler::source_header_pipeline::SourceHeaderPipelineStep;
use aros_transpiler::{
    DependencyGraph, ModuleType, TargetContext, ast::ParsedMmakefile, dirs::DirVars,
    kobj_scoped_inputs::ScopedMakeWords, parse_mmakefile_with_dirs_and_context,
};
use std::path::{Path, PathBuf};

#[path = "common/gnu_make.rs"]
mod gnu_make;
use gnu_make::gnu_make;

fn selected_source_context() -> (PathBuf, TargetContext) {
    let root =
        PathBuf::from(std::env::var_os("AROS_TEST_P4_SOURCE").expect("select isolated source"));
    let (profile, loaded) = guition::load(&root);
    let inputs = loaded
        .contract
        .inputs
        .iter()
        .map(|input| (input.path.clone(), input.sha256.clone()))
        .collect::<std::collections::BTreeMap<_, _>>();
    let generated_make_templates =
        aros_common::native_make_template::resolve_generated_make_templates(
            &root,
            &loaded.contract.generated_make_templates,
            &inputs,
        )
        .unwrap();
    let selectors = profile.transpiler.as_ref().unwrap();
    let make_variables = loaded
        .contract
        .make_variables_for_host(aros_common::target::native_host_key().unwrap_or(""))
        .unwrap();
    let target = TargetContext {
        native_link_contract: Some(std::sync::Arc::new(loaded.contract.clone())),
        cpu: Some(loaded.contract.abi.source_cpu),
        platform: Some(profile.platform.clone()),
        family: Some(selectors.family.clone()),
        variant: Some(selectors.variant.clone()),
        toolchain: Some(selectors.toolchain.clone()),
        cpu32: Some(selectors.cpu32.clone()),
        use_mmu: Some(if selectors.use_mmu { "1" } else { "0" }.into()),
        float_abi: profile.float_abi.clone(),
        native_producer_dir: Some(
            PathBuf::from(std::env::var_os("AROS_TEST_NATIVE_PRODUCER").unwrap())
                .canonicalize()
                .unwrap(),
        ),
        native_configuration_inputs: inputs
            .into_iter()
            .map(|(path, digest)| (path, digest.to_string()))
            .collect(),
        make_variables,
        make_include_bindings: loaded.contract.make_include_bindings,
        generated_make_templates,
        ..TargetContext::default()
    };
    (root, target)
}

fn parse_native_file(path: &Path, root: &Path, target: &TargetContext) -> ParsedMmakefile {
    // Mirror the explicit native CLI path, not the unqualified library entry
    // point: selected_source_context has independently validated the contract.
    let mut dirs = DirVars::load(root);
    dirs.bind_native_target_tool_roles();
    parse_mmakefile_with_dirs_and_context(path, root, &dirs, target).unwrap()
}

#[test]
#[ignore = "requires an explicitly selected isolated P4 source and contract digest"]
fn selected_native_release_uses_only_bound_optimization() {
    let (root, mut target) = selected_source_context();
    let dirs = DirVars::load(&root);
    let resolve = |target: &TargetContext| {
        aros_transpiler::generator::native_release_options(&root, target, &dirs)
    };
    assert_eq!(
        resolve(&target).unwrap(),
        "add_compile_options(\"$<$<CONFIG:Release>:-O2>\")\n"
    );
    let producer = tempfile::tempdir().unwrap();
    target.native_producer_dir = Some(producer.path().canonicalize().unwrap());
    let binding = target.make_include_bindings["config/aros.cfg"].clone();
    let path = producer.path().join(&binding);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    for option in [
        "-Os",
        "-Os -DNDEBUG",
        "-O9",
        "-O2;message(FATAL_ERROR)",
        "$(UNKNOWN)",
    ] {
        let config = format!("OPTIMIZATION_CFLAGS := {option}\n");
        std::fs::write(&path, &config).unwrap();
        assert!(resolve(&target).is_err(), "accepted unsealed input");
        target.native_configuration_inputs.insert(
            binding.clone(),
            aros_common::sha256_bytes(config.as_bytes()).to_string(),
        );
        if option == "-Os" {
            assert_eq!(
                resolve(&target).unwrap(),
                "add_compile_options(\"$<$<CONFIG:Release>:-Os>\")\n"
            );
        } else {
            assert!(resolve(&target).is_err(), "accepted {option}");
        }
    }
    target.native_link_contract = None;
    assert!(resolve(&target).unwrap().is_empty());
}

#[test]
#[ignore = "requires an explicitly selected isolated P4 source and contract digest"]
fn selected_p4_execbase_header_has_a_complete_smp_source_pipeline() {
    let (root, target) = selected_source_context();
    let parsed = parse_native_file(&root.join("compiler/include/mmakefile.src"), &root, &target);
    let pipeline = parsed
        .source_header_pipelines
        .iter()
        .find(|pipeline| pipeline.owner == "includes-execbase_h")
        .unwrap_or_else(|| panic!("missing execbase pipeline: {parsed:#?}"));
    assert_eq!(pipeline.steps.len(), 7);
    let substitutions = pipeline.steps[1..6]
        .iter()
        .map(|step| match step {
            SourceHeaderPipelineStep::ReplaceWholeLineInPlace {
                token, replacement, ..
            } => (token.as_str(), replacement.as_str()),
            other @ SourceHeaderPipelineStep::Copy { .. } => {
                panic!("expected in-place SED operation, got {other:?}");
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        substitutions,
        [
            ("ThisTask;", "    IPTR         SMPPrivate1;"),
            ("Quantum;", "    WORD         SMPPrivate2;"),
            ("Elapsed;", "    WORD         SMPPrivate3;"),
            ("IDNestCnt;", "    UBYTE        SMPPrivate4;"),
            ("TDNestCnt;", "    UBYTE        SMPPrivate5;"),
        ]
    );

    assert_eq!(
        pipeline.source_prerequisite,
        "${AROS_SOURCE_DIR}/compiler/include/exec/execbase.inc"
    );
    assert_eq!(
        pipeline.sdk_output,
        "${AROS_SDK_INCLUDE_DIR}/exec/execbase.h"
    );
    // Parser acceptance alone is not enough: legacy projections from the
    // same real source file must reconcile at the complete graph boundary.
    let mut graph = DependencyGraph::default();
    graph.source_header_pipelines = parsed.source_header_pipelines;
    graph.layered_header_projections = parsed.layered_header_projections;
    graph.source_directory_groups = parsed.source_directory_groups;
    graph.adhoc_header_rules = parsed.adhoc_header_rules;
    graph.header_transforms = parsed.header_transforms;
    graph.copy_includes = parsed.copy_includes;
    let diagnostics = graph.bind_source_headers();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert!(
        graph
            .source_layered_headers
            .iter()
            .any(|declaration| declaration.owner == "compiler-includes")
    );
    assert!(graph.header_transforms.iter().any(|transform| {
        transform.name == "includes-execbase_h"
            && transform.output == "${AROS_SDK_INCLUDE_DIR}/exec/execbase.h"
    }));
}

#[test]
#[ignore = "requires an explicitly selected isolated P4 source and contract digest"]
fn selected_p4_literal_object_rules_preserve_source_flags_and_native_sdk() {
    let (root, target) = selected_source_context();
    let parsed = parse_native_file(&root.join("compiler/libinit/mmakefile.src"), &root, &target);
    assert_eq!(parsed.literal_object_groups.len(), 2, "{parsed:#?}");
    for owner in ["libinit-libentry", "libinit-kickentry"] {
        let diagnostics: Vec<_> = parsed
            .native_graph_errors
            .iter()
            .filter(|diagnostic| {
                diagnostic
                    .context
                    .as_ref()
                    .and_then(|context| context.target.as_deref())
                    == Some(owner)
            })
            .collect();
        assert!(diagnostics.is_empty(), "{owner}: {diagnostics:#?}");
        let group = parsed
            .literal_object_groups
            .iter()
            .find(|group| group.owner == owner)
            .unwrap();
        assert_eq!(group.objects.len(), 1);
        assert_eq!(group.objects[0].language, "C");
        let lane = [
            "-march=rv32imafc_zicsr_zifencei_zaamo_zalrsc",
            "-mabi=ilp32f",
            "-mcmodel=medany",
            "-O2",
            "-Wall",
            "-Werror",
            "-Wno-pointer-sign",
            "-Wno-parentheses",
        ];
        let mut expected = vec!["--sysroot=${AROS_BUILD_DIR}/SYS/Developer"];
        expected.extend(lane);
        expected.extend(lane);
        assert_eq!(group.objects[0].arguments, expected);
        // The source view still records both lanes. Only the aggregate's
        // repeated ISA is omitted from the compiler invocation.
        expected.drain(1..4);
        assert_eq!(
            group.objects[0]
                .compiler_arguments()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
#[ignore = "requires an explicitly selected isolated P4 source and contract digest"]
fn selected_p4_startup_objects_preserve_source_lanes_and_declaration_flags() {
    let (root, target) = selected_source_context();
    let parsed = parse_native_file(&root.join("compiler/startup/mmakefile.src"), &root, &target);
    assert!(
        parsed.native_graph_errors.is_empty(),
        "{:#?}",
        parsed.native_graph_errors
    );
    let group = parsed
        .sdk_object_groups
        .iter()
        .find(|group| group.owner == "linklibs-startup")
        .unwrap_or_else(|| panic!("missing startup producer: {parsed:#?}"));
    assert_eq!(group.objects.len(), 9, "{:#?}", group.objects);
    for (stem, language, lane, xopen) in [
        ("startup", "C", "", false),
        ("cxx-startup", "C", "", false),
        ("detach", "C", "", false),
        ("relbases", "C", "", false),
        ("elf-startup", "C", "", false),
        ("nixmain", "C", "nix/", true),
        ("static-cxx-ops", "CXX", "cxx/", true),
        ("static-cxx-personality", "CXX", "cxx/", true),
        ("static-cxx-cxa-pure-virtual", "CXX", "cxx/", true),
    ] {
        let object = group
            .objects
            .iter()
            .find(|object| object.output.ends_with(&format!("/{stem}.o")))
            .unwrap_or_else(|| panic!("missing {stem}: {:#?}", group.objects));
        assert_eq!(object.language, language);
        let extension = if language == "C" { "c" } else { "cpp" };
        assert_eq!(
            object.source,
            format!("${{AROS_SOURCE_DIR}}/compiler/startup/{stem}.{extension}")
        );
        assert!(
            object
                .intermediate
                .ends_with(&format!("/compiler/startup/{lane}{stem}.o")),
            "{object:?}"
        );
        assert_eq!(
            object
                .defines
                .iter()
                .any(|define| define == "_XOPEN_SOURCE=700"),
            xopen,
            "{object:?}"
        );
        assert!(
            !object
                .defines
                .iter()
                .any(|define| define.starts_with("DEBUG")),
            "{object:?}"
        );
    }
    let quick = parsed
        .sdk_object_groups
        .iter()
        .find(|group| group.owner == "linklibs-startup-quick")
        .expect("source-declared quick aggregate");
    assert_eq!(quick.objects, group.objects);
}

#[test]
#[ignore = "requires an explicitly selected isolated P4 source and contract digest"]
fn selected_p4_core_members_have_source_bound_native_configuration() {
    let (root, target) = selected_source_context();
    let loaded_config = &target.make_include_bindings["config/aros.cfg"];
    let members = [
        ("rom/kernel/mmakefile.src", "kernel"),
        ("rom/task/mmakefile.src", "task"),
        ("rom/exec/mmakefile.src", "exec"),
        ("rom/debug/mmakefile.src", "debug"),
        ("rom/timer/mmakefile.src", "timer"),
        ("arch/riscv-esp32p4/flashdisk/mmakefile.src", "flashdisk"),
    ];
    for (relative, name) in members {
        let parsed = parse_native_file(&root.join(relative), &root, &target);
        let module = parsed
            .targets
            .iter()
            .find(|module| module.target_name == name)
            .unwrap_or_else(|| panic!("{relative}: no source module {name}"));
        let inputs = module.kobj_scoped_inputs.as_ref().expect("scoped inputs");
        for (field, value) in [
            ("user_objects", &inputs.user_objects),
            ("defname_libs", &inputs.defname_libs),
            ("user_ldflags", &inputs.user_ldflags),
            ("use_libs", &inputs.use_libs),
            ("kobj_ldflags", &inputs.kobj_ldflags),
            ("kernel_kobj_ldscript", &inputs.kernel_kobj_ldscript),
            ("funcinstr_libs", &inputs.funcinstr_libs),
            ("function_instrumentation", &inputs.function_instrumentation),
        ] {
            assert!(
                !matches!(value, ScopedMakeWords::Unresolved { .. }),
                "{relative}: {field}: {value:?}"
            );
        }
        assert!(
            matches!(inputs.kobj_ldflags, ScopedMakeWords::KnownEmpty { .. }),
            "{relative}: {:?}",
            inputs.kobj_ldflags
        );
        assert!(
            matches!(
                &inputs.kernel_kobj_ldscript,
                ScopedMakeWords::Exact { words, .. }
                    if words == &["-T", "${AROS_SOURCE_DIR}/arch/riscv-esp32p4/boot/kobj-romtag.ld"]
            ),
            "{relative}: {:?}",
            inputs.kernel_kobj_ldscript
        );
        assert!(
            matches!(&inputs.function_instrumentation, ScopedMakeWords::Exact { words, .. }
            if words == &["no"]),
            "{relative}: {:?}",
            inputs.function_instrumentation
        );
        assert!(
            matches!(&inputs.funcinstr_libs, ScopedMakeWords::Exact { words, .. }
            if words == &["instrfunc"]),
            "{relative}: {:?}",
            inputs.funcinstr_libs
        );
        assert!(
            inputs
                .included_configuration_files
                .iter()
                .any(|file| &file.path == loaded_config)
        );
    }
}

#[test]
#[ignore = "requires selected isolated source and pinned contract"]
fn selected_source_gallium_projects_headers_without_runtime_or_client_archive() {
    let (root, target) = selected_source_context();
    for mesa_version in [None, Some("20.0.8".to_owned()), Some("26.3.0".to_owned())] {
        let selected = TargetContext {
            mesa_version,
            ..target.clone()
        };
        let parsed = parse_native_file(
            &root.join("workbench/libs/gallium/mmakefile.src"),
            &root,
            &selected,
        );
        eprintln!("Mesa selector: {:?}", selected.mesa_version);
        eprintln!("Skipped: {:#?}", parsed.skipped_programs);
        eprintln!("Capabilities: {:#?}", parsed.capability_errors);
        let module = parsed
            .targets
            .iter()
            .find(|module| module.mmake_name == "workbench-libs-gallium")
            .expect("source-proven header declaration");
        assert_eq!(module.module_type, ModuleType::ModuleHeaders);
        assert!(module.genmodule_abi);
        assert!(module.genmodule_linklibs.is_none());
        assert!(module.kobj_scoped_inputs.is_none());
        assert!(!parsed.capability_errors.is_empty());
        for module in &parsed.targets {
            eprintln!(
                "Target: {} / {} ABI={}",
                module.mmake_name, module.target_name, module.genmodule_abi
            );
        }
    }
}

#[path = "../../aros-common/tests/support/guition.rs"]
mod guition;

#[test]
#[ignore = "requires a pinned native producer"]
fn selected_p4_embedded_link() {
    let (root, target) = selected_source_context();
    let contract = target.native_link_contract.as_ref().unwrap();
    let kernel = parse_native_file(&root.join(&contract.core.recipe), &root, &target);
    let package = parse_native_file(&root.join(&contract.package.recipe), &root, &target);
    let link = kernel
        .embedded_link
        .unwrap_or_else(|| panic!("{:?}", kernel.native_graph_errors));
    let producers: Vec<_> = package
        .packages
        .iter()
        .filter(|p| p.mmake == contract.package.target)
        .collect();
    assert_eq!(producers.len(), 1);
    assert_eq!(link.package, producers[0].output);
    assert_eq!(link.object, "${AROS_BUILD_DIR}/gen/rom/boot/ota-bsp.o");
    assert_eq!(link.format, "elf32-littleriscv");
    assert_eq!(link.architecture, "riscv");
    assert_eq!(
        link.rename,
        ".data=.p4_bsp,alloc,load,readonly,data,contents"
    );
    let mut graph = DependencyGraph::new();
    graph.embedded_links.push(link);
    let output = aros_transpiler::generate_cmake(&graph);
    assert!(
        output
            .contains("set(AROS_CORE_BINARY_OBJECT \"${AROS_BUILD_DIR}/gen/rom/boot/ota-bsp.o\")")
    );
}

#[test]
#[ignore = "requires an explicitly selected isolated P4 source and contract digest"]
fn selected_p4_module_definitions_match_native_board_rules() {
    let (root, target) = selected_source_context();
    let arch = root.join("arch/riscv-esp32p4");
    let mut make = std::process::Command::new(gnu_make());
    make.current_dir(&arch).args([
        "-s",
        "-f",
        "board/board.mk",
        "--eval=probe:;@echo $(P4_BOARD_SETUP) $(P4_BOARD_CPPFLAGS)",
        "probe",
        "TOP=",
    ]);
    for name in [
        "P4_PROFILE",
        "P4_BOARD",
        "P4_PANEL",
        "P4_BOARD_FLASH_MIB",
        "P4_FLASH_LAYOUT",
    ] {
        if let Some(value) = target.make_variables.get(name) {
            make.arg(format!("{name}={value}"));
        }
    }
    let output = make.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let native = String::from_utf8(output.stdout).unwrap();
    let (setup, flags) = native.trim().split_once(' ').unwrap();
    let expected: Vec<_> = flags
        .split_whitespace()
        .map(|arg| arg.strip_prefix("-D").unwrap().to_owned())
        .collect();
    assert!(!expected.is_empty());
    for (directory, owner) in [
        ("board", "kernel-esp32p4board"),
        ("flashdisk", "kernel-flashdisk"),
        ("flash", "kernel-flash"),
        ("i2c", "kernel-hidd-i2c-esp32p4"),
        ("network", "kernel-esphosted-probe"),
    ] {
        let parsed = parse_native_file(&arch.join(directory).join("mmakefile.src"), &root, &target);
        let module = parsed
            .targets
            .iter()
            .find(|module| module.mmake_name == owner)
            .unwrap();
        if directory == "board" {
            assert_eq!(module.source_files, ["esp32p4board", setup]);
        }
        assert!(
            module.defines.starts_with(&expected),
            "{owner}: {:?}",
            module.defines
        );
    }
}
