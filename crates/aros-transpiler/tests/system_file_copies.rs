//! `%copy_files_q` into the system image.
//!
//! A MetaMake build installs data files, such as the `db` directory of AROSTCP,
//! with `%copy_files_q` into a directory below `SYS`. The CMake graph must
//! stage them too, and a declaration it cannot stage must be reported rather
//! than dropped: a dropped one leaves a file missing from the image with no
//! trace of why.

use aros_transpiler::{
    DependencyGraph, TargetContext, ast::CopyDirectoryDecl, dirs::DirVars, generate_cmake,
    parse_mmakefile_with_dirs_and_context,
};
use std::{fs, path::Path, process::Command};

const RECIPE_DIR: &str = "workbench/network/fixture/db";

fn context() -> TargetContext {
    TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        family: Some(String::new()),
        variant: Some(String::new()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        ..TargetContext::default()
    }
}

/// A source tree with one recipe directory holding `files` and `mmakefile`.
fn tree(files: &[&str], mmakefile: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("config")).unwrap();
    fs::write(
        root.path().join("config/make.cfg.in"),
        "AROS_DIR_AROS := AROS\nAROS_DIR_SYSTEM := System\n\
         AROSDIR := $(TARGETDIR)/$(AROS_DIR_AROS)\n\
         AROS_SYSTEM := $(AROSDIR)/$(AROS_DIR_SYSTEM)\n",
    )
    .unwrap();
    let directory = root.path().join(RECIPE_DIR);
    fs::create_dir_all(&directory).unwrap();
    for file in files {
        fs::write(directory.join(file), format!("{file}\n")).unwrap();
    }
    fs::write(directory.join("mmakefile.src"), mmakefile).unwrap();
    root
}

fn parse(root: &Path) -> aros_transpiler::ast::ParsedMmakefile {
    parse_mmakefile_with_dirs_and_context(
        &root.join(RECIPE_DIR).join("mmakefile.src"),
        root,
        &DirVars::load(root),
        &context(),
    )
    .unwrap()
}

const FIXED_LIST: &str = "#MM- parent : fixture-db\n\n\
    %copy_files_q mmake=fixture-db files=\"a.conf b.conf\" \\\n    dst=$(AROS_SYSTEM)/Network/Fixture/db\n";

#[test]
fn a_finite_list_into_the_system_image_becomes_a_staged_copy() {
    let root = tree(&["a.conf", "b.conf", "unlisted.conf"], FIXED_LIST);
    let parsed = parse(root.path());
    assert!(
        parsed.skipped_copy_directories.is_empty(),
        "{:#?}",
        parsed.skipped_copy_directories
    );
    let [copy] = parsed.copy_directories.as_slice() else {
        panic!("{:#?}", parsed.copy_directories);
    };
    assert_eq!(copy.name, "fixture-db");
    assert_eq!(copy.source, format!("${{AROS_SOURCE_DIR}}/{RECIPE_DIR}"));
    assert_eq!(
        copy.destination,
        "${AROS_BUILD_DIR}/SYS/System/Network/Fixture/db"
    );
    assert_eq!(copy.files, ["a.conf", "b.conf"]);
}

#[test]
fn a_wildcard_list_without_the_recipe_files_is_evaluated_from_the_source_tree() {
    // The shape that AROSTCP uses: every file of the directory but the recipe.
    let root = tree(
        &["general.conf", "netdb"],
        "#MM- parent : fixture-db\n\n\
         %copy_files_q mmake=fixture-db files=\"$(filter-out mmakefile.src mmakefile, $(call WILDCARD, *))\" \\\n    dst=$(AROS_SYSTEM)/Network/Fixture/db\n",
    );
    let parsed = parse(root.path());
    assert!(
        parsed.skipped_copy_directories.is_empty(),
        "{:#?}",
        parsed.skipped_copy_directories
    );
    let [copy] = parsed.copy_directories.as_slice() else {
        panic!("{:#?}", parsed.copy_directories);
    };
    let mut files = copy.files.clone();
    files.sort();
    assert_eq!(files, ["general.conf", "netdb"]);
}

#[test]
fn counter_probe_a_listed_file_that_does_not_exist_is_reported() {
    let root = tree(&["a.conf"], FIXED_LIST);
    let parsed = parse(root.path());
    assert!(parsed.copy_directories.is_empty());
    assert_eq!(parsed.skipped_copy_directories.len(), 1);
    let message = &parsed.skipped_copy_directories[0];
    assert!(
        message.contains("mmake=fixture-db is not staged"),
        "{message}"
    );
    assert!(
        message.contains("`b.conf` is not a regular file"),
        "{message}"
    );
}

