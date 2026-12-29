//! Materialization of the engine-free source input for native compatibility.
//!
//! The native compatibility runner deliberately refuses a *materialized*
//! source tree with a top-level `cmake/` directory: it always uses the engine
//! embedded in the selected `aros-tools` executable. This module creates that
//! probe input from the raw, recursively audited Git material of a clean AROS
//! checkout.
//! It never copies an untracked build tree, runs a source-owned program, or
//! follows source-tree symbolic links.

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _, symlink};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use aros_common::{
    CancellationToken, Sha256Digest, TreeContentCas, TreeTraversalLimits, measure_tree_content_cas,
    measure_tree_content_cas_bounded, open_regular_file_nofollow,
    publish_prepared_source_tree_noclobber, sha256_bytes,
};
use rustix::fs::{AtFlags, FileType, Mode, chmodat, statat};

use crate::ContractError;
use crate::filesystem::open_directory;
use crate::inspection::{self, Checkout};
use crate::package::validate_link_target;
use crate::recipe::GitObjectId;
use crate::source_audit::{self, Budget};

const MATERIALIZATION_TIMEOUT: Duration = Duration::from_mins(5);

/// Inputs for one non-overwriting engine-free compatibility source snapshot.
#[derive(Debug, Clone)]
pub struct EngineFreeSourceRequest {
    /// Clean recursively audited AROS checkout selected for compatibility.
    pub source_root: PathBuf,
    /// Explicit committed identity that must bind the selected checkout.
    pub expected_source: CommittedSourceIdentity,
    /// Absent output root for the source-owned (but engine-free) probe input.
    pub output_root: PathBuf,
}

/// Explicit identity of a committed source checkout selected for compatibility.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedSourceIdentity {
    /// Expected commit object.
    pub commit: GitObjectId,
    /// Expected root tree object.
    pub tree: GitObjectId,
}

/// Measured identity of one newly materialized compatibility source snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineFreeSourceOutput {
    /// Canonical fresh output root.
    pub root: PathBuf,
    /// Selected clean source commit.
    pub source_commit: String,
    /// Selected clean source tree object.
    pub source_tree: String,
    /// Content-only digest of the materialized engine-free source tree.
    pub source_tree_sha256: Sha256Digest,
}

/// Read-only verification of an existing engine-free projection against Git.
#[derive(Debug, Clone)]
pub struct EngineFreeSourceVerificationRequest {
    /// Clean original checkout, including initialized committed submodules.
    pub source_root: PathBuf,
    /// Independently selected original commit and root Git tree.
    pub expected_source: CommittedSourceIdentity,
    /// Existing real directory containing only the normalized source projection.
    pub materialized_source_root: PathBuf,
}

