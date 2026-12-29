use super::*;
use crate::package::scan_prefixes;

fn layout(candidate: &Path) -> LlvmReleaseLayout {
    LlvmReleaseLayout::describe(candidate, "23.1.0").unwrap()
}

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn argument<'a>(arguments: &'a [String], name: &str) -> &'a str {
    arguments
        .iter()
        .find_map(|argument| argument.strip_prefix(&format!("{name}=")))
        .unwrap_or_else(|| panic!("missing make argument {name}"))
}

#[test]
fn unsafe_paths_and_versions_are_rejected() {
    for (candidate, version) in [
        ("relative/stage", "23.1.0"),
        ("/abs/with space", "23.1.0"),
        ("/abs/$(SHELL)", "23.1.0"),
        ("/abs/stage", "main"),
    ] {
        assert!(
            LlvmReleaseLayout::describe(Path::new(candidate), version).is_err(),
            "{candidate} {version} was accepted"
        );
    }
}

#[test]
fn compiler_options_name_no_build_path_and_no_host_library() {
    let layout = layout(Path::new("/output/stage"));
    let arguments = layout.make_arguments(&layout.all_prefix_maps("-ffile-prefix-map=/work=/w"));

    assert_eq!(argument(&arguments, "LLVM_BIN_DIR"), "bin");
    let options = argument(&arguments, "LLVM_TARGETS");
    // The target list stays the first word of upstream's own option.
    assert!(options.starts_with("$(LLVM_TARGET_CPU) -D"), "{options}");
    for expected in [
        "-DDEFAULT_SYSROOT= ",
        "-DCLANG_RESOURCE_DIR=../lib/clang/$(LLVM_VERSION)",
        "-DLLVM_ENABLE_ZLIB=OFF",
        "-DLLVM_ENABLE_LIBEDIT=OFF",
    ] {
        assert!(options.contains(expected), "missing {expected}");
    }
    assert!(!options.contains("/output/stage"));
    // Upstream's option set must survive.
    assert!(
        !arguments
            .iter()
            .any(|argument| argument.starts_with("LLVM_CMAKEOPTIONS="))
    );
}

#[test]
fn every_target_library_receives_all_prefix_maps() {
    let layout = layout(Path::new("/output/stage"));
    let maps = layout.all_prefix_maps(" -ffile-prefix-map=/work=/w ");
    assert!(maps.starts_with("-ffile-prefix-map=/work=/w -ffile-prefix-map=/output/stage="));
    assert!(maps.ends_with("-fmacro-prefix-map=/output/stage=/aros-toolchain"));

    let arguments = layout.make_arguments(&maps);
    assert_eq!(
        argument(&arguments, "LLVM_TARGET_FLAGS"),
        format!("--target=$(AROS_TARGET_CPU)-unknown-aros $(ISA_FLAGS) {maps}")
    );
    let flags = format!("\"--target=$(AROS_TARGET_CPU32)-unknown-aros -B$(AROS_LIB32) {maps}\"");
    assert_eq!(
        argument(&arguments, "LLVM_CRT_TARGET32"),
        format!("$(AROS_TARGET_CPU32) -DCMAKE_C_FLAGS={flags} -DCMAKE_CXX_FLAGS={flags}")
    );
}

#[test]
fn only_versions_with_the_umbrella_build_get_its_options() {
    for (version, expected) in [("22.1.0", false), ("23.1.0", true), ("24.0.0", true)] {
        let layout = LlvmReleaseLayout::describe(Path::new("/output/stage"), version).unwrap();
        assert_eq!(
            layout
                .make_arguments("")
                .iter()
                .any(|argument| argument.starts_with("LLVM_CONFIG_OPT=")),
            expected,
            "{version}"
        );
    }
}

#[test]
fn finalize_leaves_one_builtins_library_and_a_relocatable_cmake_package() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    for version in ["23", "23.1.0"] {
        write(
            root,
            &format!("lib/clang/{version}/lib/aros/libclang_rt.builtins-x86_64.a"),
            "builtins",
        );
    }
    write(root, "lib/clang/23.1.0/include/stddef.h", "header");
    write(
        root,
        CMAKE_CONFIG,
        "set(LLVM_TOOLS_BINARY_DIR \"${LLVM_INSTALL_PREFIX}/bin\")\n\
         set(LLVM_DEFAULT_EXTERNAL_LIT \"/work/build/bin/llvm-lit\")\n\
         set(LLVM_LIT_ARGS \"-sv\")\n",
    );

    layout(root).finalize().unwrap();
    // A resumed build finalizes nothing twice, but must be able to.
    layout(root).finalize().unwrap();

    assert!(!root.join("lib/clang/23").exists());
    assert!(
        root.join("lib/clang/23.1.0/lib/aros/libclang_rt.builtins-x86_64.a")
            .is_file()
    );
    assert_eq!(
        fs::read_to_string(root.join(CMAKE_CONFIG)).unwrap(),
        "set(LLVM_TOOLS_BINARY_DIR \"${LLVM_INSTALL_PREFIX}/bin\")\n\
         set(LLVM_DEFAULT_EXTERNAL_LIT \"\")\n\
         set(LLVM_LIT_ARGS \"-sv\")\n"
    );
    scan_prefixes(root, &[PathBuf::from("/work/build")]).unwrap();
}

#[test]
fn finalize_refuses_an_unexpected_default_resource_directory() {
    for (relative, content) in [
        ("include/stddef.h", "header"),
        ("lib/linux/libclang_rt.builtins-x86_64.a", "builtins"),
        ("lib/aros/libclang_rt.builtins-x86_64.a", "other builtins"),
        ("lib/aros/libclang_rt.builtins-i386.a", "builtins"),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        write(
            root,
            "lib/clang/23.1.0/lib/aros/libclang_rt.builtins-x86_64.a",
            "builtins",
        );
        write(
            root,
            "lib/clang/23/lib/aros/libclang_rt.builtins-x86_64.a",
            "builtins",
        );
        write(root, &format!("lib/clang/23/{relative}"), content);

        assert!(layout(root).finalize().is_err(), "{relative} was accepted");
        assert!(root.join("lib/clang/23").join(relative).is_file());
    }
}