#[cfg(unix)]
#[test]
fn counter_probe_a_symbolic_link_is_not_staged() {
    let root = tree(&["a.conf"], FIXED_LIST);
    let directory = root.path().join(RECIPE_DIR);
    fs::write(root.path().join("outside"), "x").unwrap();
    std::os::unix::fs::symlink(root.path().join("outside"), directory.join("b.conf")).unwrap();
    let parsed = parse(root.path());
    assert!(parsed.copy_directories.is_empty());
    assert!(
        parsed.skipped_copy_directories[0].contains("`b.conf` is not a regular file"),
        "{:#?}",
        parsed.skipped_copy_directories
    );
}

#[test]
fn counter_probe_a_destination_outside_the_system_image_is_reported() {
    let root = tree(
        &["a.conf", "b.conf"],
        "#MM- parent : fixture-db\n\n\
         %copy_files_q mmake=fixture-db files=\"a.conf b.conf\" \\\n    dst=$(GENDIR)/Fixture\n",
    );
    let parsed = parse(root.path());
    assert!(parsed.copy_directories.is_empty());
    assert_eq!(parsed.skipped_copy_directories.len(), 1);
    assert!(
        parsed.skipped_copy_directories[0].contains("is not below the system image"),
        "{:#?}",
        parsed.skipped_copy_directories
    );
}

#[test]
fn counter_probe_a_developer_destination_is_left_to_its_own_capability() {
    // The SDK capability owns these; neither a staged copy nor a report here.
    let root = tree(
        &["a.conf"],
        "#MM- parent : fixture-db\n\n\
         %copy_files_q mmake=fixture-db files=\"a.conf\" \\\n    dst=$(AROS_DEVELOPER)/bin\n",
    );
    let parsed = parse(root.path());
    assert!(parsed.copy_directories.is_empty());
    assert!(parsed.skipped_copy_directories.is_empty());
}

#[test]
fn counter_probe_a_copy_inside_a_recipe_belongs_to_a_hand_written_rule() {
    let root = tree(
        &["a.conf"],
        "fixture-db :\n\t%copy_files_q mmake=fixture-db files=\"a.conf\" dst=$(AROS_SYSTEM)/Network/Fixture/db\n",
    );
    let parsed = parse(root.path());
    assert!(parsed.copy_directories.is_empty());
    assert!(parsed.skipped_copy_directories.is_empty());
}

#[test]
fn counter_probe_an_unknown_argument_is_reported() {
    let root = tree(
        &["a.conf"],
        "#MM- parent : fixture-db\n\n\
         %copy_files_q mmake=fixture-db files=\"a.conf\" extra=1 \\\n    dst=$(AROS_SYSTEM)/Network/Fixture/db\n",
    );
    let parsed = parse(root.path());
    assert!(parsed.copy_directories.is_empty());
    assert!(
        parsed.skipped_copy_directories[0].contains("unsupported or duplicate arguments"),
        "{:#?}",
        parsed.skipped_copy_directories
    );
}

fn declaration(files: &[&str]) -> CopyDirectoryDecl {
    CopyDirectoryDecl {
        name: "fixture-db".to_owned(),
        source: "${AROS_SOURCE_DIR}/fixture".to_owned(),
        destination: "${AROS_BUILD_DIR}/SYS/System/Fixture".to_owned(),
        file: "fixture/mmakefile.src".to_owned(),
        line: 1,
        dependencies: Vec::new(),
        files: files.iter().map(|file| (*file).to_owned()).collect(),
        exclude_files: Vec::new(),
    }
}

#[test]
fn several_lines_for_one_target_join_their_lists() {
    let mut graph = DependencyGraph::new();
    let skipped = graph.add_copy_directories(vec![
        declaration(&["a.conf", "b.conf"]),
        declaration(&["b.conf", "c.conf"]),
    ]);
    assert!(skipped.is_empty(), "{skipped:#?}");
    assert_eq!(graph.copy_directories.len(), 1);
    assert_eq!(
        graph.copy_directories[0].files,
        ["a.conf", "b.conf", "c.conf"]
    );
}

