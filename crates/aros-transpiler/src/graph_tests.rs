use super::{DependencyGraph, arch_compatible, define_header_compile_targets, target_runtime_name};
use crate::ast::{CopyDirectoryDecl, DefineHeaderDecl, MetaTargetRule, ModuleType};
use crate::copy_includes::CopyIncludesDecl;
use crate::dirs::DirVars;
use crate::fetch::FetchDecl;
use crate::packages::{PackageDecl, ResolvedPackageMember};
use crate::testing::TempTree;
use crate::{TargetContext, parse_mmakefile_with_dirs, parse_mmakefile_with_dirs_and_context};
use std::collections::HashSet;
use std::fs;
use walkdir::WalkDir;

fn root() -> std::path::PathBuf {
    crate::testing::root()
}

#[test]
fn identical_header_copies_keep_each_distinct_mmake_owner() {
    let first = CopyIncludesDecl {
        name: "first-includes".to_owned(),
        recipe_dir: "example".to_owned(),
        dest: "GL".to_owned(),
        source_dir: "${AROS_PORTS_DIR}/example/include/GL".to_owned(),
        patterns: vec!["gl.h".to_owned()],
        optional_patterns: Vec::new(),
        excludes: Vec::new(),
        flatten: true,
        proven_empty: false,
    };
    let mut second = first.clone();
    second.name = "second-includes".to_owned();

    let mut graph = DependencyGraph::new();
    graph.add_copy_includes(vec![first.clone(), first, second]);

    assert_eq!(graph.copy_includes.len(), 2);
    assert_eq!(graph.copy_includes[0].name, "first-includes");
    assert_eq!(graph.copy_includes[1].name, "second-includes");
}

#[test]
fn port_directory_copy_binds_its_unique_fetch_owner() {
    let mut graph = DependencyGraph::new();
    graph.add_fetches(vec![FetchDecl {
        name: "compiler-boost-fetch".to_owned(),
        archive: "boost_1_89_0".to_owned(),
        suffixes: "tar.gz".to_owned(),
        origins: "https://example.invalid/boost.tar.gz".to_owned(),
        checksums: String::new(),
        normalization: String::new(),
        normalized_size: String::new(),
        location: "${AROS_PORTS_SOURCE_DIR}".to_owned(),
        destination: "${AROS_PORTS_DIR}/boost".to_owned(),
        base: String::new(),
        patch_origins: String::new(),
        patches: String::new(),
        dir: "compiler/boost".to_owned(),
    }]);
    assert!(
        graph
            .add_copy_directories(vec![CopyDirectoryDecl {
                name: "compiler-boost-geninc-copy".to_owned(),
                source: "${AROS_PORTS_DIR}/boost/boost_1_89_0/boost".to_owned(),
                destination: "${AROS_GENINC_DIR}/boost".to_owned(),
                file: "compiler/boost/mmakefile.src".to_owned(),
                line: 27,
                dependencies: Vec::new(),
                files: Vec::new(),
                exclude_files: Vec::new(),
            }])
            .is_empty()
    );

    assert!(graph.resolve_copy_directories().is_empty());
    assert_eq!(graph.copy_directories.len(), 1);
    assert_eq!(
        graph.copy_directories[0].dependencies,
        ["compiler-boost-fetch"]
    );
}

#[test]
fn catalog_source_consumers_follow_resolved_sibling_sources() {
    let root = root();
    let dirs = DirVars::load(&root);
    let context = TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        family: Some(String::new()),
        variant: Some(String::new()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        ..TargetContext::default()
    };
    let mut graph = DependencyGraph::new();
    for relative in [
        "workbench/libs/muimaster/mmakefile.src",
        "workbench/libs/muimaster/classes/mmakefile.src",
        "workbench/libs/muimaster/catalogs/mmakefile.src",
    ] {
        let parsed =
            parse_mmakefile_with_dirs_and_context(&root.join(relative), &root, &dirs, &context)
                .unwrap();
        for target in parsed.targets {
            graph.add_target(target);
        }
        graph.add_catalogs(parsed.catalogs);
    }

    graph.resolve_catalog_consumers();

    let catalog = graph
        .catalogs
        .iter()
        .find(|catalog| catalog.mmake == "workbench-libs-muimaster-catalogs")
        .expect("muimaster catalog declaration");
    assert_eq!(
        catalog.consumers,
        [
            "workbench-classes-zune-aboutmui",
            "workbench-classes-zune-coloradjust",
            "workbench-classes-zune-dirlist",
            "workbench-classes-zune-frameadjust",
            "workbench-classes-zune-imageadjust",
            "workbench-classes-zune-palette",
            "workbench-classes-zune-penadjust",
            "workbench-classes-zune-popframe",
            "workbench-classes-zune-poppen",
            "workbench-classes-zune-volumelist",
            "workbench-libs-muimaster",
        ]
    );
}

#[test]
fn catalog_program_group_consumers_name_only_matching_members() {
    let root = root();
    let dirs = DirVars::load(&root);
    let mut programs =
        parse_mmakefile_with_dirs(&root.join("tools/dtdesc/mmakefile.src"), &root, &dirs)
            .unwrap()
            .targets
            .into_iter()
            .find(|target| target.mmake_name == "tools-dtdesc")
            .expect("dtdesc program group");
    assert_eq!(programs.module_type, ModuleType::ProgramGroup);
    programs.dir_path = "workbench/demo/classes".into();
    programs.source_files = vec!["../locale".to_owned(), "unrelated".to_owned()];
    programs.cxx_source_files.clear();
    programs.objc_source_files.clear();
    programs.asm_source_files.clear();

    let mut catalog = parse_mmakefile_with_dirs(
        &root.join("workbench/libs/muimaster/catalogs/mmakefile.src"),
        &root,
        &dirs,
    )
    .unwrap()
    .catalogs
    .into_iter()
    .next()
    .expect("catalog declaration");
    catalog.mmake = "demo-catalogs".to_owned();
    catalog.declaring_dir = "workbench/demo/catalogs".to_owned();
    catalog.source = Some("../strings.h".to_owned());

    let mut graph = DependencyGraph::new();
    graph.add_target(programs);
    graph.add_catalogs(vec![catalog]);
    graph.resolve_catalog_consumers();

    assert_eq!(
        graph.catalogs[0].consumers,
        ["tools-dtdesc-locale"],
        "the aggregate program-group id is not a compile target"
    );
}

fn package_graph(target_file: &str, package_file: &str, kind: &str, name: &str) -> DependencyGraph {
    let root = root();
    let dirs = DirVars::load(&root);
    let parsed = parse_mmakefile_with_dirs(&root.join(target_file), &root, &dirs).unwrap();
    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        graph.add_target(target);
    }
    graph.add_packages(vec![PackageDecl {
        file: package_file.to_owned(),
        mmake: "test-package".to_owned(),
        output: "${AROS_BOOT_ARCH_DIR}/test.pkg".to_owned(),
        members: vec![(kind.to_owned(), name.to_owned())],
        startup: None,
        uselibs: Vec::new(),
        is_kickstart: false,
        core: None,
        resolved: Vec::new(),
        arch: String::new(),
    }]);
    graph
}

fn punctuated_uselib_fixture(source: &str, source_stems: &[&str]) -> (TempTree, DependencyGraph) {
    let tree = TempTree::new();
    for stem in source_stems {
        fs::write(tree.0.join(format!("{stem}.c")), "int fixture;\n").unwrap();
    }
    let file = tree.0.join("mmakefile.src");
    fs::write(&file, source).unwrap();
    let parsed = parse_mmakefile_with_dirs(&file, &tree.0, &DirVars::load(&tree.0)).unwrap();
    assert!(
        parsed.skipped_programs.is_empty(),
        "{:#?}",
        parsed.skipped_programs
    );

    let mut graph = DependencyGraph::new();
    for mut target in parsed.targets {
        if target.module_type == ModuleType::LinkLib && !target.host_compiler {
            // The fixture models a provider that already publishes its
            // canonical archive spelling; uselib edge correction must retain it.
            target.canonical_linklib_output = true;
            target.canonical_linklib_eligible = true;
        }
        graph.add_target(target);
    }
    for rule in parsed.meta_rules {
        graph.add_meta_rule(rule);
    }
    for rule in parsed.explicit_meta_rules {
        graph.add_explicit_meta_rule(rule);
    }
    graph.make_meta_providers.extend(parsed.make_meta_providers);
    (tree, graph)
}

#[test]
fn host_link_flags_order_only_the_native_archive_provider() {
    let source = "HOST_LDFLAGS := -L$(CROSSTOOLSDIR)/lib -lfixture -lm\n\
         %build_linklib mmake=host-linklibs-fixture libname=fixture files=hostlib compiler=host \\\n             libdir=$(CROSSTOOLSDIR)/lib cflags=$(HOST_CFLAGS)\n\
         %build_linklib mmake=target-linklibs-fixture libname=fixture files=targetlib\n\
         %build_prog mmake=host-fixture progname=fixture files=hostprog compiler=host\n";
    let (_tree, mut graph) =
        punctuated_uselib_fixture(source, &["hostlib", "targetlib", "hostprog"]);

    let unresolved = graph.resolve_use_libs();
    assert!(unresolved.is_empty(), "{unresolved:?}");
    assert!(graph.targets["host-linklibs-fixture"].host_compiler);
    assert_eq!(
        graph.targets["host-linklibs-fixture"].linklib_output_dir,
        None
    );
    assert_eq!(
        graph.targets["host-fixture"].link_libs,
        Vec::<String>::new()
    );
    assert_eq!(
        graph.targets["host-fixture"].host_link_options,
        ["-L${AROS_HOST_TOOL_DIR}/lib", "-lfixture", "-lm"]
    );
    assert_eq!(
        graph.meta_targets["host-fixture"],
        HashSet::from(["host-linklibs-fixture".to_owned()])
    );
    assert!(!graph.meta_targets["host-fixture"].contains("target-linklibs-fixture"));

    let generated = crate::generate_cmake(&graph);
    let host_library = generated
        .split("aros_add_linklib(\n    TARGET fixture\n    MMAKE_ID host-linklibs-fixture")
        .nth(1)
        .expect("generated host linklib target");
    let host_library = host_library.split(")\n").next().unwrap();
    assert!(host_library.contains("HOST_COMPILER"), "{host_library}");
    assert!(!host_library.contains("OUTPUT_DIR"), "{host_library}");
    let host_program = generated
        .split("aros_add_program(\n    TARGET fixture\n    MMAKE_ID host-fixture")
        .nth(1)
        .expect("generated host program target");
    let host_program = host_program.split(")\n").next().unwrap();
    assert!(
        host_program
            .contains("HOST_LINK_OPTIONS \"-L${AROS_HOST_TOOL_DIR}/lib\" \"-lfixture\" \"-lm\""),
        "{host_program}"
    );

    let (_tree, mut target_only_graph) = punctuated_uselib_fixture(
        "HOST_LDFLAGS := -lfixture\n\
         %build_linklib mmake=target-linklibs-fixture libname=fixture files=targetlib\n\
         %build_prog mmake=host-fixture progname=fixture files=hostprog compiler=host\n",
        &["targetlib", "hostprog"],
    );
    let unresolved = target_only_graph.resolve_use_libs();
    assert!(unresolved.is_empty(), "{unresolved:?}");
    assert!(
        !target_only_graph
            .meta_targets
            .get("host-fixture")
            .is_some_and(|dependencies| dependencies.contains("target-linklibs-fixture"))
    );
    assert_eq!(
        target_only_graph.targets["host-fixture"].host_link_options,
        ["-lfixture"]
    );
}

