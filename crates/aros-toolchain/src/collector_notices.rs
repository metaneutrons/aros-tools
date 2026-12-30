//! License notices of the Rust crates that programs of this repository use.
//!
//! The crates are the dependency closure of the programs in the locked
//! `Cargo.lock`. That closure also names crates only another host or the
//! build itself uses, but it is the same on every host. The texts come from
//! a vendor tree of that lock. A crate can contain further works with texts
//! of their own, for example a bundled C library, so the whole crate is
//! searched. Many crates ship the same text; each distinct text appears once.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::ContractError;
use crate::cargo_vendor::read_cargo_lock;

const COLLECTOR: &str = "aros-collect";
const MAX_DEPTH: usize = 16;
const MAX_TEXT_BYTES: u64 = 1024 * 1024;
/// Case-insensitive beginnings of license file names in a crate's root.
const LICENSE_NAMES: &[&str] = &[
    "license",
    "licence",
    "copying",
    "copyright",
    "notice",
    "unlicense",
];

#[derive(Deserialize)]
struct Lock {
    package: Vec<LockedPackage>,
}

#[derive(Deserialize)]
struct LockedPackage {
    name: String,
    version: String,
    source: Option<String>,
    #[serde(default)]
    dependencies: Vec<String>,
}

#[derive(Deserialize)]
struct Manifest {
    package: ManifestPackage,
}

#[derive(Deserialize)]
struct ManifestPackage {
    license: Option<String>,
}

/// The notice document for the crates in `cargo_lock`, read from `vendor`.
///
/// # Errors
///
/// Fails when the lock has no `aros-collect` or an unresolvable dependency,
/// or when a vendored crate has neither a license text nor a declaration.
pub fn collector_notices(cargo_lock: &Path, vendor: &Path) -> Result<String, ContractError> {
    crate_notices(cargo_lock, vendor, &[COLLECTOR], COLLECTOR)
}

/// The notice document for the crates of `packages`, which `subject` names.
///
/// # Errors
///
/// As [`collector_notices`], for each of `packages`.
pub fn crate_notices(
    cargo_lock: &Path,
    vendor: &Path,
    packages: &[&str],
    subject: &str,
) -> Result<String, ContractError> {
    let lock = read_cargo_lock(cargo_lock)?;
    let lock: Lock = std::str::from_utf8(&lock)
        .ok()
        .and_then(|text| toml::from_str(text).ok())
        .ok_or_else(|| ContractError::environment("selected Cargo.lock is malformed"))?;

    let mut crates = String::new();
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, version) in external_closure(&lock, packages)? {
        let label = format!("{name} {version}");
        let root = vendor.join(format!("{name}-{version}"));
        let found = license_texts(&root)
            .ok_or_else(|| unreadable(&label, "license files cannot be read"))?;
        let declared = declared_license(&root);
        if found.is_empty() && declared.is_none() {
            return Err(unreadable(&label, "no license is stated"));
        }
        let _ = writeln!(
            crates,
            "- {label}: {}{}",
            declared.as_deref().unwrap_or("see its license text"),
            if found.is_empty() {
                " (the crate contains no license text)"
            } else {
                ""
            }
        );
        for text in found {
            texts.entry(text).or_default().push(label.clone());
        }
    }

    let mut notice = format!(
        "Rust crates used by {subject}\n\n\
         The list below is the dependency closure in Cargo.lock. It includes\n\
         crates that only other hosts or the build itself use. The license\n\
         expression is the crate's own statement.\n\n"
    );
    notice.push_str(if crates.is_empty() {
        "None.\n"
    } else {
        &crates
    });
    let mut ordered: Vec<_> = texts.into_iter().collect();
    ordered.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(&right.0)));
    for (text, users) in ordered {
        let _ = write!(
            notice,
            "\n{}\nLicense text from: {}\n\n{}\n",
            "=".repeat(78),
            users.join(", "),
            text.trim_end()
        );
    }
    Ok(notice)
}

fn unreadable(label: &str, reason: &str) -> ContractError {
    ContractError::collector(format!("vendored crate `{label}`: {reason}"))
}

/// Registry packages reachable from `packages`, sorted by name.
fn external_closure<'a>(
    lock: &'a Lock,
    packages: &[&'a str],
) -> Result<BTreeSet<(&'a str, &'a str)>, ContractError> {
    let find = |dependency: &str| {
        let mut parts = dependency.split(' ');
        let (name, version) = (parts.next(), parts.next());
        lock.package.iter().find(|package| {
            Some(package.name.as_str()) == name
                && version.is_none_or(|version| package.version == version)
        })
    };
    let mut seen = BTreeSet::new();
    let mut external = BTreeSet::new();
    let mut pending = packages.to_vec();
    while let Some(dependency) = pending.pop() {
        let package = find(dependency).ok_or_else(|| {
            ContractError::environment(format!("selected Cargo.lock lacks `{dependency}`"))
        })?;
        let identity = (package.name.as_str(), package.version.as_str());
        if seen.insert(identity) {
            if package.source.is_some() {
                external.insert(identity);
            }
            pending.extend(package.dependencies.iter().map(String::as_str));
        }
    }
    Ok(external)
}

