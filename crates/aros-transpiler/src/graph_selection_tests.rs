use super::*;
use crate::ast::{GenmoduleLinklibs, MetaTargetRule, TargetDefinition};
use crate::fetch::FetchDecl;
use aros_common::{DiagnosticCode, DiagnosticContext, DiagnosticStage};

#[test]
fn optional_cut_cannot_hide_an_independent_required_alias_ingress() {
    let mut graph = DependencyGraph::new();
    for (name, dependency) in [
        ("optional", "alias"),
        ("required", "alias"),
        ("alias", "missing"),
    ] {
        graph.add_meta_rule(MetaTargetRule {
            name: name.into(),
            dependencies: vec![dependency.into()],
        });
    }
    let cuts = BTreeSet::from([("optional".into(), "alias".into())]);
    let context = TargetContext::default();
    let optional_only = graph
        .native_required_metadata_reachability(&["optional".into()], &context, &cuts)
        .unwrap();
    assert!(!optional_only.contains("alias"));
    let shared = graph
        .native_required_metadata_reachability(
            &["optional".into(), "required".into()],
            &context,
            &cuts,
        )
        .unwrap();
    assert!(shared.contains("alias"));
    assert!(shared.contains("missing"));
}

#[test]
fn writefiles_stamp_rejects_selected_python_and_flexcat_owner_collisions() {
    let mut graph = DependencyGraph::new();
    graph.genmodule_writefiles_rules.push(
        crate::genmodule_writefiles_rules::GenmoduleWritefilesRuleDecl {
            owner: "shared-generator".into(),
            file: "unit/mmakefile.src".into(),
            line: 1,
            declaring_dir: "unit".into(),
            config: "unit/module.conf".into(),
            module: "module".into(),
            modtype: crate::genmodule_header_rules::GenmoduleType::Library,
        },
    );
    graph.python_outputs.push(
        serde_json::from_value(serde_json::json!({
            "owner": "shared-generator", "source_root": "ports/source",
            "build_root": "gen/python", "fetch_target": "fixture-fetch",
            "source_inputs": [], "jobs": [], "audited_source_dir": "ports/source",
            "local_patch_files": [], "consumers": [], "dir_path": "unit"
        }))
        .unwrap(),
    );
    graph.add_meta_rule(MetaTargetRule {
        name: "fixture-fetch".into(),
        dependencies: vec![],
    });
    graph.add_meta_rule(MetaTargetRule {
        name: "unrelated-root".into(),
        dependencies: vec![],
    });
    assert!(
        graph
            .selected_dependency_closure(&["unrelated-root".into()], &TargetContext::default(), &[])
            .is_ok(),
        "an unselected collision must not poison unrelated graphs"
    );
    let error = graph
        .selected_dependency_closure(&["shared-generator".into()], &TargetContext::default(), &[])
        .unwrap_err();
    assert!(error.to_string().contains(
        "selected genmodule writefiles stamp shared-generator has conflicting concrete producers"
    ), "{error}");
    graph.python_outputs.clear();
    graph.flexcat_sources.push(
        serde_json::from_value(serde_json::json!({
            "owner": "shared-generator", "declaring_dir": "unit", "line": 1,
            "source": "locale.c", "header": "locale.h", "description": "unit/module.cd",
            "header_template": "unit/header.sd", "source_template": "unit/source.sd",
            "catalog_destination": null, "catalog_name": null, "catalog_source_dir": null,
            "languages": [], "consumers": []
        }))
        .unwrap(),
    );
    assert!(
        graph
            .selected_dependency_closure(&["unrelated-root".into()], &TargetContext::default(), &[])
            .is_ok()
    );
    let error = graph
        .selected_dependency_closure(&["shared-generator".into()], &TargetContext::default(), &[])
        .unwrap_err();
    assert!(error.to_string().contains(
        "selected genmodule writefiles stamp shared-generator has conflicting concrete producers"
    ), "{error}");
}

fn sdk_group(owner: &str) -> crate::sdk_objects::SdkObjectGroupDecl {
    crate::sdk_objects::SdkObjectGroupDecl {
        owner: owner.into(),
        file: "compiler/example/mmakefile.src".into(),
        line: 1,
        objects: vec![crate::sdk_objects::SdkObjectDecl {
            companion_cpu: None,
            source: "compiler/example/entry.c".into(),
            intermediate: "${AROS_BUILD_DIR}/gen/compiler/example/entry.o".into(),
            output: "${AROS_DEVELOPER_LIB_DIR}/entry.o".into(),
            language: "C".into(),
            defines: Vec::new(),
            undefines: Vec::new(),
            options: Vec::new(),
            includes: Vec::new(),
            line: 4,
        }],
    }
}

fn literal_group(owner: &str) -> crate::literal_objects::LiteralObjectGroupDecl {
    crate::literal_objects::LiteralObjectGroupDecl {
        owner: owner.into(),
        file: "compiler/example/mmakefile.src".into(),
        line: 2,
        objects: vec![crate::literal_objects::LiteralObjectDecl {
            source: "${AROS_SOURCE_DIR}/compiler/example/entry.c".into(),
            output: "${AROS_BUILD_DIR}/gen/compiler/example/entry.o".into(),
            language: "C".into(),
            arguments: vec!["-DX=1".into(), "-UX".into(), "-DX=2".into()],
            aggregate_isa: None,
            dependency: None,
            line: 1,
        }],
    }
}

#[test]
fn literal_object_groups_are_real_selected_providers() {
    let mut graph = DependencyGraph::new();
    graph.literal_object_groups = vec![
        literal_group("literal-selected"),
        literal_group("unrelated"),
    ];
    graph.make_meta_providers.insert("literal-selected".into());
    let context = TargetContext::default();
    let selected = graph
        .selected_dependency_closure(&["literal-selected".into()], &context, &[])
        .unwrap();
    graph.retain_native_selection(&selected, &context).unwrap();
    assert_eq!(graph.literal_object_groups.len(), 1);
    assert_eq!(graph.literal_object_groups[0].owner, "literal-selected");
}

#[test]
fn assembly_header_selection_keeps_its_source_prerequisites_and_emits_real_producers() {
    let mut graph = DependencyGraph::new();
    graph
        .assembly_headers
        .push(crate::assembly_headers::AssemblyHeaderDecl {
            owner: "provider-riscv".into(),
            aggregate_owner: "headers".into(),
            aggregate_dependencies: vec!["prep".into(), "provider-riscv".into()],
            file: "compiler/include/mmakefile.src".into(),
            line: 15,
            source: "${AROS_SOURCE_DIR}/compiler/include/asm.c".into(),
            assembly_output: "${AROS_BUILD_DIR}/gen/include/asm.s".into(),
            header_output: "${AROS_BUILD_DIR}/GENINCDIR/aros/riscv/asm.h".into(),
            header_root: "${AROS_BUILD_DIR}/GENINCDIR".into(),
            arguments: vec!["-DX=1".into(), "-UX".into(), "-DX=2".into()],
            token: ".asciz".into(),
        });
    graph.add_meta_rule(MetaTargetRule {
        name: "prep".into(),
        dependencies: vec![],
    });
    let context = TargetContext::default();
    let selected = graph
        .selected_dependency_closure(&["provider-riscv".into()], &context, &[])
        .unwrap();
    assert!(selected.contains("prep"));
    graph.retain_native_selection(&selected, &context).unwrap();
    assert_eq!(graph.assembly_headers.len(), 1);
    let cmake = crate::generator::generate_cmake(&graph);
    assert!(cmake.contains("aros_generate_assembly_header("));
    assert!(cmake.contains("TOKEN \".asciz\""));
    assert!(cmake.find("-DX=1").unwrap() < cmake.find("-UX").unwrap());
    assert!(cmake.find("-UX").unwrap() < cmake.find("-DX=2").unwrap());
    assert!(!cmake.contains("if(NOT TARGET \"provider-riscv\")"));
    graph.targets.insert(
        "provider-riscv".into(),
        target("provider-riscv", ModuleType::Program),
    );
    assert!(
        graph
            .selected_dependency_closure(&["provider-riscv".into()], &context, &[])
            .is_err()
    );
}

#[test]
fn assembly_headers_share_aggregates_without_sibling_dependency_cycles() {
    let mut graph = DependencyGraph::new();
    for name in ["first", "second"] {
        graph
            .assembly_headers
            .push(crate::assembly_headers::AssemblyHeaderDecl {
                owner: name.into(),
                aggregate_owner: "headers".into(),
                aggregate_dependencies: vec!["prep".into(), "first".into(), "second".into()],
                file: "compiler/include/mmakefile.src".into(),
                line: 15,
                source: format!("${{AROS_SOURCE_DIR}}/compiler/include/{name}.c"),
                assembly_output: format!("${{AROS_BUILD_DIR}}/gen/include/{name}.s"),
                header_output: format!("${{AROS_BUILD_DIR}}/GENINCDIR/aros/{name}.h"),
                header_root: "${AROS_BUILD_DIR}/GENINCDIR".into(),
                arguments: vec![],
                token: ".ascii".into(),
            });
    }
    graph.add_meta_rule(MetaTargetRule {
        name: "prep".into(),
        dependencies: vec![],
    });
    let context = TargetContext::default();
    let selected = graph
        .selected_dependency_closure(&["headers".into()], &context, &[])
        .unwrap();
    for name in ["headers", "first", "second", "prep"] {
        assert!(selected.contains(name));
    }
    let first = graph
        .selected_dependency_closure(&["first".into()], &context, &[])
        .unwrap();
    assert!(!first.contains("second"));
    graph.retain_native_selection(&selected, &context).unwrap();
    let cmake = crate::generator::generate_cmake(&graph);
    assert_eq!(cmake.matches("aros_generate_assembly_header(").count(), 2);
    for declaration in cmake.split("aros_generate_assembly_header(").skip(1) {
        let declaration = declaration.split_once("\n)").unwrap().0;
        assert!(declaration.contains("prep"));
        assert!(!declaration.contains("DEPENDS \"first\""));
        assert!(!declaration.contains("DEPENDS \"second\""));
    }
    graph.assembly_headers[1].header_output = graph.assembly_headers[0].header_output.clone();
    assert!(
        graph
            .selected_dependency_closure(&["headers".into()], &context, &[])
            .is_err()
    );
}

