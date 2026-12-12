//! Producer-owned source overlays for an exact upstream AROS commit.
//!
//! The native producer builds from a pristine upstream checkout. A fix that
//! upstream has not merged yet is carried as an overlay: a unified diff plus
//! the SHA-256 of every file it touches before and after application. The
//! engine applies it only to its private source snapshot, never to the
//! user's checkout, and fails closed when the selected source commit, a
//! pre-image, the touched path set or a post-image differs. A drifted
//! pre-image usually means upstream merged the fix; the entry must then be
//! removed, not tolerated.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use aros_common::{
    run_output_with_input_and_control, sha256_bytes, CancellationToken, Sha256Digest,
};
use serde::{Deserialize, Serialize};

use crate::recipe::{safe_relative_path, GitObjectId};
use crate::ContractError;

/// Stable schema identifier of an overlay document.
pub const SCHEMA: &str = "aros-source-overlay-v1";
const MAX_DOCUMENT_BYTES: usize = 1024 * 1024;
const MAX_PATCH_BYTES: usize = 16 * 1024 * 1024;
const MAX_ENTRIES: usize = 64;
const MAX_FILES_PER_ENTRY: usize = 64;
const MAX_GIT_OUTPUT: usize = 1024 * 1024;
pub(crate) const PATCH_PREFIX: &str = "toolchains/source-overlays/";
const UPSTREAM_PULL_PREFIX: &str = "https://github.com/aros-development-team/AROS/pull/";
const APPLY_TIMEOUT: Duration = Duration::from_mins(2);

/// A validated overlay document, not yet bound to any source tree.
#[derive(Debug, Clone)]
pub struct SourceOverlay(pub(crate) Document);

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Document {
    pub(crate) schema: String,
    pub(crate) source_commit: GitObjectId,
    pub(crate) entries: Vec<Entry>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    pub(crate) id: String,
    /// Upstream pull request; absent for a permanent producer patch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) upstream: Option<String>,
    pub(crate) origin: Origin,
    pub(crate) patch: String,
    pub(crate) patch_sha256: Sha256Digest,
    pub(crate) files: Vec<FileImage>,
}

/// Where the change is maintained: the single source of truth.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    /// HTTPS URL of the Git repository that carries the branch.
    pub repository: String,
    /// Branch that is reviewed upstream or kept as a producer patch.
    pub branch: String,
    /// Commit the change is based on; the patch is `base..commit`.
    pub base: GitObjectId,
    /// Exact branch commit the patch was generated from.
    pub commit: GitObjectId,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileImage {
    pub(crate) path: String,
    pub(crate) before_sha256: Sha256Digest,
    pub(crate) after_sha256: Sha256Digest,
}

/// One applied entry, for receipts and logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedEntry {
    /// Stable entry identifier.
    pub id: String,
    /// Upstream pull request that carries the same change, if any.
    pub upstream: Option<String>,
}

impl SourceOverlay {
    /// Parse and validate a closed overlay document.
    ///
    /// # Errors
    ///
    /// Returns AX0101 for an oversized, malformed or unsupported document,
    /// unsafe or unsorted paths, duplicate identifiers or files, or an
    /// upstream reference that is not an AROS pull request.
    pub fn parse(input: &[u8]) -> Result<Self, ContractError> {
        if input.len() > MAX_DOCUMENT_BYTES {
            return Err(ContractError::invalid("source overlay exceeds 1 MiB"));
        }
        let document: Document = serde_json::from_slice(input)
            .map_err(|_| ContractError::invalid("invalid source overlay document"))?;
        if document.schema != SCHEMA
            || document.entries.is_empty()
            || document.entries.len() > MAX_ENTRIES
        {
            return Err(ContractError::invalid(
                "source overlay has an unsupported schema or entry count",
            ));
        }
        let mut previous_id: Option<&str> = None;
        let mut patches = BTreeSet::new();
        let mut files = BTreeSet::new();
        for entry in &document.entries {
            if !entry_id(&entry.id)
                || previous_id.is_some_and(|previous| previous >= entry.id.as_str())
            {
                return Err(ContractError::invalid(
                    "source overlay entries require sorted unique identifiers",
                ));
            }
            previous_id = Some(&entry.id);
            if entry
                .upstream
                .as_deref()
                .is_some_and(|url| !upstream_pull(url))
            {
                return Err(ContractError::invalid(
                    "source overlay upstream reference must be an AROS pull request",
                ));
            }
            if !valid_origin(&entry.origin) {
                return Err(ContractError::invalid(
                    "source overlay origin needs an HTTPS repository, a branch and distinct commits",
                ));
            }
            if !safe_relative_path(&entry.patch)
                || !entry.patch.starts_with(PATCH_PREFIX)
                || Path::new(&entry.patch)
                    .extension()
                    .is_none_or(|extension| extension != "patch")
                || !patches.insert(entry.patch.as_str())
            {
                return Err(ContractError::invalid(
                    "source overlay patch path is unsafe or reused",
                ));
            }
            if entry.files.is_empty() || entry.files.len() > MAX_FILES_PER_ENTRY {
                return Err(ContractError::invalid(
                    "source overlay entry has an unsupported file count",
                ));
            }
            let mut previous_path: Option<&str> = None;
            for file in &entry.files {
                if !safe_relative_path(&file.path)
                    || previous_path.is_some_and(|previous| previous >= file.path.as_str())
                    || !files.insert(file.path.as_str())
                {
                    return Err(ContractError::invalid(
                        "source overlay files must be safe, sorted and owned by one entry",
                    ));
                }
                if file.before_sha256 == file.after_sha256 {
                    return Err(ContractError::invalid(
                        "source overlay file must change its content",
                    ));
                }
                previous_path = Some(&file.path);
            }
        }
        Ok(Self(document))
    }

