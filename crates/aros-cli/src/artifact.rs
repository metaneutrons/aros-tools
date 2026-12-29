//! Verified download, extraction, inventory, and atomic publication helpers.

use futures_util::StreamExt;
use indicatif::{ProgressBar, ProgressStyle};
use miette::{bail, IntoDiagnostic, Result, WrapErr};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use tempfile::TempDir;
use xz2::read::XzDecoder;

use aros_cache::{
    acquire_read_lease, acquire_write_lease, CacheFamily, CacheObjectKind, CacheObjectLease,
    CacheObjectRequest,
};
use aros_common::{
    ensure_directory_nofollow, normalized_toolchain_file_mode, parse_credential_free_https_url,
    payload_casefold_path_key, publication_failure_class, CommitState, PublicationFailureClass,
};

/// Marker published only after a toolchain envelope is complete.
pub const INSTALL_COMPLETE_FILE: &str = ".complete";

/// Absolute denial-of-service ceiling for archives whose contract predates an
/// exact byte size. New release locks should always provide `size`.
const MAX_UNSIZED_ARCHIVE_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: u64 = 500_000;
const MAX_EXPANDED_ARCHIVE_BYTES: u64 = 32 * 1024 * 1024 * 1024;
const MAX_XZ_DECODER_MEMORY: u64 = 512 * 1024 * 1024;
const MAX_REDIRECTS: usize = 10;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const TRANSFER_TIMEOUT: Duration = Duration::from_hours(1);

/// A verified archive path guarded by an active lifecycle lease.
///
/// The lease remains held until this value is dropped, so a cooperating cache
/// lifecycle command cannot remove the archive while it is being extracted or
/// otherwise consumed.
#[derive(Debug)]
pub struct CachedArchive {
    path: PathBuf,
    _lease: CacheObjectLease,
}

impl CachedArchive {
    /// Return the verified immutable archive path while retaining its lease.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Resolve the user-controlled AROS state directory.
///
/// # Errors
///
/// Returns an error when neither an absolute `AROS_HOME` nor an absolute
/// platform home directory is available. State is never silently rooted in
/// the caller's current working directory.
pub fn aros_home() -> Result<PathBuf> {
    aros_cache::aros_home().map_err(|error| miette::miette!(error))
}

/// Return the content-addressed archive-cache root.
pub fn archive_cache_root() -> Result<PathBuf> {
    aros_cache::archive_cache_root().map_err(|error| miette::miette!(error))
}

/// Resolve one archive's content-addressed cache path without creating it.
///
/// # Errors
///
/// Returns an error when the supplied SHA-256 is malformed or the AROS cache
/// root cannot be resolved safely.
pub fn archive_cache_path(expected_sha256: &str) -> Result<PathBuf> {
    let expected_sha256 = require_sha256(Some(expected_sha256), "archive")?;
    let root = archive_cache_root()?;
    Ok(root.join(archive_relative_path(&expected_sha256)))
}

/// Validate one credential-free HTTPS archive URL without transferring it.
///
/// # Errors
///
/// Returns an error for a non-HTTPS URL, embedded credentials, query or
/// fragment, or malformed URL. Callers can therefore render a selected URL
/// without exposing an unvalidated transport value.
pub fn validate_archive_url(url: &str) -> Result<()> {
    validate_download_url(url).map(|_| ())
}

pub fn require_absolute_state_path(label: &str, path: PathBuf) -> Result<PathBuf> {
    if !path.is_absolute() {
        bail!("{label} must be an absolute path, got '{}'", path.display());
    }
    Ok(path)
}

/// Hash one regular file and return its lowercase SHA-256 digest.
///
/// # Errors
///
/// Returns an error when the file cannot be opened or read completely.
pub fn sha256_file(path: &Path) -> Result<String> {
    aros_common::sha256_file(path)
        .map(|result| result.digest.to_string())
        .into_diagnostic()
        .wrap_err_with(|| format!("failed to hash '{}'", path.display()))
}

/// Verify an archive's exact size, when known, and required SHA-256 digest.
///
/// # Errors
///
/// Returns an error for inaccessible content or any identity mismatch.
pub fn verify_archive(
    path: &Path,
    expected_sha256: &str,
    expected_size: Option<u64>,
) -> Result<()> {
    let metadata = fs::symlink_metadata(path)
        .into_diagnostic()
        .wrap_err_with(|| format!("failed to inspect archive '{}'", path.display()))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        bail!("archive '{}' is not a regular file", path.display());
    }
    if let Some(expected) = expected_size {
        if metadata.len() != expected {
            bail!(
                "archive '{}' has size {}, expected {}",
                path.display(),
                metadata.len(),
                expected
            );
        }
    }
    let actual = sha256_file(path)?;
    if !actual.eq_ignore_ascii_case(expected_sha256) {
        bail!(
            "SHA256 mismatch for '{}': expected {}, got {}",
            path.display(),
            expected_sha256,
            actual
        );
    }
    Ok(())
}