#[test]
fn a_whole_directory_copy_covers_a_list_of_the_same_directories() {
    let mut graph = DependencyGraph::new();
    let skipped = graph.add_copy_directories(vec![declaration(&["a.conf"]), declaration(&[])]);
    assert!(skipped.is_empty(), "{skipped:#?}");
    assert!(graph.copy_directories[0].files.is_empty());
}

#[test]
fn counter_probe_a_directory_copy_that_excludes_a_listed_file_does_not_cover_it() {
    let mut whole = declaration(&[]);
    whole.exclude_files = vec![".conf".to_owned()];
    for (first, second) in [
        (declaration(&["a.conf"]), whole.clone()),
        (whole.clone(), declaration(&["a.conf"])),
        (whole.clone(), declaration(&[])),
    ] {
        let mut graph = DependencyGraph::new();
        let skipped = graph.add_copy_directories(vec![first, second]);
        assert_eq!(skipped.len(), 1, "{skipped:#?}");
    }
    let mut graph = DependencyGraph::new();
    let skipped = graph.add_copy_directories(vec![declaration(&["a.txt"]), whole]);
    assert!(skipped.is_empty(), "{skipped:#?}");
    assert!(graph.copy_directories[0].files.is_empty());
    assert_eq!(graph.copy_directories[0].exclude_files, [".conf"]);
    assert!(generate_cmake(&graph).contains("    EXCLUDE_FILES\n"));
}

#[test]
fn a_list_joins_another_one_only_when_no_file_has_two_sources() {
    let add = |change: &dyn Fn(&mut CopyDirectoryDecl)| {
        let mut other = declaration(&["a.conf"]);
        change(&mut other);
        let mut graph = DependencyGraph::new();
        let skipped = graph.add_copy_directories(vec![declaration(&["a.conf"]), other]);
        assert_eq!(graph.copy_directories.len(), 1);
        (skipped.len(), graph.system_files.len())
    };
    let elsewhere = "${AROS_BUILD_DIR}/SYS/System/Elsewhere";
    assert_eq!(add(&|other| other.destination = elsewhere.into()), (0, 1));
    // Counter probes: one file from two directories, and a whole directory.
    let source = "${AROS_SOURCE_DIR}/workbench/other";
    assert_eq!(add(&|other| other.source = source.into()), (1, 0));
    assert_eq!(
        add(&|other| {
            other.destination = elsewhere.into();
            other.files.clear();
        }),
        (1, 0)
    );
}

#[test]
fn the_generated_rule_names_the_files_and_a_whole_directory_names_none() {
    let mut graph = DependencyGraph::new();
    graph.add_copy_directories(vec![declaration(&["a.conf", "b.conf"])]);
    let listed = generate_cmake(&graph);
    assert!(
        listed.contains("aros_copy_dir_recursive(")
            && listed.contains("    FILES\n        \"a.conf\"\n        \"b.conf\"\n")
            || listed.contains("    FILES\n        a.conf\n        b.conf\n"),
        "{listed}"
    );

    let mut graph = DependencyGraph::new();
    graph.add_copy_directories(vec![declaration(&[])]);
    let whole = generate_cmake(&graph);
    assert!(whole.contains("aros_copy_dir_recursive("), "{whole}");
    assert!(!whole.contains("    FILES"), "{whole}");
}

#[test]
fn a_copy_that_shares_its_name_with_a_program_follows_the_program() {
    // The shape of tools/archtools: one mmake= name for a program and its
    // manual, with FILES reassigned between the two and used by default.
    let root = tree(
        &["tool.c", "tool.doc"],
        "FILES := tool\n\
         %build_prog mmake=fixture-tool progname=tool targetdir=$(AROS_SYSTEM) files=$(FILES)\n\
         FILES := tool.doc\n\
         %copy_files_q mmake=fixture-tool dst=$(AROS_SYSTEM)/Docs\n\
         %copy_files_q mmake=fixture-docs dst=$(AROS_SYSTEM)/Other\n",
    );
    let parsed = parse(root.path());
    let mut graph = DependencyGraph::new();
    for target in parsed.targets {
        graph.add_target(target);
    }
    assert!(
        graph
            .add_copy_directories(parsed.copy_directories)
            .is_empty()
    );
    let text = generate_cmake(&graph);
    let program = text.find("aros_add_program(").expect("the program");
    let shared = text
        .find("aros_copy_dir_recursive(\n    NAME \"fixture-tool\"")
        .or_else(|| text.find("aros_copy_dir_recursive(\n    NAME fixture-tool\n"))
        .expect("the copy of the shared target");
    assert!(program < shared, "{text}");
    assert_eq!(text.matches("aros_copy_dir_recursive(").count(), 2);
}

