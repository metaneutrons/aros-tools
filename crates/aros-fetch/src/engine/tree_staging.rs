//! Assemble the next state of a destination in a private staging directory.

use std::fs;
use std::path::Path;

use tempfile::TempDir;

use super::diagnostics::{extraction_failure, publication_failure};
use super::{remove_path, validate_link_target};
use crate::FetchResult;

pub(super) fn copy_tree_contents(source: &Path, destination: &Path, name: &str) -> FetchResult<()> {
    fn copy_directory(
        root: &Path,
        source: &Path,
        destination: &Path,
        name: &str,
    ) -> FetchResult<()> {
        for entry in fs::read_dir(source).map_err(|error| {
            publication_failure(
                name,
                format!(
                    "cannot read existing destination '{}': {error}",
                    source.display()
                ),
            )
        })? {
            let entry = entry.map_err(|error| {
                publication_failure(name, format!("cannot inspect destination entry: {error}"))
            })?;
            let source_path = entry.path();
            let destination_path = destination.join(entry.file_name());
            let metadata = fs::symlink_metadata(&source_path).map_err(|error| {
                publication_failure(
                    name,
                    format!("cannot inspect '{}': {error}", source_path.display()),
                )
            })?;
            if metadata.file_type().is_symlink() {
                let target = fs::read_link(&source_path).map_err(|error| {
                    publication_failure(
                        name,
                        format!("cannot read link '{}': {error}", source_path.display()),
                    )
                })?;
                let relative = source_path.strip_prefix(root).map_err(|_| {
                    publication_failure(name, "destination copy escaped its source root")
                })?;
                validate_link_target(relative, &target, name)?;
                #[cfg(unix)]
                std::os::unix::fs::symlink(&target, &destination_path).map_err(|error| {
                    publication_failure(
                        name,
                        format!(
                            "cannot stage link '{}': {error}",
                            destination_path.display()
                        ),
                    )
                })?;
                #[cfg(not(unix))]
                return Err(publication_failure(
                    name,
                    "safe symbolic-link staging is unsupported on this host",
                ));
            } else if metadata.is_dir() {
                fs::create_dir(&destination_path).map_err(|error| {
                    publication_failure(
                        name,
                        format!(
                            "cannot stage directory '{}': {error}",
                            destination_path.display()
                        ),
                    )
                })?;
                copy_directory(root, &source_path, &destination_path, name)?;
                fs::set_permissions(&destination_path, metadata.permissions()).map_err(
                    |error| {
                        publication_failure(
                            name,
                            format!("cannot preserve '{}': {error}", destination_path.display()),
                        )
                    },
                )?;
            } else if metadata.is_file() {
                fs::copy(&source_path, &destination_path).map_err(|error| {
                    publication_failure(
                        name,
                        format!("cannot stage file '{}': {error}", source_path.display()),
                    )
                })?;
                fs::set_permissions(&destination_path, metadata.permissions()).map_err(
                    |error| {
                        publication_failure(
                            name,
                            format!("cannot preserve '{}': {error}", destination_path.display()),
                        )
                    },
                )?;
            } else {
                return Err(publication_failure(
                    name,
                    format!(
                        "existing destination entry '{}' is not a regular file, directory, or symbolic link",
                        source_path.display()
                    ),
                ));
            }
        }
        Ok(())
    }

    copy_directory(source, source, destination, name)
}

pub(super) fn merge_staged_archive(
    extraction: &TempDir,
    destination: &Path,
    force: bool,
    name: &str,
) -> FetchResult<()> {
    let entries = fs::read_dir(extraction.path()).map_err(|error| {
        extraction_failure(name, format!("cannot inspect staged archive: {error}"))
    })?;
    for entry in entries {
        let entry = entry.map_err(|error| {
            extraction_failure(name, format!("cannot inspect staged entry: {error}"))
        })?;
        let target = destination.join(entry.file_name());
        if fs::symlink_metadata(&target).is_ok() {
            if !force {
                return Err(extraction_failure(
                    name,
                    format!(
                        "refusing to replace existing destination '{}'; remove the stale tree or use --force explicitly",
                        target.display()
                    ),
                ));
            }
            remove_path(&target).map_err(|error| {
                publication_failure(
                    name,
                    format!(
                        "cannot replace staged destination '{}': {error}",
                        target.display()
                    ),
                )
            })?;
        }
        fs::rename(entry.path(), &target).map_err(|error| {
            publication_failure(
                name,
                format!(
                    "cannot assemble staged destination '{}': {error}",
                    target.display()
                ),
            )
        })?;
    }
    Ok(())
}
