use super::{generate_cmake, generated_header};
use crate::ast::{CopyDirectoryDecl, MetaTargetRule, PythonGeneratorJob, PythonOutputsDecl};
use crate::catalogs::CatalogDecl;
use crate::copy_includes::CopyIncludesDecl;
use crate::dirs::DirVars;
use crate::fetch::FetchDecl;
use crate::graph::DependencyGraph;
use crate::icons::IconTarget;
use crate::packages::{PackageDecl, ResolvedPackageMember};
use crate::parse_mmakefile_with_dirs;
use crate::testing::TempTree;
use std::fs;

#[test]
fn literal_object_generation_preserves_order_and_shared_ownership() {
    use crate::literal_objects::{LiteralObjectDecl, LiteralObjectGroupDecl};
    let object = LiteralObjectDecl {
        source: "${AROS_SOURCE_DIR}/compiler/local/entry.c".into(),
        output: "${AROS_BUILD_DIR}/gen/compiler/local/entry.o".into(),
        language: "C".into(),
        arguments: vec!["-DX=1".into(), "-UX".into(), "-DX=2".into(), "-DX=2".into()],
        aggregate_isa: None,
        dependency: None,
        line: 1,
    };
    let mut graph = DependencyGraph::new();
    for owner in ["entry-all", "entry-quick"] {
        graph.literal_object_groups.push(LiteralObjectGroupDecl {
            owner: owner.into(),
            file: "compiler/local/mmakefile.src".into(),
            line: 5,
            objects: vec![object.clone()],
        });
    }
    let generated = generate_cmake(&graph);
    assert_eq!(generated.matches("aros_compile_literal_object(").count(), 1);
    assert_eq!(generated.matches("aros_literal_object_group(").count(), 2);
    assert!(
        generated.contains("\"-DX=1\"\n        \"-UX\"\n        \"-DX=2\"\n        \"-DX=2\""),
        "{generated}"
    );
    assert!(!generated.contains("${AROS_SOURCE_DIR}/${AROS_SOURCE_DIR}"));
    graph.literal_object_groups[1].objects[0]
        .arguments
        .push("-g".into());
    assert!(generate_cmake(&graph).contains("Conflicting literal object ownership"));
    graph.literal_object_groups[1].objects[0] = object.clone();
    graph.literal_object_groups[1].objects[0].output = object.output.to_ascii_uppercase();
    assert!(generate_cmake(&graph).contains("Conflicting literal object ownership"));
}

#[test]
fn source_dependency_generation_precedes_compile_and_keeps_independent_arguments() {
    use crate::literal_objects::{
        LiteralDependencyDecl, LiteralObjectDecl, LiteralObjectGroupDecl,
    };
    let object = LiteralObjectDecl {
        source: "${AROS_SOURCE_DIR}/arch/example/unit.c".into(),
        output: "${AROS_BUILD_DIR}/gen/example/unit.o".into(),
        language: "C".into(),
        arguments: vec!["-DCOMPILE_CONTEXT=1".into(), "-O2".into()],
        aggregate_isa: None,
        dependency: Some(LiteralDependencyDecl {
            output: "${AROS_BUILD_DIR}/gen/example/unit.d".into(),
            arguments: vec!["-DDEPENDENCY_CONTEXT=1".into()],
        }),
        line: 7,
    };
    let mut graph = DependencyGraph::new();
    for owner in ["unit-all", "unit-quick"] {
        graph.literal_object_groups.push(LiteralObjectGroupDecl {
            owner: owner.into(),
            file: "arch/example/mmakefile.src".into(),
            line: 6,
            objects: vec![object.clone()],
        });
    }
    let generated = generate_cmake(&graph);
    assert_eq!(
        generated
            .matches("aros_generate_literal_dependencies(")
            .count(),
        1
    );
    assert_eq!(generated.matches("aros_compile_literal_object(").count(), 1);
    let dependency_start = generated
        .find("aros_generate_literal_dependencies(")
        .unwrap();
    let object_start = generated.find("aros_compile_literal_object(").unwrap();
    assert!(dependency_start < object_start);
    let dependency_call = &generated[dependency_start..object_start];
    assert!(dependency_call.contains("OBJECT_OUTPUT \"${AROS_BUILD_DIR}/gen/example/unit.o\""));
    assert!(dependency_call.contains("\"-DDEPENDENCY_CONTEXT=1\""));
    assert!(!dependency_call.contains("COMPILE_CONTEXT"));
    let compile_call = generated[object_start..]
        .split("aros_literal_object_group(")
        .next()
        .unwrap();
    assert!(
        compile_call.contains("SOURCE_DEPENDENCY_OUTPUT \"${AROS_BUILD_DIR}/gen/example/unit.d\"")
    );
    assert!(compile_call.contains("\"-DCOMPILE_CONTEXT=1\""));
    assert!(!compile_call.contains("DEPENDENCY_CONTEXT"));
    graph.literal_object_groups[1].objects[0]
        .dependency
        .as_mut()
        .unwrap()
        .arguments
        .push("-DX=1".into());
    assert!(generate_cmake(&graph).contains("Conflicting literal object ownership"));
    let mut conflicting = object;
    conflicting.output = "${AROS_BUILD_DIR}/gen/example/unit.o.o".into();
    conflicting.dependency.as_mut().unwrap().output =
        "${AROS_BUILD_DIR}/gen/example/unit.o.d".into();
    graph.literal_object_groups[1].objects[0] = conflicting;
    assert!(generate_cmake(&graph).contains("Conflicting literal object ownership"));
}

#[test]
fn sdk_objects_share_one_owner_but_conflicting_outputs_fail_without_selection() {
    use crate::sdk_objects::{SdkObjectDecl, SdkObjectGroupDecl};
    let object = SdkObjectDecl {
        companion_cpu: None,
        source: "compiler/local/start.c".into(),
        intermediate: "${AROS_GENERATED_DIR}/compiler/local/start.o".into(),
        output: "${AROS_DEVELOPER_LIB_DIR}/start.o".into(),
        language: "C".into(),
        defines: vec!["FEATURE=1".into()],
        undefines: vec![],
        options: vec!["-Wall".into()],
        includes: vec!["${AROS_SOURCE_DIR}/compiler/local".into()],
        line: 12,
    };
    let mut graph = DependencyGraph::new();
    for owner in ["sdk-all", "sdk-quick"] {
        graph.sdk_object_groups.push(SdkObjectGroupDecl {
            owner: owner.into(),
            file: "compiler/local/mmakefile.src".into(),
            line: 8,
            objects: vec![object.clone()],
        });
    }
    let cmake = generate_cmake(&graph);
    assert_eq!(cmake.matches("aros_compile_sdk_object(").count(), 1);
    assert_eq!(cmake.matches("aros_sdk_object_group(").count(), 2);
    assert!(cmake.contains("DEFINES\n        \"FEATURE=1\""));
    assert!(cmake.contains("SOURCE \"${AROS_SOURCE_DIR}/compiler/local/start.c\""));
    assert!(
        cmake.find("aros_compile_sdk_object(").unwrap()
            < cmake.find("aros_sdk_object_group(").unwrap()
    );

    // The real source collector already renders this configured root. Do not
    // prepend it a second time as happened with source-relative-only fixtures.
    for group in &mut graph.sdk_object_groups {
        group.objects[0].source = "${AROS_SOURCE_DIR}/compiler/local/start.c".into();
    }
    let configured = generate_cmake(&graph);
    assert!(configured.contains("SOURCE \"${AROS_SOURCE_DIR}/compiler/local/start.c\""));
    assert!(!configured.contains("${AROS_SOURCE_DIR}/${AROS_SOURCE_DIR}"));

    graph.sdk_object_groups[1].objects[0]
        .defines
        .push("OTHER=1".into());
    let refused = generate_cmake(&graph);
    assert!(refused.starts_with("message(FATAL_ERROR "));
    assert!(refused.contains("Conflicting SDK object ownership"));
    assert!(!refused.contains("aros_compile_sdk_object("));

    graph.sdk_object_groups[1].objects[0] = object;
    graph.sdk_object_groups[1].objects[0].output = "${AROS_DEVELOPER_LIB_DIR}/START.o".into();
    assert!(generate_cmake(&graph).starts_with("message(FATAL_ERROR "));
}

#[test]
fn program_startup_opt_out_is_preserved_in_generated_cmake() {
    let tree = TempTree::new();
    let module = tree.0.join("workbench/example");
    fs::create_dir_all(&module).unwrap();
    for stem in ["default", "custom", "grouped"] {
        fs::write(module.join(format!("{stem}.c")), "").unwrap();
    }
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "%build_prog mmake=default progname=Default files=default\n\
         %build_prog mmake=custom progname=Custom files=custom usestartup=no\n\
         %build_progs mmake=grouped files=grouped usestartup=no\n",
    )
    .unwrap();
    let parsed = parse_mmakefile_with_dirs(&file, &tree.0, &DirVars::load(&tree.0)).unwrap();
    assert!(
        parsed.skipped_programs.is_empty(),
        "{:?}",
        parsed.skipped_programs
    );
    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        graph.add_target(target);
    }
    let cmake = generate_cmake(&graph);
    let default = cmake
        .split("MMAKE_ID default")
        .nth(1)
        .unwrap()
        .split(')')
        .next()
        .unwrap();
    let custom = cmake
        .split("MMAKE_ID custom")
        .nth(1)
        .unwrap()
        .split(')')
        .next()
        .unwrap();
    let grouped = cmake
        .split("MMAKE_ID grouped")
        .nth(1)
        .unwrap()
        .split(')')
        .next()
        .unwrap();
    assert!(!default.contains("NO_STARTUP"));
    assert!(custom.contains("NO_STARTUP"));
    assert!(grouped.contains("NO_STARTUP"));
}

