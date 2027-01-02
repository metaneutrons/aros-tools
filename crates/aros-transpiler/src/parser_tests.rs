use super::{
    META_RULE_RE, MakeExprContext, TargetContext, capability_diagnostic,
    capability_diagnostic_for_target, capability_diagnostics_for_targets, collect_vars,
    collect_vars_impl, evaluate_macro_sources, exact_mmake_target, implicit_module_meta_rules,
    is_explicit_genmodule_only, join_continuations, join_mm_continuations, macro_arg,
    macro_argument_names, macro_invocations, render_meta_token, render_meta_token_with,
    resolve_module_suffix, resolve_module_target_dir, sanitize_ident, select_target_invocations,
};
use crate::ast::{ModuleMacroForm, ModuleType};
use crate::capability::external_cmake;
use crate::dirs::DirVars;
use crate::make_vars::collect_vars_with_context;
use crate::testing::{TempTree, dirs, root, target_context};
use aros_common::{DiagnosticCode, DiagnosticStage, read_source};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use walkdir::WalkDir;

#[test]
fn source_bound_empty_header_macro_has_a_real_local_endpoint() {
    let tree = TempTree::new();
    let directory = tree.0.join("fixture");
    fs::create_dir_all(&directory).unwrap();
    fs::create_dir_all(tree.0.join("config")).unwrap();
    fs::write(
        tree.0.join("config/aros.cfg"),
        "INCLUDE_FILES := original.h\n",
    )
    .unwrap();
    fs::write(tree.0.join("native.mk"), "INCLUDE_FILES :=\n").unwrap();
    let file = directory.join("mmakefile.src");
    fs::write(
        &file,
        "include $(SRCDIR)/config/aros.cfg\n#MM includes-copy\n%copy_includes\n",
    )
    .unwrap();
    let mut context = target_context("riscv", "esp32p4", "ilp32f");
    context
        .make_include_bindings
        .insert("config/aros.cfg".to_owned(), "native.mk".to_owned());
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &DirVars::load(&tree.0),
        &context,
    )
    .unwrap();
    assert_eq!(parsed.copy_includes.len(), 1, "{parsed:#?}");
    assert!(parsed.copy_includes[0].proven_empty);
    assert!(parsed.skipped_copy_includes.is_empty());
    assert!(
        !parsed.native_graph_errors.iter().any(|error| error
            .context
            .as_ref()
            .is_some_and(|context| context.target.as_deref() == Some("includes-copy"))),
        "{parsed:#?}"
    );
}

#[test]
fn unbound_import_cannot_prove_empty_headers_from_a_target_fallback() {
    let tree = TempTree::new();
    let directory = tree.0.join("fixture");
    fs::create_dir_all(&directory).unwrap();
    let file = directory.join("mmakefile.src");
    fs::write(
        &file,
        "include $(SRCDIR)/config/aros.cfg\n#MM includes-copy\n%copy_includes\n",
    )
    .unwrap();
    let mut context = target_context("riscv", "esp32p4", "ilp32f");
    context
        .make_variables
        .insert("INCLUDE_FILES".to_owned(), String::new());
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &DirVars::load(&tree.0),
        &context,
    )
    .unwrap();
    assert!(parsed.copy_includes.is_empty(), "{parsed:#?}");
    assert!(!parsed.native_graph_errors.is_empty());
}

#[test]
fn capability_drift_is_typed_without_inspecting_failure_text() {
    let diagnostic = capability_diagnostic(
        Path::new("workbench/example/mmakefile.src"),
        Some(17),
        "opaque upstream failure",
    );
    assert_eq!(diagnostic.code, DiagnosticCode::CapabilityDrift);
    assert_eq!(diagnostic.stage, DiagnosticStage::CapabilityValidation);
    let location = diagnostic.location.unwrap();
    assert_eq!(location.path, "workbench/example/mmakefile.src");
    assert_eq!(location.line, Some(17));
}

#[test]
fn capability_diagnostic_records_only_a_concrete_mmake_owner() {
    let owned = capability_diagnostic_for_target(
        Path::new("arch/example/mmakefile.src"),
        Some(23),
        "kernel-core",
        "opaque failure",
    );
    assert_eq!(
        owned.context.unwrap().target.as_deref(),
        Some("kernel-core")
    );

    assert_eq!(exact_mmake_target("$(CPU)-kernel"), None);
    assert_eq!(exact_mmake_target("kernel/core"), None);
    assert_eq!(
        exact_mmake_target("kernel-core"),
        Some("kernel-core".to_owned())
    );
    let unresolved = capability_diagnostic_for_target(
        Path::new("arch/example/mmakefile.src"),
        Some(24),
        "$(CPU)-kernel",
        "opaque failure",
    );
    assert!(unresolved.context.is_none());

    // The legacy helper remains unowned for capability failures that have no
    // provable target root.
    let unowned = capability_diagnostic(
        Path::new("arch/example/mmakefile.src"),
        None,
        "unowned failure",
    );
    assert!(unowned.context.is_none());

    let multiple = capability_diagnostics_for_targets(
        Path::new("arch/example/mmakefile.src"),
        None,
        ["kernel-exec".to_owned(), "kernel-debug".to_owned()],
        "multi-owner failure",
    );
    let owners = multiple
        .iter()
        .map(|diagnostic| {
            diagnostic
                .context
                .as_ref()
                .and_then(|context| context.target.as_deref())
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(owners, ["kernel-debug", "kernel-exec"]);

    let no_concrete_owners = capability_diagnostics_for_targets(
        Path::new("arch/example/mmakefile.src"),
        None,
        ["$(CPU)-kernel".to_owned(), "kernel/core".to_owned()],
        "unresolved multi-owner failure",
    );
    assert_eq!(no_concrete_owners.len(), 1);
    assert!(no_concrete_owners[0].context.is_none());
}

#[test]
fn recursive_collector_includes_keep_original_curdir_and_make_root() {
    let tree = TempTree::new();
    fs::create_dir_all(tree.0.join("shared")).unwrap();
    fs::create_dir_all(tree.0.join("module/path")).unwrap();
    fs::write(
        tree.0.join("shared/vars.mk"),
        "include nested.mk\ninclude $(SRCDIR)/$(CURDIR)/local.mk\n",
    )
    .unwrap();
    fs::write(tree.0.join("nested.mk"), "ROOT_RELATIVE_INCLUDE := yes\n").unwrap();
    fs::write(
        tree.0.join("shared/nested.mk"),
        "WRONG_INCLUDE_FILE_DIRECTORY := yes\n",
    )
    .unwrap();
    fs::write(
        tree.0.join("module/path/local.mk"),
        "ORIGINAL_MMAKE_CURDIR := yes\n",
    )
    .unwrap();
    fs::write(
        tree.0.join("shared/local.mk"),
        "WRONG_RECURSIVE_CURDIR := yes\n",
    )
    .unwrap();

    let mut visited = std::collections::HashSet::new();
    let inlined = crate::collector::inline_collector_make_includes(
        "include $(SRCDIR)/shared/vars.mk\n",
        &tree.0,
        Path::new("module/path"),
        &mut visited,
        8,
    );
    assert!(
        inlined.contains("ROOT_RELATIVE_INCLUDE := yes"),
        "{inlined}"
    );
    assert!(
        inlined.contains("ORIGINAL_MMAKE_CURDIR := yes"),
        "{inlined}"
    );
    assert!(
        !inlined.contains("WRONG_INCLUDE_FILE_DIRECTORY"),
        "{inlined}"
    );
    assert!(!inlined.contains("WRONG_RECURSIVE_CURDIR"), "{inlined}");
}

#[test]
fn every_declaration_in_a_file_is_seen() {
    // workbench/system/Wanderer/Classes and 13 other files declare several
    // modules with one %common at the end. The previous whole-file regex
    // ended on `(.*?)(?:%common|$)`, so the first match swallowed the rest
    // and 60 targets went missing.
    let src = "\
%build_module  mmake=wanderer-classes-icon modname=Icon modtype=mui files=icon
%build_module  mmake=wanderer-classes-iconlist modname=IconList modtype=mui files=iconlist
%build_module  mmake=wanderer-classes-iconlistview modname=IconListview modtype=mui files=iconlistview

%common
";
    let names: Vec<String> = macro_invocations(src)
        .iter()
        .filter(|i| i.name == "build_module")
        .filter_map(|i| macro_arg(&i.args, "mmake"))
        .collect();
    assert_eq!(
        names,
        vec![
            "wanderer-classes-icon",
            "wanderer-classes-iconlist",
            "wanderer-classes-iconlistview"
        ]
    );
}

#[test]
fn arguments_spread_over_lines_belong_to_their_declaration() {
    let src = "\
%build_prog mmake=aros-tcpip-apps-syslog \\
    progname=SysLog targetdir=$(EXEDIR) \\
    files=$(FILES)

%build_prog mmake=other progname=Other files=other
";
    let joined = join_continuations(src);
    let invs = macro_invocations(&joined);
    let progs: Vec<&super::Invocation> = invs.iter().filter(|i| i.name == "build_prog").collect();
    assert_eq!(progs.len(), 2);
    assert_eq!(macro_arg(&progs[0].args, "progname").unwrap(), "SysLog");
    assert_eq!(macro_arg(&progs[0].args, "files").unwrap(), "$(FILES)");
    assert_eq!(macro_arg(&progs[1].args, "progname").unwrap(), "Other");
}

#[test]
fn only_a_literal_empty_library_file_list_is_genmodule_only() {
    assert!(is_explicit_genmodule_only(
        "build_module",
        r#"mmake=x modname=x modtype=library files="""#,
        "library"
    ));
    for (invocation, args, mod_type) in [
        (
            "build_module",
            "mmake=x modname=x modtype=library files=$(EMPTY)",
            "library",
        ),
        (
            "build_module",
            r#"mmake=x modname=x modtype=library files="" cxxfiles=x"#,
            "library",
        ),
        (
            "build_module",
            r#"mmake=x modname=x modtype=device files="""#,
            "device",
        ),
        (
            "build_module_abi",
            r#"mmake=x modname=x modtype=library files="""#,
            "library",
        ),
        (
            "build_module",
            r#"mmake=x modname=x modtype=library files=""junk"#,
            "library",
        ),
        (
            "build_module",
            r#"mmake=x modname=x modtype=library notfiles="""#,
            "library",
        ),
    ] {
        assert!(
            !is_explicit_genmodule_only(invocation, args, mod_type),
            "unexpected generated-only acceptance: %{invocation} {args}"
        );
    }
}

#[test]
fn module_macro_form_preserves_invocation_spelling_and_defaults_for_legacy_json() {
    let tree = TempTree::new();
    let module = tree.0.join("arch/all-pc/module-forms");
    fs::create_dir_all(&module).unwrap();
    fs::write(
        module.join("fixture.conf"),
        "##begin config\nbasename Fixture\n##end config\n",
    )
    .unwrap();
    for source in ["full", "runtime", "simple", "program"] {
        fs::write(module.join(format!("{source}.c")), "").unwrap();
    }
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "%build_module mmake=full modname=full modtype=library conffile=fixture.conf files=full\n\
         %build_module_library mmake=runtime modname=runtime modtype=library conffile=fixture.conf files=runtime\n\
         %build_module_abi mmake=abi modname=abi modtype=library conffile=fixture.conf\n\
         %build_module_simple mmake=simple modname=simple modtype=library files=simple\n\
         %build_prog mmake=program progname=program files=program\n",
    )
    .unwrap();

    let parsed = super::parse_mmakefile_with_dirs(&file, &tree.0, &DirVars::load(&tree.0)).unwrap();
    assert!(
        parsed.skipped_programs.is_empty(),
        "{:?}",
        parsed.skipped_programs
    );
    let find = |name: &str| {
        parsed
            .targets
            .iter()
            .find(|target| target.mmake_name == name)
            .unwrap_or_else(|| panic!("missing parsed target {name}"))
    };
    for (name, expected) in [
        ("full", Some(ModuleMacroForm::Full)),
        ("runtime", Some(ModuleMacroForm::RuntimeOnly)),
        ("abi", Some(ModuleMacroForm::AbiOnly)),
        ("simple", Some(ModuleMacroForm::Simple)),
        ("program", None),
    ] {
        assert_eq!(find(name).module_macro, expected, "{name}");
    }

    // A config is not the source of this classification. The full and ABI
    // invocations both retain their own spelling even though both expose the
    // config-derived genmodule fact; the runtime-only form does not.
    assert!(find("full").genmodule_abi);
    assert!(find("abi").genmodule_abi);
    assert!(!find("runtime").genmodule_abi);

    let mut legacy_json = serde_json::to_value(find("full")).unwrap();
    assert!(
        legacy_json
            .as_object_mut()
            .unwrap()
            .remove("module_macro")
            .is_some()
    );
    let legacy: crate::ast::TargetDefinition = serde_json::from_value(legacy_json).unwrap();
    assert_eq!(legacy.module_macro, None);
    assert!(legacy.kobj_scoped_inputs.is_none());
}

#[test]
fn native_kobj_inputs_retain_declaration_scope_and_computed_defname() {
    use crate::kobj_scoped_inputs::ScopedMakeWords;
    let tree = TempTree::new();
    let module = tree.0.join("module");
    let opts = tree.0.join("arch/all-pc/module");
    fs::create_dir_all(&module).unwrap();
    fs::create_dir_all(&opts).unwrap();
    fs::write(module.join("body.c"), "int body;\n").unwrap();
    fs::write(opts.join("make.opts"), "USER_LDFLAGS += -static\n").unwrap();
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "USER_LDFLAGS := -first\n\
         -include $(SRCDIR)/arch/all-$(ARCH)/module/make.opts\n\
         -include $(SRCDIR)/arch/all-$(ARCH)/module/make.opts\n\
         USER_OBJS := first.o first.o\n\
         module_debug_LIBS := repeated repeated\n\
         %build_module_library mmake=first modname=module flavour=debug modtype=library files=body uselibs=\"stdc.static stdc.static\" funcinstr=no\n\
         USER_LDFLAGS :=\nUSER_OBJS :=\n\
         %build_module_simple mmake=second modname=simple modtype=library files=body\n\
         %build_module_abi mmake=abi modname=abi modtype=library\n",
    ).unwrap();
    let context = target_context("x86_64", "pc", "");
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &DirVars::load(&tree.0),
        &context,
    )
    .unwrap();
    let first = parsed
        .targets
        .iter()
        .find(|target| target.mmake_name == "first")
        .unwrap();
    let inputs = first.kobj_scoped_inputs.as_ref().unwrap();
    assert_eq!(inputs.defname, "module_debug");
    assert_eq!(inputs.included_make_opts.len(), 2);
    assert!(
        matches!(&inputs.use_libs, ScopedMakeWords::Exact { words, .. }
        if words == &["stdc.static", "stdc.static"])
    );
    assert!(
        matches!(&inputs.function_instrumentation, ScopedMakeWords::Exact { words, .. }
        if words == &["no"])
    );
    assert!(
        matches!(&inputs.user_ldflags, ScopedMakeWords::Exact { words, .. }
        if words == &["-first", "-static", "-static"])
    );
    assert!(
        matches!(&inputs.user_objects, ScopedMakeWords::Exact { words, .. }
        if words == &["first.o", "first.o"])
    );
    assert!(
        matches!(&inputs.defname_libs, ScopedMakeWords::Exact { words, .. }
        if words == &["repeated", "repeated"])
    );
    let second = parsed
        .targets
        .iter()
        .find(|target| target.mmake_name == "second")
        .unwrap();
    let inputs = second.kobj_scoped_inputs.as_ref().unwrap();
    assert!(matches!(
        &inputs.use_libs,
        ScopedMakeWords::KnownEmpty { .. }
    ));
    assert!(matches!(
        &inputs.function_instrumentation,
        ScopedMakeWords::Unresolved { .. }
    ));
    assert!(matches!(
        &inputs.user_ldflags,
        ScopedMakeWords::KnownEmpty { .. }
    ));
    assert!(matches!(
        &inputs.user_objects,
        ScopedMakeWords::KnownEmpty { .. }
    ));
    assert!(
        parsed
            .targets
            .iter()
            .find(|target| target.mmake_name == "abi")
            .unwrap()
            .kobj_scoped_inputs
            .is_none()
    );
}

#[test]
fn native_kobj_inputs_do_not_convert_unknown_assignments_to_empty() {
    use crate::kobj_scoped_inputs::ScopedMakeWords;
    let tree = TempTree::new();
    let file = tree.0.join("mmakefile.src");
    fs::write(tree.0.join("body.c"), "int body;\n").unwrap();
    fs::write(
        &file,
        "ifeq ($(UNKNOWN_LINK_SELECTION),1)\nUSER_OBJS := hidden.o\nendif\n\
         %build_module_simple mmake=unknown modname=unknown modtype=library files=body\n",
    )
    .unwrap();
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &DirVars::load(&tree.0),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    let inputs = parsed.targets[0].kobj_scoped_inputs.as_ref().unwrap();
    assert!(matches!(
        inputs.user_objects,
        ScopedMakeWords::Unresolved { .. }
    ));
    assert!(matches!(
        inputs.user_ldflags,
        ScopedMakeWords::KnownEmpty { .. }
    ));
}

#[test]
fn generated_module_meta_rules_keep_aliases_and_every_arch_endpoint() {
    let rules = implicit_module_meta_rules(
        "module-id",
        "module",
        "includes-set",
        &["dependency_rel".to_owned()],
        true,
        true,
        true,
    );
    let mut metas: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for rule in rules {
        metas
            .entry(rule.name)
            .or_default()
            .extend(rule.dependencies);
    }

    for (name, dependency) in [
        ("includes-set", "module-id-includes"),
        ("includes-module", "module-id-includes"),
        ("includes-module_rel", "module-id-includes"),
        ("linklibs-module", "module-id-linklib"),
        ("linklibs-module_rel", "module-id-linklib"),
        ("module-id-genmodfiles", "module-id-genmakefile"),
    ] {
        assert!(metas[name].contains(dependency), "{name} -> {dependency}");
    }
    for dependency in [
        "module-id-includes",
        "core-linklibs",
        "linklibs-dependency_rel",
        "module-id-${AROS_TARGET_CPU}",
    ] {
        assert!(metas["module-id"].contains(dependency), "{dependency}");
    }
    assert!(metas["module-id-quick"].contains("module-id"));
    for dependency in [
        "module-id-includes",
        "includes-dependency_rel",
        "module-id-${AROS_TARGET_CPU}-linklib",
    ] {
        assert!(
            metas["module-id-linklib"].contains(dependency),
            "{dependency}"
        );
    }
    for dependency in [
        "module-id-includes",
        "core-linklibs",
        "linklibs-dependency_rel",
        "module-id-${AROS_TARGET_CPU}-kobj",
        "module-id-${AROS_TARGET_CPU}",
    ] {
        assert!(metas["module-id-kobj"].contains(dependency), "{dependency}");
    }

    for suffix in [
        "",
        "-set-archincludes",
        "-linklib",
        "-kobj",
        "-kobj-quick",
        "-quick",
    ] {
        let leaf = format!(
            "module-id-${{AROS_TARGET_PLATFORM}}-${{AROS_TARGET_CPU}}-${{AROS_TARGET_VARIANT}}{suffix}"
        );
        assert!(metas.contains_key(&leaf), "missing {leaf}");
    }
    assert!(
        metas
            .values()
            .flatten()
            .all(|dependency| { dependency != "linklibs-" && dependency != "includes-" })
    );
}

