use crate::{
    ast::ParsedMmakefile,
    parser::{parse_mmakefile_with_dirs, parse_mmakefile_with_dirs_and_context},
    testing::{TempTree, dirs, root, target_context},
};
use std::fs;

fn fixture(input: &str, profiled: bool) -> ParsedMmakefile {
    let tree = TempTree::new();
    let dir = tree.0.join("fixture");
    fs::create_dir_all(&dir).unwrap();
    for name in ["a.c", "b.c", "c.c"] {
        fs::write(dir.join(name), "").unwrap();
    }
    let file = dir.join("mmakefile.src");
    fs::write(&file, input).unwrap();
    if profiled {
        parse_mmakefile_with_dirs_and_context(
            &file,
            &tree.0,
            &dirs(),
            &target_context("arm", "raspi", "hard"),
        )
        .unwrap()
    } else {
        parse_mmakefile_with_dirs(&file, &tree.0, &dirs()).unwrap()
    }
}

#[test]
fn build_families_capture_flags_at_the_invocation() {
    for profiled in [false, true] {
        let parsed = fixture(
            r"
LOCAL := -DONE
USER_CPPFLAGS := $(LOCAL) -I$(SRCDIR)/first
LOCAL := -DLEAK
USER_CFLAGS := -fno-builtin $(UNSUPPORTED_EARLY)
USER_CXXFLAGS := -std=gnu++17
%build_module mmake=one modname=one modtype=resource files=a
ifeq ($(AROS_TARGET_CPU),arm)
USER_CPPFLAGS += -DONLY_ARM
endif
%build_prog mmake=two progname=two files=b
USER_CPPFLAGS := -DTHREE -I$(SRCDIR)/third
USER_CFLAGS :=
USER_CXXFLAGS :=
%build_linklib mmake=three libname=three files=c
",
            profiled,
        );
        assert!(!parsed.flags.ambiguous);
        assert!(
            parsed
                .flags
                .skipped
                .iter()
                .any(|s| s.contains("UNSUPPORTED_EARLY"))
        );
        let find = |name| {
            parsed
                .targets
                .iter()
                .find(|t| t.mmake_name == name)
                .unwrap()
        };
        let first = find("one");
        let second = find("two");
        let third = find("three");
        assert_eq!(first.defines, ["ONE"]);
        assert!(first.arch_defines.is_empty());
        assert!(first.include_dirs.iter().any(|s| s.ends_with("/first")));
        assert!(first.compile_options.iter().any(|s| s.contains("gnu++17")));
        assert!(
            second
                .arch_defines
                .iter()
                .any(|(tag, d)| tag == "arm" && d == "ONLY_ARM")
        );
        assert_eq!(third.defines, ["THREE"]);
        assert!(third.arch_defines.is_empty());
        assert!(third.include_dirs.iter().any(|s| s.ends_with("/third")));
        assert!(!third.compile_options.iter().any(|s| s.contains("gnu++17")));
    }
}

#[test]
fn undecidable_replacement_still_reports_ambiguity() {
    for profiled in [true, false] {
        let parsed = fixture(
            r"
USER_CPPFLAGS := -DFIRST
%build_module mmake=one modname=one modtype=resource files=a
ifeq ($(UNBOUND_CHOICE),yes)
USER_CPPFLAGS := -DOTHER
endif
%build_module mmake=two modname=two modtype=resource files=b
",
            profiled,
        );
        assert!(parsed.flags.ambiguous);
        assert_eq!(parsed.targets[0].defines, ["FIRST"]);
        assert!(parsed.targets[1].defines.is_empty());
    }
}