#[test]
fn selected_architecture_objects_retain_their_module_declaration_without_a_back_edge() {
    use crate::arch_endpoint_effects::{ArchEndpointEffect, ArchEndpointEffectData};
    let mut graph = DependencyGraph::new();
    let context = TargetContext {
        cpu: Some("riscv".into()),
        platform: Some("esp32p4".into()),
        ..TargetContext::default()
    };
    // Inventory preparation uses the same declaration retention contract
    // as a full compile graph, without fabricating compile targets.
    graph
        .arch_sources
        .insert("kernel-example".into(), Vec::new());
    graph.arch_sources.insert("unrelated".into(), Vec::new());
    graph.arch_endpoint_effects.push(ArchEndpointEffect {
        recipe: "arch/riscv-all/example/mmakefile.src".into(),
        line: 1,
        endpoint: "kernel-example-riscv".into(),
        dependencies: vec!["kernel-example-riscv-includes".into()],
        data: ArchEndpointEffectData::ArchModuleObjects {
            mainmmake: "kernel-example".into(),
            tag: "riscv".into(),
            module_sources: vec!["entry".into()],
            linklib_sources: Vec::new(),
            directory: "arch/riscv-all/example".into(),
        },
    });
    let selected = BTreeSet::from([
        "kernel-example-riscv".into(),
        "kernel-example-riscv-includes".into(),
    ]);
    let edges = graph.selection_edges(&[], false, &context).edges;
    assert_eq!(
        edges["kernel-example-riscv"],
        BTreeSet::from(["kernel-example-riscv-includes".into()])
    );
    graph.retain_native_selection(&selected, &context).unwrap();
    assert!(graph.arch_sources.contains_key("kernel-example"));
    assert!(!graph.arch_sources.contains_key("unrelated"));
    assert!(
        graph
            .native_selected_runtime_modules
            .as_ref()
            .unwrap()
            .contains("kernel-example")
    );
    assert_eq!(graph.arch_endpoint_effects.len(), 1);
}

#[test]
fn selected_architecture_client_linklib_retains_its_bound_module_without_a_back_edge() {
    use crate::arch_endpoint_effects::{ArchEndpointEffect, ArchEndpointEffectData};
    let mut graph = DependencyGraph::new();
    let context = TargetContext {
        cpu: Some("x86_64".into()),
        platform: Some("pc".into()),
        ..TargetContext::default()
    };
    let mut stdc = target("libstdc", ModuleType::Library);
    stdc.genmodule_abi = true;
    stdc.genmodule_linklibs = Some(GenmoduleLinklibs {
        enabled: true,
        ..GenmoduleLinklibs::default()
    });
    graph.targets.insert("libstdc".into(), stdc);
    graph.add_meta_rule(MetaTargetRule {
        name: "libstdc-x86_64-includes".into(),
        dependencies: vec!["libstdc-includes".into()],
    });
    graph.arch_sources.insert(
        "libstdc".into(),
        vec![crate::arch_sources::ArchSourceDecl {
            mainmmake: "libstdc".into(),
            maindir: None,
            modname: None,
            tag: "x86_64".into(),
            dir: "arch/x86_64-all/stdc".into(),
            files: vec!["stdlib".into()],
            linklib_files: vec!["mathinit".into()],
            extra_quote_include: None,
            include_dirs: Vec::new(),
            defines: Vec::new(),
            compile_options: Vec::new(),
            line: 1,
        }],
    );
    graph.arch_endpoint_effects.push(ArchEndpointEffect {
        recipe: "arch/x86_64-all/stdc/mmakefile.src".into(),
        line: 1,
        endpoint: "libstdc-x86_64-linklib".into(),
        dependencies: vec!["libstdc-x86_64-includes".into()],
        data: ArchEndpointEffectData::ArchClientLinklibSources {
            mainmmake: "libstdc".into(),
            tag: "x86_64".into(),
            module_sources: vec!["stdlib".into()],
            linklib_sources: vec!["mathinit".into()],
            directory: "arch/x86_64-all/stdc".into(),
            compiler: "target".into(),
        },
    });

    let selected = graph
        .selected_dependency_closure(&["libstdc-x86_64-linklib".into()], &context, &[])
        .unwrap();
    assert!(selected.contains("libstdc-x86_64-linklib"));
    assert!(selected.contains("libstdc-x86_64-includes"));
    assert!(!selected.contains("libstdc"));
    graph.retain_native_selection(&selected, &context).unwrap();

    assert!(graph.targets.contains_key("libstdc"));
    assert_eq!(graph.arch_sources.len(), 1);
    assert_eq!(graph.arch_sources["libstdc"][0].linklib_files, ["mathinit"]);
    assert!(
        !graph
            .native_selected_runtime_modules
            .as_ref()
            .unwrap()
            .contains("libstdc")
    );
    assert_eq!(
        graph.native_selected_client_archives.as_ref().unwrap(),
        &BTreeSet::from(["libstdc-linklib".to_owned()])
    );
    assert_eq!(graph.arch_endpoint_effects.len(), 1);

    // The relative archive builder is retained only when genmodule proves
    // that the selected module declares one.
    graph
        .targets
        .get_mut("libstdc")
        .unwrap()
        .genmodule_linklibs
        .as_mut()
        .unwrap()
        .has_relative = true;
    graph.retain_native_selection(&selected, &context).unwrap();
    assert_eq!(
        graph.native_selected_client_archives.as_ref().unwrap(),
        &BTreeSet::from([
            "libstdc-linklib".to_owned(),
            "libstdc-linklib-rel".to_owned()
        ])
    );
}

#[test]
fn native_selection_normalizes_handwritten_edge_provenance_with_the_graph() {
    let mut graph = DependencyGraph::new();
    graph.add_explicit_meta_rule(MetaTargetRule {
        name: "consumer-${AROS_TARGET_CPU}".into(),
        dependencies: vec!["linklibs-${AROS_TARGET_CPU}".into()],
    });
    let context = TargetContext {
        cpu: Some("riscv".into()),
        ..TargetContext::default()
    };
    let selected = ["consumer-riscv".into(), "linklibs-riscv".into()]
        .into_iter()
        .collect();
    graph.retain_native_selection(&selected, &context).unwrap();
    assert!(graph.meta_targets["consumer-riscv"].contains("linklibs-riscv"));
    assert_eq!(
        graph.explicit_meta_edges,
        std::iter::once(("consumer-riscv".into(), "linklibs-riscv".into())).collect()
    );
}

#[test]
fn a_library_reached_only_through_its_fd_alias_is_reduced_to_its_headers() {
    let mut graph = DependencyGraph::new();
    let mut header_only = target("header-only", ModuleType::Library);
    header_only.genmodule_abi = true;
    header_only.spec_switches.push("static-cxx".into());
    header_only.source_files = vec!["lib.c".into()];
    header_only.use_libs = vec!["absent".into()];
    graph.targets.insert("header-only".into(), header_only);
    let mut built = target("built", ModuleType::Library);
    built.genmodule_abi = true;
    built.source_files = vec!["lib.c".into()];
    built.use_libs = vec!["absent".into()];
    graph.targets.insert("built".into(), built);
    let context = TargetContext::default();
    let selected = BTreeSet::from(["header-only-fd".into(), "built".into()]);
    graph.retain_native_selection(&selected, &context).unwrap();

    let reduced = &graph.targets["header-only"];
    assert_eq!(reduced.module_type, ModuleType::ModuleHeaders);
    assert!(reduced.spec_switches.is_empty());
    assert_eq!(reduced.declared_mod_type.as_deref(), Some("library"));
    let cmake = crate::generator::generate_cmake(&graph);
    assert!(cmake.contains("aros_add_module_headers("));
    assert!(cmake.contains("MODTYPE \"library\""));
    assert!(reduced.source_files.is_empty() && reduced.use_libs.is_empty());
    // A selected runtime keeps every request it declared.
    let kept = &graph.targets["built"];
    assert_eq!(kept.module_type, ModuleType::Library);
    assert_eq!(kept.use_libs, ["absent"]);
    // Only the built module can fail the link-library resolution.
    let unresolved = graph.resolve_use_libs();
    assert!(unresolved.iter().all(|item| !item.contains("header-only")));
}

#[test]
fn client_only_full_library_ignores_runtime_link_requirements_but_runtime_does_not() {
    let make_graph = |module_type| {
        let mut graph = DependencyGraph::new();
        let mut client = target("client-owner", module_type);
        client.module_macro = Some(crate::ast::ModuleMacroForm::Full);
        client.genmodule_abi = true;
        client.use_libs = vec!["missing-runtime-uselib".into()];
        client.link_options = vec!["-lmissing-runtime-option".into()];
        client.config_relative_libraries = vec!["relative-provider".into()];
        client.genmodule_linklibs = Some(GenmoduleLinklibs {
            enabled: true,
            has_relative: true,
            relative_libraries: vec!["relative-provider".into()],
            ..GenmoduleLinklibs::default()
        });
        graph.targets.insert(client.mmake_name.clone(), client);

        let mut relative_provider = target("relative-provider", ModuleType::Library);
        relative_provider.genmodule_linklibs = Some(GenmoduleLinklibs {
            has_relative: true,
            inputs_exact: true,
            ..GenmoduleLinklibs::default()
        });
        graph
            .targets
            .insert(relative_provider.mmake_name.clone(), relative_provider);
        graph
    };

    for module_type in [
        ModuleType::Library,
        ModuleType::Datatype,
        ModuleType::Gadget,
        ModuleType::Mcc,
    ] {
        let mut client_only = make_graph(module_type.clone());
        client_only.native_selected_runtime_modules = Some(BTreeSet::new());
        client_only.native_selected_client_archives =
            Some(BTreeSet::from(["client-owner-linklib".into()]));
        assert!(client_only.resolve_use_libs().is_empty());
        assert!(
            !client_only.targets["relative-provider"]
                .genmodule_linklibs
                .as_ref()
                .unwrap()
                .enabled
        );
        assert!(client_only.targets["client-owner"].link_libs.is_empty());
        assert_eq!(
            client_only.targets["client-owner"].link_options,
            ["-lmissing-runtime-option"]
        );

        // Selecting the same owner as a runtime target restores ordinary
        // strict validation, even when its client archive is selected too.
        let mut runtime = make_graph(module_type);
        runtime.native_selected_runtime_modules = Some(BTreeSet::from(["client-owner".into()]));
        runtime.native_selected_client_archives =
            Some(BTreeSet::from(["client-owner-linklib".into()]));
        let unresolved = runtime.resolve_use_libs();
        assert!(unresolved.iter().any(|item| {
            item.contains("client-owner uselibs=missing-runtime-uselib has no link library")
        }));
        assert!(unresolved.iter().any(|item| {
            item.contains("client-owner link option -lmissing-runtime-option has no link library")
        }));
        assert!(
            runtime.targets["relative-provider"]
                .genmodule_linklibs
                .as_ref()
                .unwrap()
                .enabled
        );
    }
}

