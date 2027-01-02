//! Hand-written rules that copy files into the system image.
//!
//! Fonts, device files and theme images are installed by plain Make rules with
//! `$(CP)`, by pattern rules and by small shell loops. The graph has to name
//! the same files as Make would, and a recipe that does anything else must be
//! reported instead of being staged in part.

use aros_transpiler::{
    DependencyGraph, TargetContext, ast::ParsedMmakefile, dirs::DirVars, generate_cmake,
    parse_mmakefile_with_dirs_and_context,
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
         AROS_FONTS := $(AROSDIR)/Fonts\nAROS_DEVS := $(AROSDIR)/Devs\n\
         GENDIR := $(TARGETDIR)/gen\nGENINCDIR := $(GENDIR)/include\n",
    )
    .unwrap();
    let directory = root.join(RECIPE_DIR);
    fs::create_dir_all(&directory).unwrap();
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
    assert!(
        graph.meta_targets["fixture"]
            .iter()
            .any(|name| name == "other")
    );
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
    refused(&["one"], &rule("$(ECHO) x > $@"), "is written twice");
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

/// The program and arguments of each command of the only generator.
fn commands(parsed: &ParsedMmakefile) -> (Option<String>, Vec<String>, Vec<Vec<String>>) {
    assert!(
        parsed.skipped_copy_directories.is_empty(),
        "{:#?}",
        parsed.skipped_copy_directories
    );
    let [rule] = parsed.system_files.as_slice() else {
        panic!("{:#?}", parsed.system_files);
    };
    let [generator] = rule.generated.as_slice() else {
        panic!("{:#?}", rule.generated);
    };
    let commands = generator
        .commands
        .iter()
        .map(|(directory, words)| {
            let mut line = vec![directory.clone()];
            line.extend(words.iter().cloned());
            line
        })
        .collect();
    (generator.output.clone(), generator.inputs.clone(), commands)
}

#[test]
fn a_host_tool_generates_the_file_of_the_rule() {
    let parsed = parse(
        &["one.dtd"],
        "TOOL := $(TOOLDIR)/makedesc\n\
         #MM\nfixture : $(AROS_DEVS)/Types/one\n\n\
         $(AROS_DEVS)/Types :\n\t@%mkdirs_q $@\n\n\
         $(AROS_DEVS)/Types/% : $(SRCDIR)/$(CURDIR)/%.dtd $(TOOL)\n\
         \t$(Q)$(ECHO) \"Making $(if $(filter /%,$@),$(abspath $@),$@)\"\n\
         \t$(Q)cd $(AROS_DEVS)/Types && $(TOOL) $<\n",
    );
    let tool = "${AROS_BUILD_DIR}/hosttools/makedesc";
    let source = format!("${{AROS_SOURCE_DIR}}/{RECIPE_DIR}/one.dtd");
    assert_eq!(
        commands(&parsed),
        (
            Some("${AROS_BUILD_DIR}/SYS/Devs/Types/one".to_owned()),
            vec![tool.to_owned(), source.clone()],
            vec![vec![
                "${AROS_BUILD_DIR}/SYS/Devs/Types".to_owned(),
                tool.to_owned(),
                source
            ]],
        )
    );
    let mut graph = DependencyGraph::new();
    graph.add_system_files(parsed.system_files);
    let cmake = generate_cmake(&graph);
    assert!(cmake.contains("aros_generate_system_files("), "{cmake}");
    assert!(
        cmake.contains("\":${AROS_BUILD_DIR}/hosttools/makedesc\""),
        "{cmake}"
    );
}

#[test]
fn a_script_of_a_metatarget_fills_the_directories_it_names() {
    let parsed = parse(
        &["gen.py", "text/a", "text/b"],
        "#MM\nfixture :\n\t@$(ECHO) \"Generating ...\"\n\t#FIXME: later\n\
         \t@$(PYTHON) $(SRCDIR)/$(CURDIR)/gen.py $(SRCDIR)/$(CURDIR)/text $(AROS_FONTS)/Help\n",
    );
    let root = format!("${{AROS_SOURCE_DIR}}/{RECIPE_DIR}");
    let (output, inputs, commands) = commands(&parsed);
    assert_eq!(output, None);
    assert_eq!(
        inputs,
        vec![format!("{root}/gen.py"), format!("{root}/text")]
    );
    assert_eq!(commands[0][1], "@PYTHON@");
    assert_eq!(
        parsed.system_files[0].generated[0].directories,
        vec!["${AROS_BUILD_DIR}/SYS/Fonts/Help".to_owned()]
    );
}

