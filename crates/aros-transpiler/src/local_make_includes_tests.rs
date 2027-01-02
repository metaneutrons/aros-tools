use super::{
    LocalMakeIncludeLimits, inline_native_make_configuration,
    inline_native_make_configuration_with_templates,
};
use super::{is_local_candidate, parse_include_directive};
use aros_common::native_make_template::ResolvedGeneratedMakeTemplate;
use std::collections::BTreeMap;
use std::path::Path;

fn native_fixture() -> (tempfile::TempDir, BTreeMap<String, String>) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(directory.path().join("config")).unwrap();
    std::fs::create_dir_all(directory.path().join("arch/native")).unwrap();
    std::fs::write(
        directory.path().join("config/aros.cfg"),
        "include generated/target.cfg\n",
    )
    .unwrap();
    std::fs::write(
        directory.path().join("arch/native/compile.mk"),
        "undefine UNUSED\nFLAGS = -DFLAG=1 -UFLAG -DFLAG=2 -DFLAG=2\n",
    )
    .unwrap();
    (
        directory,
        BTreeMap::from([("config/aros.cfg".into(), "arch/native/compile.mk".into())]),
    )
}

#[test]
fn native_configuration_expands_only_explicit_regular_endpoints_in_order() {
    let (directory, bindings) = native_fixture();
    let scan = inline_native_make_configuration(
        "BEFORE := first\ninclude $(SRCDIR)/config/aros.cfg\nFLAGS += -DTAIL\n",
        directory.path(),
        std::path::Path::new("compiler/libinit/mmakefile.src"),
        LocalMakeIncludeLimits::default(),
        &bindings,
    );
    assert!(scan.issues.is_empty(), "{:#?}", scan.issues);
    assert_eq!(scan.fragments.len(), 1);
    assert!(!scan.expanded.contains("include generated/target.cfg"));
    assert!(!scan.expanded.contains("include $(SRCDIR)/config/aros.cfg"));
    assert!(scan.expanded.contains("undefine UNUSED"));
    assert!(scan.expanded.contains("-DFLAG=1 -UFLAG -DFLAG=2 -DFLAG=2"));
    assert!(scan.expanded.find("BEFORE").unwrap() < scan.expanded.find("FLAGS =").unwrap());
    assert!(scan.expanded.find("FLAGS =").unwrap() < scan.expanded.find("FLAGS +=").unwrap());
}

#[test]
fn native_configuration_keeps_unbound_or_unsafe_includes_explicit() {
    let (directory, bindings) = native_fixture();
    let input = "include $(SRCDIR)/config/aros.cfg\n";
    let unbound = inline_native_make_configuration(
        input,
        directory.path(),
        std::path::Path::new("compiler/libinit/mmakefile.src"),
        LocalMakeIncludeLimits::default(),
        &BTreeMap::new(),
    );
    assert_eq!(unbound.expanded, input);
    for body in [
        "FLAGS = -DGOOD\ninclude generated/target.cfg\n",
        "FLAGS = $(shell touch sentinel)\n",
        "entry.o : entry.c\n\tcc -c entry.c\n",
    ] {
        std::fs::write(directory.path().join("arch/native/compile.mk"), body).unwrap();
        let scan = inline_native_make_configuration(
            input,
            directory.path(),
            std::path::Path::new("compiler/libinit/mmakefile.src"),
            LocalMakeIncludeLimits::default(),
            &bindings,
        );
        assert!(!scan.issues.is_empty());
        assert_eq!(scan.expanded, input);
        assert!(scan.fragments.is_empty());
        assert!(!directory.path().join("sentinel").exists());
    }
}