#[test]
fn datatype_client_archive_selection_retains_client_sources_without_runtime_owner() {
    let owner = "datatype-owner";
    let mut graph = DependencyGraph::new();
    let mut datatype = target(owner, ModuleType::Datatype);
    datatype.module_macro = Some(crate::ast::ModuleMacroForm::Full);
    datatype.genmodule_abi = true;
    datatype.source_files = vec!["runtime.c".into()];
    datatype.use_libs = vec!["missing-runtime-uselib".into()];
    datatype.config_relative_libraries = vec!["missing-runtime-relative".into()];
    datatype.genmodule_linklibs = Some(GenmoduleLinklibs {
        enabled: true,
        has_relative: true,
        relative_libraries: vec!["missing-runtime-relative".into()],
        source_files: vec!["client.c".into()],
        ..GenmoduleLinklibs::default()
    });
    graph.targets.insert(owner.to_owned(), datatype);
    graph.add_meta_rule(MetaTargetRule {
        name: format!("{owner}-linklib"),
        dependencies: vec![format!("{owner}-includes"), "client-prerequisite".into()],
    });
    graph.add_meta_rule(MetaTargetRule {
        name: "client-prerequisite".into(),
        dependencies: Vec::new(),
    });

    let selected = graph
        .selected_dependency_closure(
            &[format!("{owner}-linklib")],
            &TargetContext::default(),
            &[],
        )
        .unwrap();
    assert!(!selected.contains(owner));
    assert!(selected.contains("client-prerequisite"));
    assert!(selected.contains(&format!("{owner}-includes")));

    graph
        .retain_native_selection(&selected, &TargetContext::default())
        .unwrap();
    assert!(
        graph
            .native_selected_runtime_modules
            .as_ref()
            .unwrap()
            .is_empty()
    );
    assert!(
        graph
            .native_selected_client_archives
            .as_ref()
            .unwrap()
            .contains(&format!("{owner}-linklib"))
    );
    assert!(graph.resolve_use_libs().is_empty());
    assert_eq!(graph.targets[owner].module_type, ModuleType::Datatype);
    assert_eq!(
        graph.targets[owner].module_macro,
        Some(crate::ast::ModuleMacroForm::Full)
    );
    assert_eq!(graph.targets[owner].source_files, ["runtime.c"]);
    assert_eq!(
        graph.targets[owner]
            .genmodule_linklibs
            .as_ref()
            .unwrap()
            .source_files,
        ["client.c"]
    );

    let generated = crate::generate_cmake(&graph);
    assert!(generated.contains("aros_add_datatype("));
    assert!(generated.contains("    CLIENTS_ONLY"));
    assert!(generated.contains("    LINKLIB_SOURCES \"client.c\""));
    assert!(generated.contains("client-prerequisite"));
    assert!(!generated.contains("    NO_CLIENT_ARCHIVES"));
}

#[test]
fn a_kept_header_transform_lists_only_the_consumers_the_selection_kept() {
    let mut graph = DependencyGraph::new();
    graph.header_transforms.push(
        serde_json::from_value(serde_json::json!({
            "name": "header", "file": "f.src", "line": 1, "input": "in.h",
            "output": "out.h", "match_text": "a", "replacement": "b",
            "consumers": ["kept", "dropped"],
        }))
        .unwrap(),
    );
    let selected = BTreeSet::from(["header".to_owned(), "kept".to_owned()]);
    graph
        .retain_native_selection(&selected, &TargetContext::default())
        .unwrap();
    assert_eq!(graph.header_transforms[0].consumers, ["kept"]);
}

#[test]
fn literal_object_groups_refuse_conflicting_kinds_and_outputs() {
    let context = TargetContext::default();
    let mut graph = DependencyGraph::new();
    graph.literal_object_groups = vec![literal_group("shared")];
    graph
        .directory_setups
        .push(crate::directory_setup::DirectorySetupDecl {
            owner: "shared".into(),
            directories: vec!["${AROS_BUILD_DIR}/gen/compiler/example".into()],
        });
    assert!(
        graph
            .selected_dependency_closure(&["shared".into()], &context, &[])
            .is_err()
    );
    graph.directory_setups.clear();
    graph.literal_object_groups.push(literal_group("other"));
    graph.literal_object_groups[1].objects[0]
        .arguments
        .push("-g".into());
    assert!(
        graph
            .selected_dependency_closure(&["shared".into(), "other".into()], &context, &[])
            .is_err()
    );
    graph.literal_object_groups.pop();
    graph.sdk_object_groups.push(sdk_group("sdk"));
    assert!(
        graph
            .selected_dependency_closure(&["shared".into(), "sdk".into()], &context, &[])
            .is_err()
    );
}

#[test]
fn literal_source_dependencies_have_unique_selected_file_ownership() {
    let mut graph = DependencyGraph::new();
    let mut group = literal_group("unit");
    let object = &mut group.objects[0];
    object.dependency = Some(crate::literal_objects::LiteralDependencyDecl {
        output: "${AROS_BUILD_DIR}/gen/compiler/example/entry.d".into(),
        arguments: vec!["-DDEP_CONTEXT=1".into()],
    });
    graph.literal_object_groups.push(group);
    let context = TargetContext::default();
    assert!(
        graph
            .selected_dependency_closure(&["unit".into()], &context, &[])
            .is_ok()
    );
    let mut sdk = sdk_group("sdk");
    sdk.objects[0].intermediate = "${AROS_BUILD_DIR}/gen/compiler/example/entry.d".into();
    graph.sdk_object_groups.push(sdk);
    // Unselected writers cannot poison the selected closure.
    assert!(
        graph
            .selected_dependency_closure(&["unit".into()], &context, &[])
            .is_ok()
    );
    let error = graph
        .selected_dependency_closure(&["unit".into(), "sdk".into()], &context, &[])
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("entry.d has conflicting concrete file producers"),
        "{error}"
    );
    graph.sdk_object_groups.clear();
    let mut other = graph.literal_object_groups[0].clone();
    other.owner = "other".into();
    other.objects[0].output = "${AROS_BUILD_DIR}/gen/compiler/example/entry.o.o".into();
    other.objects[0].dependency.as_mut().unwrap().output =
        "${AROS_BUILD_DIR}/gen/compiler/example/entry.o.d".into();
    graph.literal_object_groups.push(other);
    let error = graph
        .selected_dependency_closure(&["unit".into(), "other".into()], &context, &[])
        .unwrap_err();
    assert!(error.to_string().contains("conflict at"), "{error}");
}

#[test]
fn sdk_object_groups_are_real_providers_and_prune_unselected_groups() {
    let mut graph = DependencyGraph::new();
    graph.sdk_object_groups = vec![sdk_group("sdk-selected"), sdk_group("sdk-unrelated")];
    graph.make_meta_providers.insert("sdk-selected".into());
    let context = TargetContext::default();
    let selected = graph
        .selected_dependency_closure(&["sdk-selected".into()], &context, &[])
        .unwrap();
    graph.retain_native_selection(&selected, &context).unwrap();
    assert_eq!(graph.sdk_object_groups.len(), 1);
    assert_eq!(graph.sdk_object_groups[0].owner, "sdk-selected");
}

#[test]
fn shared_sdk_objects_require_identical_declarations_and_unique_provider_kinds() {
    let mut graph = DependencyGraph::new();
    graph.sdk_object_groups = vec![sdk_group("sdk-a"), sdk_group("sdk-b")];
    let roots = ["sdk-a".into(), "sdk-b".into()];
    let context = TargetContext::default();
    assert!(
        graph
            .selected_dependency_closure(&roots, &context, &[])
            .is_ok()
    );
    graph.sdk_object_groups[1].objects[0]
        .defines
        .push("ALTERED=1".into());
    assert!(
        graph
            .selected_dependency_closure(&roots, &context, &[])
            .unwrap_err()
            .to_string()
            .contains("conflicting ownership")
    );
    graph.sdk_object_groups[1].objects[0].defines.clear();
    graph
        .directory_setups
        .push(crate::directory_setup::DirectorySetupDecl {
            owner: "sdk-a".into(),
            directories: vec!["${AROS_BUILD_DIR}/gen/compiler/example".into()],
        });
    assert!(
        graph
            .selected_dependency_closure(&roots, &context, &[])
            .unwrap_err()
            .to_string()
            .contains("conflicting concrete producers")
    );
}

#[test]
fn native_binary_dependencies_preserve_the_cmake_architecture_gate() {
    let context = TargetContext {
        cpu: Some("riscv".into()),
        platform: Some("esp32p4".into()),
        ..TargetContext::default()
    };
    let mut graph = DependencyGraph::default();
    graph.add_target(target("kernel", ModuleType::Program));
    for tag in ["pc-i386", "pc-x86_64", "esp32p4-riscv"] {
        graph
            .binary_objects
            .push(crate::binary_objects::BinaryObjectDecl {
                name: "same-image".into(),
                output: format!("{tag}/wrapped.o"),
                directory: format!("arch/{tag}"),
                sources: vec!["image".into()],
                start: "0".into(),
                ldflags: Vec::new(),
                consumer: "kernel".into(),
                arch_tag: tag.into(),
            });
    }
    let selected = graph
        .selected_dependency_closure(&["kernel".into()], &context, &[])
        .unwrap();
    assert!(selected.contains("same-image"));
    graph.retain_native_selection(&selected, &context).unwrap();
    assert_eq!(graph.binary_objects.len(), 1);
    assert_eq!(graph.binary_objects[0].arch_tag, "esp32p4-riscv");
    graph.binary_objects.clear();
    graph
        .binary_objects
        .push(crate::binary_objects::BinaryObjectDecl {
            name: "foreign".into(),
            output: "foreign/wrapped.o".into(),
            directory: "arch/x86_64-pc".into(),
            sources: vec!["image".into()],
            start: "0".into(),
            ldflags: Vec::new(),
            consumer: "kernel".into(),
            arch_tag: "pc-x86_64".into(),
        });
    let selected = graph
        .selected_dependency_closure(&["kernel".into()], &context, &[])
        .unwrap();
    assert!(!selected.contains("foreign"));
}