/// Resolve an archive from the verified local cache or an authenticated URL.
///
/// Downloads are streamed into a temporary file, verified, and published to
/// the content-addressed cache only after all checks pass.
///
/// # Errors
///
/// Returns an error for offline cache misses, transport failures, invalid
/// responses, or archive identity mismatches.
pub async fn obtain_archive(
    url: &str,
    expected_sha256: &str,
    expected_size: Option<u64>,
    offline: bool,
    force_download: bool,
) -> Result<CachedArchive> {
    let expected_sha256 = require_sha256(Some(expected_sha256), "archive")?;
    if expected_size == Some(0) {
        bail!("archive has an invalid declared size of zero bytes");
    }
    let download_url = validate_download_url(url)?;
    let request = archive_cache_request(&expected_sha256, expected_size)?;
    let cache_path = request.cache_root.join(&request.relative_path);
    let cache_dir = cache_path
        .parent()
        .ok_or_else(|| miette::miette!("archive cache path has no parent"))?;
    if cache_path.exists() && !force_download {
        let lease = acquire_read_lease(&request).map_err(|error| miette::miette!(error))?;
        verify_archive(&cache_path, &expected_sha256, expected_size)?;
        lease.revalidate().map_err(|error| miette::miette!(error))?;
        return Ok(CachedArchive {
            path: cache_path,
            _lease: lease,
        });
    }
    if offline {
        bail!(
            "offline mode: verified archive {} is not available in {}",
            expected_sha256,
            cache_dir.display()
        );
    }
    ensure_directory_nofollow(cache_dir)
        .into_diagnostic()
        .wrap_err_with(|| format!("failed to create cache '{}'", cache_dir.display()))?;
    let lease = acquire_write_lease(&request).map_err(|error| miette::miette!(error))?;
    if cache_path.exists() && !force_download {
        verify_archive(&cache_path, &expected_sha256, expected_size)?;
        lease.revalidate().map_err(|error| miette::miette!(error))?;
        return Ok(CachedArchive {
            path: cache_path,
            _lease: lease,
        });
    }

    let client = reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(TRANSFER_TIMEOUT)
        // Some download servers answer a request with a referrer with an HTML page.
        .referer(false)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_REDIRECTS {
                return attempt.error("too many redirects");
            }
            let next = attempt.url();
            if next.scheme() != "https"
                || next.host_str().is_none()
                || !next.username().is_empty()
                || next.password().is_some()
            {
                return attempt.error("redirect left the credential-free HTTPS boundary");
            }
            attempt.follow()
        }))
        .user_agent(concat!(
            "aros-tools/",
            env!("CARGO_PKG_VERSION"),
            " (+https://github.com/metaneutrons/aros-tools)"
        ))
        .build()
        .into_diagnostic()?;
    let response = client
        .get(download_url)
        .send()
        .await
        .map_err(reqwest::Error::without_url)
        .into_diagnostic()
        .wrap_err_with(|| format!("failed to download '{url}'"))?;
    if !response.status().is_success() {
        bail!("failed to download '{url}': HTTP {}", response.status());
    }

    let limit = expected_size.unwrap_or(MAX_UNSIZED_ARCHIVE_BYTES);
    if let Some(length) = response.content_length() {
        if expected_size.is_some_and(|expected| length != expected) {
            bail!("download for '{url}' declares {length} bytes, expected exactly {limit} bytes");
        }
        if length > limit {
            bail!(
                "download for '{url}' declares {length} bytes, exceeding the {limit}-byte contract limit"
            );
        }
    }
    let progress = if crate::observability::human_progress_enabled() {
        ProgressBar::new(response.content_length().unwrap_or(0))
    } else {
        ProgressBar::hidden()
    };
    let progress_style = ProgressStyle::default_bar()
        .template(
            "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {bytes}/{total_bytes} ({eta})",
        )
        .into_diagnostic()
        .wrap_err("invalid built-in download progress template")?
        .progress_chars("#>-");
    progress.set_style(progress_style);

    let named = tempfile::NamedTempFile::new_in(cache_dir)
        .into_diagnostic()
        .wrap_err("failed to create temporary archive in cache")?;
    let (file, temp_path) = named.into_parts();
    let mut output = tokio::fs::File::from_std(file);
    let mut stream = response.bytes_stream();
    let mut received = 0_u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk
            .map_err(reqwest::Error::without_url)
            .into_diagnostic()
            .wrap_err("failed while downloading toolchain archive")?;
        received = received
            .checked_add(u64::try_from(chunk.len()).into_diagnostic()?)
            .ok_or_else(|| miette::miette!("download byte count overflowed"))?;
        if received > limit {
            bail!("download for '{url}' exceeded the {limit}-byte contract limit while streaming");
        }
        tokio::io::AsyncWriteExt::write_all(&mut output, &chunk)
            .await
            .into_diagnostic()
            .wrap_err("failed to write toolchain archive")?;
        progress.inc(chunk.len() as u64);
    }
    tokio::io::AsyncWriteExt::flush(&mut output)
        .await
        .into_diagnostic()
        .wrap_err("failed to flush toolchain archive")?;
    output
        .sync_all()
        .await
        .into_diagnostic()
        .wrap_err("failed to durably flush toolchain archive")?;
    drop(output);
    progress.finish_with_message("downloaded");

    verify_archive(&temp_path, &expected_sha256, expected_size)?;
    match temp_path.persist(&cache_path) {
        Ok(()) => {}
        Err(error) if cache_path.exists() => {
            drop(error);
            verify_archive(&cache_path, &expected_sha256, expected_size)?;
        }
        Err(error) => {
            return Err(error.error).into_diagnostic().wrap_err_with(|| {
                format!("failed to commit archive cache '{}'", cache_path.display())
            });
        }
    }
    sync_directory(cache_dir)?;
    verify_archive(&cache_path, &expected_sha256, expected_size)?;
    lease.revalidate().map_err(|error| miette::miette!(error))?;
    Ok(CachedArchive {
        path: cache_path,
        _lease: lease,
    })
}

