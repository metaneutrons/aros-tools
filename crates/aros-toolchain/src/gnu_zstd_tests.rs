use std::fs;
use std::path::{Path, PathBuf};

use flate2::write::GzEncoder;
use flate2::Compression;
use tar::{Builder, EntryType, Header};

use super::*;

fn archive(path: &Path, entries: &[(&str, EntryType, &[u8])]) {
    let file = fs::File::create(path).unwrap();
    let mut builder = Builder::new(GzEncoder::new(file, Compression::fast()));
    for (name, kind, content) in entries {
        let mut header = Header::new_gnu();
        header.set_entry_type(*kind);
        header.set_mode(0o644);
        header.set_size(content.len() as u64);
        if *kind == EntryType::Symlink {
            header.set_link_name("zstd").unwrap();
        }
        header.set_path(name).unwrap();
        header.set_cksum();
        builder.append(&header, *content).unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap();
}

fn temp() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn extraction_keeps_only_the_library_sources_and_license() {
    let dir = temp();
    let tarball = dir.path().join("zstd.tar.gz");
    archive(
        &tarball,
        &[
            ("pax_global_header", EntryType::XGlobalHeader, b""),
            ("zstd-1.5.7/", EntryType::Directory, b""),
            ("zstd-1.5.7/LICENSE", EntryType::Regular, b"BSD"),
            ("zstd-1.5.7/lib/Makefile", EntryType::Regular, b"all:"),
            (
                "zstd-1.5.7/lib/common/xxhash.c",
                EntryType::Regular,
                b"int x;",
            ),
            (
                "zstd-1.5.7/programs/zstd.c",
                EntryType::Regular,
                b"int main;",
            ),
            (
                "zstd-1.5.7/tests/cli-tests/bin/unzstd",
                EntryType::Symlink,
                b"",
            ),
        ],
    );
    let source = dir.path().join("source");
    extract(&tarball, &source).unwrap();
    assert_eq!(fs::read(source.join("LICENSE")).unwrap(), b"BSD");
    assert!(source.join("lib/common/xxhash.c").is_file());
    assert!(!source.join("programs").exists());
    assert!(!source.join("tests").exists());
}

#[test]
fn extraction_rejects_links_in_the_library_and_escaping_paths() {
    let dir = temp();
    let linked = dir.path().join("linked.tar.gz");
    archive(
        &linked,
        &[
            ("zstd-1.5.7/LICENSE", EntryType::Regular, b"BSD"),
            ("zstd-1.5.7/lib/Makefile", EntryType::Symlink, b""),
        ],
    );
    assert!(extract(&linked, &dir.path().join("a")).is_err());

    let mut top = None;
    assert!(kept_relative(Path::new("zstd-1.5.7/../etc/passwd"), &mut top).is_err());
    let mut top = None;
    assert!(kept_relative(Path::new("/zstd-1.5.7/lib/x.c"), &mut top).is_err());
    let mut top = None;
    kept_relative(Path::new("zstd-1.5.7/LICENSE"), &mut top).unwrap();
    assert!(kept_relative(Path::new("other/lib/x.c"), &mut top).is_err());
}

#[test]
fn extraction_requires_the_makefile_and_license() {
    let dir = temp();
    let tarball = dir.path().join("zstd.tar.gz");
    archive(
        &tarball,
        &[("zstd-1.5.7/lib/zstd.h", EntryType::Regular, b"")],
    );
    assert!(extract(&tarball, &dir.path().join("source")).is_err());
}

#[test]
fn install_copies_only_the_static_library_and_headers() {
    let dir = temp();
    let zstd = PrivateZstd::new(&dir.path().join("deps"));
    let lib = zstd.source.join("lib");
    fs::create_dir_all(&lib).unwrap();
    for name in [
        "libzstd.a",
        "zstd.h",
        "zdict.h",
        "zstd_errors.h",
        "libzstd.dylib",
    ] {
        fs::write(lib.join(name), name).unwrap();
    }
    zstd.install().unwrap();
    let installed = |relative: &str| -> PathBuf { zstd.prefix().join(relative) };
    assert!(installed("lib/libzstd.a").is_file());
    assert!(installed("include/zstd_errors.h").is_file());
    assert!(!installed("lib/libzstd.dylib").exists());
    // A second install would mix two builds; the prefix must be fresh.
    assert!(zstd.install().is_err());
}

#[test]
fn install_fails_without_the_static_library() {
    let dir = temp();
    let zstd = PrivateZstd::new(&dir.path().join("deps"));
    fs::create_dir_all(zstd.source.join("lib")).unwrap();
    assert!(zstd.install().is_err());
}