fn target(name: &str, module_type: ModuleType) -> TargetDefinition {
    TargetDefinition {
        mmake_name: name.to_owned(),
        target_name: name.to_owned(),
        module_type,
        host_compiler: false,
        host_link_libs: Vec::new(),
        host_link_options: Vec::new(),
        module_macro: None,
        kobj_scoped_inputs: None,
        genmodule_only: false,
        genmodule_abi: false,
        empty_archive: false,
        source_files: Vec::new(),
        cxx_source_files: Vec::new(),
        always_cxx_link: false,
        no_startup: false,
        resident_entry: false,
        version_extra: None,
        detach: false,
        objc_source_files: Vec::new(),
        asm_source_files: Vec::new(),
        use_libs: Vec::new(),
        dependencies: Vec::new(),
        dir_path: std::path::PathBuf::new(),
        target_dir: None,
        variant_32bit: false,
        link_libs: Vec::new(),
        declared_mod_type: None,
        mod_suffix: None,
        linklib_name: None,
        config_file: None,
        config_override_file: None,
        private_sdk: None,
        genmodule_linklibs: None,
        config_relative_libraries: Vec::new(),
        linklib_output_dir: None,
        canonical_linklib_output: false,
        canonical_linklib_eligible: false,
        compiler_flags: Vec::new(),
        include_dirs: Vec::new(),
        quote_include_dirs: Vec::new(),
        late_include_dirs: Vec::new(),
        arch_modules: Vec::new(),
        arch_includes: Vec::new(),
        defines: Vec::new(),
        undefines: Vec::new(),
        compile_options: Vec::new(),
        link_options: Vec::new(),
        spec_switches: Vec::new(),
        driver_link_options: Vec::new(),
        isa_link_options: Vec::new(),
        arch_sources: Vec::new(),
        arch_defines: Vec::new(),
        arch_compile_options: Vec::new(),
        arch_source_options: Vec::new(),
        selection_headers_only: false,
    }
}

fn native_contract_with_link_libraries(names: &[&str]) -> NativeBuildContract {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "profile": "fixture",
        "board": "fixture-board",
        "source_baseline": "0123456789abcdef0123456789abcdef01234567",
        "qualification": "experimental-unqualified",
        "inputs": [],
        "abi": {
            "source_cpu": "riscv",
            "target_triple": "riscv-aros",
            "isa": "rv32imafc",
            "abi": "ilp32f",
            "code_model": "medany",
            "flavour": "standalone",
            "platform_smp": false,
            "use_mmu": false
        },
        "core": {
            "recipe": "kernel/makefile.src",
            "linker_script": "kernel/linker.lds",
            "resources": [],
            "libraries": [],
            "devices": [],
            "link_libraries": names,
            "compiler_runtime_role": "libgcc",
            "residency_check": "kernel/check.sh",
            "residency_policy": {
                "algorithm": "riscv32-xip-v1",
                "section": ".sramtext",
                "flash_start": 1_073_741_824,
                "flash_end": 1_140_850_688,
                "sram_start": 1_341_128_704,
                "sram_end": 1_341_652_992
            }
        },
        "package": {
            "recipe": "package/makefile.src",
            "format": "aros-pkg-v1",
            "target": "fixture-package",
            "limit_from_board": "FIXTURE_PACKAGE_LIMIT"
        },
        "media": {
            "chip": "fixture-chip",
            "board_rules": "board/board.mk",
            "partition_table": "boot/partitions.csv",
            "core_partition": "core",
            "package_partition": "package",
            "development_volume_offset_from_board": "FIXTURE_VOLUME_OFFSET",
            "bootloader_configuration": "boot/config.defaults",
            "bootloader_patch": "boot/fixture.diff",
            "idf_version": "6.0.1"
        }
    }))
    .unwrap()
}

fn bound_source_archive(
    owner: &str,
    library: &str,
    file: &str,
) -> crate::source_archive_binding::BoundSourceArchive {
    crate::source_archive_binding::BoundSourceArchive {
        declaration: crate::source_archive_rules::SourceArchiveDecl {
            owner: owner.into(),
            file: file.into(),
            line: 12,
            owner_line: 8,
            output: format!("${{AROS_BUILD_DIR}}/SYS/Developer/lib/lib{library}.a"),
            members: crate::source_archive_rules::ArchiveMembers::Exact(Vec::new()),
        },
        command: crate::source_archive_command::SourceArchiveCommand {
            flags: vec!["cr".into()],
        },
        members: Vec::new(),
        compile_groups: Vec::new(),
        producer_owners: BTreeSet::new(),
    }
}

fn add_empty_native_package(graph: &mut DependencyGraph) {
    graph.packages.push(crate::packages::PackageDecl {
        file: "package/makefile.src".into(),
        mmake: "fixture-package".into(),
        output: "${AROS_BUILD_DIR}/fixture.pkg".into(),
        members: Vec::new(),
        startup: None,
        uselibs: Vec::new(),
        is_kickstart: false,
        core: None,
        resolved: Vec::new(),
        arch: String::new(),
    });
}

fn native_context() -> TargetContext {
    TargetContext {
        cpu: Some("riscv".into()),
        platform: Some("esp32p4".into()),
        ..TargetContext::default()
    }
}

#[test]
fn native_selection_publishes_default_archives_without_an_in_tree_link_consumer() {
    let mut graph = DependencyGraph::new();
    let mut public = target("ordinary-sdk-archive", ModuleType::LinkLib);
    public.target_name = "external-client-library".into();
    public.canonical_linklib_eligible = true;
    public.source_files = vec!["implementation".into()];
    graph.targets.insert(public.mmake_name.clone(), public);
    let mut unrelated = target("unselected-sdk-archive", ModuleType::LinkLib);
    unrelated.canonical_linklib_eligible = true;
    graph
        .targets
        .insert(unrelated.mmake_name.clone(), unrelated);

    graph
        .retain_native_selection(
            &BTreeSet::from(["ordinary-sdk-archive".into()]),
            &native_context(),
        )
        .unwrap();

    assert!(graph.targets["ordinary-sdk-archive"].canonical_linklib_output);
    assert!(!graph.targets.contains_key("unselected-sdk-archive"));
    assert!(graph.targets["ordinary-sdk-archive"].link_libs.is_empty());
    let cmake = crate::generator::generate_cmake(&graph);
    assert!(cmake.contains(
        "TARGET external-client-library\n    MMAKE_ID ordinary-sdk-archive\n    CANONICAL_OUTPUT"
    ));
}

#[test]
fn generated_headers_of_a_foreign_module_are_public_when_includes_reaches_them() {
    let mut graph = DependencyGraph::new();
    for (owner, name, directory) in [
        ("reached-owner", "firmware", "arch/ppc-chrp/firmware"),
        ("second-owner", "Firmware", "arch/ppc-board/firmware"),
        ("private-owner", "private", "arch/ppc-chrp/private"),
        ("shadowed-owner", "clock", "arch/ppc-chrp/clock"),
        ("native-owner", "clock", "arch/x86_64-pc/clock"),
    ] {
        let mut item = target(owner, ModuleType::Resource);
        item.target_name = name.to_owned();
        item.genmodule_abi = true;
        item.dir_path = directory.into();
        graph.targets.insert(owner.to_owned(), item);
    }
    for (name, dependencies) in [
        ("includes", vec!["includes-generate"]),
        (
            "includes-generate",
            vec![
                "reached-owner-includes",
                "second-owner-includes",
                "shadowed-owner-includes",
                "native-owner-includes",
            ],
        ),
        ("private-owner-kobj", vec!["private-owner-includes"]),
    ] {
        graph.add_meta_rule(MetaTargetRule {
            name: name.to_owned(),
            dependencies: dependencies.into_iter().map(str::to_owned).collect(),
        });
    }
    graph.publish_foreign_headers(&TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        ..Default::default()
    });
    assert_eq!(
        graph.foreign_public_modules.iter().collect::<Vec<_>>(),
        ["reached-owner"]
    );
    assert!(
        crate::generator::generate_cmake(&graph)
            .contains("aros_publish_module_headers(\"reached-owner\")")
    );
}

#[test]
fn every_public_link_library_gets_its_declared_name_unless_it_is_claimed_twice() {
    let mut graph = DependencyGraph::new();
    for (owner, name, kind) in [
        ("unused-owner", "unused", ModuleType::LinkLib),
        ("static-owner", "Shared", ModuleType::LinkLib),
        ("module-owner", "shared", ModuleType::Abi),
        ("private-owner", "private", ModuleType::LinkLib),
    ] {
        let mut item = target(owner, kind);
        item.target_name = name.to_owned();
        item.canonical_linklib_eligible = true;
        if owner == "private-owner" {
            item.linklib_output_dir = Some("${AROS_BUILD_DIR}/gen/private".to_owned());
        }
        graph.targets.insert(owner.to_owned(), item);
    }
    graph.publish_link_archives();
    let published: Vec<_> = graph
        .targets
        .iter()
        .filter(|(_, target)| target.canonical_linklib_output)
        .map(|(owner, _)| owner.as_str())
        .collect();
    assert_eq!(published, ["unused-owner"]);
}

#[test]
fn native_archive_publication_does_not_promote_private_host_or_companion_outputs() {
    let mut graph = DependencyGraph::new();
    for name in ["private", "host", "companion", "module"] {
        let mut archive = target(name, ModuleType::LinkLib);
        archive.canonical_linklib_eligible = true;
        match name {
            "private" => archive.linklib_output_dir = Some("${AROS_BUILD_DIR}/gen/private".into()),
            "host" => archive.canonical_linklib_eligible = false,
            "companion" => archive.variant_32bit = true,
            "module" => archive.module_type = ModuleType::Library,
            _ => unreachable!(),
        }
        graph.targets.insert(name.into(), archive);
    }
    graph
        .retain_native_selection(
            &BTreeSet::from_iter(graph.targets.keys().cloned()),
            &native_context(),
        )
        .unwrap();
    for archive in graph.targets.values() {
        assert!(!archive.canonical_linklib_output, "{}", archive.mmake_name);
    }
}

#[test]
fn native_contract_roots_bind_exact_source_archive_names() {
    let mut graph = DependencyGraph::new();
    graph.source_archives.push(bound_source_archive(
        "linklibs-foo-source",
        "foo",
        "compiler/libfoo/mmakefile.src",
    ));
    graph.source_archives.push(bound_source_archive(
        "linklibs-foobar-source",
        "foobar",
        "compiler/libfoobar/mmakefile.src",
    ));
    add_empty_native_package(&mut graph);

    let roots = graph
        .native_contract_roots(
            &native_contract_with_link_libraries(&["foo"]),
            &native_context(),
        )
        .unwrap();

    assert!(roots.contains(&"linklibs-foo-source-archive".to_owned()));
    assert!(!roots.contains(&"linklibs-foobar-source-archive".to_owned()));
}

