//! Hand-written rules that make the early boot files of a board.
//!
//! A board without a kernel loader links kernel.resource, exec.library and
//! task.resource into a final ELF with its own rule. A link that is not
//! understood in full must be reported, because its result would not boot.

use aros_transpiler::{
    DependencyGraph, TargetContext, ast::ParsedMmakefile, dirs::DirVars, generate_cmake,
    parse_mmakefile_with_dirs_and_context,
};
use std::fs;

const LINK: &str = "-L$(AROS_LIB) -lautoinit -lstdc.static $(TARGET_C_LIBS)";

fn parse(mmakefile: &str) -> ParsedMmakefile {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    fs::create_dir_all(root.join("config")).unwrap();
    fs::write(
        root.join("config/make.cfg.in"),
        "AROSDIR := $(TARGETDIR)/AROS\nOSGENDIR := $(GENDIR)/rom\n\
         KOBJSDIR := $(GENDIR)/kobjs\nAROS_LIB := $(AROSDIR)/Developer/lib\n",
    )
    .unwrap();
    let directory = root.join("arch/aarch64-native/kernel");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("mmakefile.src"), mmakefile).unwrap();
    parse_mmakefile_with_dirs_and_context(
        &directory.join("mmakefile.src"),
        root,
        &DirVars::load(root),
        &TargetContext {
            cpu: Some("aarch64".to_owned()),
            platform: Some("raspi".to_owned()),
            family: Some(String::new()),
            variant: Some(String::new()),
            toolchain: Some("llvm".to_owned()),
            cpu32: Some(String::new()),
            use_mmu: Some("1".to_owned()),
            float_abi: Some(String::new()),
            ..TargetContext::default()
        },
    )
    .unwrap()
}

/// Expects no link and one report that contains `reason`.
fn refused(mmakefile: &str, reason: &str) {
    let parsed = parse(mmakefile);
    assert!(parsed.packages.is_empty(), "{:#?}", parsed.packages);
    assert!(
        parsed
            .skipped_packages
            .iter()
            .any(|report| report.contains(reason)),
        "{:#?}",
        parsed.skipped_packages
    );
}

fn members(parsed: &ParsedMmakefile) -> Vec<String> {
    parsed.packages[0]
        .members
        .iter()
        .map(|(kind, name)| format!("{name}.{kind}"))
        .collect()
}

#[test]
fn a_rule_over_kernel_objects_is_a_core_link() {
    let parsed = parse(&format!(
        "#MM kernel-board: kernel-kernel-kobj kernel-exec-kobj\n\
         kernel-board: $(OSGENDIR)/boot/core.elf\n\n\
         $(OSGENDIR)/boot/core.elf: $(KOBJSDIR)/kernel_resource.o $(KOBJSDIR)/exec_library.o\n\
         \t@$(ECHO) \"Creating   $@\"\n\t%mkdirs_q $(OSGENDIR)/boot\n\
         \t@$(TARGET_LD) --emit-relocs -Map $(OSGENDIR)/boot/core.map \
         -T $(SRCDIR)/$(CURDIR)/ldscript.lds -o $@ $^ {LINK}\n\
         \t@$(TARGET_STRIP) --strip-debug -R .note $@\n"
    ));
    assert!(
        parsed.skipped_packages.is_empty(),
        "{:#?}",
        parsed.skipped_packages
    );
    let [package] = parsed.packages.as_slice() else {
        panic!("{:#?}", parsed.packages);
    };
    assert_eq!(package.mmake, "kernel-board");
    assert_eq!(package.output, "${AROS_BUILD_DIR}/gen/rom/boot/core.elf");
    assert_eq!(package.arch, "aarch64-native");
    assert_eq!(package.uselibs, ["autoinit", "stdc.static"]);
    assert_eq!(members(&parsed), ["kernel.resource", "exec.library"]);
    let core = package.core.as_ref().unwrap();
    assert_eq!(
        core.script,
        "${AROS_SOURCE_DIR}/arch/aarch64-native/kernel/ldscript.lds"
    );
    assert_eq!(core.options, ["--emit-relocs"]);
    assert_eq!(core.strip, ["--strip-debug", "-R", ".note"]);
    assert!(core.compiler_libs);

    let mut graph = DependencyGraph::new();
    graph.add_packages(parsed.packages);
    // Without the modules there is nothing to link, and no call is emitted.
    assert!(!graph.resolve_packages().is_empty());
    assert!(!generate_cmake(&graph).contains("aros_link_core("));
}