#[test]
fn native_configuration_refuses_missing_endpoints_limits_and_bad_replacements() {
    let (directory, mut bindings) = native_fixture();
    for replacement in [
        "../compile.mk",
        "/tmp/compile.mk",
        "arch/native/compile.cfg",
        "arch/native/missing.mk",
        "arch/native/$(NAME).mk",
    ] {
        bindings.insert("config/aros.cfg".into(), replacement.into());
        let scan = inline_native_make_configuration(
            "include $(SRCDIR)/config/aros.cfg\n",
            directory.path(),
            std::path::Path::new("compiler/libinit/mmakefile.src"),
            LocalMakeIncludeLimits::default(),
            &bindings,
        );
        assert!(!scan.issues.is_empty(), "{replacement}");
        assert!(scan.fragments.is_empty());
    }
    bindings.insert("config/aros.cfg".into(), "arch/native/compile.mk".into());
    let scan = inline_native_make_configuration(
        "include $(SRCDIR)/config/aros.cfg\n",
        directory.path(),
        std::path::Path::new("compiler/libinit/mmakefile.src"),
        LocalMakeIncludeLimits {
            bytes: 4,
            ..LocalMakeIncludeLimits::default()
        },
        &bindings,
    );
    assert!(!scan.issues.is_empty());
    assert!(scan.fragments.is_empty());
    std::fs::remove_file(directory.path().join("config/aros.cfg")).unwrap();
    let scan = inline_native_make_configuration(
        "-include $(SRCDIR)/config/aros.cfg\n",
        directory.path(),
        std::path::Path::new("compiler/libinit/mmakefile.src"),
        LocalMakeIncludeLimits::default(),
        &bindings,
    );
    assert!(!scan.issues.is_empty());
    assert!(scan.fragments.is_empty());
}

#[cfg(unix)]
#[test]
fn native_configuration_refuses_source_and_projection_symlinks() {
    use std::os::unix::fs::symlink;
    let (directory, bindings) = native_fixture();
    for path in ["config/aros.cfg", "arch/native/compile.mk"] {
        let original = directory.path().join(path);
        let saved = original.with_extension("saved");
        std::fs::rename(&original, &saved).unwrap();
        symlink(&saved, &original).unwrap();
        let scan = inline_native_make_configuration(
            "include $(SRCDIR)/config/aros.cfg\n",
            directory.path(),
            std::path::Path::new("compiler/libinit/mmakefile.src"),
            LocalMakeIncludeLimits::default(),
            &bindings,
        );
        assert!(!scan.issues.is_empty(), "{path}");
        assert!(scan.fragments.is_empty());
        std::fs::remove_file(&original).unwrap();
        std::fs::rename(&saved, &original).unwrap();
    }
}

fn resolved_geninc_template() -> BTreeMap<String, ResolvedGeneratedMakeTemplate> {
    BTreeMap::from([(
        "compiler/include/geninc.cfg".into(),
        ResolvedGeneratedMakeTemplate {
            template_relative: "compiler/include/geninc.cfg.in".into(),
            expanded_text: "%common\nEXECSMP=\"\"\n".into(),
            substitutions: BTreeMap::from([("@ENABLE_EXECSMP@".into(), String::new())]),
        },
    )])
}

#[test]
fn generated_template_uses_only_sealed_text_and_preserves_provenance() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(directory.path().join("compiler/include")).unwrap();
    std::fs::write(
        directory.path().join("compiler/include/geninc.cfg.in"),
        "%common\nEXECSMP=\"@ENABLE_EXECSMP@\"\n",
    )
    .unwrap();
    let generated = directory.path().join("compiler/include/geninc.cfg");
    assert!(!generated.exists());

    let scan = inline_native_make_configuration_with_templates(
        "include $(TOP)/$(CURDIR)/geninc.cfg\nAFTER=present\n",
        directory.path(),
        Path::new("compiler/include/mmakefile.src"),
        LocalMakeIncludeLimits::default(),
        &BTreeMap::new(),
        &resolved_geninc_template(),
    );

    assert!(scan.issues.is_empty(), "{:#?}", scan.issues);
    assert_eq!(scan.fragments.len(), 1);
    assert_eq!(
        scan.fragments[0].path,
        Path::new("compiler/include/geninc.cfg.in")
    );
    assert_eq!(
        scan.fragments[0].generated_output.as_deref(),
        Some(Path::new("compiler/include/geninc.cfg"))
    );
    assert_eq!(
        scan.fragments[0].template_substitutions.as_ref().unwrap()["@ENABLE_EXECSMP@"],
        ""
    );
    assert!(scan.expanded.contains("%common\nEXECSMP=\"\"\n"));
    assert!(scan.expanded.contains("AFTER=present"));
    assert!(
        !scan
            .expanded
            .contains("include $(TOP)/$(CURDIR)/geninc.cfg")
    );
    assert!(!generated.exists());
}

