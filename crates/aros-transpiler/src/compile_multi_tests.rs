use super::collect;
use crate::dirs::DirVars;
use crate::parser::{TargetContext, parse_mmakefile_with_context};
use std::fs;
use std::path::{Path, PathBuf};

const RECIPE: &str = "arch/example/mmakefile.src";
const OWNER: &str = "object-owner";
const CALL: &str = "%rule_compile_multi mmake=unit_ns basenames=\"unit other\" cppflags=\"$(CPPFLAGS)\" cflags=\"$(CFLAGS)\" dflags=\"$(DFLAGS)\" srcdir=\"\" targetdir=\"$(GENDIR)/objects\" compiler=target usetree=no incextra=\"$(TOP)/$(CURDIR)\"";

struct Fixture {
    temporary: tempfile::TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temporary = tempfile::tempdir().expect("temporary source root");
        let root = temporary.path().to_path_buf();
        let recipe_dir = root.join("arch/example");
        fs::create_dir_all(&recipe_dir).expect("recipe directory");
        fs::create_dir_all(root.join("config")).expect("configuration directory");
        fs::create_dir_all(root.join("tools/genmodule")).expect("common dependency directory");
        fs::create_dir_all(root.join("scripts")).expect("script directory");
        fs::write(
            root.join("config/make.cfg.in"),
            concat!(
                "AROSDIR := $(TARGETDIR)/SYS\n",
                "AROS_DIR_DEVELOPER := Developer\n",
                "AROS_DEVELOPER := $(AROSDIR)/$(AROS_DIR_DEVELOPER)\n",
                "AROS_DIR_LIB := lib\n",
                "AROS_LIB := $(AROS_DEVELOPER)/$(AROS_DIR_LIB)\n",
                // The direct collector receives bind_native_target_tool_roles;
                // the parser entry point loads DirVars itself.
                "NATIVE_TARGET_CC := ${CMAKE_C_COMPILER}\n",
            ),
        )
        .expect("write simple Make configuration");

        let checked =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/compile-multi-contract");
        fs::copy(
            checked.join("config/make.tmpl"),
            root.join("config/make.tmpl"),
        )
        .expect("copy checked Make template");
        fs::copy(checked.join("scripts/mkdep"), root.join("scripts/mkdep"))
            .expect("copy checked mkdep script");
        fs::copy(
            checked.join("config/make.tail"),
            root.join("config/make.tail"),
        )
        .expect("copy checked common make tail");
        fs::copy(
            checked.join("tools/genmodule/Makefile.deps"),
            root.join("tools/genmodule/Makefile.deps"),
        )
        .expect("copy checked common generator dependencies");

        for basename in ["unit", "other", "sub/unit", "setmem_avx", "setmem_sse"] {
            let source = recipe_dir.join(format!("{basename}.c"));
            fs::create_dir_all(source.parent().expect("source parent"))
                .expect("source parent directory");
            fs::write(source, "int compile_multi_fixture;\n").expect("C source fixture");
        }
        Self { temporary, root }
    }

    fn dirs(&self) -> DirVars {
        let mut dirs = DirVars::load(&self.root);
        dirs.bind_native_target_tool_roles();
        dirs
    }

    fn write_recipe(&self, source: &str) {
        fs::write(self.root.join(RECIPE), source).expect("write mmakefile source");
    }

    fn collect(
        &self,
        source: &str,
    ) -> (
        Vec<super::LiteralObjectGroupDecl>,
        Vec<super::LiteralObjectRejection>,
    ) {
        self.write_recipe(source);
        let dirs = self.dirs();
        collect(
            source,
            Path::new(RECIPE),
            &self.root,
            &dirs,
            Some(&TargetContext::default()),
        )
    }

    fn collect_with_target(
        &self,
        source: &str,
        target: &TargetContext,
    ) -> (
        Vec<super::LiteralObjectGroupDecl>,
        Vec<super::LiteralObjectRejection>,
    ) {
        self.write_recipe(source);
        let dirs = self.dirs();
        collect(source, Path::new(RECIPE), &self.root, &dirs, Some(target))
    }
}

fn valid_source() -> String {
    format!(
        concat!(
            "TARGET_CC := $(NATIVE_TARGET_CC)\n",
            "TARGET_SYSROOT := --sysroot=$(AROS_DEVELOPER)\n",
            "CFLAGS_IQUOTE := -iquote\n",
            "CFLAGS_IQUOTE_END :=\n",
            "MKDEPEND := $(SRCDIR)/scripts/mkdep\n",
            "CFLAGS := -O2 -g -Wall -march=armv7-a -DC_ONLY=1\n",
            "DFLAGS := -O3 -g -Wall -march=dep-order -DDEP_ONLY=1\n",
            "SAFETY_CFLAGS := -fstack-protector-strong -DSAFETY_ONLY=1\n",
            "CPPFLAGS := -DCPP_ONLY=1\n",
            "unit_ns_MC_EXTRA_CPPFLAGS := -DEXTRA_ONLY=1\n",
            "{CALL}\n",
            ".PHONY: {OWNER}\n",
            "{OWNER}: $(GENDIR)/objects/unit.o $(GENDIR)/objects/other.o\n",
            "%include_deps depstargets={OWNER} deps=\"$(GENDIR)/objects/unit.d $(GENDIR)/objects/other.d\"\n",
        ),
        CALL = CALL,
        OWNER = OWNER,
    )
}

