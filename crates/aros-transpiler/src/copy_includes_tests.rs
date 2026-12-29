use super::*;
use std::path::PathBuf;

#[test]
fn fetched_header_source_uses_selected_mesa_version() {
    let source = "top_mesa3dgldir := $(PORTSDIR)/mesa/mesa-$(OPT_MESAGL)\n\
top_srcdir := $(top_mesa3dgldir)\n\
%copy_includes mmake=mesa-includes path=GL dir=$(top_srcdir)/include/GL includes=gl.h\n";
    let target = crate::parser::TargetContext {
        mesa_version: Some("26.2.5".to_owned()),
        ..Default::default()
    };
    let scope = crate::make_vars::collect_vars_with_context(source, &target);
    let scan = collect_copy_includes_with_scope(
        source,
        &PathBuf::from("workbench/libs/mesa"),
        std::path::Path::new("."),
        &crate::dirs::DirVars::default(),
        &scope,
        Some(&target),
    );
    assert!(scan.skipped.is_empty());
    assert_eq!(scan.decls.len(), 1);
    assert_eq!(
        scan.decls[0].source_dir,
        "${AROS_PORTS_DIR}/mesa/mesa-26.2.5/include/GL"
    );
}

#[test]
fn wildcard_with_dir_flattens_to_basenames() {
    // rom/hidds/kbd/mmakefile.src
    let src =
        "INCLUDE_FILES := $(call WILDCARD, include/*.h)\n%copy_includes path=hidd dir=include\n";
    let CopyIncludesScan { decls, skipped, .. } =
        collect_copy_includes(src, &PathBuf::from("rom/hidds/kbd"));
    assert!(skipped.is_empty());
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].dest, "hidd");
    assert_eq!(decls[0].source_dir, "rom/hidds/kbd/include");
    assert_eq!(decls[0].patterns, vec!["*.h"]);
    assert!(decls[0].flatten);
}

#[test]
fn explicit_name_without_dir_keeps_relative_path() {
    // workbench/classes/zune/iconimage/mmakefile.src
    let src = "INCLUDE_FILES := iconimage.h\n%copy_includes path=zune\n";
    let CopyIncludesScan { decls, .. } =
        collect_copy_includes(src, &PathBuf::from("workbench/classes/zune/iconimage"));
    assert_eq!(decls[0].dest, "zune");
    assert_eq!(decls[0].source_dir, "workbench/classes/zune/iconimage");
    assert_eq!(decls[0].patterns, vec!["iconimage.h"]);
    assert!(!decls[0].flatten);
}

#[test]
fn explicit_dot_destination_reaches_cmake_as_the_include_root() {
    let src = "INCLUDE_FILES := zlib.h\n%copy_includes mmake=z-includes path=. dir=include\n";
    let CopyIncludesScan { decls, skipped, .. } =
        collect_copy_includes(src, &PathBuf::from("workbench/libs/z"));
    assert!(skipped.is_empty());
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].name, "z-includes");
    assert_eq!(decls[0].dest, ".");
    assert_eq!(decls[0].patterns, ["zlib.h"]);
}

#[test]
fn oop_case_maps_to_sdk_prefix() {
    // rom/oop/mmakefile.src, the header that blocked 49 compilations.
    let src =
        "INCLUDE_FILES := $(call WILDCARD, include/*.h)\n%copy_includes path=oop dir=include\n";
    let CopyIncludesScan { decls, .. } = collect_copy_includes(src, &PathBuf::from("rom/oop"));
    assert_eq!(decls[0].dest, "oop");
    assert_eq!(decls[0].source_dir, "rom/oop/include");
}

#[test]
fn expands_character_classes_for_cmake_glob() {
    let src = "INCLUDE_FILES := $(call WILDCARD, *.[hi] aros/*.[hi])\n%copy_includes path=x\n";
    let CopyIncludesScan { decls, .. } = collect_copy_includes(src, &PathBuf::from("d"));
    let p = &decls[0].patterns;
    assert!(p.contains(&"*.h".to_owned()));
    assert!(p.contains(&"*.i".to_owned()));
    assert!(p.contains(&"aros/*.h".to_owned()));
    assert!(p.contains(&"aros/*.i".to_owned()));
}

#[test]
fn inline_include_list_is_honoured() {
    let src = "%copy_includes path=libraries includes=\"speechcore.h aros_resource.h\"\n";
    let CopyIncludesScan { decls, .. } = collect_copy_includes(src, &PathBuf::from("d"));
    assert_eq!(decls[0].patterns, vec!["speechcore.h", "aros_resource.h"]);
}

#[test]
fn unresolvable_third_party_dir_is_skipped_not_guessed() {
    let src = "INCLUDE_FILES := $(call WILDCARD, *.h)\n%copy_includes path=freetype dir=$(FT2SRCDIR)/include\n";
    let CopyIncludesScan { decls, skipped, .. } = collect_copy_includes(src, &PathBuf::from("d"));
    assert!(decls.is_empty());
    assert_eq!(skipped.len(), 1);
    assert!(skipped[0].contains("FT2SRCDIR"));
}

#[test]
fn unresolvable_include_list_is_skipped() {
    let src = "%copy_includes path=x dir=include\n";
    let CopyIncludesScan { decls, skipped, .. } = collect_copy_includes(src, &PathBuf::from("d"));
    assert!(
        decls.is_empty(),
        "no INCLUDE_FILES defined, nothing to copy"
    );
    assert_eq!(skipped.len(), 1);
}

#[test]
fn parent_relative_dir_resolves() {
    let src = "INCLUDE_FILES := ../include/mui/BetterString_mcc.h\n%copy_includes path=mui dir=../include/mui\n";
    let CopyIncludesScan { decls, .. } =
        collect_copy_includes(src, &PathBuf::from("workbench/classes/zune/betterstring"));
    assert_eq!(decls[0].source_dir, "workbench/classes/zune/include/mui");
    assert_eq!(decls[0].patterns, vec!["BetterString_mcc.h"]);
}

