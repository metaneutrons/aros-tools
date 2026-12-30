use super::*;

fn source_root() -> PathBuf {
    let configured = std::env::var_os("AROS_TEST_SOURCE_ROOT").unwrap_or_else(|| {
        panic!("AROS_TEST_SOURCE_ROOT must name the AROS checkout used by source-contract tests")
    });
    PathBuf::from(configured)
        .canonicalize()
        .expect("AROS_TEST_SOURCE_ROOT must resolve to a directory")
}

fn declaration(file: &str, macro_name: &str) -> Declaration {
    Declaration {
        mmake: "test-target".to_owned(),
        macro_name: macro_name.to_owned(),
        file: file.to_owned(),
        arguments: "mmake=test-target".to_owned(),
    }
}

#[test]
fn architecture_scope_matches_cmake_compatible_cpu_directories() {
    let x86 = ArchitectureScope::new("x86_64", "pc");
    assert!(x86.source_dirs.contains("all-native"));
    assert!(x86.source_dirs.contains("i386-all"));
    assert!(x86.source_dirs.contains("i386-native"));
    assert!(x86.source_dirs.contains("i386-pc"));
    assert!(x86.source_dirs.contains("x86_64-pc"));
    assert!(x86.source_dirs.contains("all-pc"));
    assert!(!x86.source_dirs.contains("arm-native"));
    assert!(!x86.source_dirs.contains("all-all"));

    let aarch64 = ArchitectureScope::new("aarch64", "raspi");
    assert!(aarch64.source_dirs.contains("arm-all"));
    assert!(aarch64.source_dirs.contains("arm-native"));
    assert!(aarch64.source_dirs.contains("arm-raspi"));
    assert!(aarch64.source_dirs.contains("aarch64-raspi"));
    assert!(!aarch64.source_dirs.contains("i386-all"));

    let riscv64 = ArchitectureScope::new("riscv64", "opensbi");
    assert!(riscv64.source_dirs.contains("riscv-all"));
    assert!(riscv64.source_dirs.contains("riscv-native"));
    assert!(riscv64.source_dirs.contains("riscv-opensbi"));
    assert!(riscv64.source_dirs.contains("riscv64-opensbi"));
}

#[test]
fn architecture_scope_uses_the_narrower_cmake_package_set() {
    let scope = ArchitectureScope::new("x86_64", "pc");
    assert!(scope.declaration_is_eligible(&declaration(
        "arch/i386-pc/drivers/mmakefile.src",
        "build_module"
    )));
    assert!(!scope.declaration_is_eligible(&declaration(
        "arch/i386-pc/boot/mmakefile.src",
        "make_package"
    )));
    assert!(scope.declaration_is_eligible(&declaration(
        "arch/x86_64-pc/boot/mmakefile.src",
        "make_package"
    )));
    assert!(scope.declaration_is_eligible(&declaration(
        "arch/all-pc/boot/mmakefile.src",
        "link_kickstart"
    )));
}

#[test]
fn architecture_scope_keeps_common_files_and_rejects_unknown_arch_paths() {
    let scope = ArchitectureScope::new("arm", "raspi");
    assert!(scope.declaration_is_eligible(&declaration("rom/exec/mmakefile.src", "build_module")));
    assert!(scope.declaration_is_eligible(&declaration(
        "arch\\arm-native\\kernel\\mmakefile.src",
        "build_module"
    )));
    assert!(!scope.declaration_is_eligible(&declaration(
        "arch/.unmaintained/m68k-pp-native/mmakefile.src",
        "build_module"
    )));
    assert!(
        !scope.declaration_is_eligible(&declaration("arch/all-all/mmakefile.src", "build_module"))
    );
    assert!(!scope.declaration_is_eligible(&declaration("arch/mmakefile.src", "build_module")));
}

#[test]
fn architecture_cli_requires_a_complete_pair_and_validates_profile() {
    let ok = Args::try_parse_from([
        "aros-verify",
        "--generated",
        "generated.cmake",
        "--work",
        "verify",
        "--cpu",
        "x86_64",
        "--platform",
        "pc",
        "--toolchain",
        "llvm",
        "--bootloader",
        "grub2gfx",
        "--profile",
        "architecture",
    ])
    .unwrap();
    validate_profile_arguments(&ok).unwrap();
    assert_eq!(ok.cpu.as_deref(), Some("x86_64"));
    assert_eq!(ok.platform.as_deref(), Some("pc"));
    assert_eq!(ok.profile, Some(Profile::Architecture));

    assert!(
        Args::try_parse_from([
            "aros-verify",
            "--generated",
            "generated.cmake",
            "--work",
            "verify",
            "--cpu",
            "x86_64",
        ])
        .is_err()
    );
    let incomplete_profile = Args::try_parse_from([
        "aros-verify",
        "--generated",
        "generated.cmake",
        "--work",
        "verify",
        "--cpu",
        "x86_64",
        "--platform",
        "pc",
    ])
    .unwrap();
    assert!(validate_profile_arguments(&incomplete_profile).is_err());
    assert!(
        Args::try_parse_from([
            "aros-verify",
            "--generated",
            "generated.cmake",
            "--work",
            "verify",
            "--cpu",
            "x86_64",
            "--platform",
            "pc",
            "--profile",
            "core",
        ])
        .is_err()
    );
}

#[test]
fn architecture_report_key_is_stable_and_path_safe() {
    let scope = ArchitectureScope::new("x86_64", "pc");
    assert_eq!(scope.key(), "architecture-x86_64-pc");
    assert!(parse_arch_component("../pc").is_err());
    assert!(parse_arch_component("aarch64").is_ok());
}

