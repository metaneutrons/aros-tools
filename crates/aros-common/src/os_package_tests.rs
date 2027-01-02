use super::*;
use crate::media_tree::MediaTreeFile;
use std::path::PathBuf;

const SLICES: &str = r#"
format_version = 1
license = "test"
[[package]]
name = "aros-base"
summary = "Base"
essential = true
drawers = ["C", "S", "System"]
seed = ["S/User-Startup"]
merge = ["S/Startup-Sequence"]
[[package]]
name = "aros-network"
summary = "Network"
requires = ["aros-base"]
drawers = ["System/Network"]
[[package.files]]
paths = ["disk.info"]
reason = "icon"
[[exclude]]
path = "C/Debug"
reason = "not for users"
"#;

fn tree(files: &[&str], directories: &[&str]) -> MediaTreeInventory {
    let mut directories: BTreeSet<String> = directories.iter().map(ToString::to_string).collect();
    for path in files
        .iter()
        .copied()
        .chain(directories.clone().iter().map(String::as_str))
    {
        directories.extend(parents(path).map(String::from));
    }
    let mut files: Vec<_> = files
        .iter()
        .map(|path| MediaTreeFile {
            relative: (*path).into(),
            source_path: PathBuf::from(path),
            sha256: crate::sha256_bytes(path.as_bytes()),
            size_bytes: 1,
        })
        .collect();
    files.sort_by(|a, b| a.relative.cmp(&b.relative));
    MediaTreeInventory {
        sha256: crate::sha256_bytes(b"tree"),
        directories: directories.into_iter().collect(),
        files,
    }
}

fn receipt(tree: &MediaTreeInventory) -> SystemTreeReceipt {
    let digest = crate::sha256_bytes(b"toolchain");
    let identity = MediaBuildIdentity {
        source_commit: "1".repeat(40),
        source_tree: "2".repeat(40),
        toolchain_release_id: "test".into(),
        toolchain_tree_sha256: digest.clone(),
        toolchain_manifest_sha256: digest,
    };
    SystemTreeReceipt::new("pc-x86_64".into(), identity, 7, tree)
}

fn cut(text: &str, tree: &MediaTreeInventory) -> Result<Cut> {
    cut_tree(
        &Slices::parse(text)?,
        tree,
        None,
        &receipt(tree),
        "2026.12.31",
    )
}

fn paths(cut: &Cut, name: &str) -> Vec<String> {
    let package = cut.packages.iter().find(|p| p.name == name).unwrap();
    package
        .files
        .entries
        .iter()
        .map(|e| e.path().into())
        .collect()
}

fn problems(result: Result<Cut>) -> String {
    match result {
        Err(OsPackageError::Paths { list, .. }) => list,
        other => panic!("expected unassignable paths, got {other:?}"),
    }
}

#[test]
fn longest_rule_wins_and_entries_follow_the_folded_order() {
    let tree = tree(
        &[
            "C/list",
            "C/Avail",
            "System/About",
            "System/Network/ftp",
            "disk.info",
        ],
        &[],
    );
    let cut = cut(SLICES, &tree).unwrap();
    assert_eq!(
        paths(&cut, "aros-base"),
        ["C/Avail", "C/list", "System/About"]
    );
    assert_eq!(
        paths(&cut, "aros-network"),
        ["disk.info", "System/Network/ftp"]
    );
    let network = &cut.packages[1].package_toml;
    assert!(network.contains("aros-base = \"=2026.12.31\""), "{network}");
    assert!(
        network.contains("target = \"aros-x86_64-abiv1\""),
        "{network}"
    );
    assert!(!network.contains("[config]"), "{network}");
}

#[test]
fn rules_match_without_regard_to_case_but_only_whole_names() {
    let tree = tree(&["c/List", "SYSTEM/network/ftp", "System/Networking"], &[]);
    let cut = cut(SLICES, &tree).unwrap();
    assert_eq!(paths(&cut, "aros-base"), ["c/List", "System/Networking"]);
    assert_eq!(paths(&cut, "aros-network"), ["SYSTEM/network/ftp"]);
}