#[test]
fn a_generator_that_hides_what_it_does_is_refused() {
    let rule = |command: &str| format!("#MM\nfixture : one\n\t@{command}\n");
    let files = &["one", "gen.py"];
    refused(
        files,
        &format!(
            "#MM\nfixture : $(AROS_DEVS)/one\n\n$(AROS_DEVS)/one : one\n\t@$(CP) $< $@\n\t@{}\n",
            "$(PYTHON) gen.py $@"
        ),
        "both copies files and runs a program",
    );
    for command in [
        "$(PYTHON) missing.py $(AROS_DEVS)/one",
        "$(PYTHON) gen.py one",
        "$(PYTHON) gen.py $(GENDIR)/one",
    ] {
        let parsed = parse(files, &rule(command));
        assert!(parsed.system_files.is_empty(), "{command}");
    }
}

#[test]
fn a_list_only_assigned_in_the_other_branch_is_empty() {
    let parsed = parse(
        &["one"],
        "include $(SRCDIR)/config/aros.cfg\n\
         ifeq ($(AROS_TARGET_CPU),m68k)\nSTORED = one\nendif\n\
         STORAGE := $(foreach f, $(STORED), $(AROS_FONTS)/$(f))\n\
         #MM\nfixture : $(AROS_DEVS)/one $(STORAGE)\n\n\
         $(AROS_DEVS)/% : %\n\t@$(CP) $< $@\n",
    );
    assert_eq!(copies(&parsed), pairs(&[("one", "Devs/one")]));
}