/// Bind an existing source projection to exact audited committed Git contents.
///
/// Every path, kind, normalized mode and content must equal the materializer's
/// raw-Git projection. Only the original top-level `cmake/` tree is omitted.
/// Extra entries (including empty directories), dirty original material and
/// uninitialized submodules fail. No source program runs and no output is
/// created. Whole-tree descriptor snapshots bracket the recursive audit.
///
/// The returned content digest describes the engine-free projection; the Git
/// commit/tree describe the complete original checkout. This is local source
/// consistency, not compiler execution, publisher authentication or release
/// admission. As with materialization, inputs must be quiescent and owned by
/// the caller; before/after checks are not hostile-writer isolation.
///
/// # Errors
/// Rejects mismatched identities, unsafe roots or links, source/projection
/// differences, resource-limit violations and changes during verification.
pub fn verify_engine_free_source(
    request: &EngineFreeSourceVerificationRequest,
) -> Result<EngineFreeSourceOutput, ContractError> {
    let deadline = Instant::now()
        .checked_add(MATERIALIZATION_TIMEOUT)
        .ok_or_else(|| {
            ContractError::preflight("source verification deadline is not representable")
        })?;
    let source_root = inspection::directory(&request.source_root)?;
    let materialized = inspection::directory(&request.materialized_source_root)?;
    open_directory(&materialized)
        .map_err(|_| ContractError::preflight("source projection is not a real directory"))?;
    if materialized.starts_with(&source_root) || source_root.starts_with(&materialized) {
        return Err(ContractError::identity(
            "source projection cannot overlap its original checkout",
        ));
    }
    let (commit, tree) = observed_identity(&source_root, deadline)?;
    if request.expected_source.commit != commit || request.expected_source.tree != tree {
        return Err(ContractError::identity(
            "compatibility source checkout differs from the selected source identity",
        ));
    }
    let checkout = Checkout::inspect(&source_root, (&commit, &tree), deadline)?;
    let before = source_snapshot(&materialized)?;
    let mut expected_paths = BTreeSet::new();
    let mut links = SourceCopy::new(&materialized);
    let mut budget = Budget::new(deadline);
    source_audit::visit(&checkout, &mut budget, 0, "", &mut |path, entry, bytes| {
        if path == "cmake" {
            if entry.mode != "040000" {
                return Err(ContractError::identity(
                    "source top-level cmake entry is not a directory",
                ));
            }
            return Ok(());
        }
        if path.starts_with("cmake/") {
            return Ok(());
        }
        if !expected_paths.insert(path.to_owned()) {
            return Err(ContractError::identity(
                "source projection contains a duplicate committed path",
            ));
        }
        let matches = match entry.mode {
            "040000" | "160000" => before.matches_directory(path, 0o755),
            "100644" | "100755" => {
                // The materializer creates independent files, never hardlinks.
                // A content match alone cannot establish that isolation: later
                // generation must not modify an alias outside this projection.
                let metadata = open_regular_file_nofollow(&materialized.join(path))
                    .and_then(|file| file.metadata())
                    .map_err(|_| {
                        ContractError::identity("cannot inspect projected regular file")
                    })?;
                if metadata.nlink() != 1 {
                    return Err(ContractError::identity(
                        "projected regular files must have exactly one link",
                    )
                    .source_path(path));
                }
                before.matches_regular_file(
                    path,
                    if entry.mode == "100755" { 0o755 } else { 0o644 },
                    &sha256_bytes(bytes),
                )
            }
            "120000" => {
                let target = std::str::from_utf8(bytes).map(Path::new).map_err(|_| {
                    ContractError::identity("source projection symbolic-link target is not UTF-8")
                })?;
                validate_link_target(Path::new(path), target)?;
                links.links.push(PathBuf::from(path));
                before.matches_symbolic_link(path, 0o777, &sha256_bytes(bytes))
            }
            _ => {
                return Err(ContractError::identity(
                    "source projection has an unsupported Git mode",
                ));
            }
        };
        if !matches {
            return Err(ContractError::identity(
                "source projection differs from raw committed material",
            )
            .source_path(path));
        }
        Ok(())
    })?;
    if before.entry_count() != expected_paths.len() {
        return Err(ContractError::identity(
            "source projection contains undeclared entries",
        ));
    }
    links.revalidate_links()?;
    budget.check(0)?;
    if before != source_snapshot(&materialized)? {
        return Err(ContractError::identity(
            "source projection changed during verification",
        ));
    }
    checkout.recheck()?;
    Ok(EngineFreeSourceOutput {
        root: materialized,
        source_commit: commit.as_str().to_owned(),
        source_tree: tree.as_str().to_owned(),
        source_tree_sha256: before.payload_digest_excluding(None),
    })
}

fn source_snapshot(root: &Path) -> Result<TreeContentCas, ContractError> {
    measure_tree_content_cas_bounded(
        root,
        TreeTraversalLimits {
            max_entries: source_audit::MAX_ENTRIES,
            max_regular_file_bytes: 8 * 1024 * 1024 * 1024,
        },
    )
    .map_err(|_| ContractError::identity("cannot measure bounded engine-free source projection"))
}

