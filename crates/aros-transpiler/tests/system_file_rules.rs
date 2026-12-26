//! Hand-written rules that copy files into the system image.
//!
//! Fonts, device files and theme images are installed by plain Make rules with
//! `$(CP)`, by pattern rules and by small shell loops. The graph has to name
//! the same files as Make would, and a recipe that does anything else must be
//! reported instead of being staged in part.

use aros_transpiler::{
    ast::ParsedMmakefile, dirs::DirVars, generate_cmake, parse_mmakefile_with_dirs_and_context,
    DependencyGraph, TargetContext,
};
use std::fs;

const RECIPE_DIR: &str = "workbench/fixture";

/// Parses `mmakefile` in a directory that holds `files`.
fn parse(files: &[&str], mmakefile: &str) -> ParsedMmakefile {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    fs::create_dir_all(root.join("config")).unwrap();
    fs::write(
        root.join("config/make.cfg.in"),
        "AROS_DIR_AROS := AROS\nAROSDIR := $(TARGETDIR)/$(AROS_DIR_AROS)\n\
         AROS_FONTS := $(AROSDIR)/Fonts\nAROS_DEVS := $(AROSDIR)/Devs\n",
    )
    .unwrap();
    let directory = root.join(RECIPE_DIR);
    for file in files {
        let file = directory.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "data\n").unwrap();
    }
    fs::write(directory.join("mmakefile.src"), mmakefile).unwrap();
    parse_mmakefile_with_dirs_and_context(
        &directory.join("mmakefile.src"),
        root,
        &DirVars::load(root),
        &TargetContext {
            cpu: Some("x86_64".to_owned()),
            platform: Some("pc".to_owned()),
            family: Some(String::new()),
            variant: Some(String::new()),
            toolchain: Some("llvm".to_owned()),
            cpu32: Some("i386".to_owned()),
            use_mmu: Some("1".to_owned()),
            float_abi: Some(String::new()),
            ..TargetContext::default()
        },
    )
    .unwrap()
}

/// The copies of the only declaration, without the two root directories.
fn copies(parsed: &ParsedMmakefile) -> Vec<(String, String)> {
    assert!(
        parsed.skipped_copy_directories.is_empty(),
        "{:#?}",
        parsed.skipped_copy_directories
    );
    let [rule] = parsed.system_files.as_slice() else {
        panic!("{:#?}", parsed.system_files);
    };
    let source = format!("${{AROS_SOURCE_DIR}}/{RECIPE_DIR}/");
    rule.copies
        .iter()
        .map(|(from, to)| {
            (
                from.replace(&source, ""),
                to.replace("${AROS_BUILD_DIR}/SYS/", ""),
            )
        })
        .collect()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(from, to)| ((*from).to_owned(), (*to).to_owned()))
        .collect()
}

/// Expects that nothing is staged and that the report contains `reason`.
fn refused(files: &[&str], mmakefile: &str, reason: &str) {
    let parsed = parse(files, mmakefile);
    assert!(parsed.system_files.is_empty(), "{:#?}", parsed.system_files);
    assert!(
        parsed
            .skipped_copy_directories
            .iter()
            .any(|report| report.contains(reason)),
        "{:#?}",
        parsed.skipped_copy_directories
    );
}

#[test]
fn a_pattern_rule_copies_every_listed_file() {
    let parsed = parse(
        &["XEN/8", "XEN/11", "XEN.font"],
        "FILES := $(call WILDCARD, XEN/*) XEN.font\n\
         #MM- workbench : fixture\n#MM\n\
         fixture : $(foreach f,$(FILES),$(AROS_FONTS)/$(f))\n\n\
         $(AROS_FONTS)/% : %\n\t@$(ECHO) \"Copying $@...\"\n\t@$(CP) $< $@\n",
    );
    assert_eq!(
        copies(&parsed),
        pairs(&[
            ("XEN.font", "Fonts/XEN.font"),
            ("XEN/11", "Fonts/XEN/11"),
            ("XEN/8", "Fonts/XEN/8"),
        ])
    );
}

#[test]
fn the_shortest_stem_selects_the_pattern_rule() {
    let parsed = parse(
        &["plain", "special/one"],
        "#MM\nfixture : $(AROS_DEVS)/plain $(AROS_DEVS)/Sub/one\n\n\
         $(AROS_DEVS)/% : %\n\t@$(CP) $< $@\n\n\
         $(AROS_DEVS)/Sub/% : special/%\n\t@$(CP) $< $@\n",
    );
    assert_eq!(
        copies(&parsed),
        pairs(&[("special/one", "Devs/Sub/one"), ("plain", "Devs/plain")])
    );
}

