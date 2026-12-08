use std::fs;
use std::path::{Path, PathBuf};

use aros_common::{sha256_bytes, CancellationToken};
use serde_json::{json, Value};

use super::SourceOverlay;
use crate::recipe::GitObjectId;

const COMMIT: &str = "1111111111111111111111111111111111111111";
const BEFORE: &str = "alpha\nbeta\ngamma\n";
const AFTER: &str = "alpha\nBETA\ngamma\n";
const PATCH: &str = "\
--- a/config/file.txt
+++ b/config/file.txt
@@ -1,3 +1,3 @@
 alpha
-beta
+BETA
 gamma
";

fn git() -> PathBuf {
    let output = std::process::Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    PathBuf::from(String::from_utf8(output.stdout).unwrap().trim())
}

fn commit() -> GitObjectId {
    GitObjectId::try_from(COMMIT.to_owned()).unwrap()
}

struct Fixture {
    _root: tempfile::TempDir,
    source: PathBuf,
    producer: PathBuf,
}

fn fixture(patch: &str) -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source");
    let producer = root.path().join("producer");
    fs::create_dir_all(source.join("config")).unwrap();
    fs::create_dir_all(producer.join("toolchains/source-overlays")).unwrap();
    fs::write(source.join("config/file.txt"), BEFORE).unwrap();
    fs::write(source.join("config/other.txt"), "other\n").unwrap();
    fs::write(
        producer.join("toolchains/source-overlays/change.patch"),
        patch,
    )
    .unwrap();
    Fixture {
        _root: root,
        source,
        producer,
    }
}

fn document(patch: &str) -> Value {
    json!({
        "schema": "aros-source-overlay-v1",
        "source_commit": COMMIT,
        "entries": [{
            "id": "change",
            "upstream": "https://github.com/aros-development-team/AROS/pull/2586",
            "origin": {
                "repository": "https://github.com/metaneutrons/AROS-NX",
                "branch": "upstream/change",
                "base": "3".repeat(40),
                "commit": "4".repeat(40),
            },
            "patch": "toolchains/source-overlays/change.patch",
            "patch_sha256": sha256_bytes(patch.as_bytes()).to_string(),
            "files": [{
                "path": "config/file.txt",
                "before_sha256": sha256_bytes(BEFORE.as_bytes()).to_string(),
                "after_sha256": sha256_bytes(AFTER.as_bytes()).to_string(),
            }],
        }],
    })
}

fn parse(value: &Value) -> SourceOverlay {
    SourceOverlay::parse(&serde_json::to_vec(value).unwrap()).unwrap()
}