#[test]
fn only_directories_without_any_entry_are_listed() {
    let tree = tree(&["C/List"], &["S/Empty/Deep", "System"]);
    let cut = cut(SLICES, &tree).unwrap();
    assert_eq!(
        paths(&cut, "aros-base"),
        ["C/List", "S/Empty/Deep", "System"]
    );
}

#[test]
fn excluded_paths_are_reported_and_leave_their_drawer_empty() {
    let tree = tree(&["C/Debug/a", "S/Startup-Sequence"], &[]);
    let cut = cut(SLICES, &tree).unwrap();
    // `C` has no other content, so the package has to create it.
    assert_eq!(paths(&cut, "aros-base"), ["C", "S/Startup-Sequence"]);
    let excluded: Vec<_> = cut.excluded.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(excluded, ["C/Debug", "C/Debug/a"]);
}

#[test]
fn all_paths_without_exactly_one_owner_are_named_at_once() {
    let doubled = SLICES.replace("\"System/Network\"", "\"System/Network\", \"C\"");
    let tree = tree(&["C/List", "New/File", "Readme", "S/ok"], &["Empty"]);
    let list = problems(cut(&doubled, &tree));
    assert_eq!(
        list.lines().collect::<Vec<_>>(),
        [
            "C/List: claimed by aros-base and aros-network",
            "Empty: no rule covers it",
            "New/File: no rule covers it",
            "Readme: no rule covers it",
        ]
    );
}

#[test]
fn names_amigados_cannot_tell_apart_or_store_are_refused() {
    let long = format!("C/{}", "x".repeat(108));
    let tree = tree(
        &[
            "C/List",
            "C/list",
            "C/\u{c4}",
            "C/\u{e4}",
            "C/\u{20ac}",
            &long,
        ],
        &[],
    );
    let list = problems(cut(SLICES, &tree));
    assert_eq!(list.lines().count(), 4, "{list}");
    assert!(list.contains("C/list: same name as C/List"), "{list}");
    assert!(list.contains("C/\u{e4}: same name as C/\u{c4}"), "{list}");
    assert!(
        list.contains("C/\u{20ac}: has a character outside Latin-1"),
        "{list}"
    );
}

#[test]
fn special_files_are_named_only_if_the_build_has_them() {
    let without = cut(SLICES, &tree(&["S/startup-sequence"], &[])).unwrap();
    let text = &without.packages[0].package_toml;
    assert!(text.contains("merge = [\"S/startup-sequence\"]"), "{text}");
    assert!(!text.contains("seed_files"), "{text}");
}

#[test]
fn a_package_without_its_requirement_is_refused() {
    let error = cut(SLICES, &tree(&["disk.info"], &[])).unwrap_err();
    assert!(error.to_string().contains("requires aros-base"), "{error}");
}

#[test]
fn contradictory_slice_files_are_refused() {
    for (from, to) in [
        ("format_version = 1", "format_version = 2"),
        ("reason = \"icon\"", "reason = \" \""),
        ("reason = \"not for users\"", "reason = \"\""),
        ("requires = [\"aros-base\"]", "requires = [\"aros-other\"]"),
        ("name = \"aros-network\"", "name = \"aros-base\""),
        ("name = \"aros-network\"", "name = \"Network\""),
        ("\"System/Network\"", "\"../Network\""),
        ("summary = \"Base\"", "summary = \"Base\"\nextra = 1"),
        (
            "merge = [\"S/Startup-Sequence\"]",
            "merge = [\"s/user-startup\"]",
        ),
    ] {
        assert!(SLICES.contains(from));
        let text = SLICES.replacen(from, to, 1);
        assert!(Slices::parse(&text).is_err(), "accepted {to}");
    }
}