fn run_copy_script(source: &Path, destination: &Path, files: &str) -> std::process::Output {
    run_copy_script_without(source, destination, files, "")
}

fn run_copy_script_without(
    source: &Path,
    destination: &Path,
    files: &str,
    excluded: &str,
) -> std::process::Output {
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../aros-cmake-engine/engine/CopyDirRecursive.cmake");
    Command::new("cmake")
        .arg(format!("-DAROS_COPY_DIR_SOURCE={}", source.display()))
        .arg(format!(
            "-DAROS_COPY_DIR_DESTINATION={}",
            destination.display()
        ))
        .arg(format!(
            "-DAROS_COPY_DIR_STAMP={}",
            destination.with_extension("stamp").display()
        ))
        .arg(format!("-DAROS_COPY_DIR_FILES={files}"))
        .arg(format!("-DAROS_COPY_DIR_EXCLUDE_FILES={excluded}"))
        .arg("-P")
        .arg(script)
        .output()
        .expect("cmake is required to run the staging script")
}

#[test]
fn the_staging_script_copies_exactly_the_named_files() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source");
    fs::create_dir_all(&source).unwrap();
    for name in ["a.conf", "b.conf", "unlisted.conf", "mmakefile.src"] {
        fs::write(source.join(name), name).unwrap();
    }
    let destination = root.path().join("out/db");
    let output = run_copy_script(&source, &destination, "a.conf;b.conf");
    assert!(output.status.success(), "{output:?}");
    let mut copied = fs::read_dir(&destination)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    copied.sort();
    assert_eq!(copied, ["a.conf", "b.conf"]);
    assert_eq!(
        fs::read_to_string(destination.join("a.conf")).unwrap(),
        "a.conf"
    );
}

#[test]
fn the_staging_script_without_a_list_still_copies_the_directory_but_not_its_recipe() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source");
    fs::create_dir_all(&source).unwrap();
    for name in ["a.conf", "mmakefile.src"] {
        fs::write(source.join(name), name).unwrap();
    }
    let destination = root.path().join("out/db");
    let output = run_copy_script(&source, &destination, "");
    assert!(output.status.success(), "{output:?}");
    assert!(destination.join("a.conf").is_file());
    assert!(!destination.join("mmakefile.src").exists());
}

#[test]
fn the_staging_script_leaves_out_files_by_suffix_but_no_directory() {
    let root = tempfile::tempdir().unwrap();
    // Characters with a meaning in a regular expression and a capital letter:
    // file(COPY) on macOS matches its patterns against a lower-case path.
    let source = root.path().join("So+u(r)ce.d");
    fs::create_dir_all(source.join("sub")).unwrap();
    fs::create_dir_all(source.join("tools.py")).unwrap();
    for name in [
        "keep.txt",
        "gen.py",
        "genXpy",
        "sub/gen.py",
        "sub/my-gen.py",
        "sub/keep.txt",
        "tools.py/keep.txt",
        "sub/mmakefile.src",
        ".gitignore",
    ] {
        fs::write(source.join(name), name).unwrap();
    }
    let destination = root.path().join("out");
    let output = run_copy_script_without(&source, &destination, "", "gen.py;tools.py");
    assert!(output.status.success(), "{output:?}");
    for name in ["keep.txt", "genXpy", "sub/keep.txt", "tools.py/keep.txt"] {
        assert!(destination.join(name).is_file(), "{name}");
    }
    // cpy-dir-rec.py compares the end of the path, below subdirectories too.
    for name in [
        "gen.py",
        "sub/gen.py",
        "sub/my-gen.py",
        "sub/mmakefile.src",
        ".gitignore",
    ] {
        assert!(!destination.join(name).exists(), "{name}");
    }
}

#[test]
fn counter_probe_the_staging_script_refuses_a_missing_file_and_a_path() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("a.conf"), "a").unwrap();
    fs::write(root.path().join("secret"), "s").unwrap();
    for files in ["a.conf;missing.conf", "../secret", "sub/a.conf", ".."] {
        let destination = root
            .path()
            .join("out")
            .join(files.replace(['/', ';', '.'], "_"));
        let output = run_copy_script(&source, &destination, files);
        assert!(!output.status.success(), "{files}: {output:?}");
        assert!(
            !destination.join("secret").exists() && !destination.join("a.conf").exists(),
            "{files}: nothing may be staged after a refusal"
        );
    }
}