fn runtime_and_implementation_archive_fixture() -> (TempTree, DependencyGraph) {
    let (tree, mut graph) = punctuated_uselib_fixture(
        "%build_linklib mmake=runtime-owner libname=shared files=runtime\n\
         %build_linklib mmake=implementation-owner libname=shared files=implementation\n",
        &["runtime", "implementation"],
    );
    let runtime = graph.targets.get_mut("runtime-owner").unwrap();
    runtime.module_type = ModuleType::Library;
    runtime.canonical_linklib_output = false;
    runtime.canonical_linklib_eligible = false;
    runtime.linklib_name = Some("shared-client".into());
    runtime.use_libs = vec!["shared".into()];
    runtime.genmodule_linklibs = Some(crate::ast::GenmoduleLinklibs {
        enabled: true,
        has_relative: false,
        relative_libraries: Vec::new(),
        source_files: Vec::new(),
        object_sources: Vec::new(),
        inputs_exact: true,
    });
    (tree, graph)
}

#[test]
fn runtime_cannot_consume_its_own_client_archive() {
    let (_tree, mut graph) = runtime_and_implementation_archive_fixture();
    let failures = graph
        .resolve_inventory_link_edges(&TargetContext::default())
        .unwrap();
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(
        graph.targets["runtime-owner"].link_libs,
        ["implementation-owner"]
    );
    let failures = graph.resolve_use_libs();
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(
        graph.targets["runtime-owner"].link_libs,
        ["implementation-owner"]
    );

    graph.targets.remove("implementation-owner");
    let failures = graph
        .resolve_inventory_link_edges(&TargetContext::default())
        .unwrap();
    assert!(
        failures
            .iter()
            .any(|failure| failure.message.contains("found 0"))
    );
    assert!(!graph.resolve_use_libs().is_empty());
}

#[test]
fn excluding_a_self_client_does_not_resolve_two_real_archive_providers() {
    let (_tree, mut graph) = runtime_and_implementation_archive_fixture();
    let mut duplicate = graph.targets["implementation-owner"].clone();
    duplicate.mmake_name = "another-implementation".into();
    graph.add_target(duplicate);
    let failures = graph
        .resolve_inventory_link_edges(&TargetContext::default())
        .unwrap();
    assert!(
        failures
            .iter()
            .any(|failure| failure.message.contains("found 2"))
    );
    assert!(
        graph
            .resolve_use_libs()
            .iter()
            .any(|failure| failure.contains("ambiguous"))
    );
}

#[test]
fn native_runtime_selection_does_not_emit_unrequested_client_archives() {
    let (_tree, mut graph) = runtime_and_implementation_archive_fixture();
    assert!(!crate::generate_cmake(&graph).contains("NO_CLIENT_ARCHIVES"));
    let selected = ["runtime-owner".into(), "implementation-owner".into()]
        .into_iter()
        .collect();
    graph
        .retain_native_selection(&selected, &TargetContext::default())
        .unwrap();
    let generated = crate::generate_cmake(&graph);
    assert!(generated.contains("NO_CLIENT_ARCHIVES"), "{generated}");
    assert!(
        generated.contains("GENMODULE_LINKLIBS"),
        "ABI header support remains declared"
    );
    graph
        .native_selected_client_archives
        .as_mut()
        .unwrap()
        .insert("runtime-owner-linklib".into());
    assert!(!crate::generate_cmake(&graph).contains("NO_CLIENT_ARCHIVES"));
}

#[test]
fn selected_client_archive_retains_source_selector_spelling() {
    let (_tree, mut graph) = runtime_and_implementation_archive_fixture();
    let mut runtime = graph.targets.remove("runtime-owner").unwrap();
    runtime.mmake_name = "runtime-${AROS_TARGET_CPU}".into();
    graph.add_target(runtime);
    let context = TargetContext {
        cpu: Some("riscv".into()),
        ..Default::default()
    };
    let selected = [
        "runtime-riscv".into(),
        "runtime-riscv-linklib".into(),
        "implementation-owner".into(),
    ]
    .into_iter()
    .collect();
    graph.retain_native_selection(&selected, &context).unwrap();
    assert!(
        graph
            .native_selected_client_archives
            .as_ref()
            .unwrap()
            .contains("runtime-${AROS_TARGET_CPU}-linklib")
    );
    assert!(!crate::generate_cmake(&graph).contains("NO_CLIENT_ARCHIVES"));
}

fn external_fixture() -> crate::ast::ExternalCMakeDecl {
    crate::ast::ExternalCMakeDecl {
        mmake_name: "external-build".to_owned(),
        source_dir: "${AROS_PORTS_DIR}/external-proof".to_owned(),
        binary_dir: "${AROS_BUILD_DIR}/external-proof".to_owned(),
        install_prefix: "${AROS_BUILD_DIR}/external-proof/install".to_owned(),
        fetch_target: "external-fetch".to_owned(),
        local_patch_files: Vec::new(),
        provided_library: "external-proof".to_owned(),
        provider_target: "external-archive".to_owned(),
        library_products: vec!["libexternal-proof.a".to_owned()],
        header_products: Vec::new(),
        auxiliary_products: Vec::new(),
        public_include_dirs: Vec::new(),
        options: Vec::new(),
        host_build: false,
        install_subdir: None,
        build_targets: Vec::new(),
        install_components: Vec::new(),
        library_group: false,
        host_tools: Vec::new(),
        host_tool_options: Vec::new(),
        compile_defines: Vec::new(),
        dir_path: "compiler/external-proof".into(),
    }
}

#[test]
fn target_archive_wildcards_require_one_complete_nonhost_group() {
    for case in ["valid", "host", "partial", "ambiguous", "missing", "single"] {
        let (_tree, mut graph) = punctuated_uselib_fixture(
            "PARTS := $(wildcard $(AROS_DEVELOPER)/lib/libDemo*.a)\nUSER_LDFLAGS := -pthread $(PARTS)\n%build_module mmake=consumer-id modname=consumer modtype=library files=consumer\n",
            &["consumer"],
        );
        let mut group = external_fixture();
        group.provided_library = "Demo".into();
        group.library_group = case != "single";
        group.host_build = case == "host";
        group.library_products = ["DemoA", "DemoB"]
            .map(|name| format!("{}/lib/lib{name}.a", group.install_prefix))
            .to_vec();
        if case == "partial" {
            group.library_products.push("unrelated.a".into());
        }
        if case == "ambiguous" {
            graph.external_cmake.push(group.clone());
        }
        if case != "missing" {
            graph.external_cmake.push(group);
        }
        let unresolved = graph.resolve_use_libs();
        let valid = case == "valid";
        assert_eq!(
            unresolved.iter().any(|d| d.contains("archive pattern")),
            !valid,
            "{case} {unresolved:?}"
        );
        let options = &graph.targets["consumer-id"].link_options;
        assert_eq!(
            options.iter().any(|s| s == "external-archive"),
            valid,
            "{case} {options:?}"
        );
        assert!(!options.iter().any(|s| s.contains('*')));
        assert_eq!(
            graph
                .meta_targets
                .get("consumer-id")
                .is_some_and(|deps| deps.contains("external-build")),
            valid
        );
    }
}

#[test]
fn inventory_external_archives_require_typed_uselibs_not_raw_link_options() {
    for pending in [false, true] {
        for raw in [false, true] {
            let (_tree, mut graph) = punctuated_uselib_fixture(
                "%build_module mmake=consumer-id modname=consumer modtype=library files=consumer uselibs=external-proof\n",
                &["consumer"],
            );
            if raw {
                graph.targets.get_mut("consumer-id").unwrap().link_options =
                    vec!["-lexternal-proof".to_owned()];
            }
            if pending {
                let target = graph.targets.remove("consumer-id").unwrap();
                graph.inventory_targets.push((&target).into());
            }
            graph.external_cmake.push(external_fixture());
            let diagnostics = graph
                .resolve_inventory_link_edges(&TargetContext::default())
                .unwrap();
            if raw {
                assert_eq!(diagnostics.len(), 1, "pending={pending}: {diagnostics:?}");
                assert!(diagnostics[0].message.contains("found 0"));
            } else {
                assert!(diagnostics.is_empty(), "pending={pending}: {diagnostics:?}");
                let links = if pending {
                    &graph.inventory_targets[0].link_libs
                } else {
                    &graph.targets["consumer-id"].link_libs
                };
                assert!(links.iter().any(|link| link == "external-archive"));
            }
            if !pending {
                assert_eq!(graph.resolve_use_libs().is_empty(), !raw);
            }
        }
    }
}

#[test]
fn native_host_program_selects_only_a_host_abi_library_provider() {
    let (_tree, mut graph) = punctuated_uselib_fixture(
        "%build_prog mmake=host-consumer progname=consumer files=consumer \\\n         compiler=host uselibs=external-proof\n",
        &["consumer"],
    );
    let target_provider = external_fixture();
    let mut host_provider = external_fixture();
    host_provider.host_build = true;
    host_provider.mmake_name = "host-external-build".into();
    host_provider.provider_target = "host-external-archive".into();
    graph
        .external_cmake
        .extend([target_provider, host_provider]);

    let unresolved = graph.resolve_use_libs();
    assert!(unresolved.is_empty(), "{unresolved:?}");
    assert_eq!(
        graph.targets["host-consumer"].link_libs,
        ["host-external-archive"]
    );
    let cmake = crate::generate_cmake(&graph);
    let call = cmake
        .split("aros_add_program(\n    TARGET consumer\n    MMAKE_ID host-consumer")
        .nth(1)
        .expect("generated host program call")
        .split(")\n")
        .next()
        .unwrap();
    assert!(call.contains("HOST_COMPILER"), "{call}");
    assert!(call.contains("LIBS \"host-external-archive\""), "{call}");
    assert!(!call.contains("LIBS \"external-archive\""), "{call}");

    let (_tree, mut target_only_graph) = punctuated_uselib_fixture(
        "%build_prog mmake=host-consumer progname=consumer files=consumer \\\n         compiler=host uselibs=external-proof\n",
        &["consumer"],
    );
    target_only_graph.external_cmake.push(external_fixture());
    let unresolved = target_only_graph.resolve_use_libs();
    assert!(
        unresolved.iter().any(|message| {
            message.contains("host-consumer uselibs=external-proof")
                && message.contains("has no link library")
        }),
        "{unresolved:?}"
    );
    assert!(
        target_only_graph.targets["host-consumer"]
            .link_libs
            .is_empty()
    );
}

