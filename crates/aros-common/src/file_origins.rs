//! Document that names the origin of every file of a built system tree.
//!
//! An empty list means that the build does not know the answer. Several entries
//! mean that it cannot decide between them.

use crate::Sha256Digest;
use crate::media_tree::MediaTreeInventory;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Version of the document this module knows.
pub const FORMAT_VERSION: u32 = 1;
const KIND: &str = "aros-file-origins";

/// Origins of all files of one tree, in the order of their paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileOrigins {
    format_version: u32,
    kind: String,
    /// Digest over all paths, sizes and contents of the tree.
    pub tree_sha256: Sha256Digest,
    /// One entry for each file.
    pub files: Vec<OriginFile>,
}

/// What the build knows about one file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OriginFile {
    /// Path in the tree.
    pub path: String,
    /// Recipes that make the file.
    pub origins: Vec<Origin>,
    /// Fetched archives the file is copied from or compiled from.
    pub archives: Vec<Archive>,
    /// The module the file is, if it has a module config.
    pub module: Option<Module>,
    /// Names of the modules inside a package or a kickstart.
    pub members: Vec<String>,
    /// Libraries the program is linked to call.
    pub required: Vec<Requirement>,
    /// Names of other modules that occur as text. They are only candidates: the
    /// program may open them, offer them or merely mention them.
    pub named: Vec<String>,
}

/// One recipe.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    /// Metatarget, unless the engine makes the file without one.
    pub target: Option<String>,
    /// Directory of the mmakefile below the source root.
    pub source: Option<String>,
}

/// One fetched archive.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Archive {
    /// Name of the archive in the recipe, without the suffix of the file.
    pub name: String,
    /// The version in the name, if the name has the form `mesa-26.3.0` or
    /// `v1.23.7`.
    pub version: Option<String>,
    /// Directory below `Ports` that receives the archive. It names the project
    /// where the archive is called only by its version.
    pub port: Option<String>,
}

impl Archive {
    /// Reads the version off the name.
    #[must_use]
    pub fn new(name: &str, port: Option<String>) -> Self {
        let bare = name.strip_prefix('v').unwrap_or(name);
        let only_version = bare.starts_with(|c: char| c.is_ascii_digit())
            && bare.contains('.')
            && bare.bytes().all(|b| b.is_ascii_digit() || b == b'.');
        let version = if only_version {
            Some(bare)
        } else {
            name.match_indices('-').find_map(|(at, _)| {
                let rest = &name[at + 1..];
                (at > 0 && rest.starts_with(|c: char| c.is_ascii_digit())).then_some(rest)
            })
        };
        Self {
            name: name.to_owned(),
            version: version.map(str::to_owned),
            port,
        }
    }
}

/// Facts from a module config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Module {
    /// Name of the library base, such as `DOSBase`.
    pub lib_base: String,
    /// Version, unless the config is silent about it.
    pub version: Option<u32>,
    /// Revision, unless the config is silent about it.
    pub revision: Option<u32>,
}

/// A library whose base the program uses.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    /// Name of the library base, such as `DOSBase`.
    pub lib_base: String,
    /// Lowest sufficient version. 0 accepts every version.
    pub version: u32,
    /// Modules with this library base.
    pub providers: Vec<Provider>,
}

/// A module that answers a requirement.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provider {
    /// Name to open, such as `dos.library`.
    pub name: String,
    /// Files of the tree that are this module or contain it.
    pub files: Vec<String>,
}

/// Reason why a document cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum FileOriginsError {
    /// The document is damaged.
    #[error("invalid list of origins: {0}")]
    Json(#[from] serde_json::Error),
    /// Another kind of document, or one of another version.
    #[error("unsupported list of origins: kind '{kind}', format_version {version}")]
    Unsupported {
        /// Stated kind.
        kind: String,
        /// Stated version.
        version: u32,
    },
    /// The document describes other files.
    #[error("the list of origins belongs to another system tree")]
    OtherTree,
}

impl FileOrigins {
    /// Describes a measured tree.
    #[must_use]
    pub fn new(tree: &MediaTreeInventory, mut files: Vec<OriginFile>) -> Self {
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Self {
            format_version: FORMAT_VERSION,
            kind: KIND.into(),
            tree_sha256: tree.sha256.clone(),
            files,
        }
    }

    /// Reads a document for a measured tree.
    ///
    /// # Errors
    /// Refuses unknown fields, kinds and versions, and the document of another
    /// tree.
    pub fn parse(bytes: &[u8], tree: &MediaTreeInventory) -> Result<Self, FileOriginsError> {
        let document: Self = serde_json::from_slice(bytes)?;
        if document.kind != KIND || document.format_version != FORMAT_VERSION {
            return Err(FileOriginsError::Unsupported {
                kind: document.kind,
                version: document.format_version,
            });
        }
        if document.tree_sha256 != tree.sha256 {
            return Err(FileOriginsError::OtherTree);
        }
        Ok(document)
    }

    /// Recipes of every file by its path in the tree.
    #[must_use]
    pub fn by_path(&self) -> BTreeMap<&str, &[Origin]> {
        self.files
            .iter()
            .map(|file| (file.path.as_str(), file.origins.as_slice()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(content: &[u8]) -> MediaTreeInventory {
        MediaTreeInventory {
            sha256: crate::sha256_bytes(content),
            directories: Vec::new(),
            files: Vec::new(),
        }
    }

    #[test]
    fn the_version_of_an_archive_comes_from_its_name() {
        for (name, version) in [
            ("mesa-26.3.0", Some("26.3.0")),
            ("gl-demos-9.0", Some("9.0")),
            ("tool-1.2-3", Some("1.2-3")),
            ("boost_1_89_0", None),
            ("codesets-master", None),
            ("-1", None),
            ("v1.23.7", Some("1.23.7")),
            ("6.22", Some("6.22")),
            ("pci.ids", None),
            ("6ea9dc1ec813469f1ce4759466e19328ebfe646b", None),
        ] {
            assert_eq!(
                Archive::new(name, None).version.as_deref(),
                version,
                "{name}"
            );
        }
    }

    #[test]
    fn a_list_is_read_for_its_own_tree_only() {
        let list = FileOrigins::new(&tree(b"a"), vec![OriginFile::default()]);
        let bytes = serde_json::to_vec(&list).unwrap();
        assert_eq!(FileOrigins::parse(&bytes, &tree(b"a")).unwrap(), list);
        assert!(matches!(
            FileOrigins::parse(&bytes, &tree(b"b")),
            Err(FileOriginsError::OtherTree)
        ));
        let text = String::from_utf8(bytes).unwrap();
        let newer = text.replace("\"format_version\":1", "\"format_version\":2");
        assert!(matches!(
            FileOrigins::parse(newer.as_bytes(), &tree(b"a")),
            Err(FileOriginsError::Unsupported { version: 2, .. })
        ));
    }
}