#[test]
fn generated_template_never_reads_a_hostile_existing_output() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(directory.path().join("compiler/include")).unwrap();
    std::fs::write(
        directory.path().join("compiler/include/geninc.cfg"),
        "$(shell touch should-not-run)\n",
    )
    .unwrap();
    let scan = inline_native_make_configuration_with_templates(
        "include $(TOP)/$(CURDIR)/geninc.cfg\n",
        directory.path(),
        Path::new("compiler/include/mmakefile.src"),
        LocalMakeIncludeLimits::default(),
        &BTreeMap::new(),
        &resolved_geninc_template(),
    );

    assert!(scan.issues.is_empty(), "{:#?}", scan.issues);
    assert!(scan.expanded.contains("EXECSMP=\"\""));
    assert!(!scan.expanded.contains("should-not-run"));
    assert!(!directory.path().join("should-not-run").exists());
}

#[test]
fn generated_template_without_binding_is_left_visible_and_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let input = "include $(TOP)/$(CURDIR)/geninc.cfg\n";
    let scan = inline_native_make_configuration(
        input,
        directory.path(),
        Path::new("compiler/include/mmakefile.src"),
        LocalMakeIncludeLimits::default(),
        &BTreeMap::new(),
    );
    assert_eq!(scan.expanded, input);
    assert!(scan.fragments.is_empty());
    assert_eq!(scan.issues.len(), 1);
    assert_eq!(
        scan.issues[0].kind,
        super::LocalMakeIncludeIssueKind::UnresolvedPath
    );
}

#[test]
fn generated_template_rejects_overlapping_keys_and_resource_overruns_atomically() {
    let directory = tempfile::tempdir().unwrap();
    let input = "include $(TOP)/$(CURDIR)/geninc.cfg\n";
    let mut overlapping = BTreeMap::new();
    overlapping.insert(
        "compiler/include/geninc.cfg".into(),
        "compiler/include/other.mk".into(),
    );
    let scan = inline_native_make_configuration_with_templates(
        input,
        directory.path(),
        Path::new("compiler/include/mmakefile.src"),
        LocalMakeIncludeLimits::default(),
        &overlapping,
        &resolved_geninc_template(),
    );
    assert_eq!(scan.expanded, input);
    assert!(scan.fragments.is_empty());
    assert_eq!(scan.issues.len(), 1);

    let templates = resolved_geninc_template();
    for limits in [
        LocalMakeIncludeLimits {
            files: 0,
            ..LocalMakeIncludeLimits::default()
        },
        LocalMakeIncludeLimits {
            bytes: 4,
            ..LocalMakeIncludeLimits::default()
        },
    ] {
        let scan = inline_native_make_configuration_with_templates(
            input,
            directory.path(),
            Path::new("compiler/include/mmakefile.src"),
            limits,
            &BTreeMap::new(),
            &templates,
        );
        assert_eq!(scan.expanded, input);
        assert!(scan.fragments.is_empty());
        assert_eq!(scan.issues.len(), 1);
    }
}

#[test]
fn generated_template_rejects_noncanonical_paths() {
    let directory = tempfile::tempdir().unwrap();
    let mut templates = resolved_geninc_template();
    let value = templates.remove("compiler/include/geninc.cfg").unwrap();
    templates.insert("compiler/include/../geninc.cfg".into(), value);
    let input = "include $(TOP)/$(CURDIR)/geninc.cfg\n";
    let scan = inline_native_make_configuration_with_templates(
        input,
        directory.path(),
        Path::new("compiler/include/mmakefile.src"),
        LocalMakeIncludeLimits::default(),
        &BTreeMap::new(),
        &templates,
    );
    assert_eq!(scan.expanded, input);
    assert!(scan.fragments.is_empty());
    assert_eq!(scan.issues.len(), 1);
}

#[test]
fn literal_source_root_cfg_is_local_but_global_and_dynamic_scopes_are_not() {
    assert!(is_local_candidate("$(SRCDIR)/workbench/libs/mesa/mesa.cfg"));
    assert!(is_local_candidate("$(SRCDIR)/$(CURDIR)/sources.inc"));
    assert!(!is_local_candidate("$(SRCDIR)/config/aros.cfg"));
    assert!(!is_local_candidate(
        "$(SRCDIR)/tools/crosstools/$(AROS_TOOLCHAIN).cfg"
    ));
}

#[test]
fn an_indented_compiler_include_option_is_not_a_make_include_directive() {
    assert!(parse_include_directive("include $(SRCDIR)/workbench/libs/mesa/mesa.cfg").is_some());
    assert!(
        parse_include_directive("    -include $(SRCDIR)/$(CURDIR)/v3d_aros_override.h").is_none()
    );
}