#[test]
fn reassigned_include_files_uses_value_in_force_at_the_directive() {
    // arch/all-native/acpica/mmakefile.src reassigns INCLUDE_FILES between
    // the two directives; Make resolves each against the current value.
    let src = "\
INCLUDE_FILES := $(call WILDCARD, include/*.h)
%copy_includes path=libraries dir=include
INCLUDE_FILES = $(call WILDCARD, $(ACPICA_INCLUDES)/*.h)
%copy_includes mmake=acpica-includes-copy path=acpica dir=$(ACPICA_INCLUDES)
";
    let CopyIncludesScan { decls, skipped, .. } =
        collect_copy_includes(src, &PathBuf::from("arch/all-native/acpica"));
    // The first directive must resolve; the second is out-of-tree.
    assert_eq!(decls.len(), 1, "decls: {decls:?}");
    assert_eq!(decls[0].dest, "libraries");
    assert_eq!(decls[0].source_dir, "arch/all-native/acpica/include");
    assert_eq!(decls[0].patterns, vec!["*.h"]);
    assert_eq!(skipped.len(), 1);
}

#[test]
fn nested_parens_in_wildcard_do_not_truncate_the_glob() {
    // `$(call WILDCARD, $(X)/*.h)` must not be cut at the inner ")".
    let src = "INCLUDE_FILES := $(call WILDCARD, $(SOMEDIR)/*.h)\n%copy_includes path=x\n";
    let CopyIncludesScan { decls, skipped, .. } = collect_copy_includes(src, &PathBuf::from("d"));
    assert!(
        decls.is_empty(),
        "unresolved variable must not yield a pattern"
    );
    assert_eq!(skipped.len(), 1);
    assert!(
        !skipped[0].contains("*.h)"),
        "glob was truncated: {}",
        skipped[0]
    );
}

#[test]
fn detects_hand_written_staging_rules() {
    // rom/hidds/pci/mmakefile.src stages a renamed header with a plain rule.
    let src = "\
$(AROS_INCLUDES)/hidd/pci.h: include/pci_hidd.h
\t$(CP) $< $(AROS_INCLUDES)/hidd/pci.h

$(GENINCDIR)/hidd/pci.h: include/pci_hidd.h
\t$(CP) $< $(GENINCDIR)/hidd/pci.h
";
    let CopyIncludesScan { adhoc, .. } =
        collect_copy_includes(src, &PathBuf::from("rom/hidds/pci"));
    assert_eq!(adhoc.len(), 2, "adhoc: {adhoc:?}");
    assert_eq!(adhoc[0].file, "rom/hidds/pci/mmakefile.src");
    assert_eq!(adhoc[0].line, 1);
    assert_eq!(adhoc[0].dest, "hidd/pci.h");
    assert_eq!(adhoc[0].prereqs, "include/pci_hidd.h");
    assert_eq!(adhoc[1].dest, "hidd/pci.h");
}

#[test]
fn promotes_a_literal_anchored_sed_header_to_a_real_transform() {
    let src = r"
ARCHSRCDIR := $(PORTSDIR)/zlib/zlib
z-geninc : $(AROS_INCLUDES)/zconf.h

$(AROS_INCLUDES)/zconf.h : $(ARCHSRCDIR)/zconf.h.chr
	@$(IF) $(TEST) ! -d $(AROS_LIB)/pkgconfig ; then $(MKDIR) $(AROS_LIB)/pkgconfig ; else $(NOP) ; fi
	@$(SED) -e 's/^#if !defined(CHROMIUM_ZLIB_NO_CHROMECONF)/#if defined(ZLIB_USE_CHROMECONF)/' \
	    $< > $@
";
    let CopyIncludesScan {
        transforms, adhoc, ..
    } = collect_copy_includes(src, &PathBuf::from("workbench/libs/z"));
    assert!(adhoc.is_empty(), "promoted rule stayed adhoc: {adhoc:?}");
    assert_eq!(transforms.len(), 1, "transforms: {transforms:?}");
    let transform = &transforms[0];
    assert_eq!(transform.name, "z-geninc");
    assert_eq!(transform.input, "${AROS_PORTS_DIR}/zlib/zlib/zconf.h.chr");
    assert_eq!(transform.output, "${AROS_SDK_INCLUDE_DIR}/zconf.h");
    assert_eq!(
        transform.match_text,
        "#if !defined(CHROMIUM_ZLIB_NO_CHROMECONF)"
    );
    assert_eq!(transform.replacement, "#if defined(ZLIB_USE_CHROMECONF)");
    assert!(!transform.copy_only);
}

#[test]
fn promotes_an_exact_header_copy_with_safe_prelude() {
    let src = r#"
webp-generated : $(GENDIR)/$(CURDIR)/src/webp/config.h

$(GENDIR)/$(CURDIR)/src/webp/config.h : $(SRCDIR)/$(CURDIR)/config.h $(SRCDIR)/$(CURDIR)/mmakefile.src
	@$(ECHO) "Generating src/webp/config.h ..."
	%mkdir_q dir=$(GENDIR)/$(CURDIR)/src/webp
	@$(CP) $< $@
"#;
    let CopyIncludesScan {
        transforms, adhoc, ..
    } = collect_copy_includes(src, &PathBuf::from("workbench/classes/datatypes/webp"));
    assert!(adhoc.is_empty(), "promoted copy stayed adhoc: {adhoc:?}");
    assert_eq!(transforms.len(), 1, "transforms: {transforms:?}");
    let transform = &transforms[0];
    assert!(transform.copy_only);
    assert_eq!(transform.name, "webp-generated");
    assert_eq!(
        transform.input,
        "${AROS_SOURCE_DIR}/workbench/classes/datatypes/webp/config.h"
    );
    assert_eq!(
        transform.output,
        "${CMAKE_BINARY_DIR}/gen/workbench/classes/datatypes/webp/src/webp/config.h"
    );
}

#[test]
fn promotes_the_real_tiff_sdk_header_copies_without_recipe_echo_suppression() {
    let src = include_str!("../tests/fixtures/upstream/tiff-mmakefile.src");
    let CopyIncludesScan {
        transforms, adhoc, ..
    } = collect_copy_includes(src, &PathBuf::from("workbench/libs/tiff"));

    for header in ["tiffconf.h", "tifftypes.h", "tiffinline.h"] {
        let transform = transforms
            .iter()
            .find(|transform| transform.output.ends_with(header))
            .unwrap_or_else(|| panic!("missing transform for {header}: {transforms:?}"));
        assert_eq!(transform.name, "workbench-libs-tiff-generated");
        assert!(transform.copy_only);
        assert!(
            transform
                .input
                .ends_with(&format!("/workbench/libs/tiff/{header}"))
        );
    }
    assert!(
        adhoc.iter().all(
            |rule| !["tiffconf.h", "tifftypes.h", "tiffinline.h"].contains(&rule.dest.as_str())
        ),
        "TIFF copies stayed in the residual audit: {adhoc:?}"
    );
}

#[test]
fn promotes_a_copy_through_a_module_private_include_variable() {
    let src = r#"
JXLGENINCDIR := $(GENDIR)/$(CURDIR)/include
$(JXLGENINCDIR)/jxl/jxl_export.h : $(SRCDIR)/$(CURDIR)/jxl_export.h
	@$(ECHO) "Generating jxl/jxl_export.h ..."
	%mkdir_q dir=$(JXLGENINCDIR)/jxl
	@$(CP) $< $@

jxl-genfiles : $(JXLGENINCDIR)/jxl/jxl_export.h
"#;
    let CopyIncludesScan {
        transforms, adhoc, ..
    } = collect_copy_includes(src, &PathBuf::from("workbench/classes/datatypes/jpegxl"));
    assert!(adhoc.is_empty(), "promoted copy stayed adhoc: {adhoc:?}");
    assert_eq!(transforms.len(), 1, "transforms: {transforms:?}");
    assert!(transforms[0].copy_only);
    assert_eq!(transforms[0].name, "jxl-genfiles");
    assert_eq!(
        transforms[0].output,
        "${CMAKE_BINARY_DIR}/gen/workbench/classes/datatypes/jpegxl/include/jxl/jxl_export.h"
    );
}

#[test]
fn real_jpegxl_export_copy_is_promoted() {
    let src = include_str!("../tests/fixtures/upstream/jpegxl-mmakefile.src");
    let CopyIncludesScan {
        transforms, adhoc, ..
    } = collect_copy_includes(src, &PathBuf::from("workbench/classes/datatypes/jpegxl"));
    assert!(
        transforms.iter().any(|transform| {
            transform.copy_only && transform.output.ends_with("/jxl/jxl_export.h")
        }),
        "transforms: {transforms:?}; adhoc: {adhoc:?}"
    );
    let version = transforms
        .iter()
        .find(|transform| transform.output.ends_with("/jxl/version.h"))
        .expect("version template was not promoted");
    assert_eq!(
        version.substitutions,
        [
            "@JPEGXL_MAJOR_VERSION@",
            "0",
            "@JPEGXL_MINOR_VERSION@",
            "12",
            "@JPEGXL_PATCH_VERSION@",
            "0",
        ]
    );
}

#[test]
fn promotes_exact_bison_output_and_binds_its_dependency_owner() {
    let src = r"
$(OBJDIR)/evalParser.tab.c : evalParser.y
	@$(ECHO) Generating $(notdir $@) from $<...
	@$(BISON) -o $@ $<

$(workbench-c-eval_DEPS) : $(OBJDIR)/evalParser.tab.c
";
    let scan = collect_copy_includes(src, &PathBuf::from("workbench/c"));
    assert!(
        scan.generated_files.is_empty(),
        "{:?}",
        scan.generated_files
    );
    assert_eq!(scan.bison_outputs.len(), 1, "{:?}", scan.bison_outputs);
    let output = &scan.bison_outputs[0];
    assert_eq!(output.owner, "workbench-c-eval");
    assert_eq!(output.input, "${AROS_SOURCE_DIR}/workbench/c/evalParser.y");
    assert_eq!(
        output.output,
        "${CMAKE_BINARY_DIR}/gen/workbench/c/evalParser.tab.c"
    );
}

#[test]
fn arbitrary_sed_regex_remains_reported_as_adhoc() {
    let src = r"
x-geninc : $(AROS_INCLUDES)/x.h
$(AROS_INCLUDES)/x.h : input.h
	@$(SED) -e 's/^version=.*/version=1/' $< > $@
";
    let CopyIncludesScan {
        transforms, adhoc, ..
    } = collect_copy_includes(src, &PathBuf::from("workbench/libs/x"));
    assert!(transforms.is_empty());
    assert_eq!(adhoc.len(), 1);
    assert_eq!(adhoc[0].dest, "x.h");
}

#[test]
fn promotes_literal_whole_line_sed_with_shell_and_sed_escapes() {
    let src = r#"
header-generated : $(AROS_INCLUDES)/generated.h
$(AROS_INCLUDES)/generated.h : $(PORTSDIR)/example/source.h
	$(SED) "s|.*LITERAL_TOKEN.*|#define FIRST\\n#define SECOND;\\n\\\\literal|g" $< > $@
"#;
    let scan = collect_copy_includes(src, &PathBuf::from("workbench/libs/example"));
    assert!(scan.adhoc.is_empty(), "adhoc: {:?}", scan.adhoc);
    assert_eq!(
        scan.transforms.len(),
        1,
        "transforms: {:?}",
        scan.transforms
    );
    let transform = &scan.transforms[0];
    assert_eq!(transform.name, "header-generated");
    assert_eq!(transform.input, "${AROS_PORTS_DIR}/example/source.h");
    assert_eq!(transform.output, "${AROS_SDK_INCLUDE_DIR}/generated.h");
    assert_eq!(transform.match_text, "LITERAL_TOKEN");
    assert_eq!(
        transform.replacement,
        "#define FIRST\n#define SECOND;\n\\literal"
    );
    assert!(transform.replace_whole_line_containing);
    assert!(!transform.copy_only);
    assert!(transform.substitutions.is_empty());
}

#[test]
fn actual_png_source_declares_the_bounded_whole_line_transform() {
    let Some(source_root) = std::env::var_os("AROS_TEST_SOURCE_ROOT") else {
        return;
    };
    let source_root = PathBuf::from(source_root);
    let relative = PathBuf::from("workbench/libs/png");
    let source = std::fs::read_to_string(source_root.join(&relative).join("mmakefile.src"))
        .expect("read PNG mmakefile from AROS_TEST_SOURCE_ROOT");
    let scan = collect_copy_includes(&source, &relative);
    let transform = scan
        .transforms
        .iter()
        .find(|transform| transform.output.ends_with("/pnglibconf.h"))
        .unwrap_or_else(|| {
            panic!(
                "PNG source transform was not promoted; transforms={:?}, adhoc={:?}",
                scan.transforms, scan.adhoc
            )
        });
    assert_eq!(transform.name, "workbench-libs-png-generated");
    assert_eq!(transform.match_text, "PNG_ERROR_NUMBERS_SUPPORTED");
    assert_eq!(
        transform.replacement,
        "#if defined(__AROS__)\n#define PNG_ERROR_NUMBERS_SUPPORTED\n#else\n/*#undef PNG_ERROR_NUMBERS_SUPPORTED*/\n#endif"
    );
    assert!(transform.replace_whole_line_containing);
    assert_eq!(
        transform.input,
        "${AROS_PORTS_DIR}/libpng/libpng-1.6.59/scripts/pnglibconf.h.prebuilt"
    );
    assert_eq!(transform.output, "${AROS_SDK_INCLUDE_DIR}/pnglibconf.h");

    let (Some(input), Some(gnu_sed)) = (
        std::env::var_os("AROS_TEST_LIBPNG_PREBUILT"),
        std::env::var_os("AROS_TEST_GNU_SED"),
    ) else {
        return;
    };
    let input = PathBuf::from(input);
    let gnu_sed = PathBuf::from(gnu_sed);
    let temp = tempfile::tempdir().expect("create isolated PNG transform fixture");
    let binary_root = std::fs::canonicalize(temp.path()).expect("canonicalize fixture root");
    let output_root = binary_root.join("SDK/include");
    std::fs::create_dir_all(&output_root).expect("create output root");
    let replacement_file = binary_root.join("replacement.txt");
    std::fs::write(&replacement_file, &transform.replacement)
        .expect("write decoded replacement data");

    let runner = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates directory")
        .join("aros-cmake-engine/engine/ReplaceHeaderLine.cmake");
    let cmake = std::process::Command::new("cmake")
        .arg(format!("-DINPUT={}", input.display()))
        .arg(format!(
            "-DOUTPUT={}",
            output_root.join("pnglibconf.h").display()
        ))
        .arg(format!("-DTOKEN={}", transform.match_text))
        .arg(format!("-DREPLACEMENT_FILE={}", replacement_file.display()))
        .arg(format!(
            "-DINPUT_ROOT={}",
            input.parent().expect("input parent").display()
        ))
        .arg(format!("-DOUTPUT_ROOT={}", output_root.display()))
        .arg(format!("-DBINARY_ROOT={}", binary_root.display()))
        .arg("-P")
        .arg(&runner)
        .output()
        .expect("run the bounded CMake transform runner");
    assert!(
        cmake.status.success(),
        "runner failed: {}\n{}",
        String::from_utf8_lossy(&cmake.stdout),
        String::from_utf8_lossy(&cmake.stderr)
    );

    let mut sed_replacement = String::new();
    for character in transform.replacement.chars() {
        match character {
            '\\' => sed_replacement.push_str("\\\\"),
            '\n' => sed_replacement.push_str("\\n"),
            '|' => sed_replacement.push_str("\\|"),
            '&' => sed_replacement.push_str("\\&"),
            other => sed_replacement.push(other),
        }
    }
    let expression = format!("s|.*{}.*|{}|g", transform.match_text, sed_replacement);
    let oracle = std::process::Command::new(gnu_sed)
        .arg(expression)
        .arg(&input)
        .output()
        .expect("run configured GNU sed oracle");
    assert!(
        oracle.status.success(),
        "GNU sed oracle failed: {}",
        String::from_utf8_lossy(&oracle.stderr)
    );
    let generated =
        std::fs::read(output_root.join("pnglibconf.h")).expect("read generated PNG header");
    assert_eq!(
        generated, oracle.stdout,
        "CMake transform differs from GNU sed"
    );
}

#[test]
fn whole_line_sed_rejects_regex_shell_and_extra_input_semantics() {
    let cases = [
        ("input.h", r#"$(SED) "s|.*LITERAL.*|prefix-&|g" $< > $@"#),
        (
            "input.h",
            r#"$(SED) "s|.*LITERAL.*|$(TOUCH) marker|g" $< > $@"#,
        ),
        (
            "input.h",
            r#"$(SED) "s|.*LITERAL.*|`touch marker`|g" $< > $@"#,
        ),
        ("input.h", r#"$(SED) "s|.*LITERAL.*|bad\\1|g" $< > $@"#),
        ("input.h", r#"$(SED) "s|.*LITERAL.*|bad\\t|g" $< > $@"#),
        ("input.h", r#"$(SED) "s|.*LIT.*ERAL.*|safe|g" $< > $@"#),
        (
            "input.h other.h",
            r#"$(SED) "s|.*LITERAL.*|safe|g" $< > $@"#,
        ),
        (
            "input.h",
            r#"$(SED) "s|.*LITERAL.*|safe|g" $< > $@ ; $(TOUCH) marker"#,
        ),
    ];
    for (prerequisites, recipe) in cases {
        let source = format!(
            "whole-line-owner : $(AROS_INCLUDES)/out.h\n\
             $(AROS_INCLUDES)/out.h : {prerequisites}\n\
             \t{recipe}\n"
        );
        let scan = collect_copy_includes(&source, &PathBuf::from("workbench/libs/example"));
        assert!(
            scan.transforms.is_empty(),
            "unsafe recipe promoted: {recipe}"
        );
        assert_eq!(scan.adhoc.len(), 1, "unsafe recipe disappeared: {recipe}");
    }
}

#[test]
fn whole_line_runner_passes_custom_command_and_boundary_regressions() {
    let driver = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates directory")
        .join("aros-cmake-engine/engine/tests/LiteralHeaderTransformTest.cmake");
    let result = std::process::Command::new("cmake")
        .arg("-P")
        .arg(&driver)
        .output()
        .expect("run CMake whole-line transform regression");
    assert!(
        result.status.success(),
        "CMake whole-line test failed: {}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        String::from_utf8_lossy(&result.stdout).contains("literal whole-line transform passed"),
        "CMake test omitted success evidence: {}",
        String::from_utf8_lossy(&result.stdout)
    );
}

#[test]
fn sed_transform_rejects_extra_commands_suffixes_and_special_replacements() {
    let recipes = [
        "\t@$(NOP)\n\t@$(SED) -e 's/^literal/changed/' $< > $@",
        "\t@$(SED) -e 's/^literal/changed/' $< > $@ ; $(TOUCH) marker",
        "\t@$(SED) -e 's/^literal/prefix-&/' $< > $@",
        "\t@$(SED) -e 's/^literal/changed/' $< > $@\n\t@$(NOP)",
    ];
    for recipe in recipes {
        let src = format!(
            "x-geninc : $(AROS_INCLUDES)/x.h\n\
                 $(AROS_INCLUDES)/x.h : input.h\n{recipe}\n"
        );
        let CopyIncludesScan {
            transforms, adhoc, ..
        } = collect_copy_includes(&src, &PathBuf::from("workbench/libs/x"));
        assert!(transforms.is_empty(), "unsafe recipe promoted: {recipe}");
        assert_eq!(adhoc.len(), 1, "unsafe recipe disappeared: {recipe}");
    }
}

#[test]
fn variable_assignment_is_not_mistaken_for_a_rule() {
    let src = "INCLUDE_FILES := a.h\n%copy_includes path=x\n";
    let CopyIncludesScan { decls, adhoc, .. } = collect_copy_includes(src, &PathBuf::from("d"));
    assert!(adhoc.is_empty());
    assert_eq!(decls.len(), 1);
}

#[test]
fn stages_headers_from_a_fetched_port() {
    // The real arch/all-native/acpica declaration: the source directory is
    // rooted in $(PORTSDIR), which %fetch unpacks into.
    let src = "\
ACPICAPACKAGE      := acpica
ACPICAVERSION      := 20260408
ACPICAARCHBASE     := $(ACPICAPACKAGE)-unix-$(ACPICAVERSION)
ACPICASRCDIR       := $(PORTSDIR)/acpica/$(ACPICAARCHBASE)
ACPICA_INCLUDES    := $(ACPICASRCDIR)/source/include
INCLUDE_FILES = $(call WILDCARD, $(ACPICA_INCLUDES)/*.h)
%copy_includes mmake=acpica-includes-copy path=acpica dir=$(ACPICA_INCLUDES)
";
    let CopyIncludesScan { decls, skipped, .. } =
        collect_copy_includes(src, &PathBuf::from("arch/all-native/acpica"));
    assert!(skipped.is_empty(), "skipped: {skipped:?}");
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].dest, "acpica");
    assert_eq!(
        decls[0].source_dir,
        "${AROS_PORTS_DIR}/acpica/acpica-unix-20260408/source/include"
    );
    assert_eq!(decls[0].patterns, vec!["*.h"]);
    assert!(decls[0].flatten);
}

#[test]
fn preserves_nested_notdir_wildcards_and_literal_filter_out_for_freetype() {
    // workbench/libs/freetype2/mmakefile.src publishes a fetched header
    // tree, but deliberately generates ftoption.h instead of copying its
    // upstream default.  The source directory does not exist at configure
    // time, so the resulting glob and exclusion must remain declarative.
    let src = "\
FT2NAME := freetype
FT2VERS := 2.14.3
ARCHBASE := $(FT2NAME)-$(FT2VERS)
FT2SRCDIR := $(PORTSDIR)/$(FT2NAME)2/$(ARCHBASE)
FT2_INCLUDE_FILES := $(notdir $(call WILDCARD, $(FT2SRCDIR)/include/*.h))
%copy_includes mmake=workbench-libs-freetype-includes-copy dir=$(FT2SRCDIR)/include includes=$(FT2_INCLUDE_FILES)
FT2I_INCLUDE_FILES := $(notdir $(call WILDCARD, $(FT2SRCDIR)/include/freetype/*.h))
%copy_includes mmake=workbench-libs-freetype-includes-copy path=freetype dir=$(FT2SRCDIR)/include/freetype includes=$(FT2I_INCLUDE_FILES)
FT2OPTIONFILE := ftoption.h
FT2CONFIG_INCLUDE_FILES := $(filter-out $(FT2OPTIONFILE),$(notdir $(call WILDCARD, $(FT2SRCDIR)/include/freetype/config/*.h)))
%copy_includes mmake=workbench-libs-freetype-includes-copy path=freetype/config dir=$(FT2SRCDIR)/include/freetype/config includes=$(FT2CONFIG_INCLUDE_FILES)
FT2INT_INCLUDE_FILES := $(notdir $(call WILDCARD, $(FT2SRCDIR)/include/freetype/internal/*.h))
%copy_includes mmake=workbench-libs-freetype-includes-copy path=freetype/internal dir=$(FT2SRCDIR)/include/freetype/internal includes=$(FT2INT_INCLUDE_FILES)
FT2SVC_INCLUDE_FILES := $(notdir $(call WILDCARD, $(FT2SRCDIR)/include/freetype/internal/services/*.h))
%copy_includes mmake=workbench-libs-freetype-includes-copy path=freetype/internal/services dir=$(FT2SRCDIR)/include/freetype/internal/services includes=$(FT2SVC_INCLUDE_FILES)
";
    let CopyIncludesScan { decls, skipped, .. } =
        collect_copy_includes(src, &PathBuf::from("workbench/libs/freetype2"));

    assert!(skipped.is_empty(), "skipped: {skipped:?}");
    assert_eq!(decls.len(), 5, "decls: {decls:?}");
    assert!(decls.iter().all(|decl| {
        decl.name == "workbench-libs-freetype-includes-copy"
            && decl
                .source_dir
                .starts_with("${AROS_PORTS_DIR}/freetype2/freetype-2.14.3/include")
            && decl.patterns == ["*.h"]
            && decl.flatten
    }));
    let config = decls
        .iter()
        .find(|decl| decl.dest == "freetype/config")
        .expect("freetype config header group");
    assert_eq!(config.excludes, ["ftoption.h"]);
    assert!(
        decls
            .iter()
            .filter(|decl| decl.dest != "freetype/config")
            .all(|decl| decl.excludes.is_empty())
    );
}

#[test]
fn resolves_gnu_wildcard_sort_and_patsubst_header_lists() {
    let src = "\
ARCHSRCDIR := $(PORTSDIR)/xz/xz-5.8.3
API_HEADERS := $(sort $(wildcard $(ARCHSRCDIR)/src/liblzma/api/lzma/*.h))
APIINCLUDE_FILES := $(patsubst $(ARCHSRCDIR)/src/liblzma/api/lzma/%,%,$(API_HEADERS))
%copy_includes mmake=lzma-includes dir=$(ARCHSRCDIR)/src/liblzma/api/lzma includes=$(APIINCLUDE_FILES) path=lzma
INCLUDE_FILES := $(wildcard include/*.h)
%copy_includes mmake=dbus-includes dir=include path=dbus
";
    let CopyIncludesScan { decls, skipped, .. } =
        collect_copy_includes(src, &PathBuf::from("workbench/libs/example"));

    assert!(skipped.is_empty(), "skipped: {skipped:?}");
    assert_eq!(decls.len(), 2);
    assert_eq!(
        decls[0].source_dir,
        "${AROS_PORTS_DIR}/xz/xz-5.8.3/src/liblzma/api/lzma"
    );
    assert_eq!(decls[0].patterns, ["*.h"]);
    assert_eq!(decls[0].dest, "lzma");
    assert_eq!(decls[1].source_dir, "workbench/libs/example/include");
    assert_eq!(decls[1].patterns, ["*.h"]);
    assert_eq!(decls[1].dest, "dbus");
}

#[test]
fn module_private_generated_header_is_recorded() {
    // rom/dos/mmakefile.src:90. Before $(GENDIR) was a recognised root this
    // rule went unreported, and the missing errorlist.h surfaced as an
    // undeclared MSG_STRING_* in displayerror.c instead.
    let src = "$(GENDIR)/$(CURDIR)/dos/errorlist.h : $(SRCDIR)/$(CURDIR)/catalogs/dos.cd\n";
    let CopyIncludesScan { adhoc, .. } = collect_copy_includes(src, &PathBuf::from("rom/dos"));
    assert_eq!(adhoc.len(), 1);
    assert_eq!(adhoc[0].root, "$(GENDIR)/");
    assert_eq!(adhoc[0].dest, "$(CURDIR)/dos/errorlist.h");
}

#[test]
fn non_header_under_gendir_is_reported_separately() {
    let src = "$(GENDIR)/boot/aros-amiga-m68k.elf : $(KOBJS_rom)\n";
    let CopyIncludesScan {
        adhoc,
        generated_files,
        ..
    } = collect_copy_includes(src, &PathBuf::from("arch/m68k-amiga/boot"));
    assert!(adhoc.is_empty());
    assert_eq!(generated_files.len(), 1);
    assert!(generated_files[0].contains("aros-amiga-m68k.elf"));
}

#[test]
fn directory_and_dependency_rules_are_not_reported() {
    // CMake makes output directories itself and tracks header dependencies
    // through the compiler, so neither can go missing.
    let src = "\
$(GENDIR)/$(CURDIR) :
$(GENDIR)/$(CURDIR)/errorlist.d : $(GENDIR)/$(CURDIR)/errorlist.h
$(GENDIR)/$(CURDIR)/.includes-generated : $(GENMODULE)
";
    let CopyIncludesScan {
        adhoc,
        generated_files,
        ..
    } = collect_copy_includes(src, &PathBuf::from("rom/dos"));
    assert!(adhoc.is_empty(), "adhoc: {adhoc:?}");
    assert!(generated_files.is_empty(), "reported: {generated_files:?}");
}

#[test]
fn target_in_an_include_root_counts_as_a_header_whatever_its_name() {
    // $(AROS_INCLUDES) is an include root, so a variable-named or pattern
    // target there is still a header. Only $(GENDIR) mixes file kinds.
    let src = "\
$(AROS_INCLUDES)/freetype/config/$(FT2OPTIONFILE) : $(FT2SRCDIR)/x
$(AROS_INCLUDES)/% : %
";
    let CopyIncludesScan {
        adhoc,
        generated_files,
        ..
    } = collect_copy_includes(src, &PathBuf::from("workbench/libs/freetype2"));
    assert_eq!(adhoc.len(), 2);
    assert!(generated_files.is_empty());
}

#[test]
fn a_static_pattern_rule_into_the_sdk_is_recorded() {
    // workbench/network/common/include stages 81 headers this way, the
    // whole BSD socket interface. The include root sits in the middle
    // field, not in the target, so matching only the target missed it and
    // netdb.h, netinet/in.h and proto/socket.h went absent unreported.
    let src = "\
INCLUDES      := $(call WILDCARD, *.h arpa/*.h)
DEST_INCLUDES := $(foreach f,$(INCLUDES),$(AROS_INCLUDES)/$(f))

$(DEST_INCLUDES) : $(AROS_INCLUDES)/% : $(SRCDIR)/$(CURDIR)/%
";
    let CopyIncludesScan { adhoc, .. } =
        collect_copy_includes(src, &PathBuf::from("workbench/network/common/include"));
    assert_eq!(adhoc.len(), 1, "adhoc: {adhoc:?}");
    assert_eq!(adhoc[0].root, "$(AROS_INCLUDES)/");
    assert_eq!(adhoc[0].dest, "%");
    assert!(adhoc[0].prereqs.contains("DEST_INCLUDES"));
}

#[test]
fn the_udis86_itab_rule_is_modelled_not_reported() {
    let root = crate::testing::root();
    let rel = "arch/all-pc/udis86";
    let content = aros_common::read_source(&root.join(rel).join("mmakefile.src")).unwrap();
    let scan = collect_copy_includes(&content, std::path::Path::new(rel));

    assert_eq!(
        scan.skipped_script_outputs.len(),
        0,
        "{:?}",
        scan.skipped_script_outputs
    );
    assert_eq!(scan.script_outputs.len(), 1, "{:?}", scan.script_outputs);
    let decl = &scan.script_outputs[0];
    assert_eq!(
        decl.output,
        "${CMAKE_BINARY_DIR}/gen/arch/all-pc/udis86/libudis86/itab.c"
    );
    assert!(
        decl.script.ends_with("scripts/ud_itab.py"),
        "{}",
        decl.script
    );
    assert_eq!(decl.arguments.len(), 2, "{:?}", decl.arguments);
    assert!(decl.arguments[0].ends_with("docs/x86/optable.xml"));
    assert!(decl.arguments[1].ends_with("gen/arch/all-pc/udis86/libudis86"));
    // The rule stays out of the unmodelled report now that it is modelled.
    assert!(
        !scan
            .generated_files
            .iter()
            .any(|note| note.contains("itab.c")),
        "{:?}",
        scan.generated_files
    );
}

#[test]
fn vc4_cle_stdout_generators_are_modelled_exactly() {
    let root = crate::testing::root();
    let rel = "arch/arm-native/soc/broadcom/2708/hidd/vc4gallium";
    let content = aros_common::read_source(&root.join(rel).join("mmakefile.src")).unwrap();
    let external = |name: &str| match name {
        "top_builddir" => Some("$(GENDIR)/workbench/libs/mesa/26.2.5".to_owned()),
        "top_srcdir" => Some("$(PORTSDIR)/mesa/mesa-26.2.5".to_owned()),
        _ => None,
    };
    let scan =
        collect_copy_includes_with_lookup(&content, std::path::Path::new(rel), Some(&external));

    assert!(
        !scan
            .skipped_script_outputs
            .iter()
            .any(|reason| reason.contains("v3d_packet")),
        "{:?}",
        scan.skipped_script_outputs
    );
    assert_eq!(scan.script_outputs.len(), 1, "{:?}", scan.script_outputs);
    let v21 = scan
        .script_outputs
        .iter()
        .find(|declaration| declaration.output.ends_with("v3d_packet_v21_pack.h"))
        .expect("VC4 v21 generator");
    assert!(v21.stdout);
    assert_eq!(v21.arguments.last().map(String::as_str), Some("21"));
    assert!(v21.script.ends_with("/src/broadcom/cle/gen_pack_header.py"));
    assert!(
        v21.depends
            .iter()
            .any(|path| path.ends_with("vc4_packet.xml"))
    );
    assert!(v21.working_directory.is_none());
    assert!(
        !scan
            .generated_files
            .iter()
            .any(|note| note.contains("v3d_packet")),
        "{:?}",
        scan.generated_files
    );
}

#[test]
fn generated_owner_resolves_addprefix_and_filter() {
    let src = r"
GENERATED := one.c two.h
ROOT := $(GENDIR)/module
owner-generated : $(addprefix $(ROOT)/,$(filter %.h,$(GENERATED)))
$(ROOT)/two.h: $(SRCDIR)/generator.py
	$(PYTHON) $< > $@
";
    let scan = collect_copy_includes(src, Path::new("module"));
    assert_eq!(scan.script_outputs.len(), 1, "{:?}", scan.script_outputs);
    assert_eq!(scan.script_outputs[0].consumer_targets, ["owner-generated"]);
}

#[test]
fn aboutaros_private_python_headers_are_modelled_with_their_consumer() {
    let root = crate::testing::root();
    let rel = "workbench/system/AboutAROS";
    let content = aros_common::read_source(&root.join(rel).join("mmakefile.src")).unwrap();
    let scan = collect_copy_includes(&content, std::path::Path::new(rel));

    assert_eq!(scan.script_outputs.len(), 3, "{:?}", scan.script_outputs);
    assert!(scan.skipped_script_outputs.is_empty());
    for declaration in &scan.script_outputs {
        assert!(
            declaration
                .output
                .starts_with("${AROS_BUILD_DIR}/workbench/system/AboutAROS/"),
            "{}",
            declaration.output
        );
        assert_eq!(declaration.consumer_source_stems, ["aboutaros"]);
        assert_eq!(declaration.arguments.last(), Some(&declaration.output));
    }
}

#[test]
fn generator_selects_distinct_normal_prerequisites_in_make_order() {
    let src = r"
INDEX := 3
$(GENDIR)/item.h: make.py input input extra | folder
	$(Q)$(PYTHON) $(word 1,$^) $(word $(INDEX),$^) $(word 2,$^) $^ > $@.tmp && mv -f $@.tmp $@
";
    let scan = collect_copy_includes(src, Path::new("module"));
    assert!(
        scan.skipped_script_outputs.is_empty(),
        "{:?}",
        scan.skipped_script_outputs
    );
    assert_eq!(scan.script_outputs.len(), 1);
    let rule = &scan.script_outputs[0];
    assert!(rule.stdout);
    assert_eq!(rule.script, "make.py");
    assert_eq!(rule.depends, ["make.py", "input", "extra"]);
    assert_eq!(
        rule.arguments,
        ["extra", "input", "make.py", "input", "extra"]
    );
}

#[test]
fn generator_rejects_unproven_prerequisites_and_shell_operations() {
    for command in [
        "$(word 0,$^) > $@",
        "$(word 2,$^) > $@",
        "$(word $(unknown),$^) > $@",
        "$< > $@.tmp && mv -f other $@",
        "$< > $@.tmp && mv -f $@.tmp other",
        "$< > $@.tmp && mv -f $@.tmp $@ && true",
        "$< >> $@",
        "$< > other > $@",
    ] {
        let src = format!("$(GENDIR)/item.h: make.py | folder\n\t$(PYTHON) {command}\n");
        let scan = collect_copy_includes(&src, Path::new("module"));
        assert!(scan.script_outputs.is_empty(), "{command}");
        assert_eq!(scan.skipped_script_outputs.len(), 1, "{command}");
    }
}

#[test]
fn generator_cleanup_cannot_claim_unrelated_files() {
    for companion in [
        "",
        "$(GENDIR)/other.h: $(GENDIR)/unit.c\n\tother recipe",
        "$(GENDIR)/other.h: unrelated.c",
    ] {
        let src = format!(
            "$(GENDIR)/unit.c: make.py\n\t$(PYTHON) $< $(GENDIR)/other.h $@ || ($(RM) $(GENDIR)/other.h $@; false)\n{companion}\n"
        );
        let scan = collect_copy_includes(&src, Path::new("module"));
        assert!(scan.script_outputs.is_empty());
        assert_eq!(scan.skipped_script_outputs.len(), 1);
    }
}

#[test]
fn filtered_generator_owns_only_selected_outputs_and_its_directory() {
    let source = r"D := $(GENDIR)/$(CURDIR)/gen
FILES := $(D)/trace.c $(D)/trace.h $(D)/config.h
$(filter-out %/config.h,$(FILES)) : $(SRCDIR)/$(CURDIR)/trace.py
	@$(IF) $(TEST) ! -d $(D) ; then $(MKDIR) $(D) ; else $(NOP) ; fi
	$(Q)$(PYTHON) $(PYTHON_FLAGS) $< -C $(D)/trace.c \
	    -H $(D)/trace.h
";
    let scan = |text: &str| collect_copy_includes(text, std::path::Path::new("example"));
    let result = scan(source);
    assert_eq!(
        result.script_outputs.len(),
        1,
        "{:?}",
        result.skipped_script_outputs
    );
    let rule = &result.script_outputs[0];
    assert!(rule.output.ends_with("/gen/trace.c"));
    assert_eq!(rule.additional_outputs, [rule.output.replace(".c", ".h")]);
    assert!(rule.arguments.iter().any(|arg| arg == "-H"));
    for invalid in [
        source.replace("$(MKDIR) $(D)", "$(MKDIR) other"),
        source.replace("$(D) ;", "other ;"),
        source.replace("%/config.h", "%/%"),
        format!("{source}\t@another-command\n"),
    ] {
        assert!(scan(&invalid).script_outputs.is_empty());
    }
}

#[test]
fn shell_arguments_do_not_claim_python_outputs_but_direct_invocations_are_audited() {
    let parse = |command: &str| {
        collect_copy_includes(
            &format!("$(UNRESOLVED)/out.h: input.py\n\t$(Q){command}\n"),
            std::path::Path::new("example"),
        )
    };
    for command in [
        "$(SHELL) tool.sh $(PYTHON)",
        "export VAR=x && $(PYTHON) input.py",
    ] {
        let scan = parse(command);
        assert!(scan.script_outputs.is_empty());
        assert!(scan.skipped_script_outputs.is_empty());
    }
    for command in ["$(PYTHON) input.py", "cd subdir && $(PYTHON) input.py"] {
        let scan = parse(command);
        assert!(scan.script_outputs.is_empty());
        assert_eq!(scan.skipped_script_outputs.len(), 1);
    }
}
