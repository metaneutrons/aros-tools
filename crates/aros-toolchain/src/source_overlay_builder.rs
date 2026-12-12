//! Generate a source overlay from the branches that own its changes.
//!
//! The single source of truth for an overlay entry is a Git branch: an
//! upstream pull request branch, or a producer branch for a change that
//! upstream will not take. The producer only records pointers to those
//! branches in `overlays.toml`. This module derives every patch, digest and
//! the overlay document from them, so the committed overlay is a generated
//! output that CI regenerates and compares byte for byte.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use aros_common::{run_output_with_control, sha256_bytes, CancellationToken, Sha256Digest};
use serde::Deserialize;

use crate::recipe::{safe_relative_path, GitObjectId};
use crate::source_overlay::{
    entry_id, file_digest, git_command, run_git_apply, upstream_pull, valid_origin, Document,
    Entry, FileImage, Origin, SourceOverlay, PATCH_PREFIX, SCHEMA,
};
use crate::ContractError;

/// Stable schema identifier of the pointer file.
pub const SOURCES_SCHEMA: &str = "aros-source-overlay-sources-v1";
/// Producer-relative location of the pointer file.
pub const SOURCES_PATH: &str = "toolchains/source-overlays/overlays.toml";
const MAX_SOURCES_BYTES: u64 = 256 * 1024;
const MAX_PATCH_BYTES: usize = 16 * 1024 * 1024;
const GIT_TIMEOUT: Duration = Duration::from_mins(2);

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sources {
    schema: String,
    source_commit: GitObjectId,
    overlay: String,
    entries: Vec<SourceEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceEntry {
    id: String,
    #[serde(default)]
    upstream: Option<String>,
    repository: String,
    branch: String,
    base: GitObjectId,
    commit: GitObjectId,
}

/// Whether to write the generated files or only compare them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayMode {
    /// Replace the generated patches and overlay document.
    Write,
    /// Fail when a committed generated file differs from a fresh generation.
    Check,
}

/// One overlay generation.
#[derive(Debug, Clone)]
pub struct OverlayBuildRequest {
    /// Producer checkout that holds `overlays.toml` and the generated files.
    pub producer_root: PathBuf,
    /// Local Git repository that contains the source commit and every
    /// entry's base and commit.
    pub repository: PathBuf,
    /// Write or check.
    pub mode: OverlayMode,
    /// Also require each entry commit to be the current head of its branch.
    pub check_heads: bool,
}

/// Result of one generation.
#[derive(Debug, Clone)]
pub struct OverlayBuildOutput {
    /// Producer-relative overlay document path.
    pub overlay: String,
    /// SHA-256 of the generated overlay document, for the executor declaration.
    pub overlay_sha256: Sha256Digest,
    /// Number of entries.
    pub entries: usize,
    /// Producer-relative files that were written or that differ in check mode.
    pub changed: Vec<String>,
}

/// Generate, and write or check, the overlay described by `overlays.toml`.
///
/// # Errors
///
/// Returns AX0101 for an invalid pointer file, AX0102 when a commit is
/// missing, a branch is not based on its base, a change is not a plain
/// modification, a patch does not apply to the source commit, a branch head
/// moved, a stray patch exists, or (in check mode) a generated file differs;
/// and AX0401 when Git cannot run.
pub fn build(
    request: &OverlayBuildRequest,
    cancellation: &CancellationToken,
) -> Result<OverlayBuildOutput, ContractError> {
    let git = which::which("git")
        .map_err(|_| ContractError::environment("git is required to generate a source overlay"))?;
    let sources = read_sources(&request.producer_root)?;
    let repo = &request.repository;
    resolve_commit(&git, repo, &sources.source_commit, cancellation)?;

    let mut generated: Vec<(String, Vec<u8>)> = Vec::new();
    let mut entries = Vec::with_capacity(sources.entries.len());
    for source in &sources.entries {
        if request.check_heads {
            check_head(&git, repo, source, cancellation)?;
        }
        let (entry, patch) =
            generate_entry(&git, repo, &sources.source_commit, source, cancellation)?;
        generated.push((entry.patch.clone(), patch));
        entries.push(entry);
    }
    let document = Document {
        schema: SCHEMA.to_owned(),
        source_commit: sources.source_commit.clone(),
        entries,
    };
    let mut overlay = serde_json::to_vec_pretty(&document)
        .map_err(|_| ContractError::invalid("cannot serialize source overlay"))?;
    overlay.push(b'\n');
    let parsed = SourceOverlay::parse(&overlay)?;
    if parsed.0 != document {
        return Err(ContractError::invalid(
            "generated source overlay does not round-trip",
        ));
    }
    let overlay_sha256 = sha256_bytes(&overlay);
    generated.push((sources.overlay.clone(), overlay));

    refuse_stray_patches(&request.producer_root, &generated)?;
    let mut changed = Vec::new();
    for (path, bytes) in &generated {
        let target = request.producer_root.join(path);
        if fs::read(&target).ok().as_deref() != Some(bytes.as_slice()) {
            changed.push(path.clone());
        }
    }
    match request.mode {
        OverlayMode::Check if !changed.is_empty() => {
            return Err(ContractError::identity(format!(
                "generated source overlay differs from the committed files: {}; run `aros toolchain producer overlay` and commit the result",
                changed.join(", ")
            )));
        }
        OverlayMode::Check => {}
        OverlayMode::Write => {
            for (path, bytes) in generated.iter().filter(|(path, _)| changed.contains(path)) {
                write_replace(&request.producer_root.join(path), bytes)?;
            }
        }
    }
    Ok(OverlayBuildOutput {
        overlay: sources.overlay,
        overlay_sha256,
        entries: document.entries.len(),
        changed,
    })
}