#[test]
fn resolved_punctuated_uselib_edges_reach_the_archive_producer() {
    let (_tree, mut graph) = punctuated_uselib_fixture(
        "%build_module mmake=consumer-id modname=consumer modtype=library files=consumer uselibs=widget.static\n\
         %build_linklib mmake=linklibs-widget-static libname=widget.static files=archive\n",
        &["consumer", "archive"],
    );
    graph.add_meta_rule(MetaTargetRule {
        name: "unrelated-raw-consumer".to_owned(),
        dependencies: vec!["linklibs-widget.static".to_owned()],
    });

    let unresolved = graph.resolve_use_libs();
    assert!(unresolved.is_empty(), "{unresolved:#?}");
    assert_eq!(
        graph.targets["consumer-id"].link_libs,
        ["linklibs-widget-static"]
    );
    for consumer in ["consumer-id", "consumer-id-kobj"] {
        let dependencies = &graph.meta_targets[consumer];
        assert!(
            !dependencies.contains("linklibs-widget.static"),
            "{consumer}"
        );
        assert!(
            dependencies.contains("linklibs-widget-static"),
            "{consumer}"
        );
    }
    assert!(graph.targets["linklibs-widget-static"].canonical_linklib_output);
    assert!(graph.meta_targets["unrelated-raw-consumer"].contains("linklibs-widget.static"));
}

#[test]
fn punctuated_uselib_raw_meta_edge_is_preserved_while_kobj_edge_is_rebound() {
    let (_tree, mut graph) = punctuated_uselib_fixture(
        "%build_module mmake=consumer-id modname=consumer modtype=library files=consumer uselibs=widget.static\n\
         %build_linklib mmake=linklibs-widget-static libname=widget.static files=archive\n",
        &["consumer", "archive"],
    );
    graph.add_explicit_meta_rule(MetaTargetRule {
        name: "consumer-id".to_owned(),
        dependencies: vec!["linklibs-widget.static".to_owned()],
    });

    let unresolved = graph.resolve_use_libs();
    assert!(unresolved.is_empty(), "{unresolved:#?}");
    assert!(graph.meta_targets["consumer-id"].contains("linklibs-widget.static"));
    assert!(!graph.meta_targets["consumer-id"].contains("linklibs-widget-static"));
    assert!(!graph.meta_targets["consumer-id-kobj"].contains("linklibs-widget.static"));
    assert!(graph.meta_targets["consumer-id-kobj"].contains("linklibs-widget-static"));
}

#[test]
fn punctuated_uselib_matching_selector_meta_edge_is_bound_before_selection() {
    let (_tree, mut graph) = punctuated_uselib_fixture(
        "%build_module mmake=consumer-id modname=consumer modtype=library files=consumer uselibs=widget.static\n\
         %build_linklib mmake=linklibs-widget-static libname=widget.static files=archive\n\
         #MM- consumer-id : linklibs-$(AROS_TARGET_CPU)\n",
        &["consumer", "archive"],
    );
    graph.bind_explicit_meta_provenance(&TargetContext {
        cpu: Some("widget.static".into()),
        ..TargetContext::default()
    });
    assert!(graph.resolve_use_libs().is_empty());
    assert!(graph.meta_targets["consumer-id"].contains("linklibs-widget.static"));
    assert!(graph.meta_targets["consumer-id"].contains("linklibs-${AROS_TARGET_CPU}"));
    assert!(!graph.meta_targets["consumer-id"].contains("linklibs-widget-static"));
    assert!(graph.meta_targets["consumer-id-kobj"].contains("linklibs-widget-static"));
}

#[test]
fn punctuated_uselib_unrelated_selector_does_not_block_generated_archive_binding() {
    let (_tree, mut graph) = punctuated_uselib_fixture(
        "%build_module mmake=consumer-id modname=consumer modtype=library files=consumer uselibs=widget.static\n\
         %build_linklib mmake=linklibs-widget-static libname=widget.static files=archive\n\
         %build_linklib mmake=linklibs-riscv libname=riscv files=archive\n\
         #MM- consumer-id : linklibs-$(AROS_TARGET_CPU)\n",
        &["consumer", "archive"],
    );
    graph.bind_explicit_meta_provenance(&TargetContext {
        cpu: Some("riscv".into()),
        ..TargetContext::default()
    });
    assert!(graph.resolve_use_libs().is_empty());
    assert!(!graph.meta_targets["consumer-id"].contains("linklibs-widget.static"));
    assert!(graph.meta_targets["consumer-id"].contains("linklibs-widget-static"));
    assert!(graph.meta_targets["consumer-id"].contains("linklibs-${AROS_TARGET_CPU}"));
    assert!(
        graph
            .explicit_meta_edges
            .contains(&("consumer-id".into(), "linklibs-riscv".into()))
    );
}

#[test]
fn punctuated_uselib_ambiguous_and_missing_providers_keep_the_generated_edge() {
    let (_tree, mut ambiguous) = punctuated_uselib_fixture(
        "%build_module mmake=consumer-id modname=consumer modtype=library files=consumer uselibs=widget.static\n\
         %build_linklib mmake=linklibs-widget-static libname=widget.static files=archive-one\n\
         %build_linklib mmake=linklibs-widget-alt libname=widget.static files=archive-two\n",
        &["consumer", "archive-one", "archive-two"],
    );
    let unresolved = ambiguous.resolve_use_libs();
    assert_eq!(unresolved.len(), 1, "{unresolved:#?}");
    assert!(unresolved[0].contains("consumer-id uselibs=widget.static is ambiguous"));
    assert!(ambiguous.targets["consumer-id"].link_libs.is_empty());
    for consumer in ["consumer-id", "consumer-id-kobj"] {
        assert!(ambiguous.meta_targets[consumer].contains("linklibs-widget.static"));
        assert!(!ambiguous.meta_targets[consumer].contains("linklibs-widget-static"));
    }

    let (_tree, mut missing) = punctuated_uselib_fixture(
        "%build_module mmake=consumer-id modname=consumer modtype=library files=consumer uselibs=widget.static\n",
        &["consumer"],
    );
    let unresolved = missing.resolve_use_libs();
    assert_eq!(unresolved.len(), 1, "{unresolved:#?}");
    assert!(unresolved[0].contains("consumer-id uselibs=widget.static has no link library"));
    assert!(missing.targets["consumer-id"].link_libs.is_empty());
    assert_eq!(missing.external_uselibs["consumer-id"], ["widget.static"]);
    assert!(!ambiguous.external_uselibs.contains_key("consumer-id"));
    for consumer in ["consumer-id", "consumer-id-kobj"] {
        assert!(missing.meta_targets[consumer].contains("linklibs-widget.static"));
        assert!(!missing.meta_targets[consumer].contains("linklibs-widget-static"));
    }
}

#[test]
fn known_punctuated_uselib_spelling_endpoint_is_preserved() {
    let (_tree, mut graph) = punctuated_uselib_fixture(
        "%build_module mmake=consumer-id modname=consumer modtype=library files=consumer uselibs=widget.static\n\
         %build_linklib mmake=linklibs-widget-static libname=widget.static files=archive\n",
        &["consumer", "archive"],
    );
    graph.add_meta_rule(MetaTargetRule {
        name: "linklibs-widget.static".to_owned(),
        dependencies: vec!["source-owned-endpoint".to_owned()],
    });
    graph
        .make_meta_providers
        .insert("linklibs-widget.static".to_owned());

    let unresolved = graph.resolve_use_libs();
    assert!(unresolved.is_empty(), "{unresolved:#?}");
    assert_eq!(
        graph.targets["consumer-id"].link_libs,
        ["linklibs-widget-static"]
    );
    for consumer in ["consumer-id", "consumer-id-kobj"] {
        assert!(graph.meta_targets[consumer].contains("linklibs-widget.static"));
        assert!(!graph.meta_targets[consumer].contains("linklibs-widget-static"));
    }
    assert!(graph.meta_targets["linklibs-widget.static"].contains("source-owned-endpoint"));
}

#[test]
fn an_abi_skeleton_is_a_linklib_provider_but_never_a_runtime_member() {
    let root = root();
    let dirs = DirVars::load(&root);
    let parsed = parse_mmakefile_with_dirs(
        &root.join("rom/bluetooth/classes/mmakefile.src"),
        &root,
        &dirs,
    )
    .unwrap();
    let abi = parsed
        .targets
        .into_iter()
        .find(|target| target.mmake_name == "kernel-bluetooth-btclass")
        .expect("btclass ABI target");
    assert_eq!(target_runtime_name(&abi), None);

    let mut consumer = parse_mmakefile_with_dirs(
        &root.join("workbench/libs/version/mmakefile.src"),
        &root,
        &dirs,
    )
    .unwrap()
    .targets
    .into_iter()
    .find(|target| target.mmake_name == "workbench-libs-version")
    .expect("version target");
    consumer.mmake_name = "test-abi-consumer".to_owned();
    consumer.use_libs = vec!["btclass".to_owned()];

    let mut graph = DependencyGraph::new();
    graph.add_target(abi);
    graph.add_target(consumer);
    let unresolved = graph.resolve_use_libs();
    assert!(unresolved.is_empty(), "{unresolved:#?}");
    assert_eq!(
        graph.targets["test-abi-consumer"].link_libs,
        ["kernel-bluetooth-btclass-linklib"]
    );

    graph.add_packages(vec![PackageDecl {
        file: "test/mmakefile.src".to_owned(),
        mmake: "test-package".to_owned(),
        output: "${AROS_BOOT_ARCH_DIR}/test.pkg".to_owned(),
        members: vec![("library".to_owned(), "btclass".to_owned())],
        startup: None,
        uselibs: Vec::new(),
        is_kickstart: false,
        core: None,
        resolved: Vec::new(),
        arch: String::new(),
    }]);
    let unresolved = graph.resolve_packages();
    assert_eq!(unresolved.len(), 1, "{unresolved:#?}");
    assert!(unresolved[0].contains("(btclass.library) has no target"));
    assert!(graph.packages[0].resolved.is_empty());
}