#[test]
fn native_contract_archive_root_rejects_source_and_target_collision() {
    let mut graph = DependencyGraph::new();
    graph.source_archives.push(bound_source_archive(
        "linklibs-foo-source",
        "foo",
        "compiler/libfoo/mmakefile.src",
    ));
    let mut target = target("native-foo", ModuleType::LinkLib);
    target.target_name = "foo".into();
    target.canonical_linklib_output = true;
    graph.targets.insert(target.mmake_name.clone(), target);
    add_empty_native_package(&mut graph);

    let error = graph
        .native_contract_roots(
            &native_contract_with_link_libraries(&["foo"]),
            &native_context(),
        )
        .unwrap_err();

    assert!(
        error
            .to_string()
            .contains("native archive foo requires one applicable producer")
    );
    assert!(error.to_string().contains("native-foo"));
    assert!(error.to_string().contains("linklibs-foo-source-archive"));
}

#[test]
fn native_contract_archive_root_keeps_architecture_and_32bit_filters() {
    let mut graph = DependencyGraph::new();
    graph.source_archives.push(bound_source_archive(
        "linklibs-foo-source",
        "foo",
        "compiler/libfoo/mmakefile.src",
    ));
    let mut legacy = target("legacy-foo", ModuleType::LinkLib);
    legacy.target_name = "foo".into();
    legacy.variant_32bit = true;
    legacy.canonical_linklib_output = true;
    graph.targets.insert(legacy.mmake_name.clone(), legacy);
    add_empty_native_package(&mut graph);

    let roots = graph
        .native_contract_roots(
            &native_contract_with_link_libraries(&["foo"]),
            &native_context(),
        )
        .unwrap();
    assert!(roots.contains(&"linklibs-foo-source-archive".to_owned()));

    graph.source_archives[0].declaration.file = "arch/i386-pc/compiler/libfoo/mmakefile.src".into();
    let error = graph
        .native_contract_roots(
            &native_contract_with_link_libraries(&["foo"]),
            &native_context(),
        )
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("native archive foo requires one applicable producer")
    );
    assert!(error.to_string().contains("found []"));
}

fn fetch(name: &str, destination: &str) -> FetchDecl {
    FetchDecl {
        name: name.to_owned(),
        archive: name.to_owned(),
        suffixes: "tar.gz".to_owned(),
        origins: "cache://".to_owned(),
        checksums: String::new(),
        normalization: String::new(),
        normalized_size: String::new(),
        location: "${AROS_PORTS_SOURCE_DIR}".to_owned(),
        destination: destination.to_owned(),
        base: destination.to_owned(),
        patch_origins: String::new(),
        patches: String::new(),
        dir: "ports".to_owned(),
    }
}

fn copy_includes(name: &str, source_dir: &str) -> crate::CopyIncludesDecl {
    crate::CopyIncludesDecl {
        name: name.to_owned(),
        recipe_dir: "recipe".to_owned(),
        dest: "fixture".to_owned(),
        source_dir: source_dir.to_owned(),
        patterns: vec!["fixture.h".to_owned()],
        optional_patterns: Vec::new(),
        excludes: Vec::new(),
        flatten: false,
        proven_empty: false,
    }
}

fn diagnostic(owner: Option<&str>) -> Diagnostic {
    Diagnostic::error(
        DiagnosticCode::CapabilityDrift,
        DiagnosticStage::CapabilityValidation,
        "fixture capability is unavailable",
    )
    .with_context(DiagnosticContext {
        target: owner.map(str::to_owned),
        ..DiagnosticContext::default()
    })
}

fn optional_variant() -> NativeOptionalMetaDependency {
    NativeOptionalMetaDependency {
        recipe: "compiler/mmakefile.src".into(),
        target: "includes".into(),
        dependency: "includes-${AROS_TARGET_PLATFORM}-${AROS_TARGET_VARIANT}".into(),
        absence: NativeMetaAbsence::Selector,
    }
}

fn optional_graph() -> (DependencyGraph, TargetContext) {
    let mut graph = DependencyGraph::new();
    graph.add_meta_rule(MetaTargetRule {
        name: "includes".into(),
        dependencies: vec![optional_variant().dependency, "required-headers".into()],
    });
    graph.add_meta_rule(MetaTargetRule {
        name: "required-headers".into(),
        dependencies: vec![],
    });
    let context = TargetContext {
        platform: Some("fixture".into()),
        variant: Some(String::new()),
        ..TargetContext::default()
    };
    (graph, context)
}

#[test]
fn optional_selector_cannot_erase_an_active_virtual_dependency() {
    let (mut graph, context) = optional_graph();
    assert!(
        graph
            .selected_dependency_closure(&["includes".into()], &context, &[])
            .is_err()
    );
    let error = graph
        .omit_absent_optional_meta_dependencies(&[optional_variant()], &context, &[])
        .unwrap_err()
        .to_string();
    assert!(error.contains("includes-fixture-"));
    assert!(error.contains("fix upstream"));
    assert!(error.contains("compiler/mmakefile.src"));
    assert!(graph.meta_targets["includes"].contains(&optional_variant().dependency));
    graph
        .meta_targets
        .get_mut("includes")
        .unwrap()
        .insert("literal-typo".into());
    assert!(
        graph
            .selected_dependency_closure(&["includes".into()], &context, &[])
            .is_err()
    );
}

#[test]
fn optional_selector_preserves_present_and_rejected_providers() {
    for rejected in [false, true] {
        let (mut graph, context) = optional_graph();
        graph.add_meta_rule(MetaTargetRule {
            name: "includes-fixture-".into(),
            dependencies: vec![],
        });
        let diagnostics = if rejected {
            graph.make_meta_providers.insert("includes-fixture-".into());
            vec![diagnostic(Some("includes-fixture-"))]
        } else {
            vec![]
        };
        assert!(
            graph
                .omit_absent_optional_meta_dependencies(
                    &[optional_variant()],
                    &context,
                    &diagnostics
                )
                .unwrap()
                .is_empty()
        );
        let selected =
            graph.selected_dependency_closure(&["includes".into()], &context, &diagnostics);
        if rejected {
            assert!(
                selected
                    .unwrap_err()
                    .to_string()
                    .contains("fixture capability")
            );
        } else {
            assert!(selected.unwrap().contains("includes-fixture-"));
        }
    }
}

#[test]
fn disabled_owner_dependency_is_an_upstream_error_not_an_optional_omission() {
    let declaration = NativeOptionalMetaDependency {
        recipe: "compiler/mmakefile.src".into(),
        target: "includes".into(),
        dependency: "disabled-pkgconfig".into(),
        absence: NativeMetaAbsence::DisabledOwner,
    };
    let context = TargetContext::default();
    for active in [false, true] {
        let mut graph = DependencyGraph::new();
        graph.add_meta_rule(MetaTargetRule {
            name: "includes".into(),
            dependencies: vec![declaration.dependency.clone()],
        });
        let mut attributed = diagnostic(Some(&declaration.dependency));
        attributed.context.as_mut().unwrap().mode =
            Some(crate::sdk_text_rules::DISABLED_OWNER_DIAGNOSTIC_MODE.into());
        let mut diagnostics = vec![attributed];
        if active {
            // A separate active-but-rejected declaration still vetoes omission.
            diagnostics.push(diagnostic(Some(&declaration.dependency)));
        }
        let error = graph.omit_absent_optional_meta_dependencies(
            std::slice::from_ref(&declaration),
            &context,
            &diagnostics,
        );
        if active {
            assert!(error.unwrap().is_empty());
        } else {
            let error = error.unwrap_err().to_string();
            assert!(error.contains("fix upstream"));
            assert!(error.contains("compiler/mmakefile.src"));
            assert!(error.contains("disabled-pkgconfig"));
        }
        assert!(graph.meta_targets["includes"].contains("disabled-pkgconfig"));
        assert!(
            graph
                .selected_dependency_closure(&["includes".into()], &context, &diagnostics)
                .is_err()
        );
    }
}

#[test]
fn disabled_owner_attribution_never_hides_a_declared_provider() {
    let declaration = NativeOptionalMetaDependency {
        recipe: "compiler/mmakefile.src".into(),
        target: "includes".into(),
        dependency: "disabled-pkgconfig".into(),
        absence: NativeMetaAbsence::DisabledOwner,
    };
    let mut graph = DependencyGraph::new();
    graph.add_meta_rule(MetaTargetRule {
        name: "includes".into(),
        dependencies: vec![declaration.dependency.clone()],
    });
    graph.add_meta_rule(MetaTargetRule {
        name: declaration.dependency.clone(),
        dependencies: vec![],
    });
    let mut attributed = diagnostic(Some(&declaration.dependency));
    attributed.context.as_mut().unwrap().mode =
        Some(crate::sdk_text_rules::DISABLED_OWNER_DIAGNOSTIC_MODE.into());
    let diagnostics = [attributed];
    let context = TargetContext::default();
    assert!(
        graph
            .omit_absent_optional_meta_dependencies(&[declaration], &context, &diagnostics)
            .unwrap()
            .is_empty()
    );
    assert!(
        graph
            .selected_dependency_closure(&["includes".into()], &context, &diagnostics)
            .is_err()
    );
}

#[test]
fn disabled_owner_attribution_without_optional_contract_remains_fatal() {
    let mut graph = DependencyGraph::new();
    graph.add_meta_rule(MetaTargetRule {
        name: "includes".into(),
        dependencies: vec!["disabled-pkgconfig".into()],
    });
    let mut attributed = diagnostic(Some("disabled-pkgconfig"));
    attributed.context.as_mut().unwrap().mode =
        Some(crate::sdk_text_rules::DISABLED_OWNER_DIAGNOSTIC_MODE.into());
    assert!(
        graph
            .selected_dependency_closure(
                &["includes".into()],
                &TargetContext::default(),
                &[attributed],
            )
            .is_err()
    );
}

#[test]
fn optional_selectors_reject_unknown_literal_and_unproven_edges() {
    let (graph, mut context) = optional_graph();
    context.variant = None;
    assert!(
        graph
            .omit_absent_optional_meta_dependencies(&[optional_variant()], &context, &[])
            .is_err()
    );
    // Validation is transactional: the failed probe leaves the graph intact.
    assert!(graph.meta_targets["includes"].contains(&optional_variant().dependency));
    context.variant = Some(String::new());
    let mut wrong = optional_variant();
    wrong.dependency = "literal-typo".into();
    assert!(
        graph
            .omit_absent_optional_meta_dependencies(&[wrong], &context, &[])
            .is_err()
    );
    wrong = optional_variant();
    wrong.target = "unproven".into();
    assert!(
        graph
            .omit_absent_optional_meta_dependencies(&[wrong], &context, &[])
            .is_err()
    );
}