#[test]
fn target_context_selects_build_invocations_and_reports_unknown_guards() {
    let joined = join_continuations(
        "ifneq ($(AROS_TARGET_CPU32),)\n\
             %build_linklib mmake=linklibs-only32 libname=only32 files=only32\n\
             else\n\
             %build_linklib mmake=linklibs-native libname=native files=native\n\
             endif\n\
             ifeq ($(EXTERNAL_SWITCH),yes)\n\
             %build_prog mmake=unknown progname=unknown files=unknown\n\
             endif\n",
    );

    for (context, expected) in [
        (target_context("x86_64", "pc", ""), "linklibs-only32"),
        (target_context("arm", "raspi", "hard"), "linklibs-native"),
    ] {
        let (_, states) = collect_vars_impl(&joined, Some(&context));
        let mut skipped = Vec::new();
        let invocations =
            select_target_invocations(&joined, Some(&states), Path::new("fixture"), &mut skipped);
        let names: Vec<String> = invocations
            .iter()
            .filter_map(|invocation| macro_arg(&invocation.args, "mmake"))
            .collect();
        assert_eq!(names, [expected]);
        assert_eq!(skipped.len(), 1, "{skipped:#?}");
        assert!(skipped[0].contains("mmake=unknown"), "{skipped:#?}");
    }
}

#[test]
fn target_context_preserves_upstream_toolchain_selectors_and_omissions() {
    let mut target = target_context("x86_64", "pc", "");
    target.mesa_version = Some("26.2.5".to_owned());
    target.target_llvm_ver = Some("23.0.0".to_owned());
    target.target_llvm_runtimes_style = Some("umbrella".to_owned());
    target.target_rust = Some("yes".to_owned());
    target.target_rust_ver = Some("1.98.1".to_owned());

    for (name, expected) in [
        ("OPT_MESAGL", "26.2.5"),
        ("TARGET_LLVM_VER", "23.0.0"),
        ("TARGET_LLVM_RUNTIMES_STYLE", "umbrella"),
        ("TARGET_RUST", "yes"),
        ("TARGET_RUST_VER", "1.98.1"),
    ] {
        assert_eq!(target.value_of(name).as_deref(), Some(expected));
    }

    // An altered selector must be observable as the altered value, rather
    // than silently falling back to a built-in Mesa/LLVM/Rust choice.
    target.target_llvm_ver = Some("24.0.0".to_owned());
    assert_eq!(
        target.value_of("TARGET_LLVM_VER").as_deref(),
        Some("24.0.0")
    );

    // Older callers omit all new selectors. No value is invented for them.
    let legacy = target_context("x86_64", "pc", "");
    for name in [
        "OPT_MESAGL",
        "TARGET_LLVM_VER",
        "TARGET_LLVM_RUNTIMES_STYLE",
        "TARGET_RUST",
        "TARGET_RUST_VER",
    ] {
        assert_eq!(legacy.value_of(name), None, "unexpected default for {name}");
    }
}

#[test]
fn target_context_selects_external_cmake_invocations() {
    let joined = join_continuations(
        "ifeq ($(AROS_TARGET_CPU),x86_64)\n\
             %build_with_cmake mmake=cmake-x86 srcdir=x prefix=x extraoptions=x\n\
             endif\n\
             ifeq ($(AROS_TARGET_CPU),arm)\n\
             %build_with_cmake mmake=cmake-arm srcdir=x prefix=x extraoptions=x\n\
             endif\n\
             ifeq ($(UNKNOWN_EXTERNAL_SWITCH),yes)\n\
             %build_with_cmake mmake=cmake-unknown srcdir=x prefix=x extraoptions=x\n\
             endif\n",
    );

    for (context, expected) in [
        (target_context("x86_64", "pc", ""), "cmake-x86"),
        (target_context("arm", "raspi", "hard"), "cmake-arm"),
    ] {
        let (_, states) = collect_vars_impl(&joined, Some(&context));
        let mut skipped = Vec::new();
        let invocations =
            select_target_invocations(&joined, Some(&states), Path::new("fixture"), &mut skipped);
        let selected: Vec<_> = invocations
            .iter()
            .filter(|invocation| invocation.name == "build_with_cmake")
            .filter_map(|invocation| macro_arg(&invocation.args, "mmake"))
            .collect();
        assert_eq!(selected, [expected]);
        assert_eq!(skipped.len(), 1, "{skipped:#?}");
        assert!(
            skipped[0].contains("%build_with_cmake mmake=cmake-unknown"),
            "{skipped:#?}"
        );
    }
}

#[test]
fn macro_argument_scanner_ignores_nested_and_quoted_assignments() {
    assert_eq!(
        macro_argument_names(
            "mmake=x extraoptions=\"-DFOO=yes INNER=not-an-argument\" \
                 srcdir=$(if $(COND),A=B,C=D) prefix=x"
        ),
        ["mmake", "extraoptions", "srcdir", "prefix"]
    );
}

/// Reads the AOM declaration of `source` for one target.
fn parsed_aom(
    source: &str,
    profile: &TargetContext,
) -> std::result::Result<crate::ast::ExternalCMakeDecl, String> {
    let root = root();
    let relative_dir = Path::new("workbench/classes/datatypes/heic");
    let joined = join_continuations(source);
    let (scope, states) = collect_vars_impl(&joined, Some(profile));
    let invocation =
        select_target_invocations(&joined, Some(&states), relative_dir, &mut Vec::new())
            .into_iter()
            .find(|invocation| {
                invocation.name == "build_with_cmake"
                    && macro_arg(&invocation.args, "mmake").as_deref()
                        == Some("datatypes-heic-linklibs-aom")
            })
            .unwrap();
    let (fetches, _) = crate::fetch::collect_fetches_with_scope(source, relative_dir, &scope);
    let directory_vars = dirs();
    let context = MakeExprContext::new(
        &scope,
        &directory_vars,
        invocation.line,
        &root,
        relative_dir,
    );
    external_cmake::parse(&invocation, &context, relative_dir, &fetches)
}

fn aom_recipe() -> String {
    read_source(&root().join("workbench/classes/datatypes/heic/mmakefile.src")).unwrap()
}

/// A target with the variables that `configure` leaves empty.
fn aom_context(cpu: &str, platform: &str, float_abi: &str) -> TargetContext {
    let mut context = target_context(cpu, platform, float_abi);
    context.make_variables.insert("NASM".into(), String::new());
    context
}

#[test]
fn aom_options_come_from_the_recipe_for_every_target() {
    let source = aom_recipe();
    for (cpu, platform, float_abi, specific) in [
        ("x86_64", "pc", "", vec!["-DAOM_TARGET_CPU=generic"]),
        (
            "arm",
            "raspi",
            "hard",
            vec![
                "-DAOM_TARGET_CPU=arm",
                "-DENABLE_NEON=0",
                "-DCONFIG_RUNTIME_CPU_DETECT=0",
            ],
        ),
        ("aarch64", "raspi", "", vec!["-DAOM_TARGET_CPU=aarch64"]),
        (
            "riscv64",
            "opensbi",
            "",
            vec!["-DAOM_TARGET_CPU=riscv64", "-DCONFIG_RUNTIME_CPU_DETECT=0"],
        ),
        (
            "riscv32",
            "esp32p4",
            "ilp32f",
            vec![
                "-DAOM_TARGET_CPU=riscv32",
                "-DENABLE_RVV=0",
                "-DCONFIG_RUNTIME_CPU_DETECT=0",
            ],
        ),
    ] {
        let mut context = aom_context(cpu, platform, float_abi);
        let declaration = parsed_aom(&source, &context).unwrap();
        for option in [
            "-DCONFIG_AV1_ENCODER=0",
            "-DCONFIG_AV1_DECODER=1",
            "-DCMAKE_BUILD_TYPE=Release",
        ] {
            assert!(
                declaration.options.iter().any(|actual| actual == option),
                "{cpu}: missing {option} in {:?}",
                declaration.options
            );
        }
        let selected = [
            "AOM_TARGET_CPU",
            "ENABLE_NEON",
            "ENABLE_RVV",
            "CONFIG_RUNTIME",
        ];
        let actual = declaration
            .options
            .iter()
            .filter(|option| {
                selected
                    .iter()
                    .any(|name| option.starts_with(&format!("-D{name}")))
            })
            .collect::<Vec<_>>();
        assert_eq!(actual, specific.iter().collect::<Vec<_>>(), "{cpu}");
        assert_eq!(
            declaration.provider_target,
            "datatypes-heic-linklibs-aom-external-aom"
        );
        assert_eq!(declaration.fetch_target, "linklibs-aom-fetch");
        assert_eq!(declaration.header_products.len(), 7);
        assert_eq!(
            declaration.auxiliary_products,
            ["${AROS_BUILD_DIR}/SYS/Developer/lib/pkgconfig/aom.pc"]
        );
        // The compiler family changes nothing in this recipe.
        context.toolchain = Some("gnu".to_owned());
        assert_eq!(parsed_aom(&source, &context).unwrap(), declaration);
    }
}

#[test]
fn aom_follows_a_changed_recipe_and_rejects_an_unknown_shape() {
    let source = aom_recipe();
    let context = aom_context("x86_64", "pc", "");
    let changed = source
        .replace(
            "-DENABLE_APPS=OFF",
            "-DENABLE_APPS=OFF -DENABLE_NEW_PART=OFF",
        )
        .replace("LIBAOMVERSION=3.15.3", "LIBAOMVERSION=3.16.0");
    let declaration = parsed_aom(&changed, &context).unwrap();
    assert!(
        declaration
            .options
            .iter()
            .any(|option| option == "-DENABLE_NEW_PART=OFF")
    );
    assert_eq!(
        declaration.source_dir,
        "${AROS_PORTS_DIR}/libaom/libaom-3.16.0"
    );

    for (from, to, reason) in [
        ("package=aom", "package=aom compiler=host", "argument set"),
        ("package=aom", "package=other", "package uses"),
        (
            "extraldflags=\"$(LIBAOM_LDFLAGS)\"",
            "extraldflags=\"-lstdc++\"",
            "extraldflags uses",
        ),
        (
            "extraoptions=\"$(LIBAOM_CMAKEOPTIONS)\"",
            "extraoptions=\"$(LIBAOM_UNKNOWN)\"",
            "cannot be evaluated",
        ),
        (
            "https://storage.googleapis.com/aom-releases",
            "https://unreviewed.invalid",
            "archive_origins",
        ),
        (
            "patches_specs=$(AOMPATCHSPEC)",
            "patches_specs=unreviewed.diff",
            "patches_specs",
        ),
    ] {
        let changed = source.replace(from, to);
        assert_ne!(changed, source, "{from}");
        let error = parsed_aom(&changed, &context).unwrap_err();
        assert!(error.contains(reason), "{from}: {error}");
    }
}

#[test]
fn target_context_selects_catalog_branches_and_reports_unknown_guards() {
    let tree = TempTree::new();
    let catalogs = tree.0.join("catalogs");
    fs::create_dir_all(&catalogs).unwrap();
    fs::write(catalogs.join("messages.cd"), "").unwrap();
    fs::write(catalogs.join("german.ct"), "").unwrap();
    let declaration = |mmake: &str| {
        format!(
            "%build_catalogs mmake={mmake} name=Sample subdir=Tools \
                 catalogs=german description=messages source=\"\" \
                 dir=$(TARGETDIR)/SYS/Locale/Catalogs\n"
        )
    };
    let source = format!(
        "ifeq ($(AROS_TARGET_CPU),x86_64)\n{}endif\n\
             ifeq ($(AROS_TARGET_CPU),arm)\n{}endif\n\
             ifeq ($(EXTERNAL_CATALOG_SWITCH),yes)\n{}endif\n",
        declaration("catalogs-x86"),
        declaration("catalogs-arm"),
        declaration("catalogs-unknown")
    );
    let file = catalogs.join("mmakefile.src");
    fs::write(&file, source).unwrap();
    let dirs = DirVars::load(&tree.0);

    for (context, expected) in [
        (target_context("x86_64", "pc", ""), "catalogs-x86"),
        (target_context("arm", "raspi", "hard"), "catalogs-arm"),
    ] {
        let parsed =
            super::parse_mmakefile_with_dirs_and_context(&file, &tree.0, &dirs, &context).unwrap();
        let names: Vec<_> = parsed
            .catalogs
            .iter()
            .map(|catalog| catalog.mmake.as_str())
            .collect();
        assert_eq!(names, [expected]);
        assert_eq!(parsed.skipped_catalogs.len(), 1);
        assert!(
            parsed.skipped_catalogs[0].contains("mmake=catalogs-unknown"),
            "{:#?}",
            parsed.skipped_catalogs
        );
    }
}

#[test]
fn boost_recursive_copies_render_sdk_roots_and_port_source() {
    let root = root();
    let dirs = dirs();
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &root.join("compiler/boost/mmakefile.src"),
        &root,
        &dirs,
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();

    assert!(parsed.skipped_copy_directories.is_empty(), "{parsed:#?}");
    assert_eq!(parsed.copy_directories.len(), 2);
    let geninc = parsed
        .copy_directories
        .iter()
        .find(|declaration| declaration.name == "compiler-boost-geninc-copy")
        .expect("GENINCDIR staging declaration");
    assert_eq!(geninc.source, "${AROS_PORTS_DIR}/boost/boost_1_92_0/boost");
    assert_eq!(geninc.destination, "${AROS_GENINC_DIR}/boost");
    let sdk = parsed
        .copy_directories
        .iter()
        .find(|declaration| declaration.name == "compiler-boost-includes-copy")
        .expect("SDK staging declaration");
    assert_eq!(sdk.source, geninc.source);
    assert_eq!(sdk.destination, "${AROS_SDK_INCLUDE_DIR}/boost");
}

#[test]
fn recursive_copy_collector_rejects_host_paths_and_unaudited_excludes() {
    let tree = TempTree::new();
    let module = tree.0.join("module");
    fs::create_dir_all(&module).unwrap();
    fs::create_dir_all(module.join("assets")).unwrap();
    let file = module.join("mmakefile.src");
    fs::write(
            &file,
            "%copy_dir_recursive mmake=safe-copy src=assets/. dst=$(TARGETDIR)/staged\n\
             %copy_dir_recursive mmake=host-copy src=/tmp/host dst=$(TARGETDIR)/staged\n\
             %copy_dir_recursive mmake=filtered-copy src=assets dst=$(TARGETDIR)/staged excludefiles=\"*.py\"\n",
        )
        .unwrap();
    let dirs = DirVars::load(&tree.0);
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &dirs,
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();

    assert_eq!(parsed.copy_directories.len(), 1, "{parsed:#?}");
    assert_eq!(parsed.copy_directories[0].name, "safe-copy");
    assert_eq!(
        parsed.copy_directories[0].source,
        "${AROS_SOURCE_DIR}/module/assets"
    );
    assert_eq!(
        parsed.copy_directories[0].destination,
        "${AROS_BUILD_DIR}/staged"
    );
    assert_eq!(parsed.skipped_copy_directories.len(), 2, "{parsed:#?}");
    assert!(
        parsed
            .skipped_copy_directories
            .iter()
            .any(|message| message.contains("host-copy"))
    );
    assert!(
        parsed
            .skipped_copy_directories
            .iter()
            .any(|message| message.contains("filtered-copy"))
    );
}

#[test]
fn a_reassigned_list_is_read_as_of_each_declaration() {
    // arch/m68k-amiga/c/mmakefile.src, reduced. Reading the file-global
    // value gave both declarations `gdbstop`, so two targets claimed the
    // same output path and Ninja refused to generate the build.
    let src = "\
FILES := gdbstub

%build_progs mmake=workbench-c-m68k-gdbstub files=$(FILES) targetdir=$(AROS_C)

FILES := gdbstop

%build_progs mmake=workbench-c-m68k-misc files=$(FILES) targetdir=$(AROS_C)
";
    let joined = join_continuations(src);
    let scope = collect_vars(&joined);
    let invs = macro_invocations(&joined);
    assert_eq!(invs.len(), 2);

    let first = scope.snapshot(invs[0].line);
    assert_eq!(first.get("FILES").unwrap(), &vec!["gdbstub".to_owned()]);
    let second = scope.snapshot(invs[1].line);
    assert_eq!(second.get("FILES").unwrap(), &vec!["gdbstop".to_owned()]);
}

#[test]
fn a_declaration_does_not_see_a_later_assignment() {
    let src = "%build_prog mmake=a progname=A files=$(F)\nF := late\n";
    let joined = join_continuations(src);
    let scope = collect_vars(&joined);
    let invs = macro_invocations(&joined);
    assert!(
        !scope.snapshot(invs[0].line).contains_key("F"),
        "a declaration must not read an assignment made after it"
    );
}

#[test]
fn a_self_referential_assignment_keeps_the_earlier_value() {
    let src = "FILES := a b\nFILES := $(FILES) c\n%build_prog mmake=m progname=M files=$(FILES)\n";
    let joined = join_continuations(src);
    let scope = collect_vars(&joined);
    let invs = macro_invocations(&joined);
    assert_eq!(
        scope.snapshot(invs[0].line).get("FILES").unwrap(),
        &vec!["a".to_owned(), "b".to_owned(), "c".to_owned()]
    );
}

#[test]
fn appended_values_accumulate_in_the_positional_snapshot_and_raw_value() {
    let src =
        "ICONS := A B\nICONS += C D\n%build_icons mmake=x icons=$(ICONS) dir=x\nICONS += late\n";
    let joined = join_continuations(src);
    let scope = collect_vars(&joined);
    let inv = &macro_invocations(&joined)[0];
    assert_eq!(
        scope.snapshot(inv.line).get("ICONS").unwrap(),
        &vec![
            "A".to_owned(),
            "B".to_owned(),
            "C".to_owned(),
            "D".to_owned()
        ]
    );
    assert_eq!(scope.raw_at("ICONS", inv.line).as_deref(), Some("A B C D"));
}

#[test]
fn poseidon_static_runtime_applies_to_the_simple_module() {
    let root = root();
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &root.join("rom/usb/poseidon/mmakefile.src"),
        &root,
        &dirs(),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    let targets: BTreeMap<_, _> = parsed
        .targets
        .iter()
        .map(|target| (target.mmake_name.as_str(), target))
        .collect();
    let poseidon = targets.get("kernel-usb-poseidon").unwrap();
    let usbromstartup = targets.get("kernel-usb-usbromstartup").unwrap();

    assert_eq!(poseidon.spec_switches, ["static"]);
    assert_eq!(usbromstartup.spec_switches, ["static"]);
}