fn assert_rejected(source: &str, expected_reason: &str) {
    let fixture = Fixture::new();
    let (groups, rejections) = fixture.collect(source);
    assert!(groups.is_empty(), "unexpected groups: {groups:#?}");
    assert!(
        rejections
            .iter()
            .any(|rejection| rejection.reason.contains(expected_reason)),
        "expected rejection containing {expected_reason:?}; got {rejections:#?}"
    );
}

fn avx_neighbor_source(owner: &str, namespace: &str, arch_files: &str) -> String {
    let source = valid_source()
        .replace(
            "CFLAGS := -O2 -g -Wall -march=armv7-a -DC_ONLY=1",
            "CFLAGS = $(ISA_FLAGS) -O2 -g -Wall -DC_ONLY=1",
        )
        .replace(CALL, "__COMPILE_MULTI_CALL__")
        .replace(
            "unit_ns_MC_EXTRA_CPPFLAGS",
            &format!("{namespace}_MC_EXTRA_CPPFLAGS"),
        )
        .replace(
            "object-owner: $(GENDIR)/objects/unit.o $(GENDIR)/objects/other.o",
            "__PHYSICAL_OWNER_RULE__",
        )
        .replace(
            "%include_deps depstargets=object-owner deps=\"$(GENDIR)/objects/unit.d $(GENDIR)/objects/other.d\"",
            "__INCLUDE_DEPS__",
        )
        .replace(".PHONY: object-owner", &format!(".PHONY: {owner}"));
    let call = CALL
        .replace("unit_ns", namespace)
        .replace("unit other", "setmem_avx")
        .replace("$(GENDIR)/objects", "$(GENDIR_UTILITY_ARCH)");
    let adjacent = format!(
        concat!(
            "FILES := {arch_files}\n",
            "%build_archspecific mainmmake=kernel-utility modname=utility maindir=rom/utility arch=pc files=$(FILES)\n",
            "ISA_FLAGS += -mavx\n",
            "GENDIR_UTILITY_ARCH := $(GENDIR)/rom/utility/utility/arch\n",
            "AVX_FILES := setmem_avx\n",
            "AVX_OBJS := $(addprefix $(GENDIR_UTILITY_ARCH)/,$(addsuffix .o,$(AVX_FILES)))\n",
            "AVX_DEPS := $(addprefix $(GENDIR_UTILITY_ARCH)/,$(addsuffix .d,$(AVX_FILES)))\n",
        ),
        arch_files = arch_files,
    );
    source
        .replace("__COMPILE_MULTI_CALL__", &format!("{adjacent}{call}"))
        .replace("__PHYSICAL_OWNER_RULE__", &format!("{owner}: $(AVX_OBJS)"))
        .replace(
            "__INCLUDE_DEPS__",
            &format!("%include_deps depstargets={owner} deps=\"$(AVX_DEPS)\"\n%common"),
        )
}

#[test]
fn refuses_oversized_scopes_before_repeated_macro_context_work() {
    let dirs = Fixture::new().dirs();
    assert!(
        super::flags(&"-DVALUE=".repeat(8193), &dirs, Path::new("arch/example"))
            .unwrap_err()
            .contains("flag vector exceeds its byte bound")
    );
    assert_rejected(
        &format!("{}{}", "#".repeat(super::MAX_BYTES), valid_source()),
        "source snapshot exceeds its byte bound",
    );
    assert_rejected(
        &format!(
            "{}{}",
            format!("{CALL}\n").repeat(super::MAX_INVOCATIONS),
            valid_source()
        ),
        "invocation set exceeds its work bound",
    );
    let large = CALL.replace(
        "unit other",
        &std::iter::repeat_n("unit", super::MAX_OBJECTS)
            .collect::<Vec<_>>()
            .join(" "),
    );
    let source = valid_source().replace(
        CALL,
        &format!("{large}\n{}", CALL.replace("unit_ns", "other_ns")),
    );
    assert_rejected(&source, "object set exceeds its shared work bound");
}

#[test]
fn rejects_a_source_hidden_by_the_verified_vpath_search_order() {
    let fixture = Fixture::new();
    for source in ["z/foo.c", "a/bar.c", "a/foo.c"] {
        let path = fixture.root.join("arch/example").join(source);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "int source_lookup_fixture;\n").unwrap();
    }
    let source = valid_source()
        .replace("unit other", "z/foo a/bar")
        .replace("objects/unit.", "objects/foo.")
        .replace("objects/other.", "objects/bar.");
    let (groups, rejected) = fixture.collect(&source);
    assert!(groups.is_empty());
    assert!(
        rejected.iter().any(|rejection| rejection.reason.contains(
            "vpath selects arch/example/a/foo.c instead of declared arch/example/z/foo.c"
        )),
        "{rejected:#?}"
    );
    // The same valid declaration becomes admissible without the shadowing
    // source; neither compiler flags nor aggregate requirements are relaxed.
    fs::remove_file(fixture.root.join("arch/example/a/foo.c")).unwrap();
    let (groups, rejected) = fixture.collect(&source);
    assert!(rejected.is_empty(), "{rejected:#?}");
    assert_eq!(
        groups[0].objects[0].source,
        "${AROS_SOURCE_DIR}/arch/example/z/foo.c"
    );
}