fn read_sources(producer_root: &Path) -> Result<Sources, ContractError> {
    let path = producer_root.join(SOURCES_PATH);
    let metadata = fs::symlink_metadata(&path).map_err(|_| {
        ContractError::identity("source overlay pointer file is unavailable")
            .source_path(SOURCES_PATH)
    })?;
    if !metadata.is_file() || metadata.len() > MAX_SOURCES_BYTES {
        return Err(ContractError::invalid(
            "source overlay pointer file must be a regular file of at most 256 KiB",
        )
        .source_path(SOURCES_PATH));
    }
    let text = fs::read_to_string(&path).map_err(|_| {
        ContractError::invalid("source overlay pointer file is not UTF-8").source_path(SOURCES_PATH)
    })?;
    let sources: Sources = toml::from_str(&text).map_err(|error| {
        ContractError::invalid(format!(
            "invalid source overlay pointer file: {}",
            error.message()
        ))
        .source_path(SOURCES_PATH)
    })?;
    if sources.schema != SOURCES_SCHEMA || sources.entries.is_empty() {
        return Err(ContractError::invalid(
            "source overlay pointer file has an unsupported schema or no entries",
        ));
    }
    if !safe_relative_path(&sources.overlay)
        || !sources.overlay.starts_with(PATCH_PREFIX)
        || !sources.overlay.ends_with(".overlay.json")
    {
        return Err(ContractError::invalid(
            "source overlay output must be a .overlay.json file under toolchains/source-overlays/",
        ));
    }
    let mut previous: Option<&str> = None;
    for entry in &sources.entries {
        if !entry_id(&entry.id) || previous.is_some_and(|previous| previous >= entry.id.as_str()) {
            return Err(ContractError::invalid(
                "source overlay pointer entries require sorted unique identifiers",
            ));
        }
        previous = Some(&entry.id);
        if entry
            .upstream
            .as_deref()
            .is_some_and(|url| !upstream_pull(url))
        {
            return Err(ContractError::invalid(
                "source overlay upstream reference must be an AROS pull request",
            ));
        }
        if !valid_origin(&origin(entry)) {
            return Err(ContractError::invalid(format!(
                "source overlay entry `{}` needs an HTTPS repository, a branch and distinct commits",
                entry.id
            )));
        }
    }
    Ok(sources)
}

fn origin(entry: &SourceEntry) -> Origin {
    Origin {
        repository: entry.repository.clone(),
        branch: entry.branch.clone(),
        base: entry.base.clone(),
        commit: entry.commit.clone(),
    }
}