#[test]
fn explicit_host_link_options_replace_defaults_and_expand_once() {
    let tree = TempTree::new();
    let module = tree.0.join("tools/example");
    fs::create_dir_all(&module).unwrap();
    fs::write(module.join("tool.c"), "int main(void) { return 0; }").unwrap();
    let file = module.join("mmakefile.src");
    fs::write(&file, r#"HOST_LDFLAGS := -ldefault
USER_LDFLAGS := -L$(CROSSTOOLSDIR)/lib -lselected
%build_prog mmake=host-tool progname=HostTool files=tool compiler=host ldflags="$(USER_LDFLAGS) -g3" targetdir=$(TOOLDIR)
"#).unwrap();
    let parsed = parse_mmakefile_with_dirs(&file, &tree.0, &DirVars::load(&tree.0)).unwrap();
    assert!(
        parsed.skipped_programs.is_empty(),
        "{:?}",
        parsed.skipped_programs
    );
    let target = &parsed.targets[0];
    assert_eq!(
        target.host_link_options,
        ["-L${AROS_HOST_TOOL_DIR}/lib", "-lselected", "-g3"]
    );
    assert!(target.driver_link_options.is_empty());
}

#[test]
fn host_program_compiler_role_and_dependencies_survive_cmake_generation() {
    let tree = TempTree::new();
    let module = tree.0.join("tools/example");
    fs::create_dir_all(&module).unwrap();
    fs::write(module.join("host_tool.c"), "int main(void) { return 0; }\n").unwrap();
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "USER_INCLUDES := -I$(GENINCDIR)\n\
         USER_CPPFLAGS := -DDECLARED_CPP_FLAG=1\n\
         USER_CFLAGS := -DDECLARED_C_FLAG=1\n\
         USER_LDFLAGS := -Wl,--declared-link-flag\n\
         HOST_LDFLAGS := -L$(CROSSTOOLSDIR)/lib -lhostarchive -lm\n\
         HOST_ISA_LDFLAGS := -Wl,--host-isa-flag\n\
         TARGET_ISA_LDFLAGS := -Wl,--target-isa-flag\n\
         %build_prog mmake=fixture-host-tool progname=HostTool files=host_tool \\
             compiler=host usehostlibs=hostmath targetdir=$(AROSDIR)/$(CURDIR) \\
             cppflags=\"-I$(SRCDIR)/$(CURDIR)/include -idirafter $(AROS_INCLUDES)\" \\
             cflags=\"$(HOST_CFLAGS) -std=gnu11\"\n\
         #MM fixture-host-tool : fixture-host-prerequisite\n",
    )
    .unwrap();
    let parsed = parse_mmakefile_with_dirs(&file, &tree.0, &DirVars::load(&tree.0)).unwrap();
    assert!(
        parsed.skipped_programs.is_empty(),
        "{:?}",
        parsed.skipped_programs
    );
    let target = parsed.targets.first().expect("host program target");
    assert!(target.host_compiler);
    assert_eq!(target.host_link_libs, ["hostmath"]);
    assert_eq!(
        target.host_link_options,
        ["-L${AROS_HOST_TOOL_DIR}/lib", "-lhostarchive", "-lm"]
    );
    assert_eq!(
        target.compile_options,
        [
            "-I${AROS_SOURCE_DIR}/tools/example/include",
            "-idirafter",
            "${AROS_SDK_INCLUDE_DIR}",
            "-std=gnu11"
        ]
    );
    assert_eq!(target.isa_link_options, ["-Wl,--host-isa-flag"]);
    assert_eq!(
        target.target_dir.as_deref(),
        Some("${AROS_BUILD_DIR}/SYS/tools/example")
    );

    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        graph.add_target(target);
    }
    graph.meta_targets.insert(
        "fixture-host-tool".into(),
        ["fixture-host-prerequisite".into()].into(),
    );
    graph.meta_targets.insert(
        "fixture-host-prerequisite".into(),
        std::collections::HashSet::new(),
    );
    let cmake = generate_cmake(&graph);
    let host_call = cmake
        .split("aros_add_program(\n    TARGET HostTool\n    MMAKE_ID fixture-host-tool")
        .nth(1)
        .expect("generated host program call");
    let host_call = host_call.split(")\n").next().unwrap();
    for expected in [
        "HOST_COMPILER",
        "INSTALL_DIR \"${AROS_BUILD_DIR}/SYS/tools/example\"",
        "HOST_LIBS \"hostmath\"",
        "HOST_LINK_OPTIONS \"-L${AROS_HOST_TOOL_DIR}/lib\" \"-lhostarchive\" \"-lm\"",
        "COMPILE_OPTIONS \"-I${AROS_SOURCE_DIR}/tools/example/include\" \"-idirafter\" \"${AROS_SDK_INCLUDE_DIR}\" \"-std=gnu11\"",
        "INCLUDES \"${CMAKE_BINARY_DIR}/GENINCDIR\"",
        "DEFINES \"DECLARED_CPP_FLAG=1\" \"DECLARED_C_FLAG=1\"",
        "DRIVER_LINK_OPTIONS \"-Wl,--declared-link-flag\"",
        "ISA_LINK_OPTIONS \"-Wl,--host-isa-flag\"",
    ] {
        assert!(
            host_call.contains(expected),
            "missing {expected}:\n{host_call}"
        );
    }
    assert!(!host_call.contains("--target-isa-flag"), "{host_call}");
    assert!(
        cmake.contains("aros_add_target_dependency(\"fixture-host-tool\" \"${dep}\")"),
        "host target lost its MetaMake dependency edge:\n{cmake}"
    );
}

#[test]
fn quote_only_directories_surround_the_builder_call() {
    let tree = TempTree::new();
    let module = tree.0.join("fixture");
    fs::create_dir_all(&module).unwrap();
    fs::write(module.join("demo.c"), "int main(void) { return 0; }\n").unwrap();
    let file = module.join("mmakefile.src");
    let generate = |includes: &str| {
        fs::write(
            &file,
            format!(
                "USER_INCLUDES := {includes}\n\
                 %build_prog mmake=fixture-demo progname=Demo files=demo\n"
            ),
        )
        .unwrap();
        let parsed = parse_mmakefile_with_dirs(&file, &tree.0, &DirVars::load(&tree.0)).unwrap();
        let mut graph = DependencyGraph::new();
        for target in parsed.targets {
            graph.add_target(target);
        }
        generate_cmake(&graph)
    };

    let cmake = generate("-I$(SRCDIR)/include -iquote $(SRCDIR)/private");
    let call = cmake
        .split("set(AROS_QUOTE_INCLUDES \"${AROS_SOURCE_DIR}/private\")\naros_add_program(")
        .nth(1)
        .and_then(|rest| rest.split("\n)\nunset(AROS_QUOTE_INCLUDES)\n").next())
        .unwrap_or_else(|| panic!("the call is not enclosed:\n{cmake}"));
    assert!(
        call.contains("INCLUDES \"${AROS_SOURCE_DIR}/include\" \"${AROS_SOURCE_DIR}/private\""),
        "{call}"
    );
    assert!(!generate("-I$(SRCDIR)/include").contains("AROS_QUOTE_INCLUDES"));

    let late = generate("-I$(SRCDIR)/include -idirafter $(SRCDIR)/copies");
    assert!(
        late.contains("set(AROS_LATE_INCLUDES \"${AROS_SOURCE_DIR}/copies\")\naros_add_program(")
            && late.contains("\n)\nunset(AROS_LATE_INCLUDES)\n"),
        "{late}"
    );
    assert!(!late.contains("AROS_QUOTE_INCLUDES"));
}