#[test]
fn rejects_make_environment_mutations_not_represented_by_the_compiler_contract() {
    for prefix in [
        ".EXPORT_ALL_VARIABLES:\n",
        "export\n",
        "export CPATH := $(SRCDIR)/alternate\n",
        "unexport CPATH\n",
    ] {
        assert_rejected(&format!("{prefix}{}", valid_source()), "opaque controls");
    }
    assert_rejected(
        &format!("CPATH := $(SRCDIR)/alternate\n{}", valid_source()),
        "mutates compiler environment CPATH",
    );
}

#[test]
fn refuses_adjacent_macro_effects_instead_of_borrowing_the_visible_flags() {
    let fixture = Fixture::new();
    let template = fixture.root.join("config/make.tmpl");
    let original = fs::read_to_string(&template).unwrap();
    fs::write(
        &template,
        format!("{original}\n%define hidden_context\nCFLAGS := -DHIDDEN_CONTEXT=1\n%end\n"),
    )
    .unwrap();
    let source = format!("%hidden_context\n{}", valid_source());
    let (groups, rejected) = fixture.collect(&source);
    assert!(groups.is_empty());
    assert!(
        rejected
            .iter()
            .any(|rejection| rejection.reason.contains("unproven adjacent GenMF macro")),
        "{rejected:#?}"
    );
}

#[test]
fn refuses_raw_inline_genmf_calls_in_prefix_comments_recipes_and_false_branches() {
    for prefix in [
        "prefix %rule_compile_multi mmake=shadow basenames=unit targetdir=shadow\n",
        "TEXT := literal # %rule_compile_multi mmake=shadow basenames=unit targetdir=shadow\n",
        "unrelated:\n\t%rule_compile_multi mmake=shadow basenames=unit targetdir=shadow\n",
        "ifeq (no,yes)\nprefix %rule_compile_multi mmake=shadow basenames=unit targetdir=shadow\nendif\n",
    ] {
        assert_rejected(
            &format!("{prefix}{}", valid_source()),
            "unproven inline GenMF macro",
        );
    }
    let source = format!(
        "# %rule_compile_multi is a real column-zero GenMF comment\n{}",
        valid_source()
    );
    let (groups, rejected) = Fixture::new().collect(&source);
    assert!(rejected.is_empty(), "{rejected:#?}");
    assert_eq!(groups.len(), 1);
}

#[test]
fn orders_source_root_aliases_like_expanded_make_paths_not_cmake_symbols() {
    let fixture = Fixture::new();
    for source in [
        "z/foo.c",
        "arch/example/.hidden/bar.c",
        "arch/example/.hidden/foo.c",
    ] {
        let path = fixture.root.join(source);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "int source_alias_lookup_fixture;\n").unwrap();
    }
    let source = valid_source()
        .replace("unit other", "$(SRCDIR)/z/foo .hidden/bar")
        .replace("objects/unit.", "objects/foo.")
        .replace("objects/other.", "objects/bar.");
    let (groups, rejected) = fixture.collect(&source);
    assert!(groups.is_empty());
    assert!(
        rejected.iter().any(|rejection| rejection
            .reason
            .contains("vpath selects arch/example/.hidden/foo.c instead of declared z/foo.c")),
        "{rejected:#?}"
    );
    fs::remove_file(fixture.root.join("arch/example/.hidden/foo.c")).unwrap();
    let (groups, rejected) = fixture.collect(&source);
    assert!(rejected.is_empty(), "{rejected:#?}");
    assert_eq!(groups[0].objects[0].source, "${AROS_SOURCE_DIR}/z/foo.c");
}