fn generate_entry(
    git: &Path,
    repo: &Path,
    source_commit: &GitObjectId,
    source: &SourceEntry,
    cancellation: &CancellationToken,
) -> Result<(Entry, Vec<u8>), ContractError> {
    resolve_commit(git, repo, &source.base, cancellation)?;
    resolve_commit(git, repo, &source.commit, cancellation)?;
    let ancestor = run_git(
        git,
        repo,
        &[
            "merge-base",
            "--is-ancestor",
            source.base.as_str(),
            source.commit.as_str(),
        ],
        cancellation,
    )?;
    if !ancestor.0 {
        return Err(ContractError::identity(format!(
            "source overlay `{}`: base is not an ancestor of the branch commit",
            source.id
        )));
    }
    let range = [source.base.as_str(), source.commit.as_str()];
    let status = git_ok(
        git,
        repo,
        &[
            "diff",
            "--name-status",
            "-z",
            "--no-renames",
            range[0],
            range[1],
        ],
        cancellation,
    )?;
    let paths = modified_paths(&status, &source.id)?;
    let patch = git_ok(
        git,
        repo,
        &[
            "diff",
            "--no-color",
            "--no-renames",
            "--full-index",
            "--no-ext-diff",
            "--no-textconv",
            "--unified=3",
            "--diff-algorithm=myers",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            range[0],
            range[1],
        ],
        cancellation,
    )?;

    // Apply exactly as the engine does, to the source commit's pre-images.
    let scratch = tempfile::Builder::new()
        .prefix("aros-overlay-")
        .tempdir()
        .map_err(|_| ContractError::environment("cannot create a scratch directory"))?;
    let root = scratch.path();
    let mut before = Vec::with_capacity(paths.len());
    for path in &paths {
        regular_blob(git, repo, source_commit, path, &source.id, cancellation)?;
        let bytes = git_ok(
            git,
            repo,
            &[
                "cat-file",
                "blob",
                &format!("{}:{path}", source_commit.as_str()),
            ],
            cancellation,
        )?;
        let target = root.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|_| ContractError::environment("cannot prepare a scratch file"))?;
        }
        fs::write(&target, &bytes)
            .map_err(|_| ContractError::environment("cannot prepare a scratch file"))?;
        before.push(sha256_bytes(&bytes));
    }
    run_git_apply(git, root, &patch, &[], cancellation).map_err(|message| {
        ContractError::identity(format!(
            "source overlay `{}` does not apply to source commit {}; rebase {} onto it: {message}",
            source.id,
            source_commit.as_str(),
            source.branch
        ))
    })?;
    let mut files = Vec::with_capacity(paths.len());
    for (path, before_sha256) in paths.iter().zip(before) {
        let after_sha256 = file_digest(root, path)?;
        if after_sha256 == before_sha256 {
            return Err(ContractError::identity(format!(
                "source overlay `{}` leaves `{path}` unchanged; upstream may already contain it",
                source.id
            )));
        }
        files.push(FileImage {
            path: path.clone(),
            before_sha256,
            after_sha256,
        });
    }
    let entry = Entry {
        id: source.id.clone(),
        upstream: source.upstream.clone(),
        origin: origin(source),
        patch: format!("{PATCH_PREFIX}{}.patch", source.id),
        patch_sha256: sha256_bytes(&patch),
        files,
    };
    Ok((entry, patch))
}

fn modified_paths(status: &[u8], id: &str) -> Result<Vec<String>, ContractError> {
    let mut fields = status
        .split(|byte| *byte == 0)
        .filter(|field| !field.is_empty());
    let mut paths = BTreeSet::new();
    while let Some(kind) = fields.next() {
        let Some(path) = fields.next() else {
            return Err(ContractError::identity("unexpected git diff status output"));
        };
        let path = std::str::from_utf8(path)
            .map_err(|_| ContractError::identity("source overlay path is not UTF-8"))?;
        if kind != b"M" || !safe_relative_path(path) || !paths.insert(path.to_owned()) {
            return Err(ContractError::identity(format!(
                "source overlay `{id}` may only modify existing regular files, not add, delete, rename or retype `{path}`"
            )));
        }
    }
    if paths.is_empty() {
        return Err(ContractError::identity(format!(
            "source overlay `{id}` branch has no changes"
        )));
    }
    Ok(paths.into_iter().collect())
}

fn regular_blob(
    git: &Path,
    repo: &Path,
    commit: &GitObjectId,
    path: &str,
    id: &str,
    cancellation: &CancellationToken,
) -> Result<(), ContractError> {
    let listing = git_ok(
        git,
        repo,
        &["ls-tree", "-z", commit.as_str(), "--", path],
        cancellation,
    )?;
    let regular = listing.starts_with(b"100644 blob ") || listing.starts_with(b"100755 blob ");
    if !regular {
        return Err(ContractError::identity(format!(
            "source overlay `{id}`: `{path}` is not a regular file in the source commit"
        )));
    }
    Ok(())
}