#[test]
fn conditional_assignments_are_visible_to_strict_expression_callers() {
    let joined = join_continuations(
        "FILES := common\n\
             ifeq ($(ARCH),pc)\n\
             FILES += pc-only\n\
             else\n\
             FILES += other-only\n\
             endif\n\
             %build_prog mmake=x progname=x files=$(FILES)\n",
    );
    let invocation = macro_invocations(&joined).remove(0);
    let scope = collect_vars(&joined);

    assert!(scope.conditionally_assigned_before("FILES", invocation.line));
    // Preserve the existing raw view for collectors that partition and
    // evaluate Make branches themselves.
    assert_eq!(
        scope.raw_at("FILES", invocation.line).as_deref(),
        Some("common pc-only other-only")
    );
    assert!(!scope.conditionally_assigned_before("UNRELATED", invocation.line));
}

#[test]
fn target_context_selects_one_conditional_branch_without_merging() {
    let joined = join_continuations(
        "FILES := common\n\
             ifeq ($(AROS_TARGET_CPU),x86_64)\n\
             FILES += x86-only\n\
             else ifeq ($(AROS_TARGET_CPU),aarch64)\n\
             FILES += arm64-only\n\
             else\n\
             FILES += other-only\n\
             endif\n\
             %build_prog mmake=x progname=x files=$(FILES)\n",
    );
    let invocation = macro_invocations(&joined).remove(0);

    let x86 = collect_vars_with_context(&joined, &target_context("x86_64", "pc", ""));
    assert_eq!(
        x86.raw_at("FILES", invocation.line).as_deref(),
        Some("common x86-only")
    );
    assert!(!x86.conditionally_assigned_before("FILES", invocation.line));

    let aarch64 = collect_vars_with_context(&joined, &target_context("aarch64", "raspi", ""));
    assert_eq!(
        aarch64.raw_at("FILES", invocation.line).as_deref(),
        Some("common arm64-only")
    );
    assert!(!aarch64.conditionally_assigned_before("FILES", invocation.line));
}

#[test]
fn unknown_target_condition_is_unsafe_and_never_merged() {
    let joined = join_continuations(
        "FILES := common\n\
             ifeq ($(UNCONFIGURED_SWITCH),yes)\n\
             FILES += enabled\n\
             else\n\
             FILES += disabled\n\
             endif\n\
             %build_prog mmake=x progname=x files=$(FILES)\n",
    );
    let invocation = macro_invocations(&joined).remove(0);
    let scope = collect_vars_with_context(&joined, &target_context("x86_64", "pc", ""));
    assert_eq!(
        scope.raw_at("FILES", invocation.line).as_deref(),
        Some("common")
    );
    assert!(scope.conditionally_assigned_before("FILES", invocation.line));
}

#[test]
fn a_seen_local_switch_has_make_empty_value_but_an_external_name_stays_unknown() {
    let joined = join_continuations(
        "FILES := common\n\
             #LOCAL_DISABLED=yes\n\
             ifeq ($(AROS_TARGET_CPU),x86_64)\n\
             LOCAL_CPU_FEATURE=yes\n\
             endif\n\
             ifeq ($(LOCAL_DISABLED),yes)\n\
             FILES += disabled-comment-option\n\
             endif\n\
             ifeq ($(LOCAL_CPU_FEATURE),yes)\n\
             FILES += cpu-feature\n\
             endif\n\
             %build_prog mmake=x progname=x files=$(FILES)\n",
    );
    let invocation = macro_invocations(&joined).remove(0);
    let arm = collect_vars_with_context(&joined, &target_context("arm", "raspi", "hard"));
    assert_eq!(
        arm.raw_at("FILES", invocation.line).as_deref(),
        Some("common")
    );
    assert!(!arm.conditionally_assigned_before("FILES", invocation.line));

    let external = join_continuations(
        "FILES := common\n\
             ifeq ($(EXTERNAL_CONFIG),yes)\n\
             FILES += configured\n\
             endif\n\
             %build_prog mmake=x progname=x files=$(FILES)\n",
    );
    let invocation = macro_invocations(&external).remove(0);
    let arm = collect_vars_with_context(&external, &target_context("arm", "raspi", "hard"));
    assert!(arm.conditionally_assigned_before("FILES", invocation.line));
}

#[test]
fn target_context_evaluates_local_constants_and_make_filters() {
    let joined = join_continuations(
        "DEBUG_ACPI := no\n\
             FILES := common\n\
             ifeq ($(DEBUG_ACPI),yes)\n\
             FILES += debug\n\
             else\n\
             FILES += release\n\
             endif\n\
             ifneq (,$(filter arm aarch64,$(AROS_TARGET_CPU)))\n\
             FILES += arm-family\n\
             endif\n\
             %build_prog mmake=x progname=x files=$(FILES)\n",
    );
    let invocation = macro_invocations(&joined).remove(0);
    let scope = collect_vars_with_context(&joined, &target_context("aarch64", "raspi", ""));
    assert_eq!(
        scope.raw_at("FILES", invocation.line).as_deref(),
        Some("common release arm-family")
    );
    assert!(!scope.conditionally_assigned_before("FILES", invocation.line));
}

#[test]
fn a_conditional_assignment_does_not_overwrite_an_existing_value() {
    let scope = collect_vars("A := first\nA ?= second\n%build_prog mmake=x progname=X\n");
    assert_eq!(scope.raw_at("A", usize::MAX).as_deref(), Some("first"));
}

#[test]
fn a_posix_simple_assignment_is_not_mistaken_for_colon_equals() {
    let scope = collect_vars("A ::= immediate\n%build_prog mmake=x progname=X\n");
    assert_eq!(scope.raw_at("A", usize::MAX).as_deref(), Some("immediate"));
}

#[test]
fn an_assignment_comment_is_not_a_list_item() {
    let scope = collect_vars(
        "FILES := SerialClass SerialUnitClass #unix_funcs\n\
             %build_module mmake=x modname=x files=$(FILES)\n",
    );
    assert_eq!(
        scope.raw_at("FILES", usize::MAX).as_deref(),
        Some("SerialClass SerialUnitClass")
    );
}

#[test]
fn a_continued_list_is_one_assignment() {
    let src = "QPARTFILES  := \\\n    QP_Main \\\n    QP_Gui\n%build_prog mmake=m progname=M files=$(QPARTFILES)\n";
    let joined = join_continuations(src);
    let scope = collect_vars(&joined);
    let invs = macro_invocations(&joined);
    assert_eq!(
        scope.snapshot(invs[0].line).get("QPARTFILES").unwrap(),
        &vec!["QP_Main".to_owned(), "QP_Gui".to_owned()]
    );
}

#[test]
fn an_argument_name_must_match_at_a_word_boundary() {
    // Searching for `files=` as a substring also hits `linklibfiles=` and
    // `cxxfiles=`, and would return the wrong list.
    let args = "mmake=x linklibfiles=\"a b\" cxxfiles=c files=\"d e\"";
    assert_eq!(macro_arg(args, "files").unwrap(), "d e");
    assert_eq!(macro_arg(args, "linklibfiles").unwrap(), "a b");
    assert_eq!(macro_arg(args, "cxxfiles").unwrap(), "c");
}

#[test]
fn a_missing_argument_is_none() {
    assert!(macro_arg("mmake=x files=y", "progname").is_none());
    // An empty value is not a value.
    assert!(macro_arg("mmake=x progname= files=y", "progname").is_none());
}

#[test]
fn a_dot_survives_sanitising() {
    assert_eq!(sanitize_ident("atheros5000.device"), "atheros5000.device");
    assert_eq!(sanitize_ident("wasapiaudio.dll"), "wasapiaudio.dll");
    assert_eq!(sanitize_ident("odd/name"), "odd_name");
}

#[test]
fn known_dynamic_meta_target_variables_become_cmake_references() {
    assert_eq!(
        render_meta_token("iconset-$(AROS_TARGET_ICONSET)-wbench-icons").unwrap(),
        "iconset-${AROS_TARGET_ICONSET}-wbench-icons"
    );
    assert_eq!(
        render_meta_token("includes-$(ARCH)-$(CPU)").unwrap(),
        "includes-${AROS_TARGET_PLATFORM}-${AROS_TARGET_CPU}"
    );
    assert_eq!(
        render_meta_token("distfiles-$(AROS_TARGET_PLATFORM)").unwrap(),
        "distfiles-${AROS_TARGET_LEGACY_PLATFORM}"
    );
    assert_eq!(
        render_meta_token("grub2-efi32-$(AROS_TARGET_CPU32)-quick").unwrap(),
        "grub2-efi32-${AROS_TARGET_CPU32}-quick"
    );
    assert_eq!(
        render_meta_token("mesa3d-linklib-galliumauxiliary-$(AROS_TOOLCHAIN)").unwrap(),
        "mesa3d-linklib-galliumauxiliary-${AROS_TOOLCHAIN}"
    );
    assert!(render_meta_token("target-$(SOMETHING_UNKNOWN)").is_none());
}

#[test]
fn a_native_policy_global_keeps_the_literal_toolchain_in_meta_targets() {
    let globals =
        std::collections::BTreeMap::from([("AROS_TOOLCHAIN".to_owned(), "gnu".to_owned())]);
    assert_eq!(
        render_meta_token_with("workbench-devs-networks-$(AROS_TOOLCHAIN)", &globals).unwrap(),
        "workbench-devs-networks-gnu"
    );
}

#[test]
fn a_disabled_line_is_skipped_inside_a_continued_list() {
    assert_eq!(
        join_mm_continuations(
            "#MM- all : \\\n#MM  one \\\n##MM  off \\\n#MM  two\n\n#MM- end : \\\n#MM  one \\\n##MM  off\nrule:\n"
        ),
        "#MM- all : one two\n\n#MM- end : one\nrule:\n"
    );
}

#[test]
fn an_empty_meta_rule_does_not_consume_the_next_make_rule() {
    let source = "#MM setup-ppc :\nsetup-ppc : preplink\n";
    let joined = join_mm_continuations(source);
    let captured = META_RULE_RE.captures_iter(&joined).next().unwrap();
    assert_eq!(&captured[1], "setup-ppc");
    assert_eq!(captured[2].trim(), "");
}

#[test]
fn non_macro_lines_are_ignored() {
    let src = "FILES := a b c\n# %build_module in a comment\n%common\n";
    let invs = macro_invocations(src);
    let names: Vec<&str> = invs.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, vec!["common"]);
}

#[test]
fn a_name_argument_resolves_through_a_variable() {
    // external/openurl declares progname=$(EXE) with EXE := OpenURL.
    // Sanitising it verbatim produced the target name __EXE_, and two such
    // targets then collided on the same output file.
    let mut vars = std::collections::HashMap::new();
    vars.insert("EXE".to_owned(), vec!["OpenURL".to_owned()]);
    assert_eq!(
        crate::sources::resolve_name("$(EXE)", &vars).unwrap(),
        "OpenURL"
    );
    assert_eq!(
        crate::sources::resolve_name("mesa3dgl$(EXE)", &vars).unwrap(),
        "mesa3dglOpenURL"
    );
}

#[test]
fn an_unresolvable_name_is_refused() {
    let vars = std::collections::HashMap::new();
    assert!(crate::sources::resolve_name("$(EXENAME)", &vars).is_none());
    // A variable holding a list cannot name one target.
    let mut many = std::collections::HashMap::new();
    many.insert("L".to_owned(), vec!["a".to_owned(), "b".to_owned()]);
    assert!(crate::sources::resolve_name("$(L)", &many).is_none());
}

#[test]
fn all_four_source_lists_are_read() {
    // developer/debug/test/cplusplus declares files="" cxxfiles="exception".
    let vars = std::collections::HashMap::new();
    let (srcs, declared) = crate::sources::macro_sources(
        r#"mmake=x progname=exception files="" cxxfiles="exception""#,
        &vars,
    );
    assert!(declared);
    assert_eq!(srcs, vec!["exception"]);
}

#[test]
fn nothing_declared_is_distinct_from_nothing_resolved() {
    let vars = std::collections::HashMap::new();
    let (srcs, declared) = crate::sources::macro_sources("mmake=x progname=p", &vars);
    assert!(srcs.is_empty());
    assert!(!declared, "no list was given at all");

    let (srcs, declared) = crate::sources::macro_sources("mmake=x files=$(UNKNOWN)", &vars);
    assert!(srcs.is_empty());
    assert!(declared, "a list was given but did not resolve");
}

#[test]
fn strict_expression_fallback_keeps_language_lanes_and_rejects_conditions() {
    let root = root();
    let dirs = dirs();
    let joined = join_continuations(
        "PORTROOT := $(PORTSDIR)/fixture\n\
             CFILES := one two\n\
             CXXFILES := three four\n\
             %build_linklib mmake=ok libname=ok \\\n+                 files=\"$(addprefix $(PORTROOT)/,$(CFILES))\" \\\n+                 cxxfiles=\"$(addprefix $(PORTROOT)/,$(CXXFILES))\"\n",
    );
    let scope = collect_vars(&joined);
    let invocation = macro_invocations(&joined).remove(0);
    let legacy = scope.snapshot(invocation.line);
    let context = MakeExprContext::new(&scope, &dirs, invocation.line, &root, Path::new("fixture"));
    let sources = evaluate_macro_sources(&invocation.args, &legacy, &context).unwrap();
    assert_eq!(
        sources.c,
        [
            "${AROS_PORTS_DIR}/fixture/one",
            "${AROS_PORTS_DIR}/fixture/two"
        ]
    );
    assert_eq!(
        sources.cxx,
        [
            "${AROS_PORTS_DIR}/fixture/three",
            "${AROS_PORTS_DIR}/fixture/four"
        ]
    );

    let conditional = join_continuations(
        "FILES := common\n\
             ifeq ($(ARCH),pc)\n\
             FILES += pc-only\n\
             endif\n\
             %build_linklib mmake=unsafe libname=unsafe \\\n+                 files=\"$(addprefix source/,$(FILES))\"\n",
    );
    let scope = collect_vars(&conditional);
    let invocation = macro_invocations(&conditional).remove(0);
    let legacy = scope.snapshot(invocation.line);
    let context = MakeExprContext::new(&scope, &dirs, invocation.line, &root, Path::new("fixture"));
    let error = evaluate_macro_sources(&invocation.args, &legacy, &context).unwrap_err();
    assert!(error.contains("unevaluated Make conditional"), "{error}");

    let partial = join_continuations(
        "FILES := common\n\
             ifeq ($(ARCH),pc)\n\
             FILES += pc-only\n\
             else\n\
             FILES += arm-only\n\
             endif\n\
             %build_linklib mmake=legacy libname=legacy \\\n+                 files=$(FILES) cxxfiles=$(UNKNOWN_CXX)\n",
    );
    let scope = collect_vars(&partial);
    let invocation = macro_invocations(&partial).remove(0);
    let legacy = scope.snapshot(invocation.line);
    let context = MakeExprContext::new(&scope, &dirs, invocation.line, &root, Path::new("fixture"));
    let error = evaluate_macro_sources(&invocation.args, &legacy, &context).unwrap_err();
    assert!(error.contains("unevaluated Make conditional"), "{error}");

    let mixed = join_continuations(
        "FILES := common\n\
             %build_linklib mmake=legacy libname=legacy \\\n+                 files=$(FILES) cxxfiles=$(UNKNOWN_CXX)\n",
    );
    let scope = collect_vars(&mixed);
    let invocation = macro_invocations(&mixed).remove(0);
    let legacy = scope.snapshot(invocation.line);
    let context = MakeExprContext::new(&scope, &dirs, invocation.line, &root, Path::new("fixture"));
    let sources = evaluate_macro_sources(&invocation.args, &legacy, &context).unwrap();
    assert_eq!(sources.c, ["common"]);
    assert!(sources.cxx.is_empty());
    assert_eq!(sources.diagnostics.len(), 1, "{:#?}", sources.diagnostics);
    assert!(sources.diagnostics[0].contains("UNKNOWN_CXX"));
}

#[test]
fn freetype_keeps_independent_prefixed_source_fragments() {
    let root = root();
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &root.join("workbench/libs/freetype2/mmakefile.src"),
        &root,
        &dirs(),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    let target = parsed
        .targets
        .iter()
        .find(|target| target.mmake_name == "workbench-libs-freetype-linklib")
        .expect("the independently resolvable FT2 source block must retain the target");
    assert!(!target.source_files.is_empty());
    assert!(
        target
            .source_files
            .iter()
            .all(|source| source.starts_with("${AROS_PORTS_DIR}/freetype2/freetype-2.15.0/src/"))
    );
    assert!(
        target
            .source_files
            .iter()
            .any(|source| source.ends_with("/gzip/ftgzip"))
    );
    assert!(
        !target
            .source_files
            .iter()
            .any(|source| source == "gzip/ftgzip")
    );
    assert!(parsed.partial_source_lists.iter().any(|diagnostic| {
        diagnostic.contains("workbench-libs-freetype-linklib")
            && diagnostic.contains("omitted unresolved source fragment")
    }));
    assert!(parsed.source_inventory_patterns.iter().any(|pattern| {
        pattern == "${AROS_PORTS_DIR}/freetype2/freetype-2.15.0/builds/aros/src/base/*.c"
    }));
}

