use super::*;
use crate::{
    fetch::collect_source_fetches,
    testing::{dirs, target_context, TempTree},
};
use std::fs;

fn owned(root: &Path) -> Vec<FetchDecl> {
    let (fetches, _, _) = collect_source_fetches(
        "%fetch mmake=fetch-sample archive=sample destination=$(PORTSDIR)/owned suffixes=tar.gz archive_origins=https://example.invalid",
        Path::new(""),root,None,None);
    assert_eq!(fetches.len(), 1);
    fetches
}

#[test]
fn literal_selection_preserves_order_and_rejects_ambiguous_or_unowned_input() {
    let tree = TempTree::new();
    let mut dirs = dirs();
    dirs.set_materialized_path("AROS_PORTS_DIR", tree.0.clone());
    let target = target_context("x86_64", "pc", "");
    let fetches = owned(&tree.0);
    let source = r#"src := $(PORTSDIR)/owned
IDS := $(shell $(SED) -n "/^ids = \[/,/^\]/p" $(src)/list | grep -o "'id[0-9a-f]*'" | tr -d "'")"#;
    let expand = |input: &str, owners: &[FetchDecl]| {
        let mut body = input.to_owned();
        expand_manifest(&mut body, &target, &dirs, &tree.0, Path::new(""), owners);
        body
    };
    fs::create_dir(tree.0.join("owned")).unwrap();
    let list = tree.0.join("owned/list");
    assert_eq!(expand(source, &fetches), source);
    let valid = "ids = [\n 'idaf',\n 'id01',\n]\n";
    fs::write(&list, valid).unwrap();
    assert!(expand(source, &fetches).ends_with("IDS := idaf id01"));
    assert_eq!(expand(source, &[]), source);
    for changed in [
        format!("SED := other\n{source}"),
        source.replace("/list", "/../list"),
        source.replace(" | grep", " | cat | grep"),
    ] {
        assert_eq!(expand(&changed, &fetches), changed);
    }
    for bad in [
        valid.replace("id01", "idaf"),
        valid.replace("id01", "idzz"),
        valid.replace(']', ""),
        valid.repeat(2),
        format!("ids = ['id02',\n]\n{valid}"),
    ] {
        fs::write(&list, bad).unwrap();
        assert_eq!(expand(source, &fetches), source);
    }
    #[cfg(unix)]
    {
        fs::rename(&list, tree.0.join("outside")).unwrap();
        fs::write(tree.0.join("outside"), valid).unwrap();
        std::os::unix::fs::symlink("../outside", &list).unwrap();
        assert_eq!(expand(source, &fetches), source);
    }
}

#[test]
fn mixed_inventory_requires_active_unambiguous_providers_and_real_inputs() {
    let tree = TempTree::new();
    let mut dirs = dirs();
    dirs.set_materialized_path("AROS_PORTS_DIR", tree.0.clone());
    let target = target_context("x86_64", "pc", "");
    let fetches = owned(&tree.0);
    fs::create_dir(tree.0.join("owned")).unwrap();
    let input = tree.0.join("owned/input.c");
    let script = tree.0.join("owned/gen.py");
    fs::write(&input, "").unwrap();
    fs::write(&script, "").unwrap();
    let sources = EvaluatedSources {
        declared: true,
        c: vec![
            "${AROS_PORTS_DIR}/owned/input".into(),
            format!("{GENERATED}test/unit"),
        ],
        ..Default::default()
    };
    let inv = Invocation {
        name: "build_linklib".into(),
        args: "mmake=client".into(),
        line: 0,
    };
    let check_plan = |body: &str, plan: Option<&crate::rust_rules::Plan>| {
        let (scope, states) = collect_port_scope(body, &target, &dirs);
        let inventory = Inventory {
            joined: body,
            states: &states,
            scope: &scope,
            root: &tree.0,
            rel_dir: Path::new(""),
            dirs: &dirs,
            fetches: &fetches,
        };
        let (groups, _) = inventory.groups(&inv, &sources, &Recipes::new(&inventory), plan);
        inventory.generated(&inv, &sources, plan, &groups).is_some()
    };
    let check = |body: &str| check_plan(body, None);
    let named="#MM client : produce\nproduce :\n\tpython3 $(PORTSDIR)/owned/gen.py --out-c \"$(GENDIR)/test/unit.c\" --out-h \"$(GENDIR)/test/unit.h\"";
    let grouped = named.replace(
        "produce :",
        "produce : $(GENDIR)/test/unit.c\n$(GENDIR)/test/unit.c $(GENDIR)/test/unit.h &: $(PORTSDIR)/owned/gen.py",
    );
    let independent="#MM client : produce\nproduce : $(GENDIR)/test/unit.c\n$(GENDIR)/test/unit.c $(GENDIR)/test/unit.h $(GENDIR)/test/aux.h : $(PORTSDIR)/owned/gen.py\n\t$(Q)$(PYTHON) $(PYTHON_FLAGS) $< -C $(GENDIR)/test/unit.c --extra-hdr $(GENDIR)/test/aux.h -H $(GENDIR)/test/unit.h";
    assert!(check(independent));
    let mut plan = crate::rust_rules::Plan::default();
    let output = format!("{GENERATED}test/unit.c");
    plan.aggregates
        .insert("produce".into(), vec![output.clone()]);
    plan.rules.push(crate::rust_rules::Rule {
        outputs: vec![output],
        byproducts: vec![],
        inputs: vec!["${AROS_PORTS_DIR}/owned/gen.py".into()],
        commands: vec![],
    });
    let planned = independent
        .replace("-C ", "--out-c ")
        .replace("-H ", "--out-h ");
    assert!(check_plan(&planned, Some(&plan)));
    for bad in [
        independent.replace(" -H $(GENDIR)/test/unit.h", ""),
        independent.replace("$<", "$@"),
        independent.replace("aux.h", "../aux.h"),
        independent.replace("/owned/", "/other/"),
        independent.replace(" -C ", " -C $(GENDIR)/test/unit.c -C "),
        independent.replace("$(Q)", "@$(IF) $(TEST) ! -d tmp ; bad\n\t$(Q)"),
        independent.repeat(2),
    ] {
        assert!(!check(&bad), "{bad}");
    }
    for body in [named, &grouped] {
        assert!(check(body), "{body}");
        assert!(!check(&body.replace("client", "other")));
        assert!(!check(
            &body.replace("--out-c \"$(GENDIR)/test/unit.c\"", "")
        ));
        assert!(!check(&format!("{body}\n{body}")));
        assert!(!check(&format!("ifeq (a,b)\n{body}\nendif")));
    }
    // A file rule names its products, so the recipe must make exactly those.
    assert!(!check(
        &grouped.replace("--out-h \"$(GENDIR)/test/unit.h\"", "")
    ));
    assert!(!check(&grouped.replace(
        "--out-h \"$(GENDIR)/test/unit.h\"",
        "--out-h \"$(GENDIR)/test/other.h\""
    )));
    fs::remove_file(&input).unwrap();
    assert!(!check(named));
    assert!(!check(independent));
    fs::write(&input, "").unwrap();
    fs::remove_file(&script).unwrap();
    assert!(!check(named));
    assert!(!check(independent));
}