#[test]
fn a_loop_copies_names_with_spaces_once() {
    // The shape of the outline fonts.
    let parsed = parse(
        &["Vera Sans.font", "Vera Sans.otag", "Vera Sans.ttf"],
        "#MM\nfixture :\n\
         \t@cd $(SRCDIR)/$(CURDIR); \\\n\
         \tfor file in *.font *.otag; do \\\n\
         \t  if [ ! -e \"$(AROS_FONTS)/$$file\" ]; then \\\n\
         \t    $(ECHO) \"Copying $$file\"; \\\n\
         \t    $(CP) \"$$file\" \"$(AROS_FONTS)\"; \\\n\
         \t  fi; \\\n\
         \tdone\n",
    );
    assert_eq!(
        copies(&parsed),
        pairs(&[
            ("Vera Sans.font", "Fonts/Vera Sans.font"),
            ("Vera Sans.otag", "Fonts/Vera Sans.otag"),
        ])
    );
}

#[test]
fn a_created_directory_takes_the_file_name_of_the_source() {
    let parsed = parse(
        &["Mountlist"],
        "#MM\nfixture : | $(AROS_DEVS)/Lists\n\
         \t@$(CP) $(SRCDIR)/$(CURDIR)/Mountlist $(AROS_DEVS)/Lists\n\n\
         $(AROS_DEVS)/Lists :\n\t%mkdirs_q $@\n",
    );
    assert_eq!(
        copies(&parsed),
        pairs(&[("Mountlist", "Devs/Lists/Mountlist")])
    );
    assert_eq!(
        parsed.system_files[0].directories,
        ["${AROS_BUILD_DIR}/SYS/Devs/Lists"]
    );
}

#[test]
fn a_prerequisite_that_is_a_metatarget_becomes_an_edge() {
    let parsed = parse(
        &["one", "two"],
        "#MM\nfixture : other $(AROS_DEVS)/one\n\n#MM\nother : $(AROS_DEVS)/two\n\n\
         $(AROS_DEVS)/% : %\n\t@$(CP) $< $@\n",
    );
    let mut graph = DependencyGraph::new();
    assert!(graph.add_system_files(parsed.system_files).is_empty());
    assert_eq!(graph.system_files.len(), 2);
    assert!(graph.meta_targets["fixture"]
        .iter()
        .any(|name| name == "other"));
    let cmake = generate_cmake(&graph);
    assert_eq!(cmake.matches("aros_copy_system_files(").count(), 2);
    assert!(cmake.contains("/SYS/Devs/one"), "{cmake}");
}

#[test]
fn a_recipe_with_another_command_is_refused_as_a_whole() {
    let rule = |command: &str| {
        format!(
            "#MM\nfixture : $(AROS_DEVS)/one\n\n\
             $(AROS_DEVS)/one : one\n\t@$(CP) $< $@\n\t@{command}\n"
        )
    };
    refused(&["one"], &rule("strip $@"), "command `strip`");
    refused(&["one"], &rule("$(ECHO) x > $@"), "`>` in a recipe line");
    refused(&["one"], &rule("cat `ls`"), "command substitution");
    refused(&["one"], &rule("$(CP) -r one $@"), "`cp -r`");
    refused(&["one"], &rule("$(CP) one /etc/one"), "absolute host path");
}

#[test]
fn a_missing_source_file_is_reported() {
    refused(
        &["one"],
        "#MM\nfixture : $(AROS_DEVS)/one $(AROS_DEVS)/two\n\n\
         $(AROS_DEVS)/% : %\n\t@$(CP) $< $@\n",
        "nothing provides ${AROS_BUILD_DIR}/SYS/Devs/two",
    );
}

#[test]
fn a_second_source_for_one_file_is_reported() {
    let rules = |name: &str| {
        parse(
            &["one", "two"],
            &format!(
                "#MM\nfixture-{name} : $(AROS_DEVS)/file\n\n\
                 $(AROS_DEVS)/file : {name}\n\t@$(CP) $< $@\n"
            ),
        )
        .system_files
    };
    let mut graph = DependencyGraph::new();
    assert!(graph.add_system_files(rules("one")).is_empty());
    let skipped = graph.add_system_files(rules("two"));
    assert_eq!(skipped.len(), 1, "{skipped:#?}");
    assert_eq!(graph.system_files.len(), 1);
}

#[test]
fn two_mmakefiles_can_add_to_one_metatarget() {
    let rules = |name: &str| {
        parse(
            &["one", "two"],
            &format!(
                "#MM\nfixture : $(AROS_DEVS)/{name}\n\n\
                 $(AROS_DEVS)/{name} : {name}\n\t@$(CP) $< $@\n"
            ),
        )
        .system_files
    };
    let mut graph = DependencyGraph::new();
    assert!(graph.add_system_files(rules("one")).is_empty());
    assert!(graph.add_system_files(rules("two")).is_empty());
    let [rule] = graph.system_files.as_slice() else {
        panic!("{:#?}", graph.system_files);
    };
    assert_eq!(rule.copies.len(), 2);
}