#[test]
fn a_library_provides_its_module_and_explicit_linklib_names() {
    let root = root();
    let dirs = DirVars::load(&root);
    let parsed = parse_mmakefile_with_dirs_and_context(
        &root.join("workbench/libs/z/mmakefile.src"),
        &root,
        &dirs,
        &TargetContext {
            cpu: Some("x86_64".to_owned()),
            platform: Some("pc".to_owned()),
            family: Some(String::new()),
            variant: Some(String::new()),
            toolchain: Some("llvm".to_owned()),
            cpu32: Some("i386".to_owned()),
            use_mmu: Some("1".to_owned()),
            float_abi: Some(String::new()),
            ..TargetContext::default()
        },
    )
    .unwrap();

    let mut alias_consumer = parsed
        .targets
        .iter()
        .find(|target| target.mmake_name == "workbench-libs-z-minigzip")
        .expect("minigzip")
        .clone();
    alias_consumer.mmake_name = "z-alias-consumer".to_owned();
    alias_consumer.use_libs = vec!["z".to_owned()];
    alias_consumer.link_libs.clear();

    let mut external_flag_consumer = alias_consumer.clone();
    external_flag_consumer.mmake_name = "raw-external-consumer".to_owned();
    external_flag_consumer.use_libs.clear();
    external_flag_consumer.link_options = vec!["-lprivate-port-runtime".to_owned()];

    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        graph.add_target(target);
    }
    graph.add_target(alias_consumer);
    graph.add_target(external_flag_consumer);
    for relative in [
        "compiler/crt/posixc/mmakefile.src",
        "compiler/crt/stdc/mmakefile.src",
        "compiler/pthread/mmakefile.src",
    ] {
        let provider = parse_mmakefile_with_dirs_and_context(
            &root.join(relative),
            &root,
            &dirs,
            &TargetContext {
                cpu: Some("x86_64".to_owned()),
                platform: Some("pc".to_owned()),
                family: Some(String::new()),
                variant: Some(String::new()),
                toolchain: Some("llvm".to_owned()),
                cpu32: Some("i386".to_owned()),
                use_mmu: Some("1".to_owned()),
                float_abi: Some(String::new()),
                ..TargetContext::default()
            },
        )
        .unwrap();
        for mut target in provider.targets.into_iter().filter(|target| {
            matches!(
                target.mmake_name.as_str(),
                "compiler-posixc" | "compiler-stdc" | "linklibs-pthread"
            )
        }) {
            if target.mmake_name != "linklibs-pthread" {
                target.use_libs.clear();
            }
            graph.add_target(target);
        }
    }
    let unresolved = graph.resolve_use_libs();
    assert_eq!(unresolved.len(), 1, "{unresolved:#?}");
    assert!(
        unresolved[0].contains(
            "raw-external-consumer link option -lprivate-port-runtime has no link library"
        ),
        "{unresolved:#?}"
    );
    assert_eq!(
        graph.targets["workbench-libs-z-minigzip"].link_libs,
        ["workbench-libs-z-linklib"]
    );
    assert_eq!(
        graph.targets["z-alias-consumer"].link_libs,
        ["workbench-libs-z-linklib"]
    );
    assert!(graph.targets["raw-external-consumer"].link_libs.is_empty());
    assert!(
        graph.targets["raw-external-consumer"]
            .link_options
            .is_empty()
    );
    assert!(
        graph
            .meta_targets
            .get("raw-external-consumer")
            .is_none_or(HashSet::is_empty)
    );
    assert_eq!(
        graph.targets["workbench-libs-z"].link_libs,
        ["compiler-posixc-linklib-rel", "compiler-stdc-linklib-rel"]
    );
    for consumer in [
        "workbench-libs-z",
        "workbench-libs-z-minigzip",
        "z-alias-consumer",
    ] {
        assert!(graph.meta_targets[consumer].contains("linklibs-pthread"));
        assert_eq!(graph.targets[consumer].link_options, ["-lpthread"]);
    }
    assert!(
        graph.targets["compiler-posixc"]
            .genmodule_linklibs
            .as_ref()
            .unwrap()
            .enabled
    );
    assert!(
        graph.targets["compiler-stdc"]
            .genmodule_linklibs
            .as_ref()
            .unwrap()
            .enabled
    );
    assert!(graph.targets["linklibs-pthread"].canonical_linklib_output);
}

#[test]
fn the_default_link_set_binds_archives_and_promotes_canonical_names() {
    let root = root();
    let dirs = DirVars::load(&root);
    let context = TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        family: Some("x86_64".to_owned()),
        variant: Some(String::new()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some("hard".to_owned()),
        ..TargetContext::default()
    };
    let mut graph = DependencyGraph::new();
    for relative in ["compiler/alib/mmakefile.src", "rom/dos/mmakefile.src"] {
        let parsed =
            parse_mmakefile_with_dirs_and_context(&root.join(relative), &root, &dirs, &context)
                .unwrap();
        for target in parsed.targets {
            graph.add_target(target);
        }
    }

    let set = crate::default_link_set::DefaultLinkSet {
        items: vec![
            crate::default_link_set::DefaultLinkItem {
                name: "amiga".to_owned(),
                require_absent: Vec::new(),
                require_present: Vec::new(),
            },
            crate::default_link_set::DefaultLinkItem {
                name: "dos".to_owned(),
                require_absent: Vec::new(),
                require_present: Vec::new(),
            },
            crate::default_link_set::DefaultLinkItem {
                name: "nothing-builds-this".to_owned(),
                require_absent: vec!["nosysbase".to_owned()],
                require_present: Vec::new(),
            },
        ],
    };
    let unresolved = graph.resolve_default_link_set(&set);

    // %build_linklib libname=amiga must publish libamiga.a. Nothing in the
    // mmakefile tree links -lamiga, so only the spec makes it canonical.
    assert!(
        graph.targets["linklibs-amiga"].canonical_linklib_output,
        "the spec is linklibs-amiga's only consumer"
    );
    let bound: Vec<(&str, &str)> = graph
        .default_link_set
        .iter()
        .map(|item| (item.name.as_str(), item.archive.as_str()))
        .collect();
    assert_eq!(
        bound,
        [("amiga", "linklibs-amiga"), ("dos", "kernel-dos-linklib")],
        "a module publishes its client archive as a separate target"
    );
    assert_eq!(unresolved.len(), 1, "{unresolved:?}");
    assert!(unresolved[0].contains("libnothing-builds-this.a"));
}

#[test]
fn private_linklib_requires_the_exact_consumer_search_directory() {
    let root = root();
    let dirs = DirVars::load(&root);
    let parsed = parse_mmakefile_with_dirs_and_context(
        &root.join("workbench/libs/z/mmakefile.src"),
        &root,
        &dirs,
        &TargetContext {
            cpu: Some("x86_64".to_owned()),
            platform: Some("pc".to_owned()),
            family: Some(String::new()),
            variant: Some(String::new()),
            toolchain: Some("llvm".to_owned()),
            cpu32: Some("i386".to_owned()),
            use_mmu: Some("1".to_owned()),
            float_abi: Some(String::new()),
            ..TargetContext::default()
        },
    )
    .unwrap();

    let mut provider = parsed
        .targets
        .iter()
        .find(|target| target.mmake_name == "linklibs-z-static")
        .expect("ordinary linklib")
        .clone();
    provider.mmake_name = "private-gallium-provider".to_owned();
    provider.target_name = "gallium_i915".to_owned();
    provider.canonical_linklib_output = false;
    provider.canonical_linklib_eligible = false;
    provider.linklib_output_dir = Some("${AROS_BUILD_DIR}/gen/lib/mesa20.0.8".to_owned());
    provider.use_libs.clear();
    provider.link_libs.clear();
    provider.link_options.clear();
    let mut other_provider = provider.clone();
    other_provider.mmake_name = "other-private-gallium-provider".to_owned();
    other_provider.linklib_output_dir = Some("${AROS_BUILD_DIR}/gen/lib/other-mesa".to_owned());

    let mut matching = parsed
        .targets
        .iter()
        .find(|target| target.mmake_name == "workbench-libs-z-minigzip")
        .expect("sourceful consumer")
        .clone();
    matching.mmake_name = "matching-private-consumer".to_owned();
    matching.use_libs.clear();
    matching.link_libs.clear();
    matching.link_options = vec![
        "-L${AROS_BUILD_DIR}/gen/lib/mesa20.0.8".to_owned(),
        "-lgallium_i915".to_owned(),
    ];

    let mut mismatched = matching.clone();
    mismatched.mmake_name = "mismatched-private-consumer".to_owned();
    mismatched.link_options = vec![
        "-L${AROS_BUILD_DIR}/gen/lib/mesa20.0.8/subdir".to_owned(),
        "-lgallium_i915".to_owned(),
    ];

    let mut graph = DependencyGraph::new();
    graph.add_target(provider);
    graph.add_target(other_provider);
    graph.add_target(matching);
    graph.add_target(mismatched);

    let unresolved = graph.resolve_use_libs();
    assert_eq!(unresolved.len(), 1, "{unresolved:#?}");
    assert!(
            unresolved[0].contains(
                "mismatched-private-consumer link option -lgallium_i915 has no public or matching private archive"
            ),
            "{unresolved:#?}"
        );
    assert_eq!(
        graph.targets["matching-private-consumer"].link_options,
        ["-L${AROS_BUILD_DIR}/gen/lib/mesa20.0.8", "-lgallium_i915"]
    );
    assert_eq!(
        graph.targets["mismatched-private-consumer"].link_options,
        ["-L${AROS_BUILD_DIR}/gen/lib/mesa20.0.8/subdir"]
    );
    assert!(graph.meta_targets["matching-private-consumer"].contains("private-gallium-provider"));
    assert!(
        !graph.meta_targets["matching-private-consumer"].contains("other-private-gallium-provider")
    );
    assert!(
        graph
            .meta_targets
            .get("mismatched-private-consumer")
            .is_none_or(HashSet::is_empty)
    );
    assert!(!graph.targets["private-gallium-provider"].canonical_linklib_output);
    assert!(!graph.targets["other-private-gallium-provider"].canonical_linklib_output);
}

#[test]
fn zlib_sources_and_transformed_header_have_direct_fetch_edges() {
    let root = root();
    let dirs = DirVars::load(&root);
    let parsed = parse_mmakefile_with_dirs_and_context(
        &root.join("workbench/libs/z/mmakefile.src"),
        &root,
        &dirs,
        &TargetContext {
            cpu: Some("x86_64".to_owned()),
            platform: Some("pc".to_owned()),
            family: Some(String::new()),
            variant: Some(String::new()),
            toolchain: Some("llvm".to_owned()),
            cpu32: Some("i386".to_owned()),
            use_mmu: Some("1".to_owned()),
            float_abi: Some(String::new()),
            ..TargetContext::default()
        },
    )
    .unwrap();

    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        graph.add_target(target);
    }
    graph.add_fetches(parsed.fetches);
    graph.add_copy_includes(parsed.copy_includes);
    graph.add_header_transforms(parsed.header_transforms);
    graph.resolve_header_inventory_fetches(None);
    assert_eq!(graph.source_inventory_fetches, ["zlib-fetch"]);

    let materialized = tempfile::tempdir().unwrap();
    let relative_source = graph.copy_includes[0]
        .source_dir
        .strip_prefix("${AROS_PORTS_DIR}/")
        .unwrap();
    std::fs::create_dir_all(materialized.path().join(relative_source)).unwrap();
    graph.source_inventory_fetches.clear();
    graph.resolve_header_inventory_fetches(Some(materialized.path()));
    assert!(graph.source_inventory_fetches.is_empty());
    assert!(graph.resolve_port_source_fetches().is_empty());
    for target in [
        "workbench-libs-z",
        "linklibs-z-static",
        "linklibs-z-nogzip-static",
        "workbench-libs-z-minigzip",
    ] {
        assert!(
            graph.meta_targets[target].contains("zlib-fetch"),
            "{target}"
        );
    }

    assert!(graph.resolve_header_transforms().is_empty());
    assert_eq!(graph.header_transforms.len(), 6);
    for name in ["ioapi.h", "unzip.h", "zip.h", "crypt.h", "ints.h"] {
        let header = graph
            .header_transforms
            .iter()
            .find(|h| h.output == format!("${{AROS_SDK_INCLUDE_DIR}}/minizip/{name}"))
            .unwrap();
        assert!(header.copy_only);
        assert_eq!(header.name, "workbench-libs-minizip-includes-copy");
        assert_eq!(
            header.input,
            format!("${{AROS_PORTS_DIR}}/zlib/zlib/contrib/minizip/{name}")
        );
        assert_eq!(header.dependencies, ["zlib-fetch"]);
    }
    let transform = graph
        .header_transforms
        .iter()
        .find(|h| h.name == "workbench-libs-z-geninc")
        .unwrap();
    assert_eq!(transform.dependencies, ["zlib-fetch"]);
    assert_eq!(
        transform.consumers,
        [
            "linklibs-minizip-static",
            "linklibs-z-nogzip-static",
            "linklibs-z-static",
            "workbench-libs-z",
            "workbench-libs-z-linklib",
            "workbench-libs-z-minigzip",
        ]
    );
}