/// Open one existing selected archive under a shared lifecycle lease and
/// verify its declared byte identity.
///
/// # Errors
///
/// Returns an error when the archive cache root is unsafe, a writer is active,
/// or the selected archive fails its declared size or SHA-256 verification.
pub fn open_verified_archive(
    expected_sha256: &str,
    expected_size: Option<u64>,
) -> Result<CachedArchive> {
    let expected_sha256 = require_sha256(Some(expected_sha256), "archive")?;
    if expected_size == Some(0) {
        bail!("archive has an invalid declared size of zero bytes");
    }
    let request = archive_cache_request(&expected_sha256, expected_size)?;
    let path = request.cache_root.join(&request.relative_path);
    let lease = acquire_read_lease(&request).map_err(|error| miette::miette!(error))?;
    verify_archive(&path, &expected_sha256, expected_size)?;
    lease.revalidate().map_err(|error| miette::miette!(error))?;
    Ok(CachedArchive {
        path,
        _lease: lease,
    })
}

/// Construct the only archive-cache lifecycle request used by CLI consumers.
pub fn archive_cache_request(
    expected_sha256: &str,
    expected_size: Option<u64>,
) -> Result<CacheObjectRequest> {
    let expected_sha256 = require_sha256(Some(expected_sha256), "archive")?;
    if expected_size == Some(0) {
        bail!("archive has an invalid declared size of zero bytes");
    }
    Ok(CacheObjectRequest {
        family: CacheFamily::Archives,
        cache_root: archive_cache_root()?,
        relative_path: archive_relative_path(&expected_sha256),
        kind: CacheObjectKind::RegularFile {
            max_bytes: expected_size.unwrap_or(MAX_UNSIZED_ARCHIVE_BYTES),
        },
    })
}

fn archive_relative_path(expected_sha256: &str) -> PathBuf {
    PathBuf::from("downloads")
        .join("sha256")
        .join(format!("{expected_sha256}.tar.xz"))
}

fn validate_download_url(value: &str) -> Result<reqwest::Url> {
    parse_credential_free_https_url(value).map_err(|message| miette::miette!(message))
}

#[cfg(unix)]
fn sync_directory(path: &Path) -> Result<()> {
    File::open(path)
        .and_then(|directory| directory.sync_all())
        .into_diagnostic()
        .wrap_err_with(|| {
            format!(
                "failed to durably flush cache directory '{}'",
                path.display()
            )
        })
}