    /// Exact upstream commit this overlay was written for.
    #[must_use]
    pub const fn source_commit(&self) -> &GitObjectId {
        &self.0.source_commit
    }

    /// Apply every entry to a private source snapshot.
    ///
    /// `source_root` must be the engine's private snapshot, never a user
    /// checkout. Patch bytes are read from `producer_root` and must match
    /// their declared digests. `git` is the host Git selected by preflight; it
    /// runs without any repository discovery above `source_root`.
    ///
    /// # Errors
    ///
    /// Returns AX0102 when the source commit, a patch digest, a pre-image, the
    /// touched path set or a post-image differs, and AX0401 when Git cannot
    /// apply a patch.
    pub fn apply(
        &self,
        source_commit: &GitObjectId,
        source_root: &Path,
        producer_root: &Path,
        git: &Path,
        cancellation: &CancellationToken,
    ) -> Result<Vec<AppliedEntry>, ContractError> {
        if self.source_commit() != source_commit {
            return Err(ContractError::identity(
                "source overlay was written for a different source commit; review it against the new pin",
            ));
        }
        let mut applied = Vec::with_capacity(self.0.entries.len());
        for entry in &self.0.entries {
            let patch = read_regular(&producer_root.join(&entry.patch), MAX_PATCH_BYTES)
                .map_err(|error| error.source_path(&entry.patch))?;
            if sha256_bytes(&patch) != entry.patch_sha256 {
                return Err(ContractError::identity(format!(
                    "source overlay patch for `{}` differs from its declared digest",
                    entry.id
                )));
            }
            for file in &entry.files {
                if file_digest(source_root, &file.path)? != file.before_sha256 {
                    return Err(ContractError::identity(format!(
                        "source overlay `{}` does not match upstream `{}`; if upstream merged the change from {}, remove the entry",
                        entry.id,
                        file.path,
                        entry.upstream.as_deref().unwrap_or(&entry.origin.branch)
                    ))
                    .source_path(&file.path));
                }
            }
            let touched = touched_paths(git, source_root, &patch, cancellation)?;
            let declared: BTreeSet<String> =
                entry.files.iter().map(|file| file.path.clone()).collect();
            if touched != declared {
                return Err(ContractError::identity(format!(
                    "source overlay `{}` patch touches a different file set than it declares",
                    entry.id
                )));
            }
            run_git_apply(git, source_root, &patch, &[], cancellation).map_err(|message| {
                ContractError::environment(format!(
                    "source overlay `{}` cannot be applied: {message}",
                    entry.id
                ))
            })?;
            for file in &entry.files {
                if file_digest(source_root, &file.path)? != file.after_sha256 {
                    return Err(ContractError::identity(format!(
                        "source overlay `{}` produced unexpected `{}`",
                        entry.id, file.path
                    ))
                    .source_path(&file.path));
                }
            }
            applied.push(AppliedEntry {
                id: entry.id.clone(),
                upstream: entry.upstream.clone(),
            });
        }
        Ok(applied)
    }
}

pub(crate) fn entry_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value.as_bytes()[value.len() - 1].is_ascii_alphanumeric()
}

pub(crate) fn valid_origin(origin: &Origin) -> bool {
    origin.repository.starts_with("https://")
        && origin.repository.len() <= 200
        && !origin.repository.contains(char::is_whitespace)
        && !origin.branch.is_empty()
        && origin.branch.len() <= 200
        && origin
            .branch
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_./".contains(&byte))
        && !origin.branch.contains("..")
        && origin.base != origin.commit
}