#[test]
fn literal_c_extensions_are_atomic_and_local() {
    let parsed = fixture(
        r#"
%build_module mmake=one modname=one modtype=resource files=a cflags="$(CFLAGS) -DX=0 -DY"
%build_module mmake=two modname=two modtype=resource files=b cflags="$(CFLAGS) -DX -DY=$(UNKNOWN)"
%build_module mmake=three modname=three modtype=resource files=c cflags="$(CFLAGS) -DX" cflags="$(CFLAGS) -DY"
"#,
        false,
    );
    assert_eq!(
        parsed.targets[0].compile_options,
        [
            "$<$<COMPILE_LANGUAGE:C>:-DX=0>",
            "$<$<COMPILE_LANGUAGE:C>:-DY>"
        ]
    );
    assert_eq!(parsed.targets.len(), 3);
    for other in &parsed.targets[1..] {
        assert!(other.compile_options.is_empty());
    }
}

#[test]
fn native_sibling_modules_keep_distinct_definitions() {
    let root = root();
    let parse = |folder: &str| {
        let parsed = parse_mmakefile_with_dirs_and_context(
            &root.join(folder).join("mmakefile.src"),
            &root,
            &dirs(),
            &target_context("arm", "raspi", "hard"),
        )
        .unwrap();
        assert!(!parsed.flags.ambiguous, "{folder}");
        parsed
    };
    let deneb = parse("arch/m68k-amiga/usb/denebusb");
    assert!(deneb.targets[0].defines.is_empty());
    assert_eq!(deneb.targets[1].defines, ["NODMA", "ZORRO_II"]);
    assert_eq!(deneb.targets[2].defines, ["NODMA"]);
    let fs = parse("rom/filesys/pfs3/fs");
    for (name, td, version) in [
        ("kernel-fs-pfs3", "TD64=1", "MIN_LIB_VERSION=36"),
        ("kernel-fs-pfs3ds", "TD64=0", "MIN_LIB_VERSION=36"),
        ("kernel-fs-pfs3-aio", "TD64=1", "MIN_LIB_VERSION=0"),
    ] {
        let t = fs.targets.iter().find(|t| t.mmake_name == name).unwrap();
        assert!(t.defines.iter().any(|d| d == td));
        assert!(t.defines.iter().any(|d| d == version));
    }
    for t in parse("compiler/crt/stdc").targets {
        assert_eq!(
            t.defines.iter().any(|d| d == "STDC_IO"),
            t.mmake_name == "compiler-stdcio"
        );
    }
    let mui = parse("workbench/libs/muimaster/classes");
    assert_eq!(
        mui.targets
            .iter()
            .filter(|t| t
                .compile_options
                .iter()
                .any(|o| o.contains("ZUNE_BUILTIN_")))
            .count(),
        35
    );
    let net = parse("arch/riscv-esp32p4/network");
    assert_eq!(net.targets.len(), 3);
    assert!(
        net.targets
            .windows(2)
            .all(|pair| pair[0].defines == pair[1].defines)
    );
}

#[test]
fn nested_archive_groups_are_ordered_and_closed() {
    let get = |words: &str| super::collect_flags(&format!("USER_LDFLAGS := {words}\n"));
    let flags = get(
        "-Wl,--wrap=work -Wl,--start-group -Wl,--whole-archive -lx -Wl,--no-whole-archive -ly -Wl,--end-group",
    );
    assert!(flags.skipped.is_empty());
    assert_eq!(
        flags.link_options,
        [
            "--wrap=work",
            "--start-group",
            "--whole-archive",
            "-lx",
            "--no-whole-archive",
            "-ly",
            "--end-group"
        ]
    );
    for bad in [
        "-Wl,--start-group -lx",
        "-Wl,--start-group -lx -lx -Wl,--end-group",
        "-Wl,--start-group $(UNKNOWN) -Wl,--end-group",
        "-Wl,--wrap=work,-T,bad",
    ] {
        let flags = get(bad);
        assert!(!flags.skipped.is_empty());
        assert!(!flags.link_options.iter().any(|a| a.starts_with("--")));
    }
}

