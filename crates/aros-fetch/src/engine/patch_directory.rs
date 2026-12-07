//! Resolve the directory a declared patch is applied in.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::contract::PatchSpec;

/// Return the patch's subdirectory below `destination`, or `destination`
/// itself when no subdirectory is declared.
///
/// Upstream `fetch.sh` runs `cd "${subdir:-.}" 2> /dev/null` and applies the
/// patch in the destination when that subdirectory does not exist. AROS
/// relies on this (zlib declares `zlib` below a destination that already is
/// the zlib tree), so a missing subdirectory falls back the same way. Any
/// other state of the path is left to the caller's checks.
pub(super) fn resolve(patch: &PatchSpec, destination: &Path) -> PathBuf {
    let Some(subdirectory) = patch.subdirectory.as_deref() else {
        return destination.to_path_buf();
    };
    let directory = destination.join(subdirectory);
    if matches!(fs::symlink_metadata(&directory), Err(error) if error.kind() == io::ErrorKind::NotFound)
    {
        aros_common::outputln!(
            "Patch `{}`: subdirectory '{}' does not exist; applying in the destination like fetch.sh",
            patch.name,
            directory.display()
        );
        return destination.to_path_buf();
    }
    directory
}