#[cfg(not(unix))]
fn sync_directory(_path: &Path) -> Result<()> {
    Ok(())
}

/// Extract a verified `.tar.xz` into an isolated staging directory.
///
/// Every archive path is checked before extraction and the resulting tree is
/// matched against the embedded toolchain manifest.
///
/// # Errors
///
/// Returns an error for unsafe members, unsupported entry types, malformed
/// manifests, or inventory mismatches.
pub fn extract_to_staging(
    archive_path: &Path,
    store_parent: &Path,
    strip_components: usize,
) -> Result<TempDir> {
    fs::create_dir_all(store_parent)
        .into_diagnostic()
        .wrap_err_with(|| format!("failed to create store '{}'", store_parent.display()))?;
    let staging = tempfile::Builder::new()
        .prefix(".install-")
        .tempdir_in(store_parent)
        .into_diagnostic()
        .wrap_err("failed to create toolchain staging directory")?;

    let input = File::open(archive_path)
        .into_diagnostic()
        .wrap_err_with(|| format!("failed to open '{}'", archive_path.display()))?;
    let stream = xz2::stream::Stream::new_stream_decoder(MAX_XZ_DECODER_MEMORY, 0)
        .into_diagnostic()
        .wrap_err("failed to initialize bounded XZ decoder")?;
    let decoder = XzDecoder::new_stream(input, stream);
    let mut archive = tar::Archive::new(decoder);
    let mut budget = ExtractionBudget::default();
    let mut extracted_paths = BTreeSet::new();
    for entry in archive
        .entries()
        .into_diagnostic()
        .wrap_err("failed to read tar archive")?
    {
        let mut entry = entry.into_diagnostic().wrap_err("invalid tar entry")?;
        let entry_type = entry.header().entry_type();
        let declared_size = entry
            .header()
            .size()
            .into_diagnostic()
            .wrap_err("invalid tar entry size")?;
        budget.account(entry_type.is_file(), declared_size)?;
        let source_path = entry
            .path()
            .into_diagnostic()
            .wrap_err("invalid tar entry path")?;
        let Some(relative_path) = safe_stripped_path(&source_path, strip_components)? else {
            continue;
        };
        let portable_key = payload_casefold_path_key(&relative_path)
            .into_diagnostic()
            .wrap_err_with(|| {
                format!(
                    "archive entry '{}' is not portable across supported hosts",
                    relative_path.display()
                )
            })?;
        if !extracted_paths.insert(portable_key) {
            bail!(
                "archive contains a duplicate or case-folding path collision at '{}'",
                relative_path.display()
            );
        }
        ensure_no_symlink_ancestors(staging.path(), &relative_path)?;

        if entry_type.is_symlink() {
            let link = entry
                .link_name()
                .into_diagnostic()
                .wrap_err("invalid symlink target")?
                .ok_or_else(|| miette::miette!("symlink has no target"))?;
            validate_symlink_target(&relative_path, &link)?;
        } else if !(entry_type.is_file() || entry_type.is_dir()) {
            bail!(
                "unsupported tar entry type for '{}' (only files, directories, and safe symlinks are allowed)",
                relative_path.display()
            );
        }

        let destination = staging.path().join(&relative_path);
        match fs::symlink_metadata(&destination) {
            Ok(metadata)
                if entry_type.is_dir()
                    && metadata.is_dir()
                    && !metadata.file_type().is_symlink() => {}
            Ok(_) => {
                bail!(
                    "archive entry '{}' collides with an existing extracted path",
                    relative_path.display()
                );
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error)
                    .into_diagnostic()
                    .wrap_err_with(|| format!("failed to inspect '{}'", destination.display()));
            }
        }
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).into_diagnostic()?;
        }
        entry
            .unpack(&destination)
            .into_diagnostic()
            .wrap_err_with(|| format!("failed to extract '{}'", relative_path.display()))?;
    }
    normalize_extracted_permissions(staging.path())?;
    Ok(staging)
}

fn normalize_extracted_permissions(root: &Path) -> Result<()> {
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let entries = fs::read_dir(&directory)
            .into_diagnostic()
            .wrap_err_with(|| format!("failed to read extracted tree '{}'", directory.display()))?;
        for entry in entries {
            let entry = entry.into_diagnostic()?;
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path).into_diagnostic()?;
            if metadata.file_type().is_symlink() {
                continue;
            }
            if metadata.is_dir() {
                set_portable_permissions(&path, 0o755)?;
                pending.push(path);
            } else if metadata.is_file() {
                let mode = if normalized_toolchain_file_mode(&metadata) == 0o755 {
                    0o755
                } else {
                    0o644
                };
                set_portable_permissions(&path, mode)?;
            } else {
                bail!("unsupported extracted entry '{}'", path.display());
            }
        }
    }
    set_portable_permissions(root, 0o755)
}