#[test]
fn mesa_included_config_resolves_fetch_and_public_headers_for_all_profiles() {
    let root = root();
    let dirs = dirs();
    let file = root.join("workbench/libs/mesa/mmakefile.src");

    for (cpu, platform, float_abi) in [
        ("x86_64", "pc", ""),
        ("arm", "raspi", "hard"),
        ("aarch64", "raspi", ""),
        ("riscv64", "sbi", ""),
    ] {
        let parsed = super::parse_mmakefile_with_dirs_and_context(
            &file,
            &root,
            &dirs,
            &target_context(cpu, platform, float_abi),
        )
        .unwrap();

        assert!(
            parsed.skipped_fetches.is_empty(),
            "{cpu}: {:#?}",
            parsed.skipped_fetches
        );
        assert!(
            parsed.skipped_copy_includes.is_empty(),
            "{cpu}: {:#?}",
            parsed.skipped_copy_includes
        );
        let [fetch] = parsed.fetches.as_slice() else {
            panic!("{cpu}: {:#?}", parsed.fetches);
        };
        assert_eq!(fetch.name, "mesa3d-fetch");
        assert_eq!(fetch.archive, "mesa-26.3.0");
        // The recipe states no digest; `known-archives.pins` has the file.
        assert_eq!(fetch.suffixes, "tar.xz");
        assert!(fetch.checksums.starts_with("mesa-26.3.0.tar.xz=sha256:"));
        assert_eq!(fetch.destination, "${AROS_PORTS_DIR}/mesa");
        assert_eq!(fetch.location, "${AROS_PORTS_SOURCE_DIR}");
        assert!(fetch.origins.ends_with("older-versions/26.x"));
        assert_eq!(fetch.patches, "mesa-26.3.0-aros.diff:mesa-26.3.0:-p1");

        assert_eq!(parsed.copy_includes.len(), 5, "{cpu}");
        assert!(
            parsed
                .copy_includes
                .iter()
                .all(|copy| copy.name == "mesa3d-includes-copy" && copy.flatten)
        );
        let headers: BTreeMap<_, _> = parsed
            .copy_includes
            .iter()
            .map(|copy| (copy.dest.as_str(), copy.patterns.as_slice()))
            .collect();
        let optional: Vec<_> = parsed
            .copy_includes
            .iter()
            .flat_map(|copy| {
                copy.optional_patterns
                    .iter()
                    .map(|pattern| (copy.dest.as_str(), pattern.as_str()))
            })
            .collect();
        assert_eq!(optional, [("EGL", "eglextchromium.h")]);
        assert_eq!(headers["GL"], ["gl.h", "glext.h"]);
        assert_eq!(headers["KHR"], ["khrplatform.h"]);
        assert_eq!(
            headers["EGL"],
            ["egl.h", "eglext.h", "eglplatform.h", "eglmesaext.h"]
        );
        assert_eq!(
            headers["vulkan"],
            ["vulkan.h", "vulkan_core.h", "vk_icd.h", "vk_platform.h"]
        );
        assert_eq!(
            headers["vk_video"],
            [
                "vulkan_video_codecs_common.h",
                "vulkan_video_codec_h264std.h",
                "vulkan_video_codec_h264std_decode.h",
                "vulkan_video_codec_h264std_encode.h",
                "vulkan_video_codec_h265std.h",
                "vulkan_video_codec_h265std_decode.h",
                "vulkan_video_codec_h265std_encode.h",
                "vulkan_video_codec_av1std.h",
                "vulkan_video_codec_av1std_decode.h",
                "vulkan_video_codec_av1std_encode.h",
                "vulkan_video_codec_vp9std.h",
                "vulkan_video_codec_vp9std_decode.h"
            ]
        );
        assert_eq!(
            parsed
                .copy_includes
                .iter()
                .map(|copy| copy.patterns.len())
                .sum::<usize>(),
            23
        );
        assert!(parsed.copy_includes.iter().all(|copy| {
            copy.source_dir
                .starts_with("${AROS_PORTS_DIR}/mesa/mesa-26.3.0/include/")
        }));
    }
}

#[test]
fn real_cpu32_build_invocations_are_absent_on_arm_and_present_on_x86() {
    let root = root();
    let dirs = dirs();
    for (path, mmake) in [
        ("compiler/alib/mmakefile.src", "linklibs-amiga32"),
        (
            "compiler/arossupport/mmakefile.src",
            "linklibs-arossupport32",
        ),
        ("compiler/autoinit/mmakefile.src", "linklibs-autoinit32"),
    ] {
        let arm = super::parse_mmakefile_with_dirs_and_context(
            &root.join(path),
            &root,
            &dirs,
            &target_context("arm", "raspi", "hard"),
        )
        .unwrap();
        assert!(
            arm.targets.iter().all(|target| target.mmake_name != mmake),
            "{mmake} leaked into ARM"
        );

        let x86 = super::parse_mmakefile_with_dirs_and_context(
            &root.join(path),
            &root,
            &dirs,
            &target_context("x86_64", "pc", ""),
        )
        .unwrap();
        assert!(
            x86.targets.iter().any(|target| target.mmake_name == mmake),
            "{mmake} was lost on x86_64"
        );
    }
}

#[test]
fn real_tree_e1_resolves_exactly_48_targets_without_merging_cxx_sources() {
    let root = root();
    let dirs = dirs();
    let files = [
        "developer/debug/test/freetype/mmakefile.src",
        "external/bz2/mmakefile.src",
        "tools/mkamikeymap/mmakefile.src",
        "workbench/classes/datatypes/heic/mmakefile.src",
        "workbench/classes/datatypes/jpegxl/mmakefile.src",
        "workbench/classes/datatypes/webp/mmakefile.src",
        "workbench/libs/codesets/mmakefile.src",
        "workbench/libs/expat/mmakefile.src",
        "workbench/libs/jpeg/mmakefile.src",
        "workbench/libs/lzma/mmakefile.src",
        "workbench/libs/utf8proc/mmakefile.src",
    ];
    let expected: BTreeSet<&str> = "
            test-freetype-lib-graph test-freetype-lib-common test-freetype-lib-ftcommon
            test-freetype-ftstring test-freetype-ftstring-static test-freetype-ftview
            test-freetype-ftview-static external-bz2-lib linklibs-bz2-nostdio
            external-bz2-bzip2-bin external-bz2-bzip2recover-bin tools-mkkeymap
            tools-mkamikeymap datatypes-heic-linklibs-de265 datatypes-heic-linklibs-heif
            datatypes-jpegxl-linklibs-brotli datatypes-jpegxl-linklibs-hwy
            datatypes-jpegxl-linklibs-jxl datatypes-webp-linklibs-webpdecode
            datatypes-webp-linklibs-webpencode datatypes-webp-linklibs-webputils
            workbench-libs-codesets-library linklibs-codesets libcodesets-test-b64d
            libcodesets-test-b64e libcodesets-test-detectcodeset
            libcodesets-test-utf8tostrhook libcodesets-test-demo1 libcodesets-test-convert
            libcodesets-test-autoopen workbench-libs-expat-lib workbench-libs-expat-examples
            workbench-libs-jpeg workbench-libs-lzma-library linklibs-lzma
            workbench-libs-utf8proc-library linklibs-utf8proc
            workbench-libs-utf8proc-tests-case workbench-libs-utf8proc-tests-charwidth
            workbench-libs-utf8proc-tests-custom workbench-libs-utf8proc-tests-grapheme
            workbench-libs-utf8proc-tests-iscase workbench-libs-utf8proc-tests-iterate
            workbench-libs-utf8proc-tests-maxdecomposition workbench-libs-utf8proc-tests-misc
            workbench-libs-utf8proc-tests-norm workbench-libs-utf8proc-tests-printproperty
            workbench-libs-utf8proc-tests-valid
        "
    .split_whitespace()
    .collect();
    assert_eq!(expected.len(), 48);

    let mut targets = BTreeMap::new();
    for file in files {
        let parsed = super::parse_mmakefile_with_dirs(&root.join(file), &root, &dirs).unwrap();
        for target in parsed.targets {
            if expected.contains(target.mmake_name.as_str()) {
                targets.insert(target.mmake_name.clone(), target);
            }
        }
    }
    assert_eq!(
        targets.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        expected
    );

    let cxx_targets: BTreeSet<&str> = targets
        .iter()
        .filter(|(_, target)| !target.cxx_source_files.is_empty())
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(
        cxx_targets,
        BTreeSet::from([
            "datatypes-heic-linklibs-de265",
            "datatypes-heic-linklibs-heif",
            "datatypes-jpegxl-linklibs-hwy",
            "datatypes-jpegxl-linklibs-jxl",
        ])
    );
    assert_eq!(
        targets["datatypes-heic-linklibs-de265"]
            .cxx_source_files
            .len(),
        34
    );
    assert_eq!(
        targets["datatypes-heic-linklibs-heif"]
            .cxx_source_files
            .len(),
        119
    );
    assert_eq!(
        targets["datatypes-jpegxl-linklibs-hwy"]
            .cxx_source_files
            .len(),
        7
    );
    assert_eq!(
        targets["datatypes-jpegxl-linklibs-jxl"]
            .cxx_source_files
            .len(),
        76
    );

    let port_targets = targets
        .values()
        .filter(|target| {
            target
                .source_files
                .iter()
                .chain(&target.cxx_source_files)
                .any(|source| source.starts_with("${AROS_PORTS_DIR}/"))
        })
        .count();
    assert_eq!(port_targets, 46);
    assert!(targets.values().all(|target| {
        target
            .source_files
            .iter()
            .chain(&target.cxx_source_files)
            .all(|source| !source.contains("/Volumes/Dev/"))
    }));
}

#[test]
fn concrete_profiles_keep_core_conditional_targets_and_select_png_sources() {
    let root = root();
    let dirs = dirs();
    let files = [
        "arch/all-hosted/filesys/emul_handler/mmakefile.src",
        "arch/all-native/acpica/mmakefile.src",
        "arch/all-unix/hidd/unixio/mmakefile.src",
        "arch/arm-all/arm-aeabi/mmakefile.src",
        "rom/kernel/mmakefile.src",
        "workbench/libs/png/mmakefile.src",
    ];
    let expected: BTreeSet<&str> = BTreeSet::from([
        "kernel-fs-emul",
        "kernel-acpica-sharedlib",
        "kernel-unixio",
        "linklibs-aeabi",
        "kernel-kernel",
        "workbench-libs-png",
        "linklibs-png-nostdio",
    ]);

    for (cpu, platform, float_abi) in [
        ("x86_64", "pc", ""),
        ("arm", "raspi", "hard"),
        ("aarch64", "raspi", ""),
        ("riscv64", "opensbi", ""),
    ] {
        let target = target_context(cpu, platform, float_abi);
        let mut parsed_targets = BTreeMap::new();
        let mut skipped = Vec::new();
        for file in files {
            let parsed = super::parse_mmakefile_with_dirs_and_context(
                &root.join(file),
                &root,
                &dirs,
                &target,
            )
            .unwrap();
            skipped.extend(parsed.skipped_programs);
            for parsed_target in parsed.targets {
                if expected.contains(parsed_target.mmake_name.as_str()) {
                    parsed_targets.insert(parsed_target.mmake_name.clone(), parsed_target);
                }
            }
        }
        assert_eq!(
            parsed_targets
                .keys()
                .map(String::as_str)
                .collect::<BTreeSet<_>>(),
            expected,
            "{cpu}-{platform}: {skipped:#?}"
        );

        let png = &parsed_targets["workbench-libs-png"].source_files;
        assert_eq!(
            png.iter().any(|source| source.contains("intel/")),
            cpu == "x86_64",
            "{cpu}-{platform} selected the wrong Intel PNG branch"
        );
        assert_eq!(
            png.iter().any(|source| source.contains("arm/")),
            cpu == "aarch64",
            "{cpu}-{platform} selected the wrong Arm PNG branch"
        );
        assert!(
            parsed_targets["kernel-kernel"]
                .source_files
                .iter()
                .any(|source| source == "kernel_mm")
        );
    }

    let arm = target_context("arm", "raspi", "hard");
    let aeabi = super::parse_mmakefile_with_dirs_and_context(
        &root.join("arch/arm-all/arm-aeabi/mmakefile.src"),
        &root,
        &dirs,
        &arm,
    )
    .unwrap();
    let aeabi = aeabi
        .targets
        .iter()
        .find(|target| target.mmake_name == "linklibs-aeabi")
        .unwrap();
    assert!(aeabi.source_files.iter().any(|source| source == "i2d"));
    assert!(
        !aeabi
            .source_files
            .iter()
            .any(|source| source == "softfloat")
    );

    let kernel_file = root.join("rom/kernel/mmakefile.src");
    let mut no_mmu = target_context("x86_64", "pc", "");
    no_mmu.use_mmu = Some("0".to_owned());
    let kernel =
        super::parse_mmakefile_with_dirs_and_context(&kernel_file, &root, &dirs, &no_mmu).unwrap();
    let kernel = kernel
        .targets
        .iter()
        .find(|target| target.mmake_name == "kernel-kernel")
        .unwrap();
    assert!(
        kernel
            .source_files
            .iter()
            .all(|source| source != "kernel_mm")
    );

    let mut unknown_mmu = target_context("x86_64", "pc", "");
    unknown_mmu.use_mmu = None;
    let kernel =
        super::parse_mmakefile_with_dirs_and_context(&kernel_file, &root, &dirs, &unknown_mmu)
            .unwrap();
    assert!(
        kernel
            .targets
            .iter()
            .all(|target| target.mmake_name != "kernel-kernel")
    );
    assert!(
        kernel
            .skipped_programs
            .iter()
            .any(|diagnostic| diagnostic.contains("unevaluated Make conditional"))
    );
}

#[test]
fn btcore_plain_local_source_inventory_is_real_in_all_current_profiles() {
    let root = root();
    let dirs = dirs();
    let file = root.join("rom/bluetooth/stack/mmakefile.src");
    for (cpu, platform, float_abi) in [
        ("x86_64", "pc", ""),
        ("arm", "raspi", "hard"),
        ("aarch64", "raspi", ""),
        ("riscv64", "opensbi", ""),
    ] {
        let parsed = super::parse_mmakefile_with_dirs_and_context(
            &file,
            &root,
            &dirs,
            &target_context(cpu, platform, float_abi),
        )
        .unwrap();
        let btcore = parsed
            .targets
            .iter()
            .find(|target| target.mmake_name == "linklibs-btcore")
            .unwrap_or_else(|| panic!("{cpu}-{platform}: {:#?}", parsed.skipped_programs));
        assert_eq!(btcore.module_type, ModuleType::LinkLib);
        assert_eq!(btcore.target_name, "btcore");
        assert_eq!(btcore.source_files.len(), 33, "{cpu}-{platform}");
        assert!(
            btcore
                .source_files
                .iter()
                .all(|source| source.starts_with("${AROS_SOURCE_DIR}/rom/bluetooth/stack/"))
        );
        assert!(
            btcore
                .source_files
                .iter()
                .any(|source| source.ends_with("/core/security/smp_manager"))
        );
        assert!(
            btcore
                .source_files
                .iter()
                .any(|source| source.ends_with("/aros/input_bridge"))
        );
        assert!(
            btcore
                .source_files
                .iter()
                .any(|source| source.ends_with("/protocols/rfcomm/rfcomm"))
        );
        assert!(
            btcore
                .source_files
                .iter()
                .any(|source| source.ends_with("/protocols/sdp/sdp_server"))
        );
        assert!(parsed.skipped_local_make_includes.is_empty());
        assert!(
            parsed
                .skipped_programs
                .iter()
                .all(|message| !message.contains("linklibs-btcore"))
        );
    }
}

