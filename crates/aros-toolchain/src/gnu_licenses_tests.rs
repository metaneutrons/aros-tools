use std::fs;
use std::io::Write;
use std::path::Path;

use aros_common::sha256_bytes;
use serde_json::{json, Value};
use tar::{Builder, EntryType, Header};

use super::*;
use crate::canonical;

const PATCH: &str = "tools/crosstools/gnu/gcc-16.2.0-aros.diff";

fn tarball(entries: &[(String, EntryType, Vec<u8>)]) -> Vec<u8> {
    let mut builder = Builder::new(Vec::new());
    for (name, kind, content) in entries {
        let mut header = Header::new_gnu();
        header.set_entry_type(*kind);
        header.set_mode(0o600);
        header.set_size(content.len() as u64);
        if *kind == EntryType::Symlink {
            header.set_link_name("COPYING3").unwrap();
        }
        header.set_path(name).unwrap();
        header.set_cksum();
        builder.append(&header, content.as_slice()).unwrap();
    }
    builder.into_inner().unwrap()
}

fn compress(filename: &str, content: &[u8]) -> Vec<u8> {
    fn finish<W: Write>(mut encoder: W, content: &[u8]) -> W {
        encoder.write_all(content).unwrap();
        encoder
    }
    match filename.rsplit_once('.').unwrap().1 {
        "gz" => finish(
            flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()),
            content,
        )
        .finish()
        .unwrap(),
        "bz2" => finish(
            bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast()),
            content,
        )
        .finish()
        .unwrap(),
        _ => finish(xz2::write::XzEncoder::new(Vec::new(), 1), content)
            .finish()
            .unwrap(),
    }
}

/// A complete archive for `component` with the text `<component> <file>`.
fn complete_archive(component: &str, filename: &str) -> Vec<u8> {
    let (_, files) = PACKAGED_SOURCES
        .iter()
        .find(|(name, _)| *name == component)
        .unwrap();
    let mut entries = vec![(
        format!("{component}-src/doc/COPYING"),
        EntryType::Regular,
        b"another file".to_vec(),
    )];
    entries.extend(files.iter().map(|file| {
        (
            format!("{component}-src/{file}"),
            EntryType::Regular,
            format!("{component} {file}").into_bytes(),
        )
    }));
    compress(filename, &tarball(&entries))
}

fn source(component: &str, purpose: &str, filename: &str, archive: &[u8]) -> Value {
    let version = if component == "gcc" { "16.2.0" } else { "2.47" };
    json!({
        "component": component, "version": version, "purpose": purpose,
        "filename": filename, "url": format!("https://example.invalid/{filename}"),
        "sha256": sha256_bytes(archive), "size": archive.len()
    })
}

fn lock(sources: &[Value]) -> SourceLock {
    let mut document: Value =
        serde_json::from_slice(include_bytes!("../tests/fixtures/gnu-source-lock-v3.json"))
            .unwrap();
    document["sources"] = json!(sources);
    SourceLock::parse(&serde_json::to_vec(&document).unwrap()).unwrap()
}

fn recipe(patches: &Value) -> Recipe {
    let mut document = json!({
        "schema": "aros-toolchain-recipe-v2",
        "source_commit": "1".repeat(40), "source_tree": "2".repeat(40),
        "producer_commit": "3".repeat(40), "producer_tree": "4".repeat(40),
        "tools_commit": "5".repeat(40), "tools_tree": "6".repeat(40),
        "source_date_epoch": 0,
        "source_lock_sha256": "7".repeat(64), "profiles_sha256": "8".repeat(64),
        "patches": patches
    });
    document["recipe_sha256"] = json!(sha256_bytes(&canonical::bytes(&document).unwrap()));
    Recipe::parse(&serde_json::to_vec(&document).unwrap()).unwrap()
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[test]
fn every_supported_archive_format_provides_the_expected_files() {
    let directory = tempfile::tempdir().unwrap();
    let licenses = directory.path().join("licenses");
    let archives = [
        ("gcc", "toolchain-component", "gcc.tar.xz"),
        ("binutils", "toolchain-component", "binutils.tar.bz2"),
        ("zstd", "target-build-dependency", "zstd.tar.gz"),
    ];
    let mut sources = Vec::new();
    for (component, purpose, filename) in archives {
        let archive = complete_archive(component, filename);
        fs::write(directory.path().join(filename), &archive).unwrap();
        sources.push(source(component, purpose, filename, &archive));
    }
    let lock = lock(&sources);

    let packaged = packaged_sources(&lock).unwrap();
    assert_eq!(packaged.len(), archives.len());
    for (component, files) in packaged {
        install_from_archive(component, files, directory.path(), &licenses).unwrap();
        for file in files {
            let path = licenses.join(component.component()).join(file);
            assert_eq!(read(&path), format!("{} {file}", component.component()));
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o644
            );
        }
    }
}