#[cfg(unix)]
fn set_portable_permissions(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt as _;

    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .into_diagnostic()
        .wrap_err_with(|| format!("failed to normalize permissions for '{}'", path.display()))
}

#[cfg(not(unix))]
fn set_portable_permissions(path: &Path, _mode: u32) -> Result<()> {
    let mut permissions = fs::metadata(path).into_diagnostic()?.permissions();
    permissions.set_readonly(false);
    fs::set_permissions(path, permissions)
        .into_diagnostic()
        .wrap_err_with(|| format!("failed to normalize permissions for '{}'", path.display()))
}

#[derive(Default)]
struct ExtractionBudget {
    entries: u64,
    expanded_bytes: u64,
}

impl ExtractionBudget {
    fn account(&mut self, regular_file: bool, declared_size: u64) -> Result<()> {
        self.entries = self
            .entries
            .checked_add(1)
            .ok_or_else(|| miette::miette!("archive entry count overflowed"))?;
        if self.entries > MAX_ARCHIVE_ENTRIES {
            bail!("archive exceeds the {MAX_ARCHIVE_ENTRIES}-entry extraction limit");
        }
        if regular_file {
            self.expanded_bytes = self
                .expanded_bytes
                .checked_add(declared_size)
                .ok_or_else(|| miette::miette!("expanded archive byte count overflowed"))?;
            if self.expanded_bytes > MAX_EXPANDED_ARCHIVE_BYTES {
                bail!("archive exceeds the {MAX_EXPANDED_ARCHIVE_BYTES}-byte expanded-size limit");
            }
        }
        Ok(())
    }
}

/// Durably publish a fully verified staging tree without replacing anything.
///
/// # Errors
///
/// Returns an error when the destination already exists, the staging directory
/// is not beside it, the tree is unsafe, or durable publication cannot be
/// proven. A commit-state-uncertain error deliberately leaves the complete
/// destination in place for inspection.
pub fn commit_staging(staging: &TempDir, destination: &Path) -> Result<()> {
    let parent = destination
        .parent()
        .ok_or_else(|| miette::miette!("toolchain destination has no parent"))?;
    fs::create_dir_all(parent)
        .into_diagnostic()
        .wrap_err_with(|| format!("failed to create store '{}'", parent.display()))?;
    match aros_common::publish_prepared_tree_noclobber(staging.path(), destination) {
        Ok(_) => Ok(()),
        Err(error) => {
            let failure_class = publication_failure_class(&error);
            let state = publication_commit_state(failure_class);
            crate::observability::commit_state(
                Err(error).into_diagnostic().wrap_err_with(|| {
                    format!(
                        "failed to durably install toolchain at '{}' ({failure_class:?})",
                        destination.display()
                    )
                }),
                state,
                "toolchain installation publication state",
            )
        }
    }
}

/// Classify a failed prepared-tree publication without guessing from a command
/// or path. Recovery failure and post-rename durability uncertainty both
/// require inspection; all remaining publication classes prove no new final
/// installation was committed.
const fn publication_commit_state(failure_class: PublicationFailureClass) -> CommitState {
    match failure_class {
        PublicationFailureClass::CommitStateUncertain
        | PublicationFailureClass::RecoveryIncomplete => CommitState::Indeterminate,
        PublicationFailureClass::Conflict
        | PublicationFailureClass::UnsafeTarget
        | PublicationFailureClass::Unsupported
        | PublicationFailureClass::Io => CommitState::RolledBack,
    }
}

fn safe_stripped_path(path: &Path, strip_components: usize) -> Result<Option<PathBuf>> {
    let components = path.components().collect::<Vec<_>>();
    if components.iter().any(|component| {
        matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        bail!("unsafe archive path '{}'", path.display());
    }
    if components.len() <= strip_components {
        return Ok(None);
    }
    let mut relative = PathBuf::new();
    for component in components.into_iter().skip(strip_components) {
        match component {
            Component::Normal(value) => relative.push(value),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("unsafe archive path '{}'", path.display());
            }
        }
    }
    if relative.as_os_str().is_empty() {
        Ok(None)
    } else {
        Ok(Some(relative))
    }
}