#[test]
fn legacy_grub_is_inactive_only_for_an_explicit_non_grub_profile() {
    let declaration = Declaration {
        mmake: "grub".to_owned(),
        macro_name: "build_with_configure".to_owned(),
        file: LEGACY_GRUB_FILE.to_owned(),
        arguments: LEGACY_GRUB_ARGUMENTS.to_owned(),
    };
    let grub2 = ArchitectureScope::with_configuration("x86_64", "pc", "llvm", "grub2gfx");
    let grub = ArchitectureScope::with_configuration("x86_64", "pc", "llvm", "grub");
    assert!(is_inactive_profile_declaration(&declaration, Some(&grub2)));
    assert!(!is_inactive_profile_declaration(&declaration, Some(&grub)));

    let mut drifted = declaration;
    drifted.arguments.push_str(" unexpected=yes");
    assert!(!is_inactive_profile_declaration(&drifted, Some(&grub2)));
}

#[test]
fn manual_hiddstubs_contract_is_admitted_and_drift_fails_closed() {
    let dir =
        std::env::temp_dir().join(format!("aros-verify-test-hiddstubs-{}", std::process::id()));
    let compiler = dir.join("compiler/libhiddstubs");
    fs::create_dir_all(&compiler).unwrap();
    let source = "#MM- linklibs : linklibs-hiddstubs\n\
                      #MM- linklibs-hiddstubs: linklibs-hidd-stubs\n\
                      HIDD_LIB := $(AROS_LIB)/libhiddstubs.a\n\
                      HIDD_STUBS_OBJ := $(strip $(call WILDCARD, $(GENDIR)/lib/hidd/*.o))\n\
                      #MM\n\
                      linklibs-hiddstubs: $(HIDD_LIB)\n\
                      $(HIDD_LIB) : $(HIDD_STUBS_OBJ)\n\
                      \t%mklib_q from=$^\n";
    fs::write(compiler.join("mmakefile.src"), source).unwrap();
    let declarations = collect_manual_aggregate_declarations(&dir).unwrap();
    assert_eq!(declarations.len(), 1);
    assert_eq!(declarations[0].mmake, "linklibs-hiddstubs");

    fs::write(
        compiler.join("mmakefile.src"),
        source.replace("%mklib_q from=$^", "%mklib_q from=$^ extra=yes"),
    )
    .unwrap();
    assert!(
        collect_manual_aggregate_declarations(&dir)
            .unwrap()
            .is_empty()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn profile_declarations_follow_make_conditionals_without_guessing_unknowns() {
    let dir = std::env::temp_dir().join(format!(
        "aros-verify-test-conditional-profile-{}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("mmakefile.src");
    fs::write(
        &file,
        "ifneq ($(AROS_TARGET_CPU32),)\n\
             %build_linklib mmake=cpu32 libname=cpu32 files=cpu32\n\
             endif\n\
             ifeq ($(AROS_TARGET_CPU),x86_64)\n\
             %build_prog mmake=x86 progname=x86 files=x86\n\
             else ifneq (,$(filter arm aarch64,$(AROS_TARGET_CPU)))\n\
             %build_prog mmake=arm-family progname=arm-family files=arm-family\n\
             endif\n\
             SELECTED := $(AROS_TARGET_CPU)\n\
             ifeq ($(findstring arm,$(SELECTED)),arm)\n\
             %build_prog mmake=arm-spelling progname=arm-spelling files=arm-spelling\n\
             endif\n\
             ifeq ($(EXTERNAL_SWITCH),yes)\n\
             %build_prog mmake=unresolved progname=unresolved files=unresolved\n\
             endif\n",
    )
    .unwrap();

    let ids = |scope: &ArchitectureScope| -> BTreeSet<String> {
        collect_declarations_for_profile(&dir, std::slice::from_ref(&file), scope)
            .unwrap()
            .into_iter()
            .map(|declaration| declaration.mmake)
            .collect()
    };
    assert_eq!(
        ids(&ArchitectureScope::new("x86_64", "pc")),
        BTreeSet::from([
            "cpu32".to_owned(),
            "unresolved".to_owned(),
            "x86".to_owned()
        ])
    );
    assert_eq!(
        ids(&ArchitectureScope::new("arm", "raspi")),
        BTreeSet::from([
            "arm-family".to_owned(),
            "arm-spelling".to_owned(),
            "unresolved".to_owned(),
        ])
    );
    assert_eq!(
        ids(&ArchitectureScope::new("aarch64", "raspi")),
        BTreeSet::from(["arm-family".to_owned(), "unresolved".to_owned()])
    );

    // No profile means the historic global inventory: every textual
    // declaration remains visible, including mutually exclusive branches.
    assert_eq!(collect_declarations(&dir, &[file]).unwrap().len(), 5);
    fs::remove_dir_all(dir).unwrap();
}

/// AROS keeps its translations in submodules, and 71 of the tree's
/// mmakefiles live there. A checkout without them yields a smaller
/// inventory than the counts below, so say that rather than compare against
/// a different tree.
fn require_translation_submodules(root: &Path) {
    assert!(
        root.join("rom/dos/catalogs/mmakefile.src").exists(),
        "the translation submodules are not checked out"
    );
}

fn eligible_declarations(
    root: &Path,
    files: &[PathBuf],
    scope: &ArchitectureScope,
    conditional: bool,
) -> Vec<Declaration> {
    let declarations = if conditional {
        collect_declarations_for_profile(root, files, scope)
    } else {
        collect_declarations(root, files)
    }
    .unwrap();
    declarations
        .into_iter()
        .filter(|declaration| scope.declaration_is_eligible(declaration))
        .collect()
}

fn eligible_ids(
    root: &Path,
    files: &[PathBuf],
    scope: &ArchitectureScope,
    conditional: bool,
) -> BTreeSet<String> {
    eligible_declarations(root, files, scope, conditional)
        .into_iter()
        .map(|declaration| declaration.mmake)
        .collect()
}

/// Every declaration of the tree as `(file, macro, mmake)`, read without the
/// collector under test: with a walk of its own and plain word splitting.
fn declarations_read_independently(root: &Path) -> BTreeSet<(String, String, String)> {
    let mut directories = vec![root.to_path_buf()];
    let mut found = BTreeSet::new();
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                directories.push(path);
            } else if entry.file_name() == "mmakefile.src" {
                let file = path.strip_prefix(root).unwrap().to_str().unwrap();
                let text = String::from_utf8_lossy(&fs::read(&path).unwrap()).replace("\\\n", "");
                for line in text.lines() {
                    let mut words = line.split_whitespace();
                    let Some(name) = words.next().and_then(|word| word.strip_prefix('%')) else {
                        continue;
                    };
                    if !name.starts_with("build_")
                        && !matches!(name, "make_package" | "link_kickstart")
                    {
                        continue;
                    }
                    if let Some(id) = words.find_map(|word| word.strip_prefix("mmake=")) {
                        found.insert((file.to_owned(), name.to_owned(), id.to_owned()));
                    }
                }
            }
        }
    }
    found
}

/// The IDs a target may build: everything outside `arch/` and the named
/// `arch/` directories, whose packages count only for `packages`.
fn ids_in_directories(
    declarations: &BTreeSet<(String, String, String)>,
    sources: &[&str],
    packages: &[&str],
) -> BTreeSet<String> {
    declarations
        .iter()
        .filter(|(file, name, _)| {
            let Some(below) = file.strip_prefix("arch/") else {
                return true;
            };
            let directory = below.split('/').next().unwrap();
            if name == "make_package" || name == "link_kickstart" {
                packages.contains(&directory)
            } else {
                sources.contains(&directory)
            }
        })
        .map(|(_, _, id)| id.clone())
        .collect()
}

// These inventories do not depend on the provisioning classification, so they
// are a test of their own. They are compared with an independent reading of
// the same tree, which keeps the check exact when the tree changes.
#[test]
fn architecture_denominators_match_an_independent_reading() {
    let root = source_root();
    require_translation_submodules(&root);
    let files = find_mmakefiles(&root).unwrap();
    let ids = |scope: &ArchitectureScope, conditional: bool| -> BTreeSet<String> {
        eligible_ids(&root, &files, scope, conditional)
    };

    let x86 = ArchitectureScope::new("x86_64", "pc");
    let arm = ArchitectureScope::new("arm", "raspi");
    let aarch64 = ArchitectureScope::new("aarch64", "raspi");
    let global: BTreeSet<String> = collect_declarations(&root, &files)
        .unwrap()
        .into_iter()
        .map(|declaration| declaration.mmake)
        .collect();

    let declared = declarations_read_independently(&root);
    assert!(declared.len() > 1000, "{}", declared.len());
    assert_eq!(
        global,
        declared.iter().map(|(_, _, id)| id.clone()).collect()
    );
    for (scope, sources, packages) in [
        (
            &x86,
            &[
                "all-native",
                "all-pc",
                "i386-all",
                "i386-native",
                "i386-pc",
                "x86_64-all",
                "x86_64-native",
                "x86_64-pc",
            ][..],
            &[
                "all-native",
                "all-pc",
                "x86_64-all",
                "x86_64-native",
                "x86_64-pc",
            ][..],
        ),
        (
            &arm,
            &[
                "all-native",
                "all-raspi",
                "arm-all",
                "arm-native",
                "arm-raspi",
            ],
            &[
                "all-native",
                "all-raspi",
                "arm-all",
                "arm-native",
                "arm-raspi",
            ],
        ),
        (
            &aarch64,
            &[
                "aarch64-all",
                "aarch64-native",
                "aarch64-raspi",
                "all-native",
                "all-raspi",
                "arm-all",
                "arm-native",
                "arm-raspi",
            ],
            &[
                "aarch64-all",
                "aarch64-native",
                "aarch64-raspi",
                "all-native",
                "all-raspi",
            ],
        ),
    ] {
        assert_eq!(
            ids(scope, false),
            ids_in_directories(&declared, sources, packages)
        );
    }

    let x86_removed: BTreeSet<String> = ids(&x86, false)
        .difference(&ids(&x86, true))
        .cloned()
        .collect();
    let arm_removed: BTreeSet<String> = ids(&arm, false)
        .difference(&ids(&arm, true))
        .cloned()
        .collect();
    let aarch64_removed: BTreeSet<String> = ids(&aarch64, false)
        .difference(&ids(&aarch64, true))
        .cloned()
        .collect();
    // next 4f1fb83ef7 includes ARemOteS on all three architectures.
    assert!(global.contains("workbench-tools-aremotes"));
    for scope in [&x86, &arm, &aarch64] {
        assert!(ids(scope, true).contains("workbench-tools-aremotes"));
    }
    assert!(global.contains("test-library-dummytest_auto"));
    assert!(global.contains("mesa3d-linklib-galliumvm"));
    assert!(ids(&x86, true).contains("kernel-hidd-pci-pcivmd"));
    for tool in ["ddcprobe", "dispdump", "modetest", "phytest", "pvtest"] {
        let id = format!("raspi-{tool}");
        assert!(ids(&aarch64, true).contains(&id));
        assert!(!ids(&arm, true).contains(&id));
    }

    assert_eq!(
        arm_removed,
        BTreeSet::from([
            "crosstools-compiler-rt32".to_owned(),
            "linklibs-amiga32".to_owned(),
            "linklibs-arossupport32".to_owned(),
            "linklibs-autoinit32".to_owned(),
            "tools-nvs-esp32p4-riscv".to_owned(),
        ])
    );
    assert_eq!(aarch64_removed, arm_removed);
    // The 32-bit companions belong to x86-64; the ESP32-P4 tool to no PC.
    assert_eq!(
        x86_removed,
        BTreeSet::from(["tools-nvs-esp32p4-riscv".to_owned()])
    );
}

// The other half: what the provisioning classification takes out of the
// target obligations. This one does depend on the audited fingerprints, so
// it says so in its own failure rather than taking other assertions down
// with it.
#[test]
fn toolchain_provisioning_splits_the_target_obligations() {
    let root = source_root();
    require_translation_submodules(&root);
    let files = find_mmakefiles(&root).unwrap();
    let context = detect_toolchain_provisioning_context(&root).unwrap();
    assert!(
        context.llvm,
        "the LLVM provisioning boundary is no longer structurally valid; \
             the five LLVM provisioning declarations have been returned to the \
             ordinary target coverage gate"
    );
    let target_ids = |scope: &ArchitectureScope| -> BTreeSet<String> {
        eligible_declarations(&root, &files, scope, true)
            .into_iter()
            .filter(|declaration| !is_toolchain_provisioning_declaration(declaration, context))
            .map(|declaration| declaration.mmake)
            .collect()
    };
    let provisioning_ids = |scope: &ArchitectureScope| -> BTreeSet<String> {
        eligible_declarations(&root, &files, scope, true)
            .into_iter()
            .filter(|declaration| is_toolchain_provisioning_declaration(declaration, context))
            .map(|declaration| declaration.mmake)
            .collect()
    };

    let x86 = ArchitectureScope::new("x86_64", "pc");
    let arm = ArchitectureScope::new("arm", "raspi");
    let aarch64 = ArchitectureScope::new("aarch64", "raspi");
    let global_declarations = collect_declarations(&root, &files).unwrap();
    let global_target: BTreeSet<String> = global_declarations
        .iter()
        .filter(|declaration| !is_toolchain_provisioning_declaration(declaration, context))
        .map(|declaration| declaration.mmake.clone())
        .collect();
    let global_provisioning: BTreeSet<String> = global_declarations
        .iter()
        .filter(|declaration| is_toolchain_provisioning_declaration(declaration, context))
        .map(|declaration| declaration.mmake.clone())
        .collect();

    for id in ["test-crt-posixc-randomhold", "workbench-classes-zune-ruler"] {
        assert!(global_target.contains(id));
    }
    assert!(global_target.contains("workbench-tools-aremotes"));
    // The classification only splits the inventory; no ID is lost or doubled.
    for scope in [&x86, &arm, &aarch64] {
        let (target, provisioning) = (target_ids(scope), provisioning_ids(scope));
        assert!(target.is_disjoint(&provisioning));
        assert_eq!(
            &target | &provisioning,
            eligible_ids(&root, &files, scope, true)
        );
    }
    assert!(global_target.contains("mesa3d-linklib-galliumvm"));
    let common_provisioning = BTreeSet::from([
        "crosstools-compiler-rt".to_owned(),
        "crosstools-libunwind".to_owned(),
        "crosstools-llvm-runtimes".to_owned(),
        "crosstools-llvm-toolchain".to_owned(),
    ]);
    let mut x86_provisioning = common_provisioning.clone();
    x86_provisioning.insert("crosstools-compiler-rt32".to_owned());
    assert_eq!(global_provisioning, x86_provisioning);
    assert_eq!(provisioning_ids(&x86), x86_provisioning);
    assert_eq!(provisioning_ids(&arm), common_provisioning);
    assert_eq!(provisioning_ids(&aarch64), common_provisioning);
    // GCC libatomic is a target-side link library in next. Keep it in every
    // target denominator; it is not part of LLVM host-tool provisioning.
    assert!(global_target.contains("tools-crosstools-gcc-libatomic"));
    assert!(!global_provisioning.contains("tools-crosstools-gcc-libatomic"));
    for inventory in [target_ids(&x86), target_ids(&arm), target_ids(&aarch64)] {
        assert!(inventory.contains("test-library-dummytest_auto"));
        assert!(inventory.contains("mesa3d-linklib-galliumvm"));
        assert!(inventory.contains("workbench-tools-aremotes"));
        assert!(inventory.contains("tools-crosstools-gcc-libatomic"));
    }
}

#[test]
fn llvm_provisioning_context_is_structural_not_pinned() {
    let root = source_root();
    let mmake = read_source(&root.join(LLVM_PROVISIONING_FILE)).unwrap();
    let make_config = read_source(&root.join("config/make.cfg.in")).unwrap();
    let cmake_lists = aros_cmake_engine::file("CMakeLists.txt").unwrap();

    assert!(llvm_provisioning_context_matches_sources(
        &mmake,
        &make_config,
        cmake_lists,
    ));
    assert!(llvm_provisioning_context_matches_sources(
        &format!("{mmake}\nUNRELATED_RELEASE_SETTING := changed\n"),
        &make_config,
        cmake_lists,
    ));
}

#[test]
fn llvm_provisioning_contract_mutations_fail_closed() {
    let root = source_root();
    let mmake = read_source(&root.join(LLVM_PROVISIONING_FILE)).unwrap();
    let make_config = read_source(&root.join("config/make.cfg.in")).unwrap();
    let cmake_lists = aros_cmake_engine::file("CMakeLists.txt").unwrap();
    assert!(llvm_provisioning_context_matches_sources(
        &mmake,
        &make_config,
        cmake_lists,
    ));

    let assert_context_rejected = |mmake: &str, make_config: &str, cmake_lists: &str| {
        assert!(!llvm_provisioning_context_matches_sources(
            mmake,
            make_config,
            cmake_lists,
        ));
    };
    for (needle, replacement) in [
        (
            "$(PORTSDIR)/llvm/llvm-project/$(LLVM_PROJECT_ARCHBASE)",
            "$(HOSTDIR)/llvm",
        ),
        (
            "ifeq ($(TARGET_LLVM_RUNTIMES_STYLE),umbrella)",
            "ifeq ($(TARGET_LLVM_RUNTIMES_STYLE),separate)",
        ),
        (
            "$(LLVM_TARGET_PROJECT_SRCDIR)/compiler-rt",
            "$(LLVM_TARGET_PROJECT_SRCDIR)/other",
        ),
        (
            "$(LLVM_TARGET_PROJECT_SRCDIR)/runtimes",
            "$(LLVM_TARGET_PROJECT_SRCDIR)/other",
        ),
        (
            "COMPILER_RT_LINKLIB_SRCDIR   := $(COMPILER_RT_BUILDBASE)",
            "COMPILER_RT_LINKLIB_SRCDIR   := $(HOSTDIR)/other",
        ),
        (
            "LLVM_RUNTIMES_LINKLIB_SRCDIR := $(MONOTREE_BUILDBASE)/runtimes",
            "LLVM_RUNTIMES_LINKLIB_SRCDIR := $(HOSTDIR)/other",
        ),
    ] {
        assert!(
            mmake.contains(needle),
            "missing selector mutation anchor: {needle}"
        );
        assert_context_rejected(
            &mmake.replace(needle, replacement),
            &make_config,
            cmake_lists,
        );
    }
    for variable in [
        "LLVM_TARGET_PROJECT_SRCDIR",
        "COMPILER_RT_LINKLIB_SRCDIR",
        "LLVM_RUNTIMES_LINKLIB_SRCDIR",
    ] {
        for assignment in [
            format!("{variable} := /unexpected/reassignment"),
            format!("{variable}=/unexpected/reassignment"),
            format!("override {variable} := /unexpected/reassignment"),
            format!("export {variable}=/unexpected/reassignment"),
            format!("private {variable} += /unexpected/reassignment"),
            format!("crosstools-compiler-rt: {variable} := /unexpected/reassignment"),
            format!(
                "crosstools-compiler-rt: private export {variable} ?= /unexpected/reassignment"
            ),
            format!("define {variable}\n/unexpected/reassignment\nendef"),
            format!("undefine {variable}"),
        ] {
            assert_context_rejected(
                &format!("{mmake}\n{assignment}\n"),
                &make_config,
                cmake_lists,
            );
        }
    }
    assert_context_rejected(
        &mmake.replace(
            "LLVM_BUILD_BINDIR:=$(CROSSTOOLSDIR)/bin",
            "LLVM_BUILD_BINDIR:=$(HOSTDIR)/bin",
        ),
        &make_config,
        cmake_lists,
    );
    assert!(mmake.contains(LLVM_DEFAULT_SYSROOT_OPTION));
    assert_context_rejected(
        &mmake.replace(
            LLVM_DEFAULT_SYSROOT_OPTION,
            "-DDEFAULT_SYSROOT=\"/unexpected/sysroot\"",
        ),
        &make_config,
        cmake_lists,
    );
    for mutation in [
        format!("{mmake}\nLLVM_CMAKEOPTIONS += {LLVM_DEFAULT_SYSROOT_OPTION}\n"),
        format!("{mmake}\noverride LLVM_CMAKEOPTIONS := {LLVM_DEFAULT_SYSROOT_OPTION}\n"),
        format!(
            "{mmake}\noverride LLVM_CMAKEOPTIONS := -DDEFAULT_SYSROOT=\"/unexpected/sysroot\"\n"
        ),
        format!("{mmake}\nundefine LLVM_CMAKEOPTIONS\n"),
    ] {
        assert_context_rejected(&mutation, &make_config, cmake_lists);
    }
    assert_context_rejected(
        &mmake,
        &make_config.replace("@AROS_CROSSTOOLSDIR@", "${AROS_BUILD_DIR}/toolchain"),
        cmake_lists,
    );
    assert_context_rejected(
        &mmake,
        &make_config,
        &cmake_lists.replace(
            "set(CMAKE_SYSTEM_NAME Generic)",
            "set(CMAKE_SYSTEM_NAME Darwin)",
        ),
    );
    assert_context_rejected(
        &mmake,
        &make_config,
        &cmake_lists.replace("project(AROS-Engine", "project(AROS-Other"),
    );

    let declarations = collect_declarations(
        &root,
        std::slice::from_ref(&root.join(LLVM_PROVISIONING_FILE)),
    )
    .unwrap();
    let context = ToolchainProvisioningContext { llvm: true };
    for (target, selector) in [
        ("crosstools-libunwind", "$(LIBUNWIND_BUILDBASE)"),
        (
            "crosstools-llvm-runtimes",
            "$(LLVM_RUNTIMES_LINKLIB_SRCDIR)",
        ),
        ("crosstools-compiler-rt", "$(COMPILER_RT_LINKLIB_SRCDIR)"),
        ("crosstools-compiler-rt32", "$(COMPILER_RT_LINKLIB_SRCDIR)"),
        ("crosstools-llvm-toolchain", "$(LLVM_BUILDBASE)"),
    ] {
        let declaration = declarations
            .iter()
            .find(|declaration| declaration.mmake == target)
            .unwrap();
        assert!(
            is_toolchain_provisioning_declaration(declaration, context),
            "{target}"
        );
        let mut mutated = declaration.clone();
        mutated.arguments = mutated.arguments.replace(selector, "$(HOSTDIR)/unexpected");
        assert!(
            !is_toolchain_provisioning_declaration(&mutated, context),
            "{target}"
        );
    }
    for (needle, replacement) in [
        ("compiler=host", "compiler=target"),
        (
            "prefix=\"$(CROSSTOOLSDIR)\"",
            "prefix=\"$(AROS_DEVELOPER)\"",
        ),
        ("usecppflags=no", "usecppflags=yes"),
    ] {
        let mut declaration = declarations
            .iter()
            .find(|declaration| declaration.mmake == "crosstools-compiler-rt")
            .unwrap()
            .clone();
        declaration.arguments = declaration.arguments.replace(needle, replacement);
        assert!(!is_toolchain_provisioning_declaration(
            &declaration,
            context
        ));
        // With no generated target, falling out of the provisioning
        // contract makes this an ordinary missing target again.
        let inventory = [&declaration];
        let (provisioning, target_graph) = split_toolchain_provisioning(&inventory, context);
        assert!(provisioning.is_empty());
        assert_eq!(target_graph[0].mmake, "crosstools-compiler-rt");
    }

    let gnu_declarations = collect_declarations(
        &root,
        std::slice::from_ref(&root.join("tools/crosstools/gnu/mmakefile.src")),
    )
    .unwrap();
    let libatomic = gnu_declarations
        .iter()
        .find(|declaration| declaration.mmake == "tools-crosstools-gcc-libatomic")
        .unwrap();
    assert_eq!(libatomic.file, "tools/crosstools/gnu/mmakefile.src");
    assert_eq!(libatomic.macro_name, "build_with_configure");
    assert_eq!(
        libatomic.arguments,
        "mmake=tools-crosstools-gcc-libatomic srcdir=\"$(LIBATOMIC_SRCDIR)\" prefix=\"$(AROS_DEVELOPER)\" basedir= gendir=\"$(LIBATOMIC_OBJDIR)\" extraoptions=\"$(LIBATOMIC_OPTS)\" install_env=\"$(LIBATOMIC_ENV)\""
    );
    assert!(!is_toolchain_provisioning_declaration(libatomic, context));
}

#[test]
fn finds_and_scans_both_mmakefile_names() {
    let dir = std::env::temp_dir().join(format!(
        "aros-verify-test-mmakefiles-{}",
        std::process::id()
    ));
    let nested = dir.join("nested");
    fs::create_dir_all(&nested).unwrap();
    fs::write(dir.join("mmakefile"), "%build_prog mmake=plain\n").unwrap();
    fs::write(nested.join("mmakefile.src"), "%build_prog mmake=with-src\n").unwrap();
    fs::write(dir.join("mmakefile.txt"), "%build_prog mmake=ignored\n").unwrap();

    let files = find_mmakefiles(&dir).unwrap();
    let relative: Vec<String> = files
        .iter()
        .map(|file| {
            file.strip_prefix(&dir)
                .unwrap()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    assert_eq!(relative, ["mmakefile", "nested/mmakefile.src"]);

    let declarations = collect_declarations(&dir, &files).unwrap();
    let ids: BTreeSet<&str> = declarations
        .iter()
        .map(|declaration| declaration.mmake.as_str())
        .collect();
    assert_eq!(ids, BTreeSet::from(["plain", "with-src"]));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn source_walk_read_dir_failure_is_not_an_empty_inventory() {
    let root = tempfile::tempdir().unwrap();
    let error = find_mmakefiles_with(root.path(), |_directory| {
        Err::<fs::ReadDir, _>(std::io::Error::other("injected read_dir failure"))
    })
    .unwrap_err();

    assert_eq!(error.phase, CoverageReadPhase::DirectoryRead);
    assert_eq!(error.path, root.path());
    assert!(error.to_string().contains("injected read_dir failure"));
}

#[test]
fn source_walk_dir_entry_failure_is_not_discarded() {
    let root = tempfile::tempdir().unwrap();
    let error = find_mmakefiles_with(root.path(), |_directory| {
        Ok(vec![Err::<fs::DirEntry, _>(std::io::Error::other(
            "injected directory entry failure",
        ))])
    })
    .unwrap_err();

    assert_eq!(error.phase, CoverageReadPhase::DirectoryEntryRead);
    assert_eq!(error.path, root.path());
    assert!(
        error
            .to_string()
            .contains("injected directory entry failure")
    );
}

#[cfg(unix)]
#[test]
fn source_walk_rejects_a_symlinked_mmakefile_without_following_it() {
    use std::os::unix::fs::symlink;

    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("target");
    fs::write(&target, "%build_prog mmake=hidden\n").unwrap();
    let link = root.path().join("mmakefile.src");
    symlink(&target, &link).unwrap();

    let error = find_mmakefiles(root.path()).unwrap_err();
    assert_eq!(error.phase, CoverageReadPhase::UnsafeNode);
    assert_eq!(error.path, link);
}

#[test]
fn declaration_read_failure_cannot_remove_a_discovered_source_from_coverage() {
    let root = tempfile::tempdir().unwrap();
    let mmakefile = root.path().join("mmakefile.src");
    fs::write(&mmakefile, "%build_prog mmake=expected\n").unwrap();
    let files = find_mmakefiles(root.path()).unwrap();
    fs::remove_file(&mmakefile).unwrap();
    fs::create_dir(&mmakefile).unwrap();

    let error = collect_declarations(root.path(), &files).unwrap_err();
    assert_eq!(error.phase, CoverageReadPhase::DeclarationRead);
    assert_eq!(error.path, mmakefile);
}

#[test]
fn reference_shape_read_failure_cannot_become_an_empty_shape_map() {
    let root = tempfile::tempdir().unwrap();
    let expansion = root.path().join("expanded.mk");
    fs::create_dir(&expansion).unwrap();

    let error = collect_shapes(&[("expected".to_owned(), expansion.clone())]).unwrap_err();
    assert_eq!(error.phase, CoverageReadPhase::ReferenceShapeRead);
    assert_eq!(error.path, expansion);
}

#[test]
fn cache_timestamp_must_be_newer_than_every_input() {
    let base = std::time::SystemTime::UNIX_EPOCH;
    let one = base + std::time::Duration::from_secs(1);
    let two = base + std::time::Duration::from_secs(2);
    let three = base + std::time::Duration::from_secs(3);

    assert!(timestamps_are_fresh(three, &[one, two]));
    assert!(!timestamps_are_fresh(two, &[one, two]));
    assert!(!timestamps_are_fresh(two, &[three]));
}

#[test]
fn discovers_recursive_genmf_template_dependencies() {
    let dir = std::env::temp_dir().join(format!(
        "aros-verify-test-genmf-dependencies-{}",
        std::process::id()
    ));
    let config = dir.join("config");
    let tools = dir.join("tools/genmf");
    fs::create_dir_all(&config).unwrap();
    fs::create_dir_all(&tools).unwrap();
    fs::write(
        config.join("make.tmpl"),
        "%include make-cmake.tmpl\n%include \"make-meson.tmpl\"\n",
    )
    .unwrap();
    fs::write(
        config.join("make-cmake.tmpl"),
        "%include make-common.tmpl\n",
    )
    .unwrap();
    fs::write(config.join("make-meson.tmpl"), "").unwrap();
    fs::write(config.join("make-common.tmpl"), "").unwrap();
    fs::write(tools.join("genmf.py"), "").unwrap();

    let relative: Vec<String> = genmf_dependency_files(&dir)
        .iter()
        .map(|path| {
            path.strip_prefix(&dir)
                .unwrap()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    assert_eq!(
        relative,
        [
            "config/make-cmake.tmpl",
            "config/make-common.tmpl",
            "config/make-meson.tmpl",
            "config/make.tmpl",
            "tools/genmf/genmf.py",
        ]
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn genmf_failure_report_is_sorted_deduplicated_and_cleared() {
    let report = std::env::temp_dir().join(format!(
        "aros-verify-test-genmf-errors-{}.txt",
        std::process::id()
    ));
    write_failure_report(
        &report,
        vec![
            "z-error".to_owned(),
            "a-error".to_owned(),
            "z-error".to_owned(),
        ],
        "test failures",
    )
    .unwrap();
    assert_eq!(fs::read_to_string(&report).unwrap(), "a-error\nz-error\n");

    write_failure_report(&report, Vec::new(), "no failures").unwrap();
    assert!(!report.exists());
}

#[test]
fn records_a_failed_genmf_expansion_instead_of_dropping_it() {
    let dir = std::env::temp_dir().join(format!(
        "aros-verify-test-genmf-failure-{}",
        std::process::id()
    ));
    let tools = dir.join("tools/genmf");
    let config = dir.join("config");
    let cache = dir.join("cache");
    fs::create_dir_all(&tools).unwrap();
    fs::create_dir_all(&config).unwrap();
    fs::create_dir_all(&cache).unwrap();
    fs::write(config.join("make.tmpl"), "").unwrap();
    fs::write(
        tools.join("genmf.py"),
        "import sys\nsys.stderr.write('intentional genmf failure\\n')\nsys.exit(9)\n",
    )
    .unwrap();
    let mmakefile = dir.join("mmakefile");
    fs::write(&mmakefile, "").unwrap();

    let result = expand_all(&dir, &cache, true, Duration::from_secs(30));
    assert!(result.expanded.is_empty());
    assert_eq!(result.failures.len(), 1);
    assert_eq!(result.failures[0].file, "mmakefile");
    assert!(
        result.failures[0]
            .message
            .starts_with("mmakefile: genmf exited with")
    );
    assert!(
        result.failures[0]
            .message
            .contains("intentional genmf failure")
    );
    assert!(!cache.join("mmakefile.mk").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reads_a_declaration_spread_over_several_lines() {
    let dir = std::env::temp_dir().join("aros-verify-test-decl");
    let sub = dir.join("rom/dos");
    fs::create_dir_all(&sub).unwrap();
    let f = sub.join("mmakefile.src");
    fs::write(
        &f,
        "%build_module mmake=kernel-dos \\\n  modname=dos modtype=library \\\n  files=$(FILES)\n",
    )
    .unwrap();
    let decls = collect_declarations(&dir, &[f]).unwrap();
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].mmake, "kernel-dos");
    assert_eq!(decls[0].macro_name, "build_module");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_trailing_continuation_does_not_swallow_the_next_declaration() {
    let dir = std::env::temp_dir().join("aros-verify-test-trailing-continuation");
    fs::create_dir_all(&dir).unwrap();
    let f = dir.join("mmakefile.src");
    fs::write(
        &f,
        "%build_prog mmake=first files=first \\\n\n%build_prog mmake=second files=second\n",
    )
    .unwrap();
    let decls = collect_declarations(&dir, &[f]).unwrap();
    let names: Vec<&str> = decls.iter().map(|d| d.mmake.as_str()).collect();
    assert_eq!(names, vec!["first", "second"]);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn reads_every_declaration_in_one_file() {
    // The case the transpiler's own regex used to miss: several modules in
    // one mmakefile with a single %common at the end.
    let dir = std::env::temp_dir().join("aros-verify-test-multi");
    fs::create_dir_all(&dir).unwrap();
    let f = dir.join("mmakefile.src");
    fs::write(
        &f,
        "%build_module  mmake=a modname=A modtype=mui files=a\n\
             %build_module  mmake=b modname=B modtype=mui files=b\n\
             %build_module  mmake=c modname=C modtype=mui files=c\n\
             %common\n",
    )
    .unwrap();
    let decls = collect_declarations(&dir, &[f]).unwrap();
    let names: Vec<&str> = decls.iter().map(|d| d.mmake.as_str()).collect();
    assert_eq!(names, vec!["a", "b", "c"]);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn counts_a_package_declaration_too() {
    // %make_package and %link_kickstart emit NAME, not MMAKE_ID.
    let generated = "\
aros_make_package(
    NAME kernel-package-base
    OUTPUT \"x\"
)
aros_link_kickstart(
    NAME kernel-pc-x86_64-kernel
    OUTPUT \"y\"
)
";
    let ours = collect_ours(generated);
    assert!(ours.contains_key("kernel-package-base"));
    assert!(ours.contains_key("kernel-pc-x86_64-kernel"));
}

#[test]
fn pairs_each_mmake_id_with_its_target_name() {
    let generated = "\
aros_add_program(
    TARGET SysLog
    MMAKE_ID aros-tcpip-apps-syslog
)
aros_build_module(
    TARGET dos
    MMAKE_ID kernel-dos
)
";
    let ours = collect_ours(generated);
    assert_eq!(ours.get("aros-tcpip-apps-syslog").unwrap(), "SysLog");
    assert_eq!(ours.get("kernel-dos").unwrap(), "dos");
}

#[test]
fn counts_an_icon_declaration_without_a_compiled_target_name() {
    let generated = "\
aros_declare_icon_target(
    MMAKE_ID iconset-Gorilla-wbench-icons
    DIRECTORY \"images/IconSets/Gorilla\"
)
";
    let ours = collect_ours(generated);
    assert!(ours.contains_key("iconset-Gorilla-wbench-icons"));
    assert_eq!(ours["iconset-Gorilla-wbench-icons"], "");
}

#[test]
fn ignores_names_owned_by_catalogs_and_header_transforms() {
    let generated = "\
aros_build_catalogs(
    MMAKE_ID locale-catalogs-dos
    NAME \"dos\"
    SOURCE_DIR \"workbench/catalogs\"
)
aros_transform_header(
    NAME \"workbench-libs-z-geninc\"
    INPUT \"zconf.h.in\"
    OUTPUT \"zconf.h\"
)
";
    let ours = collect_ours(generated);
    assert_eq!(ours.len(), 1);
    assert_eq!(ours["locale-catalogs-dos"], "");
    assert!(!ours.contains_key("\"dos\""));
    assert!(!ours.contains_key("\"workbench-libs-z-geninc\""));
}

#[test]
fn a_declaration_without_a_name_is_skipped() {
    // %build_icons and friends are sometimes invoked without mmake=; they
    // have no identity to compare against.
    let dir = std::env::temp_dir().join("aros-verify-test-noname");
    fs::create_dir_all(&dir).unwrap();
    let f = dir.join("mmakefile.src");
    fs::write(&f, "%build_icons dir=images\n").unwrap();
    assert!(collect_declarations(&dir, &[f]).unwrap().is_empty());
    fs::remove_dir_all(&dir).ok();
}

#[cfg(unix)]
#[test]
fn genmf_expansion_has_a_hard_process_group_deadline() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("source");
    let cache = directory.path().join("cache");
    let mmake = root.join("rom/test/mmakefile.src");
    fs::create_dir_all(root.join("config")).unwrap();
    fs::create_dir_all(root.join("tools/genmf")).unwrap();
    fs::create_dir_all(mmake.parent().unwrap()).unwrap();
    fs::create_dir_all(&cache).unwrap();
    fs::write(root.join("config/make.tmpl"), "").unwrap();
    fs::write(
        root.join("tools/genmf/genmf.py"),
        "import time\ntime.sleep(60)\n",
    )
    .unwrap();
    fs::write(&mmake, "%build_prog mmake=test files=test\n").unwrap();

    // Keep interpreter identification independent of the actual generator
    // deadline. The child deliberately inherits both output pipes: killing
    // only the wrapper instead of its process group would retain them.
    let python = root.join("fixture-python");
    fs::write(
        &python,
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then printf '%s\\n' 'Python fixture 1'; exit 0; fi\nprintf '%s\\n' started > \"${0}.started\"\n/bin/sleep 60 &\nwait\n",
    )
    .unwrap();
    fs::set_permissions(&python, fs::Permissions::from_mode(0o755)).unwrap();
    let mut request = genmf_cache::GenmfCacheRequest {
        source_dir: root,
        cache_dir: cache.clone(),
        python: python.clone(),
        timeout: Duration::from_secs(10),
    };
    let selection = genmf_cache::select(&request).unwrap();
    let generation = selection.entries[0].generation.clone();
    request.timeout = Duration::from_secs(1);
    let result = genmf::expand_all_with_selection(&request, selection, true);

    assert!(result.expanded.is_empty());
    assert_eq!(result.failures.len(), 1);
    assert!(result.failures[0].timed_out);
    assert_eq!(result.failures[0].timeout_ms, Some(1000));
    assert!(
        result.failures[0]
            .message
            .contains("timed out after 1000 ms")
    );
    assert!(python.with_extension("started").is_file());
    assert!(!cache.join("genmf/v1").join(generation).exists());
}

#[test]
fn genmf_timeout_is_preserved_as_machine_readable_failure_context() {
    let failure = verification_gap_failure(
        Path::new("verify-reports"),
        &[ExpansionFailure {
            file: "rom/test/mmakefile.src".to_owned(),
            message: "fixture timeout".to_owned(),
            timed_out: true,
            timeout_ms: Some(12_345),
        }],
    )
    .into_diagnostic();

    let context = failure.context.unwrap();
    assert_eq!(context.timed_out, Some(true));
    assert_eq!(context.timeout_ms, Some(12_345));
    assert_eq!(context.target.as_deref(), Some("rom/test/mmakefile.src"));
    assert!(failure.hint.is_some());
}
