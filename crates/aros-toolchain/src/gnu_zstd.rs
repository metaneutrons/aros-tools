//! Private static zstd for native GNU compiler candidates.
//!
//! Binutils and GCC use zstd for compressed debug sections and LTO streams.
//! Left to autodetection they link whatever shared library the host offers
//! (on macOS a Homebrew path), so the candidate would not start on another
//! machine and two hosts would build different tools. The engine therefore
//! builds the source lock's `zstd` archive as a static library in the
//! private work root, outside the candidate, and points both builds at it
//! (see [`crate::gnu_release_layout`]). Only zstd's license file enters the
//! candidate.

use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use aros_fetch::engine::cache::snapshot_verified_cache_payload;
use flate2::read::GzDecoder;
use tar::{Archive, EntryType};

use crate::metamake_fetch::SourceUseLedger;
use crate::producer_environment::ProducerEnvironment;
use crate::source_lock::SourceLock;
use crate::ContractError;

/// Source-lock component name of the private zstd archive.
pub const ZSTD_COMPONENT: &str = "zstd";
/// Installed headers of the static library.
const HEADERS: &[&str] = &["zstd.h", "zdict.h", "zstd_errors.h"];
const MAX_ENTRIES: usize = 20_000;
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 256 * 1024 * 1024;

/// Directories of the private zstd build below the work root.
#[derive(Debug, Clone)]
pub struct PrivateZstd {
    source: PathBuf,
    prefix: PathBuf,
}

impl PrivateZstd {
    /// The layout below `builddeps`, a private work-root directory.
    pub fn new(builddeps: &Path) -> Self {
        Self {
            source: builddeps.join("zstd-source"),
            prefix: builddeps.join("zstd"),
        }
    }

    /// Install prefix holding `include/` and `lib/libzstd.a`.
    pub fn prefix(&self) -> &Path {
        &self.prefix
    }

    /// zstd's license, copied into the candidate.
    pub fn license(&self) -> PathBuf {
        self.source.join("LICENSE")
    }

    /// Extract the locked zstd archive from the verified cache, record its
    /// use, and return the command that builds the static library.
    ///
    /// # Errors
    ///
    /// Fails when the lock has no single `zstd` source, the cache object is
    /// missing or changes, or the archive is unsafe.
    pub fn prepare(
        &self,
        lock: &SourceLock,
        cache_root: &Path,
        ledger: &SourceUseLedger,
        build: ZstdBuild<'_>,
        prefix_maps: &str,
    ) -> Result<Command, ContractError> {
        let mut selected = lock
            .source_components()
            .filter(|component| component.component() == ZSTD_COMPONENT);
        let (Some(component), None) = (selected.next(), selected.next()) else {
            return Err(ContractError::invalid(
                "GNU release candidates require exactly one locked zstd source",
            ));
        };
        let payload = component.payload();
        if !payload.filename().ends_with(".tar.gz") {
            return Err(ContractError::invalid(
                "locked zstd source is not a supported .tar.gz archive",
            ));
        }
        let snapshot = snapshot_verified_cache_payload(
            cache_root,
            payload.filename(),
            payload.size(),
            payload.sha256(),
        )
        .map_err(|_| {
            ContractError::source_use("locked zstd source is missing from the verified cache")
        })?;
        extract(snapshot.path(), &self.source)?;
        snapshot.revalidate().map_err(|_| {
            ContractError::source_use("locked zstd source changed during extraction")
        })?;
        ledger.record_engine_source(lock, payload.filename())?;

        let mut command = Command::new(build.make);
        build.environment.apply_to(&mut command);
        command
            .arg("-C")
            .arg(self.source.join("lib"))
            .arg("-j")
            .arg(build.jobs.to_string())
            .arg("libzstd.a")
            .arg(format!("CC={}", build.cc.display()))
            .arg(format!("CFLAGS={} -O2 -fPIC", prefix_maps.trim()));
        Ok(command)
    }

    /// Install the built library and headers into [`Self::prefix`].
    ///
    /// # Errors
    ///
    /// Fails when the static library or a header is missing, or when the
    /// prefix already exists.
    pub fn install(&self) -> Result<(), ContractError> {
        let lib = self.source.join("lib");
        fs::create_dir_all(self.prefix.join("include"))
            .and_then(|()| fs::create_dir(self.prefix.join("lib")))
            .map_err(|_| ContractError::state("cannot create the private zstd prefix"))?;
        copy_regular(&lib.join("libzstd.a"), &self.prefix.join("lib/libzstd.a"))?;
        for header in HEADERS {
            copy_regular(&lib.join(header), &self.prefix.join("include").join(header))?;
        }
        Ok(())
    }
}

/// Host inputs of the private zstd build.
#[derive(Debug, Clone, Copy)]
pub struct ZstdBuild<'a> {
    pub make: &'a Path,
    pub cc: &'a Path,
    pub jobs: u64,
    pub environment: &'a ProducerEnvironment,
}