#[test]
fn driver_flags_require_a_real_standalone_link() {
    let parse = |script: &str| {
        fixture(
            &format!(
                "USER_LDFLAGS := -m32 {script}\n%build_prog mmake=test progname=test files=a\n"
            ),
            true,
        )
    };
    let linked = parse("-Wl,-T,$(SRCDIR)/$(CURDIR)/link.ld");
    assert_eq!(linked.targets[0].driver_link_options.len(), 2);
    assert!(linked.flags.skipped.is_empty());
    assert_eq!(parse("").flags.skipped, ["-m32"]);
    let both = fixture(
        "USER_CFLAGS := -m32\nUSER_LDFLAGS := -m32 -Wl,-T,$(SRCDIR)/link.ld\n%build_prog mmake=test progname=test files=a\n",
        true,
    );
    assert_eq!(both.flags.skipped, ["-m32"]);
}

#[test]
fn imported_references_must_reconstruct_the_same_arguments() {
    use crate::make_vars::collect_vars;
    let original = collect_vars("USER_CPPFLAGS = -DLEFT $(FLAGS) -DRIGHT\n");
    let project = |src: &str| {
        let imported = collect_vars(src);
        let mut flags = super::collect_flags_at(&original, usize::MAX);
        super::declarations::project_references(
            &mut flags,
            &original,
            usize::MAX,
            &imported,
            usize::MAX,
            std::path::Path::new("lib"),
        );
        flags
    };
    let valid = project("FLAGS := -DMIDDLE\nUSER_CPPFLAGS = -DLEFT $(FLAGS) -DRIGHT\n");
    assert_eq!(valid.defines, ["LEFT", "MIDDLE", "RIGHT"]);
    assert!(valid.skipped.is_empty());
    for src in [
        "FLAGS := -DMIDDLE\nUSER_CPPFLAGS = -DRIGHT $(FLAGS) -DLEFT\n",
        "FLAGS := -DMIDDLE $(UNKNOWN)\nUSER_CPPFLAGS = -DLEFT $(FLAGS) -DRIGHT\n",
        "FLAGS := -DMIDDLE\nUSER_CPPFLAGS = -DLEFT $(FLAGS) -DRIGHT -DEXTRA\n",
    ] {
        let flags = project(src);
        assert_eq!(flags.defines, ["LEFT", "RIGHT"]);
        assert_eq!(flags.skipped, ["$(FLAGS)"]);
    }
}

#[test]
fn forced_headers_are_paired_and_cxx_snapshots_remain_scoped() {
    let parsed = fixture(
        r"
USER_CPPFLAGS := -include $(SRCDIR)/$(CURDIR)/one.h -include linux/two.h
ifeq ($(UNKNOWN),yes)
MODE := -DDONT_GUESS
endif
USER_CXXFLAGS := $(MODE) $(CXXFLAGS_LIFETIME_DSE1)
%build_module mmake=one modname=one modtype=resource files=a
",
        true,
    );
    let t = &parsed.targets[0];
    assert!(t.compile_options[0].ends_with("fixture/one.h\""));
    assert_eq!(t.compile_options[1], "SHELL:-include \"linux/two.h\"");
    assert_eq!(t.compile_options[2], "AROS_PROBE:CXX:-flifetime-dse=1");
    assert!(t.defines.is_empty());
    assert!(parsed.flags.skipped.iter().any(|s| s == "$(MODE)"));
    for header in [
        "-include ../escape.h",
        "-include $(UNKNOWN)/path",
        "-include /tmp/host.h",
        "-include -DB",
    ] {
        let p = fixture(
            &format!(
                "USER_CPPFLAGS := {header}\n%build_module mmake=one modname=one modtype=resource files=a\n"
            ),
            true,
        );
        assert!(p.flags.skipped.iter().any(|s| s == "-include"));
        assert!(p.targets[0].compile_options.is_empty());
    }
}