#[test]
fn collects_complete_physical_owner_and_ordered_compile_and_dependency_argv() {
    let fixture = Fixture::new();
    let source = valid_source();
    let owner_line = source
        .lines()
        .position(|line| line.starts_with("object-owner:"))
        .expect("physical aggregate owner")
        + 1;
    let (groups, rejections) = fixture.collect(&source);

    assert!(rejections.is_empty(), "{rejections:#?}");
    let [group] = groups.as_slice() else {
        panic!("expected one compile-multi group, got {groups:#?}");
    };
    assert_eq!(group.owner, OWNER);
    assert_eq!(group.file, RECIPE);
    assert_eq!(group.line, owner_line);
    assert_eq!(
        group
            .objects
            .iter()
            .map(|object| object.output.as_str())
            .collect::<Vec<_>>(),
        [
            "${AROS_BUILD_DIR}/gen/objects/unit.o",
            "${AROS_BUILD_DIR}/gen/objects/other.o"
        ]
    );

    let [unit, other] = group.objects.as_slice() else {
        panic!("expected both objects, got {:#?}", group.objects);
    };
    assert_eq!(unit.source, "${AROS_SOURCE_DIR}/arch/example/unit.c");
    assert_eq!(other.source, "${AROS_SOURCE_DIR}/arch/example/other.c");
    assert_eq!(
        unit.arguments,
        [
            "--sysroot=${AROS_BUILD_DIR}/SYS/Developer",
            "-iquote",
            "${AROS_SOURCE_DIR}/arch/example",
            "-iquote",
            "${AROS_BUILD_DIR}/arch/example",
            "-iquote",
            "${AROS_SOURCE_DIR}/arch/example",
            "-iquote",
            "${AROS_BUILD_DIR}/arch/example",
            "-O2",
            "-g",
            "-Wall",
            "-march=armv7-a",
            "-DC_ONLY=1",
            "-fstack-protector-strong",
            "-DSAFETY_ONLY=1",
            "-DCPP_ONLY=1",
            "-DEXTRA_ONLY=1",
            "-D__SRCFILENAME__=\"arch/example/unit.c\"",
        ]
        .map(str::to_owned)
    );
    let dependency = unit.dependency.as_ref().expect("per-object depfile");
    assert_eq!(dependency.output, "${AROS_BUILD_DIR}/gen/objects/unit.d");
    assert_eq!(
        dependency.arguments,
        [
            "--sysroot=${AROS_BUILD_DIR}/SYS/Developer",
            "-march=dep-order",
            "-DDEP_ONLY=1",
            "-DCPP_ONLY=1",
            "-DEXTRA_ONLY=1",
            "-I${AROS_BUILD_DIR}/arch/example",
            "-I${AROS_SOURCE_DIR}/arch/example",
        ]
        .map(str::to_owned)
    );
}

#[test]
fn admits_the_same_fixture_through_the_parser_pipeline_without_legacy_owner_rejections() {
    let fixture = Fixture::new();
    fs::write(
        fixture.root.join("config/aros.cfg"),
        "# replaced by the selected source binding\n",
    )
    .expect("write include endpoint");
    fs::write(
        fixture.root.join("config/native.mk"),
        "BOUND_NATIVE_VALUE := selected\n",
    )
    .expect("write bound native configuration");
    let source = format!("include $(SRCDIR)/config/aros.cfg\n{}", valid_source());
    fixture.write_recipe(&source);
    let target = TargetContext {
        make_include_bindings: std::collections::BTreeMap::from([(
            "config/aros.cfg".into(),
            "config/native.mk".into(),
        )]),
        ..TargetContext::default()
    };

    let parsed = parse_mmakefile_with_context(&fixture.root.join(RECIPE), &fixture.root, &target)
        .expect("parse source fixture");
    let [group] = parsed.literal_object_groups.as_slice() else {
        panic!(
            "expected exactly the compile-multi group: {:#?}",
            parsed.literal_object_groups
        );
    };
    assert_eq!(group.owner, OWNER);
    assert_eq!(group.file, RECIPE);
    assert_eq!(
        group
            .objects
            .iter()
            .map(|object| object.output.as_str())
            .collect::<Vec<_>>(),
        [
            "${AROS_BUILD_DIR}/gen/objects/unit.o",
            "${AROS_BUILD_DIR}/gen/objects/other.o"
        ]
    );
    assert!(
        parsed.native_graph_errors.iter().all(|diagnostic| {
            let owner = diagnostic
                .context
                .as_ref()
                .and_then(|context| context.target.as_deref());
            !(owner == Some(OWNER)
                && (diagnostic.message.contains("SDK object producer")
                    || diagnostic.message.contains("literal object producer")))
        }),
        "legacy owner diagnostic duplicated compile-multi admission: {:#?}",
        parsed.native_graph_errors
    );
}

#[test]
fn reports_rejection_at_the_physical_invocation_line_after_a_bound_include() {
    let fixture = Fixture::new();
    fs::write(fixture.root.join("config/aros.cfg"), "# original include\n")
        .expect("write include endpoint");
    fs::write(
        fixture.root.join("config/native.mk"),
        "BOUND_ONE := value\nBOUND_TWO := value\nBOUND_THREE := value\n",
    )
    .expect("write bound native configuration");
    let source = format!(
        "include $(SRCDIR)/config/aros.cfg\n{}",
        valid_source().replace("compiler=target", "compiler=host")
    );
    let physical_line = source
        .lines()
        .position(|line| line.contains("%rule_compile_multi"))
        .expect("physical invocation")
        + 1;
    let target = TargetContext {
        make_include_bindings: std::collections::BTreeMap::from([(
            "config/aros.cfg".into(),
            "config/native.mk".into(),
        )]),
        ..TargetContext::default()
    };

    let (groups, rejections) = fixture.collect_with_target(&source, &target);
    assert!(groups.is_empty());
    let [rejection] = rejections.as_slice() else {
        panic!("expected one rejection, got {rejections:#?}");
    };
    assert_eq!(rejection.file, RECIPE);
    assert_eq!(rejection.line, physical_line);
    assert!(
        rejection.reason.contains("target compiler"),
        "{rejection:#?}"
    );
}