#[test]
fn zstd_wildcard_source_inventory_is_exact_once_ports_are_materialized() {
    let root = root();
    let file = root.join("workbench/libs/zstd/mmakefile.src");

    // Cold, the wildcard cannot be enumerated: no target is guessed, and the
    // four patterns are reported for the ports materialization step.
    let cold = super::parse_mmakefile_with_dirs_and_context(
        &file,
        &root,
        &dirs(),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    assert!(
        !cold
            .targets
            .iter()
            .any(|target| target.mmake_name.contains("zstd")),
        "{:#?}",
        cold.targets
    );
    for directory in ["common", "compress", "decompress", "dictBuilder"] {
        let pattern = format!("${{AROS_PORTS_DIR}}/zstd/zstd-1.6.0/lib/{directory}/*.c");
        assert!(
            cold.source_inventory_patterns.contains(&pattern),
            "{pattern}: {:#?}",
            cold.source_inventory_patterns
        );
    }

    let ports = crate::testing::zstd_1_6_0_ports();
    let mut dirs = dirs();
    dirs.set_materialized_path("AROS_PORTS_DIR", ports.0.clone());
    let expected: Vec<String> = crate::testing::ZSTD_1_6_0_SOURCE_STEMS
        .into_iter()
        .map(|stem| format!("${{AROS_PORTS_DIR}}/zstd/zstd-1.6.0/{stem}"))
        .collect();

    for (cpu, platform, float_abi) in [
        ("x86_64", "pc", ""),
        ("arm", "raspi", "hard"),
        ("aarch64", "raspi", ""),
        ("riscv64", "opensbi", ""),
    ] {
        let parsed = super::parse_mmakefile_with_dirs_and_context(
            &file,
            &root,
            &dirs,
            &target_context(cpu, platform, float_abi),
        )
        .unwrap();
        let targets: BTreeMap<_, _> = parsed
            .targets
            .iter()
            .map(|target| (target.mmake_name.as_str(), target))
            .collect();

        let module = targets
            .get("workbench-libs-zstd-library")
            .unwrap_or_else(|| panic!("{cpu}-{platform}: {:#?}", parsed.skipped_programs));
        let static_lib = targets
            .get("linklibs-zstd")
            .unwrap_or_else(|| panic!("{cpu}-{platform}: {:#?}", parsed.skipped_programs));
        for target in [module, static_lib] {
            assert_eq!(
                target.source_files, expected,
                "{cpu}: {}",
                target.mmake_name
            );
            assert_eq!(
                target.include_dirs,
                [
                    "${AROS_SOURCE_DIR}/workbench/libs/zstd",
                    "${AROS_PORTS_DIR}/zstd/zstd-1.6.0/include"
                ],
                "{cpu}: {}",
                target.mmake_name
            );
            assert_eq!(
                target.defines,
                ["ZSTD_NO_TRACE"],
                "{cpu}: {}",
                target.mmake_name
            );
            assert!(
                target.link_options.is_empty(),
                "{cpu}: {}",
                target.mmake_name
            );
        }

        assert_eq!(module.module_type, ModuleType::Library);
        assert_eq!(module.target_name, "zstd");
        assert_eq!(module.linklib_name.as_deref(), None);
        let genmodule = module.genmodule_linklibs.as_ref().unwrap();
        assert!(genmodule.enabled && genmodule.has_relative && genmodule.inputs_exact);
        assert_eq!(genmodule.relative_libraries, ["posixc", "stdc"]);
        assert!(genmodule.source_files.is_empty());
        assert!(genmodule.object_sources.is_empty());

        assert_eq!(static_lib.module_type, ModuleType::LinkLib);
        assert_eq!(static_lib.target_name, "zstd-static");
        assert!(static_lib.canonical_linklib_output);
        assert!(
            parsed
                .flags
                .spec_switches
                .iter()
                .any(|flag| flag == "static")
        );

        let copy = parsed
            .copy_includes
            .iter()
            .find(|copy| copy.name == "workbench-libs-zstd-includes-copy")
            .unwrap();
        assert_eq!(copy.dest, ".");
        assert_eq!(copy.source_dir, "${AROS_PORTS_DIR}/zstd/zstd-1.6.0/lib");
        assert_eq!(copy.patterns, ["zstd.h", "zstd_errors.h", "zdict.h"]);
        assert!(copy.flatten);

        let fetch = parsed
            .fetches
            .iter()
            .find(|fetch| fetch.name == "workbench-libs-zstd-fetch")
            .unwrap();
        assert_eq!(fetch.archive, "zstd-1.6.0");
        assert_eq!(fetch.destination, "${AROS_PORTS_DIR}/zstd");
        assert!(fetch.origins.contains("/v1.6.0"));
        assert!(parsed.skipped_local_make_includes.is_empty(), "{cpu}");
        assert!(
            parsed
                .skipped_programs
                .iter()
                .all(|message| !message.contains("workbench-libs-zstd-library")
                    && !message.contains("linklibs-zstd"))
        );
    }
}

#[test]
fn atheros_hal_literal_fragment_is_exact_in_all_current_profiles() {
    let root = root();
    let dirs = dirs();
    let file = root.join("workbench/devs/networks/atheros5000/hal/mmakefile.src");
    let expected_sources = [
        "ah",
        "ah_regdomain",
        "ah_eeprom_v3",
        "ah_eeprom_v14",
        "ah_eeprom_v4k",
        "ar5211/ar5211_attach",
        "ar5211/ar5211_beacon",
        "ar5211/ar5211_interrupts",
        "ar5211/ar5211_keycache",
        "ar5211/ar5211_misc",
        "ar5211/ar5211_power",
        "ar5211/ar5211_phy",
        "ar5211/ar5211_recv",
        "ar5211/ar5211_reset",
        "ar5211/ar5211_xmit",
        "ar5212/ar5212_attach",
        "ar5212/ar5212_beacon",
        "ar5212/ar5212_eeprom",
        "ar5212/ar5212_gpio",
        "ar5212/ar5212_interrupts",
        "ar5212/ar5212_keycache",
        "ar5212/ar5212_misc",
        "ar5212/ar5212_power",
        "ar5212/ar5212_phy",
        "ar5212/ar5212_recv",
        "ar5212/ar5212_reset",
        "ar5212/ar5212_xmit",
        "ar5212/ar5212_ani",
        "ar5212/ar5212_rfgain",
        "ar5416/ar5416_ani",
        "ar5416/ar5416_attach",
        "ar5416/ar5416_beacon",
        "ar5416/ar5416_cal",
        "ar5416/ar5416_cal_adcdc",
        "ar5416/ar5416_cal_adcgain",
        "ar5416/ar5416_cal_iq",
        "ar5416/ar5416_eeprom",
        "ar5416/ar5416_gpio",
        "ar5416/ar5416_interrupts",
        "ar5416/ar5416_keycache",
        "ar5416/ar5416_misc",
        "ar5416/ar5416_power",
        "ar5416/ar5416_phy",
        "ar5416/ar5416_recv",
        "ar5416/ar5416_reset",
        "ar5416/ar5416_xmit",
        "ar5416/ar9160_attach",
        "ar5416/ar9280_attach",
        "ar5416/ar9280",
        "ar5416/ar9285_attach",
        "ar5416/ar9285",
        "ar5416/ar9285_reset",
        "ar5212/ar2316",
        "ar5212/ar2317",
        "ar5416/ar2133",
        "ar5212/ar2413",
        "ar5212/ar2425",
        "ar5212/ar5111",
        "ar5212/ar5112",
        "ar5212/ar5413",
    ];
    let expected_definitions = [
        "AH_HAS_RF 1",
        "AH_SUPPORT_AR5211 1",
        "AH_SUPPORT_AR5212 1",
        "AH_SUPPORT_AR5416 1",
        "AH_SUPPORT_2316 1",
        "AH_SUPPORT_2317 1",
        "AH_SUPPORT_2133 1",
        "AH_SUPPORT_2413 1",
        "AH_SUPPORT_2417 1",
        "AH_SUPPORT_2425 1",
        "AH_SUPPORT_5111 1",
        "AH_SUPPORT_5112 1",
        "AH_SUPPORT_5413 1",
        "AH_ENABLE_FORCEBIAS 1",
    ];

    for (cpu, platform, float_abi) in [
        ("x86_64", "pc", ""),
        ("arm", "raspi", "hard"),
        ("aarch64", "raspi", ""),
        ("riscv64", "opensbi", ""),
    ] {
        let parsed = super::parse_mmakefile_with_dirs_and_context(
            &file,
            &root,
            &dirs,
            &target_context(cpu, platform, float_abi),
        )
        .unwrap();
        let hal = parsed
            .targets
            .iter()
            .find(|target| target.mmake_name == "workbench-devs-networks-atheros5000-hal")
            .unwrap_or_else(|| panic!("{cpu}: {:#?}", parsed.skipped_programs));
        assert_eq!(hal.module_type, ModuleType::LinkLib, "{cpu}");
        assert_eq!(hal.target_name, "athhal", "{cpu}");
        assert_eq!(hal.source_files, expected_sources, "{cpu}");
        assert!(hal.cxx_source_files.is_empty(), "{cpu}");
        assert!(hal.objc_source_files.is_empty(), "{cpu}");
        assert!(hal.asm_source_files.is_empty(), "{cpu}");

        assert_eq!(parsed.define_headers.len(), 1, "{cpu}");
        let header = &parsed.define_headers[0];
        assert_eq!(
            header.owner, "workbench-devs-networks-atheros5000-hal-opts",
            "{cpu}"
        );
        assert_eq!(header.provider, hal.mmake_name, "{cpu}");
        assert_eq!(
            header.output, "${AROS_BUILD_DIR}/workbench/devs/networks/atheros5000/hal/opt_ah.h",
            "{cpu}"
        );
        assert_eq!(header.definitions, expected_definitions, "{cpu}");
        assert_eq!(
            header.file, "workbench/devs/networks/atheros5000/hal/Makefile.inc",
            "{cpu}"
        );
        assert_eq!(header.line, 265, "{cpu}");
        assert_eq!(
            header.dependencies,
            [
                "${AROS_SOURCE_DIR}/workbench/devs/networks/atheros5000/hal/Makefile.inc",
                "${AROS_SOURCE_DIR}/workbench/devs/networks/atheros5000/hal/mmakefile.src",
            ],
            "{cpu}"
        );
        assert!(header.consumers.is_empty(), "{cpu}");
        assert!(parsed.skipped_local_make_includes.is_empty(), "{cpu}");
        assert!(parsed.partial_source_lists.is_empty(), "{cpu}");
        assert!(parsed.generated_file_rules.is_empty(), "{cpu}");
        assert!(parsed.adhoc_header_rules.is_empty(), "{cpu}");
        assert!(
            parsed
                .skipped_programs
                .iter()
                .all(|message| !message.contains(&hal.mmake_name)),
            "{cpu}"
        );
    }
}

#[test]
fn literal_define_header_adoption_rejects_output_traversal() {
    let tree = TempTree::new();
    fs::create_dir_all(tree.0.join("module")).unwrap();
    fs::write(tree.0.join("module/one.c"), "int one;\n").unwrap();
    fs::write(
        tree.0.join("module/options.mk"),
        "FILES := one\n$(OUT):\n\techo \"#define SAFE 1\" >escape.h\n",
    )
    .unwrap();
    fs::write(
            tree.0.join("module/mmakefile.src"),
            "OUT := $(TOP)/$(CURDIR)/../escape.h\ninclude $(SRCDIR)/$(CURDIR)/options.mk\n%build_linklib mmake=provider libname=provider files=\"$(FILES)\"\n#MM\nprovider-opts: $(OUT)\n",
        )
        .unwrap();

    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &tree.0.join("module/mmakefile.src"),
        &tree.0,
        &DirVars::load(&tree.0),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    assert!(parsed.define_headers.is_empty());
    assert!(
        parsed
            .targets
            .iter()
            .all(|target| target.mmake_name != "provider")
    );
    assert!(!parsed.skipped_local_make_includes.is_empty());
}

#[test]
fn literal_define_owned_scope_binds_the_recorded_include_site() {
    use std::fmt::Write as _;
    let tree = TempTree::new();
    let relative = "workbench/devs/networks/atheros5000/hal";
    let directory = tree.0.join(relative);
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("one.c"), "int one;\n").unwrap();
    let mut fragment = String::new();
    for name in crate::capability::literal_defines::ATHEROS_HAL_LITERAL_DEFINE_VARIABLES {
        let value = match *name {
            "HAL_OBJS" => "one.o",
            "OPT_AH_PATH" => "$(TOP)/$(CURDIR)/opt_ah.h",
            _ => "1",
        };
        writeln!(fragment, "{name} := {value}").unwrap();
    }
    fragment.push_str("$(OPT_AH_PATH):\n\techo \"#define BASE 1\" >opt_ah.h\n");
    for name in crate::capability::literal_defines::ATHEROS_HAL_LITERAL_DEFINE_VARIABLES {
        if !matches!(*name, "HAL_OBJS" | "OPT_AH_PATH") {
            writeln!(
                fragment,
                "ifdef {name}\n\techo \"#define {name} 1\" >>opt_ah.h\nendif"
            )
            .unwrap();
        }
    }
    fs::write(directory.join("Makefile.inc"), fragment).unwrap();
    let prefix = "# prefix\n".repeat(90);
    fs::write(directory.join("mmakefile.src"), format!(
        "{prefix}UNRELATED := one \\\n two\ninclude $(SRCDIR)/$(CURDIR)/Makefile.inc\nAH_ASSERT :=\n%build_linklib mmake=workbench-devs-networks-atheros5000-hal libname=athhal files=\"$(basename $(HAL_OBJS))\"\n#MM\nworkbench-devs-networks-atheros5000-hal-opts : $(TOP)/$(CURDIR)/opt_ah.h\n"
    )).unwrap();
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &directory.join("mmakefile.src"),
        &tree.0,
        &DirVars::load(&tree.0),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    assert_eq!(
        parsed.define_headers.len(),
        1,
        "{:#?}",
        parsed.skipped_local_make_includes
    );
    assert!(
        parsed.define_headers[0]
            .definitions
            .contains(&"AH_ASSERT 1".to_owned())
    );
    assert_eq!(parsed.targets[0].source_files, ["one"]);
}

#[test]
fn literal_define_fragment_cannot_change_non_source_build_properties() {
    for escaped_use in [
        "USER_CFLAGS += -DFRAGMENT_MODE=$(MODE)\n",
        "%build_linklib mmake=provider libname=provider files=\"$(FILES)\" libdir=$(MODE)\n",
    ] {
        let tree = TempTree::new();
        fs::create_dir_all(tree.0.join("module")).unwrap();
        fs::write(tree.0.join("module/one.c"), "int one;\n").unwrap();
        fs::write(
            tree.0.join("module/options.mk"),
            "FILES := one\nMODE := private\n$(OUT):\n\techo \"#define SAFE 1\" >options.h\n",
        )
        .unwrap();
        let declaration = if escaped_use.starts_with("%build_linklib") {
            escaped_use.to_owned()
        } else {
            format!(
                "{escaped_use}%build_linklib mmake=provider libname=provider files=\"$(FILES)\"\n"
            )
        };
        fs::write(
                tree.0.join("module/mmakefile.src"),
                format!(
                    "OUT := $(TOP)/$(CURDIR)/options.h\ninclude $(SRCDIR)/$(CURDIR)/options.mk\n{declaration}#MM\nprovider-opts: $(OUT)\n"
                ),
            )
            .unwrap();

        let parsed = super::parse_mmakefile_with_dirs_and_context(
            &tree.0.join("module/mmakefile.src"),
            &tree.0,
            &DirVars::load(&tree.0),
            &target_context("x86_64", "pc", ""),
        )
        .unwrap();
        assert!(parsed.define_headers.is_empty(), "{escaped_use}");
        assert!(
            parsed
                .targets
                .iter()
                .all(|target| target.mmake_name != "provider"),
            "{escaped_use}"
        );
        assert!(
            !parsed.skipped_local_make_includes.is_empty(),
            "{escaped_use}"
        );
    }

    // Global Make controls are consumed by the reference templates even
    // without a textual reference in this mmakefile. They therefore must
    // not enter the otherwise closed source/header fragment scope.
    let tree = TempTree::new();
    fs::create_dir_all(tree.0.join("module")).unwrap();
    fs::write(tree.0.join("module/one.c"), "int one;\n").unwrap();
    fs::write(
        tree.0.join("module/options.mk"),
        "FILES := one\nCFLAGS := -O0\n$(OUT):\n\techo \"#define SAFE 1\" >options.h\n",
    )
    .unwrap();
    fs::write(
            tree.0.join("module/mmakefile.src"),
            "OUT := $(TOP)/$(CURDIR)/options.h\ninclude $(SRCDIR)/$(CURDIR)/options.mk\n%build_linklib mmake=provider libname=provider files=\"$(FILES)\"\n#MM\nprovider-opts: $(OUT)\n",
        )
        .unwrap();
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &tree.0.join("module/mmakefile.src"),
        &tree.0,
        &DirVars::load(&tree.0),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    assert!(parsed.define_headers.is_empty());
    assert!(
        parsed
            .targets
            .iter()
            .all(|target| target.mmake_name != "provider")
    );

    // Even a variable which genuinely controls a header branch cannot be
    // an ambient template property or one of the provider's implicit
    // private variables. Backward product closure alone is deliberately
    // insufficient for these names.
    for control in [
        "TARGET_CC",
        "TARGET_SYSROOT",
        "TARGET_LTO",
        "SAFETY_CFLAGS",
        "CFLAGS_IQUOTE_END",
        "AR",
        "RANLIB",
        "provider_FILES",
        "provider_OBJDIR",
        "provider_C_FILES",
    ] {
        let tree = TempTree::new();
        fs::create_dir_all(tree.0.join("module")).unwrap();
        fs::write(tree.0.join("module/one.c"), "int one;\n").unwrap();
        fs::write(
                tree.0.join("module/options.mk"),
                format!(
                    "FILES := one\n{control} := 1\n$(OUT):\n\techo \"#define SAFE 1\" >options.h\nifeq ($({control}),1)\n\techo \"#define SELECTED 1\" >>options.h\nendif\n"
                ),
            )
            .unwrap();
        fs::write(
                tree.0.join("module/mmakefile.src"),
                "OUT := $(TOP)/$(CURDIR)/options.h\ninclude $(SRCDIR)/$(CURDIR)/options.mk\n%build_linklib mmake=provider libname=provider files=\"$(FILES)\"\n#MM\nprovider-opts: $(OUT)\n",
            )
            .unwrap();
        let parsed = super::parse_mmakefile_with_dirs_and_context(
            &tree.0.join("module/mmakefile.src"),
            &tree.0,
            &DirVars::load(&tree.0),
            &target_context("x86_64", "pc", ""),
        )
        .unwrap();
        assert!(parsed.define_headers.is_empty(), "{control}");
        assert!(
            parsed
                .targets
                .iter()
                .all(|target| target.mmake_name != "provider"),
            "{control}"
        );
    }

    // An innocuous unused assignment is outside both permitted product
    // closures and is rejected without trying to enumerate every way a
    // future Make template might consume it.
    let tree = TempTree::new();
    fs::create_dir_all(tree.0.join("module")).unwrap();
    fs::write(tree.0.join("module/one.c"), "int one;\n").unwrap();
    fs::write(
        tree.0.join("module/options.mk"),
        "FILES := one\nUNUSED_FEATURE := 1\n$(OUT):\n\techo \"#define SAFE 1\" >options.h\n",
    )
    .unwrap();
    fs::write(
            tree.0.join("module/mmakefile.src"),
            "OUT := $(TOP)/$(CURDIR)/options.h\ninclude $(SRCDIR)/$(CURDIR)/options.mk\n%build_linklib mmake=provider libname=provider files=\"$(FILES)\"\n#MM\nprovider-opts: $(OUT)\n",
        )
        .unwrap();
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &tree.0.join("module/mmakefile.src"),
        &tree.0,
        &DirVars::load(&tree.0),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    assert!(parsed.define_headers.is_empty());
    assert!(
        parsed
            .targets
            .iter()
            .all(|target| target.mmake_name != "provider")
    );
}

#[test]
fn literal_define_header_rejects_duplicate_active_macro_names() {
    let tree = TempTree::new();
    fs::create_dir_all(tree.0.join("module")).unwrap();
    fs::write(tree.0.join("module/one.c"), "int one;\n").unwrap();
    fs::write(
            tree.0.join("module/options.mk"),
            "FILES := one\n$(OUT):\n\techo \"#define SAFE 1\" >options.h\n\techo \"#define SAFE 2\" >>options.h\n",
        )
        .unwrap();
    fs::write(
            tree.0.join("module/mmakefile.src"),
            "OUT := $(TOP)/$(CURDIR)/options.h\ninclude $(SRCDIR)/$(CURDIR)/options.mk\n%build_linklib mmake=provider libname=provider files=\"$(FILES)\"\n#MM\nprovider-opts: $(OUT)\n",
        )
        .unwrap();
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &tree.0.join("module/mmakefile.src"),
        &tree.0,
        &DirVars::load(&tree.0),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    assert!(parsed.define_headers.is_empty());
    assert!(
        parsed
            .targets
            .iter()
            .all(|target| target.mmake_name != "provider")
    );
}

#[test]
fn only_m68k_limits_the_size_of_rom_code() {
    let name = "ROM_OPTIMIZATION_CFLAGS";
    for cpu in ["x86_64", "arm", "aarch64", "riscv32"] {
        let context = target_context(cpu, "board", "");
        assert_eq!(context.value_of(name).as_deref(), Some(""), "{cpu}");
    }
    let mut context = target_context("m68k", "amiga", "");
    assert_eq!(context.value_of(name), None);
    context
        .make_variables
        .insert(name.to_owned(), "-Os".to_owned());
    assert_eq!(context.value_of(name).as_deref(), Some("-Os"));
}