#[test]
fn module_macro_metadata_precedes_each_concrete_builder_without_inference() {
    let tree = TempTree::new();
    let module = tree.0.join("arch/all-pc/module-forms");
    fs::create_dir_all(&module).unwrap();
    for source in ["full", "runtime", "simple", "program"] {
        fs::write(module.join(format!("{source}.c")), "").unwrap();
    }
    for source in ["extra_cpp.cpp", "extra_objc.m", "extra_asm.S"] {
        fs::write(module.join(source), "").unwrap();
    }
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "ifeq ($(ARCH),amiga)\nVERSION := amiga\nendif\n\
         %build_module mmake=full modname=full modtype=library version=$(VERSION) files=full cxxfiles=extra_cpp objcfiles=extra_objc asmfiles=extra_asm\n\
         %build_module_library mmake=runtime modname=runtime modtype=library files=runtime\n\
         %build_module_abi mmake=abi modname=abi modtype=library\n\
         %build_module mmake=handler modname=handler modtype=handler files=full\n\
         %build_module mmake=custom modname=custom modtype=resource files=full nostartup=no version=$(AROS_TARGET_PLATFORM)\n\
         %build_module_simple mmake=simple modname=simple modtype=library files=simple\n\
         %build_prog mmake=program progname=program files=program\n",
    )
    .unwrap();
    let parsed = crate::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &DirVars::load(&tree.0),
        &crate::testing::target_context("riscv", "esp32p4", "smp"),
    )
    .unwrap();
    assert!(
        parsed.skipped_programs.is_empty(),
        "{:?}",
        parsed.skipped_programs
    );
    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        graph.add_target(target);
    }

    let cmake = generate_cmake(&graph);
    assert_eq!(cmake.matches("aros_attach_resident_entry(").count(), 2);
    for expected in [
        "aros_record_module_macro(OWNER custom FORM full VERSION_EXTRA \"esp32p4-riscv\")",
        "aros_attach_resident_entry(\"full\")",
        "aros_attach_resident_entry(\"runtime\")",
        "aros_record_module_macro(OWNER full FORM full)\naros_add_library(\n    TARGET full\n    MMAKE_ID full\n",
        "aros_record_module_macro(OWNER runtime FORM runtime-only)\naros_add_library(\n    TARGET runtime\n    MMAKE_ID runtime\n",
        "aros_record_module_macro(OWNER abi FORM abi-only)\naros_add_module_abi(\n    TARGET abi\n    MMAKE_ID abi\n",
        "aros_record_module_macro(OWNER simple FORM simple)\naros_add_module_simple(\n    TARGET simple\n    MMAKE_ID simple\n",
    ] {
        assert!(
            cmake.contains(expected),
            "missing adjacent builder metadata:\n{expected}\n{cmake}"
        );
    }
    assert!(
        cmake.contains("aros_add_program(\n    TARGET program\n    MMAKE_ID program\n"),
        "ordinary target builder disappeared:\n{cmake}"
    );
    assert!(
        !cmake.contains("aros_record_module_macro(OWNER program"),
        "ordinary program acquired module-macro metadata:\n{cmake}"
    );
    for owner in ["full", "runtime", "simple"] {
        assert!(cmake.contains(&format!(
            ")\naros_record_module_kobj_sources(\n    OWNER {owner}\n"
        )));
    }
    for owner in ["abi", "program"] {
        assert!(!cmake.contains(&format!(
            "aros_record_module_kobj_sources(\n    OWNER {owner}\n"
        )));
    }
    let full_groups = cmake
        .split("aros_record_module_kobj_sources(\n    OWNER full\n")
        .nth(1)
        .unwrap()
        .split(")\n")
        .next()
        .unwrap();
    for expected in [
        "    SOURCES \"full\"\n",
        "    CXX_SOURCES \"extra_cpp\"\n",
        "    OBJC_SOURCES \"extra_objc\"\n",
        "    ASM_SOURCES \"extra_asm\"\n",
    ] {
        assert!(full_groups.contains(expected), "{full_groups}");
    }
}

#[test]
fn native_kobj_scope_json_preserves_uncertainty_and_literal_make_references() {
    let tree = TempTree::new();
    fs::write(tree.0.join("body.c"), "int body;\n").unwrap();
    let file = tree.0.join("mmakefile.src");
    fs::write(
        &file,
        "USER_LDFLAGS := -static -static\n\
         USER_OBJS = ${MISSING_OBJECT}\n\
         ifeq ($(UNKNOWN_SELECTION),yes)\nUSER_OBJS += unknown.o\nendif\n\
         %build_module_simple mmake=fixture modname=fixture modtype=library files=body\n",
    )
    .unwrap();
    let parsed = crate::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &DirVars::load(&tree.0),
        &crate::testing::target_context("x86_64", "pc", ""),
    )
    .unwrap();
    let inputs = parsed.targets[0].kobj_scoped_inputs.as_ref().unwrap();
    let exact_json = serde_json::to_string(inputs).unwrap();
    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        graph.add_target(target);
    }
    let cmake = generate_cmake(&graph);
    let expected = format!(
        "aros_record_module_kobj_inputs(\n    OWNER fixture\n    JSON {}\n)",
        super::cmake_literal_arg(&exact_json),
    );
    assert!(cmake.contains(&expected), "{cmake}");
    assert!(expected.contains("unresolved"));
    assert!(expected.contains("\\${MISSING_OBJECT}"));
    assert!(expected.contains("-static\\\",\\\"-static"));
    assert!(
        cmake.find("aros_record_module_kobj_sources(\n    OWNER fixture")
            < cmake.find("aros_record_module_kobj_inputs(\n    OWNER fixture")
    );
}

#[test]
fn detached_programs_preserve_the_declared_startup_contract() {
    let tree = TempTree::new();
    let module = tree.0.join("workbench/example");
    fs::create_dir_all(&module).unwrap();
    fs::write(module.join("command.c"), "").unwrap();
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "DETACH := yes\n\
         %build_prog mmake=detached progname=Detached files=command detach=$(DETACH)\n\
         %build_progs mmake=grouped files=command detach=yes\n\
         %build_prog mmake=ordinary progname=Ordinary files=command detach=no\n\
         %build_prog mmake=custom progname=Custom files=command detach=yes usestartup=no\n\
         %build_prog mmake=unknown progname=Unknown files=command detach=$(UNRESOLVED)\n",
    )
    .unwrap();
    let parsed = parse_mmakefile_with_dirs(&file, &tree.0, &DirVars::load(&tree.0)).unwrap();
    assert_eq!(parsed.skipped_programs.len(), 1);
    assert!(parsed.skipped_programs[0].contains("detach"));
    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        assert_eq!(
            target.detach,
            matches!(
                target.mmake_name.as_str(),
                "detached" | "grouped" | "custom"
            )
        );
        graph.add_target(target);
    }
    let cmake = generate_cmake(&graph);
    for (identity, expected) in [
        ("detached", true),
        ("grouped", true),
        ("ordinary", false),
        ("custom", true),
    ] {
        let declaration = cmake
            .split(&format!("MMAKE_ID {identity}\n"))
            .nth(1)
            .unwrap()
            .split(")\n")
            .next()
            .unwrap();
        assert_eq!(
            declaration.contains("    DETACH\n"),
            expected,
            "{declaration}"
        );
    }
}

#[test]
fn runtime_header_selection_keeps_compile_and_link_provenance_separate() {
    let tree = TempTree::new();
    let module = tree.0.join("workbench/example");
    fs::create_dir_all(&module).unwrap();
    fs::write(module.join("command.c"), "").unwrap();
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "USER_CFLAGS := -noposixc\n\
         %build_prog mmake=standard progname=Standard files=command\n\
         USER_CFLAGS :=\n\
         USER_LDFLAGS := -noposixc\n\
         %build_prog mmake=linkonly progname=LinkOnly files=command\n",
    )
    .unwrap();
    let parsed = crate::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &DirVars::load(&tree.0),
        &crate::TargetContext::default(),
    )
    .unwrap();
    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        if target.mmake_name == "standard" {
            assert_eq!(target.compile_options, ["-noposixc"]);
            assert!(target.spec_switches.is_empty());
        } else if target.mmake_name == "linkonly" {
            assert!(target.compile_options.is_empty());
            assert_eq!(target.spec_switches, ["noposixc"]);
        }
        graph.add_target(target);
    }
    let cmake = generate_cmake(&graph);
    assert_eq!(cmake.matches("COMPILE_OPTIONS \"-noposixc\"").count(), 1);
}

#[test]
fn module_config_override_is_emitted_before_its_module() {
    let tree = TempTree::new();
    let module = tree.0.join("arch/all-pc/hpet");
    fs::create_dir_all(&module).unwrap();
    fs::write(module.join("hpet_init.c"), "").unwrap();
    fs::write(
        module.join("hpet.conf"),
        "##begin config\nlibbase HPETBase\n##end config\n",
    )
    .unwrap();
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "%build_module mmake=kernel-pc-hpet modname=hpet modtype=resource \
         conffile=$(SRCDIR)/rom/kernel/clocksource.conf \
         confoverride=hpet.conf files=hpet_init\n",
    )
    .unwrap();
    let parsed = parse_mmakefile_with_dirs(&file, &tree.0, &DirVars::load(&tree.0)).unwrap();
    let target = parsed
        .targets
        .iter()
        .find(|target| target.mmake_name == "kernel-pc-hpet")
        .unwrap();
    assert_eq!(
        target.config_override_file.as_deref(),
        Some("${AROS_SOURCE_DIR}/arch/all-pc/hpet/hpet.conf")
    );
    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        graph.add_target(target);
    }
    let cmake = generate_cmake(&graph);
    let override_at = cmake
        .find("aros_set_module_config_override(\"kernel-pc-hpet\" \"${AROS_SOURCE_DIR}/arch/all-pc/hpet/hpet.conf\")")
        .unwrap();
    let target_at = cmake.find("MMAKE_ID kernel-pc-hpet").unwrap();
    assert!(override_at < target_at);
}