#[test]
fn literal_assembler_and_timestamp_forms_are_closed() {
    let source = "USER_CPPFLAGS := -DDATE=\\\"\x60date +%-d.%-m.%Y\x60\\\"\nUSER_CFLAGS := -Wa,--defsym,SysBase=4\n";
    let good = super::collect_flags(source);
    assert_eq!(good.defines, ["DATE=\"${AROS_BUILD_DATE_DMY_SHORT}\""]);
    assert_eq!(good.compile_options, ["-Wa,--defsym,SysBase=4"]);
    let bad = super::collect_flags(
        &source
            .replace("date +", "date; other +")
            .replace("=4", "=4,-bad"),
    );
    assert!(bad.defines.is_empty() && bad.compile_options.is_empty());
    assert_eq!(bad.skipped.len(), 2);
}

#[test]
fn required_gnu_literals_do_not_cross_toolchains() {
    let mut profile = target_context("riscv", "esp32p4", "ilp32f");
    for compiler in ["llvm", "gnu"] {
        profile.toolchain = Some(compiler.to_owned());
        let scope = crate::make_vars::collect_vars_with_context(
            "AROS_TOOLCHAIN := gnu\nUSER_CFLAGS := -ffloat-store -fno-tree-loop-distribute-patterns\n",
            &profile,
        );
        let flags = super::collect_flags_at(&scope, usize::MAX);
        if compiler == "gnu" {
            assert_eq!(
                flags.compile_options,
                ["-ffloat-store", "-fno-tree-loop-distribute-patterns"]
            );
        } else {
            assert!(flags.compile_options.is_empty());
            assert_eq!(flags.skipped.len(), 2);
        }
    }
}

#[test]
fn optional_flag_requires_a_closed_profile_and_an_excluded_assignment() {
    let source = r"include $(SRCDIR)/config/aros.cfg
ifeq ($(AROS_TARGET_CPU),x86_64)
LOCAL_ARCH_DEFS := -DARCH64
HOST_X11_CFLAGS := -DOVERRIDE
endif
USER_CPPFLAGS = -DLEFT $(LOCAL_ARCH_DEFS) $(MISSING) $(HOST_X11_CFLAGS) -DRIGHT
";
    let dirs = dirs();
    let collect = |src: &str, cpu: &str, dirs: &crate::dirs::DirVars| {
        let target = target_context(cpu, "pc", "");
        let (mut scope, _) = crate::make_vars::collect_vars_impl(src, Some(&target));
        scope.bind_optional_flags(dirs);
        super::collect_flags_at(&scope, usize::MAX)
    };
    let arm = collect(source, "arm", &dirs);
    assert_eq!(arm.defines, ["LEFT", "RIGHT"]);
    assert_eq!(arm.skipped, ["$(MISSING)", "$(HOST_X11_CFLAGS)"]);
    let pc = collect(source, "x86_64", &dirs);
    assert_eq!(pc.defines, ["LEFT", "ARCH64", "OVERRIDE", "RIGHT"]);
    assert_eq!(pc.skipped, ["$(MISSING)"]);
    for unknown in [
        source.replace("AROS_TARGET_CPU", "UNBOUND_SELECTOR"),
        source.replace("USER_CPPFLAGS", "include unknown.mk\nUSER_CPPFLAGS"),
        source.replace("include $(SRCDIR)/config/aros.cfg", ""),
        source.replace(
            "USER_CPPFLAGS",
            "ifdef UNCERTAIN\nLOCAL_ARCH_DEFS += -DEXTRA\nendif\nUSER_CPPFLAGS",
        ),
    ] {
        assert!(
            collect(&unknown, "arm", &dirs)
                .skipped
                .iter()
                .any(|t| t == "$(LOCAL_ARCH_DEFS)"),
            "{unknown}"
        );
    }
    assert!(
        collect(source, "arm", &crate::dirs::DirVars::default())
            .skipped
            .iter()
            .any(|t| t == "$(LOCAL_ARCH_DEFS)")
    );
}