#[test]
fn atheros_hal_header_has_direct_provider_and_device_edges() {
    let root = root();
    let dirs = DirVars::load(&root);
    let context = TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        family: Some(String::new()),
        variant: Some(String::new()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        ..TargetContext::default()
    };
    let mut graph = DependencyGraph::new();
    for relative in [
        "workbench/devs/networks/atheros5000/hal/mmakefile.src",
        "workbench/devs/networks/atheros5000/mmakefile.src",
    ] {
        let parsed =
            parse_mmakefile_with_dirs_and_context(&root.join(relative), &root, &dirs, &context)
                .unwrap();
        for target in parsed.targets {
            graph.add_target(target);
        }
        for rule in parsed.meta_rules {
            graph.add_meta_rule(rule);
        }
        graph.add_define_headers(parsed.define_headers);
    }

    let unresolved = graph.resolve_use_libs();
    assert!(unresolved.is_empty(), "{unresolved:#?}");
    assert_eq!(
        graph.targets["workbench-devs-networks-atheros5000"].link_libs,
        ["workbench-devs-networks-atheros5000-hal"]
    );
    let unresolved = graph.resolve_define_headers();
    assert!(unresolved.is_empty(), "{unresolved:#?}");
    assert_eq!(graph.define_headers.len(), 1);
    assert_eq!(
        graph.define_headers[0].consumers,
        [
            "workbench-devs-networks-atheros5000",
            "workbench-devs-networks-atheros5000-hal",
        ]
    );
    for consumer in [
        "workbench-devs-networks-atheros5000",
        "workbench-devs-networks-atheros5000-hal",
    ] {
        assert!(
            graph.meta_targets[consumer].contains("workbench-devs-networks-atheros5000-hal-opts")
        );
    }
}

#[test]
fn define_header_program_group_consumers_expand_to_compile_members() {
    let root = root();
    let dirs = DirVars::load(&root);
    let context = TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        family: Some(String::new()),
        variant: Some(String::new()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        ..TargetContext::default()
    };
    let hal = parse_mmakefile_with_dirs_and_context(
        &root.join("workbench/devs/networks/atheros5000/hal/mmakefile.src"),
        &root,
        &dirs,
        &context,
    )
    .unwrap();
    let mut programs = parse_mmakefile_with_dirs_and_context(
        &root.join("tools/dtdesc/mmakefile.src"),
        &root,
        &dirs,
        &context,
    )
    .unwrap()
    .targets
    .into_iter()
    .find(|target| target.mmake_name == "tools-dtdesc")
    .expect("dtdesc program group");
    assert_eq!(programs.module_type, ModuleType::ProgramGroup);
    programs.link_libs = vec!["workbench-devs-networks-atheros5000-hal".to_owned()];

    let mut graph = DependencyGraph::new();
    for target in hal.targets {
        graph.add_target(target);
    }
    graph.add_define_headers(hal.define_headers);
    graph.add_target(programs);

    let unresolved = graph.resolve_define_headers();
    assert!(unresolved.is_empty(), "{unresolved:#?}");
    assert_eq!(
        graph.define_headers[0].consumers,
        [
            "tools-dtdesc-createdtdesc",
            "tools-dtdesc-examinedtdesc",
            "workbench-devs-networks-atheros5000-hal",
        ]
    );
    assert!(!graph.meta_targets.contains_key("tools-dtdesc"));
    for member in ["tools-dtdesc-createdtdesc", "tools-dtdesc-examinedtdesc"] {
        assert!(
            graph.meta_targets[member].contains("workbench-devs-networks-atheros5000-hal-opts")
        );
    }
}

#[test]
fn genmodule_only_library_mmake_id_is_still_a_compile_target() {
    let root = root();
    let dirs = DirVars::load(&root);
    let target = parse_mmakefile_with_dirs(
        &root.join("workbench/libs/version/mmakefile.src"),
        &root,
        &dirs,
    )
    .unwrap()
    .targets
    .into_iter()
    .find(|target| target.mmake_name == "workbench-libs-version")
    .expect("version genmodule-only library");
    assert_eq!(target.module_type, ModuleType::Library);
    assert!(target.genmodule_only);
    assert_eq!(
        define_header_compile_targets(&target.mmake_name, &target),
        ["workbench-libs-version"]
    );
}

#[test]
fn non_library_module_with_same_name_does_not_publish_a_client_archive() {
    // Example: workbench/classes/datatypes/png (modname=png modtype=datatype,
    // a functionlist but no `options stubs`) and workbench/libs/png. genmodule
    // builds no libpng.a for the datatype, so `uselibs=png` names the library.
    let tree = TempTree::new();
    let datatype_dir = tree.0.join("workbench/classes/datatypes/png");
    let library_dir = tree.0.join("workbench/libs/png");
    let program_dir = tree.0.join("developer/debug/test/png");
    for directory in [&datatype_dir, &library_dir, &program_dir] {
        fs::create_dir_all(directory).unwrap();
    }
    fs::write(datatype_dir.join("pngclass.c"), "").unwrap();
    fs::write(
        datatype_dir.join("png.conf"),
        "##begin config\nbasename PNG\nrellib png\n##end config\n\
         ##begin functionlist\nLONG PNG_CheckSig(CONST_STRPTR name) (A0)\n\
         ##end functionlist\n",
    )
    .unwrap();
    fs::write(
        datatype_dir.join("mmakefile.src"),
        "%build_module mmake=workbench-datatypes-png modname=png modtype=datatype \
         files=pngclass\n",
    )
    .unwrap();
    fs::write(library_dir.join("png.c"), "").unwrap();
    fs::write(
        library_dir.join("png.conf"),
        "##begin config\nbasename Png\noptions rellinklib\n##end config\n",
    )
    .unwrap();
    fs::write(
        library_dir.join("mmakefile.src"),
        "%build_module mmake=workbench-libs-png modname=png modtype=library \
         files=png linklibname=png\n",
    )
    .unwrap();
    fs::write(program_dir.join("pngtest.c"), "").unwrap();
    fs::write(
        program_dir.join("mmakefile.src"),
        "%build_prog mmake=test-png progname=pngtest files=pngtest uselibs=\"png\"\n",
    )
    .unwrap();

    let dirs = DirVars::load(&tree.0);
    let mut graph = DependencyGraph::new();
    for relative in [
        "workbench/classes/datatypes/png/mmakefile.src",
        "workbench/libs/png/mmakefile.src",
        "developer/debug/test/png/mmakefile.src",
    ] {
        let parsed = parse_mmakefile_with_dirs(&tree.0.join(relative), &tree.0, &dirs).unwrap();
        for target in parsed.targets {
            graph.add_target(target);
        }
    }

    let unresolved = graph.resolve_use_libs();
    assert!(unresolved.is_empty(), "{unresolved:#?}");
    assert!(
        graph.targets["workbench-datatypes-png"]
            .genmodule_linklibs
            .is_none()
    );
    assert_eq!(
        graph.targets["test-png"].link_libs,
        ["workbench-libs-png-linklib"]
    );
    assert_eq!(
        graph.targets["workbench-datatypes-png"].link_libs,
        ["workbench-libs-png-linklib-rel"]
    );
}

#[test]
fn consumer_rellib_links_only_the_relative_provider() {
    let tree = TempTree::new();
    let datatype_dir = tree.0.join("workbench/classes/datatypes");
    let png_provider_dir = tree.0.join("workbench/libs/png");
    let plain_provider_dir = tree.0.join("workbench/libs/plain");
    for directory in [&datatype_dir, &png_provider_dir, &plain_provider_dir] {
        fs::create_dir_all(directory).unwrap();
    }

    fs::write(datatype_dir.join("pngclass.c"), "").unwrap();
    fs::write(datatype_dir.join("plainclass.c"), "").unwrap();
    fs::write(
        datatype_dir.join("pngdt.conf"),
        "##begin config\nbasename PNGDT\n##end config\n",
    )
    .unwrap();
    fs::write(
        datatype_dir.join("pngdt.override"),
        "##begin config\nrellib png\n##end config\n",
    )
    .unwrap();
    fs::write(
        datatype_dir.join("plain.conf"),
        "##begin config\nbasename PLAINDT\nrellib plain\n##end config\n",
    )
    .unwrap();
    fs::write(
        datatype_dir.join("mmakefile.src"),
        "%build_module mmake=png-consumer modname=png modtype=datatype \
         conffile=pngdt.conf confoverride=pngdt.override files=pngclass\n\
         %build_module mmake=plain-consumer modname=plain modtype=datatype \
         conffile=plain.conf files=plainclass\n",
    )
    .unwrap();

    fs::write(png_provider_dir.join("png.c"), "").unwrap();
    fs::write(
        png_provider_dir.join("png.conf"),
        "##begin config\nbasename Png\noptions rellinklib\n##end config\n",
    )
    .unwrap();
    fs::write(
        png_provider_dir.join("mmakefile.src"),
        "%build_module mmake=workbench-libs-png modname=png modtype=library files=png\n",
    )
    .unwrap();

    fs::write(plain_provider_dir.join("plain.c"), "").unwrap();
    fs::write(
        plain_provider_dir.join("plain.conf"),
        "##begin config\nbasename Plain\n##end config\n",
    )
    .unwrap();
    fs::write(
        plain_provider_dir.join("mmakefile.src"),
        "%build_module mmake=workbench-libs-plain modname=plain modtype=library files=plain\n",
    )
    .unwrap();

    let dirs = DirVars::load(&tree.0);
    let mut graph = DependencyGraph::new();
    for relative in [
        "workbench/classes/datatypes/mmakefile.src",
        "workbench/libs/png/mmakefile.src",
        "workbench/libs/plain/mmakefile.src",
    ] {
        let parsed = parse_mmakefile_with_dirs(&tree.0.join(relative), &tree.0, &dirs).unwrap();
        for target in parsed.targets {
            graph.add_target(target);
        }
    }

    let unresolved = graph.resolve_use_libs();
    assert_eq!(unresolved.len(), 1, "{unresolved:#?}");
    assert!(
        unresolved[0].contains("plain-consumer uselibs=plain_rel has no link library"),
        "{unresolved:#?}"
    );
    assert_eq!(
        graph.targets["png-consumer"].config_relative_libraries,
        ["png"]
    );
    assert!(graph.targets["png-consumer"].genmodule_linklibs.is_none());
    assert_eq!(
        graph.targets["png-consumer"].link_libs,
        ["workbench-libs-png-linklib-rel"]
    );
    assert!(graph.targets["plain-consumer"].genmodule_linklibs.is_none());
    assert!(graph.targets["plain-consumer"].link_libs.is_empty());

    let cmake = crate::generate_cmake(&graph);
    let png_block = cmake
        .split("MMAKE_ID png-consumer\n")
        .nth(1)
        .expect("generated PNG datatype")
        .split(")\n")
        .next()
        .unwrap();
    assert!(
        png_block.contains("LIBS \"workbench-libs-png-linklib-rel\""),
        "{png_block}"
    );
    assert!(
        !png_block.contains("LIBS \"workbench-libs-png-linklib\""),
        "{png_block}"
    );
    let plain_block = cmake
        .split("MMAKE_ID plain-consumer\n")
        .nth(1)
        .expect("generated plain datatype")
        .split(")\n")
        .next()
        .unwrap();
    assert!(!plain_block.contains("LIBS "), "{plain_block}");
}

