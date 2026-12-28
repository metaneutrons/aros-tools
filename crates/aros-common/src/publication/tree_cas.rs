//! Opaque whole-tree compare-and-swap snapshots.

use super::{sha256_bytes, BTreeMap, FileIdentity, Sha256Digest};

/// Descriptor-measured snapshot used to compare-and-swap a complete tree.
///
/// The representation is intentionally opaque: callers can retain it as a
/// publication precondition and derive a content-only digest, but cannot
/// fabricate identities or omit filesystem objects.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreeContentCas {
    pub(super) root: FileIdentity,
    pub(super) entries: BTreeMap<Vec<u8>, TreeContentEntry>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TreeContentEntry {
    pub(super) snapshot: TreeNodeSnapshot,
    pub(super) content: Option<Sha256Digest>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct TreeNodeSnapshot {
    pub(super) identity: FileIdentity,
    pub(super) kind: u8,
    pub(super) mode: u32,
    pub(super) size: i64,
    pub(super) mtime: i64,
    pub(super) mtime_nsec: i64,
    pub(super) ctime: i64,
    pub(super) ctime_nsec: i64,
}

impl TreeContentCas {
    /// Match one exact directory in this descriptor-measured snapshot.
    /// This does not inspect current filesystem state or authenticate its origin.
    #[must_use]
    pub fn matches_directory(&self, relative: &str, mode: u32) -> bool {
        self.matches_entry(relative, 2, mode, None)
    }

    /// Match one exact regular-file name, permission mode and content digest.
    /// Missing entries, directories and symbolic links never match.
    #[must_use]
    pub fn matches_regular_file(&self, relative: &str, mode: u32, content: &Sha256Digest) -> bool {
        self.matches_entry(relative, 1, mode, Some(content))
    }

    /// Match one exact symbolic-link name, permission mode and target-byte digest.
    /// This does not establish that the target resolves inside the tree.
    #[must_use]
    pub fn matches_symbolic_link(&self, relative: &str, mode: u32, target: &Sha256Digest) -> bool {
        self.matches_entry(relative, 3, mode, Some(target))
    }

    fn matches_entry(
        &self,
        relative: &str,
        kind: u8,
        mode: u32,
        content: Option<&Sha256Digest>,
    ) -> bool {
        self.entries.get(relative.as_bytes()).is_some_and(|entry| {
            entry.snapshot.kind == kind
                && entry.snapshot.mode & 0o7777 == mode
                && entry.content.as_ref() == content
        })
    }

    /// Whether this snapshot contains any symbolic links.
    #[must_use]
    pub fn has_symlinks(&self) -> bool {
        self.entries.values().any(|entry| entry.snapshot.kind == 3)
    }

    /// Compare portable tree content while permitting byte/size changes in one
    /// exact regular file. Names, node kinds and modes remain immutable, even
    /// for that file. Missing, link, directory or renamed exceptions fail.
    /// This is for explicitly mutable producer metadata, not input validation.
    #[must_use]
    pub fn matches_content_except_regular_file(&self, other: &Self, relative: &str) -> bool {
        let key = relative.as_bytes();
        let (Some(left), Some(right)) = (self.entries.get(key), other.entries.get(key)) else {
            return false;
        };
        if left.snapshot.kind != 1
            || right.snapshot.kind != 1
            || left.snapshot.mode != right.snapshot.mode
            || self.entries.len() != other.entries.len()
        {
            return false;
        }
        self.entries.iter().all(|(path, before)| {
            other.entries.get(path).is_some_and(|after| {
                before.snapshot.kind == after.snapshot.kind
                    && before.snapshot.mode == after.snapshot.mode
                    && (path.as_slice() == key || before.content == after.content)
            })
        })
    }

    /// Whether every entry of this snapshot exists in `other` with the same
    /// node kind, permission mode and content. `other` may hold additional
    /// entries, so this recognises a published payload that later gained
    /// files (for example headers generated into a source tree). A missing,
    /// changed or retyped entry fails.
    #[must_use]
    pub fn is_payload_subset_of(&self, other: &Self) -> bool {
        self.entries
            .iter()
            .all(|(path, entry)| other.holds_payload_entry(path, entry))
    }

    /// Like [`Self::is_payload_subset_of`], but a directory directly below a
    /// top-level directory (`<root>/<component>`) may be absent from `other`
    /// as a whole. This recognises a source tree whose components a build
    /// moved elsewhere. A partly missing component, a missing file and a
    /// missing top-level entry still fail.
    #[must_use]
    pub fn is_payload_subset_of_with_moved_components(&self, other: &Self) -> bool {
        self.entries.iter().all(|(path, entry)| {
            other.holds_payload_entry(path, entry)
                || component_path(path).is_some_and(|component| {
                    !other.entries.contains_key(component)
                        && self
                            .entries
                            .get(component)
                            .is_some_and(|directory| directory.snapshot.kind == 2)
                })
        })
    }

    fn holds_payload_entry(&self, path: &[u8], entry: &TreeContentEntry) -> bool {
        self.entries.get(path).is_some_and(|candidate| {
            candidate.snapshot.kind == entry.snapshot.kind
                && candidate.snapshot.mode & 0o7777 == entry.snapshot.mode & 0o7777
                && candidate.content == entry.content
        })
    }

    /// Number of filesystem objects below the measured root.
    #[must_use]
    pub const fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// Total bytes in regular files represented by this snapshot.
    ///
    /// Returns `None` only if a platform supplied an invalid negative size or
    /// the exact sum does not fit in `u64`. Callers can treat that condition as
    /// a safety blocker rather than guessing a destructive operation's scope.
    #[must_use]
    pub fn regular_file_bytes(&self) -> Option<u64> {
        self.entries
            .values()
            .filter(|entry| entry.snapshot.kind == 1)
            .try_fold(0_u64, |total, entry| {
                let size = u64::try_from(entry.snapshot.size).ok()?;
                total.checked_add(size)
            })
    }

    /// Return a stable digest of names, node kinds, regular-file bytes, and
    /// link targets. Identity and timestamps are deliberately excluded so an
    /// independently staged equivalent tree has the same digest. A top-level
    /// namespace may be omitted for self-referential receipts.
    #[must_use]
    pub fn payload_digest_excluding(&self, top_level: Option<&str>) -> Sha256Digest {
        let mut bytes = Vec::new();
        for (path, entry) in &self.entries {
            let excluded = top_level.is_some_and(|prefix| {
                path == prefix.as_bytes()
                    || path
                        .strip_prefix(prefix.as_bytes())
                        .is_some_and(|rest| rest.starts_with(b"/"))
            });
            if excluded {
                continue;
            }
            bytes.extend_from_slice(&(path.len() as u64).to_be_bytes());
            bytes.extend_from_slice(path);
            bytes.push(entry.snapshot.kind);
            bytes.extend_from_slice(&entry.snapshot.mode.to_be_bytes());
            if let Some(digest) = &entry.content {
                bytes.extend_from_slice(digest.to_string().as_bytes());
            }
        }
        sha256_bytes(&bytes)
    }

    /// Return a digest binding this exact measured filesystem snapshot.
    ///
    /// Unlike [`Self::payload_digest_excluding`], this includes root and child
    /// device/inode identities and timestamps.  It is suitable for a
    /// short-lived compare-and-apply token, not for portable content identity.
    #[must_use]
    pub fn snapshot_digest(&self) -> Sha256Digest {
        let mut bytes = Vec::new();
        append_identity(&mut bytes, self.root);
        for (path, entry) in &self.entries {
            bytes.extend_from_slice(&(path.len() as u64).to_be_bytes());
            bytes.extend_from_slice(path);
            append_identity(&mut bytes, entry.snapshot.identity);
            bytes.push(entry.snapshot.kind);
            bytes.extend_from_slice(&entry.snapshot.mode.to_be_bytes());
            bytes.extend_from_slice(&entry.snapshot.size.to_be_bytes());
            bytes.extend_from_slice(&entry.snapshot.mtime.to_be_bytes());
            bytes.extend_from_slice(&entry.snapshot.mtime_nsec.to_be_bytes());
            bytes.extend_from_slice(&entry.snapshot.ctime.to_be_bytes());
            bytes.extend_from_slice(&entry.snapshot.ctime_nsec.to_be_bytes());
            if let Some(content) = &entry.content {
                bytes.extend_from_slice(content.to_string().as_bytes());
            }
        }
        sha256_bytes(&bytes)
    }
}

fn append_identity(bytes: &mut Vec<u8>, identity: FileIdentity) {
    bytes.extend_from_slice(&identity.device.to_be_bytes());
    bytes.extend_from_slice(&identity.inode.to_be_bytes());
}

/// The `<root>/<component>` prefix of a path at or below that level.
fn component_path(path: &[u8]) -> Option<&[u8]> {
    let root = path.iter().position(|byte| *byte == b'/')?;
    let component = &path[root + 1..];
    let end = component
        .iter()
        .position(|byte| *byte == b'/')
        .unwrap_or(component.len());
    Some(&path[..=root + end])
}