#[test]
fn version_selected_compiler_options_preserve_both_branches_and_unknowns() {
    let dirs = dirs();
    let collect = |version: &str, op: &str, suffix: &str| {
        let mut target = target_context("arm", "raspi", "hard");
        target
            .make_variables
            .insert("TOOLS_VER".into(), version.into());
        let src = format!(
            r#"include $(SRCDIR)/config/aros.cfg
MINOR {op} $(shell echo "$(TOOLS_VER)" | cut -d"." -f2)
ifneq ($(shell [ 0$(MINOR) -ge 44 ] 2>/dev/null && echo true{suffix}),true)
LEGACY_FLAGS := -DOLD_ASSEMBLER
endif
USER_CPPFLAGS := $(LEGACY_FLAGS) -DSTABLE
"#
        );
        let (mut scope, _) = crate::make_vars::collect_vars_impl(&src, Some(&target));
        scope.bind_optional_flags(&dirs);
        super::collect_flags_at(&scope, usize::MAX)
    };
    for op in [":=", "="] {
        assert_eq!(collect("2.43", op, "").defines, ["OLD_ASSEMBLER", "STABLE"]);
        let current = collect("2.44", op, "");
        assert_eq!(current.defines, ["STABLE"]);
        assert!(current.skipped.is_empty());
        for (ver, suffix) in [
            ("2.44-rc", ""),
            ("2", ""),
            ("2.47", "; pwd"),
            ("2.4;echo 44", ""),
        ] {
            let uncertain = collect(ver, op, suffix);
            assert!(!uncertain.skipped.is_empty(), "{ver} {op} {suffix}");
            assert!(!uncertain.defines.iter().any(|s| s == "OLD_ASSEMBLER"));
        }
    }
}

#[test]
fn native_version_guards_keep_compiler_and_fetch_decisions_consistent() {
    let source = root();
    let dirs = dirs();
    for (gcc, binutils, legacy) in [("12.3.0", "2.43", true), ("16.2.0", "2.47", false)] {
        let mut target = target_context("riscv", "esp32p4", "ilp32f");
        target.toolchain = Some("gnu".into());
        target.make_variables.extend([
            ("TARGET_GCC_VER".into(), gcc.into()),
            ("TARGET_BINUTILS_VER".into(), binutils.into()),
        ]);
        for (dir, names) in [("heic", &["de265", "heif"][..]), ("jpegxl", &["jxl"][..])] {
            let file = source
                .join("workbench/classes/datatypes")
                .join(dir)
                .join("mmakefile.src");
            let parsed =
                parse_mmakefile_with_dirs_and_context(&file, &source, &dirs, &target).unwrap();
            for name in names {
                let owner = format!("linklibs-{name}-fetch");
                let fetch = parsed
                    .fetches
                    .iter()
                    .find(|f| f.name == owner)
                    .unwrap_or_else(|| {
                        panic!("{owner} missing for {gcc}: {:?}", parsed.skipped_fetches)
                    });
                let patches = &fetch.patches;
                if *name == "heif" {
                    assert!(patches.contains("-aros.diff:"), "{patches}");
                    assert_eq!(patches.contains("-aros-cxx.diff:"), legacy, "{patches}");
                } else {
                    assert_eq!(patches.contains("-aros.diff:"), legacy, "{owner} {patches}");
                }
            }
            if dir == "jpegxl" {
                assert!(
                    !parsed
                        .flags
                        .skipped
                        .iter()
                        .any(|s| s == "$(HWY_TARGET_CPPFLAGS)")
                );
                assert_eq!(
                    parsed
                        .targets
                        .iter()
                        .flat_map(|t| &t.defines)
                        .any(|d| d == "HWY_BROKEN_AVX10_2=HWY_AVX10_2"),
                    legacy
                );
            }
        }
    }
}

