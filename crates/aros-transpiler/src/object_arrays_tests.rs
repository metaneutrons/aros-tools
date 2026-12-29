use super::*;
use crate::dirs::DirVars;
use crate::graph::DependencyGraph;
use crate::parser::parse_mmakefile_with_dirs_and_context;
use crate::testing::{TempTree, target_context};
use std::fs;

/// The helper directory of a class that embeds its CAMD driver, written the
/// way rom/bluetooth/classes/btmidi/camd does it.
const HELPER: &str = r##"
include $(SRCDIR)/config/aros.cfg

OBJDIR := $(GENDIR)/$(CURDIR)
CAMDOBJDIR := $(OBJDIR)/../demo/arch

SRCFILE := demodriver

USER_INCLUDES := -I$(OBJDIR)/../include -iquote $(SRCDIR)/$(CURDIR)/..

#MM kernel-demo-camddriver : kernel-demo-includes

$(OBJDIR)/%.o : $(SRCDIR)/$(CURDIR)/%.c $(SRCDIR)/$(CURDIR)/../demo_camd.h | $(OBJDIR)
	%compile_q

$(OBJDIR)/$(SRCFILE)_blob.c : $(OBJDIR)/$(SRCFILE).o | $(OBJDIR)
	$(Q)$(ECHO) "Embedding  $(SRCFILE)..."
	$(Q)( $(ECHO) "/* Generated from $(SRCFILE).o */"; \
	      $(ECHO) "#include <exec/types.h>"; \
	      $(ECHO) "const UBYTE demodriver_blob[] = {"; \
	      od -An -v -tx1 $< | $(SED) -e 's/ *\([0-9a-f][0-9a-f]\)/0x\1,/g'; \
	      $(ECHO) "};"; \
	      $(ECHO) "const ULONG demodriver_blob_size = sizeof(demodriver_blob);" ) > $@

$(CAMDOBJDIR)/$(SRCFILE).bin.o : $(OBJDIR)/$(SRCFILE)_blob.c | $(CAMDOBJDIR)
	%compile_q

#MM
kernel-demo-camddriver : $(CAMDOBJDIR)/$(SRCFILE).bin.o

GLOB_MKDIRS += $(OBJDIR) $(CAMDOBJDIR)

%common
"##;

const MODULE: &str = r#"
include $(SRCDIR)/config/aros.cfg

#MM kernel-demo : kernel-demo-camddriver

%build_module mmake=kernel-demo modname=demo modtype=library files="demo"

%common
"#;

fn fixture(helper: &str, module: &str) -> TempTree {
    let tree = TempTree::new();
    let root = &tree.0;
    fs::create_dir_all(root.join("config")).unwrap();
    fs::write(
        root.join("config/make.tmpl"),
        crate::source_compile_rules::compile_q_template_fixture(),
    )
    .unwrap();
    let class = root.join("rom/demo");
    fs::create_dir_all(class.join("camd")).unwrap();
    fs::write(class.join("demo.c"), "int demo;\n").unwrap();
    fs::write(
        class.join("demo.conf"),
        "##begin config\nversion 1.0\n##end config\n",
    )
    .unwrap();
    fs::write(class.join("demo_camd.h"), "\n").unwrap();
    fs::write(class.join("camd/demodriver.c"), "int driver;\n").unwrap();
    fs::write(class.join("mmakefile.src"), module).unwrap();
    fs::write(class.join("camd/mmakefile.src"), helper).unwrap();
    tree
}

fn parse(tree: &TempTree, file: &str) -> crate::ast::ParsedMmakefile {
    let dirs = DirVars::load(&tree.0);
    parse_mmakefile_with_dirs_and_context(
        &tree.0.join(file),
        &tree.0,
        &dirs,
        &target_context("x86_64", "pc", ""),
    )
    .unwrap()
}

fn bound_graph(tree: &TempTree) -> (DependencyGraph, Vec<String>) {
    let mut graph = DependencyGraph::new();
    for file in ["rom/demo/mmakefile.src", "rom/demo/camd/mmakefile.src"] {
        let parsed = parse(tree, file);
        graph.object_arrays.extend(parsed.object_arrays);
        graph.module_object_dirs.extend(parsed.module_object_dirs);
    }
    let gaps = graph.bind_object_arrays();
    (graph, gaps)
}

