use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use aros_common::CancellationToken;

use super::{build, OverlayBuildRequest, OverlayMode, SOURCES_PATH};
use crate::recipe::GitObjectId;
use crate::source_overlay::SourceOverlay;

const UPSTREAM: &str = "https://github.com/aros-development-team/AROS/pull/42";
const OVERLAY: &str = "toolchains/source-overlays/upstream.overlay.json";
const PATCH: &str = "toolchains/source-overlays/change.patch";

struct Fixture {
    _root: tempfile::TempDir,
    repo: PathBuf,
    producer: PathBuf,
    base: String,
    commit: String,
}

fn git(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(repo)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn commit_all(repo: &Path, message: &str) -> String {
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-q", "-m", message]);
    git(repo, &["rev-parse", "HEAD"])
}

/// Upstream commit `base` with two files, and a branch commit that changes one.
fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let repo = root.path().join("repo");
    let producer = root.path().join("producer");
    fs::create_dir_all(repo.join("config")).unwrap();
    fs::create_dir_all(producer.join("toolchains/source-overlays")).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    fs::write(repo.join("config/file.txt"), "alpha\nbeta\ngamma\n").unwrap();
    fs::write(repo.join("config/other.txt"), "other\n").unwrap();
    let base = commit_all(&repo, "base");
    git(&repo, &["checkout", "-q", "-b", "upstream/change"]);
    fs::write(repo.join("config/file.txt"), "alpha\nBETA\ngamma\n").unwrap();
    let commit = commit_all(&repo, "change");
    let fixture = Fixture {
        _root: root,
        repo,
        producer,
        base,
        commit,
    };
    write_sources(&fixture, &fixture.base, &fixture.commit);
    fixture
}

fn write_sources(fixture: &Fixture, source_commit: &str, commit: &str) {
    fs::write(
        fixture.producer.join(SOURCES_PATH),
        format!(
            "schema = \"aros-source-overlay-sources-v1\"\n\
             source_commit = \"{source_commit}\"\n\
             overlay = \"{OVERLAY}\"\n\n\
             [[entries]]\n\
             id = \"change\"\n\
             upstream = \"{UPSTREAM}\"\n\
             repository = \"https://github.com/example/AROS\"\n\
             branch = \"upstream/change\"\n\
             base = \"{}\"\n\
             commit = \"{commit}\"\n",
            fixture.base
        ),
    )
    .unwrap();
}

fn request(fixture: &Fixture, mode: OverlayMode) -> OverlayBuildRequest {
    OverlayBuildRequest {
        producer_root: fixture.producer.clone(),
        repository: fixture.repo.clone(),
        mode,
        check_heads: false,
    }
}

fn message(result: Result<super::OverlayBuildOutput, crate::ContractError>) -> String {
    result.unwrap_err().to_string()
}

#[test]
fn writes_an_overlay_that_the_engine_applies() {
    let fixture = fixture();
    let cancel = CancellationToken::default();
    let output = build(&request(&fixture, OverlayMode::Write), &cancel).unwrap();
    assert_eq!(output.entries, 1);
    assert_eq!(output.changed, vec![PATCH.to_owned(), OVERLAY.to_owned()]);

    let overlay = fs::read(fixture.producer.join(OVERLAY)).unwrap();
    let parsed = SourceOverlay::parse(&overlay).unwrap();
    assert_eq!(parsed.0.entries[0].origin.commit.as_str(), fixture.commit);
    assert_eq!(parsed.0.entries[0].upstream.as_deref(), Some(UPSTREAM));

    // A pristine snapshot of the source commit becomes the branch content.
    let snapshot = tempfile::tempdir().unwrap();
    fs::create_dir_all(snapshot.path().join("config")).unwrap();
    fs::write(
        snapshot.path().join("config/file.txt"),
        "alpha\nbeta\ngamma\n",
    )
    .unwrap();
    let source_commit = GitObjectId::try_from(fixture.base.clone()).unwrap();
    let git = which::which("git").unwrap();
    parsed
        .apply(
            &source_commit,
            snapshot.path(),
            &fixture.producer,
            &git,
            &cancel,
        )
        .unwrap();
    assert_eq!(
        fs::read_to_string(snapshot.path().join("config/file.txt")).unwrap(),
        "alpha\nBETA\ngamma\n"
    );

    // Regeneration is byte-identical and check mode accepts it.
    let again = build(&request(&fixture, OverlayMode::Write), &cancel).unwrap();
    assert!(again.changed.is_empty());
    assert_eq!(again.overlay_sha256, output.overlay_sha256);
    build(&request(&fixture, OverlayMode::Check), &cancel).unwrap();
}