#[test]
fn optional_architecture_edge_does_not_prove_concrete_owner_capability() {
    for supported in [false, true] {
        let (mut graph, context) = optional_graph();
        graph.make_meta_providers.insert("includes".into());
        if supported {
            graph.add_target(target("includes", ModuleType::LinkLib));
        }
        let diagnostics = if supported {
            vec![]
        } else {
            vec![diagnostic(Some("includes"))]
        };
        assert!(
            graph
                .omit_absent_optional_meta_dependencies(
                    &[optional_variant()],
                    &context,
                    &diagnostics
                )
                .is_err()
        );
        let selected =
            graph.selected_dependency_closure(&["includes".into()], &context, &diagnostics);
        assert!(selected.is_err());
    }
}

#[test]
fn exact_closed_roots_exclude_unrelated_rejected_capabilities() {
    let mut graph = DependencyGraph::new();
    graph.add_meta_rule(MetaTargetRule {
        name: "core".into(),
        dependencies: vec!["archive".into()],
    });
    graph.add_meta_rule(MetaTargetRule {
        name: "archive".into(),
        dependencies: vec!["headers".into()],
    });
    graph.add_meta_rule(MetaTargetRule {
        name: "headers".into(),
        dependencies: vec![],
    });
    let result = graph
        .selected_dependency_closure(
            &["core".into()],
            &TargetContext::default(),
            &[diagnostic(Some("unrelated"))],
        )
        .unwrap();
    assert_eq!(
        result,
        BTreeSet::from(["core".into(), "archive".into(), "headers".into()])
    );
}

#[test]
fn unselected_dynamic_aggregate_does_not_relax_selected_endpoints() {
    let mut graph = DependencyGraph::new();
    graph.add_meta_rule(MetaTargetRule {
        name: "core".into(),
        dependencies: vec![],
    });
    graph.add_meta_rule(MetaTargetRule {
        name: "icons-${UNKNOWN}".into(),
        dependencies: vec!["also-${UNKNOWN}".into()],
    });
    assert!(
        graph
            .selected_dependency_closure(&["core".into()], &TargetContext::default(), &[])
            .is_ok()
    );
    assert!(
        graph
            .selected_dependency_closure(
                &["icons-${UNKNOWN}".into()],
                &TargetContext::default(),
                &[]
            )
            .is_err()
    );
    graph.add_meta_rule(MetaTargetRule {
        name: "core".into(),
        dependencies: vec!["icons-${UNKNOWN}".into()],
    });
    assert!(
        graph
            .selected_dependency_closure(&["core".into()], &TargetContext::default(), &[])
            .is_err()
    );
}

#[test]
fn selected_unowned_missing_and_dynamic_dependencies_fail_closed() {
    let mut graph = DependencyGraph::new();
    graph.add_meta_rule(MetaTargetRule {
        name: "core".into(),
        dependencies: vec!["rejected".into()],
    });
    assert!(
        graph
            .selected_dependency_closure(
                &["core".into()],
                &TargetContext::default(),
                &[diagnostic(Some("rejected"))]
            )
            .is_err()
    );
    assert!(
        graph
            .selected_dependency_closure(
                &["core".into()],
                &TargetContext::default(),
                &[diagnostic(None)]
            )
            .is_err()
    );
    assert!(
        graph
            .selected_dependency_closure(&["missing".into()], &TargetContext::default(), &[])
            .is_err()
    );
    assert!(
        graph
            .selected_dependency_closure(&["core".into()], &TargetContext::default(), &[])
            .is_err()
    );
    assert!(
        graph
            .selected_dependency_closure(&[], &TargetContext::default(), &[])
            .is_err()
    );
    assert!(endpoint("core-${AROS_TARGET_CPU}", &TargetContext::default()).is_err());
    assert!(endpoint("core-${UNKNOWN}", &TargetContext::default()).is_err());
}

#[test]
fn dependency_selector_uses_explicit_source_context() {
    let context = TargetContext {
        cpu: Some("riscv".into()),
        platform: Some("fixture".into()),
        variant: Some(String::new()),
        ..TargetContext::default()
    };
    assert_eq!(
        endpoint("kernel-${AROS_TARGET_LEGACY_PLATFORM}", &context).unwrap(),
        "kernel-fixture-riscv"
    );
    let unknown_variant = TargetContext {
        variant: None,
        ..context.clone()
    };
    assert!(endpoint("kernel-${AROS_TARGET_LEGACY_PLATFORM}", &unknown_variant).is_err());
    assert!(endpoint("../core", &context).is_err());
}

#[test]
fn genmodule_only_library_does_not_invent_a_relative_archive_endpoint() {
    let mut graph = DependencyGraph::new();
    let mut library = target("fixture-library", ModuleType::Library);
    library.genmodule_only = true;
    library.genmodule_linklibs = Some(GenmoduleLinklibs {
        enabled: true,
        has_relative: true,
        ..GenmoduleLinklibs::default()
    });
    graph.targets.insert(library.mmake_name.clone(), library);
    let error = graph
        .selected_dependency_closure(
            &["fixture-library-linklib-rel".to_owned()],
            &TargetContext::default(),
            &[],
        )
        .unwrap_err();
    assert!(error.to_string().contains("has no proven endpoint"));
}

#[test]
fn genmodule_only_library_client_archive_does_not_select_runtime_dependencies() {
    let mut graph = DependencyGraph::new();
    let mut library = target("fixture-library", ModuleType::Library);
    library.genmodule_only = true;
    library.genmodule_linklibs = Some(GenmoduleLinklibs {
        enabled: true,
        ..GenmoduleLinklibs::default()
    });
    library.dependencies = vec!["runtime-prerequisite".to_owned()];
    library.link_libs = vec!["runtime-link-provider".to_owned()];
    library.spec_switches = vec!["static".to_owned()];
    graph.targets.insert(library.mmake_name.clone(), library);
    for name in [
        "fixture-library-includes",
        "source-client-prerequisite",
        "runtime-prerequisite",
        "runtime-link-provider",
        "stdc-static-provider",
        "stdc-dynamic-provider",
    ] {
        graph.add_meta_rule(MetaTargetRule {
            name: name.to_owned(),
            dependencies: Vec::new(),
        });
    }
    graph.add_meta_rule(MetaTargetRule {
        name: "fixture-library-linklib".to_owned(),
        dependencies: vec![
            "fixture-library-includes".to_owned(),
            "source-client-prerequisite".to_owned(),
        ],
    });
    graph.default_link_set = vec![
        crate::graph::ResolvedDefaultLinkItem {
            name: "stdc.static".to_owned(),
            archive: "stdc-static-provider".to_owned(),
            require_absent: Vec::new(),
            require_present: vec!["nostdc".to_owned()],
        },
        crate::graph::ResolvedDefaultLinkItem {
            name: "stdc".to_owned(),
            archive: "stdc-dynamic-provider".to_owned(),
            require_absent: vec!["nostdc".to_owned()],
            require_present: Vec::new(),
        },
    ];

    let selected = graph
        .selected_dependency_closure(
            &["fixture-library-linklib".to_owned()],
            &TargetContext::default(),
            &[],
        )
        .unwrap();

    assert!(!selected.contains("fixture-library"));
    assert!(selected.contains("fixture-library-includes"));
    assert!(selected.contains("source-client-prerequisite"));
    assert!(!selected.contains("runtime-prerequisite"));
    assert!(!selected.contains("runtime-link-provider"));
    assert!(!selected.contains("stdc-static-provider"));
    assert!(!selected.contains("stdc-dynamic-provider"));

    let runtime = graph
        .selected_dependency_closure(
            &["fixture-library".to_owned()],
            &TargetContext::default(),
            &[],
        )
        .unwrap();
    assert!(runtime.contains("runtime-prerequisite"));
    assert!(runtime.contains("runtime-link-provider"));
    assert!(runtime.contains("stdc-static-provider"));
    assert!(!runtime.contains("stdc-dynamic-provider"));

    graph
        .targets
        .get_mut("fixture-library")
        .unwrap()
        .spec_switches
        .push("nostdlib".into());
    let explicit = graph
        .selected_dependency_closure(
            &["fixture-library".to_owned()],
            &TargetContext::default(),
            &[],
        )
        .unwrap();
    assert!(explicit.contains("runtime-link-provider"));
    assert!(explicit.contains("runtime-prerequisite"));
    assert!(!explicit.contains("stdc-static-provider"));
    assert!(!explicit.contains("stdc-dynamic-provider"));
}

#[test]
fn inventory_library_client_alias_does_not_select_runtime_owner() {
    let mut graph = DependencyGraph::new();
    let mut library = target("inventory-library", ModuleType::Library);
    library.genmodule_linklibs = Some(GenmoduleLinklibs {
        enabled: true,
        ..GenmoduleLinklibs::default()
    });
    library.dependencies = vec!["inventory-runtime-prerequisite".to_owned()];
    graph
        .inventory_targets
        .push(crate::ast::InventoryTargetIdentity::from(&library));
    graph.add_meta_rule(MetaTargetRule {
        name: "inventory-library-linklib".to_owned(),
        dependencies: vec!["inventory-library-includes".to_owned()],
    });
    graph.add_meta_rule(MetaTargetRule {
        name: "inventory-library-includes".to_owned(),
        dependencies: Vec::new(),
    });
    graph.add_meta_rule(MetaTargetRule {
        name: "inventory-runtime-prerequisite".to_owned(),
        dependencies: Vec::new(),
    });

    let selected = graph
        .selected_dependency_closure(
            &["inventory-library-linklib".to_owned()],
            &TargetContext::default(),
            &[],
        )
        .unwrap();

    assert!(selected.contains("inventory-library-linklib"));
    assert!(selected.contains("inventory-library-includes"));
    assert!(!selected.contains("inventory-library"));
    assert!(!selected.contains("inventory-runtime-prerequisite"));
}

#[test]
fn selected_kobj_retains_runtime_mode_for_its_module() {
    let mut graph = DependencyGraph::new();
    let mut library = target("kobj-library", ModuleType::Library);
    library.genmodule_abi = true;
    library.module_macro = Some(crate::ast::ModuleMacroForm::Full);
    graph.targets.insert(library.mmake_name.clone(), library);
    graph.add_meta_rule(MetaTargetRule {
        name: "kobj-library-kobj".to_owned(),
        dependencies: Vec::new(),
    });

    let selected = graph
        .selected_dependency_closure(
            &["kobj-library-kobj".to_owned()],
            &TargetContext::default(),
            &[],
        )
        .unwrap();
    graph
        .retain_native_selection(&selected, &TargetContext::default())
        .unwrap();

    assert!(graph.targets.contains_key("kobj-library"));
    assert!(
        graph
            .native_selected_runtime_modules
            .as_ref()
            .unwrap()
            .contains("kobj-library")
    );
    assert!(!crate::generate_cmake(&graph).contains("    CLIENTS_ONLY"));
}