#[test]
fn rejects_missing_or_late_required_source_role_bindings() {
    let source = valid_source();
    let missing = source.replace("MKDEPEND := $(SRCDIR)/scripts/mkdep\n", "");
    assert_rejected(
        &missing,
        "compile-multi needs one preceding source binding for MKDEPEND",
    );

    let late = source.replace("MKDEPEND := $(SRCDIR)/scripts/mkdep\n", "");
    let late = late.replace(
        &format!("{CALL}\n"),
        &format!("{CALL}\nMKDEPEND := $(SRCDIR)/scripts/mkdep\n"),
    );
    assert_rejected(
        &late,
        "compile-multi needs one preceding source binding for MKDEPEND",
    );
}

#[test]
fn requires_an_unconditional_phony_owner_and_the_complete_ordered_object_list() {
    let source = valid_source();
    assert_rejected(
        &source.replace(".PHONY: object-owner", ".PHONY: some-other-owner"),
        "compile-multi requires one explicit physical phony owner",
    );
    assert_rejected(
        &source.replace(
            "$(GENDIR)/objects/unit.o $(GENDIR)/objects/other.o",
            "$(GENDIR)/objects/other.o $(GENDIR)/objects/unit.o",
        ),
        "compile-multi owner does not name the complete ordered object list",
    );
    assert_rejected(
        &source.replace(
            "$(GENDIR)/objects/unit.o $(GENDIR)/objects/other.o",
            "$(GENDIR)/objects/unit.o",
        ),
        "compile-multi owner does not name the complete ordered object list",
    );
}

#[test]
fn requires_the_complete_source_depfile_list_and_rejects_conditional_controls() {
    let source = valid_source();
    assert_rejected(
        &source.replace(
            "$(GENDIR)/objects/unit.d $(GENDIR)/objects/other.d",
            "$(GENDIR)/objects/unit.d",
        ),
        "include-deps does not name the complete source depfile list",
    );

    let conditional = source.replace(
        CALL,
        &format!("ifeq ($(UNKNOWN_CONTROL),yes)\n{CALL}\nendif"),
    );
    assert_rejected(
        &conditional,
        "compile-multi invocation has unresolved Make control",
    );

    let opaque = source.replace("TARGET_CC :=", "define HIDDEN_CONTROL\nendef\nTARGET_CC :=");
    assert_rejected(
        &opaque,
        "compile-multi scope has opaque controls or template/compiler mutations",
    );
}

#[test]
fn rejects_changed_trusted_template_and_mkdep_script() {
    let fixture = Fixture::new();
    let source = valid_source();
    fixture.write_recipe(&source);
    let template = fixture.root.join("config/make.tmpl");
    let original_template = fs::read_to_string(&template).expect("read template");
    let changed_template =
        original_template.replacen("compiler=target usetree=no", "compiler=host usetree=no", 1);
    assert_ne!(
        changed_template, original_template,
        "counterprobe must change the verified macro"
    );
    fs::write(&template, changed_template).expect("mutate trusted template");
    let dirs = fixture.dirs();
    let (groups, rejections) = collect(
        &source,
        Path::new(RECIPE),
        &fixture.root,
        &dirs,
        Some(&TargetContext::default()),
    );
    assert!(groups.is_empty());
    assert!(
        rejections.iter().any(|rejection| {
            rejection
                .reason
                .contains("rule_compile_multi does not match the trusted source contract")
        }),
        "{rejections:#?}"
    );

    let fixture = Fixture::new();
    let source = valid_source();
    fixture.write_recipe(&source);
    let script = fixture.root.join("scripts/mkdep");
    let original_script = fs::read_to_string(&script).expect("read mkdep script");
    fs::write(&script, format!("{original_script}\n# changed\n")).expect("mutate mkdep script");
    let dirs = fixture.dirs();
    let (groups, rejections) = collect(
        &source,
        Path::new(RECIPE),
        &fixture.root,
        &dirs,
        Some(&TargetContext::default()),
    );
    assert!(groups.is_empty());
    assert!(
        rejections.iter().any(|rejection| {
            rejection
                .reason
                .contains("source mkdep script does not match its trusted raw hash")
        }),
        "{rejections:#?}"
    );
}

#[test]
fn rejects_missing_source_files() {
    // `collect` consumes the parser's already-read recipe snapshot. This
    // collector checks independently opened C inputs, while recipe snapshot
    // authenticity belongs to the owning parser/contract boundary.
    let fixture = Fixture::new();
    let source = valid_source();
    fs::remove_file(fixture.root.join("arch/example/other.c")).expect("remove C input");
    assert_rejected_with_fixture(
        &fixture,
        &source,
        "compile-multi source arch/example/other.c is unavailable or unsafe",
    );
}

fn assert_rejected_with_fixture(fixture: &Fixture, source: &str, expected_reason: &str) {
    let (groups, rejections) = fixture.collect(source);
    assert!(groups.is_empty(), "unexpected groups: {groups:#?}");
    assert!(
        rejections
            .iter()
            .any(|rejection| rejection.reason.contains(expected_reason)),
        "expected rejection containing {expected_reason:?}; got {rejections:#?}"
    );
}