#[test]
fn define_header_without_a_concrete_provider_stays_unresolved() {
    let mut graph = DependencyGraph::new();
    graph.add_define_headers(vec![DefineHeaderDecl {
        owner: "example-options".to_owned(),
        file: "example/options.mk".to_owned(),
        line: 7,
        output: "${AROS_BUILD_DIR}/example/options.h".to_owned(),
        definitions: vec!["EXAMPLE 1".to_owned()],
        dependencies: vec!["${AROS_SOURCE_DIR}/example/options.mk".to_owned()],
        provider: "missing-provider".to_owned(),
        consumers: Vec::new(),
    }]);

    let unresolved = graph.resolve_define_headers();
    assert_eq!(
        unresolved,
        ["example/options.mk:7: example-options provider missing-provider has no concrete target"]
    );
    assert!(graph.meta_targets.is_empty());
    assert!(graph.define_headers[0].consumers.is_empty());
}

#[test]
fn a_meta_cycle_becomes_one_shared_external_dependency_closure() {
    let mut graph = DependencyGraph::new();
    graph.add_meta_rule(MetaTargetRule {
        name: "a".to_owned(),
        dependencies: vec!["b".to_owned(), "x".to_owned()],
    });
    graph.add_meta_rule(MetaTargetRule {
        name: "b".to_owned(),
        dependencies: vec!["a".to_owned(), "y".to_owned()],
    });

    let reports = graph.flatten_meta_cycles().unwrap();
    assert_eq!(reports.len(), 1);
    let expected: HashSet<String> = ["x", "y"].into_iter().map(str::to_owned).collect();
    assert_eq!(graph.meta_targets["a"], expected);
    assert_eq!(graph.meta_targets["b"], expected);
}

#[test]
fn an_alias_in_a_cycle_still_builds_the_products_of_the_cycle() {
    // The shape of workbench/classes/zune/nlist: the group names a class that
    // names the group.
    let mut graph = DependencyGraph::new();
    for (name, dependencies) in [("group", ["class", "x"]), ("class", ["group", "y"])] {
        graph.add_meta_rule(MetaTargetRule {
            name: name.to_owned(),
            dependencies: dependencies.map(str::to_owned).to_vec(),
        });
    }
    let icons = crate::icons::IconTarget {
        mmake: "class".to_owned(),
        directory: "workbench/class".to_owned(),
    };
    graph.icon_targets.insert("class".to_owned(), icons);

    assert_eq!(graph.flatten_meta_cycles().unwrap().len(), 1);
    let set = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    let expected: [HashSet<String>; 2] = [set(&["class", "x", "y"]), set(&["x", "y"])];
    assert_eq!(graph.meta_targets["group"], expected[0]);
    assert_eq!(graph.meta_targets["class"], expected[1]);
}

#[test]
fn an_acyclic_meta_graph_is_unchanged() {
    let mut graph = DependencyGraph::new();
    graph.add_meta_rule(MetaTargetRule {
        name: "a".to_owned(),
        dependencies: vec!["b".to_owned()],
    });
    graph.add_meta_rule(MetaTargetRule {
        name: "b".to_owned(),
        dependencies: vec!["leaf".to_owned()],
    });
    let before = graph.meta_targets.clone();
    assert!(graph.flatten_meta_cycles().unwrap().is_empty());
    assert_eq!(graph.meta_targets, before);
}

#[test]
fn a_meta_self_loop_is_removed_without_losing_other_dependencies() {
    let mut graph = DependencyGraph::new();
    graph.add_meta_rule(MetaTargetRule {
        name: "test".to_owned(),
        dependencies: vec!["test".to_owned(), "test-leaf".to_owned()],
    });

    let reports = graph.flatten_meta_cycles().unwrap();
    assert_eq!(reports.len(), 1);
    assert_eq!(
        graph.meta_targets["test"],
        std::iter::once("test-leaf".to_owned()).collect()
    );
}

fn cyclic_directory_copy_graph() -> DependencyGraph {
    let mut graph = DependencyGraph::new();
    graph.add_meta_rule(MetaTargetRule {
        name: "includes".into(),
        dependencies: vec!["public-copy".into()],
    });
    graph.add_meta_rule(MetaTargetRule {
        name: "public-copy".into(),
        dependencies: vec!["includes".into(), "source-fetch".into()],
    });
    assert!(
        graph
            .add_copy_directories(vec![CopyDirectoryDecl {
                name: "public-copy".into(),
                source: "${AROS_SOURCE_DIR}/public/include".into(),
                destination: "${AROS_SDK_INCLUDE_DIR}".into(),
                file: "public/mmakefile.src".into(),
                line: 9,
                dependencies: vec!["source-fetch".into()],
                files: Vec::new(),
                exclude_files: Vec::new(),
            }])
            .is_empty()
    );
    graph
}

#[test]
fn a_cyclic_directory_copy_keeps_its_body_and_all_public_entrypoints() {
    let mut graph = cyclic_directory_copy_graph();
    let original = graph.copy_directories[0].clone();
    let reports = graph.flatten_meta_cycles().unwrap();
    let action = graph.copy_directories[0].name.clone();
    assert!(action.starts_with("aros-meta-copy-action-"));
    assert_ne!(action, original.name);
    assert_eq!(graph.copy_directories[0].source, original.source);
    assert_eq!(graph.copy_directories[0].destination, original.destination);
    assert_eq!(graph.copy_directories[0].file, original.file);
    assert_eq!(graph.copy_directories[0].line, original.line);
    assert_eq!(
        graph.copy_directories[0].dependencies,
        original.dependencies
    );
    let expected = HashSet::from([action.clone(), "source-fetch".into()]);
    assert_eq!(graph.meta_targets["includes"], expected);
    assert_eq!(graph.meta_targets["public-copy"], expected);
    assert_eq!(
        graph.meta_targets[&action],
        HashSet::from(["source-fetch".into()])
    );
    assert!(
        reports
            .iter()
            .any(|line| line.contains("preserved recursive copy action public-copy"))
    );
    assert!(graph.flatten_meta_cycles().unwrap().is_empty());
    assert_eq!(graph.copy_directories[0].name, action);
}

#[test]
fn cyclic_copy_lifting_rejects_an_occupied_internal_name() {
    let mut graph = cyclic_directory_copy_graph();
    let action = format!(
        "aros-meta-copy-action-{}",
        aros_common::sha256_bytes(b"public-copy")
    );
    graph.add_meta_rule(MetaTargetRule {
        name: action.clone(),
        dependencies: Vec::new(),
    });
    let error = graph.flatten_meta_cycles().unwrap_err().to_string();
    assert!(error.contains("occupied internal endpoint"), "{error}");
    assert!(error.contains(&action), "{error}");
    assert_eq!(graph.copy_directories[0].name, "public-copy");
}

#[test]
fn cyclic_copy_lifting_cannot_drop_an_action_prerequisite() {
    let mut graph = cyclic_directory_copy_graph();
    graph.copy_directories[0]
        .dependencies
        .push("includes".into());
    let error = graph.flatten_meta_cycles().unwrap_err().to_string();
    assert!(error.contains("action prerequisite includes"), "{error}");
    assert!(error.contains("public/mmakefile.src:9"), "{error}");
    assert_eq!(graph.copy_directories[0].name, "public-copy");
}

#[test]
fn cyclic_copy_lifting_cannot_satisfy_a_missing_source_prerequisite() {
    let mut graph = cyclic_directory_copy_graph();
    let action = super::private_meta_copy_action("public-copy");
    graph.add_meta_rule(MetaTargetRule {
        name: "other-request".into(),
        dependencies: vec![action.clone()],
    });
    assert!(!graph.meta_targets.contains_key(&action));
    let error = graph.flatten_meta_cycles().unwrap_err().to_string();
    assert!(error.contains("occupied internal endpoint"), "{error}");
    assert_eq!(graph.copy_directories[0].name, "public-copy");
}

#[test]
fn cyclic_copy_lifting_reserves_even_an_explicit_edge_without_a_meta_key() {
    let mut graph = cyclic_directory_copy_graph();
    let action = super::private_meta_copy_action("public-copy");
    graph
        .explicit_meta_edges
        .insert(("other-request".into(), action));
    let error = graph.flatten_meta_cycles().unwrap_err().to_string();
    assert!(error.contains("occupied internal endpoint"), "{error}");
    assert_eq!(graph.copy_directories[0].name, "public-copy");
}

#[test]
fn acyclic_directory_copy_keeps_its_original_execution_identity() {
    let mut graph = cyclic_directory_copy_graph();
    graph
        .meta_targets
        .get_mut("public-copy")
        .unwrap()
        .remove("includes");
    let before = graph.copy_directories.clone();
    assert!(graph.flatten_meta_cycles().unwrap().is_empty());
    assert_eq!(graph.copy_directories, before);
}

fn normalized_nonvirtual_copy_graph() -> DependencyGraph {
    let mut graph = cyclic_directory_copy_graph();
    graph.make_meta_providers.insert("public-copy".into());
    graph.add_meta_rule(MetaTargetRule {
        name: "source-fetch".into(),
        dependencies: Vec::new(),
    });
    graph.flatten_meta_cycles().unwrap();
    graph
}

#[test]
fn normalized_copy_keeps_its_nonvirtual_source_provider_proof() {
    let mut graph = normalized_nonvirtual_copy_graph();
    let action = super::private_meta_copy_action("public-copy");
    let context = TargetContext::default();
    let roots = vec!["public-copy".into()];
    let selected = graph
        .selected_dependency_closure(&roots, &context, &[])
        .unwrap();
    assert!(selected.contains(&action));
    assert!(selected.contains("source-fetch"));
    assert!(graph.make_meta_providers.contains("public-copy"));
    assert!(graph.writefiles_has_other_producer("public-copy"));
    let audit = graph.audit_native_dependency_graph(&roots, &context, &[]);
    assert!(audit.unproven_make_providers.is_empty(), "{audit:?}");
    graph.retain_native_selection(&selected, &context).unwrap();
    assert_eq!(
        graph
            .selected_dependency_closure(&roots, &context, &[])
            .unwrap(),
        selected
    );
}

#[test]
fn normalized_copy_without_its_body_is_still_an_unproven_provider() {
    let mut graph = normalized_nonvirtual_copy_graph();
    graph.copy_directories.clear();
    let error = graph
        .selected_dependency_closure(&["public-copy".into()], &TargetContext::default(), &[])
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("nonvirtual Make provider public-copy")
    );
    assert!(!graph.writefiles_has_other_producer("public-copy"));
}

