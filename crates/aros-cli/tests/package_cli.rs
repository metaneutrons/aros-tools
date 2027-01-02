//! Process-boundary contracts for `aros package`.
#![cfg(unix)]

use aros_common::{ArosToolchainManifest, toolchain_tree_inventory};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const MENU_LINE: &str =
    "if [ -f /System/NXPK/Boot/menu.cfg ]; then source /System/NXPK/Boot/menu.cfg; fi\n";

/// Records its arguments and writes the package. It stops at the network
/// package if `reject` exists beside it.
const NXPK: &str = r#"#!/bin/sh
here=$(dirname "$0")
if [ "$1" = version ]; then cat "$here/version"; exit 0; fi
name=$(basename "$2")
{ echo "$SOURCE_DATE_EPOCH"; for a in "$@"; do echo "$a"; done; } > "$here/$name.args"
if [ -e "$here/reject" ] && [ "$name" = aros-network ]; then echo "bad file" >&2; exit 1; fi
if [ -e "$here/change" ]; then echo changed > "$(cat "$here/change")"; fi
for a in "$@"; do case $a in OUT=*) echo "$name" > "${a#OUT=}";; esac; done
"#;

struct Fixture {
    root: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let fixture = Self {
            root: tempfile::tempdir().unwrap(),
        };
        for (path, text) in [
            ("tree/boot/pc/kernel", "kernel"),
            ("tree/boot/grub/grub.cfg", MENU_LINE),
            ("tree/C/List", "list"),
            ("tree/S/Startup-Sequence", "start"),
            ("tree/System/Network/ftp", "ftp"),
            ("nxpk/nxpk", NXPK),
            ("nxpk/version", "nxpk 0.0.0\n"),
            ("source/source.txt", "source"),
            ("toolchain/clang", "compiler"),
        ] {
            fixture.write(path, text);
        }
        fs::create_dir_all(fixture.path("tree/WBStartup")).unwrap();
        let mode = fs::Permissions::from_mode(0o755);
        fs::set_permissions(fixture.path("nxpk/nxpk"), mode).unwrap();
        fixture.git(&["init", "-q"]);
        fixture.git(&["add", "."]);
        fixture.git(&["commit", "-qm", "source"]);
        fixture.toolchain();
        fixture
    }

    fn path(&self, path: &str) -> PathBuf {
        self.root.path().canonicalize().unwrap().join(path)
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.path(path)).unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .arg("-C")
            .arg(self.path("source"))
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(args)
            .env("GIT_COMMITTER_DATE", "1700000000 +0000")
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", stderr(&output));
        String::from_utf8(output.stdout).unwrap().trim().into()
    }

    fn toolchain(&self) {
        let root = self.path("toolchain");
        let commit = self.git(&["rev-parse", "HEAD"]);
        let (tree_sha256, files) = toolchain_tree_inventory(&root).unwrap();
        let manifest = ArosToolchainManifest {
            schema: 1,
            release_id: "test".into(),
            host: "linux-x86_64".into(),
            target_profile: "pc-x86_64".into(),
            target_triple: "x86_64-unknown-aros".into(),
            tree_sha256,
            llvm_version: Some("1.2.3".into()),
            compiler: None,
            recipe_sha256: "1".repeat(64),
            source_lock_sha256: "2".repeat(64),
            profiles_sha256: "3".repeat(64),
            source_commit: commit.clone(),
            producer_commit: commit.clone(),
            tools_commit: commit,
            source_date_epoch: 1,
            capabilities: vec!["compiler".into()],
            build_environment: serde_json::Map::new(),
            files,
        };
        let bytes = serde_json::to_vec(&manifest).unwrap();
        fs::write(root.join("toolchain-manifest.json"), bytes).unwrap();
    }

    fn stage(&self, output: &str, more: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_aros"))
            .args(["package", "stage", "--package-version", "2026.12.31"])
            .args(["--tree".as_ref(), self.path("tree").as_os_str()])
            .args(["--source-root".as_ref(), self.path("source").as_os_str()])
            .args([
                "--toolchain-root".as_ref(),
                self.path("toolchain").as_os_str(),
            ])
            .args(["--output".as_ref(), self.path(output).as_os_str()])
            .args(more)
            .output()
            .unwrap()
    }

    /// The key does not exist: aros must not touch it.
    fn pack(&self, output: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_aros"))
            .args(["package", "pack"])
            .args(["--staged".as_ref(), self.path("staged").as_os_str()])
            .args(["--tree".as_ref(), self.path("tree").as_os_str()])
            .args(["--nxpk".as_ref(), self.path("nxpk/nxpk").as_os_str()])
            .args(["--key".as_ref(), self.path("missing.key").as_os_str()])
            .args(["--output".as_ref(), self.path(output).as_os_str()])
            .output()
            .unwrap()
    }

    /// No result and no temporary directory remains.
    fn assert_no_output(&self, output: &str) {
        assert!(!self.path(output).exists());
        let left: Vec<_> = fs::read_dir(self.root.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(".aros-package-"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn success(output: &Output) -> String {
    assert!(output.status.success(), "{}", stderr(output));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn staged_packages_are_packed_by_the_named_program() {
    let fixture = Fixture::new();
    success(&fixture.stage("staged", &[]));
    assert_eq!(
        names(&fixture.path("staged")),
        [
            "aros-base",
            "aros-boot",
            "aros-desktop",
            "aros-network",
            "packages.json",
            "system-tree.json"
        ]
    );
    let desktop = fixture.read("staged/aros-desktop/files.json");
    let desktop: serde_json::Value = serde_json::from_str(&desktop).unwrap();
    assert_eq!(
        desktop,
        serde_json::json!({
            "format_version": 1,
            "entries": [{"type": "directory", "path": "WBStartup"}],
        })
    );
    let base = fixture.read("staged/aros-base/package.toml");
    assert!(base.contains("merge = [\"S/Startup-Sequence\"]"), "{base}");

    success(&fixture.pack("packed"));
    assert_eq!(
        names(&fixture.path("packed")),
        [
            "SHA256SUMS",
            "aros-base-2026.12.31.nxpk",
            "aros-boot-2026.12.31.nxpk",
            "aros-desktop-2026.12.31.nxpk",
            "aros-network-2026.12.31.nxpk"
        ]
    );
    assert_eq!(fixture.read("packed/SHA256SUMS").lines().count(), 4);
    let staged = fixture.path("staged/aros-boot");
    let args = fixture.read("nxpk/aros-boot.args");
    let args: Vec<_> = args.lines().collect();
    assert_eq!(
        args[..7],
        [
            "1700000000",
            "pack",
            staged.to_str().unwrap(),
            &format!("KEY={}", fixture.path("missing.key").display()),
            &format!("ROOT={}", fixture.path("tree").display()),
            &format!("FILES={}", staged.join("files.json").display()),
            "ROLE=builder",
        ]
    );
}

#[test]
fn equal_inputs_give_equal_documents() {
    let fixture = Fixture::new();
    success(&fixture.stage("staged", &[]));
    success(&fixture.stage("again", &[]));
    for file in ["packages.json", "system-tree.json", "aros-base/files.json"] {
        let first = fixture.read(&format!("staged/{file}"));
        assert_eq!(first, fixture.read(&format!("again/{file}")));
    }
}

#[test]
fn every_path_without_an_owner_is_named_and_nothing_is_written() {
    let fixture = Fixture::new();
    fixture.write("tree/New/File", "new");
    fixture.write("tree/config.txt", "new");
    let output = fixture.stage("staged", &[]);
    assert!(!output.status.success());
    let text = stderr(&output);
    assert!(text.contains("New/File: no rule covers it"), "{text}");
    assert!(text.contains("config.txt: no rule covers it"), "{text}");
    fixture.assert_no_output("staged");
}

#[test]
fn links_and_an_incomplete_boot_menu_are_refused() {
    let fixture = Fixture::new();
    symlink("List", fixture.path("tree/C/Link")).unwrap();
    let output = fixture.stage("staged", &[]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("C/Link"), "{}", stderr(&output));
    fs::remove_file(fixture.path("tree/C/Link")).unwrap();

    fixture.write(
        "tree/boot/grub/grub.cfg",
        &format!("{MENU_LINE}menuentry x {{}}\n"),
    );
    let output = fixture.stage("staged", &[]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("grub.cfg"), "{}", stderr(&output));
    fixture.assert_no_output("staged");
}

#[test]
fn an_own_slice_file_and_an_earlier_result_are_used() {
    let fixture = Fixture::new();
    success(&fixture.stage("staged", &[]));
    fixture.write(
        "slices.toml",
        r#"
format_version = 1
license = "test"
[[package]]
name = "aros-base"
summary = "Everything"
drawers = ["boot", "C", "S", "System", "WBStartup"]
"#,
    );
    let slices = fixture.path("slices.toml");
    let previous = fixture.path("staged");
    let more = [
        "--slices",
        slices.to_str().unwrap(),
        "--previous",
        previous.to_str().unwrap(),
    ];
    let text = success(&fixture.stage("single", &more));
    assert!(
        text.contains("moved    aros-network -> aros-base: System/Network/ftp"),
        "{text}"
    );
    assert!(!text.contains("C/List"), "{text}");
}

#[test]
fn an_existing_output_is_kept() {
    let fixture = Fixture::new();
    fixture.write("staged/mine", "mine");
    assert!(!fixture.stage("staged", &[]).status.success());
    assert_eq!(fixture.read("staged/mine"), "mine");
}

#[test]
fn changed_inputs_are_not_packed() {
    let fixture = Fixture::new();
    success(&fixture.stage("staged", &[]));
    for (path, message) in [
        ("tree/C/List", "tree changed since"),
        ("staged/aros-base/package.toml", "aros-base changed since"),
        ("staged/aros-base/files.json", "aros-base changed since"),
        ("staged/system-tree.json", "does not belong to"),
        ("nxpk/version", "no supported nxpk"),
    ] {
        let original = fixture.read(path);
        fixture.write(path, "changed");
        let output = fixture.pack("packed");
        assert!(!output.status.success(), "{path}");
        assert!(stderr(&output).contains(message), "{}", stderr(&output));
        fixture.assert_no_output("packed");
        fixture.write(path, &original);
    }
    success(&fixture.pack("packed"));
}

#[test]
fn a_rejected_package_or_a_change_while_packing_leaves_no_result() {
    let fixture = Fixture::new();
    success(&fixture.stage("staged", &[]));
    fixture.write("nxpk/reject", "");
    let output = fixture.pack("packed");
    assert!(!output.status.success());
    let text = stderr(&output);
    assert!(text.contains("aros-network"), "{text}");
    assert!(text.contains("bad file"), "{text}");
    fixture.assert_no_output("packed");
    fs::remove_file(fixture.path("nxpk/reject")).unwrap();

    let list = fixture.path("tree/C/List");
    fixture.write("nxpk/change", list.to_str().unwrap());
    let output = fixture.pack("packed");
    assert!(!output.status.success());
    assert!(stderr(&output).contains("while it was packed"));
    fixture.assert_no_output("packed");
}

/// Cuts by metatarget and source directory, with one drawer for the rest.
const ORIGIN_SLICES: &str = r#"
format_version = 1
license = "test"
[[package]]
name = "base"
summary = "Base"
drawers = ["S", "WBStartup"]
targets = ["boot-iso"]
sources = ["workbench"]
[[package]]
name = "network"
summary = "Network"
sources = ["workbench/network"]
"#;

fn origins(fixture: &Fixture, output: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aros"))
        .args(["package", "origins"])
        .args(["--build-dir".as_ref(), fixture.path("build").as_os_str()])
        .args(["--tree".as_ref(), fixture.path("tree").as_os_str()])
        .args(["--output".as_ref(), fixture.path(output).as_os_str()])
        .output()
        .unwrap()
}

#[test]
fn packages_are_cut_by_the_recipes_of_their_files() {
    let fixture = Fixture::new();
    let build = fixture.path("build");
    let mut record = serde_json::json!({
        "kind": "build", "format_version": 1, "source_root": fixture.path("source"),
        "build_root": build, "built": [],
    })
    .to_string();
    for (target, directory, file) in [
        ("boot-iso", None, "boot/pc/kernel"),
        ("boot-iso", None, "boot/grub/grub.cfg"),
        ("workbench-c", Some("workbench/c"), "C/List"),
        ("ftp", Some("workbench/network/ftp"), "System/Network/ftp"),
    ] {
        let line = serde_json::json!({
            "kind": "files", "target": target, "directory": directory, "archive": null,
            "files": [build.join("SYS").join(file)], "sources": [], "members": [],
        });
        record.push('\n');
        record.push_str(&line.to_string());
    }
    fixture.write("build/aros-origins.jsonl", &record);
    fixture.write("slices.toml", ORIGIN_SLICES);

    let report = success(&origins(&fixture, "origins.json"));
    assert!(report.contains("unknown  S/Startup-Sequence"), "{report}");
    assert!(report.contains("5 files, 1 of unknown origin"), "{report}");
    let list: serde_json::Value = serde_json::from_str(&fixture.read("origins.json")).unwrap();
    assert_eq!(list["files"][0]["path"], "C/List");
    assert_eq!(
        list["files"][0]["origins"],
        serde_json::json!([{"target": "workbench-c", "source": "workbench/c"}])
    );
    assert!(!origins(&fixture, "origins.json").status.success());
    success(&origins(&fixture, "again.json"));
    assert_eq!(fixture.read("origins.json"), fixture.read("again.json"));

    let slices = fixture.path("slices.toml");
    let slices = ["--slices", slices.to_str().unwrap()];
    let refused = fixture.stage("staged", &slices);
    assert!(stderr(&refused).contains("need the origins"), "{refused:?}");
    let list = fixture.path("origins.json");
    let options = [&slices[..], &["--origins", list.to_str().unwrap()]].concat();
    success(&fixture.stage("staged", &options));
    let network = fixture.read("staged/network/files.json");
    assert!(network.contains("System/Network/ftp"), "{network}");
    assert!(!network.contains("C/List"), "{network}");
    assert!(
        fixture
            .read("staged/packages.json")
            .contains("origins_sha256")
    );

    fixture.write("tree/C/List", "changed");
    let refused = fixture.stage("later", &options);
    assert!(
        stderr(&refused).contains("belongs to another system tree"),
        "{refused:?}"
    );
    fixture.assert_no_output("later");
}