#[test]
fn versions_follow_the_rules_of_the_package_format() {
    let tree = tree(&["C/List"], &[]);
    let slices = Slices::parse(SLICES).unwrap();
    for version in ["1", "2026.12.31", "1.0.0.4"] {
        cut_tree(&slices, &tree, None, &receipt(&tree), version).unwrap();
    }
    for version in ["", "1.", "01", "1.2.3.4.5", "1.0-rc1", "+1", "99999999999"] {
        assert!(
            cut_tree(&slices, &tree, None, &receipt(&tree), version).is_err(),
            "{version}"
        );
    }
}

#[test]
fn unknown_documents_are_refused() {
    let tree = tree(&["C/List"], &[]);
    let bytes = serde_json::to_vec(&receipt(&tree)).unwrap();
    assert_eq!(SystemTreeReceipt::parse(&bytes).unwrap(), receipt(&tree));
    let text = String::from_utf8(bytes).unwrap();
    for (from, to) in [
        ("\"format_version\":1", "\"format_version\":2"),
        ("aros-system-tree", "other"),
        ("\"file_count\"", "\"extra\":1,\"file_count\""),
    ] {
        assert!(text.contains(from));
        assert!(SystemTreeReceipt::parse(text.replace(from, to).as_bytes()).is_err());
    }
    let mut other = receipt(&tree);
    other.target_profile = "unknown".into();
    assert!(other.package_target().is_err());
}

#[test]
fn comparison_lists_new_removed_and_moved_paths() {
    let before = cut(SLICES, &tree(&["C/a", "C/b", "System/Network/x"], &[])).unwrap();
    let earlier: Vec<_> = before
        .packages
        .into_iter()
        .map(|p| (p.name, p.files))
        .collect();
    let moved = SLICES
        .replace("\"System/Network\"", "\"System/Network\", \"C/b\"")
        .replace(
            "paths = [\"disk.info\"]",
            "paths = [\"disk.info\", \"C/b\"]",
        );
    let now = cut(&moved, &tree(&["C/b", "C/c", "System/Network/x"], &[])).unwrap();
    assert_eq!(
        compare_stages(&earlier, &now.packages)
            .lines()
            .collect::<Vec<_>>(),
        [
            "removed  aros-base: C/a",
            "moved    aros-base -> aros-network: C/b",
            "new      aros-base: C/c",
        ]
    );
}

#[test]
fn the_default_cut_is_valid() {
    let slices = Slices::parse(DEFAULT_SLICES).unwrap();
    for owners in slices.drawers.values().chain(slices.files.values()) {
        assert_eq!(owners.len(), 1);
    }
}

#[test]
fn the_generated_boot_menu_ends_with_the_line_for_nxpk() {
    let engine = include_str!("../../aros-cmake-engine/engine/PcBootIso.cmake");
    let last = format!("\"{BOOT_MENU_LINE}\\n\")\n    file(WRITE \"${{_grub_config}}\"");
    assert!(engine.contains(&last));
}

fn origin_list(tree: &MediaTreeInventory, origins: &[(&str, &[(&str, &str)])]) -> FileOrigins {
    let files = origins
        .iter()
        .map(|(path, origins)| crate::file_origins::OriginFile {
            path: (*path).into(),
            origins: origins
                .iter()
                .map(|(target, source)| Origin {
                    target: Some((*target).into()),
                    source: (!source.is_empty()).then(|| (*source).into()),
                })
                .collect(),
            ..Default::default()
        })
        .collect();
    FileOrigins::new(tree, files)
}

const ORIGIN_SLICES: &str = r#"
format_version = 1
license = "test"
[[package]]
name = "base"
summary = "Base"
drawers = ["Libs", "Libs/Gallium"]
sources = ["workbench/libs", "workbench/libs/mesa/docs"]
[[package]]
name = "mesa"
summary = "Mesa"
targets = ["mesa-library"]
sources = ["workbench/libs/mesa"]
[[package.files]]
paths = ["Libs/single.library"]
reason = "test"
"#;