#[test]
fn a_linked_module_is_built_from_the_objects_of_the_compile_macro() {
    let parsed = parse(
        &["albanian.c", "basque.c"],
        "OBJDIR := $(GENDIR)/$(CURDIR)\nNAMES := albanian basque\n\
         MODULES := $(foreach f,$(NAMES),$(AROS_DEVS)/Languages/$(f).language)\n\
         #MM fixture : includes\n\
         fixture : $(MODULES)\n\n\
         $(MODULES) : | $(AROS_DEVS)/Languages\n\n\
         $(AROS_DEVS)/Languages/%.language : $(OBJDIR)/%.o\n\
         \t%link_module_q err=$(OBJDIR)/$*.err objs=$< module=$@\n\n\
         %rule_compile_multi basenames=$(NAMES) targetdir=$(OBJDIR)\n",
    );
    let names = parsed
        .targets
        .iter()
        .map(|target| {
            (
                target.mmake_name.as_str(),
                target.declared_mod_type.as_deref(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            ("fixture-albanian.language", Some("language")),
            ("fixture-basque.language", Some("language")),
        ]
    );
    let [rule] = parsed.system_files.as_slice() else {
        panic!("{:#?}", parsed.skipped_copy_directories);
    };
    assert_eq!(
        rule.producers,
        ["fixture-albanian.language", "fixture-basque.language"]
    );
    // MetaMake builds the headers before Make compiles the modules.
    assert!(parsed.meta_rules.iter().any(|rule| {
        rule.name == "fixture-basque.language" && rule.dependencies == ["includes"]
    }));
}

#[test]
fn a_linked_host_program_generates_files() {
    let mmakefile = |link: &str| {
        format!(
            "OBJDIR := $(GENDIR)/$(CURDIR)\nTOOL := $(OBJDIR)/maker\n\
             #MM\nfixture : $(TOOL) $(AROS_DEVS)/Countries\n\
             \t@cd $(SRCDIR)/$(CURDIR); $(TOOL) $(AROS_DEVS)/Countries/ --all\n\n\
             %rule_makedirs dirs=$(AROS_DEVS)/Countries\n\n\
             $(TOOL) : $(OBJDIR)/part.o $(OBJDIR)/maker.o\n\
             \t@$(ECHO) \"Making $(@F)\"\n\t@{link}\n\n\
             %rule_compile basename=maker/maker targetdir=$(OBJDIR) compiler=host\n\
             %rule_compile_multi basenames=\"maker/part\" targetdir=$(OBJDIR) compiler=host\n"
        )
    };
    let files = &["maker/maker.c", "maker/part.c"];
    let parsed = parse(files, &mmakefile("$(HOST_CC) $(HOST_LDFLAGS) $^ -o $@"));
    let [program] = parsed.targets.as_slice() else {
        panic!("{:#?}", parsed.targets);
    };
    assert_eq!(program.mmake_name, "fixture-maker");
    assert!(program.host_compiler);
    let (output, inputs, commands) = commands(&parsed);
    assert_eq!(output, None);
    assert_eq!(
        inputs,
        [format!("${{AROS_BUILD_DIR}}/gen/{RECIPE_DIR}/maker")]
    );
    assert_eq!(commands[0].last().map(String::as_str), Some("--all"));
    // The program expects the directory that another rule makes.
    let generator = &parsed.system_files[0].generated[0];
    assert_eq!(
        generator.created,
        ["${AROS_BUILD_DIR}/SYS/Devs/Countries".to_owned()]
    );

    // A link step that does more is no plain program.
    for link in [
        "$(HOST_CC) $^ -o $@ && strip $@",
        "$(HOST_CC) $< -o $@",
        "$(HOST_CC) $^ -o $@ > log",
    ] {
        assert!(parse(files, &mmakefile(link)).targets.is_empty(), "{link}");
    }
}

/// The texts of the only declaration, without the root directory.
fn texts(parsed: &ParsedMmakefile) -> Vec<(String, String)> {
    assert!(
        parsed.skipped_copy_directories.is_empty(),
        "{:#?}",
        parsed.skipped_copy_directories
    );
    let [rule] = parsed.system_files.as_slice() else {
        panic!("{:#?}", parsed.system_files);
    };
    rule.texts
        .iter()
        .map(|(file, text)| (file.replace("${AROS_BUILD_DIR}/SYS/", ""), text.clone()))
        .collect()
}

#[test]
fn a_recipe_writes_a_text_line_by_line() {
    let parsed = parse(
        &[],
        "#MM\nfixture : $(AROS_DEVS)/AUX\n\n\
         $(AROS_DEVS)/AUX : | $(AROS_DEVS)\n\
         \t@$(ECHO) \"Generating $@...\"\n\
         \t@$(ECHO) '/* A -- \"8N1\" > *' > $@\n\
         \t@$(ECHO) '' >> $@\n\
         \t@$(ECHO) 'Unit      = 0' >>$@\n",
    );
    assert_eq!(
        texts(&parsed),
        pairs(&[("Devs/AUX", "/* A -- \"8N1\" > *\n\nUnit      = 0\n")])
    );
}

#[test]
fn a_recipe_may_write_other_files_than_its_target() {
    let parsed = parse(
        &["one"],
        "#MM\nfixture : $(AROS_DEVS)/theme.default\n\n\
         $(AROS_DEVS)/theme.default : one\n\
         \t@if [ ! \"\" = \"classic\" ]; then $(ECHO) \"T:Ice\" > $(AROS_DEVS)/theme.var ; fi\n\
         \t@if [ \"\" = \"classic\" ]; then $(ECHO) \"no\" > $(AROS_DEVS)/classic ; fi\n\
         \t@$(ECHO) \"T:Ice\" > $(AROS_FONTS)/theme.default\n",
    );
    assert_eq!(
        texts(&parsed),
        pairs(&[
            ("Devs/theme.var", "T:Ice\n"),
            ("Fonts/theme.default", "T:Ice\n"),
        ])
    );
}

#[test]
fn outputs_that_are_not_plain_text_are_refused() {
    for (line, reason) in [
        ("$(CP) one > $@", "after a command other than `echo`"),
        ("$(ECHO) -n x > $@", "`echo -n` is not plain text"),
        ("$(ECHO) 'a\\nb' > $@", "is not plain text"),
        ("$(ECHO) x 2> $@", "numbered file"),
        ("$(ECHO) * > $@", "the pattern * in a text"),
        ("$(ECHO) x > a > $@", "two outputs"),
        ("$(ECHO) x >", "a redirection without a file"),
        ("$(ECHO) x > one", "is not a file of the system image"),
    ] {
        refused(
            &["one"],
            &format!("#MM\nfixture : $(AROS_DEVS)/x\n\n$(AROS_DEVS)/x : one\n\t@{line}\n"),
            reason,
        );
    }
}

#[test]
fn a_rule_without_a_recipe_adds_files_to_a_macro_target() {
    let parsed = parse(
        &["one", "two"],
        "#MM- workbench : fixture\n\
         %copy_files_q mmake=fixture files=\"one\" dst=$(AROS_DEVS)\n\n\
         fixture : $(AROS_DEVS)/sub/two\n\n\
         $(AROS_DEVS)/sub/two : two\n\t@$(CP) $< $@\n",
    );
    assert_eq!(copies(&parsed), pairs(&[("two", "Devs/sub/two")]));
    assert_eq!(parsed.copy_directories.len(), 1);
    let mut graph = DependencyGraph::new();
    graph.add_copy_directories(parsed.copy_directories);
    assert!(graph.add_system_files(parsed.system_files).is_empty());
    let cmake = generate_cmake(&graph);
    // The engine attaches the files to the target of the macro.
    let list = cmake.find("aros_copy_dir_recursive(").unwrap();
    assert!(list < cmake.find("aros_copy_system_files(").unwrap());
}

#[test]
fn file_lists_of_two_directories_join_in_one_metatarget() {
    let lists = |name: &str| {
        parse(
            &["one", "two"],
            &format!(
                "%copy_files_q mmake=fixture files=\"{name}\" dst=$(AROS_DEVS)/{name}-directory\n"
            ),
        )
        .copy_directories
    };
    let mut graph = DependencyGraph::new();
    assert!(graph.add_copy_directories(lists("one")).is_empty());
    assert!(graph.add_copy_directories(lists("two")).is_empty());
    assert_eq!(graph.copy_directories.len(), 1);
    let [rule] = graph.system_files.as_slice() else {
        panic!("{:#?}", graph.system_files);
    };
    assert_eq!(rule.owner, "fixture");
    assert_eq!(
        rule.copies[0].1,
        "${AROS_BUILD_DIR}/SYS/Devs/two-directory/two"
    );
}

#[test]
fn a_fetched_plain_file_is_copied_after_its_fetch() {
    let graph = |archive: &str| {
        let parsed = parse(
            &[],
            &format!(
                "%fetch mmake=ids-fetch archive_origins=\"https://example.org/\" \\\n    \
                 archive=\"{archive}\" suffixes=\"\" location=$(GENDIR)/$(CURDIR)\n\n\
                 %copy_files_q mmake=ids files=\"pci.ids\" src=$(GENDIR)/$(CURDIR) \
                 dst=$(AROS_DEVS)\n"
            ),
        );
        assert!(parsed.skipped_copy_directories.is_empty());
        let mut graph = DependencyGraph::new();
        graph.fetches = parsed.fetches;
        graph.add_copy_directories(parsed.copy_directories);
        graph
    };
    let mut known = graph("pci.ids");
    assert!(known.resolve_copy_directories().is_empty());
    assert_eq!(known.copy_directories[0].dependencies, ["ids-fetch"]);

    let mut unknown = graph("usb.ids");
    let skipped = unknown.resolve_copy_directories();
    assert!(skipped[0].contains("no %fetch provides"), "{skipped:#?}");
    assert!(unknown.copy_directories.is_empty());
}

#[test]
fn tests_below_the_sdk_directory_belong_to_the_image() {
    let recipe = |directory: &str| {
        format!(
            "OUT := $(AROSDIR)/{directory}\n#MM\nfixture : $(OUT)/one.rexx\n\n\
             $(OUT)/one.rexx : one.rexx\n\t@$(CP) $< $@\n"
        )
    };
    let parsed = parse(&["one.rexx"], &recipe("Developer/Debug/Tests/rexx"));
    assert_eq!(
        copies(&parsed),
        pairs(&[("one.rexx", "Developer/Debug/Tests/rexx/one.rexx")])
    );
    // The SDK itself has models of its own.
    let parsed = parse(&["one.rexx"], &recipe("Developer/lib"));
    assert!(parsed.system_files.is_empty(), "{:#?}", parsed.system_files);
}

#[test]
fn newer_inputs_are_all_inputs_of_a_missing_file() {
    let parsed = parse(
        &["test.script"],
        "OUT := $(AROSDIR)/Installer\nSCRIPT := test.script\n#MM\nfixture : $(OUT)/$(SCRIPT)\n\n\
         $(OUT)/$(SCRIPT) : $(SCRIPT)\n\t@$(MKDIR) $(OUT)\n\t@$(CP) $? $@\n",
    );
    assert_eq!(
        copies(&parsed),
        pairs(&[("test.script", "Installer/test.script")])
    );
}

#[test]
fn a_rule_that_only_names_another_metatarget_reaches_its_files() {
    let parsed = parse(
        &["one"],
        "#MM\nouter : inner\n\n#MM\ninner : $(AROS_DEVS)/one\n\n\
         $(AROS_DEVS)/one : one\n\t@$(CP) $< $@\n",
    );
    assert_eq!(copies(&parsed), pairs(&[("one", "Devs/one")]));
    assert!(
        parsed
            .meta_rules
            .iter()
            .any(|rule| rule.name == "outer" && rule.dependencies == ["inner"]),
        "{:#?}",
        parsed.meta_rules
    );
}

#[test]
fn a_pattern_rule_installs_every_header_below_a_directory() {
    let recipe = "INC := $(AROSDIR)/Developer/include/drm\n\
         FILES := $(shell cd $(SRCDIR)/$(CURDIR)/include && find . -type f | sed 's|^\\./||')\n\
         DEST := $(addprefix $(INC)/,$(FILES)) $(addprefix $(GENINCDIR)/drm/,$(FILES))\n\
         $(INC)/% : $(SRCDIR)/$(CURDIR)/include/%\n\
         \t@$(IF) $(TEST) ! -d $(dir $@) ; then $(MKDIR) $(dir $@) ; else $(NOP) ; fi\n\
         \t$(Q)$(CP) $< $@\n\
         $(GENINCDIR)/drm/% : $(SRCDIR)/$(CURDIR)/include/%\n\
         \t$(Q)$(CP) $< $@\n\
         #MM- includes : fixture\n\n#MM\nfixture : $(DEST)\n";
    let files = ["include/linux/a.h", "include/b.h"];
    let parsed = parse(&files, recipe);
    assert_eq!(
        copies(&parsed),
        pairs(&[
            ("include/b.h", "Developer/include/drm/b.h"),
            ("include/linux/a.h", "Developer/include/drm/linux/a.h"),
            ("include/b.h", "${AROS_GENINC_DIR}/drm/b.h"),
            ("include/linux/a.h", "${AROS_GENINC_DIR}/drm/linux/a.h"),
        ])
    );
    // Without a source the metatarget is reported as one nothing produces.
    let missing = recipe.replace("$(addprefix $(INC)/,$(FILES))", "$(INC)/none.h");
    let parsed = parse(&files, &missing);
    assert!(parsed.system_files.is_empty(), "{:#?}", parsed.system_files);
    assert!(
        parsed
            .native_graph_errors
            .iter()
            .any(|error| error.message.contains("provider fixture has no")),
        "{:#?}",
        parsed.native_graph_errors
    );
}

#[test]
fn a_rule_adds_headers_to_those_of_a_module() {
    let recipe = "INC := $(AROSDIR)/Developer/include/drm\n\
         $(INC)/% : include/%\n\t$(Q)$(CP) $< $@\n\
         #MM\nworkbench-libs-fixture-includes : $(INC)/b.h\n\
         %build_module mmake=workbench-libs-fixture modname=fixture modtype=library files=main\n";
    let files = ["include/b.h", "main.c", "fixture.conf"];
    assert_eq!(
        copies(&parse(&files, recipe)),
        pairs(&[("include/b.h", "Developer/include/drm/b.h")])
    );
    let unknown = recipe.replace("$(INC)/b.h", "$(shell generate)");
    refused(
        &files,
        &unknown,
        "workbench-libs-fixture-includes is not staged",
    );
}