#[test]
fn embedded_driver_is_linked_by_the_module_owning_its_arch_directory() {
    let tree = fixture(HELPER, MODULE);
    let helper = parse(&tree, "rom/demo/camd/mmakefile.src");
    assert!(
        helper.skipped_object_arrays.is_empty(),
        "{:#?}",
        helper.skipped_object_arrays
    );
    let [decl] = helper.object_arrays.as_slice() else {
        panic!("{:#?}", helper.object_arrays);
    };
    assert_eq!(decl.owner, "kernel-demo-camddriver");
    assert_eq!(decl.directory, "rom/demo/camd");
    assert_eq!(decl.source, "demodriver");
    assert_eq!(
        decl.array_source,
        "${AROS_BUILD_DIR}/gen/rom/demo/camd/demodriver_blob.c"
    );
    assert_eq!(
        decl.output,
        "${AROS_BUILD_DIR}/gen/rom/demo/demo/arch/demodriver.bin.o"
    );
    assert_eq!(
        decl.prefix,
        [
            "/* Generated from demodriver.o */",
            "#include <exec/types.h>",
            "const UBYTE demodriver_blob[] = {",
        ]
    );
    assert_eq!(
        decl.suffix,
        [
            "};",
            "const ULONG demodriver_blob_size = sizeof(demodriver_blob);"
        ]
    );
    assert!(
        decl.includes
            .iter()
            .any(|dir| dir.ends_with("/gen/rom/demo/include")),
        "{:?}",
        decl.includes
    );
    // The modelled rules are neither residual generated-file rules nor a
    // refused literal object producer.
    assert!(
        helper
            .generated_file_rules
            .iter()
            .all(|rule| !rule.contains("demodriver")),
        "{:#?}",
        helper.generated_file_rules
    );
    assert!(
        helper
            .native_graph_errors
            .iter()
            .all(|error| !error.message.contains("kernel-demo-camddriver")),
        "{:#?}",
        helper.native_graph_errors
    );

    let (graph, gaps) = bound_graph(&tree);
    assert!(gaps.is_empty(), "{gaps:#?}");
    assert_eq!(graph.object_arrays[0].consumer, "kernel-demo");
    let cmake = crate::generator::generate_cmake(&graph);
    assert!(cmake.contains("aros_embed_object_array("), "{cmake}");
    assert!(cmake.contains("    CONSUMER \"kernel-demo\""));
    assert!(
        cmake.contains("        \"const ULONG demodriver_blob_size = sizeof(demodriver_blob);\"")
    );
}

#[test]
fn module_object_directory_follows_flavour_and_objdir() {
    let tree = fixture(
        HELPER,
        "%build_module mmake=kernel-demo modname=demo modtype=library flavour=fast files=demo\n\
         %build_module mmake=kernel-other modname=other modtype=library objdir=$(GENDIR)/rom/demo/demo files=demo\n",
    );
    let parsed = parse(&tree, "rom/demo/mmakefile.src");
    assert_eq!(
        parsed.module_object_dirs,
        [
            ModuleObjectDir {
                mmake: "kernel-demo".into(),
                objdir: "${AROS_BUILD_DIR}/gen/rom/demo/demo_fast".into(),
            },
            ModuleObjectDir {
                mmake: "kernel-other".into(),
                objdir: "${AROS_BUILD_DIR}/gen/rom/demo/demo".into(),
            },
        ]
    );
    // Only the explicit objdir= matches the driver's arch directory.
    let (graph, gaps) = bound_graph(&tree);
    assert!(gaps.is_empty(), "{gaps:#?}");
    assert_eq!(graph.object_arrays[0].consumer, "kernel-other");
}

#[test]
fn an_arch_directory_without_a_single_module_is_reported() {
    let tree = fixture(
        HELPER,
        "%build_module mmake=kernel-one modname=demo modtype=library files=demo\n\
         %build_module mmake=kernel-two modname=demo modtype=library files=demo\n",
    );
    let (graph, gaps) = bound_graph(&tree);
    assert!(graph.object_arrays.is_empty());
    assert_eq!(gaps.len(), 1, "{gaps:#?}");
    assert!(gaps[0].contains("2 module declarations"), "{gaps:#?}");
}

#[test]
fn any_other_command_in_the_byte_array_recipe_is_refused() {
    for (from, to) in [
        ("$(ECHO) \"};\";", "$(ECHO) \"};\" | gzip;"),
        ("od -An -v -tx1 $<", "od -An -v -tx2 $<"),
        (
            "$(ECHO) \"#include <exec/types.h>\";",
            "$(ECHO) \"$$HOME\";",
        ),
        (
            "$(CAMDOBJDIR)/$(SRCFILE).bin.o : $(OBJDIR)/$(SRCFILE)_blob.c | $(CAMDOBJDIR)\n\t%compile_q",
            "$(CAMDOBJDIR)/$(SRCFILE).bin.o : $(OBJDIR)/$(SRCFILE)_blob.c | $(CAMDOBJDIR)\n\t%compile_q\n\ttouch $@",
        ),
        (
            "kernel-demo-camddriver : $(CAMDOBJDIR)/$(SRCFILE).bin.o",
            "kernel-demo-camddriver : $(CAMDOBJDIR)/$(SRCFILE).bin.o other.o",
        ),
    ] {
        assert!(HELPER.contains(from), "{from}");
        let tree = fixture(&HELPER.replace(from, to), MODULE);
        let helper = parse(&tree, "rom/demo/camd/mmakefile.src");
        assert!(
            helper.object_arrays.is_empty(),
            "{to}: {:#?}",
            helper.object_arrays
        );
        if to.contains("-tx2") {
            // Not the admitted conversion at all: not this capability's rule.
            continue;
        }
        assert_eq!(helper.skipped_object_arrays.len(), 1, "{to}");
    }
}
