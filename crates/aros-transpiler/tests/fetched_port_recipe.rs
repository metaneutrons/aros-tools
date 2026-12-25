//! Sources and generators of a fetched port, read from the recipe alone.
use aros_transpiler::ast::ParsedMmakefile;
use aros_transpiler::{
    collect_mmakefile_fetches_with_context, dirs::DirVars,
    parse_mmakefile_with_dirs_and_context_and_fetches, DependencyGraph, TargetContext,
};
use std::fs;
use std::path::Path;

const CENTRAL: &str = "%fetch mmake=demo-fetch archive=demo-1 destination=$(PORTSDIR)/demo suffixes=tar.gz archive_origins=https://example.invalid\n";

/// Mesa's shape: listed files found by wildcards, a generated member behind
/// `objs=`, a second archive without members and a header both libraries need.
const LIBRARY: &str = "\
include $(SRCDIR)/central/demo.cfg
G := $(GENDIR)/demo/$(CURDIR)
FILES := $(patsubst $(S)/src/%,%,$(wildcard $(S)/src/*.c $(S)/src/../extra/*.c))
MADE := made/table.c
#MM demo-NAME : demo-NAME-generated
#MM
demo-NAME-generated : $(addprefix $(G)/,$(MADE)) $(GENDIR)/demo/shared/common.h
$(G)/made/%.c : $(S)/gen/%.py
\t$(Q)$(PYTHON) $(PYTHON_FLAGS) $< > $@
$(GENDIR)/demo/shared/common.h : $(S)/gen/table.py
\t$(Q)$(PYTHON) $(PYTHON_FLAGS) $< --header > $@
-include $(G)/made/table.d
%build_linklib mmake=demo-NAME libname=NAME srcdir=$(S)/src files=\"$(FILES:.c=)\" objs=\"$(addprefix $(G)/,$(MADE:.c=.o))\" usetree=yes
%rule_compile_multi mmake=demo-NAME-objects basenames=\"$(addprefix $(G)/,$(MADE:.c=))\" targetdir=\"$(G)\" cppflags=$(demo-NAME_CPPFLAGS) compiler=target srcdir=\"$(G)\" usetree=yes
%build_linklib mmake=demo-NAME-none libname=NAMEnone files=\"$(patsubst %.c,%,$(wildcard $(S)/none/*.c))\"
";

struct Tree {
    root: tempfile::TempDir,
    context: TargetContext,
}

impl Tree {
    fn new(unpacked: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        for (directory, text) in [
            ("central", CENTRAL.to_owned()),
            ("one", LIBRARY.replace("NAME", "one")),
            ("two", LIBRARY.replace("NAME", "two")),
        ] {
            let directory = root.path().join("source").join(directory);
            fs::create_dir_all(&directory).unwrap();
            fs::write(directory.join("mmakefile.src"), text).unwrap();
        }
        let shared = root.path().join("source/central/demo.cfg");
        fs::write(shared, "S := $(PORTSDIR)/demo/demo-1\n").unwrap();
        fs::create_dir(root.path().join("ports")).unwrap();
        if unpacked {
            for file in ["src/a.c", "src/b.c", "extra/c.c", "gen/table.py"] {
                let file = root.path().join("ports/demo/demo-1").join(file);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, "").unwrap();
            }
        }
        let text = |value: &str| Some(value.to_owned());
        Self {
            root,
            context: TargetContext {
                cpu: text("x86_64"),
                platform: text("pc"),
                toolchain: text("llvm"),
                ..TargetContext::default()
            },
        }
    }

    fn parse(&self, name: &str) -> ParsedMmakefile {
        let source = self.root.path().join("source");
        let file = |name: &str| source.join(Path::new(name)).join("mmakefile.src");
        let fetches =
            collect_mmakefile_fetches_with_context(&file("central"), &source, &self.context)
                .unwrap();
        let mut dirs = DirVars::load(&source);
        dirs.set_materialized_path("AROS_PORTS_DIR", self.root.path().join("ports"));
        parse_mmakefile_with_dirs_and_context_and_fetches(
            &file(name),
            &source,
            &dirs,
            &self.context,
            &fetches,
        )
        .unwrap()
    }
}

#[test]
fn an_unpacked_port_yields_complete_archives_and_their_generators() {
    let parsed = Tree::new(true).parse("one");
    assert!(
        parsed.capability_errors.is_empty(),
        "{:#?}",
        parsed.capability_errors
    );
    let archive = |name: &str| {
        parsed
            .targets
            .iter()
            .find(|target| target.mmake_name == name)
            .unwrap_or_else(|| panic!("{name}: {parsed:#?}"))
    };
    let mut sources = archive("demo-one").source_files.clone();
    sources.sort();
    assert_eq!(
        sources,
        [
            "${AROS_BUILD_DIR}/gen/demo/one/made/table",
            "${AROS_PORTS_DIR}/demo/demo-1/extra/c",
            "${AROS_PORTS_DIR}/demo/demo-1/src/a",
            "${AROS_PORTS_DIR}/demo/demo-1/src/b",
        ]
    );
    let none = archive("demo-one-none");
    assert!(none.empty_archive && none.source_files.is_empty());

    let [group] = parsed.python_outputs.as_slice() else {
        panic!("{:#?}", parsed.python_outputs);
    };
    assert_eq!(group.consumers, ["demo-one"]);
    let mut files = group.files().collect::<Vec<_>>();
    files.sort();
    assert_eq!(
        files,
        [
            "${AROS_BUILD_DIR}/gen/demo/one/made/table.c",
            "${AROS_BUILD_DIR}/gen/demo/shared/common.h",
        ]
    );
}

#[test]
fn a_port_that_is_not_unpacked_is_reported_without_an_error() {
    let parsed = Tree::new(false).parse("one");
    assert!(
        parsed.capability_errors.is_empty(),
        "{:#?}",
        parsed.capability_errors
    );
    assert!(parsed.python_outputs.is_empty());
    assert!(parsed.targets.iter().all(|target| !target.empty_archive));
    for archive in ["demo-one", "demo-one-none"] {
        assert!(
            parsed
                .skipped_programs
                .iter()
                .any(|line| line.contains(&format!("mmake={archive} "))),
            "{:#?}",
            parsed.skipped_programs
        );
    }
}

#[test]
fn one_job_makes_a_file_two_recipes_make_equally() {
    let tree = Tree::new(true);
    let mut graph = DependencyGraph::new();
    for name in ["two", "one"] {
        for group in tree.parse(name).python_outputs {
            graph.add_python_outputs(group);
        }
    }
    let makers = |graph: &DependencyGraph| {
        graph
            .python_outputs
            .iter()
            .filter(|group| group.files().any(|file| file.ends_with("/shared/common.h")))
            .map(|group| (group.owner.clone(), group.consumers.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(makers(&graph).len(), 2);
    let mut different = DependencyGraph::new();
    for mut group in graph.python_outputs.clone() {
        if group.owner.contains("two") {
            for job in &mut group.jobs {
                job.arguments.push("--other".to_owned());
            }
        }
        different.add_python_outputs(group);
    }
    graph.share_equal_generator_jobs();
    let shared = makers(&graph);
    assert_eq!(shared.len(), 1, "{shared:?}");
    assert_eq!(shared[0].1, ["demo-one", "demo-two"]);
    // Two recipes that disagree stay visible as a conflict.
    different.share_equal_generator_jobs();
    assert_eq!(makers(&different).len(), 2);
}
