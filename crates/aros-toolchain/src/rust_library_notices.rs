//! License notices of the Rust standard library inside `aros-collect`.
//!
//! Rust links its standard library into every program. The compiler ships the
//! notices for exactly its own library below `share/doc/rust`:
//! `COPYRIGHT-library.html` names the authors and holds the texts of the
//! library's dependencies, `licenses/` holds the texts its short license
//! names refer to. Both are copied from the sysroot of the `rustc` that builds
//! the collector, so they always belong to the linked version. Every host
//! build of one Rust release ships the same bytes.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::ContractError;

const DOCUMENTATION: &str = "share/doc/rust";
pub const LIBRARY_NOTICE: &str = "COPYRIGHT-library.html";
const LICENSE_TEXTS: &str = "licenses";
const MAX_NOTICE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_TEXTS: usize = 256;

/// The notice files of the library in `sysroot`, by relative path.
///
/// # Errors
///
/// Fails when the notice or the license texts are missing, not regular files
/// or empty. A package must not be built without them.
pub fn rust_library_notices(sysroot: &Path) -> Result<BTreeMap<String, Vec<u8>>, ContractError> {
    let documentation = sysroot.join(DOCUMENTATION);
    let mut files = BTreeMap::new();
    files.insert(
        LIBRARY_NOTICE.to_owned(),
        read(&documentation.join(LIBRARY_NOTICE), LIBRARY_NOTICE)?,
    );
    let entries =
        fs::read_dir(documentation.join(LICENSE_TEXTS)).map_err(|_| missing(LICENSE_TEXTS))?;
    for entry in entries {
        let entry = entry.map_err(|_| missing(LICENSE_TEXTS))?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| missing(LICENSE_TEXTS))?;
        let relative = format!("{LICENSE_TEXTS}/{name}");
        let content = read(&entry.path(), &relative)?;
        files.insert(relative, content);
        if files.len() > MAX_TEXTS {
            return Err(missing(LICENSE_TEXTS));
        }
    }
    if files.len() == 1 {
        return Err(missing(LICENSE_TEXTS));
    }
    Ok(files)
}

fn read(path: &Path, label: &str) -> Result<Vec<u8>, ContractError> {
    let metadata = fs::symlink_metadata(path).map_err(|_| missing(label))?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_NOTICE_BYTES {
        return Err(missing(label));
    }
    fs::read(path).map_err(|_| missing(label))
}

fn missing(label: &str) -> ContractError {
    ContractError::collector(format!(
        "the selected Rust toolchain has no usable `{DOCUMENTATION}/{label}`; \
         install the pinned toolchain with rustup, whose `rustc` component contains it"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sysroot(files: &[(&str, &str)]) -> tempfile::TempDir {
        let directory = tempfile::tempdir().unwrap();
        for (name, content) in files {
            let path = directory.path().join(DOCUMENTATION).join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        directory
    }

    #[test]
    fn the_notice_and_every_license_text_are_read() {
        let root = sysroot(&[
            ("COPYRIGHT-library.html", "library"),
            ("COPYRIGHT.html", "compiler"),
            ("licenses/MIT.txt", "mit"),
            ("licenses/Apache-2.0.txt", "apache"),
        ]);
        let notices = rust_library_notices(root.path()).unwrap();
        let expected = [
            ("COPYRIGHT-library.html", "library"),
            ("licenses/Apache-2.0.txt", "apache"),
            ("licenses/MIT.txt", "mit"),
        ];
        assert_eq!(notices.len(), expected.len());
        for (name, content) in expected {
            assert_eq!(notices[name], content.as_bytes());
        }
    }

    #[test]
    fn a_missing_or_unusable_notice_fails() {
        for files in [
            &[("licenses/MIT.txt", "mit")][..],
            &[("COPYRIGHT-library.html", "library")],
            &[("COPYRIGHT-library.html", ""), ("licenses/MIT.txt", "mit")],
            &[
                ("COPYRIGHT-library.html", "library"),
                ("licenses/MIT.txt", ""),
            ],
        ] {
            let root = sysroot(files);
            let error = rust_library_notices(root.path()).unwrap_err().to_string();
            assert!(error.contains("share/doc/rust/"), "{error}");
        }
        let root = sysroot(&[("licenses/MIT.txt", "mit")]);
        let notice = root.path().join(DOCUMENTATION).join(LIBRARY_NOTICE);
        std::os::unix::fs::symlink("licenses/MIT.txt", notice).unwrap();
        assert!(rust_library_notices(root.path()).is_err());
    }
}