#[test]
fn normalized_copy_without_its_action_edge_is_still_an_unproven_provider() {
    let mut graph = normalized_nonvirtual_copy_graph();
    let action = super::private_meta_copy_action("public-copy");
    assert!(
        graph
            .meta_targets
            .get_mut("public-copy")
            .unwrap()
            .remove(&action)
    );
    let error = graph
        .selected_dependency_closure(&["public-copy".into()], &TargetContext::default(), &[])
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("nonvirtual Make provider public-copy")
    );
}

#[test]
fn private_looking_copy_name_cannot_prove_an_arbitrary_make_alias() {
    let mut graph = cyclic_directory_copy_graph();
    let action = super::private_meta_copy_action("public-copy");
    graph.copy_directories[0].name.clone_from(&action);
    graph.make_meta_providers.insert("public-copy".into());
    graph
        .meta_targets
        .get_mut("public-copy")
        .unwrap()
        .insert(action);
    let error = graph
        .selected_dependency_closure(&["public-copy".into()], &TargetContext::default(), &[])
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("nonvirtual Make provider public-copy")
    );
    assert!(!graph.writefiles_has_other_producer("public-copy"));
}

#[test]
fn port_sources_depend_directly_on_the_longest_fetch_destination_owner() {
    let root = root();
    let dirs = DirVars::load(&root);
    let target = TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        family: Some(String::new()),
        variant: Some(String::new()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        ..TargetContext::default()
    };
    let parsed = parse_mmakefile_with_dirs_and_context(
        &root.join("workbench/libs/png/mmakefile.src"),
        &root,
        &dirs,
        &target,
    )
    .unwrap();

    let mut graph = DependencyGraph::new();
    for target in parsed.targets.clone() {
        graph.add_target(target);
    }
    graph.add_fetches(parsed.fetches.clone());
    assert!(graph.resolve_port_source_fetches().is_empty());
    assert!(graph.meta_targets["workbench-libs-png"].contains("libpng-fetch"));
    assert!(graph.meta_targets["linklibs-png-nostdio"].contains("libpng-fetch"));

    let mut consumer = parsed
        .targets
        .into_iter()
        .find(|target| target.mmake_name == "workbench-libs-png")
        .unwrap();
    consumer.mmake_name = "synthetic-consumer".to_owned();
    consumer.source_files = vec![
        "${AROS_PORTS_DIR}/libpng/version/source".to_owned(),
        "${AROS_PORTS_DIR}/ownerless/source".to_owned(),
    ];
    consumer.cxx_source_files.clear();
    consumer.objc_source_files.clear();
    consumer.asm_source_files.clear();
    consumer.include_dirs = vec![
        "${AROS_PORTS_DIR}/libpng/include".to_owned(),
        "${AROS_PORTS_DIR}/include-ownerless".to_owned(),
    ];

    let template = parsed.fetches.into_iter().next().unwrap();
    let mut broad = template.clone();
    broad.name = "libpng-broad-fetch".to_owned();
    broad.destination = "${AROS_PORTS_DIR}/libpng".to_owned();
    let mut narrow = template;
    narrow.name = "libpng-narrow-fetch".to_owned();
    narrow.destination = "${AROS_PORTS_DIR}/libpng/version".to_owned();

    let mut graph = DependencyGraph::new();
    graph.add_target(consumer);
    graph.add_fetches(vec![broad, narrow]);
    assert_eq!(
        graph.resolve_port_source_fetches(),
        [
            "synthetic-consumer|${AROS_PORTS_DIR}/include-ownerless",
            "synthetic-consumer|${AROS_PORTS_DIR}/ownerless/source"
        ]
    );
    assert_eq!(
        graph.meta_targets["synthetic-consumer"],
        ["libpng-broad-fetch", "libpng-narrow-fetch"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    );
}

#[test]
fn wider_cpus_accept_their_32_bit_compatible_candidates() {
    for (ctx_cpu, cand_cpu) in [("x86_64", "i386"), ("aarch64", "arm"), ("riscv64", "riscv")] {
        let candidate = (cand_cpu.to_owned(), "pc".to_owned());
        let context = (ctx_cpu.to_owned(), "pc".to_owned());
        assert!(arch_compatible(Some(&candidate), Some(&context)));
        assert!(!arch_compatible(Some(&context), Some(&candidate)));
    }
}

#[test]
fn a_unique_foreign_package_candidate_is_rejected() {
    let mut graph = package_graph(
        "arch/all-linux/hidd/linuxinput/mmakefile.src",
        "arch/x86_64-pc/boot/mmakefile.src",
        "hidd",
        "linuxinput",
    );
    let unresolved = graph.resolve_packages();
    assert_eq!(unresolved.len(), 1, "{unresolved:#?}");
    assert!(unresolved[0].contains("no target for this architecture"));
    assert!(graph.packages[0].resolved.is_empty());
}

#[test]
fn a_unique_compatible_32_bit_candidate_is_accepted() {
    let mut graph = package_graph(
        "arch/i386-pc/drivers/serial.hidd/mmakefile.src",
        "arch/x86_64-pc/boot/mmakefile.src",
        "hidd",
        "serial",
    );
    let unresolved = graph.resolve_packages();
    assert!(unresolved.is_empty(), "{unresolved:#?}");
    assert_eq!(
        graph.packages[0].resolved[0].target,
        "kernel-pc-i386-serial"
    );
}

#[test]
fn one_explicit_foreign_package_candidate_is_accepted() {
    let mut graph = package_graph(
        "arch/all-linux/hidd/linuxinput/mmakefile.src",
        "arch/x86_64-pc/boot/mmakefile.src",
        "hidd",
        "linuxinput",
    );
    graph.add_meta_rule(MetaTargetRule {
        name: "test-package".to_owned(),
        dependencies: vec!["kernel-hidd-linuxinput-kobj".to_owned()],
    });
    let unresolved = graph.resolve_packages();
    assert!(unresolved.is_empty(), "{unresolved:#?}");
    assert_eq!(
        graph.packages[0].resolved[0].target,
        "kernel-hidd-linuxinput"
    );
}

#[test]
fn multiple_explicit_candidates_are_still_architecture_filtered() {
    let mut graph = package_graph(
        "arch/i386-pc/drivers/serial.hidd/mmakefile.src",
        "arch/x86_64-pc/boot/mmakefile.src",
        "hidd",
        "serial",
    );
    let root = root();
    let dirs = DirVars::load(&root);
    let parsed = parse_mmakefile_with_dirs(
        &root.join("arch/m68k-amiga/hidd/serial/mmakefile.src"),
        &root,
        &dirs,
    )
    .unwrap();
    for target in parsed.targets {
        graph.add_target(target);
    }
    graph.add_meta_rule(MetaTargetRule {
        name: "test-package".to_owned(),
        dependencies: vec![
            "kernel-pc-i386-serial-kobj".to_owned(),
            "amiga-m68k-hidd-serial-kobj".to_owned(),
        ],
    });

    let unresolved = graph.resolve_packages();
    assert!(unresolved.is_empty(), "{unresolved:#?}");
    assert_eq!(
        graph.packages[0].resolved[0].target,
        "kernel-pc-i386-serial"
    );
}

#[test]
fn package_targets_and_runtime_names_stay_aligned() {
    let root = root();
    let dirs = DirVars::load(&root);
    let mut graph = DependencyGraph::new();
    for relative in [
        "rom/filesys/ram/mmakefile.src",
        "rom/log/serial/mmakefile.src",
        "rom/usb/classes/bootkeyboard/mmakefile.src",
        "rom/usb/classes/hid/mmakefile.src",
        "workbench/devs/USB/classes/HID/mmakefile.src",
    ] {
        let parsed = parse_mmakefile_with_dirs(&root.join(relative), &root, &dirs).unwrap();
        for target in parsed.targets {
            graph.add_target(target);
        }
    }
    graph.add_packages(vec![PackageDecl {
        file: "rom/test/mmakefile.src".to_owned(),
        mmake: "test-package".to_owned(),
        output: "${AROS_BOOT_DIR}/test.pkg".to_owned(),
        members: vec![
            ("handler".to_owned(), "ram".to_owned()),
            ("logger".to_owned(), "serial".to_owned()),
            ("class".to_owned(), "USB/bootkeyboard".to_owned()),
            ("class".to_owned(), "USB/hid".to_owned()),
            ("handler".to_owned(), "missing".to_owned()),
            // `$^` removes this duplicate producer. Its whole pair must
            // disappear, not just the target side.
            ("handler".to_owned(), "ram".to_owned()),
        ],
        startup: None,
        uselibs: Vec::new(),
        is_kickstart: false,
        core: None,
        resolved: Vec::new(),
        arch: String::new(),
    }]);

    let unresolved = graph.resolve_packages();
    assert_eq!(unresolved.len(), 1, "{unresolved:#?}");
    assert!(unresolved[0].contains("handler=missing"));
    assert_eq!(
        graph.packages[0].resolved,
        vec![
            ResolvedPackageMember {
                target: "kernel-fs-ram".to_owned(),
                runtime_name: "ram-handler".to_owned(),
            },
            ResolvedPackageMember {
                target: "kernel-log-serial".to_owned(),
                runtime_name: "serial.logger".to_owned(),
            },
            ResolvedPackageMember {
                target: "kernel-usb-classes-bootkeyboard".to_owned(),
                runtime_name: "bootkeyboard.class".to_owned(),
            },
            ResolvedPackageMember {
                target: "kernel-usb-classes-hid".to_owned(),
                runtime_name: "hid.class".to_owned(),
            },
        ]
    );
}

#[test]
fn real_tree_packages_resolve_to_exact_runtime_files() {
    let root = root();
    let dirs = DirVars::load(&root);
    let target = TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        family: Some(String::new()),
        variant: Some(String::new()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        ..TargetContext::default()
    };
    let skip_dirs = ["build", "target", ".git"];
    let mut files: Vec<_> = WalkDir::new(&root)
        .into_iter()
        .filter_entry(|entry| {
            !entry.file_type().is_dir()
                || entry.depth() == 0
                || !skip_dirs
                    .iter()
                    .any(|dir| entry.file_name().to_string_lossy() == *dir)
        })
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.file_name() == "mmakefile.src")
        .map(walkdir::DirEntry::into_path)
        .collect();
    files.sort();

    let mut graph = DependencyGraph::new();
    let mut skipped_packages = Vec::new();
    for file in files {
        let parsed = parse_mmakefile_with_dirs_and_context(&file, &root, &dirs, &target).unwrap();
        skipped_packages.extend(parsed.skipped_packages);
        for target in parsed.targets {
            graph.add_target(target);
        }
        graph.add_packages(parsed.packages);
        for rule in parsed.meta_rules {
            graph.add_meta_rule(rule);
        }
    }

    let unresolved = graph.resolve_packages();
    assert_eq!(
        unresolved,
        vec![
            concat!(
                "arch/ppc-chrp/efika/boot/mmakefile.src: ",
                "kernel-package-chrp-ppc-usb class=USB/storage ",
                "(storage.class) has no target"
            )
            .to_owned()
        ]
    );

    let packages: Vec<_> = graph
        .packages
        .iter()
        .filter(|package| !package.is_kickstart)
        .collect();
    let kickstarts: Vec<_> = graph
        .packages
        .iter()
        .filter(|package| package.is_kickstart && package.core.is_none())
        .collect();
    // A board without a kernel loader links the kernel objects itself.
    for package in graph
        .packages
        .iter()
        .filter(|package| package.core.is_some())
    {
        assert!(
            package
                .resolved
                .iter()
                .any(|member| member.target == "kernel-kernel"),
            "{package:#?}"
        );
    }
    for owner in ["kernel-raspi-aarch64", "kernel-raspi-arm"] {
        let core = graph
            .packages
            .iter()
            .find(|package| package.mmake == owner && package.core.is_some())
            .unwrap_or_else(|| panic!("{owner} links no kernel"));
        let modules: Vec<_> = core
            .resolved
            .iter()
            .map(|member| member.target.as_str())
            .collect();
        assert_eq!(modules, ["kernel-kernel", "kernel-exec", "kernel-task"]);
    }
    // The port-series tree includes an extra board package. Upstream
    // currently has only the platform aliases in that directory.
    let p4 = root.join("arch/riscv-esp32p4/boot/mmakefile.src").is_file();
    // Its flash image is checked by a script of the recipe, which a link
    // alone would leave out.
    let rp2350 = root
        .join("arch/riscv-rp2350/kernel/mmakefile.src")
        .is_file();
    assert_eq!(
        rp2350,
        skipped_packages
            .iter()
            .any(|reason| reason.contains("kernel link of") && reason.contains("boot/core.elf"))
    );
    assert_eq!(
        skipped_packages.len(),
        2 + usize::from(p4) + usize::from(rp2350),
        "{skipped_packages:#?}"
    );
    assert!(
        skipped_packages
            .iter()
            .any(|reason| reason.contains("kernel-package-efika-arm")
                && reason.contains("PKD_HIDDS"))
    );
    assert!(
        skipped_packages
            .iter()
            .any(|reason| reason.contains("kernel-legacy-pc-i386")
                && reason.contains("LEGACY_RSRCS"))
    );
    assert_eq!(
        p4,
        skipped_packages
            .iter()
            .any(|reason| reason.contains("kernel-package-esp32p4-riscv")
                && reason.contains("output $(P4_BSP_PACKAGE)"))
    );
    let sbi = root.join("arch/riscv64-sbi/boot/mmakefile.src").is_file();
    assert_eq!(packages.len(), if sbi { 14 } else { 15 });
    assert_eq!(kickstarts.len(), 4);
    // The native PC profile gained a resident BFS handler in addition
    // to the existing userspace program. Check its producer independently.
    let resident_bfs = root.join("workbench/fs/bfs/bfs.conf").is_file();
    let mut bfs_members = 0;
    for package in &packages {
        for member in &package.resolved {
            if member.runtime_name == "bfs-handler" || member.target == "kernel-fs-bfs" {
                assert_eq!(package.mmake, "kernel-package-fs");
                assert_eq!(member.target, "kernel-fs-bfs");
                assert_eq!(member.runtime_name, "bfs-handler");
                bfs_members += 1;
            }
        }
    }
    assert_eq!(bfs_members, usize::from(resident_bfs));

    assert_eq!(
        packages
            .iter()
            .map(|package| package.resolved.len())
            .sum::<usize>(),
        packages
            .iter()
            .map(|package| package.members.len())
            .sum::<usize>()
            - unresolved.len(),
        "every declared member but the reported one has a runtime file"
    );
    if root.join("rom/hidds/dwspi/mmakefile.src").is_file() {
        let pkg = packages
            .iter()
            .find(|p| p.mmake == "kernel-package-raspi-aarch64")
            .unwrap();
        for name in [
            "bcm7271bt.resource",
            "spi.hidd",
            "spi-bcm2708.hidd",
            "dwi2c.hidd",
            "dwspi.hidd",
        ] {
            assert!(
                pkg.resolved.iter().any(|m| m.runtime_name == name),
                "{name}: {:?}",
                pkg.resolved
                    .iter()
                    .map(|m| &m.runtime_name)
                    .collect::<Vec<_>>()
            );
        }
    }
    for (package_name, expected_members) in [
        ("kernel-package-fs", &["pfs3-handler"][..]),
        ("kernel-package-raspi-aarch64", &["battclock.resource"][..]),
        (
            if sbi {
                "kernel-bsp-sbi-riscv64"
            } else {
                "kernel-bsp-opensbi-riscv64"
            },
            &["pfs3-handler", "security.library"][..],
        ),
        (
            "kernel-bsp-pc-x86_64",
            &["security.library", "pcivmd.hidd"][..],
        ),
    ] {
        let package = packages
            .iter()
            .find(|package| package.mmake == package_name)
            .unwrap();
        for expected in expected_members {
            assert!(
                package
                    .resolved
                    .iter()
                    .any(|member| member.runtime_name == *expected),
                "{package_name} must contain {expected}"
            );
        }
    }
    assert_eq!(
        kickstarts
            .iter()
            .map(|package| package.resolved.len())
            .sum::<usize>(),
        19
    );

    for package in &graph.packages {
        for member in &package.resolved {
            let target = &graph.targets[&member.target];
            assert_eq!(
                target_runtime_name(target).as_deref(),
                Some(member.runtime_name.as_str()),
                "{}: {}",
                package.mmake,
                member.target
            );
        }
    }
}