fn scoped(root: &Path, file: &str, context: &crate::TargetContext) -> super::LocalMakeIncludeScan {
    super::inline_make_includes(
        &std::fs::read_to_string(root.join(file)).unwrap(),
        root,
        Path::new(file),
        LocalMakeIncludeLimits::default(),
        super::LocalMakeFragmentPolicy::SafeVariableScopes,
        &BTreeMap::new(),
        &BTreeMap::new(),
        Some(context),
    )
}

#[test]
fn target_selected_configuration_imports_have_no_live_shell_commands() {
    let root = crate::testing::root();
    let mut context = crate::testing::target_context("x86_64", "pc", "");
    context.mesa_version = Some("26.3.0".to_owned());
    context.target_llvm_ver = Some("23.1.0".to_owned());
    let mut failures = Vec::new();
    for dir in [
        "arch/all-hosted/libs/hostgl",
        "workbench/hidds/lavapipe",
        "workbench/libs/mesa/liblavapipe",
        "workbench/libs/mesa/libnvk",
    ] {
        let scan = scoped(&root, &format!("{dir}/mmakefile.src"), &context);
        let fragments = scan
            .fragments
            .iter()
            .map(|f| f.path.display().to_string())
            .collect::<Vec<_>>();
        let has = |file: &str| fragments.iter().any(|f| f.ends_with(file));
        if !scan.issues.is_empty()
            || !has("/mesa.cfg")
            || (dir.ends_with("lavapipe")
                && (!has("/llvm-version.cfg")
                    || !scan.expanded.contains("LLVM_VERSION_HEX := 0x1701")))
            || (dir.ends_with("libnvk")
                && (!has("/rust.cfg") || scan.expanded.contains("$(shell ls -d")))
        {
            failures.push(format!("{dir} {fragments:?} {:?}", scan.issues));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn parent_imports_require_a_proven_binding_at_the_include_site() {
    use super::fragment_paths::resolve_parent;
    let tree = tempfile::tempdir().unwrap();
    let source = Path::new("components/lib/mmakefile.src");
    let curdir = Path::new("components/lib");
    let alias = "BASE := $(SRCDIR)/components/lib\n";
    let resolve =
        |include: &str, prefix: &str| resolve_parent(include, prefix, source, tree.path(), curdir);
    assert_eq!(
        resolve("$(BASE)/project.cfg", alias).as_deref(),
        Some("$(SRCDIR)/$(CURDIR)/project.cfg")
    );
    for suffix in [
        "undefine BASE",
        "override BASE := /tmp",
        "include unknown.mk",
        "BASE += /other",
        "BASE := $(SRCDIR)/../external",
        "ifeq ($(X),1)\nBASE := /tmp\nendif",
        "BASE = $(SRCDIR)/elsewhere",
    ] {
        assert!(
            resolve("$(BASE)/project.cfg", &format!("{alias}{suffix}\n")).is_none(),
            "{suffix}"
        );
    }
    assert!(resolve("$(BASE)/../project.cfg", alias).is_none());
    assert!(resolve("", alias).is_none());
}

#[test]
fn parent_imports_evaluate_nested_local_path_expressions() {
    use super::fragment_paths::resolve_parent;
    let tree = tempfile::tempdir().unwrap();
    let source = Path::new("rom/filesys/odfs/mmakefile.src");
    let curdir = Path::new("rom/filesys/odfs");
    let alias = "ODFS_DIR := $(SRCDIR)/$(CURDIR)/source\n";
    assert_eq!(
        resolve_parent("$(ODFS_DIR)/sources.mk", alias, source, tree.path(), curdir,).as_deref(),
        Some("$(SRCDIR)/$(CURDIR)/source/sources.mk")
    );

    let nested = "ODFS_DIR := $(addsuffix /source,$(SRCDIR)/$(CURDIR))\n";
    assert_eq!(
        resolve_parent(
            "$(ODFS_DIR)/sources.mk",
            nested,
            source,
            tree.path(),
            curdir,
        )
        .as_deref(),
        Some("$(SRCDIR)/$(CURDIR)/source/sources.mk")
    );
}

#[test]
fn odfs_parent_alias_imports_the_source_list_for_nested_make_evaluation() {
    let tree = tempfile::tempdir().unwrap();
    let root = tree.path();
    let source_dir = root.join("rom/filesys/odfs/source");
    std::fs::create_dir_all(&source_dir).unwrap();
    std::fs::write(
        source_dir.join("sources.mk"),
        r"ODFS_CORE_SRCS = \
    core/error.c \
    core/node.c
",
    )
    .unwrap();

    let source = Path::new("rom/filesys/odfs/mmakefile.src");
    let input = "include $(SRCDIR)/config/aros.cfg\n\
ODFS_DIR := $(SRCDIR)/$(CURDIR)/source\n\
include $(ODFS_DIR)/sources.mk\n\
FILES := $(addprefix source/,$(basename $(ODFS_CORE_SRCS)))\n";
    let scan = super::inline_local_make_includes(
        input,
        root,
        source,
        LocalMakeIncludeLimits::default(),
        super::LocalMakeFragmentPolicy::PlainSourceLists,
    );

    assert!(scan.issues.is_empty(), "{:#?}", scan.issues);
    assert_eq!(scan.fragments.len(), 1);
    assert_eq!(
        scan.fragments[0].path,
        Path::new("rom/filesys/odfs/source/sources.mk")
    );
    // The source inventory keeps the directive to preserve include-site ownership.
    assert_eq!(scan.expanded.matches("ODFS_CORE_SRCS =").count(), 1);
    let joined = crate::parser::join_continuations(&scan.expanded);
    let scope = crate::make_vars::collect_vars(&joined);
    let dirs = crate::dirs::DirVars::default();
    let context = crate::MakeExprContext::new(
        &scope,
        &dirs,
        usize::MAX,
        root,
        Path::new("rom/filesys/odfs"),
    );
    assert_eq!(
        crate::evaluate_make_list("$(FILES)", &context).unwrap(),
        vec![
            "source/core/error".to_owned(),
            "source/core/node".to_owned()
        ]
    );
}

#[test]
fn numeric_format_is_positional_and_rejects_noncanonical_arguments_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let context = crate::testing::target_context("x86_64", "pc", "");
    std::fs::write(root.join("mmakefile.src"), "include $(SRCDIR)/format.cfg\n").unwrap();
    let format = r#"HEX := 0x$(shell printf "%02x%02x" $(A) $(B))"#;
    let scan = |body: &str| {
        std::fs::write(root.join("format.cfg"), body).unwrap();
        scoped(root, "mmakefile.src", &context)
    };
    let valid = format!("A := 255\nB := 10\n{format}\nB := 11\n");
    let result = scan(&valid);
    assert!(result.issues.is_empty(), "{:?}", result.issues);
    assert!(result.expanded.contains("HEX := 0xff0a"));
    for invalid in [
        valid.replace("255", "256"),
        valid.replace("255", "-1"),
        valid.replace("255", "010"),
        valid.replace("A := 255", "A := $(LATER)\nLATER := 10"),
        valid.replace(
            "A := 255",
            "A = $(INDIRECT)\nINDIRECT := $(LATER)\nLATER := 10",
        ),
        valid.replace("$(A)", "$(UNKNOWN)"),
        valid.replace("%02x%02x", "%02x"),
        valid.replace("$(B))", "$(B); false)"),
        valid.replace("A := 255", "ifeq ($(UNKNOWN),yes)\nA := 255\nendif"),
        valid.replace("B := 10", "B := $(shell echo 10)"),
        valid.replace("HEX :=", "HEX ="),
    ] {
        let rejected = scan(&invalid);
        assert!(
            rejected.fragments.is_empty() && !rejected.issues.is_empty(),
            "{invalid}"
        );
        assert!(!rejected.expanded.contains("A :="));
    }
}

#[test]
fn a_configured_build_path_is_not_empty() {
    let mut context = crate::testing::target_context("x86_64", "pc", "");
    let truth = |context: &crate::TargetContext| {
        crate::make_vars::evaluate_conditional(
            "ifneq",
            "($(TOOL),)",
            &crate::make_vars::collect_vars_with_context("", context),
            context,
            0,
        )
    };
    for (value, expected) in [
        ("${DIR}/bin/tool", crate::make_vars::ConditionalTruth::True),
        ("", crate::make_vars::ConditionalTruth::False),
        ("${DIR}", crate::make_vars::ConditionalTruth::Unknown),
    ] {
        context
            .make_variables
            .insert("TOOL".to_owned(), value.to_owned());
        assert_eq!(truth(&context), expected, "{value}");
    }
}

#[test]
fn literal_path_suffix_proves_nonemptiness_only() {
    let context = crate::testing::target_context("x86_64", "pc", "");
    let body = "DIR := $(ROOT)/lib\nifeq ($(DIR),)\nDIR := $(shell lookup)\nendif\n";
    assert!(!super::omit_inactive_shell_assignments("", body, &context).contains("$(shell"));
    for unresolved in [
        body.replace("/lib", ""),
        body.replace("/lib", "/$(OTHER)"),
        body.replace("$(DIR),)", "$(DIR),/lib)"),
        body.replace(
            "DIR := $(ROOT)/lib",
            "ifeq ($(X),yes)\nDIR := $(ROOT)/lib\nendif",
        ),
    ] {
        assert!(
            super::omit_inactive_shell_assignments("", &unresolved, &context).contains("$(shell"),
            "{unresolved}"
        );
    }
}

#[test]
fn optional_host_probe_must_be_isolated_across_the_complete_import_graph() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("lib")).unwrap();
    let cfg = "TOOL := python3\nifeq ($(DISCOVERY),)\nDISCOVERY := $(shell echo unused)\nendif\nifneq ($(DISCOVERY),)\nINDIRECT := enabled\nendif\n";
    std::fs::write(root.join("lib/host.cfg"), cfg).unwrap();
    std::fs::write(root.join("lib/more.cfg"), "FILES := $(INDIRECT)\n").unwrap();
    let scan = |body: &str| {
        std::fs::write(root.join("lib/mmakefile.src"), body).unwrap();
        scoped(root, "lib/mmakefile.src", &crate::TargetContext::default())
    };
    let include = "-include $(SRCDIR)/lib/host.cfg\n";
    let safe = scan(include);
    assert!(safe.issues.is_empty(), "{:?}", safe.issues);
    assert!(safe.expanded.contains("TOOL := python3"));
    assert!(!safe.expanded.contains("$(shell"));
    for suffix in [
        "X := $(DISCOVERY)",
        "X := $(INDIRECT)",
        "X := $($(KEY))",
        "include $(SRCDIR)/lib/more.cfg",
    ] {
        assert!(
            !scan(&format!("{include}{suffix}\n")).issues.is_empty(),
            "{suffix}"
        );
    }
    assert!(!scan(&include[1..]).issues.is_empty());
    std::fs::write(
        root.join("lib/host.cfg"),
        cfg.replace("echo unused", "echo $(eval X := y)"),
    )
    .unwrap();
    assert!(!scan(include).issues.is_empty());
}