#[test]
fn invalid_module_config_override_cannot_emit_a_module() {
    let tree = TempTree::new();
    let module = tree.0.join("arch/all-pc/hpet");
    fs::create_dir_all(&module).unwrap();
    fs::write(module.join("hpet_init.c"), "").unwrap();
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "%build_module mmake=kernel-pc-hpet modname=hpet modtype=resource \
         conffile=$(SRCDIR)/rom/kernel/clocksource.conf \
         confoverride=\"bad override.conf\" files=hpet_init\n",
    )
    .unwrap();
    let parsed = parse_mmakefile_with_dirs(&file, &tree.0, &DirVars::load(&tree.0)).unwrap();
    assert!(parsed.targets.is_empty());
    assert!(
        parsed
            .skipped_programs
            .iter()
            .any(|reason| reason.contains("confoverride") && reason.contains("not one path"))
    );
}

fn root() -> std::path::PathBuf {
    crate::testing::root()
}

fn icon(name: &str) -> IconTarget {
    IconTarget {
        mmake: name.to_owned(),
        directory: "images/icons".to_owned(),
    }
}

#[test]
fn python_generator_emits_ordered_output_dependencies() {
    let mut graph = DependencyGraph::new();
    graph.python_outputs.push(PythonOutputsDecl {
        owner: "fixture-generate".to_owned(),
        source_root: "${AROS_PORTS_DIR}/fixture/archive".to_owned(),
        build_root: "${AROS_BUILD_DIR}/gen/fixture".to_owned(),
        fetch_target: "fixture-fetch".to_owned(),
        source_inputs: Vec::new(),
        local_inputs: vec!["${AROS_SOURCE_DIR}/fixture/local.txt".to_owned()],
        jobs: vec![
            PythonGeneratorJob {
                script: "first.py".to_owned(),
                local_script: false,
                output: "generated/first.h".to_owned(),
                arguments: Vec::new(),
                depends_on_outputs: Vec::new(),
                siblings: Vec::new(),
            },
            PythonGeneratorJob {
                script: "second.py".to_owned(),
                local_script: false,
                output: "generated/second.c".to_owned(),
                arguments: Vec::new(),
                depends_on_outputs: vec!["generated/first.h".to_owned()],
                siblings: Vec::new(),
            },
        ],
        driver_script: None,
        requires_flex_bison: false,
        python_packages: Vec::new(),
        audited_source_dir: "${AROS_PORTS_DIR}/fixture/archive".to_owned(),
        local_patch_files: Vec::new(),
        consumers: Vec::new(),
        dir_path: std::path::PathBuf::from("fixture"),
    });

    let cmake = generate_cmake(&graph);
    assert!(cmake.contains("        DEPENDS_ON_OUTPUTS \"generated/first.h\""));
    assert!(cmake.contains("    LOCAL_INPUTS \"${AROS_SOURCE_DIR}/fixture/local.txt\""));
    assert_eq!(cmake.matches("DEPENDS_ON_OUTPUTS").count(), 1);
}

#[test]
fn foreign_headers_are_public_when_the_includes_target_reaches_their_owner() {
    let copy = |name: &str, dest: &str, source_dir: &str| CopyIncludesDecl {
        name: name.to_owned(),
        recipe_dir: "recipe".to_owned(),
        dest: dest.to_owned(),
        source_dir: source_dir.to_owned(),
        patterns: vec!["*.h".to_owned()],
        optional_patterns: Vec::new(),
        excludes: Vec::new(),
        flatten: true,
        proven_empty: false,
    };
    let mut graph = DependencyGraph::new();
    graph.add_copy_includes(vec![
        copy("shared-includes", "asm/other", "arch/ppc-all/include/asm"),
        copy("ppc-board-includes", "asm", "arch/ppc-board/include/asm"),
        copy("shared-includes", "asm", "arch/x86_64-all/include/asm"),
    ]);
    for (name, dependency) in [
        ("includes", "includes-${AROS_TARGET_CPU}"),
        ("includes-x86_64", "shared-includes"),
        ("ppc-board", "ppc-board-includes"),
    ] {
        graph.add_meta_rule(crate::ast::MetaTargetRule {
            name: name.to_owned(),
            dependencies: vec![dependency.to_owned()],
        });
    }
    graph.publish_foreign_headers(&crate::TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        ..Default::default()
    });

    let cmake = generate_cmake(&graph);
    let line = |source: &str| {
        cmake
            .lines()
            .position(|line| line.contains(&format!("SOURCE \"{source}\"")))
            .unwrap()
    };
    let public = line("arch/ppc-all/include/asm");
    assert!(
        cmake
            .lines()
            .nth(public)
            .unwrap()
            .contains("ALLOW_FOREIGN_ARCH")
    );
    assert_eq!(cmake.matches("ALLOW_FOREIGN_ARCH").count(), 1);
    // A header of the target's own architecture is staged first and wins.
    assert!(line("arch/x86_64-all/include/asm") < public);
}

#[test]
fn a_catalog_is_a_real_mmake_target_with_all_outputs_described() {
    let mut graph = DependencyGraph::new();
    graph.add_catalogs(vec![CatalogDecl {
        mmake: "sample-catalogs".to_owned(),
        name: "Sample".to_owned(),
        subdir: "System/Tools".to_owned(),
        catalogs: vec!["german".to_owned(), "polish".to_owned()],
        source: Some("../strings.h".to_owned()),
        description: "sample".to_owned(),
        dir: "${AROS_BUILD_DIR}/SYS/Locale/Catalogs".to_owned(),
        source_description: "${AROS_BUILD_DIR}/hosttools/C_h_aros".to_owned(),
        srcdir: "${AROS_SOURCE_DIR}/workbench/tools/sample/catalogs".to_owned(),
        declaring_dir: "workbench/tools/sample/catalogs".to_owned(),
        line: 12,
        consumers: vec![
            "sample-consumer".to_owned(),
            "sample-program-locale".to_owned(),
        ],
    }]);
    graph.add_meta_rule(MetaTargetRule {
        name: "workbench".to_owned(),
        dependencies: vec!["sample-catalogs".to_owned()],
    });

    let cmake = generate_cmake(&graph);
    assert!(cmake.contains("aros_build_catalogs(\n    MMAKE_ID sample-catalogs"));
    assert!(cmake.contains("    NAME \"Sample\""));
    assert!(cmake.contains("    SUBDIR \"System/Tools\""));
    assert!(cmake.contains("    SOURCE \"../strings.h\""));
    assert!(cmake.contains("    CONSUMERS \"sample-consumer\" \"sample-program-locale\""));
    assert!(cmake.contains("    LANGUAGES \"german\" \"polish\""));
    assert!(cmake.contains("aros_add_target_dependency(\"workbench\" \"${dep}\")"));
    assert!(!cmake.contains("add_custom_target(\"sample-catalogs\")"));
}

#[test]
fn hand_written_flexcat_source_is_declared_before_and_bound_after_its_mcp() {
    let root = root();
    let dirs = DirVars::load(&root);
    let parsed = parse_mmakefile_with_dirs(
        &root.join("workbench/classes/zune/nlist/nlistviews_mcp/mmakefile.src"),
        &root,
        &dirs,
    )
    .unwrap();
    assert!(parsed.skipped_flexcat_sources.is_empty());

    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        graph.add_target(target);
    }
    graph.add_flexcat_sources(parsed.flexcat_sources);
    graph.resolve_flexcat_source_consumers();

    let declaration = graph
        .flexcat_sources
        .iter()
        .find(|declaration| declaration.owner == "classes-zune-nlistviews-mcp-catalogs")
        .expect("NListviews FlexCat declaration");
    assert_eq!(
        declaration.consumers,
        [
            "classes-zune-nlistviews-mcp",
            "classes-zune-nlistviews-mcp-test"
        ]
    );

    let cmake = generate_cmake(&graph);
    let declaration_at = cmake.find("aros_declare_flexcat_sources(").unwrap();
    let module_at = cmake.find("MMAKE_ID classes-zune-nlistviews-mcp").unwrap();
    let binding_at = cmake.find("aros_bind_flexcat_source_consumers(").unwrap();
    assert!(
        declaration_at < module_at && module_at < binding_at,
        "{cmake}"
    );
    assert!(cmake.contains(
        "CATALOG_NAME \"NListviews_mcp\"\n    CATALOG_SOURCE_DIR \"locale\"\n    LANGUAGES"
    ));
    assert!(cmake.contains(
            "OWNER \"classes-zune-nlistviews-mcp-catalogs\"\n    CONSUMERS \"classes-zune-nlistviews-mcp\" \"classes-zune-nlistviews-mcp-test\""
        ));
}