#[test]
fn selected_client_archive_retains_full_source_declaration_without_runtime_arch_lane() {
    use crate::arch_endpoint_effects::{ArchEndpointEffect, ArchEndpointEffectData};

    let mut graph = DependencyGraph::new();
    let context = TargetContext {
        cpu: Some("riscv".into()),
        platform: Some("all".into()),
        ..TargetContext::default()
    };
    let mut library = target("fixture-library", ModuleType::Library);
    library.module_macro = Some(crate::ast::ModuleMacroForm::Full);
    library.source_files = vec!["runtime.c".into()];
    library.genmodule_abi = true;
    library.genmodule_linklibs = Some(GenmoduleLinklibs {
        enabled: true,
        source_files: vec!["generic-client.c".into()],
        ..GenmoduleLinklibs::default()
    });
    graph.targets.insert(library.mmake_name.clone(), library);
    graph.arch_sources.insert(
        "fixture-library".into(),
        vec![crate::arch_sources::ArchSourceDecl {
            mainmmake: "fixture-library".into(),
            maindir: None,
            modname: None,
            tag: "riscv".into(),
            dir: "arch/riscv-all/fixture".into(),
            files: vec!["runtime-arch".into()],
            linklib_files: vec!["arch-client".into()],
            extra_quote_include: None,
            include_dirs: Vec::new(),
            defines: Vec::new(),
            compile_options: Vec::new(),
            line: 1,
        }],
    );
    graph.arch_endpoint_effects.extend([
        ArchEndpointEffect {
            recipe: "arch/riscv-all/fixture/mmakefile.src".into(),
            line: 1,
            endpoint: "fixture-library-riscv".into(),
            dependencies: vec!["fixture-library-includes".into()],
            data: ArchEndpointEffectData::ArchModuleObjects {
                mainmmake: "fixture-library".into(),
                tag: "riscv".into(),
                module_sources: vec!["runtime-arch".into()],
                linklib_sources: vec!["arch-client".into()],
                directory: "arch/riscv-all/fixture".into(),
            },
        },
        ArchEndpointEffect {
            recipe: "arch/riscv-all/fixture/mmakefile.src".into(),
            line: 2,
            endpoint: "fixture-library-riscv-linklib".into(),
            dependencies: vec!["fixture-library-includes".into()],
            data: ArchEndpointEffectData::ArchClientLinklibSources {
                mainmmake: "fixture-library".into(),
                tag: "riscv".into(),
                module_sources: vec!["runtime-arch".into()],
                linklib_sources: vec!["arch-client".into()],
                directory: "arch/riscv-all/fixture".into(),
                compiler: "target".into(),
            },
        },
    ]);

    let selected = graph
        .selected_dependency_closure(&["fixture-library-riscv-linklib".into()], &context, &[])
        .unwrap();
    assert!(!selected.contains("fixture-library"));
    assert!(!selected.contains("fixture-library-riscv"));
    assert!(selected.contains("fixture-library-includes"));

    graph.retain_native_selection(&selected, &context).unwrap();

    assert_eq!(
        graph.native_selected_runtime_modules.as_ref().unwrap(),
        &BTreeSet::new()
    );
    assert_eq!(
        graph.native_selected_client_archives.as_ref().unwrap(),
        &BTreeSet::from(["fixture-library-linklib".to_owned()])
    );
    assert_eq!(
        graph.targets["fixture-library"].module_type,
        ModuleType::Library
    );
    assert_eq!(
        graph.targets["fixture-library"].module_macro,
        Some(crate::ast::ModuleMacroForm::Full)
    );
    assert_eq!(graph.targets["fixture-library"].source_files, ["runtime.c"]);
    assert_eq!(
        graph.targets["fixture-library"]
            .genmodule_linklibs
            .as_ref()
            .unwrap()
            .source_files,
        ["generic-client.c"]
    );
    assert_eq!(
        graph.arch_sources["fixture-library"][0].linklib_files,
        ["arch-client"]
    );
    assert_eq!(graph.arch_endpoint_effects.len(), 1);
    assert_eq!(
        graph.arch_endpoint_effects[0].endpoint,
        "fixture-library-riscv-linklib"
    );

    let generated = crate::generate_cmake(&graph);
    assert!(generated.contains("    CLIENTS_ONLY"));
    assert!(generated.contains("aros_record_module_macro(OWNER fixture-library FORM full)"));
    assert!(generated.contains("    GENMODULE_LINKLIBS"));
    assert!(generated.contains("    LINKLIB_SOURCES \"generic-client.c\""));
    assert!(
        generated.contains("    ARCH_LINKLIB_SOURCES \"riscv|arch/riscv-all/fixture|arch-client\"")
    );
    assert!(!generated.contains("ENDPOINT \"fixture-library-riscv\""));
}

#[test]
fn full_library_relative_archive_alias_is_independent_of_runtime_and_abi_alias() {
    let mut graph = DependencyGraph::new();
    let mut library = target("full-library", ModuleType::Library);
    library.source_files = vec!["library.c".to_owned()];
    library.genmodule_linklibs = Some(GenmoduleLinklibs {
        enabled: true,
        has_relative: true,
        ..GenmoduleLinklibs::default()
    });
    graph.targets.insert(library.mmake_name.clone(), library);
    let abi = target("abi-only", ModuleType::Abi);
    graph.targets.insert(abi.mmake_name.clone(), abi);
    graph
        .default_link_set
        .push(crate::graph::ResolvedDefaultLinkItem {
            name: "archive".to_owned(),
            archive: "default-archive".to_owned(),
            require_absent: Vec::new(),
            require_present: Vec::new(),
        });
    graph.add_meta_rule(MetaTargetRule {
        name: "default-archive".to_owned(),
        dependencies: Vec::new(),
    });

    let relative = graph
        .selected_dependency_closure(
            &["full-library-linklib-rel".to_owned()],
            &TargetContext::default(),
            &[],
        )
        .unwrap();
    assert!(relative.contains("full-library-linklib-rel"));
    assert!(relative.contains("full-library-includes"));
    assert!(!relative.contains("full-library"));
    assert!(!relative.contains("default-archive"));

    let runtime = graph
        .selected_dependency_closure(&["full-library".to_owned()], &TargetContext::default(), &[])
        .unwrap();
    assert!(runtime.contains("default-archive"));

    let abi_archive = graph
        .selected_dependency_closure(
            &["abi-only-linklib".to_owned()],
            &TargetContext::default(),
            &[],
        )
        .unwrap();
    assert!(abi_archive.contains("abi-only-linklib"));
    assert!(!abi_archive.contains("abi-only"));
    assert!(!abi_archive.contains("default-archive"));
}

#[test]
fn fetched_copy_includes_uses_the_unique_longest_owner() {
    let mut graph = DependencyGraph::new();
    graph.fetches = vec![
        fetch("broad-fetch", "${AROS_PORTS_DIR}/fixture"),
        fetch("header-fetch", "${AROS_PORTS_DIR}/fixture/source"),
    ];
    graph.copy_includes = vec![copy_includes(
        "fixture-headers",
        "${AROS_PORTS_DIR}/fixture/source/include",
    )];

    let selected = graph
        .selected_dependency_closure(
            &["fixture-headers".to_owned()],
            &TargetContext::default(),
            &[],
        )
        .unwrap();

    assert!(selected.contains("header-fetch"));
    assert!(!selected.contains("broad-fetch"));
}

#[test]
fn fetched_copy_includes_reject_selected_ties_but_ignore_unselected_ties() {
    let mut graph = DependencyGraph::new();
    graph.fetches = vec![
        fetch("first-fetch", "${AROS_PORTS_DIR}/fixture"),
        fetch("second-fetch", "${AROS_PORTS_DIR}/fixture"),
    ];
    graph.copy_includes = vec![copy_includes(
        "fixture-headers",
        "${AROS_PORTS_DIR}/fixture/include",
    )];
    graph.add_meta_rule(MetaTargetRule {
        name: "unrelated-root".to_owned(),
        dependencies: Vec::new(),
    });

    assert!(
        graph
            .selected_dependency_closure(
                &["unrelated-root".to_owned()],
                &TargetContext::default(),
                &[],
            )
            .is_ok()
    );
    assert!(
        graph
            .selected_dependency_closure(
                &["fixture-headers".to_owned()],
                &TargetContext::default(),
                &[],
            )
            .is_err()
    );
}

#[test]
fn an_arch_include_declaration_hands_its_defines_to_every_consumer_of_the_includes() {
    use crate::includes::ArchIncludeDecl;
    let mut graph = DependencyGraph::new();
    let mut consumer = target("consumer", ModuleType::Library);
    consumer.arch_modules = vec!["kernel".into()];
    let mut bystander = target("bystander", ModuleType::Library);
    bystander.arch_modules = vec!["exec".into()];
    graph.targets.insert("consumer".into(), consumer);
    graph.targets.insert("bystander".into(), bystander);
    let declaration = |dir: &str, defines: &[&str], options: &[&str]| ArchIncludeDecl {
        mainmmake: "kernel-kernel".into(),
        modname: "kernel".into(),
        pri: 10,
        tag: "esp32p4-riscv".into(),
        dir: dir.into(),
        defines: defines.iter().map(ToString::to_string).collect(),
        compile_options: options.iter().map(ToString::to_string).collect(),
    };
    graph.add_arch_decls(vec![
        declaration("arch/riscv-esp32p4/kernel", &[], &[]),
        declaration("", &["P4_BOARD_FIXTURE=1"], &["-Wno-unused-function"]),
        // A repeat of the same fact must not repeat the definition.
        declaration("", &["P4_BOARD_FIXTURE=1"], &[]),
    ]);
    graph.resolve_arch_includes();

    let consumer = &graph.targets["consumer"];
    assert_eq!(
        consumer.arch_includes,
        [(
            "esp32p4-riscv".to_owned(),
            "arch/riscv-esp32p4/kernel".to_owned()
        )]
    );
    assert_eq!(
        consumer.arch_defines,
        [("esp32p4-riscv".to_owned(), "P4_BOARD_FIXTURE=1".to_owned())]
    );
    assert_eq!(
        consumer.arch_compile_options,
        [(
            "esp32p4-riscv".to_owned(),
            "-Wno-unused-function".to_owned()
        )]
    );
    // A module that did not ask for the kernel includes does not get them.
    let bystander = &graph.targets["bystander"];
    assert!(bystander.arch_defines.is_empty() && bystander.arch_includes.is_empty());
    let cmake = crate::generator::generate_cmake(&graph);
    assert!(cmake.contains("ARCH_DEFINES \"esp32p4-riscv|P4_BOARD_FIXTURE=1\""));
}