/// Materialize a clean committed AROS source tree without its top-level CMake engine.
///
/// The input checkout is recursively audited against raw Git blobs, including
/// every initialized submodule.  Only those audited bytes are copied; the
/// caller's worktree files are never read. A committed top-level `cmake/`
/// directory, if present, is omitted completely; an already engine-free source
/// checkout is accepted unchanged. Both forms leave the embedded `aros-tools`
/// engine as the only CMake engine available to the later compatibility runner.
/// The fresh destination is private and is never overwritten or adopted; a
/// failed materialization is retained for diagnosis.
///
/// # Errors
///
/// Returns a typed contract error for a dirty or unsafe checkout, a source
/// tree with an invalid top-level CMake entry, an existing/unsafe destination,
/// or an I/O failure. It has no network, cache, compiler, package, tag or
/// publication authority.
pub fn materialize_engine_free_source(
    request: &EngineFreeSourceRequest,
) -> Result<EngineFreeSourceOutput, ContractError> {
    let deadline = Instant::now()
        .checked_add(MATERIALIZATION_TIMEOUT)
        .ok_or_else(|| {
            ContractError::preflight("engine-free source deadline is not representable")
        })?;
    let source_root = inspection::directory(&request.source_root)?;
    let (commit, tree) = observed_identity(&source_root, deadline)?;
    if request.expected_source.commit != commit || request.expected_source.tree != tree {
        return Err(ContractError::identity(
            "compatibility source checkout differs from the selected source identity",
        ));
    }
    let checkout = Checkout::inspect(&source_root, (&commit, &tree), deadline)?;
    let output = prepare_output(&source_root, &request.output_root)?;
    let mut copied = SourceCopy::new(&output.staging);
    let mut budget = Budget::new(deadline);
    source_audit::visit(&checkout, &mut budget, 0, "", &mut |path, entry, bytes| {
        copied.copy(path, entry.mode, bytes)
    })?;
    if fs::symlink_metadata(output.staging.join("cmake")).is_ok() {
        return Err(ContractError::compatibility(
            "engine-free compatibility source materialization retained a top-level cmake entry",
        ));
    }
    copied.revalidate_links()?;
    let source_tree_sha256 = measure_tree_content_cas(&output.staging)
        .map_err(|_| {
            ContractError::compatibility("cannot measure engine-free compatibility source material")
        })?
        .payload_digest_excluding(None);
    publish_prepared_source_tree_noclobber(&output.staging, &output.destination).map_err(|_| {
        ContractError::compatibility(
            "cannot durably publish engine-free compatibility source material",
        )
    })?;
    let published = measure_tree_content_cas(&output.destination)
        .map_err(|_| {
            ContractError::compatibility(
                "cannot remeasure published engine-free compatibility source",
            )
        })?
        .payload_digest_excluding(None);
    if published != source_tree_sha256 {
        return Err(ContractError::compatibility(
            "published engine-free compatibility source differs from its staged digest",
        ));
    }
    Ok(EngineFreeSourceOutput {
        root: output.destination,
        source_commit: commit.as_str().to_owned(),
        source_tree: tree.as_str().to_owned(),
        source_tree_sha256,
    })
}

fn observed_identity(
    root: &Path,
    deadline: Instant,
) -> Result<(GitObjectId, GitObjectId), ContractError> {
    let cancellation = CancellationToken::default();
    let bytes = inspection::git(
        root,
        &["rev-parse", "--show-toplevel", "HEAD^0", "HEAD:"],
        &[],
        4096,
        deadline,
        &cancellation,
    )?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| ContractError::identity("Git identity response is not UTF-8"))?;
    let fields: Vec<_> = text.split_terminator('\n').collect();
    let [top, commit, tree] = fields.as_slice() else {
        return Err(ContractError::identity(
            "Git identity response must contain checkout, commit and tree",
        ));
    };
    if inspection::directory(Path::new(top))? != root {
        return Err(ContractError::identity(
            "selected compatibility source is not its Git checkout root",
        ));
    }
    Ok((
        GitObjectId::try_from((*commit).to_owned()).map_err(ContractError::identity)?,
        GitObjectId::try_from((*tree).to_owned()).map_err(ContractError::identity)?,
    ))
}

struct PreparedOutput {
    staging: PathBuf,
    destination: PathBuf,
}