#[test]
fn counter_probe_a_wildcard_does_not_stage_a_subdirectory_or_a_hidden_file() {
    let wildcard = "#MM- parent : fixture-db\n\n\
         %copy_files_q mmake=fixture-db files=\"$(filter-out mmakefile.src mmakefile, $(call WILDCARD, *))\" \\\n    dst=$(AROS_SYSTEM)/Network/Fixture/db\n";
    let root = tree(&["a.conf", ".hidden"], wildcard);
    let parsed = parse(root.path());
    assert_eq!(parsed.copy_directories[0].files, ["a.conf"]);

    // The macro of config/make.cfg.in tests each name with `[ -f ]`, so Make
    // leaves a subdirectory out as well.
    let root = tree(&["a.conf"], wildcard);
    fs::create_dir(root.path().join(RECIPE_DIR).join("sub")).unwrap();
    let parsed = parse(root.path());
    assert_eq!(parsed.copy_directories[0].files, ["a.conf"]);
}

fn recipe(prefix: &str, arguments: &str) -> String {
    format!(
        "{prefix}#MM- parent : fixture-db\n\n\
         %copy_files_q mmake=fixture-db {arguments} dst=$(AROS_SYSTEM)/Fixture\n"
    )
}

#[test]
fn wildcards_are_read_in_every_shape_that_the_recipes_use() {
    let files = ["a.ttf", "b.ttf", "c.font", "d.txt"];
    for (prefix, arguments, expected) in [
        // One font directory.
        (
            "",
            "files=\"$(call WILDCARD, *.ttf)\"",
            &["a.ttf", "b.ttf"][..],
        ),
        // Several patterns in one call, and several calls in one list.
        (
            "",
            "files=\"$(call WILDCARD, *.font *.txt)\"",
            &["c.font", "d.txt"],
        ),
        (
            "",
            "files=\"$(call WILDCARD, *.txt) $(call WILDCARD, *.font)\"",
            &["c.font", "d.txt"],
        ),
        // Through a variable, and a fixed name next to a pattern.
        (
            "LIST := $(call WILDCARD, *.ttf) d.txt\n",
            "files=$(LIST)",
            &["a.ttf", "b.ttf", "d.txt"],
        ),
        // The default of the macro.
        ("FILES := c.font\n", "", &["c.font"]),
    ] {
        let root = tree(&files, &recipe(prefix, arguments));
        let parsed = parse(root.path());
        let [copy] = parsed.copy_directories.as_slice() else {
            panic!("{arguments}: {:#?}", parsed.skipped_copy_directories);
        };
        let mut found = copy.files.clone();
        found.sort();
        assert_eq!(found, expected, "{arguments}");
    }
}

#[test]
fn a_wildcard_in_a_subdirectory_is_reduced_to_names_by_notdir() {
    let text = recipe(
        "FLAGS := $(notdir $(call WILDCARD, flags/*))\n",
        "files=$(FLAGS) src=flags",
    );
    let root = tree(&[], &text);
    let flags = root.path().join(RECIPE_DIR).join("flags");
    fs::create_dir(&flags).unwrap();
    // More names than the literal lists of the SDK copies may hold.
    for index in 0..200 {
        fs::write(flags.join(format!("flag{index:03}.png")), "x").unwrap();
    }
    let parsed = parse(root.path());
    let [copy] = parsed.copy_directories.as_slice() else {
        panic!("{:#?}", parsed.skipped_copy_directories);
    };
    assert_eq!(copy.files.len(), 200);
    assert_eq!(
        copy.source,
        format!("${{AROS_SOURCE_DIR}}/{RECIPE_DIR}/flags")
    );
}