#[test]
fn zlib_port_scope_is_declaration_owned_and_profile_exact() {
    let root = root();
    let dirs = dirs();
    let file = root.join("workbench/libs/z/mmakefile.src");
    for (cpu, platform, float_abi, source_count) in [
        ("x86_64", "pc", "", 21),
        ("arm", "raspi", "hard", 15),
        ("aarch64", "raspi", "", 20),
    ] {
        let parsed = super::parse_mmakefile_with_dirs_and_context(
            &file,
            &root,
            &dirs,
            &target_context(cpu, platform, float_abi),
        )
        .unwrap();
        let targets: BTreeMap<_, _> = parsed
            .targets
            .iter()
            .map(|target| (target.mmake_name.as_str(), target))
            .collect();

        for mmake in [
            "workbench-libs-z",
            "linklibs-z-static",
            "linklibs-z-nogzip-static",
        ] {
            let target = targets.get(mmake).unwrap_or_else(|| {
                panic!(
                    "{cpu}-{platform}: missing {mmake}: {:#?}",
                    parsed.skipped_programs
                )
            });
            assert_eq!(target.source_files.len(), source_count, "{cpu}: {mmake}");
            assert!(
                target
                    .source_files
                    .iter()
                    .all(|source| source.starts_with("${AROS_PORTS_DIR}/zlib/zlib/"))
            );
            assert_eq!(
                target.include_dirs,
                ["${AROS_PORTS_DIR}/zlib/zlib"],
                "{cpu}: {mmake}"
            );
            assert_eq!(target.link_options, ["-lpthread"], "{cpu}: {mmake}");
        }

        let module = targets["workbench-libs-z"];
        assert_eq!(module.linklib_name.as_deref(), Some("z"));
        let genmodule = module.genmodule_linklibs.as_ref().unwrap();
        assert!(genmodule.enabled && genmodule.has_relative);
        assert!(genmodule.inputs_exact);
        assert_eq!(genmodule.relative_libraries, ["posixc", "stdc"]);
        assert!(genmodule.source_files.is_empty());
        assert!(genmodule.object_sources.is_empty());
        for define in ["_XOPEN_SOURCE=600", "STDC", "AMIGA"] {
            assert!(
                module.defines.iter().any(|value| value == define),
                "{cpu}: {define}"
            );
        }
        assert!(
            !module
                .defines
                .iter()
                .any(|value| { matches!(value.as_str(), "NO_STRERROR" | "NDEBUG" | "NO_GZIP") })
        );

        let static_lib = targets["linklibs-z-static"];
        assert!(
            static_lib
                .defines
                .iter()
                .any(|value| value == "NO_STRERROR")
        );
        assert!(static_lib.defines.iter().any(|value| value == "NDEBUG"));
        assert!(!static_lib.defines.iter().any(|value| value == "NO_GZIP"));

        let no_gzip = targets["linklibs-z-nogzip-static"];
        assert!(no_gzip.defines.iter().any(|value| value == "NO_GZIP"));
        assert!(static_lib.canonical_linklib_output, "{cpu}: z.static");
        assert!(no_gzip.canonical_linklib_output, "{cpu}: z-nogzip.static");
        assert!(!module.canonical_linklib_output);

        let minigzip = targets["workbench-libs-z-minigzip"];
        assert_eq!(
            minigzip.source_files,
            ["${AROS_PORTS_DIR}/zlib/zlib/test/minigzip"]
        );
        assert!(!minigzip.defines.iter().any(|value| value == "NO_GZIP"));
        assert_eq!(minigzip.link_options, ["-lpthread"]);
        assert!(!minigzip.canonical_linklib_output);

        assert_eq!(parsed.header_transforms.len(), 6, "{cpu}: transforms");
        let fetch = parsed
            .fetches
            .iter()
            .find(|fetch| fetch.name == "zlib-fetch")
            .expect("production zlib fetch");
        assert_eq!(fetch.base, "${AROS_PORTS_DIR}/zlib");
        assert_eq!(fetch.destination, "${AROS_PORTS_DIR}/zlib/zlib");
        assert_eq!(fetch.location, "${AROS_PORTS_SOURCE_DIR}");
        assert!(fetch.origins.contains("cache://"));
        assert!(fetch.origins.contains("/lkgr/third_party"));
        assert_eq!(fetch.checksums, "");
        for name in ["ioapi.h", "unzip.h", "zip.h", "crypt.h", "ints.h"] {
            let header = parsed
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
        let transform = parsed
            .header_transforms
            .iter()
            .find(|h| h.name == "workbench-libs-z-geninc")
            .unwrap();
        assert_eq!(transform.name, "workbench-libs-z-geninc");
        assert_eq!(transform.input, "${AROS_PORTS_DIR}/zlib/zlib/zconf.h.chr");
        assert_eq!(transform.output, "${AROS_SDK_INCLUDE_DIR}/zconf.h");
        assert!(
            parsed
                .adhoc_header_rules
                .iter()
                .all(|rule| rule.dest != "zconf.h")
        );

        let x86_define = module
            .defines
            .iter()
            .any(|value| value == "INFLATE_CHUNK_SIMD_SSE2");
        let arm64_define = module
            .defines
            .iter()
            .any(|value| value == "INFLATE_CHUNK_SIMD_NEON");
        assert_eq!(x86_define, cpu == "x86_64", "{cpu}: x86 flags");
        assert_eq!(arm64_define, cpu == "aarch64", "{cpu}: arm64 flags");
        assert_eq!(
            module.compile_options,
            if cpu == "aarch64" {
                vec!["-march=armv8-a+crc+crypto".to_owned()]
            } else {
                Vec::new()
            },
            "{cpu}: compile options"
        );

        assert!(parsed.skipped_local_make_includes.is_empty(), "{cpu}");
        assert!(parsed.skipped_programs.iter().all(
            |message| !message.contains("workbench-libs-z") && !message.contains("linklibs-z")
        ));
    }
}

#[test]
fn relative_zlib_dependencies_have_exact_full_module_archive_inputs() {
    let root = root();
    let dirs = dirs();
    for (relative, mmake, source_count, object_count) in [
        (
            "compiler/crt/posixc/mmakefile.src",
            "compiler-posixc",
            10,
            1,
        ),
        ("compiler/crt/stdc/mmakefile.src", "compiler-stdc", 11, 3),
    ] {
        let parsed = super::parse_mmakefile_with_dirs_and_context(
            &root.join(relative),
            &root,
            &dirs,
            &target_context("x86_64", "pc", ""),
        )
        .unwrap();
        let target = parsed
            .targets
            .iter()
            .find(|target| target.mmake_name == mmake)
            .unwrap();
        let genmodule = target.genmodule_linklibs.as_ref().unwrap();
        assert!(genmodule.has_relative, "{mmake}");
        assert!(
            genmodule.inputs_exact,
            "{mmake}: {:#?}",
            parsed.partial_source_lists
        );
        assert_eq!(genmodule.source_files.len(), source_count, "{mmake}");
        assert_eq!(genmodule.object_sources.len(), object_count, "{mmake}");
    }
}

#[test]
fn broad_safe_fragment_without_a_fetch_owner_remains_deferred() {
    let tree = TempTree::new();
    fs::create_dir_all(tree.0.join("module")).unwrap();
    fs::write(
        tree.0.join("module/make.opt"),
        "ARCHSRCDIR := $(PORTSDIR)/unowned/src\nUSER_INCLUDES += -I$(ARCHSRCDIR)\n",
    )
    .unwrap();
    fs::write(
            tree.0.join("module/mmakefile.src"),
            "include $(SRCDIR)/$(CURDIR)/make.opt\nFILES := one two\n%build_linklib mmake=unowned libname=unowned files=\"$(addprefix $(ARCHSRCDIR)/,$(FILES))\"\n",
        )
        .unwrap();

    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &tree.0.join("module/mmakefile.src"),
        &tree.0,
        &DirVars::load(&tree.0),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    assert!(
        parsed
            .targets
            .iter()
            .all(|target| target.mmake_name != "unowned")
    );
    assert!(
        parsed
            .skipped_local_make_includes
            .iter()
            .any(|message| message.contains("broader than one plain source-list"))
    );
}

#[test]
fn canonical_linklib_output_requires_target_owned_port_sources() {
    let tree = TempTree::new();
    fs::create_dir_all(tree.0.join("module")).unwrap();
    fs::write(
            tree.0.join("module/mmakefile.src"),
            "\
%fetch mmake=owned-fetch archive=owned destination=$(PORTSDIR)/owned
%build_linklib mmake=owned libname=owned files=$(PORTSDIR)/owned/x
%build_linklib mmake=owned-target libname=owned-target files=$(PORTSDIR)/owned/x compiler=target
%build_linklib mmake=owned-host libname=owned-host files=$(PORTSDIR)/owned/x compiler=host
%build_linklib mmake=owned-libdir libname=owned-libdir files=$(PORTSDIR)/owned/x libdir=$(GENDIR)/lib
%build_linklib mmake=owned-32 libname=owned-32 files=$(PORTSDIR)/owned/x objdir=$(GENDIR)/module/32bit
%build_linklib mmake=foreign libname=foreign files=$(PORTSDIR)/foreign/x
",
        )
        .unwrap();
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &tree.0.join("module/mmakefile.src"),
        &tree.0,
        &DirVars::load(&tree.0),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    let targets: BTreeMap<_, _> = parsed
        .targets
        .iter()
        .map(|target| (target.mmake_name.as_str(), target))
        .collect();
    assert!(targets["owned"].canonical_linklib_output);
    assert!(targets["owned-target"].canonical_linklib_output);
    for mmake in ["owned-host", "owned-libdir", "owned-32", "foreign"] {
        assert!(!targets[mmake].canonical_linklib_output, "{mmake}");
    }

    let zopfli = super::parse_mmakefile_with_dirs_and_context(
        &root().join("tools/zopfli/mmakefile.src"),
        &root(),
        &dirs(),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    for target in zopfli.targets.iter().filter(|target| {
        matches!(
            target.mmake_name.as_str(),
            "linklibs-zopfli" | "host-linklibs-zopfli"
        )
    }) {
        assert!(!target.canonical_linklib_output, "{}", target.mmake_name);
    }
}

#[test]
fn generated_linklib_wildcards_are_exact_manifests_in_all_current_profiles() {
    let root = root();
    let dirs = dirs();
    let expected = BTreeMap::from([
        (
            "compiler-posixc-lfa-linklib",
            vec!["@AROS_GENMODULE|normal|stackstubs,regcallstubs|posixc|library|posixc_lfa.conf"],
        ),
        (
            "compiler-posixc-lfa-linklib-rel",
            vec!["@AROS_GENMODULE|rel|stackstubs,regcallstubs|posixc|library|posixc_lfa.conf"],
        ),
        (
            "workbench-libs-gl-linklib",
            vec![
                "gl_funcs",
                "@AROS_GENMODULE|normal|stackstubs,regcallstubs,autoinit,getlibbase|gl|library|gl.conf",
            ],
        ),
        (
            "workbench-libs-gl-linklib-rel",
            vec![
                "gl_funcs",
                "@AROS_GENMODULE|rel|stackstubs,regcallstubs,autoinit,getlibbase|gl|library|gl.conf",
            ],
        ),
    ]);

    for (cpu, platform, float_abi) in [
        ("x86_64", "pc", ""),
        ("arm", "raspi", "hard"),
        ("aarch64", "raspi", ""),
        ("riscv64", "opensbi", ""),
    ] {
        let target_context = target_context(cpu, platform, float_abi);
        let mut targets = BTreeMap::new();
        let mut diagnostics = Vec::new();
        for file in [
            "compiler/crt/posixc/mmakefile.src",
            "workbench/libs/gl/mmakefile.src",
        ] {
            let parsed = super::parse_mmakefile_with_dirs_and_context(
                &root.join(file),
                &root,
                &dirs,
                &target_context,
            )
            .unwrap();
            diagnostics.extend(parsed.skipped_programs);
            diagnostics.extend(parsed.partial_source_lists);
            targets.extend(
                parsed
                    .targets
                    .into_iter()
                    .filter(|target| expected.contains_key(target.mmake_name.as_str()))
                    .map(|target| (target.mmake_name.clone(), target)),
            );
        }

        assert_eq!(
            targets.len(),
            expected.len(),
            "{cpu}-{platform}: {diagnostics:#?}"
        );
        for (mmake, sources) in &expected {
            let target = targets
                .get(*mmake)
                .unwrap_or_else(|| panic!("{cpu}-{platform}: missing {mmake}: {diagnostics:#?}"));
            assert_eq!(target.module_type, ModuleType::LinkLib);
            assert_eq!(
                target
                    .source_files
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                *sources,
                "{cpu}-{platform}: {mmake}"
            );
        }
        assert!(
            diagnostics
                .iter()
                .all(|message| { expected.keys().all(|mmake| !message.contains(mmake)) }),
            "{cpu}-{platform}: {diagnostics:#?}"
        );
    }
}

#[test]
fn concrete_profiles_keep_webp_dsp_targets_and_select_only_x86_sse2() {
    let root = root();
    let dirs = dirs();
    let file = root.join("workbench/classes/datatypes/webp/mmakefile.src");
    for (cpu, platform, float_abi) in [
        ("x86_64", "pc", ""),
        ("arm", "raspi", "hard"),
        ("aarch64", "raspi", ""),
        ("riscv64", "opensbi", ""),
    ] {
        let parsed = super::parse_mmakefile_with_dirs_and_context(
            &file,
            &root,
            &dirs,
            &target_context(cpu, platform, float_abi),
        )
        .unwrap();
        let targets: BTreeMap<_, _> = parsed
            .targets
            .iter()
            .map(|target| (target.mmake_name.as_str(), target))
            .collect();
        let sharpyuv = targets
            .get("datatypes-webp-linklibs-sharpyuv")
            .unwrap_or_else(|| panic!("{cpu}-{platform}: {:#?}", parsed.skipped_programs));
        let webpdsp = targets
            .get("datatypes-webp-linklibs-webpdsp")
            .unwrap_or_else(|| panic!("{cpu}-{platform}: {:#?}", parsed.skipped_programs));
        let sources: Vec<_> = sharpyuv
            .source_files
            .iter()
            .chain(&webpdsp.source_files)
            .collect();
        assert_eq!(
            sources.iter().any(|source| source.contains("_sse2")),
            cpu == "x86_64",
            "{cpu}-{platform} selected the wrong WebP SSE2 branch"
        );
        assert!(
            sources.iter().all(|source| !source.contains("_sse41")),
            "{cpu}-{platform} unexpectedly selected disabled WebP SSE4.1"
        );
    }
}

#[test]
fn the_two_mkamikeymap_programs_keep_distinct_output_directories() {
    let root = root();
    let parsed = super::parse_mmakefile_with_dirs(
        &root.join("tools/mkamikeymap/mmakefile.src"),
        &root,
        &dirs(),
    )
    .unwrap();
    let outputs: BTreeMap<_, _> = parsed
        .targets
        .iter()
        .map(|target| (target.mmake_name.as_str(), target.target_dir.as_deref()))
        .collect();

    assert_eq!(
        outputs["tools-mkkeymap"],
        Some("${AROS_BUILD_DIR}/hosttools/")
    );
    assert_eq!(
        outputs["tools-mkamikeymap"],
        Some("${AROS_BUILD_DIR}/SYS/Extras/Developer/Build")
    );
}

#[test]
fn every_library_module_materialises_its_client_archive() {
    let tree = TempTree::new();
    let module = tree.0.join("rom/thing");
    fs::create_dir_all(&module).unwrap();
    fs::write(module.join("thing.c"), "").unwrap();
    fs::write(
        module.join("thing.conf"),
        "##begin config\n\
             basename Thing\n\
             libbasetype struct ThingBase\n\
             ##end config\n",
    )
    .unwrap();
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "%build_module mmake=kernel-thing modname=thing modtype=library files=thing\n",
    )
    .unwrap();
    let dirs = DirVars::load(&tree.0);
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &dirs,
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();

    // No linklibname=, no linklibfiles=: upstream still archives
    // thing_getlibbase and thing_autoinit into libthing.a, because the
    // module type alone puts them into <mod>_LINKLIBFILES.
    let genmodule = parsed.targets[0]
        .genmodule_linklibs
        .as_ref()
        .expect("library client-archive metadata");
    assert!(genmodule.enabled);
    assert!(genmodule.source_files.is_empty());
    assert!(parsed.skipped_client_archives.is_empty(), "{parsed:#?}");
}

#[test]
fn handwritten_meta_edges_keep_their_origin_when_macro_aliases_duplicate_them() {
    let tree = TempTree::new();
    let file = tree.0.join("mmakefile.src");
    fs::write(tree.0.join("probe.c"), "int probe;\n").unwrap();
    fs::write(
        &file,
        "%build_module_library mmake=fixture modname=fixture modtype=library files=probe uselibs=stdc.static\n\
         #MM- fixture-kobj : linklibs-stdc.static\n",
    )
    .unwrap();
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &DirVars::load(&tree.0),
        &target_context("riscv", "esp32p4", ""),
    )
    .unwrap();
    let duplicate_edges = parsed
        .meta_rules
        .iter()
        .filter(|rule| {
            rule.name == "fixture-kobj"
                && rule
                    .dependencies
                    .iter()
                    .any(|dep| dep == "linklibs-stdc.static")
        })
        .count();
    assert_eq!(duplicate_edges, 2, "{parsed:#?}");
    assert_eq!(parsed.explicit_meta_rules.len(), 1);
    assert_eq!(parsed.explicit_meta_rules[0].name, "fixture-kobj");
    assert_eq!(
        parsed.explicit_meta_rules[0].dependencies,
        ["linklibs-stdc.static"]
    );
}

#[test]
fn explicit_noincludes_config_preserves_the_library_getlibbase_archive() {
    let tree = TempTree::new();
    let module = tree.0.join("rom/thing");
    fs::create_dir_all(&module).unwrap();
    fs::write(module.join("thing.c"), "").unwrap();
    fs::write(
        module.join("private.conf"),
        "##begin config\nbasename Private\noptions noincludes, nostubs, noautoinit\n##end config\n",
    )
    .unwrap();
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "%build_module mmake=kernel-thing modname=thing modtype=library conffile=private.conf files=thing\n",
    )
    .unwrap();
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &DirVars::load(&tree.0),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    assert!(
        parsed.targets[0]
            .genmodule_linklibs
            .as_ref()
            .unwrap()
            .enabled
    );
}

#[test]
fn device_autoinit_produces_a_private_client_archive() {
    let tree = TempTree::new();
    let module = tree.0.join("rom/clock");
    fs::create_dir_all(&module).unwrap();
    fs::write(module.join("clock.c"), "").unwrap();
    fs::write(
        module.join("clock.conf"),
        "##begin config\n\
             basename Clock\n\
             options autoinit\n\
             ##end config\n",
    )
    .unwrap();
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "%build_module mmake=kernel-clock modname=clock modtype=device files=clock\n",
    )
    .unwrap();
    let dirs = DirVars::load(&tree.0);
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &dirs,
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();

    assert!(parsed.skipped_client_archives.is_empty(), "{parsed:#?}");
    let target = &parsed.targets[0];
    assert!(target.genmodule_linklibs.as_ref().unwrap().enabled);
    assert_eq!(
        target.linklib_output_dir.as_deref(),
        Some("${AROS_BUILD_DIR}/gen/rom/clock")
    );
    fs::write(
        module.join("clock.conf"),
        "##begin config\nbasename Clock\noptions noautoinit, nostubs\n##end config\n",
    )
    .unwrap();
    let disabled = super::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &dirs,
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    assert!(disabled.targets[0].genmodule_linklibs.is_none());
    assert!(disabled.targets[0].linklib_output_dir.is_none());
}

#[test]
fn datatype_preserves_client_archive_metadata_and_rellibs_from_config_override() {
    let tree = TempTree::new();
    let module = tree.0.join("workbench/classes/datatypes/png");
    fs::create_dir_all(&module).unwrap();
    fs::write(module.join("pngclass.c"), "").unwrap();
    fs::write(
        module.join("pngdt.conf"),
        "##begin config\nbasename PNGDT\nrellib png\n##end config\n",
    )
    .unwrap();
    fs::write(
        module.join("pngdt.override"),
        "##begin config\nrellib z1\n##end config\n",
    )
    .unwrap();
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "%build_module mmake=workbench-datatypes-png modname=png modtype=datatype \
         conffile=pngdt.conf confoverride=pngdt.override files=pngclass\n",
    )
    .unwrap();

    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &DirVars::load(&tree.0),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    let target = parsed
        .targets
        .iter()
        .find(|target| target.mmake_name == "workbench-datatypes-png")
        .expect("datatype module");

    assert_eq!(
        target.config_relative_libraries,
        ["png", "z1"],
        "the effective config includes both conffile and confoverride"
    );
    assert_eq!(
        target.config_file.as_deref(),
        Some("${AROS_SOURCE_DIR}/workbench/classes/datatypes/png/pngdt.conf")
    );
    assert_eq!(
        target.config_override_file.as_deref(),
        Some("${AROS_SOURCE_DIR}/workbench/classes/datatypes/png/pngdt.override")
    );
    // genmodule gives a datatype `nostubs` and `noautoinit`, so without
    // `options stubs`/`autoinit` make.tmpl builds no libpng.a for it.
    assert!(target.genmodule_linklibs.is_none(), "{target:#?}");
    assert!(parsed.skipped_client_archives.is_empty(), "{parsed:#?}");
}