#[test]
fn header_only_flexcat_owner_is_concrete_before_openurl() {
    let root = root();
    let dirs = DirVars::load(&root);
    let parsed = parse_mmakefile_with_dirs(
        &root.join("external/openurl/prefs/mmakefile.src"),
        &root,
        &dirs,
    )
    .unwrap();
    assert!(parsed.skipped_flexcat_sources.is_empty());

    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        graph.add_target(target);
    }
    graph.add_flexcat_headers(parsed.flexcat_headers);
    for rule in parsed.meta_rules {
        graph.add_meta_rule(rule);
    }

    let cmake = generate_cmake(&graph);
    let declaration_at = cmake.find("aros_declare_flexcat_header(").unwrap();
    let module_at = cmake.find("MMAKE_ID external-openurl-prefs").unwrap();
    assert!(declaration_at < module_at, "{cmake}");
    assert!(cmake.contains(
            "OWNER \"external-openurl-prefs-setup\"\n    DIRECTORY \"external/openurl/prefs\"\n    HEADER \"locale.h\""
        ));
    assert!(
        cmake.contains("DESCRIPTION \"${AROS_SOURCE_DIR}/external/openurl/locale/OpenURL.pot\"")
    );
    assert!(
        !cmake.contains("if(NOT TARGET \"external-openurl-prefs-setup\")\n    add_custom_target")
    );
}

#[test]
fn an_icon_target_can_also_receive_meta_dependencies() {
    let mut graph = DependencyGraph::new();
    graph.add_icons(vec![icon("icons"), icon("leaf")], Vec::new());
    graph.add_meta_rule(MetaTargetRule {
        name: "icons".to_owned(),
        dependencies: vec!["leaf".to_owned()],
    });

    let cmake = generate_cmake(&graph);
    assert!(cmake.contains("aros_add_target_dependency(\"icons\" \"${dep}\")"));
    assert!(!cmake.contains("add_custom_target(\"icons\")"));
}

#[test]
fn fetch_targets_survive_meta_dependency_filtering() {
    let mut graph = DependencyGraph::new();
    graph.add_fetches(vec![FetchDecl {
        name: "example-fetch".to_owned(),
        archive: "example-1.0".to_owned(),
        suffixes: "tar.gz".to_owned(),
        origins: "https://example.invalid".to_owned(),
        checksums: "example-1.0.tar.gz=sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_owned(),
        normalization: "canonical-tar-gzip-v1".to_owned(),
        normalized_size: "42".to_owned(),
        location: "${AROS_PORTS_SOURCE_DIR}".to_owned(),
        destination: "${AROS_PORTS_DIR}".to_owned(),
        base: String::new(),
        patch_origins: String::new(),
        patches: String::new(),
        dir: "external/example".to_owned(),
    }]);
    graph.add_meta_rule(MetaTargetRule {
        name: "consumer".to_owned(),
        dependencies: vec!["example-fetch".to_owned()],
    });
    assert!(
        graph
            .resolve_source_inventory_fetches(&["${AROS_PORTS_DIR}/example-1.0/src/*.c".to_owned()])
            .is_empty()
    );

    let cmake = generate_cmake(&graph);
    assert!(cmake.contains("aros_fetch_archive(NAME \"example-fetch\""));
    assert!(cmake.contains(
        "CHECKSUMS \"example-1.0.tar.gz=sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\""
    ));
    assert!(cmake.contains("NORMALIZATION \"canonical-tar-gzip-v1\" NORMALIZED_SIZE \"42\""));
    assert_eq!(graph.source_inventory_fetches, ["example-fetch"]);
    assert!(cmake.contains("aros_add_target_dependency(\"consumer\" \"${dep}\")"));
    assert!(!cmake.contains("add_custom_target(\"example-fetch\")"));
}

#[test]
fn recursive_directory_copy_emits_concrete_target_and_fetch_dependency() {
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
    graph.add_meta_rule(MetaTargetRule {
        name: "ports-includes".to_owned(),
        dependencies: vec!["compiler-boost-geninc-copy".to_owned()],
    });

    let cmake = generate_cmake(&graph);
    assert!(cmake.contains(
            "aros_copy_dir_recursive(\n    NAME \"compiler-boost-geninc-copy\"\n    SOURCE \"${AROS_PORTS_DIR}/boost/boost_1_89_0/boost\"\n    DESTINATION \"${AROS_GENINC_DIR}/boost\"\n    RECIPE_DIRECTORY \"compiler/boost\"\n    DEPENDS \"compiler-boost-fetch\"\n)"
        ));
    assert!(cmake.contains("aros_add_target_dependency(\"ports-includes\" \"${dep}\")"));
    assert!(!cmake.contains("add_custom_target(\"compiler-boost-geninc-copy\")"));
}

#[test]
fn all_meta_targets_are_declared_before_any_edges_are_attached() {
    let mut graph = DependencyGraph::new();
    graph.add_icons(vec![icon("leaf")], Vec::new());
    graph.add_meta_rule(MetaTargetRule {
        name: "parent".to_owned(),
        dependencies: vec!["child".to_owned()],
    });
    graph.add_meta_rule(MetaTargetRule {
        name: "child".to_owned(),
        dependencies: vec!["leaf".to_owned()],
    });

    let cmake = generate_cmake(&graph);
    let parent = cmake.find("add_custom_target(\"parent\")").unwrap();
    let child = cmake.find("add_custom_target(\"child\")").unwrap();
    let first_edge = cmake.find("foreach(dep IN ITEMS").unwrap();
    assert!(parent < first_edge && child < first_edge, "{cmake}");
}

#[test]
fn a_dynamic_selected_iconset_dependency_is_not_filtered_out() {
    let mut graph = DependencyGraph::new();
    graph.add_meta_rule(MetaTargetRule {
        name: "workbench".to_owned(),
        dependencies: vec!["iconset-${AROS_TARGET_ICONSET}-wbench-icons".to_owned()],
    });
    let cmake = generate_cmake(&graph);
    assert!(cmake.contains("iconset-${AROS_TARGET_ICONSET}-wbench-icons"));
}

#[test]
fn an_orphan_meta_target_remains_nameable_from_its_parent() {
    let mut graph = DependencyGraph::new();
    graph.add_meta_rule(MetaTargetRule {
        name: "parent".to_owned(),
        dependencies: vec!["orphan".to_owned()],
    });
    graph.add_meta_rule(MetaTargetRule {
        name: "orphan".to_owned(),
        dependencies: vec!["missing".to_owned()],
    });

    let cmake = generate_cmake(&graph);
    assert!(cmake.contains("add_custom_target(\"parent\")"));
    assert!(cmake.contains("add_custom_target(\"orphan\")"));
    assert!(cmake.contains("foreach(dep IN ITEMS \"orphan\")"));
    assert!(!cmake.contains("foreach(dep IN ITEMS \"missing\")"));
    assert_eq!(
        super::unknown_meta_dependencies(&graph),
        ["missing <- orphan"]
    );
}

#[test]
fn the_reserved_clean_target_is_not_redeclared() {
    let mut graph = DependencyGraph::new();
    graph.add_meta_rule(MetaTargetRule {
        name: "clean".to_owned(),
        dependencies: vec!["missing".to_owned()],
    });

    let cmake = generate_cmake(&graph);
    assert!(!cmake.contains("add_custom_target(\"clean\")"));
}

#[test]
fn the_reserved_install_target_is_not_redeclared() {
    let mut graph = DependencyGraph::new();
    graph.add_meta_rule(MetaTargetRule {
        name: "install".to_owned(),
        dependencies: vec!["leaf".to_owned()],
    });
    graph.add_meta_rule(MetaTargetRule {
        name: "leaf".to_owned(),
        dependencies: Vec::new(),
    });

    let cmake = generate_cmake(&graph);
    assert!(!cmake.contains("add_custom_target(\"install\")"));
    assert!(cmake.contains("add_custom_target(\"leaf\")"));
}

#[test]
fn module_output_metadata_is_emitted_for_the_cmake_builders() {
    let root = root();
    let dirs = DirVars::load(&root);
    let mut graph = DependencyGraph::new();
    for relative in [
        "developer/debug/test/library/mmakefile.src",
        "workbench/tools/SysExplorer/mmakefile.src",
        "rom/usb/classes/serialpl2303/mmakefile.src",
    ] {
        let parsed = parse_mmakefile_with_dirs(&root.join(relative), &root, &dirs).unwrap();
        assert!(
            parsed.skipped_programs.is_empty(),
            "{relative}: {:#?}",
            parsed.skipped_programs
        );
        for target in parsed.targets {
            graph.add_target(target);
        }
    }

    let cmake = generate_cmake(&graph);
    assert!(
        cmake.contains(
            "    INSTALL_DIR \"${AROS_BUILD_DIR}/SYS/Developer/Debug/Tests/Library/Libs\""
        ),
        "{cmake}"
    );
    assert!(
        cmake.contains("    INSTALL_DIR \"Tools/SysExpModules\""),
        "{cmake}"
    );
    assert!(cmake.contains("    MODTYPE \"usbclass\""), "{cmake}");
    assert!(cmake.contains("    MODSUFFIX \"class\""), "{cmake}");
    assert!(cmake.contains("    MODSUFFIX \"sysexp\""), "{cmake}");
}