#[test]
fn counter_probe_an_uncertain_or_empty_list_is_reported() {
    for (prefix, arguments, reason) in [
        ("", "files=\"$(call WILDCARD, *.none)\"", "names no file"),
        ("", "files=\"$(shell ls)\"", "unsupported Make function"),
        (
            "",
            "files=\"$(call OTHER, *.ttf)\"",
            "unsupported Make function",
        ),
        ("", "files=\"$(UNKNOWN)\"", "unresolved"),
        ("", "files=\"$(notdir $(UNKNOWN))\"", "unresolved"),
        ("A = $(B)\nB = $(A)\n", "files=$(A)", "cycle"),
        // Without $(notdir ...) the names carry a directory.
        (
            "",
            "files=\"$(call WILDCARD, ../db/*.ttf)\"",
            "safe basename",
        ),
    ] {
        let root = tree(&["a.ttf"], &recipe(prefix, arguments));
        let parsed = parse(root.path());
        assert!(parsed.copy_directories.is_empty(), "{arguments}");
        assert!(
            parsed.skipped_copy_directories[0].contains(reason),
            "{arguments}: {:#?}",
            parsed.skipped_copy_directories
        );
    }
}

#[test]
fn excludefiles_of_a_directory_copy_is_evaluated() {
    let root = tree(
        &["a.txt", "gen.py", "other.py"],
        "NOT := other.py \\\n    mmakefile.src\n\
         %copy_dir_recursive mmake=by-list dst=$(AROS_SYSTEM)/A excludefiles=\"$(NOT)\"\n\
         %copy_dir_recursive mmake=by-glob dst=$(AROS_SYSTEM)/B \\\n    excludefiles=\"$(call WILDCARD, *.py)\"\n",
    );
    let parsed = parse(root.path());
    assert!(
        parsed.skipped_copy_directories.is_empty(),
        "{:#?}",
        parsed.skipped_copy_directories
    );
    let excluded = |name: &str| {
        &parsed
            .copy_directories
            .iter()
            .find(|copy| copy.name == name)
            .unwrap()
            .exclude_files
    };
    assert_eq!(excluded("by-list"), &["other.py", "mmakefile.src"]);
    assert_eq!(excluded("by-glob"), &["gen.py", "other.py"]);
}

/// Source-coupled: the unmodified upstream recipe that installs the AROSTCP
/// `db` directory must be staged without any edit to the AROS tree.
#[test]
fn upstream_arostcp_db_recipe_stages_its_data_files() {
    let root = std::env::var_os("AROS_TEST_SOURCE_ROOT")
        .map(std::path::PathBuf::from)
        .expect("AROS_TEST_SOURCE_ROOT must name an AROS checkout");
    let recipe = root.join("workbench/network/stacks/AROSTCP/Env/db/mmakefile.src");
    let parsed =
        parse_mmakefile_with_dirs_and_context(&recipe, &root, &DirVars::load(&root), &context())
            .unwrap();
    assert!(
        parsed.skipped_copy_directories.is_empty(),
        "{:#?}",
        parsed.skipped_copy_directories
    );
    let copy = parsed
        .copy_directories
        .iter()
        .find(|copy| copy.name == "workbench-network-stacks-arostcp-db")
        .unwrap_or_else(|| panic!("{:#?}", parsed.copy_directories));
    assert_eq!(
        copy.destination,
        "${AROS_BUILD_DIR}/SYS/Prefs/Env-Archive/AROSTCP/db"
    );
    assert!(
        copy.files.iter().any(|file| file == "general.config"),
        "{:#?}",
        copy.files
    );
    assert!(!copy.files.iter().any(|file| file.starts_with("mmakefile")));
}

/// Source-coupled: unmodified upstream recipes with wildcard lists and
/// `excludefiles=` stage every file they name.
#[test]
fn upstream_wildcard_and_exclusion_recipes_are_staged() {
    let root = std::env::var_os("AROS_TEST_SOURCE_ROOT")
        .map(std::path::PathBuf::from)
        .expect("AROS_TEST_SOURCE_ROOT must name an AROS checkout");
    for (directory, copies) in [
        ("workbench/fonts/truetype/opensans", 1),
        ("workbench/locale/flags", 2),
        ("workbench/fonts/AmigaPL", 1),
        ("workbench/locale/help", 1),
    ] {
        let parsed = parse_mmakefile_with_dirs_and_context(
            &root.join(directory).join("mmakefile.src"),
            &root,
            &DirVars::load(&root),
            &context(),
        )
        .unwrap();
        assert!(
            parsed.copy_directories.len() >= copies,
            "{directory}: {:#?}",
            parsed.skipped_copy_directories
        );
        for copy in &parsed.copy_directories {
            assert!(
                copy.destination.starts_with("${AROS_BUILD_DIR}/SYS/"),
                "{copy:#?}"
            );
        }
    }
}
