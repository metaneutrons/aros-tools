use super::Recipes;
use crate::{
    ast::PythonOutputsDecl,
    collector::port_inventory::Inventory,
    fetch::collect_source_fetches,
    make_vars::collect_port_scope,
    testing::{TempTree, dirs, target_context},
};
use std::{fs, path::Path};

const VARS: &str = "S := $(PORTSDIR)/owned/pkg\nG := $(GENDIR)/lib/pkg\n";

/// Reads the group `make` from a recipe with a port of a few files.
fn group(body: &str) -> Option<Result<PythonOutputsDecl, String>> {
    with_recipes(body, true, |recipes| recipes.group("make"))
}

fn with_recipes<T>(body: &str, unpacked: bool, read: impl FnOnce(&Recipes<'_>) -> T) -> T {
    let tree = TempTree::new();
    let mut dirs = dirs();
    dirs.set_materialized_path("AROS_PORTS_DIR", tree.0.clone());
    let port = tree.0.join("owned/pkg");
    if unpacked {
        fs::create_dir_all(port.join("lib")).unwrap();
        for name in [
            "gen.py",
            "data.xml",
            "cbindgen.toml",
            "lib/lib.rs",
            "p.y",
            "s.l",
        ] {
            fs::write(port.join(name), "").unwrap();
        }
    }
    fs::write(tree.0.join("local.sh"), "").unwrap();
    let (fetches, _, _) = collect_source_fetches(
        "%fetch mmake=fetch-pkg archive=pkg destination=$(PORTSDIR)/owned suffixes=tar.gz archive_origins=https://example.invalid",
        Path::new(""),
        &tree.0,
        None,
        None,
    );
    let body = format!("{VARS}{body}");
    let (scope, states) = collect_port_scope(&body, &target_context("x86_64", "pc", ""), &dirs);
    let inventory = Inventory {
        joined: &body,
        states: &states,
        scope: &scope,
        root: &tree.0,
        rel_dir: Path::new(""),
        dirs: &dirs,
        fetches: &fetches,
    };
    read(&Recipes::new(&inventory))
}

fn read(body: &str) -> PythonOutputsDecl {
    group(body).expect(body).expect(body)
}

fn arguments(group: &PythonOutputsDecl, job: usize) -> Vec<&str> {
    group.jobs[job]
        .arguments
        .iter()
        .map(String::as_str)
        .collect()
}

#[test]
fn a_metatarget_recipe_names_its_products_in_any_position() {
    let group = read(
        "make :\n\t@$(ECHO) \"Generating\"\n\t@$(MKDIR) -p $(G)\n\t@XML=$(S)/data.xml && PYTHONPATH=\"$(S)/lib:$$PYTHONPATH\" && export PYTHONPATH && python3 $(S)/gen.py $(G)/a.h $(G)/a.c \"$$XML\" && python3 $(S)/gen.py -p $(S)/lib/ > $(G)/b.c && $(ECHO) '#define REV \"\"' > \"$(G)/rev.h\"\n",
    );
    assert_eq!(group.fetch_target, "fetch-pkg");
    assert_eq!(group.source_root, "${AROS_PORTS_DIR}/owned/pkg");
    assert_eq!(group.build_root, "${AROS_BUILD_DIR}/gen/lib/pkg");
    assert_eq!(group.source_inputs, ["data.xml"]);
    assert_eq!(group.jobs.len(), 3);
    assert_eq!(group.jobs[0].output, "a.h");
    assert_eq!(group.jobs[0].siblings, ["a.c"]);
    assert_eq!(
        arguments(&group, 0),
        [
            "--python-path=${AROS_PORTS_DIR}/owned/pkg/lib",
            "python",
            "@PRODUCT@/a.h",
            "@PRODUCT@/a.c",
            "${AROS_PORTS_DIR}/owned/pkg/data.xml",
        ]
    );
    assert_eq!(group.jobs[1].output, "b.c");
    assert_eq!(arguments(&group, 1)[1..3], ["--stdout", "python"]);
    assert_eq!(group.jobs[2].output, "rev.h");
    assert_eq!(
        arguments(&group, 2)[..],
        ["--stdout", "text", "#define REV \"\""]
    );
}

#[test]
fn file_rules_chain_and_publish_grouped_targets_once() {
    let group = read(
        "RUST_CBINDGEN_VERSION := 0.29.4\nmake : $(G)/last.h $(G)/x/one.c $(G)/api.h\n$(G)/last.h : $(S)/gen.py $(G)/x/one.h\n\t$(PYTHON) $(PYTHON_FLAGS) $< --from $(G)/x/one.h > $@.tmp && $(MV) -f $@.tmp $@\n$(G)/x/one.c $(G)/x/one.h &: $(SRCDIR)/local.sh\n\t$(SHELL) $(SRCDIR)/local.sh $(S)/lib $(G)/x \"$(PYTHON)\" || ($(RM) $(G)/x/one.c; false)\n$(G)/api.h : $(S)/lib/lib.rs\n\t$(HOST_CBINDGEN) -q --config $(S)/cbindgen.toml --output $@ -- $(S)/lib/lib.rs\n",
    );
    assert_eq!(group.jobs.len(), 3);
    // The prerequisite runs first, and a directory argument stands for the
    // targets the rule declares below it.
    assert!(group.jobs[0].local_script);
    assert_eq!(group.jobs[0].output, "x/one.c");
    assert_eq!(group.jobs[0].siblings, ["x/one.h"]);
    assert_eq!(
        arguments(&group, 0),
        [
            "sh",
            "${AROS_PORTS_DIR}/owned/pkg/lib",
            "@PRODUCT@/x",
            "@PYTHON@"
        ]
    );
    assert_eq!(group.jobs[1].output, "last.h");
    assert_eq!(group.jobs[1].depends_on_outputs, ["x/one.h"]);
    assert_eq!(
        arguments(&group, 2)[..3],
        ["--tool-version=0.29.4", "cbindgen", "-q"]
    );
    assert!(
        group
            .local_inputs
            .contains(&"${AROS_SOURCE_DIR}/local.sh".to_owned())
    );
}

#[test]
fn unsupported_recipes_are_rejected_and_other_recipes_ignored() {
    let rule = "make :\n\tpython3 $(S)/gen.py $(S)/data.xml > $(G)/a.c\n";
    assert_eq!(read(rule).jobs.len(), 1);
    for bad in [
        rule.replace("gen.py", "missing.py"),
        rule.replace("$(S)/gen.py", "/usr/gen.py"),
        rule.replace("$(S)/gen.py", "$(PORTSDIR)/foreign/gen.py"),
        rule.replace("$(S)/data.xml", "/etc/data.xml"),
        rule.replace("$(S)/data.xml", "`id`"),
        rule.replace("$(S)/data.xml", "$$HOME"),
        rule.replace("$(G)/a.c", "/tmp/a.c"),
        rule.replace("$(G)/a.c", "$(G)/../a.c"),
        rule.replace("> $(G)/a.c", "> $(G)/a.c $(G)/b.c"),
        rule.replace("> $(G)/a.c", "--out $(G)/b.c > $(G)/a.c"),
        rule.replace("> $(G)/a.c", "| tee $(G)/a.c"),
        rule.replace("> $(G)/a.c", ""),
        rule.replace("\n\t", "\n\tcurl example.invalid\n\t"),
        rule.repeat(2),
        "make : $(G)/a.c\n$(G)/a.c : $(G)/a.c\n\t$(PYTHON) $(S)/gen.py > $@\n".to_owned(),
        "make : $(G)/a.c\n$(G)/a.c $(G)/b.c &: $(S)/gen.py\n\t$(PYTHON) $< $(G)/a.c\n".to_owned(),
    ] {
        assert!(!matches!(group(&bad), Some(Ok(_))), "{bad}");
    }
    assert!(group("make :\n\t$(CP) $(S)/data.xml $(G)/data.xml\n").is_none());
    assert!(group("other :\n\tpython3 $(S)/gen.py > $(G)/a.c\n").is_none());
    assert!(group(&format!("ifeq (a,b)\n{rule}endif\n")).is_none());
}

#[test]
fn a_port_that_is_not_unpacked_says_nothing_about_its_recipe() {
    let rule = "make :\n\tpython3 $(S)/gen.py $(S)/data.xml > $(G)/a.c\n";
    assert!(with_recipes(rule, false, |recipes| recipes.group("make")).is_none());
    // An unpacked port without the script is a real mismatch.
    let missing = rule.replace("gen.py", "missing.py");
    assert!(matches!(group(&missing), Some(Err(_))));
}

#[test]
fn a_file_is_traced_to_the_metatarget_that_makes_it() {
    let rules = "make : $(G)/a.c\n$(G)/a.c : $(S)/gen.py\n\t$(PYTHON) $< > $@\n";
    let product = "${AROS_BUILD_DIR}/gen/lib/pkg/a.c";
    let owner = |file: &str| {
        with_recipes(rules, true, |recipes| {
            recipes.group_making(file).map(|group| group.owner)
        })
    };
    assert_eq!(owner(product), Some(read(rules).owner));
    assert_eq!(owner("${AROS_BUILD_DIR}/gen/lib/pkg/b.c"), None);
}

#[test]
fn pattern_rules_and_target_variables_apply_to_each_file() {
    let group = read(
        "make : $(G)/v1_a.c $(G)/v2_a.c\n$(G)/v1_a.c : LEVEL := 1\n$(G)/v2_a.c : LEVEL := 2\n$(G)/%_a.c : $(S)/gen.py\n\t$(PYTHON) $< --level $(LEVEL) --stem $* > $@\n",
    );
    assert_eq!(group.jobs.len(), 2);
    for (job, level, stem) in [(0, "1", "v1"), (1, "2", "v2")] {
        assert_eq!(group.jobs[job].output, format!("{stem}_a.c"));
        assert_eq!(
            arguments(&group, job),
            ["--stdout", "python", "--level", level, "--stem", stem],
        );
    }
}

#[test]
fn flex_bison_and_printf_are_driver_tools() {
    let group = read(
        "make : $(G)/s.c $(G)/p.c $(G)/w.c\n$(G)/s.c : $(S)/s.l\n\t$(LEX) -o $@ $<\n$(G)/p.c $(G)/p.h &: $(S)/p.y\n\t$(BISON) -o $(G)/p.c --defines=$(G)/p.h $<\n$(G)/w.c :\n\t@printf '#define V %s\\n' 42 > $@\n",
    );
    let tool = |output: &str| {
        let at = group.jobs.iter().position(|job| job.output == output);
        let at = at.unwrap_or_else(|| panic!("{output}: {:?}", group.jobs));
        arguments(&group, at)
            .into_iter()
            .find(|word| !word.starts_with("--"))
            .unwrap()
    };
    assert_eq!(tool("s.c"), "flex");
    assert_eq!(tool("p.c"), "bison");
    assert_eq!(tool("w.c"), "printf");
    // A backslash would not survive a CMake list.
    let printed = group.jobs.iter().position(|job| job.output == "w.c");
    let words = arguments(&group, printed.unwrap());
    assert!(words.contains(&"#define V %s%n"), "{words:?}");
    assert!(group.requires_flex_bison);
}

#[test]
fn flex_has_two_make_variable_names() {
    let rule = "make : $(G)/s.c\n$(G)/s.c : $(S)/s.l\n\t$(LEX) -o $@ $<\n";
    let other = rule.replace("$(LEX)", "$(FLEX)");
    assert_eq!(arguments(&read(rule), 0), arguments(&read(&other), 0));
}

#[test]
fn sed_inserts_lines_into_the_file_the_previous_command_made() {
    let rule = "make :\n\tpython3 $(S)/gen.py > $(G)/a.h\n\t@sed -i '/^enum class/i #ifdef G\\n#undef G\\n#endif' $(G)/a.h\n";
    let edited = read(rule);
    assert_eq!(edited.jobs.len(), 1);
    assert_eq!(
        arguments(&edited, 0),
        [
            "--insert=^enum class%n#ifdef G%n#undef G%n#endif",
            "--stdout",
            "python"
        ]
    );
    assert_eq!(
        arguments(&read(&rule.replace("sed", "$(SED)")), 0),
        arguments(&edited, 0)
    );
    for bad in [
        rule.replace("-i", "-n"),
        rule.replace("-i", "-i.bak"),
        rule.replace("^enum class", "enum.*"),
        rule.replace("/i ", "/d "),
        rule.replace("' $(G)/a.h", "' $(G)/b.h"),
        rule.replace("' $(G)/a.h", "' $(S)/data.xml"),
    ] {
        assert!(matches!(group(&bad), Some(Err(_))), "{bad}");
    }
}

#[test]
fn a_cleanup_names_directories_the_recipe_makes() {
    let recipe = |removed: &str| {
        format!(
            "make : $(G)/last.h\n$(G)/last.h : $(S)/data.xml\n\t@$(SHELL) $(SRCDIR)/local.sh $(S)/lib $(G) ${{AROS_HOST_TOOL_DIR}}/bin/tool || ($(RM) -r {removed}; false)\n"
        )
    };
    let made = read(&recipe("$(G)/set $@"));
    assert_eq!(made.jobs[0].output, "last.h");
    assert_eq!(
        arguments(&made, 0),
        [
            "--tree=set",
            "sh",
            "${AROS_PORTS_DIR}/owned/pkg/lib",
            "@PRODUCT@/.",
            "${AROS_HOST_TOOL_DIR}/bin/tool",
        ]
    );
    // Only a directory below the products of the recipe is one.
    let foreign = group(&recipe("$(S)/lib $@")).unwrap().unwrap_err();
    assert!(foreign.contains("unsafe product directory"), "{foreign}");
}