fn prepare_output(source_root: &Path, path: &Path) -> Result<PreparedOutput, ContractError> {
    if !path.is_absolute() {
        return Err(ContractError::compatibility(
            "engine-free compatibility source output must be absolute",
        ));
    }
    let leaf = path.file_name().ok_or_else(|| {
        ContractError::compatibility("engine-free compatibility source output has no final path")
    })?;
    if !matches!(
        Path::new(leaf).components().next(),
        Some(Component::Normal(_))
    ) {
        return Err(ContractError::compatibility(
            "engine-free compatibility source output must have one safe final path segment",
        ));
    }
    let parent = path.parent().ok_or_else(|| {
        ContractError::compatibility("engine-free compatibility source output has no parent")
    })?;
    let parent = parent.canonicalize().map_err(|_| {
        ContractError::compatibility(
            "engine-free compatibility source output parent is unavailable",
        )
    })?;
    open_directory(&parent).map_err(|_| {
        ContractError::compatibility(
            "engine-free compatibility source output parent is not a real directory",
        )
    })?;
    let destination = parent.join(leaf);
    if destination.starts_with(source_root) || source_root.starts_with(&destination) {
        return Err(ContractError::compatibility(
            "engine-free compatibility source output cannot overlap the selected checkout",
        ));
    }
    match fs::symlink_metadata(&destination) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Ok(_) => {
            return Err(ContractError::compatibility(
                "engine-free compatibility source output already exists and cannot be adopted",
            ));
        }
        Err(_) => {
            return Err(ContractError::compatibility(
                "cannot inspect engine-free compatibility source output",
            ));
        }
    }
    for attempt in 1..=1024 {
        let staging = parent.join(format!("aros-engine-free-source-stage-{attempt}"));
        match fs::create_dir(&staging) {
            Ok(()) => {
                fs::set_permissions(&staging, fs::Permissions::from_mode(0o700)).map_err(|_| {
                    ContractError::compatibility(
                        "cannot make engine-free compatibility source staging private",
                    )
                })?;
                open_directory(&staging).map_err(|_| {
                    ContractError::compatibility(
                        "fresh engine-free compatibility source staging is unsafe",
                    )
                })?;
                return Ok(PreparedOutput {
                    staging,
                    destination,
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => {
                return Err(ContractError::compatibility(
                    "cannot create engine-free compatibility source staging",
                ));
            }
        }
    }
    Err(ContractError::compatibility(
        "cannot reserve a fresh engine-free compatibility source staging directory",
    ))
}

struct SourceCopy<'a> {
    root: &'a Path,
    links: Vec<PathBuf>,
}

impl<'a> SourceCopy<'a> {
    const fn new(root: &'a Path) -> Self {
        Self {
            root,
            links: Vec::new(),
        }
    }

    fn copy(&mut self, path: &str, mode: &str, bytes: &[u8]) -> Result<(), ContractError> {
        if path == "cmake" {
            if mode != "040000" {
                return Err(ContractError::compatibility(
                    "selected compatibility source top-level cmake entry is not a directory",
                ));
            }
            return Ok(());
        }
        if path.starts_with("cmake/") {
            return Ok(());
        }
        let destination = self.root.join(path);
        match mode {
            "040000" | "160000" => {
                fs::create_dir(&destination).map_err(|_| {
                    ContractError::compatibility(
                        "cannot create a committed compatibility source directory",
                    )
                })?;
                fs::set_permissions(&destination, fs::Permissions::from_mode(0o755)).map_err(
                    |_| {
                        ContractError::compatibility(
                            "cannot set a committed compatibility source directory mode",
                        )
                    },
                )?;
            }
            "100644" | "100755" => write_regular(&destination, bytes, mode == "100755")?,
            "120000" => {
                write_symlink(self.root, path, &destination, bytes)?;
                self.links.push(PathBuf::from(path));
            }
            _ => {
                return Err(ContractError::compatibility(
                    "committed compatibility source entry has an unsupported Git mode",
                ));
            }
        }
        Ok(())
    }

    fn revalidate_links(&self) -> Result<(), ContractError> {
        for relative in &self.links {
            let resolved = self.root.join(relative).canonicalize().map_err(|_| {
                ContractError::compatibility(
                    "committed compatibility source link is broken or forms a loop",
                )
            })?;
            if !resolved.starts_with(self.root) || resolved.starts_with(self.root.join("cmake")) {
                return Err(ContractError::compatibility(
                    "committed compatibility source link resolves outside the engine-free snapshot",
                ));
            }
        }
        Ok(())
    }
}

fn write_regular(destination: &Path, bytes: &[u8], executable: bool) -> Result<(), ContractError> {
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(destination)
        .map_err(|_| {
            ContractError::compatibility("cannot create committed compatibility source file")
        })?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|_| {
            ContractError::compatibility("cannot write committed compatibility source file")
        })?;
    fs::set_permissions(
        destination,
        fs::Permissions::from_mode(if executable { 0o755 } else { 0o644 }),
    )
    .map_err(|_| {
        ContractError::compatibility("cannot set committed compatibility source file mode")
    })
}