fn validate_symlink_target(entry_path: &Path, target: &Path) -> Result<()> {
    if target.is_absolute() {
        bail!(
            "symlink '{}' has absolute target '{}'",
            entry_path.display(),
            target.display()
        );
    }
    let mut depth = entry_path
        .parent()
        .map_or(0, |parent| parent.components().count());
    for component in target.components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir if depth > 0 => depth -= 1,
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!(
                    "symlink '{}' escapes the toolchain root via '{}'",
                    entry_path.display(),
                    target.display()
                );
            }
        }
    }
    Ok(())
}

fn ensure_no_symlink_ancestors(root: &Path, relative: &Path) -> Result<()> {
    let mut current = root.to_path_buf();
    let component_count = relative.components().count();
    for component in relative
        .components()
        .take(component_count.saturating_sub(1))
    {
        let Component::Normal(value) = component else {
            continue;
        };
        current.push(value);
        if let Ok(metadata) = fs::symlink_metadata(&current) {
            if metadata.file_type().is_symlink() {
                bail!(
                    "archive entry '{}' traverses symlink '{}'",
                    relative.display(),
                    current.display()
                );
            }
            if !metadata.is_dir() {
                bail!(
                    "archive entry '{}' traverses non-directory '{}'",
                    relative.display(),
                    current.display()
                );
            }
        }
    }
    Ok(())
}