#[test]
fn private_linklib_output_and_search_path_are_emitted_verbatim() {
    let root = root();
    let dirs = DirVars::load(&root);
    let parsed = crate::parse_mmakefile_with_dirs_and_context(
        &root.join("workbench/libs/z/mmakefile.src"),
        &root,
        &dirs,
        &crate::TargetContext {
            cpu: Some("x86_64".to_owned()),
            platform: Some("pc".to_owned()),
            family: Some(String::new()),
            variant: Some(String::new()),
            toolchain: Some("llvm".to_owned()),
            cpu32: Some("i386".to_owned()),
            use_mmu: Some("1".to_owned()),
            float_abi: Some(String::new()),
            ..crate::TargetContext::default()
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

    let mut consumer = parsed
        .targets
        .iter()
        .find(|target| target.mmake_name == "workbench-libs-z-minigzip")
        .expect("sourceful consumer")
        .clone();
    consumer.mmake_name = "private-gallium-consumer".to_owned();
    consumer.link_options = vec![
        "-L${AROS_BUILD_DIR}/gen/lib/mesa20.0.8".to_owned(),
        "-lgallium_i915".to_owned(),
    ];

    let mut graph = DependencyGraph::new();
    graph.add_target(provider);
    graph.add_target(consumer);
    let cmake = generate_cmake(&graph);

    let provider_at = cmake
        .find("MMAKE_ID private-gallium-provider")
        .expect("private provider declaration");
    let provider_end = cmake[provider_at..].find("\n)\n").unwrap() + provider_at;
    let provider_decl = &cmake[provider_at..provider_end];
    assert!(provider_decl.contains("    OUTPUT_DIR \"${AROS_BUILD_DIR}/gen/lib/mesa20.0.8\""));
    assert!(!provider_decl.contains("CANONICAL_OUTPUT"));

    let consumer_at = cmake
        .find("MMAKE_ID private-gallium-consumer")
        .expect("private consumer declaration");
    let consumer_end = cmake[consumer_at..].find("\n)\n").unwrap() + consumer_at;
    assert!(cmake[consumer_at..consumer_end].contains(
        "    LINK_OPTIONS \"-L${AROS_BUILD_DIR}/gen/lib/mesa20.0.8\" \"-lgallium_i915\""
    ));
}

#[test]
fn zlib_emits_positional_flags_outputs_provider_and_header_transform() {
    let root = root();
    let dirs = DirVars::load(&root);
    let parsed = crate::parse_mmakefile_with_dirs_and_context(
        &root.join("workbench/libs/z/mmakefile.src"),
        &root,
        &dirs,
        &crate::TargetContext {
            cpu: Some("aarch64".to_owned()),
            platform: Some("raspi".to_owned()),
            family: Some(String::new()),
            variant: Some(String::new()),
            toolchain: Some("llvm".to_owned()),
            cpu32: Some(String::new()),
            use_mmu: Some("1".to_owned()),
            float_abi: Some(String::new()),
            ..crate::TargetContext::default()
        },
    )
    .unwrap();
    let mut raw_z_consumer = parsed
        .targets
        .iter()
        .find(|target| target.mmake_name == "workbench-libs-z-minigzip")
        .expect("minigzip declaration")
        .clone();
    raw_z_consumer.mmake_name = "raw-z-consumer".to_owned();
    raw_z_consumer.target_name = "raw-z-consumer".to_owned();
    raw_z_consumer.use_libs.clear();
    raw_z_consumer.link_libs.clear();
    raw_z_consumer.link_options = vec!["-lz".to_owned()];
    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        graph.add_target(target);
    }
    graph.add_target(raw_z_consumer);
    for relative in [
        "compiler/crt/posixc/mmakefile.src",
        "compiler/crt/stdc/mmakefile.src",
        "compiler/pthread/mmakefile.src",
    ] {
        let provider = crate::parse_mmakefile_with_dirs_and_context(
            &root.join(relative),
            &root,
            &dirs,
            &crate::TargetContext {
                cpu: Some("aarch64".to_owned()),
                platform: Some("raspi".to_owned()),
                family: Some(String::new()),
                variant: Some(String::new()),
                toolchain: Some("llvm".to_owned()),
                cpu32: Some(String::new()),
                use_mmu: Some("1".to_owned()),
                float_abi: Some(String::new()),
                ..crate::TargetContext::default()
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
    for rule in parsed.meta_rules {
        graph.add_meta_rule(rule);
    }
    graph.add_fetches(parsed.fetches);
    graph.add_header_transforms(parsed.header_transforms);
    let unresolved = graph.resolve_use_libs();
    assert!(unresolved.is_empty(), "{unresolved:#?}");
    assert!(graph.resolve_port_source_fetches().is_empty());
    assert!(graph.resolve_header_transforms().is_empty());

    let cmake = generate_cmake(&graph);
    let module_at = cmake
        .find("aros_add_library(\n    TARGET z1")
        .expect("z1 module");
    let module_end = cmake[module_at..].find("\n)\n").unwrap() + module_at;
    let module = &cmake[module_at..module_end];
    assert!(module.contains("    LINKLIB_NAME \"z\""), "{module}");
    assert!(module.contains("    GENMODULE_LINKLIBS"), "{module}");
    assert!(
        module.contains("    LIBS \"compiler-posixc-linklib-rel\" \"compiler-stdc-linklib-rel\"")
    );
    assert!(
        module.contains("    LINK_OPTIONS \"-lpthread\""),
        "{module}"
    );
    assert!(
        module.contains("    COMPILE_OPTIONS \"-march=armv8-a+crc+crypto\""),
        "{module}"
    );
    // Twenty source entries plus the one declaration-local include path.
    assert_eq!(module.matches("${AROS_PORTS_DIR}/zlib/zlib").count(), 21);

    for target in ["z.static", "z-nogzip.static"] {
        let at = cmake
            .find(&format!("aros_add_linklib(\n    TARGET {target}"))
            .unwrap();
        let end = cmake[at..].find("\n)\n").unwrap() + at;
        assert!(cmake[at..end].contains("    CANONICAL_OUTPUT"));
    }
    assert!(cmake.contains("    LIBS \"workbench-libs-z-linklib\""));
    assert!(cmake.contains("    MMAKE_ID compiler-posixc\n    GENMODULE_LINKLIBS"));
    assert!(cmake.contains("    MMAKE_ID compiler-stdc\n    GENMODULE_LINKLIBS"));
    assert!(cmake.contains("MMAKE_ID linklibs-pthread\n    CANONICAL_OUTPUT"));
    assert!(cmake.contains("aros_add_target_dependency(\"workbench-libs-z\" \"${dep}\")"));
    let raw_edge = cmake
        .find("if(TARGET \"raw-z-consumer\")")
        .expect("raw z consumer dependency block");
    let raw_edge_end = cmake[raw_edge..].find("\nendif()\n\n").unwrap() + raw_edge;
    assert!(
        cmake[raw_edge..raw_edge_end].contains("\"workbench-libs-z-linklib\""),
        "{}",
        &cmake[raw_edge..raw_edge_end]
    );
    assert!(cmake.contains("aros_transform_header(\n    NAME \"workbench-libs-z-geninc\""));
    assert!(cmake.contains("    DEPENDS \"zlib-fetch\""));
    assert!(cmake.contains("\"workbench-libs-z-linklib\""));
}

#[test]
fn atheros_define_header_is_a_real_owner_after_both_compile_consumers() {
    let root = root();
    let dirs = DirVars::load(&root);
    let context = crate::TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        family: Some(String::new()),
        variant: Some(String::new()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        ..crate::TargetContext::default()
    };
    let mut graph = DependencyGraph::new();
    for relative in [
        "workbench/devs/networks/atheros5000/hal/mmakefile.src",
        "workbench/devs/networks/atheros5000/mmakefile.src",
    ] {
        let parsed = crate::parse_mmakefile_with_dirs_and_context(
            &root.join(relative),
            &root,
            &dirs,
            &context,
        )
        .unwrap();
        for target in parsed.targets {
            graph.add_target(target);
        }
        for rule in parsed.meta_rules {
            graph.add_meta_rule(rule);
        }
        graph.add_define_headers(parsed.define_headers);
    }
    assert!(graph.resolve_use_libs().is_empty());
    assert!(graph.resolve_define_headers().is_empty());

    let cmake = generate_cmake(&graph);
    let device_at = cmake
        .find("MMAKE_ID workbench-devs-networks-atheros5000\n")
        .expect("device declaration");
    let hal_at = cmake
        .find("MMAKE_ID workbench-devs-networks-atheros5000-hal\n")
        .expect("HAL declaration");
    let header_at = cmake
        .find("aros_generate_defines_header(\n")
        .expect("literal define header");
    let finalize_at = cmake
        .find("aros_finalize_link_libraries()\n")
        .expect("deferred link finalizer");
    assert!(device_at < finalize_at && hal_at < finalize_at);
    assert!(finalize_at < header_at);
    assert_eq!(cmake.matches("aros_finalize_link_libraries()").count(), 1);
    assert_eq!(cmake.matches("aros_generate_defines_header(").count(), 1);
    let device_end = cmake[device_at..].find("\n)\n").unwrap() + device_at;
    assert!(
        cmake[device_at..device_end]
            .contains("    LIBS \"workbench-devs-networks-atheros5000-hal\"")
    );
    let header_end = cmake[header_at..].find("\n)\n").unwrap() + header_at;
    let header = &cmake[header_at..header_end];
    assert!(header.contains("    OWNER \"workbench-devs-networks-atheros5000-hal-opts\""));
    assert!(header.contains(
        "    OUTPUT \"${AROS_BUILD_DIR}/workbench/devs/networks/atheros5000/hal/opt_ah.h\""
    ));
    assert!(header.contains(
            "    DEFINES \"AH_HAS_RF 1\" \"AH_SUPPORT_AR5211 1\" \"AH_SUPPORT_AR5212 1\" \"AH_SUPPORT_AR5416 1\" \"AH_SUPPORT_2316 1\" \"AH_SUPPORT_2317 1\" \"AH_SUPPORT_2133 1\" \"AH_SUPPORT_2413 1\" \"AH_SUPPORT_2417 1\" \"AH_SUPPORT_2425 1\" \"AH_SUPPORT_5111 1\" \"AH_SUPPORT_5112 1\" \"AH_SUPPORT_5413 1\" \"AH_ENABLE_FORCEBIAS 1\""
        ));
    assert!(header.contains(
            "    DEPENDS \"${AROS_SOURCE_DIR}/workbench/devs/networks/atheros5000/hal/Makefile.inc\" \"${AROS_SOURCE_DIR}/workbench/devs/networks/atheros5000/hal/mmakefile.src\""
        ));
    assert!(header.contains(
            "    CONSUMERS \"workbench-devs-networks-atheros5000\" \"workbench-devs-networks-atheros5000-hal\""
        ));
    assert!(!cmake.contains("add_custom_target(\"workbench-devs-networks-atheros5000-hal-opts\")"));
}

#[test]
fn sourceful_and_sourceless_full_modules_keep_their_exact_cmake_contracts() {
    let root = root();
    let mut dirs = DirVars::load(&root);
    let ports = crate::testing::zstd_1_6_0_ports();
    dirs.set_materialized_path("AROS_PORTS_DIR", ports.0.clone());
    let target = crate::TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        family: Some(String::new()),
        variant: Some(String::new()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        ..crate::TargetContext::default()
    };
    let zstd = crate::parse_mmakefile_with_dirs_and_context(
        &root.join("workbench/libs/zstd/mmakefile.src"),
        &root,
        &dirs,
        &target,
    )
    .unwrap();
    let version = crate::parse_mmakefile_with_dirs_and_context(
        &root.join("workbench/libs/version/mmakefile.src"),
        &root,
        &dirs,
        &target,
    )
    .unwrap();

    let mut graph = DependencyGraph::new();
    for target in zstd.targets.into_iter().chain(version.targets) {
        graph.add_target(target);
    }
    for rule in zstd.meta_rules.into_iter().chain(version.meta_rules) {
        graph.add_meta_rule(rule);
    }
    graph.add_fetches(zstd.fetches);
    graph.add_copy_includes(zstd.copy_includes);
    assert!(graph.resolve_port_source_fetches().is_empty());
    for mmake in ["linklibs-zstd", "workbench-libs-zstd-library"] {
        assert!(
            graph.meta_targets[mmake].contains("workbench-libs-zstd-fetch"),
            "{mmake}: {:#?}",
            graph.meta_targets[mmake]
        );
    }

    let cmake = generate_cmake(&graph);
    let static_at = cmake
        .find("aros_add_linklib(\n    TARGET zstd-static\n    MMAKE_ID linklibs-zstd")
        .expect("real zstd static target");
    let static_end = cmake[static_at..].find("\n)\n").unwrap() + static_at;
    let static_decl = &cmake[static_at..static_end];
    assert!(static_decl.contains("    CANONICAL_OUTPUT"));
    assert!(static_decl.contains("    DEFINES \"ZSTD_NO_TRACE\""));
    assert_eq!(static_decl.matches("/zstd/zstd-1.6.0/").count(), 31);

    let module_at = cmake
        .find("aros_add_library(\n    TARGET zstd\n    MMAKE_ID workbench-libs-zstd-library")
        .expect("sourceful zstd module");
    let module_end = cmake[module_at..].find("\n)\n").unwrap() + module_at;
    let module = &cmake[module_at..module_end];
    assert!(
        static_at < module_at,
        "the real colliding target must exist first"
    );
    // Upstream dropped `linklibname=zstd`; MetaMake and the engine both
    // default the client archive to the module name, which is still zstd.
    assert!(!module.contains("LINKLIB_NAME"));
    assert!(module.contains("    GENMODULE_LINKLIBS"));
    assert!(module.contains("    DEFINES \"ZSTD_NO_TRACE\""));
    // Thirty sources plus the `-idirafter` include directory.
    assert_eq!(module.matches("/zstd/zstd-1.6.0/").count(), 31);

    let version_at = cmake
        .find("aros_add_library(\n    TARGET version\n    MMAKE_ID workbench-libs-version")
        .expect("source-free version module");
    let version_end = cmake[version_at..].find("\n)\n").unwrap() + version_at;
    assert!(cmake[version_at..version_end].contains("    GENMODULE_ONLY"));
}

#[test]
fn architecture_client_linklib_sources_emit_outside_the_module_source_lane() {
    use crate::arch_sources::collect_arch_sources;
    use crate::ast::GenmoduleLinklibs;

    let tree = TempTree::new();
    let module = tree.0.join("compiler/crt/stdc");
    fs::create_dir_all(&module).unwrap();
    fs::write(
        module.join("runtime.c"),
        "int runtime(void) { return 0; }\n",
    )
    .unwrap();
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "%build_module mmake=compiler-stdc modname=stdc modtype=library files=runtime\n",
    )
    .unwrap();
    let mut parsed = parse_mmakefile_with_dirs(&file, &tree.0, &DirVars::load(&tree.0)).unwrap();
    let target = parsed.targets.first_mut().expect("stdc module target");
    target.genmodule_linklibs = Some(GenmoduleLinklibs {
        enabled: true,
        source_files: vec!["__stdc_mathinit".to_owned()],
        ..GenmoduleLinklibs::default()
    });

    let arch_recipe = concat!(
        "RUNTIME := runtime_arch\n",
        "%build_archspecific mainmmake=compiler-stdc arch=x86_64 files=$(RUNTIME) \\\n",
        "  linklibfiles=__stdc_mathinit maindir=compiler/crt/stdc modname=stdc\n",
        "%build_archspecific mainmmake=compiler-stdc arch=i386 files=$(RUNTIME) \\\n",
        "  linklibfiles=\"__stdc_mathinit sse\" maindir=compiler/crt/stdc modname=stdc\n",
    );
    let (arch_sources, skipped) = collect_arch_sources(
        arch_recipe,
        std::path::Path::new("arch/x86_64-all/stdc"),
        None,
    );
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(arch_sources.len(), 2);

    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        graph.add_target(target);
    }
    graph.add_arch_sources(arch_sources);
    graph.resolve_arch_sources();
    let cmake = generate_cmake(&graph);
    let module_at = cmake
        .find("aros_add_library(\n    TARGET stdc\n    MMAKE_ID compiler-stdc")
        .expect("stdc module builder");
    let module_end = cmake[module_at..].find("\n)\n").unwrap() + module_at;
    let module = &cmake[module_at..module_end];
    assert!(module.contains("ARCH_SOURCES \"x86_64|arch/x86_64-all/stdc|runtime_arch\""));
    assert!(module.contains(
        "ARCH_LINKLIB_SOURCES \"x86_64|arch/x86_64-all/stdc|__stdc_mathinit\" \"i386|arch/x86_64-all/stdc|__stdc_mathinit,sse\""
    ));
}

#[test]
fn abi_and_genmodule_only_targets_use_their_dedicated_cmake_contracts() {
    let root = root();
    let dirs = DirVars::load(&root);
    let mut graph = DependencyGraph::new();
    for relative in [
        "rom/bluetooth/classes/mmakefile.src",
        "workbench/libs/dxtn/mmakefile.src",
        "workbench/libs/version/mmakefile.src",
    ] {
        let parsed = parse_mmakefile_with_dirs(&root.join(relative), &root, &dirs).unwrap();
        for target in parsed.targets {
            graph.add_target(target);
        }
        for rule in parsed.meta_rules {
            graph.add_meta_rule(rule);
        }
    }

    let cmake = generate_cmake(&graph);
    let abi_start = cmake
        .find("aros_add_module_abi(\n    TARGET btclass")
        .expect("ABI CMake call");
    let abi_end = cmake[abi_start..].find("\n)\n").unwrap() + abi_start;
    let abi = &cmake[abi_start..abi_end];
    assert!(abi.contains("    MMAKE_ID kernel-bluetooth-btclass"));
    assert!(abi.contains("    MODTYPE \"library\""));
    assert!(abi.contains("    DIRECTORY \"${AROS_SOURCE_DIR}/rom/bluetooth/classes\""));
    assert!(!abi.contains("SOURCES"), "{abi}");
    assert!(!abi.contains("GENMODULE_ONLY"), "{abi}");
    assert!(!abi.contains("CONFFILE"), "{abi}");

    let version_start = cmake
        .find("aros_add_library(\n    TARGET version")
        .expect("version CMake call");
    let version_end = cmake[version_start..].find("\n)\n").unwrap() + version_start;
    let version = &cmake[version_start..version_end];
    assert!(version.contains("    MMAKE_ID workbench-libs-version"));
    assert!(version.contains("    GENMODULE_ONLY"));
    assert!(!version.contains("SOURCES"), "{version}");

    let dxtn_meta_start = cmake
        .find("if(TARGET \"workbench-libs-dxtn-linklib\")")
        .expect("the ABI linklib keeps its architecture-selected meta edge");
    let dxtn_meta_end = cmake[dxtn_meta_start..].find("\nendif()\n\n").unwrap() + dxtn_meta_start;
    let dxtn_meta = &cmake[dxtn_meta_start..dxtn_meta_end];
    assert!(dxtn_meta.contains("workbench-libs-dxtn-${AROS_TARGET_CPU}-linklib"));
    assert!(
        !dxtn_meta.contains("workbench-libs-dxtn-includes"),
        "{dxtn_meta}"
    );
    assert!(cmake.contains("if(TARGET \"workbench-libs-dxtn-includes\")"));
}

#[test]
fn package_member_names_align_with_modules_but_do_not_reach_kickstart() {
    let mut graph = DependencyGraph::new();
    let members = vec![
        ResolvedPackageMember {
            target: "kernel-fs-ram".to_owned(),
            runtime_name: "ram-handler".to_owned(),
        },
        ResolvedPackageMember {
            target: "kernel-log-serial".to_owned(),
            runtime_name: "serial.logger".to_owned(),
        },
    ];
    graph.add_packages(vec![
        PackageDecl {
            core: None,
            file: "rom/mmakefile.src".to_owned(),
            mmake: "package".to_owned(),
            output: "${AROS_BOOT_DIR}/package.pkg".to_owned(),
            members: Vec::new(),
            startup: None,
            uselibs: Vec::new(),
            is_kickstart: false,
            resolved: members.clone(),
            arch: String::new(),
        },
        PackageDecl {
            core: None,
            file: "arch/test/boot/mmakefile.src".to_owned(),
            mmake: "kickstart".to_owned(),
            output: "${AROS_BOOT_ARCH_DIR}/kernel".to_owned(),
            members: Vec::new(),
            startup: Some("kernel".to_owned()),
            uselibs: Vec::new(),
            is_kickstart: true,
            resolved: members,
            arch: "test".to_owned(),
        },
    ]);

    let cmake = generate_cmake(&graph);
    let package_start = cmake.find("aros_make_package(").unwrap();
    let kickstart_start = cmake.find("aros_link_kickstart(").unwrap();
    let package = &cmake[package_start..kickstart_start];
    let kickstart = &cmake[kickstart_start..];
    assert!(
        package.contains("    MODULES \"kernel-fs-ram\" \"kernel-log-serial\""),
        "{package}"
    );
    assert!(
        package.contains("    MEMBER_NAMES \"ram-handler\" \"serial.logger\""),
        "{package}"
    );
    assert!(kickstart.contains("    MODULES \"kernel-fs-ram\" \"kernel-log-serial\""));
    assert!(!kickstart.contains("MEMBER_NAMES"), "{kickstart}");
}

#[test]
fn the_banner_warns_names_its_version_and_states_the_target() {
    let header = generated_header(Some(&crate::TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        family: Some(String::new()),
        variant: None,
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: None,
        ..crate::TargetContext::default()
    }));

    assert!(header.contains("GENERATED FILE - DO NOT EDIT"), "{header}");
    // Says the edit is lost, not merely that the file is generated.
    assert!(header.contains("lost at the next"), "{header}");
    // Points at the source of truth and at the omission reports.
    assert!(header.contains("mmakefile.src"), "{header}");
    assert!(header.contains("generated_targets.*.txt"), "{header}");
    // The version comes from the crate, so it cannot drift from Cargo.toml.
    assert!(
        header.contains(&format!("aros-transpiler {}", env!("CARGO_PKG_VERSION"))),
        "{header}"
    );
    // The target-selecting arguments, an empty one shown as such.
    assert!(
        header.contains(&format!("{:<13}x86_64", "--cpu")),
        "{header}"
    );
    assert!(
        header.contains(&format!("{:<13}\"\"", "--family")),
        "{header}"
    );
    // Arguments that were not given are not invented.
    assert!(!header.contains("--variant"), "{header}");
    assert!(!header.contains("--float-abi"), "{header}");
    // Absolute host paths would tie the file to one checkout, so
    // --source-dir and --output appear only as prose saying they are left
    // out, never with a value.
    assert!(header.contains("are omitted here"), "{header}");
    assert!(!header.contains("--source-dir /"), "{header}");
    assert!(!header.contains("--output /"), "{header}");
    // No timestamp: the file is rewritten on every configure.
    assert!(!header.to_lowercase().contains("generated on"), "{header}");

    let bare = generated_header(None);
    assert!(bare.contains("no target selected"), "{bare}");
    assert!(bare.contains("DO NOT EDIT"), "{bare}");
}

#[test]
fn the_banner_records_changed_upstream_selectors_without_inventing_omitted_ones() {
    let mut target = crate::TargetContext {
        mesa_version: Some("26.2.5".to_owned()),
        target_llvm_ver: Some("23.0.0".to_owned()),
        target_llvm_runtimes_style: Some("umbrella".to_owned()),
        target_rust: Some("yes".to_owned()),
        target_rust_ver: Some("1.98.1".to_owned()),
        ..crate::TargetContext::default()
    };
    let selected = generated_header(Some(&target));
    for (flag, value) in [
        ("--mesa-version", "26.2.5"),
        ("--target-llvm-ver", "23.0.0"),
        ("--target-llvm-runtimes-style", "umbrella"),
        ("--target-rust", "yes"),
        ("--target-rust-ver", "1.98.1"),
    ] {
        assert!(
            selected.contains(&format!("#     {flag:<12} {value}")),
            "{selected}"
        );
    }

    target.target_llvm_ver = Some("24.0.0".to_owned());
    let altered = generated_header(Some(&target));
    assert!(
        altered.contains("#     --target-llvm-ver 24.0.0"),
        "{altered}"
    );
    assert!(
        !altered.contains("#     --target-llvm-ver 23.0.0"),
        "{altered}"
    );

    let omitted = generated_header(Some(&crate::TargetContext::default()));
    for flag in [
        "--mesa-version",
        "--target-llvm-ver",
        "--target-llvm-runtimes-style",
        "--target-rust",
        "--target-rust-ver",
    ] {
        assert!(!omitted.contains(flag), "{omitted}");
    }
}

#[test]
fn an_implicit_meta_edge_yields_to_declared_edges_that_close_a_cycle() {
    use std::collections::HashSet;
    let name = |text: &str| text.to_owned();
    let includes = name("kernel-includes");
    let arch = name("exec-includes-arch");
    let other = name("other-includes");
    let includes_deps: HashSet<String> = [arch.clone(), other.clone()].into();
    let arch_deps: HashSet<String> = [includes.clone()].into();
    let other_deps: HashSet<String> = HashSet::new();
    let rules = vec![
        (&includes, &includes_deps),
        (&arch, &arch_deps),
        (&other, &other_deps),
    ];
    let metas: HashSet<&str> = ["kernel-includes", "exec-includes-arch", "other-includes"].into();
    let targets = HashSet::new();
    // The architecture hook is declared to need the kernel's headers.
    let explicit: HashSet<(String, String)> = [(arch.clone(), includes.clone())].into();

    let dropped = super::meta::implicit_cycle_edges(&targets, &metas, &rules, &explicit);
    assert_eq!(dropped, [(includes.clone(), arch.clone())]);

    // Without the cycle nothing is dropped, and a cycle of declared edges is
    // left for CMake to report.
    let acyclic_deps: HashSet<String> = HashSet::new();
    let acyclic = vec![(&includes, &includes_deps), (&arch, &acyclic_deps)];
    assert!(super::meta::implicit_cycle_edges(&targets, &metas, &acyclic, &explicit).is_empty());
    let edge = |from: &str, to: &str| (from.to_owned(), to.to_owned());
    let both: HashSet<(String, String)> = [
        edge("exec-includes-arch", "kernel-includes"),
        edge("kernel-includes", "exec-includes-arch"),
    ]
    .into();
    assert!(super::meta::implicit_cycle_edges(&targets, &metas, &rules, &both).is_empty());
}