fn apply(overlay: &SourceOverlay, fixture: &Fixture) -> Result<(), String> {
    overlay
        .apply(
            &commit(),
            &fixture.source,
            &fixture.producer,
            &git(),
            &CancellationToken::default(),
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[test]
fn applies_a_bound_patch_to_the_private_snapshot() {
    let fixture = fixture(PATCH);
    let overlay = parse(&document(PATCH));
    let applied = overlay
        .apply(
            &commit(),
            &fixture.source,
            &fixture.producer,
            &git(),
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(applied.len(), 1);
    assert_eq!(applied[0].id, "change");
    assert_eq!(read(&fixture.source.join("config/file.txt")), AFTER);
    assert_eq!(read(&fixture.source.join("config/other.txt")), "other\n");
}

#[test]
fn refuses_a_different_source_commit() {
    let fixture = fixture(PATCH);
    let overlay = parse(&document(PATCH));
    let other = GitObjectId::try_from("2".repeat(40)).unwrap();
    let error = overlay
        .apply(
            &other,
            &fixture.source,
            &fixture.producer,
            &git(),
            &CancellationToken::default(),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("different source commit"), "{error}");
    assert_eq!(read(&fixture.source.join("config/file.txt")), BEFORE);
}

#[test]
fn refuses_a_drifted_pre_image_without_writing() {
    let fixture = fixture(PATCH);
    fs::write(fixture.source.join("config/file.txt"), AFTER).unwrap();
    let error = apply(&parse(&document(PATCH)), &fixture).unwrap_err();
    assert!(error.contains("remove the entry"), "{error}");
    assert_eq!(read(&fixture.source.join("config/file.txt")), AFTER);
}

#[test]
fn refuses_patch_bytes_that_differ_from_their_digest() {
    let fixture = fixture(&PATCH.replace("BETA", "Beta"));
    let error = apply(&parse(&document(PATCH)), &fixture).unwrap_err();
    assert!(error.contains("declared digest"), "{error}");
    assert_eq!(read(&fixture.source.join("config/file.txt")), BEFORE);
}

#[test]
fn refuses_a_patch_that_touches_an_undeclared_file() {
    let patch = format!(
        "{PATCH}--- a/config/other.txt\n+++ b/config/other.txt\n@@ -1 +1 @@\n-other\n+OTHER\n"
    );
    let fixture = fixture(&patch);
    let error = apply(&parse(&document(&patch)), &fixture).unwrap_err();
    assert!(error.contains("different file set"), "{error}");
    assert_eq!(read(&fixture.source.join("config/file.txt")), BEFORE);
    assert_eq!(read(&fixture.source.join("config/other.txt")), "other\n");
}

#[test]
fn refuses_a_declared_post_image_that_the_patch_does_not_produce() {
    let fixture = fixture(PATCH);
    let mut value = document(PATCH);
    value["entries"][0]["files"][0]["after_sha256"] =
        json!(sha256_bytes(b"something else").to_string());
    let error = apply(&parse(&value), &fixture).unwrap_err();
    assert!(error.contains("produced unexpected"), "{error}");
}

#[test]
fn refuses_a_symlinked_target() {
    let fixture = fixture(PATCH);
    fs::remove_file(fixture.source.join("config/file.txt")).unwrap();
    fs::write(fixture.source.join("real.txt"), BEFORE).unwrap();
    std::os::unix::fs::symlink("../real.txt", fixture.source.join("config/file.txt")).unwrap();
    let error = apply(&parse(&document(PATCH)), &fixture).unwrap_err();
    assert!(error.contains("symlink"), "{error}");
    assert_eq!(read(&fixture.source.join("real.txt")), BEFORE);
}

#[test]
fn accepts_a_producer_patch_without_an_upstream_pull_request() {
    let fixture = fixture(PATCH);
    let mut value = document(PATCH);
    value["entries"][0]
        .as_object_mut()
        .unwrap()
        .remove("upstream");
    let applied = parse(&value)
        .apply(
            &commit(),
            &fixture.source,
            &fixture.producer,
            &git(),
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(applied[0].upstream, None);
}

type Mutation = Box<dyn Fn(&mut Value)>;

#[test]
fn rejects_malformed_documents() {
    let valid = document(PATCH);
    let cases: Vec<(&str, Mutation)> = vec![
        (
            "schema",
            Box::new(|v| v["schema"] = json!("aros-source-overlay-v2")),
        ),
        ("no entries", Box::new(|v| v["entries"] = json!([]))),
        ("unknown field", Box::new(|v| v["extra"] = json!(1))),
        (
            "upstream is not an AROS pull request",
            Box::new(|v| v["entries"][0]["upstream"] = json!("https://example.com/pull/1")),
        ),
        (
            "origin without HTTPS",
            Box::new(|v| v["entries"][0]["origin"]["repository"] = json!("git@github.com:x/y")),
        ),
        (
            "origin base equals commit",
            Box::new(|v| v["entries"][0]["origin"]["base"] = json!("4".repeat(40))),
        ),
        (
            "patch outside the overlay directory",
            Box::new(|v| v["entries"][0]["patch"] = json!("toolchains/change.patch")),
        ),
        (
            "escaping file path",
            Box::new(|v| v["entries"][0]["files"][0]["path"] = json!("../outside")),
        ),
        (
            "unchanged file",
            Box::new(|v| {
                let before = v["entries"][0]["files"][0]["before_sha256"].clone();
                v["entries"][0]["files"][0]["after_sha256"] = before;
            }),
        ),
        (
            "unsorted entries",
            Box::new(|v| {
                let mut second = v["entries"][0].clone();
                second["id"] = json!("a-first");
                second["patch"] = json!("toolchains/source-overlays/other.patch");
                second["files"][0]["path"] = json!("config/other.txt");
                v["entries"].as_array_mut().unwrap().push(second);
            }),
        ),
        (
            "file owned by two entries",
            Box::new(|v| {
                let mut second = v["entries"][0].clone();
                second["id"] = json!("z-second");
                second["patch"] = json!("toolchains/source-overlays/other.patch");
                v["entries"].as_array_mut().unwrap().push(second);
            }),
        ),
    ];
    for (label, mutate) in cases {
        let mut value = valid.clone();
        mutate(&mut value);
        assert!(
            SourceOverlay::parse(&serde_json::to_vec(&value).unwrap()).is_err(),
            "{label} was accepted"
        );
    }
}