fn check_head(
    git: &Path,
    repo: &Path,
    source: &SourceEntry,
    cancellation: &CancellationToken,
) -> Result<(), ContractError> {
    let reference = format!("refs/heads/{}", source.branch);
    let listing = git_ok(
        git,
        repo,
        &["ls-remote", "--exit-code", &source.repository, &reference],
        cancellation,
    )
    .map_err(|_| {
        ContractError::identity(format!(
            "source overlay `{}`: branch {} is missing from {}",
            source.id, source.branch, source.repository
        ))
    })?;
    let head = listing
        .split(|byte| *byte == b'\t')
        .next()
        .unwrap_or_default();
    if head != source.commit.as_str().as_bytes() {
        return Err(ContractError::identity(format!(
            "source overlay `{}` is stale: {} moved past {}; update commit in {SOURCES_PATH} and regenerate",
            source.id,
            source.branch,
            source.commit.as_str()
        )));
    }
    Ok(())
}

fn resolve_commit(
    git: &Path,
    repo: &Path,
    commit: &GitObjectId,
    cancellation: &CancellationToken,
) -> Result<(), ContractError> {
    let spec = format!("{}^{{commit}}", commit.as_str());
    let resolved = git_ok(
        git,
        repo,
        &["rev-parse", "--verify", "--quiet", &spec],
        cancellation,
    )
    .map_err(|_| {
        ContractError::identity(format!(
            "commit {} is not available in the local repository; fetch it first",
            commit.as_str()
        ))
    })?;
    if resolved.trim_ascii() != commit.as_str().as_bytes() {
        return Err(ContractError::identity(format!(
            "commit {} does not resolve to itself",
            commit.as_str()
        )));
    }
    Ok(())
}

fn git_ok(
    git: &Path,
    repo: &Path,
    args: &[&str],
    cancellation: &CancellationToken,
) -> Result<Vec<u8>, ContractError> {
    let (success, stdout) = run_git(git, repo, args, cancellation)?;
    if !success {
        return Err(ContractError::environment(format!(
            "git {} failed",
            args.first().copied().unwrap_or_default()
        )));
    }
    Ok(stdout)
}

fn run_git(
    git: &Path,
    repo: &Path,
    args: &[&str],
    cancellation: &CancellationToken,
) -> Result<(bool, Vec<u8>), ContractError> {
    let mut command = git_command(git, repo);
    command.args(args);
    let output = run_output_with_control(&mut command, MAX_PATCH_BYTES, GIT_TIMEOUT, cancellation)
        .map_err(|_| ContractError::environment("git could not be started"))?;
    if output.timed_out || output.cancelled {
        return Err(ContractError::environment(format!(
            "git {} did not finish",
            args.first().copied().unwrap_or_default()
        )));
    }
    let stdout = output
        .stdout
        .exact_bytes()
        .ok_or_else(|| ContractError::environment("git output exceeds 16 MiB"))?
        .to_vec();
    Ok((output.status.success(), stdout))
}

fn refuse_stray_patches(
    producer_root: &Path,
    generated: &[(String, Vec<u8>)],
) -> Result<(), ContractError> {
    let directory = producer_root.join(PATCH_PREFIX);
    let Ok(listing) = fs::read_dir(&directory) else {
        return Ok(());
    };
    let expected: BTreeSet<&str> = generated.iter().map(|(path, _)| path.as_str()).collect();
    let mut stray = Vec::new();
    for item in listing.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        let relative = format!("{PATCH_PREFIX}{name}");
        let patch = Path::new(&name)
            .extension()
            .is_some_and(|extension| extension == "patch");
        if (patch || name.ends_with(".overlay.json")) && !expected.contains(relative.as_str()) {
            stray.push(relative);
        }
    }
    stray.sort();
    if stray.is_empty() {
        Ok(())
    } else {
        Err(ContractError::identity(format!(
            "generated files without an entry in {SOURCES_PATH}: {}; delete them",
            stray.join(", ")
        )))
    }
}

fn write_replace(target: &Path, bytes: &[u8]) -> Result<(), ContractError> {
    let parent = target
        .parent()
        .ok_or_else(|| ContractError::environment("generated file has no parent directory"))?;
    fs::create_dir_all(parent)
        .map_err(|_| ContractError::environment("cannot create the overlay directory"))?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)
        .map_err(|_| ContractError::environment("cannot stage a generated file"))?;
    std::io::Write::write_all(&mut staged, bytes)
        .map_err(|_| ContractError::environment("cannot write a generated file"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        staged
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o644))
            .map_err(|_| ContractError::environment("cannot set generated file mode"))?;
    }
    staged
        .persist(target)
        .map_err(|_| ContractError::environment("cannot replace a generated file"))?;
    Ok(())
}

#[cfg(test)]
#[path = "source_overlay_builder_tests.rs"]
mod tests;