#[test]
fn selected_meta_cycles_keep_external_and_unknown_prerequisites() {
    let mut graph = DependencyGraph::new();
    let dynamic = "exec-${AROS_TARGET_PLATFORM}-${AROS_TARGET_CPU}";
    let external = "leaf-${AROS_TARGET_CPU}";
    for (name, deps) in [
        ("includes", vec![dynamic, external]),
        ("exec-pc-x86_64", vec!["kernel"]),
        ("kernel", vec!["includes", "header"]),
        ("leaf-x86_64", vec![]),
        ("other", vec![dynamic]),
    ] {
        graph.add_explicit_meta_rule(MetaTargetRule {
            name: name.into(),
            dependencies: deps.into_iter().map(str::to_owned).collect(),
        });
    }
    let before = graph.meta_targets.clone();
    let mut target = TargetContext {
        cpu: Some("x86_64".into()),
        ..Default::default()
    };
    assert!(
        graph
            .flatten_meta_cycles_for(Some(&target))
            .unwrap()
            .is_empty()
    );
    assert_eq!(graph.meta_targets, before);
    target.platform = Some("pc".into());
    assert_eq!(
        graph.flatten_meta_cycles_for(Some(&target)).unwrap().len(),
        1
    );
    for member in ["includes", "exec-pc-x86_64", "kernel"] {
        assert_eq!(
            graph.meta_targets[member],
            HashSet::from([external.to_owned(), "header".into()])
        );
    }
    assert!(graph.meta_targets["other"].contains(dynamic));
    assert!(
        graph
            .explicit_meta_edges
            .contains(&("includes".into(), dynamic.into()))
    );
    assert!(
        graph
            .flatten_meta_cycles_for(Some(&target))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_platform_rule_attaches_the_sources_and_includes_of_a_lane() {
    let source = |tag: &str, file: &str| crate::arch_sources::ArchSourceDecl {
        mainmmake: "kernel-kernel".into(),
        maindir: Some("rom/kernel".into()),
        modname: Some("kernel".into()),
        tag: tag.into(),
        dir: format!("arch/{tag}"),
        files: vec![file.into()],
        linklib_files: Vec::new(),
        extra_quote_include: None,
        include_dirs: Vec::new(),
        defines: Vec::new(),
        compile_options: Vec::new(),
        line: 0,
    };
    let include = |tag: &str| crate::includes::ArchIncludeDecl {
        mainmmake: "kernel-kernel".into(),
        modname: "kernel".into(),
        pri: 10,
        tag: tag.into(),
        dir: format!("arch/{tag}"),
        defines: Vec::new(),
        compile_options: Vec::new(),
    };
    let rule = |name: &str, dependency: &str| MetaTargetRule {
        name: name.into(),
        dependencies: vec![dependency.into()],
    };
    let mut graph = DependencyGraph::new();
    graph.add_arch_sources(vec![
        source("board-riscv", "board"),
        source("native-riscv", "cpu"),
        source("other-riscv", "other"),
    ]);
    graph.add_arch_decls(vec![
        include("board-riscv"),
        include("native-riscv"),
        include("other-riscv"),
    ]);
    graph.add_meta_rule(rule("kernel-kernel-board", "kernel-kernel-native-riscv"));
    graph.add_meta_rule(rule(
        "kernel-kernel-board-set-archincludes",
        "kernel-kernel-native-riscv-set-archincludes",
    ));
    // Not a platform of any lane, so nothing selects it.
    graph.add_meta_rule(rule("kernel-kernel-quick", "kernel-kernel-other-riscv"));

    graph.resolve_arch_includes();
    graph.resolve_arch_lane_attachments();

    let sources: Vec<_> = graph.arch_sources["kernel-kernel"]
        .iter()
        .filter(|decl| decl.tag == "board")
        .map(|decl| decl.dir.as_str())
        .collect();
    let includes: Vec<_> = graph.arch_decls["kernel"]
        .iter()
        .filter(|decl| decl.tag == "board")
        .map(|decl| decl.dir.as_str())
        .collect();
    assert_eq!(sources, ["arch/native-riscv"]);
    assert_eq!(includes, ["arch/native-riscv"]);
    assert!(
        !graph.arch_sources["kernel-kernel"]
            .iter()
            .any(|decl| decl.tag == "quick")
    );
}

/// `processor.resource` has one lane for both x86 architectures. It is called
/// `i386`, and a `#MM` line attaches it to x86_64.
#[test]
fn a_lane_reaches_an_architecture_that_only_other_modules_name() {
    let source = |mainmmake: &str, tag: &str| crate::arch_sources::ArchSourceDecl {
        mainmmake: mainmmake.into(),
        maindir: None,
        modname: None,
        tag: tag.into(),
        dir: format!("arch/{mainmmake}-{tag}"),
        files: vec!["getcpuinfo".into()],
        linklib_files: Vec::new(),
        extra_quote_include: None,
        include_dirs: Vec::new(),
        defines: Vec::new(),
        compile_options: Vec::new(),
        line: 0,
    };
    let mut graph = DependencyGraph::new();
    graph.add_arch_sources(vec![
        source("kernel-processor", "i386"),
        source("kernel-exec", "x86_64"),
    ]);
    for consumer in ["kernel-processor-x86_64", "kernel-processor-x86_64-quick"] {
        graph.add_meta_rule(MetaTargetRule {
            name: consumer.into(),
            dependencies: vec!["kernel-processor-i386".into()],
        });
    }

    let notes = graph.resolve_arch_lane_attachments();

    let tags = |mmake: &str| -> Vec<_> {
        graph.arch_sources[mmake]
            .iter()
            .map(|decl| decl.tag.as_str())
            .collect()
    };
    assert_eq!(tags("kernel-processor"), ["i386", "x86_64"]);
    assert_eq!(tags("kernel-exec"), ["x86_64"]);
    assert_eq!(notes.len(), 1, "{notes:?}");
}