#[test]
fn default_module_configs_merge_rellibs_from_confoverride() {
    let tree = TempTree::new();
    let datatype_dir = tree.0.join("workbench/classes/datatypes/png");
    let library_dir = tree.0.join("workbench/libs/png");
    fs::create_dir_all(&datatype_dir).unwrap();
    fs::create_dir_all(&library_dir).unwrap();

    fs::write(datatype_dir.join("pngclass.c"), "").unwrap();
    fs::write(
        datatype_dir.join("png.conf"),
        "##begin config\nbasename PNGDT\nrellib png\n##end config\n",
    )
    .unwrap();
    fs::write(
        datatype_dir.join("png.override"),
        "##begin config\nrellib z1\n##end config\n",
    )
    .unwrap();
    let datatype_mmake = datatype_dir.join("mmakefile.src");
    fs::write(
        &datatype_mmake,
        "%build_module mmake=workbench-datatypes-png modname=png modtype=datatype \
         confoverride=png.override files=pngclass\n",
    )
    .unwrap();

    fs::write(library_dir.join("png.c"), "").unwrap();
    fs::write(
        library_dir.join("png.conf"),
        "##begin config\nbasename Png\noptions rellinklib\nrellib posixc\n##end config\n",
    )
    .unwrap();
    fs::write(
        library_dir.join("png.override"),
        "##begin config\nrellib stdc\n##end config\n",
    )
    .unwrap();
    let library_mmake = library_dir.join("mmakefile.src");
    fs::write(
        &library_mmake,
        "%build_module mmake=workbench-libs-png modname=png modtype=library \
         confoverride=png.override files=png\n",
    )
    .unwrap();

    let dirs = DirVars::load(&tree.0);
    let context = target_context("x86_64", "pc", "");
    let datatype =
        super::parse_mmakefile_with_dirs_and_context(&datatype_mmake, &tree.0, &dirs, &context)
            .unwrap();
    let datatype = datatype
        .targets
        .into_iter()
        .find(|target| target.mmake_name == "workbench-datatypes-png")
        .expect("datatype module using default png.conf");
    assert_eq!(datatype.config_file, None);
    assert_eq!(datatype.config_relative_libraries, ["png", "z1"]);
    assert!(datatype.genmodule_linklibs.is_none(), "{datatype:#?}");

    let library =
        super::parse_mmakefile_with_dirs_and_context(&library_mmake, &tree.0, &dirs, &context)
            .unwrap();
    let library = library
        .targets
        .into_iter()
        .find(|target| target.mmake_name == "workbench-libs-png")
        .expect("library module using default png.conf");
    assert_eq!(library.config_file, None);
    assert_eq!(library.config_relative_libraries, ["posixc", "stdc"]);
    let metadata = library
        .genmodule_linklibs
        .as_ref()
        .expect("library client-link metadata");
    assert!(metadata.enabled && metadata.has_relative && metadata.inputs_exact);
    assert_eq!(metadata.relative_libraries, ["posixc", "stdc"]);
}

#[test]
fn module_directory_expansion_is_positional_and_reports_unknowns() {
    let joined = join_continuations(
        "MODDIR := Devs/First\n\
             %build_module mmake=one modname=one modtype=device files=one moduledir=$(MODDIR)\n\
             MODDIR := Storage/Second\n\
             %build_module mmake=two modname=two modtype=device files=two moduledir=$(MODDIR)\n",
    );
    let scope = collect_vars(&joined);
    let invocations = macro_invocations(&joined);
    assert_eq!(
        resolve_module_target_dir(
            &invocations[0].args,
            &scope,
            &dirs(),
            invocations[0].line,
            "device",
            true,
            false,
        )
        .unwrap()
        .as_deref(),
        Some("Devs/First")
    );
    assert_eq!(
        resolve_module_target_dir(
            &invocations[1].args,
            &scope,
            &dirs(),
            invocations[1].line,
            "device",
            true,
            false,
        )
        .unwrap()
        .as_deref(),
        Some("Storage/Second")
    );

    let error = resolve_module_target_dir(
        "moduledir=$(NOT_DEFINED)",
        &scope,
        &dirs(),
        usize::MAX,
        "device",
        true,
        false,
    )
    .unwrap_err();
    assert!(error.contains("NOT_DEFINED"), "{error}");
}

#[test]
fn explicit_prefix_and_arch_specific_defaults_are_complete_paths() {
    let scope = collect_vars("");
    assert_eq!(
        resolve_module_target_dir(
            "prefix=$(TARGETDIR)",
            &scope,
            &dirs(),
            0,
            "library",
            true,
            false,
        )
        .unwrap()
        .as_deref(),
        Some("${AROS_BUILD_DIR}/Libs")
    );
    assert_eq!(
        resolve_module_target_dir("", &scope, &dirs(), 0, "library", true, true)
            .unwrap()
            .as_deref(),
        Some("${AROS_BOOT_ARCH_DIR}/Libs")
    );
    assert_eq!(
        resolve_module_target_dir(
            "moduledir=Storage/Foo archspecific=yes",
            &scope,
            &dirs(),
            0,
            "library",
            true,
            true,
        )
        .unwrap()
        .as_deref(),
        Some("Storage/Foo")
    );
}

#[test]
fn module_suffix_override_is_separate_from_declared_type() {
    let scope = collect_vars("");
    assert_eq!(
        resolve_module_suffix("modsuffix=logger", &scope, &dirs(), 0, "library")
            .unwrap()
            .as_deref(),
        Some("logger")
    );
    assert_eq!(
        resolve_module_suffix("", &scope, &dirs(), 0, "usbclass")
            .unwrap()
            .as_deref(),
        Some("class")
    );
    assert_eq!(
        resolve_module_suffix("", &scope, &dirs(), 0, "printer").unwrap(),
        None
    );
}

#[test]
fn real_tree_retains_exactly_three_abi_skeletons_and_zero_source_version() {
    let root = root();
    let dirs = dirs();
    let skip_dirs = ["build", "target", ".git"];
    let abi_invocations = WalkDir::new(&root)
        .into_iter()
        .filter_entry(|entry| {
            !entry.file_type().is_dir()
                || entry.depth() == 0
                || !skip_dirs
                    .iter()
                    .any(|dir| entry.file_name().to_string_lossy() == *dir)
        })
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.file_type().is_file() && entry.file_name() == "mmakefile.src")
        .map(|entry| {
            read_source(entry.path())
                .unwrap()
                .matches("%build_module_abi")
                .count()
        })
        .sum::<usize>();
    assert_eq!(abi_invocations, 3);

    let abi_files = [
        (
            "rom/bluetooth/classes/mmakefile.src",
            "kernel-bluetooth-btclass",
            "btclass",
        ),
        (
            "rom/usb/classes/mmakefile.src",
            "kernel-usb-usbclass",
            "usbclass",
        ),
        (
            "workbench/libs/dxtn/mmakefile.src",
            "workbench-libs-dxtn",
            "dxtn",
        ),
    ];

    for (file, mmake, modname) in abi_files {
        let parsed = super::parse_mmakefile_with_dirs(&root.join(file), &root, &dirs).unwrap();
        let target = parsed
            .targets
            .iter()
            .find(|target| target.mmake_name == mmake)
            .unwrap_or_else(|| panic!("{file} did not retain {mmake}"));
        assert_eq!(target.module_type, ModuleType::Abi);
        assert_eq!(target.target_name, modname);
        assert_eq!(target.declared_mod_type.as_deref(), Some("library"));
        assert!(!target.genmodule_only);
        assert!(target.source_files.is_empty());
        assert!(target.cxx_source_files.is_empty());
        assert!(target.objc_source_files.is_empty());
        assert!(target.asm_source_files.is_empty());

        let mut metas: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for rule in &parsed.meta_rules {
            metas
                .entry(&rule.name)
                .or_default()
                .extend(rule.dependencies.iter().map(String::as_str));
        }
        assert!(metas[mmake].contains(&format!("{mmake}-includes").as_str()));
        assert!(
            metas[&format!("linklibs-{modname}").as_str()]
                .contains(&format!("{mmake}-linklib").as_str())
        );
        assert!(metas.contains_key(format!("{mmake}-kobj").as_str()));
        assert!(metas.contains_key(
                format!(
                    "{mmake}-${{AROS_TARGET_PLATFORM}}-${{AROS_TARGET_CPU}}-${{AROS_TARGET_VARIANT}}-quick"
                )
                .as_str()
            ));
    }

    let class = if root.join("rom/usb/classes/xbid/mmakefile.src").is_file() {
        "xbid"
    } else {
        "arosx"
    };
    let usb = super::parse_mmakefile_with_dirs(
        &root.join(format!("rom/usb/classes/{class}/mmakefile.src")),
        &root,
        &dirs,
    )
    .unwrap();
    let usb_class = usb
        .targets
        .iter()
        .find(|target| target.mmake_name == format!("kernel-usb-classes-{class}"))
        .expect("controller must remain a sourceful USB class");
    assert_eq!(usb_class.target_name, class);
    assert_eq!(usb_class.module_type, ModuleType::Custom);
    assert_eq!(usb_class.declared_mod_type.as_deref(), Some("usbclass"));
    assert_eq!(usb_class.mod_suffix.as_deref(), Some("class"));
    assert!(!usb_class.genmodule_only);
    assert!(!usb_class.source_files.is_empty());
    assert!(
        !root
            .join(format!("rom/usb/classes/{class}/include/mmakefile.src"))
            .exists()
    );

    let parsed = super::parse_mmakefile_with_dirs(
        &root.join("workbench/libs/version/mmakefile.src"),
        &root,
        &dirs,
    )
    .unwrap();
    let version = parsed
        .targets
        .iter()
        .find(|target| target.mmake_name == "workbench-libs-version")
        .expect("version.library must be retained");
    assert_eq!(version.module_type, ModuleType::Library);
    assert!(version.genmodule_only);
    assert!(version.source_files.is_empty());
    assert!(
        parsed
            .meta_rules
            .iter()
            .any(|rule| rule.name == "linklibs-version"
                && rule.dependencies == ["workbench-libs-version-linklib"])
    );
}

#[test]
fn sourceful_module_forms_keep_their_noncyclic_implicit_metamake_graph() {
    let root = root();
    let dirs = dirs();
    // stdc freezes a CPU-selected math inventory through :=. A context-free
    // parse must not manufacture the objects of an unknown long-double lane.
    let target = target_context("x86_64", "pc", "");
    for (file, mmake, modname, has_abi) in [
        (
            "compiler/crt/stdc/mmakefile.src",
            "compiler-stdc",
            "stdc",
            true,
        ),
        (
            "rom/usb/classes/serialpl2303/mmakefile.src",
            "kernel-usb-classes-serialpl2303",
            "serialpl2303",
            false,
        ),
    ] {
        let parsed =
            super::parse_mmakefile_with_dirs_and_context(&root.join(file), &root, &dirs, &target)
                .unwrap_or_else(|error| panic!("{file}: {error}"));
        let mut metas: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for rule in &parsed.meta_rules {
            metas
                .entry(&rule.name)
                .or_default()
                .extend(rule.dependencies.iter().map(String::as_str));
        }

        let quick = format!("{mmake}-quick");
        let kobj = format!("{mmake}-kobj");
        assert!(metas[quick.as_str()].contains(mmake), "{file}");
        assert!(metas[kobj.as_str()].contains("core-linklibs"), "{file}");
        // MetaMake's virtual architecture chain returns to the concrete
        // sourceful producer, which MetaMake breaks through pre-marked
        // traversal. CMake rejects that cycle, so only ABI/genmodule-only
        // forms emit it in the translated graph.
        let arch_cpu = format!("{mmake}-${{AROS_TARGET_CPU}}");
        assert!(!metas[kobj.as_str()].contains(arch_cpu.as_str()), "{file}");

        let includes_alias = format!("includes-{modname}");
        if has_abi {
            let includes = format!("{mmake}-includes");
            assert!(
                metas[includes_alias.as_str()].contains(includes.as_str()),
                "{file}"
            );
        } else {
            assert!(!metas.contains_key(includes_alias.as_str()), "{file}");
        }
    }
}

#[test]
fn context_free_stdc_does_not_reuse_a_frozen_uncertain_math_inventory() {
    let root = root();
    let parsed = super::parse_mmakefile_with_dirs(
        &root.join("compiler/crt/stdc/mmakefile.src"),
        &root,
        &dirs(),
    )
    .unwrap();
    assert!(
        !parsed
            .targets
            .iter()
            .any(|target| target.mmake_name == "compiler-stdc")
    );
    assert!(
        parsed
            .skipped_programs
            .iter()
            .any(|reason| reason.contains("STDC_FILES") && reason.contains("unsafe Make variable"))
    );
}

#[test]
fn real_tree_module_output_metadata_has_expected_coverage() {
    let root = root();
    let dirs = dirs();
    let target = target_context("x86_64", "pc", "");
    let mut install_dirs = Vec::new();
    let mut suffixes = Vec::new();
    let mut output_errors = Vec::new();

    let skip_dirs = ["build", "target", ".git"];
    for entry in WalkDir::new(&root)
        .into_iter()
        .filter_entry(|entry| {
            !entry.file_type().is_dir()
                || entry.depth() == 0
                || !skip_dirs
                    .iter()
                    .any(|dir| entry.file_name().to_string_lossy() == *dir)
        })
        .filter_map(std::result::Result::ok)
    {
        if !entry.file_type().is_file() || entry.file_name() != "mmakefile.src" {
            continue;
        }
        let source = read_source(entry.path()).unwrap();
        if !source.contains("moduledir=")
            && !source.contains("prefix=$(TARGETDIR)")
            && !source.contains("archspecific=yes")
            && !source.contains("modsuffix=")
        {
            continue;
        }
        let parsed =
            super::parse_mmakefile_with_dirs_and_context(entry.path(), &root, &dirs, &target)
                .unwrap();
        install_dirs.extend(parsed.targets.iter().filter_map(|target| {
            if matches!(
                target.module_type,
                ModuleType::Program | ModuleType::ProgramGroup
            ) {
                return None;
            }
            target
                .target_dir
                .as_ref()
                .map(|directory| (target.mmake_name.clone(), directory.clone()))
        }));
        suffixes.extend(parsed.targets.iter().filter_map(|target| {
            target
                .mod_suffix
                .as_ref()
                .map(|suffix| (target.mmake_name.clone(), suffix.clone()))
        }));
        output_errors.extend(parsed.skipped_programs.into_iter().filter(|message| {
            ["moduledir=", "prefix=", "archspecific=", "modsuffix="]
                .iter()
                .any(|needle| message.contains(needle))
        }));
    }

    assert!(output_errors.is_empty(), "{output_errors:#?}");
    let additions = [
        ("kernel-hidd-dwspi", "${AROS_BOOT_ARCH_DIR}/Devs/Drivers"),
        ("kernel-esphosted-device", "Devs/Networks"),
        ("kernel-esphostedbthci-device", "Devs/Bluetooth"),
        ("workbench-devs-networks-cxgb-normal", "Devs/Networks"),
        // DWMAC_CONF_OVERRIDE is defined only for the P4. Its absence
        // must not drop the module or its install path on the PC.
        ("workbench-devs-networks-dwmac", "Devs/Networks"),
    ];
    let expanded = root.join("rom/hidds/dwspi/mmakefile.src").is_file();
    if expanded {
        for (name, dir) in additions {
            assert!(
                install_dirs
                    .iter()
                    .any(|(id, path)| id == name && path == dir),
                "{name}"
            );
        }
    }
    assert_eq!(
        install_dirs.len(),
        88 + if expanded { additions.len() } else { 0 }
    );
    assert!(install_dirs.iter().any(|(mmake, directory)| {
        mmake == "workbench-devs-networks-bcmgenet" && directory == "Devs/Networks"
    }));
    assert_eq!(suffixes.len(), 74);
    // The AROSTCP stack modules take their names, suffixes and install
    // directory from bsdsocket/stack.cfg, which locates its group-*.cfg
    // siblings through a self-computed directory variable.
    for (module, suffix) in [
        ("transport", "prot"),
        ("inet", "prot"),
        ("inet6", "prot"),
        ("demo", "atcp"),
        ("resolver", "atcp"),
        ("admin", "atcp"),
        ("packet", "atcp"),
        ("netconfig", "atcp"),
    ] {
        let mmake = format!("workbench-network-stacks-arostcp-modules-{module}");
        assert!(
            install_dirs.iter().any(|(name, directory)| {
                *name == mmake && directory == "System/Network/AROSTCP/Libs"
            }),
            "{mmake}"
        );
        assert!(
            suffixes
                .iter()
                .any(|(name, actual)| *name == mmake && actual == suffix),
            "{mmake}"
        );
    }
    for expected in [
        "kernel-bluetooth-classes-btserial",
        "kernel-bluetooth-classes-btpan",
    ] {
        assert!(
            suffixes
                .iter()
                .any(|(mmake, suffix)| mmake == expected && suffix == "class")
        );
    }
    assert_eq!(
        install_dirs
            .iter()
            .filter(|(mmake, directory)| {
                mmake.starts_with("test-library-")
                    && directory == "${AROS_BUILD_DIR}/SYS/Developer/Debug/Tests/Library/Libs"
            })
            .count(),
        5
    );
    assert_eq!(
        install_dirs
            .iter()
            .filter(|(_, directory)| directory.starts_with("${AROS_BOOT_ARCH_DIR}/"))
            .count(),
        if expanded { 14 } else { 12 }
    );
}