/// The distinct license texts of a crate, or `None` if unreadable.
fn license_texts(root: &Path) -> Option<BTreeSet<String>> {
    let mut texts = BTreeSet::new();
    let mut pending = vec![(root.to_path_buf(), 0)];
    while let Some((directory, depth)) = pending.pop() {
        if depth > MAX_DEPTH {
            return None;
        }
        for entry in fs::read_dir(directory).ok()? {
            let entry = entry.ok()?;
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            let metadata = fs::symlink_metadata(entry.path()).ok()?;
            if metadata.is_dir() {
                pending.push((entry.path(), depth + 1));
                continue;
            }
            // `license.rs` is code, not a text.
            if !metadata.is_file()
                || Path::new(&name).extension().is_some_and(|end| end == "rs")
                || !LICENSE_NAMES.iter().any(|start| name.starts_with(start))
            {
                continue;
            }
            if metadata.len() > MAX_TEXT_BYTES {
                return None;
            }
            let bytes = fs::read(entry.path()).ok()?;
            texts.insert(String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    Some(texts)
}

fn declared_license(root: &Path) -> Option<String> {
    let manifest = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    toml::from_str::<Manifest>(&manifest).ok()?.package.license
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCK: &str = r#"version = 4
[[package]]
name = "aros-collect"
version = "0.1.0"
dependencies = ["local", "twice 2.0.0"]
[[package]]
name = "local"
version = "0.1.0"
dependencies = ["plain"]
[[package]]
name = "plain"
version = "1.0.0"
source = "registry+https://example.invalid"
dependencies = ["twice 2.0.0 (registry+https://example.invalid)"]
[[package]]
name = "twice"
version = "1.0.0"
source = "registry+https://example.invalid"
[[package]]
name = "twice"
version = "2.0.0"
source = "registry+https://example.invalid"
"#;

    fn vendored(root: &Path, name: &str, license: &str, files: &[(&str, &str)]) {
        let directory = root.join(name);
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join("Cargo.toml"),
            format!("[package]\n{license}"),
        )
        .unwrap();
        for (file, text) in files {
            fs::write(directory.join(file), text).unwrap();
        }
    }

    #[test]
    fn notices_cover_the_closure_and_repeat_no_text() {
        let directory = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(directory.path()).unwrap();
        let lock = root.join("Cargo.lock");
        fs::write(&lock, LOCK).unwrap();
        vendored(
            &root,
            "plain-1.0.0",
            "license = \"MIT\"\n",
            &[("LICENSE-MIT", "shared text\n"), ("src.rs", "code")],
        );
        vendored(
            &root,
            "twice-2.0.0",
            "license = \"MIT OR Zlib\"\n",
            &[("license.md", "shared text\n"), ("COPYING", "own text\n")],
        );
        let bundled = root.join("twice-2.0.0/third_party/lib");
        fs::create_dir_all(&bundled).unwrap();
        fs::write(bundled.join("COPYING"), "bundled text\n").unwrap();
        fs::write(bundled.join("license.rs"), "code").unwrap();

        let notice = collector_notices(&lock, &root).unwrap();
        assert!(notice.contains("- plain 1.0.0: MIT\n- twice 2.0.0: MIT OR Zlib\n"));
        assert!(!notice.contains("twice 1.0.0"));
        assert_eq!(notice.matches("shared text").count(), 1);
        assert!(notice.contains("License text from: plain 1.0.0, twice 2.0.0\n\nshared text\n"));
        assert!(notice.contains("License text from: twice 2.0.0\n\nown text\n"));
        assert!(notice.contains("License text from: twice 2.0.0\n\nbundled text\n"));
        assert!(!notice.contains("code"));
    }

    #[test]
    fn a_crate_without_text_needs_a_declaration() {
        let directory = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(directory.path()).unwrap();
        let lock = root.join("Cargo.lock");
        fs::write(&lock, LOCK).unwrap();
        vendored(&root, "plain-1.0.0", "license = \"MIT\"\n", &[]);
        vendored(&root, "twice-2.0.0", "", &[]);
        let error = collector_notices(&lock, &root).unwrap_err().to_string();
        assert!(error.contains("`twice 2.0.0`: no license"), "{error}");

        vendored(&root, "twice-2.0.0", "license = \"MIT\"\n", &[]);
        let notice = collector_notices(&lock, &root).unwrap();
        assert!(notice.contains("- twice 2.0.0: MIT (the crate contains no license text)\n"));

        fs::write(
            &lock,
            "version = 4\n[[package]]\nname = \"other\"\nversion = \"1.0.0\"\n",
        )
        .unwrap();
        assert!(collector_notices(&lock, &root).is_err());
    }
}