#[test]
fn configured_module_omits_default_archives_but_keeps_explicit_libraries() {
    let source = root();
    let dirs = dirs();
    assert!(dirs.configures_nostdlib());
    let file = source.join("workbench/network/stacks/AROSTCP/modules/admin/mmakefile.src");
    let parsed = parse_mmakefile_with_dirs_and_context(
        &file,
        &source,
        &dirs,
        &target_context("arm", "raspi", "hard"),
    )
    .unwrap();
    let module = parsed
        .targets
        .iter()
        .find(|t| t.mmake_name.ends_with("-modules-admin"))
        .unwrap();
    assert_eq!(module.spec_switches, ["static", "nostdlib"]);
    assert_eq!(module.use_libs, ["amiga", "stdc.static"]);
    assert!(!module.link_options.iter().any(|o| o == "-nostdlib"));
    assert!(
        !parsed
            .flags
            .skipped
            .iter()
            .any(|o| o == "$(NOSTDLIB_LDFLAGS)")
    );
}

#[test]
fn runtime_exclusion_requires_the_correct_declaration_and_verified_inputs() {
    for prefix in [
        "include unknown.cfg\n",
        "ifdef UNSURE\nNOSTDLIB_LDFLAGS := -static\nendif\n",
    ] {
        let parsed = fixture(
            &format!(
                r#"include $(SRCDIR)/config/aros.cfg
{prefix}USER_LDFLAGS = $(NOSTDLIB_LDFLAGS)
%build_module mmake=demo modname=demo modtype=library files="a"
"#
            ),
            true,
        );
        assert!(parsed.targets[0].spec_switches.is_empty());
        assert!(
            parsed
                .flags
                .skipped
                .iter()
                .any(|t| t == "$(NOSTDLIB_LDFLAGS)")
        );
    }
    let parsed = fixture(
        r#"USER_LDFLAGS := -nostdlib -lfoo
%build_module mmake=demo modname=demo modtype=library files="a"
%build_prog mmake=program progname=app files="b"
"#,
        true,
    );
    let module = parsed
        .targets
        .iter()
        .find(|t| t.mmake_name == "demo")
        .unwrap();
    assert_eq!(module.spec_switches, ["nostdlib"]);
    assert_eq!(module.link_options, ["-lfoo"]);
    let program = parsed
        .targets
        .iter()
        .find(|t| t.mmake_name == "program")
        .unwrap();
    assert!(program.spec_switches.is_empty());
    assert!(parsed.flags.skipped.iter().any(|t| t == "-nostdlib"));
}

#[test]
fn scalar_flag_functions_require_unambiguous_values() {
    let source = r#"VERSION := 26.3.0
ALIAS = $(VERSION)
USER_CPPFLAGS = -DMAJOR=$(firstword $(subst ., ,$(ALIAS)))
%build_prog mmake=program progname=app files="a"
"#;
    assert_eq!(fixture(source, true).targets[0].defines, ["MAJOR=26"]);
    for bad in [
        "$(shell echo 26)",
        "$(MISSING)",
        "$(ALIAS)",
        "26 -DEXTRA",
        "26\nifdef MAYBE\nVERSION := 99\nendif",
    ] {
        let parsed = fixture(&source.replace("26.3.0", bad), true);
        assert!(parsed.targets[0].defines.is_empty(), "{bad}");
        assert!(!parsed.flags.skipped.is_empty());
    }
}

