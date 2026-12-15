use crate::{
    ast::ParsedMmakefile,
    parser::{parse_mmakefile_with_dirs, parse_mmakefile_with_dirs_and_context},
    testing::{dirs, root, target_context, TempTree},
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
        assert!(parsed
            .flags
            .skipped
            .iter()
            .any(|s| s.contains("UNSUPPORTED_EARLY")));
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
        assert!(second
            .arch_defines
            .iter()
            .any(|(tag, d)| tag == "arm" && d == "ONLY_ARM"));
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
    assert!(net
        .targets
        .windows(2)
        .all(|pair| pair[0].defines == pair[1].defines));
}