#[test]
fn check_refuses_a_hand_edited_or_missing_file() {
    let fixture = fixture();
    let cancel = CancellationToken::default();
    let error = message(build(&request(&fixture, OverlayMode::Check), &cancel));
    assert!(
        error.contains("differs from the committed files"),
        "{error}"
    );

    build(&request(&fixture, OverlayMode::Write), &cancel).unwrap();
    let patch = fixture.producer.join(PATCH);
    let mut edited = fs::read(&patch).unwrap();
    edited.extend_from_slice(b" \n");
    fs::write(&patch, edited).unwrap();
    let error = message(build(&request(&fixture, OverlayMode::Check), &cancel));
    assert!(error.contains(PATCH), "{error}");
}

#[test]
fn refuses_stray_generated_files() {
    let fixture = fixture();
    fs::write(
        fixture
            .producer
            .join("toolchains/source-overlays/old.patch"),
        "x",
    )
    .unwrap();
    let error = message(build(
        &request(&fixture, OverlayMode::Write),
        &CancellationToken::default(),
    ));
    assert!(error.contains("old.patch"), "{error}");
}

#[test]
fn refuses_a_branch_that_adds_a_file() {
    let fixture = fixture();
    fs::write(fixture.repo.join("config/new.txt"), "new\n").unwrap();
    let commit = commit_all(&fixture.repo, "add");
    write_sources(&fixture, &fixture.base, &commit);
    let error = message(build(
        &request(&fixture, OverlayMode::Write),
        &CancellationToken::default(),
    ));
    assert!(error.contains("may only modify"), "{error}");
}

#[test]
fn refuses_a_branch_that_does_not_apply_to_the_source_commit() {
    let fixture = fixture();
    git(&fixture.repo, &["checkout", "-q", "main"]);
    fs::write(
        fixture.repo.join("config/file.txt"),
        "alpha\nbeta!\ngamma\n",
    )
    .unwrap();
    let upstream = commit_all(&fixture.repo, "upstream moved");
    write_sources(&fixture, &upstream, &fixture.commit);
    let error = message(build(
        &request(&fixture, OverlayMode::Write),
        &CancellationToken::default(),
    ));
    assert!(error.contains("does not apply to source commit"), "{error}");
}

#[test]
fn refuses_an_unknown_commit_and_a_non_ancestor_base() {
    let fixture = fixture();
    let cancel = CancellationToken::default();
    write_sources(&fixture, &fixture.base, &"5".repeat(40));
    let error = message(build(&request(&fixture, OverlayMode::Write), &cancel));
    assert!(error.contains("not available"), "{error}");

    git(&fixture.repo, &["checkout", "-q", "main"]);
    fs::write(fixture.repo.join("config/other.txt"), "changed\n").unwrap();
    let unrelated = commit_all(&fixture.repo, "unrelated");
    // The branch commit does not descend from `unrelated`.
    let sources = fs::read_to_string(fixture.producer.join(SOURCES_PATH))
        .unwrap()
        .replace(
            &format!("base = \"{}\"", fixture.base),
            &format!("base = \"{unrelated}\""),
        )
        .replace(&"5".repeat(40), &fixture.commit);
    fs::write(fixture.producer.join(SOURCES_PATH), sources).unwrap();
    let error = message(build(&request(&fixture, OverlayMode::Write), &cancel));
    assert!(error.contains("not an ancestor"), "{error}");
}

#[test]
fn rejects_a_malformed_pointer_file() {
    let fixture = fixture();
    let path = fixture.producer.join(SOURCES_PATH);
    let valid = fs::read_to_string(&path).unwrap();
    for (from, to) in [
        ("aros-source-overlay-sources-v1", "v0"),
        (OVERLAY, "toolchains/source-overlays/x.json"),
        (UPSTREAM, "https://example.invalid/pull/1"),
        (
            "https://github.com/example/AROS",
            "http://github.com/example/AROS",
        ),
        ("id = \"change\"", "id = \"Change\""),
        ("branch = ", "unknown = 1\nbranch = "),
    ] {
        fs::write(&path, valid.replace(from, to)).unwrap();
        let error = message(build(
            &request(&fixture, OverlayMode::Write),
            &CancellationToken::default(),
        ));
        assert!(error.contains("AX0101"), "{from}: {error}");
    }
}