#[test]
fn imported_groups_require_the_selected_language_and_assignment_boundary() {
    use crate::make_vars::collect_vars;
    let selected = |plain: &str, imported: &str| {
        super::declarations::selected_group(
            "$(GROUP)",
            &collect_vars(plain),
            usize::MAX,
            &collect_vars(imported),
            usize::MAX,
        )
    };
    let both = "USER_CFLAGS += $(GROUP)\nUSER_CXXFLAGS += $(GROUP)\n";
    let header = "GROUP := $(NOWARN_MISSING_FIELD_INITIALIZERS) $(NOWARN_FORMAT_TRUNCATION)\n";
    let flags = selected(both, &format!("{header}{both}")).unwrap();
    assert_eq!(
        flags.compile_options,
        [
            "AROS_PROBE:C:-Wno-missing-field-initializers",
            "AROS_PROBE:C:-Wno-format-truncation",
            "AROS_PROBE:CXX:-Wno-missing-field-initializers",
            "AROS_PROBE:CXX:-Wno-format-truncation",
        ]
    );
    for imported in [
        format!("{header}USER_CFLAGS += $(GROUP)\n"),
        format!("{header}{both}USER_CXXFLAGS := -DOTHER\n"),
        format!("USER_CFLAGS := $(GROUP)\n{header}USER_CXXFLAGS := $(GROUP)\n"),
        format!("GROUP := $(NOWARN_RETURN_TYPE) $(UNKNOWN)\n{both}"),
        format!("GROUP := $(CFLAGS_FUNCTION_SECTIONS)\n{both}"),
    ] {
        assert!(selected(both, &imported).is_none(), "{imported}");
    }
    assert!(
        selected(
            &format!("{both}USER_LDFLAGS = $(GROUP)\n"),
            &format!("{header}{both}")
        )
        .is_none()
    );
}

#[test]
fn static_runtime_is_bound_per_link_not_per_directory() {
    let literal = "-static-libstdc++";
    let cxx = "%build_prog mmake=cpp progname=cpp files=a cxxfiles=b";
    let c = "%build_prog mmake=plain progname=plain files=c";
    let single = fixture(&format!("USER_LDFLAGS := {literal}\n{cxx}\n"), true);
    assert_eq!(single.targets[0].spec_switches, ["static-cxx"]);
    assert!(!single.flags.skipped.iter().any(|t| t == literal));
    let mixed = fixture(&format!("USER_LDFLAGS := {literal}\n{cxx}\n{c}\n"), true);
    assert_eq!(mixed.targets[0].spec_switches, ["static-cxx"]);
    assert!(mixed.targets[1].spec_switches.is_empty());
    assert!(mixed.flags.skipped.iter().any(|t| t == literal));
    for (profile, options) in [
        (false, ""),
        (true, " -nostdlib"),
        (true, " -shared-libstdc++"),
        (true, " -stdlib=libstdc++"),
    ] {
        let input = format!("USER_LDFLAGS := {literal}{options}\n{cxx}\n");
        let rejected = fixture(&input, profile);
        assert!(
            rejected.flags.skipped.iter().any(|t| t == literal),
            "{input}"
        );
        assert!(
            !rejected.targets[0]
                .spec_switches
                .iter()
                .any(|s| s == "static-cxx")
        );
    }
}

#[test]
fn configured_cxx_requires_a_verified_standalone_variable() {
    assert!(dirs().configures_static_cxx());
    let source = "include $(SRCDIR)/config/aros.cfg\nUSER_LDFLAGS := $(TARGET_CXX_LDFLAGS)\n%build_prog mmake=cpp progname=cpp files=a cxxfiles=b\n";
    let ok = fixture(source, true);
    assert_eq!(ok.targets[0].spec_switches, ["static-cxx"]);
    assert!(
        !ok.flags
            .skipped
            .iter()
            .any(|v| v == "$(TARGET_CXX_LDFLAGS)")
    );
    for input in [
        source.replace("include $(SRCDIR)/config/aros.cfg", ""),
        source.replace("USER_LDFLAGS", "include unknown.cfg\nUSER_LDFLAGS"),
        source.replace("$(TARGET_CXX_LDFLAGS)", "$(TARGET_CXX_LDFLAGS) -lother"),
    ] {
        let bad = fixture(&input, true);
        assert!(bad.targets[0].spec_switches.is_empty());
        assert!(
            bad.flags
                .skipped
                .iter()
                .any(|v| v == "$(TARGET_CXX_LDFLAGS)")
        );
    }
}
