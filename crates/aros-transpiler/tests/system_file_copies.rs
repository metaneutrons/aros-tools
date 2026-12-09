//! `%copy_files_q` into the system image.
//!
//! A MetaMake build installs data files, such as the `db` directory of AROSTCP,
//! with `%copy_files_q` into a directory below `SYS`. The CMake graph must
//! stage them too, and a declaration it cannot stage must be reported rather
//! than dropped: a dropped one leaves a file missing from the image with no
//! trace of why.

use aros_transpiler::{
    ast::CopyDirectoryDecl, dirs::DirVars, generate_cmake, parse_mmakefile_with_dirs_and_context,
    DependencyGraph, TargetContext,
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
fn counter_probe_lists_for_different_directories_stay_a_conflict() {
    let mut other = declaration(&["a.conf"]);
    other.destination = "${AROS_BUILD_DIR}/SYS/System/Elsewhere".to_owned();
    let mut graph = DependencyGraph::new();
    let skipped = graph.add_copy_directories(vec![declaration(&["a.conf"]), other]);
    assert_eq!(skipped.len(), 1, "{skipped:#?}");
    assert_eq!(graph.copy_directories.len(), 1);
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

fn run_copy_script(source: &Path, destination: &Path, files: &str) -> std::process::Output {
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

    let root = tree(&["a.conf"], wildcard);
    fs::create_dir(root.path().join(RECIPE_DIR).join("sub")).unwrap();
    let parsed = parse(root.path());
    assert!(parsed.copy_directories.is_empty());
    assert!(
        parsed.skipped_copy_directories[0].contains("`sub` is not a regular file"),
        "{:#?}",
        parsed.skipped_copy_directories
    );
}

/// Source-coupled: the unmodified upstream recipe that installs the AROSTCP
/// `db` directory must be staged without any edit to the AROS tree.
#[test]
#[ignore = "requires AROS_TEST_SOURCE_ROOT"]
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
        "${AROS_BUILD_DIR}/SYS/System/Network/AROSTCP/db"
    );
    assert!(
        copy.files.iter().any(|file| file == "general.config"),
        "{:#?}",
        copy.files
    );
    assert!(!copy.files.iter().any(|file| file.starts_with("mmakefile")));
}