/// Require and normalize one SHA-256 value from configuration.
///
/// # Errors
///
/// Returns an error when the value is absent or not exactly 64 hexadecimal
/// digits.
pub fn require_sha256(value: Option<&str>, description: &str) -> Result<String> {
    let value = value
        .filter(|value| value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or_else(|| miette::miette!("{description} has no valid pinned SHA256"))?;
    Ok(value.to_ascii_lowercase())
}

/// Return whether a path names an executable regular file.
pub fn command_exists(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;

        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aros_common::{toolchain_tree_inventory, ArosToolchainManifest};
    use serde_json::Value;
    use std::io::Write;

    fn decode_base64(value: &str) -> Vec<u8> {
        fn sextet(byte: u8) -> Option<u8> {
            match byte {
                b'A'..=b'Z' => Some(byte - b'A'),
                b'a'..=b'z' => Some(byte - b'a' + 26),
                b'0'..=b'9' => Some(byte - b'0' + 52),
                b'+' => Some(62),
                b'/' => Some(63),
                _ => None,
            }
        }

        let encoded = value
            .bytes()
            .filter(|byte| !byte.is_ascii_whitespace())
            .collect::<Vec<_>>();
        let (quartets, remainder) = encoded.as_chunks::<4>();
        assert!(
            remainder.is_empty(),
            "fixture Base64 must use whole quartets"
        );
        let mut decoded = Vec::with_capacity(quartets.len() * 3);
        for quartet in quartets {
            let first = sextet(quartet[0]).expect("fixture Base64 has an invalid first sextet");
            let second = sextet(quartet[1]).expect("fixture Base64 has an invalid second sextet");
            let third = if quartet[2] == b'=' {
                0
            } else {
                sextet(quartet[2]).expect("fixture Base64 has an invalid third sextet")
            };
            let fourth = if quartet[3] == b'=' {
                0
            } else {
                sextet(quartet[3]).expect("fixture Base64 has an invalid fourth sextet")
            };
            decoded.push(first << 2 | second >> 4);
            if quartet[2] != b'=' {
                decoded.push(second << 4 | third >> 2);
            }
            if quartet[3] != b'=' {
                decoded.push(third << 6 | fourth);
            }
        }
        decoded
    }

    #[test]
    fn state_paths_must_be_absolute() {
        assert!(require_absolute_state_path("AROS_HOME", PathBuf::from(".aros")).is_err());
        assert_eq!(
            require_absolute_state_path("AROS_HOME", PathBuf::from("/var/tmp/aros")).unwrap(),
            PathBuf::from("/var/tmp/aros")
        );
    }

    #[test]
    fn rejects_archive_and_symlink_escape() {
        assert!(safe_stripped_path(Path::new("root/../escape"), 1).is_err());
        assert!(
            validate_symlink_target(Path::new("bin/clang"), Path::new("../../escape")).is_err()
        );
        assert!(validate_symlink_target(Path::new("bin/clang++"), Path::new("clang")).is_ok());
    }

    #[test]
    fn verifies_sha256() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("payload");
        fs::write(&file, b"first").unwrap();
        let digest = sha256_file(&file).unwrap();
        verify_archive(&file, &digest, Some(5)).unwrap();
        assert!(verify_archive(&file, &"0".repeat(64), Some(5)).is_err());
    }

    #[test]
    fn download_urls_are_credential_free_https_origins() {
        assert!(validate_download_url("https://example.invalid/archive.tar.xz").is_ok());
        for invalid in [
            "http://example.invalid/archive.tar.xz",
            "https://user@example.invalid/archive.tar.xz",
            "https://example.invalid/archive.tar.xz?token=secret",
            "https://example.invalid/archive.tar.xz#fragment",
            "file:///tmp/archive.tar.xz",
        ] {
            assert!(
                validate_download_url(invalid).is_err(),
                "accepted {invalid}"
            );
        }
    }

    #[test]
    fn extraction_budget_rejects_entry_and_expanded_size_bombs() {
        let mut entries = ExtractionBudget {
            entries: MAX_ARCHIVE_ENTRIES,
            expanded_bytes: 0,
        };
        assert!(entries.account(false, 0).is_err());

        let mut bytes = ExtractionBudget {
            entries: 0,
            expanded_bytes: MAX_EXPANDED_ARCHIVE_BYTES,
        };
        assert!(bytes.account(true, 1).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn staging_commit_is_durable_and_never_clobbers_an_install() {
        let store = tempfile::tempdir().unwrap();
        let destination = store.path().join("installed-toolchain");
        let staging = tempfile::Builder::new()
            .prefix(".install-")
            .tempdir_in(store.path())
            .unwrap();
        fs::write(staging.path().join("payload"), b"first").unwrap();

        commit_staging(&staging, &destination).unwrap();
        assert_eq!(fs::read(destination.join("payload")).unwrap(), b"first");

        let conflicting = tempfile::Builder::new()
            .prefix(".install-")
            .tempdir_in(store.path())
            .unwrap();
        fs::write(conflicting.path().join("payload"), b"second").unwrap();
        let error = commit_staging(&conflicting, &destination).unwrap_err();
        assert!(format!("{error:?}").contains("Conflict"));
        let diagnostic = crate::observability::report_diagnostic(
            &error,
            crate::observability::ErrorBoundary::REPOSITORY,
            aros_common::DiagnosticContext::default(),
        );
        assert_eq!(
            diagnostic.context.unwrap().commit_state,
            Some(CommitState::RolledBack)
        );
        assert_eq!(fs::read(destination.join("payload")).unwrap(), b"first");
        assert_eq!(
            fs::read(conflicting.path().join("payload")).unwrap(),
            b"second"
        );
    }

    #[test]
    fn prepared_tree_publication_states_are_conservative() {
        assert_eq!(
            publication_commit_state(PublicationFailureClass::Conflict),
            CommitState::RolledBack
        );
        assert_eq!(
            publication_commit_state(PublicationFailureClass::UnsafeTarget),
            CommitState::RolledBack
        );
        assert_eq!(
            publication_commit_state(PublicationFailureClass::Unsupported),
            CommitState::RolledBack
        );
        assert_eq!(
            publication_commit_state(PublicationFailureClass::Io),
            CommitState::RolledBack
        );
        assert_eq!(
            publication_commit_state(PublicationFailureClass::CommitStateUncertain),
            CommitState::Indeterminate
        );
        assert_eq!(
            publication_commit_state(PublicationFailureClass::RecoveryIncomplete),
            CommitState::Indeterminate
        );
    }

    #[cfg(unix)]
    #[test]
    fn command_resolution_requires_an_executable_regular_target() {
        use std::os::unix::fs::{symlink, PermissionsExt as _};

        let directory = tempfile::tempdir().unwrap();
        let tool = directory.path().join("tool");
        fs::write(&tool, b"#!/bin/sh\n").unwrap();
        assert!(!command_exists(&tool));

        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(command_exists(&tool));
        assert!(!command_exists(directory.path()));

        let link = directory.path().join("tool-link");
        symlink(&tool, &link).unwrap();
        assert!(command_exists(&link));

        let dangling = directory.path().join("dangling");
        symlink(directory.path().join("missing"), &dangling).unwrap();
        assert!(!command_exists(&dangling));
    }

    #[cfg(unix)]
    #[test]
    fn archive_verification_rejects_symlinks() {
        use std::os::unix::fs::symlink;

        let directory = tempfile::tempdir().unwrap();
        let payload = directory.path().join("payload");
        let link = directory.path().join("link");
        fs::write(&payload, b"content").unwrap();
        symlink(&payload, &link).unwrap();
        let digest = sha256_file(&payload).unwrap();
        assert!(verify_archive(&link, &digest, Some(7)).is_err());
    }

    #[test]
    fn extracts_safe_tar_into_staging() {
        let directory = tempfile::tempdir().unwrap();
        let archive_path = directory.path().join("payload.tar.xz");
        let output = File::create(&archive_path).unwrap();
        let encoder = xz2::write::XzEncoder::new(output, 6);
        let mut builder = tar::Builder::new(encoder);
        let data = b"tool";
        let mut header = tar::Header::new_gnu();
        header.set_path("root/bin/clang").unwrap();
        header.set_size(data.len() as u64);
        header.set_mode(0o4777);
        header.set_cksum();
        builder.append(&header, &data[..]).unwrap();
        let encoder = builder.into_inner().unwrap();
        encoder.finish().unwrap().flush().unwrap();

        let staging = extract_to_staging(&archive_path, directory.path(), 1).unwrap();
        assert_eq!(fs::read(staging.path().join("bin/clang")).unwrap(), data);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;

            assert_eq!(
                fs::metadata(staging.path().join("bin/clang"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o7777,
                0o755
            );
        }
    }

    #[test]
    fn consumes_the_native_producer_known_answer_archive() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../scripts/fixtures/toolchain-producer/package-v1.json"
        ))
        .unwrap();
        let archive_bytes = decode_base64(fixture["archive_base64"].as_str().unwrap());
        assert_eq!(
            archive_bytes.len(),
            fixture["archive_size"].as_u64().unwrap() as usize
        );
        let directory = tempfile::tempdir().unwrap();
        let archive = directory.path().join("legacy-native-vector.tar.xz");
        fs::write(&archive, &archive_bytes).unwrap();
        verify_archive(
            &archive,
            fixture["archive_sha256"].as_str().unwrap(),
            fixture["archive_size"].as_u64(),
        )
        .unwrap();

        let staging = extract_to_staging(&archive, directory.path(), 1).unwrap();
        let manifest = ArosToolchainManifest::load(staging.path()).unwrap();
        assert_eq!(
            serde_json::to_value(&manifest).unwrap(),
            fixture["manifest"].clone()
        );
        let (tree_sha256, entries) = toolchain_tree_inventory(staging.path()).unwrap();
        assert_eq!(tree_sha256, manifest.tree_sha256);
        assert_eq!(entries, manifest.files);
        assert_eq!(
            fs::read(staging.path().join("share/Größe/marker-ä.txt")).unwrap(),
            b"AROS tree fixture\n"
        );
    }

    #[test]
    fn extracts_utf8_payload_paths_without_relaxing_collision_checks() {
        let directory = tempfile::tempdir().unwrap();
        let archive_path = directory.path().join("utf8.tar.xz");
        let output = File::create(&archive_path).unwrap();
        let encoder = xz2::write::XzEncoder::new(output, 6);
        let mut builder = tar::Builder::new(encoder);
        let data = b"UTF-8 payload\n";
        let mut header = tar::Header::new_ustar();
        header
            .set_path("toolchain/share/Größe/marker-ä.txt")
            .unwrap();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append(&header, &data[..]).unwrap();
        let encoder = builder.into_inner().unwrap();
        encoder.finish().unwrap().flush().unwrap();

        let staging = extract_to_staging(&archive_path, directory.path(), 1).unwrap();
        assert_eq!(
            fs::read(staging.path().join("share/Größe/marker-ä.txt")).unwrap(),
            data
        );
    }

    #[test]
    fn extraction_rejects_casefolding_path_collisions() {
        let directory = tempfile::tempdir().unwrap();
        let archive_path = directory.path().join("collision.tar.xz");
        let output = File::create(&archive_path).unwrap();
        let encoder = xz2::write::XzEncoder::new(output, 6);
        let mut builder = tar::Builder::new(encoder);
        for path in ["root/bin/Tool", "root/bin/tool"] {
            let mut header = tar::Header::new_gnu();
            header.set_path(path).unwrap();
            header.set_size(1);
            header.set_mode(0o755);
            header.set_cksum();
            builder.append(&header, &b"x"[..]).unwrap();
        }
        let encoder = builder.into_inner().unwrap();
        encoder.finish().unwrap().flush().unwrap();

        assert!(extract_to_staging(&archive_path, directory.path(), 1).is_err());
    }
}