fn write_symlink(
    root: &Path,
    relative: &str,
    destination: &Path,
    bytes: &[u8],
) -> Result<(), ContractError> {
    let target = std::str::from_utf8(bytes).map(Path::new).map_err(|_| {
        ContractError::compatibility("committed compatibility source link target is not UTF-8")
    })?;
    validate_link_target(Path::new(relative), target).map_err(|_| {
        ContractError::compatibility(
            "committed compatibility source link escapes the snapshot root",
        )
    })?;
    let parent = destination.parent().ok_or_else(|| {
        ContractError::compatibility("committed compatibility source link has no parent directory")
    })?;
    if !parent.starts_with(root) {
        return Err(ContractError::compatibility(
            "committed compatibility source link destination escapes the snapshot root",
        ));
    }
    symlink(target, destination).map_err(|_| {
        ContractError::compatibility("cannot create committed compatibility source symbolic link")
    })?;
    // Darwin derives link permissions from umask; Linux normally fixes them at
    // 0777. Git stores target bytes, not link permissions. Normalize the newly
    // created link itself so the source-content identity is host-independent.
    // Never chmod through the link and accidentally alter its target.
    let parent = open_directory(parent).map_err(|_| {
        ContractError::compatibility("cannot open source link parent without following links")
    })?;
    let leaf = destination
        .file_name()
        .ok_or_else(|| ContractError::compatibility("source symbolic link has no leaf"))?;
    let inspect = || {
        statat(&parent, leaf, AtFlags::SYMLINK_NOFOLLOW)
            .map_err(|_| ContractError::compatibility("cannot inspect source symbolic link mode"))
    };
    let metadata = inspect()?;
    if !FileType::from_raw_mode(metadata.st_mode).is_symlink() {
        return Err(ContractError::compatibility(
            "source symbolic link changed kind",
        ));
    }
    if metadata.st_mode & 0o7777 != 0o777 {
        chmodat(
            &parent,
            leaf,
            Mode::from_raw_mode(0o777),
            AtFlags::SYMLINK_NOFOLLOW,
        )
        .map_err(|_| ContractError::compatibility("cannot normalize source symbolic link mode"))?;
    }
    let metadata = inspect()?;
    if !FileType::from_raw_mode(metadata.st_mode).is_symlink() || metadata.st_mode & 0o7777 != 0o777
    {
        return Err(ContractError::compatibility(
            "source symbolic link mode is not normalized",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::Path;
    use std::process::Command;

    use aros_common::{run_output, run_status, sha256_bytes};
    use serde_json::json;

    use super::{CommittedSourceIdentity, EngineFreeSourceRequest, materialize_engine_free_source};
    use crate::recipe::{GitObjectId, Recipe};

    fn git(root: &Path, arguments: &[&str]) {
        let mut command = Command::new("git");
        command.current_dir(root).args([
            "-c",
            "user.name=AROS test",
            "-c",
            "user.email=aros-test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ]);
        command.args(arguments);
        let status = run_status(&mut command).unwrap();
        assert!(status.status.success());
    }

    fn git_text(root: &Path, arguments: &[&str]) -> String {
        let mut command = Command::new("git");
        command.current_dir(root).args(arguments);
        let output = run_output(&mut command).unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout.exact_bytes().unwrap().to_vec())
            .unwrap()
            .trim()
            .to_owned()
    }

    fn recipe_for(source: &Path) -> Recipe {
        let mut document = json!({
            "schema": "aros-toolchain-recipe-v2",
            "source_commit": git_text(source, &["rev-parse", "HEAD^0"]),
            "source_tree": git_text(source, &["rev-parse", "HEAD:"]),
            "producer_commit": "1".repeat(40),
            "producer_tree": "2".repeat(40),
            "tools_commit": "3".repeat(40),
            "tools_tree": "4".repeat(40),
            "source_date_epoch": 946_684_800_u64,
            "source_lock_sha256": "5".repeat(64),
            "profiles_sha256": "6".repeat(64),
            "patches": [],
        });
        let digest = sha256_bytes(&crate::canonical::bytes(&document).unwrap());
        document["recipe_sha256"] = json!(digest.to_string());
        Recipe::parse(&serde_json::to_vec(&document).unwrap()).unwrap()
    }

    fn identity_for_recipe(recipe: &Recipe) -> CommittedSourceIdentity {
        let (commit, tree) = recipe.source();
        CommittedSourceIdentity {
            commit: commit.clone(),
            tree: tree.clone(),
        }
    }

    fn identity_at_head(source: &Path) -> CommittedSourceIdentity {
        CommittedSourceIdentity {
            commit: GitObjectId::try_from(git_text(source, &["rev-parse", "HEAD^0"])).unwrap(),
            tree: GitObjectId::try_from(git_text(source, &["rev-parse", "HEAD:"])).unwrap(),
        }
    }

    fn different_object_id(id: &GitObjectId) -> GitObjectId {
        let mut value = id.as_str().to_owned();
        let replacement = if value.starts_with('0') { '1' } else { '0' };
        value.replace_range(0..1, &replacement.to_string());
        GitObjectId::try_from(value).unwrap()
    }

    #[test]
    fn materializes_only_committed_engine_free_source_without_overwriting() {
        let temporary = tempfile::tempdir().unwrap();
        let source = temporary.path().join("source");
        fs::create_dir(&source).unwrap();
        git(&source, &["init", "-q"]);
        fs::create_dir(source.join("cmake")).unwrap();
        fs::write(source.join("cmake/AROS.cmake"), "source engine").unwrap();
        fs::create_dir(source.join("arch")).unwrap();
        fs::write(
            source.join("arch/source.c"),
            "int main(void) { return 0; }\n",
        )
        .unwrap();
        fs::write(source.join("configure"), "#!/bin/sh\n").unwrap();
        let mut mode = fs::metadata(source.join("configure"))
            .unwrap()
            .permissions();
        mode.set_mode(0o755);
        fs::set_permissions(source.join("configure"), mode).unwrap();
        git(&source, &["add", "."]);
        git(&source, &["commit", "-qm", "test: source"]);
        let recipe = recipe_for(&source);
        fs::create_dir(source.join("untracked")).unwrap();
        fs::write(source.join("untracked/ignored"), "must not be copied").unwrap();

        let rejected_output = temporary.path().join("rejected-engine-free");
        assert!(
            materialize_engine_free_source(&EngineFreeSourceRequest {
                source_root: source.clone(),
                expected_source: identity_for_recipe(&recipe),
                output_root: rejected_output.clone(),
            })
            .is_err()
        );
        assert!(!rejected_output.exists());
        fs::remove_dir_all(source.join("untracked")).unwrap();

        let overlap = source.join("engine-free-inside-source");
        assert!(
            materialize_engine_free_source(&EngineFreeSourceRequest {
                source_root: source.clone(),
                expected_source: identity_for_recipe(&recipe),
                output_root: overlap.clone(),
            })
            .is_err()
        );
        assert!(!overlap.exists());

        let output = temporary.path().join("engine-free");
        let result = materialize_engine_free_source(&EngineFreeSourceRequest {
            source_root: source.clone(),
            expected_source: identity_for_recipe(&recipe),
            output_root: output.clone(),
        })
        .unwrap();
        assert_eq!(result.root, output.canonicalize().unwrap());
        assert!(!result.root.join("cmake").exists());
        assert_eq!(
            fs::read(result.root.join("arch/source.c")).unwrap(),
            b"int main(void) { return 0; }\n"
        );
        assert_eq!(
            fs::metadata(result.root.join("configure"))
                .unwrap()
                .permissions()
                .mode()
                & 0o111,
            0o111
        );
        assert!(
            materialize_engine_free_source(&EngineFreeSourceRequest {
                source_root: result.root,
                expected_source: identity_for_recipe(&recipe),
                output_root: temporary.path().join("second"),
            })
            .is_err()
        );
        assert!(
            materialize_engine_free_source(&EngineFreeSourceRequest {
                source_root: source,
                expected_source: identity_for_recipe(&recipe),
                output_root: output,
            })
            .is_err()
        );
    }

    #[test]
    fn materializes_an_already_engine_free_committed_source() {
        let temporary = tempfile::tempdir().unwrap();
        let source = temporary.path().join("source");
        fs::create_dir(&source).unwrap();
        git(&source, &["init", "-q"]);
        fs::create_dir(source.join("arch")).unwrap();
        fs::write(
            source.join("arch/source.c"),
            "int main(void) { return 0; }\n",
        )
        .unwrap();
        git(&source, &["add", "."]);
        git(&source, &["commit", "-qm", "test: engine-free source"]);
        let recipe = recipe_for(&source);

        let output = temporary.path().join("engine-free");
        let result = materialize_engine_free_source(&EngineFreeSourceRequest {
            source_root: source,
            expected_source: identity_for_recipe(&recipe),
            output_root: output,
        })
        .unwrap();

        assert!(!result.root.join("cmake").exists());
        assert_eq!(
            fs::read(result.root.join("arch/source.c")).unwrap(),
            b"int main(void) { return 0; }\n"
        );
    }

    #[test]
    fn accepts_an_independently_selected_later_source_without_rewriting_package_recipe() {
        let temporary = tempfile::tempdir().unwrap();
        let source = temporary.path().join("source");
        fs::create_dir(&source).unwrap();
        git(&source, &["init", "-q"]);
        fs::create_dir(source.join("arch")).unwrap();
        fs::write(source.join("arch/source.c"), "int old_source(void);\n").unwrap();
        git(&source, &["add", "."]);
        git(&source, &["commit", "-qm", "test: package source"]);
        let package_recipe = recipe_for(&source);
        let (package_commit, package_tree) = package_recipe.source();
        let package_commit = package_commit.clone();
        let package_tree = package_tree.clone();

        fs::write(source.join("arch/source.c"), "int later_source(void);\n").unwrap();
        git(&source, &["add", "."]);
        git(
            &source,
            &["commit", "-qm", "test: later compatibility source"],
        );
        let selected_source = identity_at_head(&source);
        assert_ne!(selected_source.commit, package_commit);
        assert_ne!(selected_source.tree, package_tree);
        assert_eq!(package_recipe.source().0, &package_commit);
        assert_eq!(package_recipe.source().1, &package_tree);

        let output = temporary.path().join("engine-free-later");
        let result = materialize_engine_free_source(&EngineFreeSourceRequest {
            source_root: source,
            expected_source: selected_source.clone(),
            output_root: output,
        })
        .unwrap();

        assert_eq!(result.source_commit, selected_source.commit.as_str());
        assert_eq!(result.source_tree, selected_source.tree.as_str());
        assert_eq!(package_recipe.source().0, &package_commit);
        assert_eq!(package_recipe.source().1, &package_tree);
    }

    #[test]
    fn rejects_mismatched_expected_commit_or_tree_before_publication() {
        let temporary = tempfile::tempdir().unwrap();
        let source = temporary.path().join("source");
        fs::create_dir(&source).unwrap();
        git(&source, &["init", "-q"]);
        fs::create_dir(source.join("arch")).unwrap();
        fs::write(
            source.join("arch/source.c"),
            "int main(void) { return 0; }\n",
        )
        .unwrap();
        git(&source, &["add", "."]);
        git(&source, &["commit", "-qm", "test: source"]);
        let observed_source = identity_at_head(&source);
        let mismatches = [
            (
                "mismatched-commit",
                CommittedSourceIdentity {
                    commit: different_object_id(&observed_source.commit),
                    tree: observed_source.tree.clone(),
                },
            ),
            (
                "mismatched-tree",
                CommittedSourceIdentity {
                    commit: observed_source.commit.clone(),
                    tree: different_object_id(&observed_source.tree),
                },
            ),
        ];

        for (name, expected_source) in mismatches {
            let output = temporary.path().join(name);
            let error = materialize_engine_free_source(&EngineFreeSourceRequest {
                source_root: source.clone(),
                expected_source,
                output_root: output.clone(),
            })
            .unwrap_err();

            assert!(error.to_string().contains(
                "compatibility source checkout differs from the selected source identity"
            ));
            assert!(!output.exists());
        }
    }
}