#[test]
fn object_lists_and_filters_are_evaluated() {
    let parsed = parse(
        "RES := kernel task\nLIBS := exec\n\
         OBJECTS := $(addprefix $(KOBJSDIR)/, $(addsuffix _resource.o, $(RES))) \\\n\
         \t$(addprefix $(KOBJSDIR)/, $(addsuffix _library.o, $(LIBS)))\n\
         CORELIBS := -L$(AROS_LIB) -lautoinit\n\
         ifeq (\"$(AROS_TOOLCHAIN)\",\"gnu\")\nCORELIBS += -lgcc\nendif\n\
         #MM\nkernel-board: $(OSGENDIR)/boot/core.elf\n\t$(Q)$(NOP)\n\n\
         $(OSGENDIR)/boot/core.elf: $(OBJECTS) $(SRCDIR)/$(CURDIR)/ldscript.lds\n\
         \t@$(KERNEL_LD) -T $(SRCDIR)/$(CURDIR)/ldscript.lds -o $@ $(filter %.o,$^) $(CORELIBS)\n",
    );
    assert_eq!(
        members(&parsed),
        ["kernel.resource", "task.resource", "exec.library"]
    );
    let core = parsed.packages[0].core.as_ref().unwrap();
    assert!(core.strip.is_empty());
    assert!(!core.compiler_libs);
}

#[test]
fn a_link_that_is_not_understood_is_reported() {
    let rule = |inputs: &str, recipe: &str| {
        format!(
            "#MM\nkernel-board: $(OSGENDIR)/boot/core.elf\n\n\
             $(OSGENDIR)/boot/core.elf: $(KOBJSDIR)/kernel_resource.o {inputs}\n{recipe}"
        )
    };
    let link = format!("\t$(TARGET_LD) -T ldscript.lds -o $@ $^ {LINK}\n");
    refused(
        &rule("$(OSGENDIR)/boot/extra.o", &link),
        "is no kernel object",
    );
    refused(
        &rule("", &format!("{link}\t$(SHELL) check.sh $@\n")),
        "unknown command",
    );
    refused(
        &rule("", "\t$(TARGET_LD) -o $@ $^ -lautoinit\n"),
        "it has no linker script",
    );
    refused(
        &rule("", "\t$(TARGET_LD) -T ldscript.lds -o other.elf $^\n"),
        "it does not link its target",
    );
    refused(
        &rule("", "\t$(TARGET_LD) -T ldscript.lds -o $@ -lautoinit\n"),
        "it does not link its prerequisites",
    );
    refused(
        &rule("", &link).replace("kernel-board: $(OSGENDIR)/boot/core.elf", ""),
        "no metatarget asks for it",
    );
}

#[test]
fn printf_writes_a_text_file() {
    let parsed = parse(
        "ROM := aros-$(AROS_TARGET_CPU)-bsp.rom\n\
         $(AROSDIR)/config.txt: mmakefile.src\n\
         \t@printf \"initramfs $(ROM) 0x00800000\\n[pi5]\\ndtparam=nvme\\n\" > $@\n\
         $(AROSDIR)/other.txt:\n\t@printf \"%s\\n\" $(ROM) > $@\n",
    );
    let [text] = parsed.recipe_texts.as_slice() else {
        panic!("{:#?}", parsed.recipe_texts);
    };
    assert_eq!(text.output, "${AROS_BUILD_DIR}/SYS/config.txt");
    assert_eq!(
        text.lines,
        [
            "initramfs aros-aarch64-bsp.rom 0x00800000",
            "[pi5]",
            "dtparam=nvme"
        ]
    );
}