#[test]
fn native_configuration_reads_latin1_fragments_as_make_does() {
    // config/aros.cfg in the AROS tree starts with a Latin-1 copyright sign.
    // Make reads bytes; a fragment is never refused for its encoding.
    let (directory, bindings) = native_fixture();
    std::fs::write(
        directory.path().join("arch/native/compile.mk"),
        b"# Copyright \xa9 1995-2026\nFLAGS = -DFLAG=1\n",
    )
    .unwrap();
    let scan = inline_native_make_configuration(
        "include $(SRCDIR)/config/aros.cfg\n",
        directory.path(),
        std::path::Path::new("compiler/libinit/mmakefile.src"),
        LocalMakeIncludeLimits::default(),
        &bindings,
    );
    assert!(scan.issues.is_empty(), "{:#?}", scan.issues);
    assert!(scan.expanded.contains("FLAGS = -DFLAG=1"));
    assert!(scan.expanded.contains("Copyright \u{a9} 1995"));
}

#[test]
fn a_fragment_may_hold_several_simple_source_lists() {
    let tree = tempfile::tempdir().unwrap();
    let file = tree.path().join("module/sources.mak");
    std::fs::create_dir(tree.path().join("module")).unwrap();
    std::fs::write(
        &file,
        "# one\nA_SOURCES := \\\n    x/one \\\n    two\n\n# two\nB_SOURCES = three\n",
    )
    .unwrap();
    let issues = |body: Option<&str>| {
        if let Some(body) = body {
            std::fs::write(&file, body).unwrap();
        }
        super::inline_local_make_includes(
            "include $(SRCDIR)/$(CURDIR)/sources.mak\n",
            tree.path(),
            Path::new("module/mmakefile.src"),
            LocalMakeIncludeLimits::default(),
            super::LocalMakeFragmentPolicy::PlainSourceLists,
        )
        .issues
    };
    assert!(issues(None).is_empty());
    for body in [
        "A_SOURCES := one\nB_SOURCES += two\n",
        "A_SOURCES := one\nFLAGS := two\n",
        "A_SOURCES := one\nB_SOURCES := ../two\n",
    ] {
        assert_eq!(issues(Some(body)).len(), 1, "{body}");
    }
}