pub(crate) fn upstream_pull(value: &str) -> bool {
    value
        .strip_prefix(UPSTREAM_PULL_PREFIX)
        .is_some_and(|number| {
            !number.is_empty()
                && number.len() <= 9
                && number.bytes().all(|byte| byte.is_ascii_digit())
                && !number.starts_with('0')
        })
}

fn read_regular(path: &Path, limit: usize) -> Result<Vec<u8>, ContractError> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|_| ContractError::identity("source overlay input is unavailable"))?;
    if !metadata.is_file() {
        return Err(ContractError::identity(
            "source overlay input is not a regular file",
        ));
    }
    if usize::try_from(metadata.len()).map_or(true, |length| length > limit) {
        return Err(ContractError::invalid("source overlay input is too large"));
    }
    fs::read(path).map_err(|_| ContractError::identity("cannot read source overlay input"))
}

pub(crate) fn file_digest(root: &Path, relative: &str) -> Result<Sha256Digest, ContractError> {
    let path: PathBuf = root.join(relative);
    let mut current = root.to_owned();
    for component in Path::new(relative).components() {
        current.push(component);
        let metadata = fs::symlink_metadata(&current).map_err(|_| {
            ContractError::identity("source overlay target is unavailable").source_path(relative)
        })?;
        if metadata.file_type().is_symlink() {
            return Err(
                ContractError::identity("source overlay target crosses a symlink")
                    .source_path(relative),
            );
        }
    }
    read_regular(&path, usize::MAX)
        .map(|bytes| sha256_bytes(&bytes))
        .map_err(|error| error.source_path(relative))
}

pub(crate) fn git_command(git: &Path, source_root: &Path) -> Command {
    let mut command = Command::new(git);
    command
        .current_dir(source_root)
        .env_clear()
        .env("LC_ALL", "C")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("HOME", source_root)
        // Apply relative to the snapshot as plain files, even if the work
        // root happens to lie inside some other repository.
        .env(
            "GIT_CEILING_DIRECTORIES",
            source_root.parent().unwrap_or(source_root).as_os_str(),
        );
    command
}

pub(crate) fn run_git_apply(
    git: &Path,
    source_root: &Path,
    patch: &[u8],
    extra: &[&str],
    cancellation: &CancellationToken,
) -> Result<Vec<u8>, String> {
    let mut command = git_command(git, source_root);
    command
        .arg("apply")
        .arg("--whitespace=nowarn")
        .args(extra)
        .arg("-");
    let output = run_output_with_input_and_control(
        &mut command,
        patch,
        MAX_GIT_OUTPUT,
        APPLY_TIMEOUT,
        cancellation,
    )
    .map_err(|_| "git apply could not be started".to_owned())?;
    if output.timed_out || output.cancelled || !output.status.success() {
        let stderr = output
            .stderr
            .exact_bytes()
            .map_or_else(String::new, |bytes| {
                String::from_utf8_lossy(bytes).trim().to_owned()
            });
        return Err(if stderr.is_empty() {
            "git apply failed".to_owned()
        } else {
            stderr
        });
    }
    output
        .stdout
        .exact_bytes()
        .map(<[u8]>::to_vec)
        .ok_or_else(|| "git apply output was truncated".to_owned())
}

fn touched_paths(
    git: &Path,
    source_root: &Path,
    patch: &[u8],
    cancellation: &CancellationToken,
) -> Result<BTreeSet<String>, ContractError> {
    let numstat = run_git_apply(git, source_root, patch, &["--numstat", "-z"], cancellation)
        .map_err(|message| {
            ContractError::environment(format!("source overlay patch is unreadable: {message}"))
        })?;
    let mut paths = BTreeSet::new();
    for record in numstat
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
    {
        // "<added>\t<deleted>\t<path>"; renames would need two paths and are refused.
        let mut fields = record.splitn(3, |byte| *byte == b'\t');
        let (Some(_), Some(_), Some(name)) = (fields.next(), fields.next(), fields.next()) else {
            return Err(ContractError::identity(
                "source overlay patch renames, copies or adds files",
            ));
        };
        let name = std::str::from_utf8(name)
            .map_err(|_| ContractError::identity("source overlay patch path is not UTF-8"))?;
        if name.is_empty() || !safe_relative_path(name) || !paths.insert(name.to_owned()) {
            return Err(ContractError::identity(
                "source overlay patch touches an unsafe or repeated path",
            ));
        }
    }
    Ok(paths)
}

#[cfg(test)]
#[path = "source_overlay_tests.rs"]
mod tests;