#[test]
fn cold_and_broken_mixed_declarations_never_emit_a_local_only_archive() {
    let tree = TempTree::new();
    let mut dirs = dirs();
    dirs.set_materialized_path("AROS_PORTS_DIR", tree.0.clone());
    let target = target_context("x86_64", "pc", "");
    let fetches = owned(&tree.0);
    let lib = tree.0.join("lib");
    fs::create_dir(&lib).unwrap();
    fs::write(
        lib.join("paths.cfg"),
        "src := $(PORTSDIR)/owned\nout := $(GENDIR)/test\n",
    )
    .unwrap();
    fs::write(lib.join("local.c"), "").unwrap();
    let file = lib.join("mmakefile.src");
    fs::write(&file,r#"include $(SRCDIR)/$(CURDIR)/paths.cfg
#MM client : produce
%build_linklib mmake=client libname=sample files="$(src)/input $(out)/unit $(SRCDIR)/$(CURDIR)/local"
produce :
	python3 $(src)/gen.py --out-c "$(out)/unit.c" --out-h "$(out)/unit.h"
"#).unwrap();
    let parse = || {
        crate::parser::parse_mmakefile_with_dirs_and_context_and_fetches(
            &file, &tree.0, &dirs, &target, &fetches,
        )
        .unwrap()
    };
    let cold = parse();
    assert!(cold.targets.is_empty());
    assert_eq!(
        cold.source_inventory_patterns,
        ["${AROS_PORTS_DIR}/owned/input.c"]
    );
    fs::create_dir(tree.0.join("owned")).unwrap();
    fs::write(tree.0.join("owned/input.c"), "").unwrap();
    let incomplete = parse();
    assert!(incomplete.targets.is_empty());
    assert!(!incomplete.partial_source_lists.is_empty());
    assert!(incomplete.source_inventory_patterns.is_empty());
    fs::write(tree.0.join("owned/gen.py"), "").unwrap();
    let ready = parse();
    assert!(ready.partial_source_lists.is_empty());
    assert_eq!(ready.targets.len(), 1);
    assert_eq!(ready.targets[0].source_files.len(), 3);
}

#[test]
fn fetched_manifest_resolves_inventory_without_authorizing_native_selection() {
    let tree = TempTree::new();
    let mut dirs = dirs();
    dirs.set_materialized_path("AROS_PORTS_DIR", tree.0.clone());
    let mut target = target_context("x86_64", "pc", "");
    target
        .native_configuration_inputs
        .insert("config/target.cfg".into(), "FEATURE := enabled".into());
    let lib = tree.0.join("lib");
    fs::create_dir(&lib).unwrap();
    fs::create_dir(tree.0.join("owned")).unwrap();
    fs::write(
        tree.0.join("owned/list"),
        "ids = [\n 'idaf',\n 'id01',\n]\n",
    )
    .unwrap();
    for file in ["idaf.c", "id01.c"] {
        fs::write(tree.0.join("owned").join(file), "").unwrap();
    }
    fs::write(lib.join("paths.cfg"), "src := $(PORTSDIR)/owned\n").unwrap();
    let file = lib.join("mmakefile.src");
    fs::write(
        &file,
        r#"include $(SRCDIR)/$(CURDIR)/paths.cfg
IDS := $(shell $(SED) -n "/^ids = \[/,/^\]/p" $(src)/list | grep -o "'id[0-9a-f]*'" | tr -d "'")
%build_linklib mmake=client libname=sample files="$(addprefix $(src)/,$(IDS))"
"#,
    )
    .unwrap();
    let parsed = crate::parser::parse_mmakefile_with_dirs_and_context_and_fetches(
        &file,
        &tree.0,
        &dirs,
        &target,
        &owned(&tree.0),
    )
    .unwrap();
    assert!(parsed.partial_source_lists.is_empty());
    assert_eq!(parsed.targets.len(), 1);
    assert_eq!(
        parsed.targets[0].source_files,
        [
            "${AROS_PORTS_DIR}/owned/idaf",
            "${AROS_PORTS_DIR}/owned/id01"
        ]
    );
    assert!(parsed.native_graph_errors.iter().any(|d| d
        .context
        .as_ref()
        .and_then(|c| c.target.as_deref())
        == Some("client")
        && d.message.contains("native manifest binding")));
}