#[test]
fn a_private_library_client_archive_is_not_reachable_by_a_bare_link_name() {
    use crate::ast::GenmoduleLinklibs;
    let private = "${AROS_BUILD_DIR}/gen/workbench/plugins".to_owned();
    let mut graph = DependencyGraph::new();
    let mut provider = target("suffixed-lib", ModuleType::Library);
    provider.target_name = "MUI".into();
    provider.genmodule_linklibs = Some(GenmoduleLinklibs {
        enabled: true,
        inputs_exact: true,
        ..GenmoduleLinklibs::default()
    });
    provider.linklib_output_dir = Some(private.clone());
    graph.add_target(provider);
    let mut bare = target("bare-consumer", ModuleType::Program);
    bare.link_options = vec!["-lMUI".into()];
    graph.add_target(bare);
    let mut searched = target("searched-consumer", ModuleType::Program);
    searched.link_options = vec![format!("-L{private}"), "-lMUI".into()];
    graph.add_target(searched);

    let unresolved = graph.resolve_use_libs();
    // Make never put this archive in the SDK, so a bare -lMUI has nothing to
    // find there; only the consumer that names the directory reaches it.
    assert_eq!(unresolved.len(), 1, "{unresolved:#?}");
    assert!(
        unresolved[0]
            .contains("bare-consumer link option -lMUI has no public or matching private archive"),
        "{unresolved:#?}"
    );
    assert!(graph.meta_targets["searched-consumer"].contains("suffixed-lib-linklib"));
}

#[test]
fn profile_excludes_only_unreferenced_foreign_operations() {
    let mut graph = DependencyGraph::new();
    let ctx = TargetContext {
        cpu: Some("arm".into()),
        platform: Some("raspi".into()),
        ..Default::default()
    };
    let foreign = diagnostic(Some("foreign-tool")).with_location(aros_common::SourceLocation::new(
        "arch/all-pc/tools/mmakefile.src",
    ));
    let mut failures = vec![foreign.clone(), diagnostic(None)];
    assert_eq!(
        graph.partition_profile_failures(&ctx, &mut failures).len(),
        1
    );
    assert_eq!(failures.len(), 1);
    for (name, dependency) in [("root", "middle"), ("middle", "foreign-tool")] {
        graph.add_meta_rule(MetaTargetRule {
            name: name.into(),
            dependencies: vec![dependency.into()],
        });
    }
    let mut failures = vec![foreign.clone()];
    assert!(
        graph
            .partition_profile_failures(&ctx, &mut failures)
            .is_empty()
    );
    assert!(
        failures[0]
            .message
            .contains("root -> middle -> foreign-tool")
    );
    let error = graph
        .selected_dependency_closure(&["root".into()], &ctx, &[foreign])
        .unwrap_err()
        .to_string();
    assert!(error.contains("root -> middle -> foreign-tool"), "{error}");
}

#[test]
fn explicit_sdk_aggregate_promotes_only_unique_default_archives() {
    for (root, eligible, duplicate, expected) in [
        ("linklibs", true, false, true),
        ("core-linklibs", true, false, true),
        ("private", true, false, false),
        ("linklibs", false, false, false),
        ("linklibs", true, true, false),
    ] {
        let mut graph = DependencyGraph::new();
        for name in if duplicate {
            vec!["one", "two"]
        } else {
            vec!["one"]
        } {
            let mut item = target(name, ModuleType::LinkLib);
            item.target_name = "sample".into();
            item.canonical_linklib_eligible = eligible;
            item.source_files = vec!["input".into()];
            graph.targets.insert(name.into(), item);
        }
        graph
            .explicit_meta_edges
            .insert((root.into(), "one".into()));
        let _ = graph.resolve_use_libs();
        assert_eq!(
            graph.targets["one"].canonical_linklib_output, expected,
            "{root}, {eligible}, {duplicate}"
        );
    }
}

#[test]
fn archive_members_stop_at_real_producers_and_follow_only_selected_edges() {
    let mut graph = DependencyGraph::new();
    for id in ["selected", "other", "internal"] {
        let mut item = target(id, ModuleType::LinkLib);
        item.target_name = id.into();
        item.canonical_linklib_eligible = true;
        item.source_files = vec!["unit".into()];
        graph.targets.insert(id.into(), item);
    }
    for (a, b) in [
        ("core-linklibs", "lane-${AROS_TOOLCHAIN}"),
        ("lane-llvm", "core-linklibs"),
        ("lane-llvm", "selected"),
        ("lane-gnu", "other"),
        ("selected", "internal"),
    ] {
        graph.explicit_meta_edges.insert((a.into(), b.into()));
    }
    graph.bind_explicit_meta_provenance(&crate::TargetContext {
        toolchain: Some("llvm".into()),
        ..Default::default()
    });
    let _ = graph.resolve_use_libs();
    assert!(graph.targets["selected"].canonical_linklib_output);
    assert!(!graph.targets["internal"].canonical_linklib_output);
    assert!(!graph.targets["other"].canonical_linklib_output);
}

#[test]
fn binary_object_requires_exact_producer_and_ordered_native_link() {
    use crate::{dirs::DirVars, literal_objects::collect_from_snapshot, make_vars::collect_vars};
    use aros_common::native_build_contract::NativeMediaLayout;
    let mut policy = native_contract_with_link_libraries(&[]);
    policy
        .make_variables
        .insert("TARGET_GCC_VER".into(), "9".into());
    policy.media.layout = NativeMediaLayout::Embedded {
        application_slots: ["one".into(), "two".into()],
        ota_metadata: "meta".into(),
        recovery_partition: "backup".into(),
        bsp_section: ".assets".into(),
        flash_bytes: 1,
        partition_table_offset: 0,
        image_limit_bytes: 1,
    };
    let source = r#"DATA := $(GENDIR)/misc/picture.o
$(DATA): $(TARGETDIR)/fixture.pkg $(SRCDIR)/kernel/makefile.src
	%mkdirs_q $(GENDIR)/misc
	@$(TARGET_OBJCOPY) -I binary -O elf32-littleriscv -B riscv --rename-section .data=.assets,alloc,load,readonly,data,contents "$<" "$@"
$(GENDIR)/misc/start.elf: $(DATA) $(SRCDIR)/kernel/linker.lds $(SRCDIR)/kernel/check.sh
	%mkdirs_q $(GENDIR)/misc
	@$(KERNEL_LD) -Map $(GENDIR)/misc/start.map -T $(SRCDIR)/kernel/linker.lds -o $@ $(filter %.o,$^) -L$(AROS_LIB) -L$(CROSSTOOLSDIR)/lib/gcc/riscv-aros/9 -lgcc
	@$(SHELL) $(SRCDIR)/kernel/check.sh "$(TARGET_OBJDUMP)" "$@"
"#;
    let dirs =
        DirVars::from_config_text("GENDIR := $(TARGETDIR)/gen\nAROS_LIB := $(TARGETDIR)/lib\n");
    let parse = |text: &str| {
        let mut link = None;
        let (_, errors) = collect_from_snapshot(
            &collect_vars(text),
            &dirs,
            std::path::Path::new("."),
            std::path::Path::new("kernel"),
            None,
            text,
            Some((&policy, &mut link)),
        );
        link.ok_or(errors)
    };
    let mut graph = DependencyGraph::new();
    add_empty_native_package(&mut graph);
    graph.embedded_links.push(parse(source).unwrap());
    graph
        .native_contract_roots(&policy, &native_context())
        .unwrap();
    let mut other = graph.packages[0].clone();
    other.mmake = "another-package".into();
    other.output.make_ascii_uppercase();
    for (arch, accepted) in [
        ("x86_64-pc", true),
        ("riscv64-sbi", true),
        ("riscv-esp32p4", false),
        ("riscv-native", false),
        ("all-native", false),
        ("", false),
    ] {
        other.arch = arch.into();
        other.file = if arch.is_empty() {
            "portable/mmakefile.src".into()
        } else {
            format!("arch/{arch}/boot/mmakefile.src")
        };
        graph.packages.push(other.clone());
        assert_eq!(
            graph
                .native_contract_roots(&policy, &native_context())
                .is_ok(),
            accepted,
            "competing producer in {arch:?}"
        );
        graph.packages.pop();
    }
    other.mmake.clone_from(&graph.packages[0].mmake);
    other.arch = "x86_64-pc".into();
    other.file = "arch/x86_64-pc/boot/mmakefile.src".into();
    graph.packages.push(other);
    assert!(
        graph
            .native_contract_roots(&policy, &native_context())
            .is_err()
    );
    graph.packages.pop();
    graph.packages[0].output.push_str(".other");
    assert!(
        graph
            .native_contract_roots(&policy, &native_context())
            .is_err()
    );
    for (from, to) in [
        ("-I binary", "-I elf"),
        ("elf32-littleriscv", "elf64-littleriscv"),
        ("start.elf", "../start.elf"),
        ("DATA :=", "KERNEL_LD := other\nDATA :="),
        (".assets", ".wrong"),
        ("readonly,", ""),
        ("-lgcc", "-lother"),
        ("$(filter %.o,$^)", "$^"),
        ("check.sh", "extra.sh"),
        ("$(DATA) $(SRCDIR)", "$(DATA) $(DATA) $(SRCDIR)"),
        ("picture.o", "../picture.o"),
        ("$(KERNEL_LD)", "$(LD)"),
        ("-o $@", "-o $@ ; true"),
        ("$(SHELL)", "$(NOP)"),
    ] {
        assert!(source.contains(from));
        assert!(parse(&source.replace(from, to)).is_err(), "accepted {to}");
    }
}

#[test]
fn fallback_include_tag_does_not_select_an_arch_object_producer() {
    for active in [false, true] {
        let mut graph = DependencyGraph::new();
        let mut module = target("demo", ModuleType::Resource);
        module.arch_sources.push((
            "native".into(),
            "arch/all-native/demo".into(),
            vec!["shared".into()],
        ));
        module
            .arch_includes
            .push(("native".into(), "headers".into()));
        graph.add_target(module);
        let mut selected = BTreeSet::from(["demo".into()]);
        if active {
            selected.insert("demo-native".into());
        }
        graph
            .retain_native_selection(&selected, &native_context())
            .unwrap();
        let module = &graph.targets["demo"];
        assert_eq!(module.arch_sources.len(), usize::from(active));
        assert_eq!(module.arch_includes.len(), 1);
    }
}
