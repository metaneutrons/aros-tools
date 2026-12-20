use crate::dirs::DirVars;
use crate::parser::parse_mmakefile_with_dirs_and_context;
use crate::testing::{target_context, TempTree};
use std::fs;

const DIRECTORY: &str = "workbench/libs/demo";

/// The shape of libssh's recipe: two members compiled by a batch of the
/// same recipe, handed to the link library through `objs=`.
fn recipe(batch_extra: &str, objs: &str) -> String {
    format!(
        "GLUE := glue_one glue_two\n\
         GLUE_OBJ := $(addsuffix .o,$(addprefix $(GENDIR)/$(CURDIR)/demo/,$(GLUE)))\n\
         %rule_compile_multi mmake=linklibs-demo-glue \\\n    \
         basenames=\"$(addprefix $(SRCDIR)/$(CURDIR)/,$(GLUE))\" \\\n    \
         targetdir=\"$(GENDIR)/$(CURDIR)/demo\"{batch_extra}\n\
         %build_linklib mmake=linklibs-demo libname=demo files=\"core\" objs=\"{objs}\"\n"
    )
}

fn parse(source: &str) -> crate::ast::ParsedMmakefile {
    let tree = TempTree::new();
    let directory = tree.0.join(DIRECTORY);
    fs::create_dir_all(&directory).unwrap();
    for name in ["core", "glue_one", "glue_two"] {
        fs::write(directory.join(format!("{name}.c")), "int x;\n").unwrap();
    }
    fs::write(directory.join("mmakefile.src"), source).unwrap();
    parse_mmakefile_with_dirs_and_context(
        &directory.join("mmakefile.src"),
        &tree.0,
        &DirVars::load(&tree.0),
        &target_context("x86_64", "pc", ""),
    )
    .unwrap()
}

fn linklib(parsed: &crate::ast::ParsedMmakefile) -> Option<&crate::ast::TargetDefinition> {
    parsed
        .targets
        .iter()
        .find(|t| t.mmake_name == "linklibs-demo")
}

#[test]
fn objs_from_a_default_flag_batch_become_library_members() {
    let parsed = parse(&recipe("", "$(GLUE_OBJ)"));
    let target = linklib(&parsed).unwrap_or_else(|| panic!("{:#?}", parsed.skipped_programs));
    assert_eq!(target.source_files, ["core", "glue_one", "glue_two"]);
}

#[test]
fn a_batch_with_flags_of_its_own_leaves_the_objs_list_alone() {
    // Mesa's galliumaux: another capability models those members.
    let parsed = parse(&recipe(" cflags=-O0", "$(GLUE_OBJ)"));
    let target = linklib(&parsed).unwrap_or_else(|| panic!("{:#?}", parsed.skipped_programs));
    assert_eq!(target.source_files, ["core"]);
}

#[test]
fn a_member_without_a_producer_refuses_the_library() {
    let parsed = parse(&recipe("", "$(GLUE_OBJ) $(GENDIR)/$(CURDIR)/demo/other.o"));
    assert!(linklib(&parsed).is_none());
    assert!(
        parsed
            .skipped_programs
            .iter()
            .any(|line| line.contains("other.o has no unique default-flag")),
        "{:#?}",
        parsed.skipped_programs
    );
}