#[cfg(unix)]
#[test]
fn rejects_symlinked_source_and_flattened_basename_collisions() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let outside = fixture.temporary.path().join("outside.c");
    fs::write(&outside, "int outside;\n").expect("write external C input");
    let input = fixture.root.join("arch/example/unit.c");
    fs::remove_file(&input).expect("remove original C input");
    symlink(&outside, &input).expect("symlink source input");
    assert_rejected_with_fixture(
        &fixture,
        &valid_source(),
        "compile-multi source arch/example/unit.c is unavailable or unsafe",
    );

    let fixture = Fixture::new();
    let source = valid_source().replace("basenames=\"unit other\"", "basenames=\"unit sub/unit\"");
    assert_rejected_with_fixture(
        &fixture,
        &source,
        "compile-multi flattened basenames collide",
    );
}

#[test]
fn rejects_unsupported_compiler_modes_source_directories_and_paths() {
    let source = valid_source();
    assert_rejected(
        &source.replace("compiler=target", "compiler=host"),
        "compile-multi currently requires target compiler",
    );
    assert_rejected(
        &source.replace("usetree=no", "usetree=yes"),
        "compile-multi currently requires target compiler, usetree=no",
    );
    assert_rejected(
        &source.replace("srcdir=\"\"", "srcdir=\"arch/example\""),
        "compile-multi currently requires target compiler, usetree=no and implicit source directory",
    );
    assert_rejected(
        &source.replace(
            "targetdir=\"$(GENDIR)/objects\"",
            "targetdir=\"/tmp/objects\"",
        ),
        "compile-multi path must be below ${AROS_BUILD_DIR}/gen",
    );
    let escaping_basename =
        source.replace("basenames=\"unit other\"", "basenames=\"../unit other\"");
    assert_rejected(
        &escaping_basename,
        "compile-multi path is not closed and source-relative",
    );
}

#[test]
fn rejects_duplicate_namespaces_additional_owner_recipes_and_target_specific_flags() {
    let source = valid_source();
    let duplicate_same_namespace =
        source.replace(&format!("{CALL}\n"), &format!("{CALL}\n{CALL}\n"));
    let fixture = Fixture::new();
    let (groups, rejections) = fixture.collect(&duplicate_same_namespace);
    assert!(groups.is_empty(), "{groups:#?}");
    assert_eq!(rejections.len(), 2, "{rejections:#?}");
    assert!(
        rejections.iter().all(|rejection| {
            rejection
                .reason
                .contains("compile-multi namespace has a competing or unresolved declaration")
        }),
        "{rejections:#?}"
    );

    let competing = source.replace(
        &format!("{CALL}\n"),
        &format!("{CALL}\n{}\n", CALL.replace("unit_ns", "other_ns")),
    );
    let fixture = Fixture::new();
    let (groups, rejections) = fixture.collect(&competing);
    assert!(groups.is_empty(), "{groups:#?}");
    assert!(
        rejections.iter().any(|rejection| {
            rejection
                .reason
                .contains("compile-multi outputs have competing declarations")
        }),
        "{rejections:#?}"
    );

    assert_rejected(
        &source.replace(
            "object-owner: $(GENDIR)/objects/unit.o $(GENDIR)/objects/other.o",
            "object-owner: $(GENDIR)/objects/unit.o $(GENDIR)/objects/other.o\n\t@echo alternate owner recipe",
        ),
        "compile-multi owner has a physical recipe",
    );
    assert_rejected(
        &source.replace(
            "CFLAGS := -O2",
            "unit_ns_CFLAGS := -DOVERRIDE=1\nCFLAGS := -O2",
        ),
        "compile-multi scope mutates template variable unit_ns_CFLAGS",
    );
    assert_rejected(
        &source.replace(
            "CFLAGS := -O2",
            "unit_ns_MC_TARGETS := $(GENDIR)/unreviewed.o\nCFLAGS := -O2",
        ),
        "compile-multi scope mutates template variable unit_ns_MC_TARGETS",
    );
    assert_rejected(
        &source.replace(
            ".PHONY: object-owner\n",
            ".PHONY: object-owner\nobject-owner: CFLAGS := -DOVERRIDE=1\n",
        ),
        "compile-multi scope has inherited target-specific assignments",
    );
}

#[test]
fn accepts_the_canonical_avx_neighbor_with_disjoint_arch_outputs() {
    let owner = "kernel-utility-pc-avx";
    let fixture = Fixture::new();
    let source = avx_neighbor_source(owner, owner, "setmem_sse");
    let target = TargetContext {
        make_variables: [("TARGET".to_owned(), owner.to_owned())].into(),
        ..TargetContext::default()
    };
    let (groups, rejected) = fixture.collect_with_target(&source, &target);
    assert!(rejected.is_empty(), "{rejected:#?}");
    assert_eq!(groups.len(), 1, "{groups:#?}");
    assert_eq!(groups[0].owner, owner);
    assert!(
        groups[0].objects[0]
            .arguments
            .iter()
            .any(|argument| argument == "-mavx"),
        "AVX flags were lost: {:#?}",
        groups[0].objects[0].arguments
    );
}