fn cut_with_origins(
    text: &str,
    files: &[&str],
    origins: &[(&str, &[(&str, &str)])],
) -> Result<Cut> {
    let tree = tree(files, &[]);
    let origins = origin_list(&tree, origins);
    cut_tree(
        &Slices::parse(text)?,
        &tree,
        Some(&origins),
        &receipt(&tree),
        "1",
    )
}

#[test]
fn file_target_source_and_drawer_rules_apply_in_this_order() {
    let cut = cut_with_origins(
        ORIGIN_SLICES,
        &[
            "Libs/Gallium/soft.library",
            "Libs/doc",
            "Libs/mesa.library",
            "Libs/plain.library",
            "Libs/single.library",
            "Libs/unknown",
            "Libs/zlib.library",
        ],
        &[
            // The source directory comes before the longer drawer.
            (
                "Libs/Gallium/soft.library",
                &[("soft", "workbench/libs/mesa/gallium")],
            ),
            // The longest source directory wins.
            ("Libs/doc", &[("doc", "workbench/libs/mesa/docs/a")]),
            // The metatarget comes before the source directory.
            (
                "Libs/mesa.library",
                &[("mesa-library", "workbench/libs/mesa/docs")],
            ),
            // A source directory is a whole name.
            (
                "Libs/plain.library",
                &[("plain", "workbench/libs/mesa-demos")],
            ),
            // The single file comes before everything else.
            ("Libs/single.library", &[("x", "workbench/libs/mesa/docs")]),
            ("Libs/unknown", &[]),
            ("Libs/zlib.library", &[("zlib", "")]),
        ],
    )
    .unwrap();
    assert_eq!(
        paths(&cut, "mesa"),
        [
            "Libs/Gallium/soft.library",
            "Libs/mesa.library",
            "Libs/single.library"
        ]
    );
    assert_eq!(
        paths(&cut, "base"),
        [
            "Libs/doc",
            "Libs/plain.library",
            "Libs/unknown",
            "Libs/zlib.library"
        ]
    );
}

#[test]
fn a_file_of_two_recipes_in_different_packages_is_reported() {
    let list = problems(cut_with_origins(
        ORIGIN_SLICES,
        &["Libs/a"],
        &[(
            "Libs/a",
            &[("x", "workbench/libs/a"), ("y", "workbench/libs/mesa")],
        )],
    ));
    assert_eq!(list, "Libs/a: claimed by base and mesa");
}

#[test]
fn two_packages_with_the_same_target_are_reported() {
    let text = ORIGIN_SLICES.replace(
        "drawers = [\"Libs\"",
        "targets = [\"mesa-library\"]\ndrawers = [\"Libs\"",
    );
    let list = problems(cut_with_origins(
        &text,
        &["Libs/a"],
        &[("Libs/a", &[("mesa-library", "")])],
    ));
    assert_eq!(list, "Libs/a: claimed by base and mesa");
}

#[test]
fn a_file_without_any_rule_is_still_reported() {
    let list = problems(cut_with_origins(
        ORIGIN_SLICES,
        &["C/a"],
        &[("C/a", &[("a", "workbench/c")])],
    ));
    assert_eq!(list, "C/a: no rule covers it");
}

#[test]
fn rules_by_origin_need_the_list_and_usable_names() {
    let error = cut(ORIGIN_SLICES, &tree(&["Libs/a"], &[])).unwrap_err();
    assert!(error.to_string().contains("need the origins"), "{error}");
    for (from, to) in [
        ("\"mesa-library\"", "\"\""),
        ("\"mesa-library\"", "\"a b\""),
        ("\"workbench/libs/mesa\"", "\"../libs\""),
        ("\"workbench/libs/mesa\"", "\"workbench/\""),
    ] {
        assert!(
            Slices::parse(&ORIGIN_SLICES.replace(from, to)).is_err(),
            "{to}"
        );
    }
}