#[test]
fn module_client_archives_go_where_make_puts_them() {
    let tree = TempTree::new();
    let module = tree.0.join("workbench/plugins");
    fs::create_dir_all(&module).unwrap();
    for (name, base) in [
        ("plain", "Plain"),
        ("MUI.MiamiPanel", "MiamiPanel"),
        ("explicit", "Explicit"),
        ("thing", "Thing"),
        ("datatype", "PNGDT"),
        ("explicit-datatype", "PNGDTExplicit"),
    ] {
        // A datatype builds a client archive only when its config asks.
        let options = if base.starts_with("PNGDT") {
            "options stubs\n"
        } else {
            ""
        };
        fs::write(
            module.join(format!("{name}.conf")),
            format!("##begin config\nbasename {base}\n{options}##end config\n"),
        )
        .unwrap();
    }
    for source in [
        "plain",
        "panel",
        "explicit",
        "thing",
        "datatype",
        "explicit-datatype",
    ] {
        fs::write(module.join(format!("{source}.c")), "").unwrap();
    }
    let file = module.join("mmakefile.src");
    fs::write(
        &file,
        "\
%build_module mmake=plain-lib modname=plain modtype=library conffile=plain.conf files=plain
%build_module mmake=suffixed-lib modname=MUI modtype=library modsuffix=MiamiPanel \\
    conffile=MUI.MiamiPanel.conf files=panel
%build_module mmake=explicit-lib modname=explicit modtype=library \\
    libdir=$(GENDIR)/lib/private conffile=explicit.conf files=explicit
%build_module mmake=datatype modname=datatype modtype=datatype \\
    conffile=datatype.conf files=datatype
%build_module mmake=explicit-datatype modname=custom modtype=datatype \\
    libdir=$(GENDIR)/datatype/private conffile=explicit-datatype.conf files=explicit-datatype
%build_module mmake=suffixed-resource modname=thing modtype=resource modsuffix=extra \\
    conffile=thing.conf files=thing
",
    )
    .unwrap();
    let parsed = super::parse_mmakefile_with_dirs_and_context(
        &file,
        &tree.0,
        &DirVars::load(&tree.0),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap();
    let targets: BTreeMap<_, _> = parsed
        .targets
        .iter()
        .map(|target| (target.mmake_name.as_str(), target))
        .collect();

    // A plain library publishes its client archive in the SDK.
    assert_eq!(targets["plain-lib"].linklib_output_dir, None);
    // A suffixed plug-in keeps it below $(GENDIR)/$(CURDIR), as make.tmpl does,
    // so libMUI.a never shares the SDK directory with libmui.a.
    assert_eq!(
        targets["suffixed-lib"].linklib_output_dir.as_deref(),
        Some("${AROS_BUILD_DIR}/gen/workbench/plugins")
    );
    // An explicit libdir= wins over both.
    assert_eq!(
        targets["explicit-lib"].linklib_output_dir.as_deref(),
        Some("${AROS_BUILD_DIR}/gen/lib/private")
    );
    // make.tmpl:2569 defaults datatype client archives to the module's private
    // build directory even when no explicit modsuffix= is present.
    assert_eq!(
        targets["datatype"].linklib_output_dir.as_deref(),
        Some("${AROS_BUILD_DIR}/gen/workbench/plugins")
    );
    // An explicit libdir= still overrides the datatype default.
    assert_eq!(
        targets["explicit-datatype"].linklib_output_dir.as_deref(),
        Some("${AROS_BUILD_DIR}/gen/datatype/private")
    );
    // Resource targets do not use this library-backed module client archive.
    assert_eq!(targets["suffixed-resource"].linklib_output_dir, None);
    assert!(
        parsed.unresolved_output_paths.is_empty(),
        "{:?}",
        parsed.unresolved_output_paths
    );
}

#[test]
fn programs_sharing_a_metamake_name_get_their_own_ids_and_stay_under_the_name() {
    let tree = TempTree::new();
    fs::create_dir_all(tree.0.join("config")).unwrap();
    fs::write(tree.0.join("config/aros.cfg"), "").unwrap();
    for (directory, content) in [
        (
            "group",
            "include $(SRCDIR)/config/aros.cfg\n\
             %build_progs mmake=shared files=\"one two\"\n",
        ),
        (
            "Prog",
            "include $(SRCDIR)/config/aros.cfg\n\
             #MM shared : includes linklibs\n\
             %build_prog mmake=shared progname=Prog files=main\n",
        ),
    ] {
        fs::create_dir_all(tree.0.join(directory)).unwrap();
        fs::write(tree.0.join(directory).join("mmakefile.src"), content).unwrap();
    }
    let dirs = DirVars::load(&tree.0);
    let mut context = target_context("x86_64", "pc", "");
    let parse = |directory: &str, context: &TargetContext| {
        super::parse_mmakefile_with_dirs_and_context(
            &tree.0.join(directory).join("mmakefile.src"),
            &tree.0,
            &dirs,
            context,
        )
        .unwrap()
    };

    fs::create_dir(tree.0.join("mixed")).unwrap();
    fs::write(tree.0.join("mixed/mmakefile.src"),"#MM both : includes\n%build_progs mmake=both files=one\n%build_prog mmake=both progname=Other files=other\n").unwrap();
    let mut mixed_context = context.clone();
    mixed_context.shared_program_mmake_names =
        super::shared_program_mmake_names(&[parse("mixed", &context)]);
    let mixed = parse("mixed", &mixed_context);
    assert!(
        mixed
            .targets
            .iter()
            .any(|t| t.mmake_name == "both-mixed" && t.target_name == "Other")
    );
    assert!(
        mixed
            .targets
            .iter()
            .any(|t| t.mmake_name == "both" && t.module_type == ModuleType::ProgramGroup)
    );
    assert!(
        mixed
            .meta_rules
            .iter()
            .any(|r| r.name == "both" && r.dependencies.contains(&"both-mixed".into()))
    );
    assert!(
        mixed
            .meta_rules
            .iter()
            .any(|r| r.name == "both-mixed" && r.dependencies.contains(&"includes".into()))
    );
    let first = [parse("group", &context), parse("Prog", &context)];
    let shared = super::shared_program_mmake_names(&first);
    assert_eq!(shared, BTreeSet::from(["shared".to_owned()]));

    context.shared_program_mmake_names = shared;
    let group = parse("group", &context);
    let program = parse("Prog", &context);
    assert!(
        group
            .targets
            .iter()
            .any(|target| target.mmake_name == "shared"
                && target.module_type == ModuleType::ProgramGroup)
    );
    assert!(
        program
            .targets
            .iter()
            .any(|target| target.mmake_name == "shared-prog"
                && target.module_type == ModuleType::Program)
    );
    let rule = |name: &str| {
        program
            .meta_rules
            .iter()
            .filter(|rule| rule.name == name)
            .flat_map(|rule| rule.dependencies.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(rule("shared-prog"), ["includes", "linklibs"]);
    assert!(rule("shared").contains(&"shared-prog".to_owned()));
    assert!(
        program
            .make_meta_providers
            .contains(&"shared-prog".to_owned())
    );
}

#[test]
fn explicit_module_include_directory_is_private_or_rejected() {
    let tree = TempTree::new();
    let dir = tree.0.join("tools/example");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("unit.c"), "").unwrap();
    fs::write(
        dir.join("unit.conf"),
        "##begin config\nbasename Unit\n##end config\n",
    )
    .unwrap();
    let file = dir.join("mmakefile.src");
    let parse = |value: &str| {
        fs::write(&file,format!("OUT := {value}\n%build_module mmake=example modname=unit modtype=library includedir=$(OUT) files=unit\n")).unwrap();
        super::parse_mmakefile_with_dirs_and_context(
            &file,
            &tree.0,
            &DirVars::load(&tree.0),
            &target_context("x86_64", "pc", ""),
        )
        .unwrap()
    };
    let parsed = parse("$(GENDIR)/$(CURDIR)/include");
    assert_eq!(
        parsed.targets[0]
            .private_sdk
            .as_ref()
            .map(|sdk| sdk.include_dir.as_str()),
        Some("${AROS_BUILD_DIR}/gen/tools/example/include")
    );
    for invalid in [
        "$(SRCDIR)/include",
        "$(UNKNOWN)/include",
        "$(GENDIR)/../include",
    ] {
        let rejected = parse(invalid);
        assert!(rejected.targets.is_empty());
        assert!(
            rejected
                .skipped_programs
                .iter()
                .any(|message| message.contains("includedir="))
        );
    }
}

#[test]
fn a_module_prefix_moves_its_whole_developer_tree() {
    let tree = TempTree::new();
    fs::create_dir_all(tree.0.join("config")).unwrap();
    fs::write(
        tree.0.join("config/make.cfg.in"),
        "AROS_DIR_AROS := AROS\nAROSDIR := $(TARGETDIR)/$(AROS_DIR_AROS)\n\
         AROS_DIR_DEVELOPER := Developer\nAROS_DEVELOPER := $(AROSDIR)/$(AROS_DIR_DEVELOPER)\n",
    )
    .unwrap();
    let dir = tree.0.join("tests/example");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("unit.c"), "").unwrap();
    fs::write(
        dir.join("unit.conf"),
        "##begin config\nbasename Unit\n##end config\n##begin functionlist\nLONG One()\n##end functionlist\n",
    )
    .unwrap();
    let file = dir.join("mmakefile.src");
    let parse = |prefix: &str| {
        fs::write(
            &file,
            format!("%build_module mmake=example modname=unit modtype=library prefix={prefix} files=unit\n"),
        )
        .unwrap();
        super::parse_mmakefile_with_dirs_and_context(
            &file,
            &tree.0,
            &DirVars::load(&tree.0),
            &target_context("x86_64", "pc", ""),
        )
        .unwrap()
    };
    let parsed = parse("$(AROSDIR)/Tests");
    let target = &parsed.targets[0];
    let developer = "${AROS_BUILD_DIR}/SYS/Tests/Developer";
    let sdk = target.private_sdk.as_ref().unwrap();
    assert_eq!(sdk.include_dir, format!("{developer}/include"));
    assert_eq!(sdk.fd_dir, format!("{developer}/SDK/fd"));
    assert_eq!(
        target.linklib_output_dir.as_deref(),
        Some(format!("{developer}/lib").as_str())
    );
    // The default of the macro.
    let parsed = parse("$(AROSDIR)");
    assert!(parsed.targets[0].private_sdk.is_none());
    assert!(parsed.targets[0].linklib_output_dir.is_none());
}

#[test]
fn sibling_constants_require_a_unique_unconditional_materialized_source() {
    let tree = TempTree::new();
    let lib = tree.0.join("lib");
    fs::create_dir(&lib).unwrap();
    let file = lib.join("mmakefile.src");
    let fragment = lib.join("settings.mk");
    for name in ["common", "setup"] {
        fs::write(lib.join(format!("{name}.c")), "").unwrap();
    }
    let include = "include $(SRCDIR)/lib/settings.mk";
    let parse = |prefix: &str, body: &str| {
        fs::write(&fragment, body).unwrap();
        fs::write(&file,format!("{prefix}\n%build_module mmake=sample modname=sample modtype=resource files=\"common $(UNIT)\"\n")).unwrap();
        super::parse_mmakefile_with_dirs_and_context(
            &file,
            &tree.0,
            &dirs(),
            &target_context("arm", "raspi", "hard"),
        )
        .unwrap()
    };
    let valid = "UNIT := setup\n";
    let ready = parse(include, valid);
    assert!(ready.partial_source_lists.is_empty());
    assert_eq!(ready.targets[0].source_files, ["common", "setup"]);
    for bad in [
        "UNIT ?= setup",
        "UNIT := absent",
        "UNIT := ../setup",
        "UNIT := $(OTHER)",
        "UNIT := setup\nUNIT := setup",
        "ifeq ($(UNKNOWN),yes)\nUNIT := setup\nendif",
        "UNIT := setup\ninclude other.mk",
        "UNIT := setup\nX := $(shell echo nope)",
        "UNIT := setup\nundefine UNIT",
        "ifeq ($(UNKNOWN),yes)\n$(error invalid)\nendif\nUNIT := setup",
        "ifeq (a,a)\n$(error invalid)\nendif\nUNIT := setup",
    ] {
        assert!(
            !parse(include, bad).partial_source_lists.is_empty(),
            "{bad}"
        );
    }
    // A build macro between the include and its use is read from the source
    // tree's templates. It must neither name the constant nor include a file.
    fs::create_dir(tree.0.join("config")).unwrap();
    fs::write(
        tree.0.join("config/make.tmpl"),
        "%define copy_headers name=HEADERS\n%(name) := include\n%end\n\n\
         %define read_more file=more.mk\ninclude %(file)\n%end\n",
    )
    .unwrap();
    let ready = parse(&format!("{include}\n%copy_headers"), valid);
    assert!(ready.partial_source_lists.is_empty());
    assert_eq!(ready.targets[0].source_files, ["common", "setup"]);
    for call in ["%copy_headers name=UNIT", "%read_more", "%unknown_macro"] {
        assert!(
            !parse(&format!("{include}\n{call}"), valid)
                .partial_source_lists
                .is_empty(),
            "{call}"
        );
    }
    for bad in [
        format!("-{include}"),
        format!("ifeq ($(UNKNOWN),yes)\n{include}\nendif"),
        format!("{include}\n{include}"),
    ] {
        assert!(!parse(&bad, valid).partial_source_lists.is_empty(), "{bad}");
    }
}

#[test]
fn llvm_inventory_includes_the_common_and_board_setup_sources() {
    let source = root();
    let path = source.join("arch/riscv-esp32p4/board/mmakefile.src");
    for (cpu, platform, abi) in [
        ("arm", "raspi", "hard"),
        ("x86_64", "pc", ""),
        ("aarch64", "raspi", ""),
    ] {
        let target = target_context(cpu, platform, abi);
        let parsed =
            super::parse_mmakefile_with_dirs_and_context(&path, &source, &dirs(), &target).unwrap();
        assert!(
            parsed.partial_source_lists.is_empty(),
            "{cpu} {:?}",
            parsed.partial_source_lists
        );
        let target = parsed
            .targets
            .iter()
            .find(|t| t.mmake_name == "kernel-esp32p4board")
            .unwrap();
        assert_eq!(target.source_files, ["esp32p4board", "jc1060p470c"]);
    }
}

#[test]
fn linklib_uses_declared_source_root_and_only_exact_source_copies() {
    let tree = TempTree::new();
    let dir = tree.0.join("example");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/input.c"), "").unwrap();
    let file = dir.join("mmakefile.src");
    let parse = |text: &str| {
        fs::write(&file, text).unwrap();
        super::parse_mmakefile_with_dirs_and_context(
            &file,
            &tree.0,
            &DirVars::load(&tree.0),
            &target_context("x86_64", "pc", ""),
        )
        .unwrap()
        .targets[0]
            .source_files
            .clone()
    };
    assert_eq!(
        parse("%build_linklib mmake=lib libname=lib srcdir=src files=input\n"),
        ["src/input"]
    );
    let rule =
        "%build_linklib mmake=lib libname=lib files=copy\ncopy.c: src/input.c\n\t@$(CP) $< $@\n";
    assert_eq!(parse(rule), ["${AROS_SOURCE_DIR}/example/src/input.c"]);
    for bad in [
        format!("{rule}\t@transform\n"),
        format!("{rule}copy.c: other.c\n"),
        rule.replace("$(CP)", "$(MV)"),
    ] {
        assert_eq!(parse(&bad), ["copy"]);
    }
}

/// A recipe selects the 32-bit companion CPU for a program by assigning
/// `ISA_FLAGS`, from which Make derives the compiler and linker switches.
#[test]
fn a_program_inherits_the_cpu_its_recipe_selects() {
    let tree = tempfile::tempdir().unwrap();
    let module = tree.path().join("boot");
    fs::create_dir_all(&module).unwrap();
    fs::write(module.join("boot.c"), "").unwrap();
    let file = module.join("mmakefile.src");
    for (selection, expected) in [
        ("ISA_FLAGS := $(ISA_X86_FLAGS)\n", true),
        ("ISA_FLAGS := $(ISA_32_FLAGS)\n", true),
        ("ISA_FLAGS := $(ISA_X8664_FLAGS)\n", false),
        ("", false),
    ] {
        let recipe = format!("{selection}%build_prog mmake=boot progname=boot files=boot\n");
        fs::write(&file, recipe).unwrap();
        let parsed =
            super::parse_mmakefile_with_dirs(&file, tree.path(), &DirVars::load(tree.path()))
                .unwrap();
        assert_eq!(parsed.targets[0].variant_32bit, expected, "{selection}");
    }
}

/// An image attaches its packages by the name of the compressed file.
#[test]
fn a_package_is_reached_through_its_compressed_name() {
    let tree = tempfile::tempdir().unwrap();
    let recipe = tree.path().join("boot/mmakefile.src");
    std::fs::create_dir_all(recipe.parent().unwrap()).unwrap();
    std::fs::write(
        &recipe,
        "#MM- image : package-usb-compress\n\
         %make_package mmake=package-usb file=$(AROS_BOOT)/usb.pkg libs=poseidon\n",
    )
    .unwrap();
    let dirs = crate::dirs::DirVars::from_config_text("AROS_BOOT := $(TOP)/SYS/boot\n");
    let parsed = super::parse_mmakefile_with_dirs(&recipe, tree.path(), &dirs).unwrap();
    let dependencies = |name: &str| {
        parsed
            .meta_rules
            .iter()
            .filter(|rule| rule.name == name)
            .flat_map(|rule| rule.dependencies.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(dependencies("image"), ["package-usb-compress"]);
    assert_eq!(dependencies("package-usb-compress"), ["package-usb"]);
}

/// One lane compiles its sources with the flags another directory declares.
#[test]
fn a_selected_option_file_reaches_the_architecture_sources() {
    let tree = TempTree::new();
    let recipe = tree.0.join("arch/all-pc/utility/mmakefile.src");
    let options = tree.0.join("arch/x86_64-all/utility/make.opts");
    for file in [&recipe, &options] {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
    }
    fs::write(&options, "USER_CPPFLAGS := -DUSE_FAST\n").unwrap();
    fs::write(
        &recipe,
        "-include $(SRCDIR)/arch/$(CPU)-all/utility/make.opts\n\
         %build_archspecific mainmmake=m modname=m maindir=rom/m arch=pc files=fast\n",
    )
    .unwrap();
    let defines = |cpu: &str| {
        let context = target_context(cpu, "pc", "");
        let parsed = super::parse_mmakefile_with_dirs_and_context(
            &recipe,
            &tree.0,
            &DirVars::load(&tree.0),
            &context,
        )
        .unwrap();
        parsed.arch_sources[0].defines.clone()
    };
    assert_eq!(defines("x86_64"), ["USE_FAST"]);
    assert!(defines("i386").is_empty());
}

#[test]
fn glslang_follows_the_cpu_and_the_mesa_version() {
    let read = |cpu: &str, mesa: Option<&str>| {
        let mut target = target_context(cpu, "pc", "");
        target.mesa_version = mesa.map(str::to_owned);
        target.bind_glslang();
        ["GLSLANG", "GLSLANG_BUILD"].map(|name| target.value_of(name).unwrap())
    };
    let built = ["${AROS_HOST_TOOL_DIR}/bin/glslang", "yes"];
    assert_eq!(read("x86_64", None), built);
    assert_eq!(read("riscv64", Some("26.3.0")), built);
    assert_eq!(read("x86_64", Some("20.0.8")), ["", "no"]);
    assert_eq!(read("m68k", None), ["", "no"]);
}

#[test]
fn libatomic_follows_the_toolchain_and_the_platform() {
    let read = |toolchain: &str, platform: &str| {
        let mut target = target_context("riscv", platform, "");
        target.toolchain = Some(toolchain.to_owned());
        target.bind_libatomic();
        ["TARGET_LIBATOMIC", "TARGET_CXX_LIBS"].map(|name| target.value_of(name))
    };
    let some = |values: [&str; 2]| values.map(|value| Some(value.to_owned()));
    assert_eq!(read("llvm", "pc"), some(["yes", "-latomic"]));
    assert_eq!(read("llvm", "rp2350"), some(["no", ""]));
    assert_eq!(read("gnu", "pc"), [None, None]);
}