#[test]
fn standalone_compile_multi_does_not_require_unrelated_neighbor_inputs() {
    let fixture = Fixture::new();
    let template = fixture.root.join("config/make.tmpl");
    let original = fs::read_to_string(&template).unwrap();
    fs::write(
        &template,
        original.replace(
            "BD_OBJDIR$(BDID)  := $(BD_OBJROOT$(BDID))/arch",
            "BD_OBJDIR$(BDID)  := $(BD_OBJROOT$(BDID))/changed",
        ),
    )
    .unwrap();
    fs::write(fixture.root.join("config/make.tail"), "changed\n").unwrap();

    let (groups, rejected) = fixture.collect(&valid_source());
    assert!(rejected.is_empty(), "{rejected:#?}");
    assert_eq!(groups.len(), 1, "{groups:#?}");
}

#[test]
fn rejects_changed_arch_helpers_and_overlapping_or_active_neighbor_contexts() {
    let owner = "kernel-utility-pc-avx";
    let source = avx_neighbor_source(owner, owner, "setmem_sse");
    let target = TargetContext {
        make_variables: [("TARGET".to_owned(), owner.to_owned())].into(),
        ..TargetContext::default()
    };

    let fixture = Fixture::new();
    let template = fixture.root.join("config/make.tmpl");
    let original = fs::read_to_string(&template).unwrap();
    fs::write(
        &template,
        original.replace(
            "BD_OBJDIR$(BDID)  := $(BD_OBJROOT$(BDID))/arch",
            "BD_OBJDIR$(BDID)  := $(BD_OBJROOT$(BDID))/changed",
        ),
    )
    .unwrap();
    assert_rejected_with_fixture(
        &fixture,
        &source,
        "build_archspecific does not match the trusted source contract",
    );

    let fixture = Fixture::new();
    fs::write(fixture.root.join("config/make.tail"), "changed\n").unwrap();
    let (groups, rejected) = fixture.collect_with_target(&source, &target);
    assert!(groups.is_empty(), "{groups:#?}");
    assert!(
        rejected.iter().any(|rejection| rejection
            .reason
            .contains("common make.tail does not match its trusted raw hash")),
        "{rejected:#?}"
    );

    let fixture = Fixture::new();
    let colliding = avx_neighbor_source(owner, owner, "setmem_avx");
    let (groups, rejected) = fixture.collect_with_target(&colliding, &target);
    assert!(groups.is_empty(), "{groups:#?}");
    assert!(
        rejected.iter().any(|rejection| rejection
            .reason
            .contains("build_archspecific outputs overlap")),
        "{rejected:#?}"
    );

    let arch_owner = "kernel-utility-pc";
    let fixture = Fixture::new();
    let active_selector = avx_neighbor_source(arch_owner, arch_owner, "setmem_sse");
    let target = TargetContext {
        make_variables: [("TARGET".to_owned(), arch_owner.to_owned())].into(),
        ..TargetContext::default()
    };
    let (groups, rejected) = fixture.collect_with_target(&active_selector, &target);
    assert!(groups.is_empty(), "{groups:#?}");
    assert!(
        rejected.iter().any(|rejection| rejection
            .reason
            .contains("owner activates the build_archspecific target selector")),
        "{rejected:#?}"
    );

    let fixture = Fixture::new();
    let reserved_namespace = avx_neighbor_source(owner, "TMP", "setmem_sse");
    let target = TargetContext {
        make_variables: [("TARGET".to_owned(), owner.to_owned())].into(),
        ..TargetContext::default()
    };
    let (groups, rejected) = fixture.collect_with_target(&reserved_namespace, &target);
    assert!(groups.is_empty(), "{groups:#?}");
    assert!(
        rejected.iter().any(|rejection| rejection
            .reason
            .contains("namespace overlaps verified common/build variables at TMP_CFLAGS")),
        "{rejected:#?}"
    );

    let fixture = Fixture::new();
    let reserved_bd_namespace = avx_neighbor_source(owner, "BD", "setmem_sse");
    let target = TargetContext {
        make_variables: [("TARGET".to_owned(), owner.to_owned())].into(),
        ..TargetContext::default()
    };
    let (groups, rejected) = fixture.collect_with_target(&reserved_bd_namespace, &target);
    assert!(groups.is_empty(), "{groups:#?}");
    assert!(
        rejected.iter().any(|rejection| rejection
            .reason
            .contains("namespace overlaps verified common/build namespace BD")),
        "{rejected:#?}"
    );

    let fixture = Fixture::new();
    let drifting = source.replace(
        "FILES := setmem_sse",
        "TARGET := kernel-utility-pc\nFILES := setmem_sse",
    );
    let target = TargetContext {
        make_variables: [("TARGET".to_owned(), owner.to_owned())].into(),
        ..TargetContext::default()
    };
    let (groups, rejected) = fixture.collect_with_target(&drifting, &target);
    assert!(groups.is_empty(), "{groups:#?}");
    assert!(
        rejected.iter().any(|rejection| rejection
            .reason
            .contains("source TARGET binding differs from the physical compile-multi owner")),
        "{rejected:#?}"
    );
}