impl<'a> ZstdBuild<'a> {
    /// Bundle the host make, C compiler, job count and environment.
    pub const fn new(
        make: &'a Path,
        cc: &'a Path,
        jobs: u64,
        environment: &'a ProducerEnvironment,
    ) -> Self {
        Self {
            make,
            cc,
            jobs,
            environment,
        }
    }
}

fn copy_regular(from: &Path, to: &Path) -> Result<(), ContractError> {
    match fs::symlink_metadata(from) {
        Ok(metadata) if metadata.file_type().is_file() => fs::copy(from, to)
            .map(|_| ())
            .map_err(|_| ContractError::state("cannot install a private zstd file")),
        _ => Err(ContractError::state(
            "private zstd build did not produce a regular file it must install",
        )),
    }
}

/// Extract `lib/` and `LICENSE` of the archive's single top directory.
///
/// Everything else (programs, tests, their symbolic links) is skipped. The
/// kept part must hold only directories and regular files.
fn extract(archive: &Path, destination: &Path) -> Result<(), ContractError> {
    if fs::symlink_metadata(destination).is_ok() {
        return Err(ContractError::state(
            "private zstd source directory already exists",
        ));
    }
    let file = fs::File::open(archive)
        .map_err(|_| ContractError::source_use("cannot read the zstd source snapshot"))?;
    let mut archive = Archive::new(GzDecoder::new(file));
    let entries = archive
        .entries()
        .map_err(|_| ContractError::source_use("zstd source is not a readable gzip tar archive"))?;
    let mut top: Option<String> = None;
    let (mut count, mut total) = (0_usize, 0_u64);
    for entry in entries {
        let mut entry =
            entry.map_err(|_| ContractError::source_use("zstd archive entry is unreadable"))?;
        count += 1;
        if count > MAX_ENTRIES {
            return Err(ContractError::source_use(
                "zstd archive has too many entries",
            ));
        }
        // `git archive` tarballs start with a PAX global header that
        // carries the commit id; it is metadata, not a file.
        if entry.header().entry_type() == EntryType::XGlobalHeader {
            continue;
        }
        let path = entry
            .path()
            .map_err(|_| ContractError::source_use("zstd archive entry has an invalid path"))?
            .into_owned();
        let Some(relative) = kept_relative(&path, &mut top)? else {
            continue;
        };
        let output = destination.join(&relative);
        match entry.header().entry_type() {
            EntryType::Directory => fs::create_dir_all(&output)
                .map_err(|_| ContractError::state("cannot create a zstd source directory"))?,
            EntryType::Regular => {
                let size = entry
                    .header()
                    .size()
                    .map_err(|_| ContractError::source_use("zstd archive entry has no size"))?;
                total = total.saturating_add(size);
                if size > MAX_FILE_BYTES || total > MAX_TOTAL_BYTES {
                    return Err(ContractError::source_use("zstd archive is too large"));
                }
                if let Some(parent) = output.parent() {
                    fs::create_dir_all(parent).map_err(|_| {
                        ContractError::state("cannot create a zstd source directory")
                    })?;
                }
                let mut target = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&output)
                    .map_err(|_| ContractError::state("cannot create a zstd source file"))?;
                let copied = io::copy(&mut entry.by_ref().take(size), &mut target)
                    .map_err(|_| ContractError::state("cannot write a zstd source file"))?;
                if copied != size {
                    return Err(ContractError::source_use("zstd archive entry is truncated"));
                }
            }
            _ => {
                return Err(ContractError::source_use(
                    "zstd library sources contain a non-regular entry",
                ));
            }
        }
    }
    if !destination.join("lib/Makefile").is_file() || !destination.join("LICENSE").is_file() {
        return Err(ContractError::source_use(
            "zstd archive lacks lib/Makefile or LICENSE",
        ));
    }
    Ok(())
}

/// The path below the single top directory if it lies in `lib/` or is
/// `LICENSE`; `None` for every other entry.
fn kept_relative(path: &Path, top: &mut Option<String>) -> Result<Option<PathBuf>, ContractError> {
    let mut components = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => components.push(
                part.to_str()
                    .ok_or_else(|| ContractError::source_use("zstd archive path is not UTF-8"))?,
            ),
            Component::CurDir => {}
            _ => return Err(ContractError::source_use("zstd archive path is unsafe")),
        }
    }
    let Some((first, rest)) = components.split_first() else {
        return Ok(None);
    };
    match top {
        Some(name) if name != first => {
            return Err(ContractError::source_use(
                "zstd archive has more than one top directory",
            ));
        }
        Some(_) => {}
        None => *top = Some((*first).to_owned()),
    }
    let kept = matches!(rest, ["LICENSE"]) || rest.first() == Some(&"lib");
    Ok(kept.then(|| rest.iter().collect()))
}

#[cfg(test)]
#[path = "gnu_zstd_tests.rs"]
mod tests;