#[test]
fn a_missing_or_linked_license_file_fails() {
    let directory = tempfile::tempdir().unwrap();
    for (kind, message) in [
        (None, "lacks the expected license files: LICENSE"),
        (Some(EntryType::Symlink), "is not a regular text file"),
    ] {
        let mut entries = vec![(
            "isl/README".to_owned(),
            EntryType::Regular,
            b"text".to_vec(),
        )];
        entries.extend(kind.map(|kind| ("isl/LICENSE".to_owned(), kind, Vec::new())));
        let archive = compress("isl.tar.gz", &tarball(&entries));
        fs::write(directory.path().join("isl.tar.gz"), &archive).unwrap();
        let gcc = source("gcc", "toolchain-component", "gcc.tar.xz", b"x");
        let binutils = source("binutils", "toolchain-component", "binutils.tar.xz", b"x");
        let isl = source("isl", "target-build-dependency", "isl.tar.gz", &archive);
        let lock = lock(&[gcc, binutils, isl]);
        let (isl, files) = packaged_sources(&lock).unwrap().pop().unwrap();

        let error = install_from_archive(isl, files, directory.path(), directory.path())
            .unwrap_err()
            .to_string();
        assert!(error.contains(message), "{error}");
    }
}

#[test]
fn an_unknown_toolchain_component_fails_and_other_dependencies_are_ignored() {
    let gcc = source("gcc", "toolchain-component", "gcc.tar.xz", b"x");
    let binutils = source("binutils", "toolchain-component", "binutils.tar.xz", b"x");
    let mesa = source("mesa", "target-build-dependency", "mesa.tar.xz", b"x");
    let ignored = lock(&[gcc.clone(), binutils.clone(), mesa]);
    assert_eq!(packaged_sources(&ignored).unwrap().len(), 2);

    let other = source("gold", "toolchain-component", "gold.tar.xz", b"x");
    let unknown = lock(&[gcc, binutils, other]);
    let error = packaged_sources(&unknown).unwrap_err().to_string();
    assert!(error.contains("`gold`"), "{error}");
}

#[test]
fn the_change_notice_names_patches_commit_date_and_overlays() {
    let mut gcc = source("gcc", "toolchain-component", "gcc.tar.xz", b"x");
    gcc["patch"] = json!(PATCH);
    let binutils = source("binutils", "toolchain-component", "binutils.tar.xz", b"x");
    let lock = lock(&[gcc, binutils]);
    let digest = sha256_bytes(b"patch");
    let recipe = recipe(&json!([{"path": PATCH, "sha256": digest}]));
    let overlay = SourceOverlay::parse(
        &serde_json::to_vec(&json!({
            "schema": crate::source_overlay::SCHEMA, "source_commit": "1".repeat(40),
            "entries": [{
                "id": "host-cc-name",
                "origin": {"repository": "https://github.com/example/AROS", "branch": "fix",
                    "base": "a".repeat(40), "commit": "b".repeat(40)},
                "patch": "toolchains/source-overlays/host-cc-name.patch",
                "patch_sha256": "c".repeat(64),
                "files": [{"path": "configure", "before_sha256": "d".repeat(64),
                    "after_sha256": "e".repeat(64)}]
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    let notice =
        |overlay| change_notice(lock.source_components(), &recipe, "2026-12-01", overlay).unwrap();

    let plain = notice(None);
    for line in [
        format!("`{}`, dated 2026-12-01 (UTC).", "1".repeat(40)),
        "- gcc 16.2.0 (`gcc.tar.xz`)".to_owned(),
        format!("  - patch: `{PATCH}`"),
        format!("  - SHA-256 of the patch: `{digest}`"),
        "- binutils 2.47".to_owned(),
    ] {
        assert!(plain.lines().any(|found| found == line), "{line}\n{plain}");
    }
    assert!(!plain.contains("AROS build files"));

    let changed = notice(Some(&overlay));
    assert!(changed.starts_with(&plain));
    for line in [
        "- host-cc-name".to_owned(),
        "  - changed file: `configure`".to_owned(),
        format!(
            "  - origin: commit `{}` in https://github.com/example/AROS",
            "b".repeat(40)
        ),
    ] {
        assert!(changed.lines().any(|found| found == line), "{line}");
    }
}

#[test]
fn a_patch_the_recipe_does_not_bind_fails() {
    let mut gcc = source("gcc", "toolchain-component", "gcc.tar.xz", b"x");
    gcc["patch"] = json!(PATCH);
    let binutils = source("binutils", "toolchain-component", "binutils.tar.xz", b"x");
    let lock = lock(&[gcc, binutils]);
    let recipe = recipe(&json!([]));
    assert!(change_notice(lock.source_components(), &recipe, "2026-12-01", None).is_err());
}