#[cfg(unix)]
#[test]
fn refuses_symlinked_common_make_tail_even_when_target_bytes_match() {
    use std::os::unix::fs::symlink;

    let owner = "kernel-utility-pc-avx";
    let fixture = Fixture::new();
    let source = avx_neighbor_source(owner, owner, "setmem_sse");
    let target = TargetContext {
        make_variables: [("TARGET".to_owned(), owner.to_owned())].into(),
        ..TargetContext::default()
    };
    let make_tail = fixture.root.join("config/make.tail");
    let copied = fixture.root.join("make-tail-copy");
    fs::copy(&make_tail, &copied).unwrap();
    fs::remove_file(&make_tail).unwrap();
    symlink(&copied, &make_tail).unwrap();

    let (groups, rejected) = fixture.collect_with_target(&source, &target);
    assert!(groups.is_empty(), "{groups:#?}");
    assert!(
        rejected.iter().any(|rejection| rejection
            .reason
            .contains("common make.tail is unavailable or unsafe")),
        "{rejected:#?}"
    );
}

#[test]
fn missing_dependency_declaration_remains_visible_after_an_unsafe_include() {
    let source = valid_source().split_once(".PHONY:").unwrap().0.replace(
        "CPPFLAGS := -DCPP_ONLY=1",
        "CPPFLAGS := -I$(PORTSDIR)/pkg/include",
    );
    assert_rejected(&source, "missing physical %include_deps");
    assert_rejected(&source, "compile-multi path is not closed");
}

#[test]
#[ignore = "requires a pinned native SDK contract and the matching AROS source"]
fn fetched_batch_binds_real_headers_and_dependency_owner() {
    let root = crate::testing::root();
    let target = crate::testing::GuitionContract::Sdk.context(&root);
    let mut dirs = DirVars::load(&root);
    dirs.bind_native_target_tool_roles();
    let recipe = Path::new("workbench/libs/libssh/mmakefile.src");
    let source = fs::read_to_string(root.join(recipe)).unwrap();
    let (groups, errors) = collect(&source, recipe, &root, &dirs, Some(&target));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].owner, "linklibs-ssh-glue");
    assert_eq!(groups[0].objects.len(), 4);

    for object in &groups[0].objects {
        for args in [
            &object.arguments,
            &object.dependency.as_ref().unwrap().arguments,
        ] {
            for arg in [
                r#"-DMBEDTLS_CONFIG_FILE="mbedtls_aros_config.h""#,
                r#"-DGLOBAL_CLIENT_CONFIG="ENVARC:SSH/ssh_config""#,
                "-I${AROS_PORTS_DIR}/libssh/libssh-0.12.2/include",
            ] {
                assert!(args.iter().any(|a| a == arg), "{args:?}");
            }
        }
    }
    for (from, to, reason) in [
        (
            "#MM linklibs-ssh-glue : libssh-fetch",
            "#MM linklibs-ssh-glue : unrelated",
            "edge",
        ),
        (
            "libssh-genversion workbench-libs-mbedtls",
            "workbench-libs-mbedtls",
            "edge",
        ),
        (
            "-I$(LIBSSH_INCDIR)",
            "-I$(PORTSDIR)/foreign/inc",
            "must be below",
        ),
        (
            "objs=\"$(LIBSSH_GLUE_OBJ)\"",
            "objs=\"other.o\"",
            "object list",
        ),
        (
            "agent auth base64",
            "libssh_threads_aros auth base64",
            "collision",
        ),
        (
            "ENVARC:SSH/ssh_config",
            "ENVARC:SSH/ssh_config;false",
            "safe literal",
        ),
        (
            "%fetch mmake=",
            "%fetch mmake=other\n%fetch mmake=",
            "archive neighbor",
        ),
    ] {
        let changed = source.replacen(from, to, 1);
        assert_ne!(source, changed);
        let (groups, errors) = collect(&changed, recipe, &root, &dirs, Some(&target));
        assert!(
            groups.is_empty() && errors.iter().any(|e| e.reason.contains(reason)),
            "{from}: {errors:?}"
        );
    }
}

#[test]
fn string_definitions_preserve_one_literal_argv_word_in_both_contexts() {
    let source = valid_source().replace(
        "-DCPP_ONLY=1",
        r#"-DHEADER='"api.h"' -DSETTING=\"VOL:dir/file\""#,
    );
    let (groups, errors) = Fixture::new().collect(&source);
    assert!(errors.is_empty(), "{errors:?}");
    for object in &groups[0].objects {
        for args in [
            &object.arguments,
            &object.dependency.as_ref().unwrap().arguments,
        ] {
            assert!(
                args.windows(2)
                    .any(|pair| pair == [r#"-DHEADER="api.h""#, r#"-DSETTING="VOL:dir/file""#])
            );
        }
    }
    for injected in ["api;cmd", "api|cmd", "api`cmd`", "api\\tail", "api\"quote"] {
        assert_rejected(&source.replace("api.h", injected), "safe literal");
    }
}
