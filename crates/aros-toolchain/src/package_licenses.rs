//! License texts and change notices inside a compiler package.
//!
//! A GNU package holds programs and target libraries built from GCC and
//! Binutils, host libraries that GCC links statically (GMP, MPFR, MPC, ISL
//! and the private zstd). An LLVM package holds programs and target libraries
//! built from the LLVM monorepo. Both hold the `aros-collect` program of this
//! repository.
//! The engine puts their license files below `share/licenses/<component>/`.
//! They come from the archives the source lock names, never from a copy kept
//! here, so they always belong to the exact version that was built.
//!
//! `share/licenses/MODIFIED-SOURCES.md` lists the changes applied to those
//! sources: the patches the source lock declares, with the AROS commit that
//! carries them and its date, and the producer's source overlays.
//!
//! `share/licenses/aros-tools/` holds this repository's license and the
//! notices of the Rust crates in `aros-collect`; see
//! [`crate::collector_notices`]. `share/licenses/rust-library/` holds the
//! notices of the Rust standard library the program is linked with; see
//! [`crate::rust_library_notices`].
//!
//! Every value is taken from the source lock, the recipe, the overlay and
//! the archives, so two hosts write the same bytes.

use std::fmt::Write as _;
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path};
use std::time::Instant;

use aros_common::CancellationToken;
use aros_fetch::engine::cache::snapshot_verified_cache_payload;
use bzip2::read::MultiBzDecoder;
use flate2::read::MultiGzDecoder;
use tar::Archive;
use xz2::read::XzDecoder;

use crate::collector_notices::collector_notices;
use crate::package::rfc3339;
use crate::rust_library_notices::rust_library_notices;
use crate::source_lock::{SourceComponent, SourceLock, SourcePurpose};
use crate::source_overlay::SourceOverlay;
use crate::{ContractError, Recipe, inspection};

/// License directory below the candidate prefix.
const LICENSES: &str = "share/licenses";
const CHANGE_NOTICE: &str = "MODIFIED-SOURCES.md";
/// License directory of this repository's own `aros-collect`.
const TOOLS_COMPONENT: &str = "aros-tools";
const CRATE_NOTICES: &str = "RUST-CRATES.txt";
/// License directory of the Rust standard library inside `aros-collect`.
const RUST_LIBRARY: &str = "rust-library";
const MAX_LICENSE_BYTES: u64 = 1024 * 1024;
const MAX_ENTRIES: usize = 1_000_000;

/// Source-lock components whose code enters the package, with the license
/// files each archive must provide below its top directory.
///
/// GCC links its bundled zlib and libcody into the compilers, and installs
/// the parallel algorithms (pstl) with the C++ headers. LLVM keeps the terms
/// of some foreign code only at the top of the source file itself.
const PACKAGED_SOURCES: &[(&str, &[&str])] = &[
    (
        "gcc",
        &[
            "COPYING",
            "COPYING.LIB",
            "COPYING.RUNTIME",
            "COPYING3",
            "COPYING3.LIB",
            "libcody/LICENSE",
            "libstdc++-v3/include/pstl/LICENSE.txt",
            "zlib/LICENSE",
        ],
    ),
    (
        "binutils",
        &[
            "COPYING",
            "COPYING.LIB",
            "COPYING3",
            "COPYING3.LIB",
            "zlib/LICENSE",
        ],
    ),
    (
        "gmp",
        &["COPYING", "COPYING.LESSERv3", "COPYINGv2", "COPYINGv3"],
    ),
    ("mpfr", &["COPYING", "COPYING.LESSER"]),
    ("mpc", &["COPYING.LESSER"]),
    ("isl", &["LICENSE"]),
    (crate::gnu_zstd::ZSTD_COMPONENT, &["LICENSE"]),
    (
        "llvm-project",
        &[
            "LICENSE.TXT",
            "clang/LICENSE.TXT",
            "compiler-rt/LICENSE.TXT",
            "libcxx/LICENSE.TXT",
            "libcxxabi/LICENSE.TXT",
            "libunwind/LICENSE.TXT",
            "lld/LICENSE.TXT",
            "llvm/LICENSE.TXT",
            "llvm/include/llvm/Support/LICENSE.TXT",
            "llvm/lib/Support/BLAKE3/LICENSE",
            "llvm/lib/Support/COPYRIGHT.regex",
            "llvm/lib/Support/ConvertUTF.cpp",
            "llvm/lib/Support/xxhash.cpp",
        ],
    ),
];

/// The inputs of one build that its license files and notices come from.
#[derive(Debug, Clone, Copy)]
pub struct PackageNotices<'a> {
    pub lock: &'a SourceLock,
    pub recipe: &'a Recipe,
    /// Raw source overlay document, if the producer applied one.
    pub overlay: Option<&'a [u8]>,
    pub cache_root: &'a Path,
    /// AROS checkout that holds the recipe's source commit.
    pub source_checkout: &'a Path,
    /// Root of the aros-tools source snapshot.
    pub tools_root: &'a Path,
    /// Verified vendor tree `aros-collect` is built from.
    pub vendor: &'a Path,
    /// Sysroot of the `rustc` that builds `aros-collect`.
    pub rust_sysroot: &'a Path,
    pub deadline: Instant,
    pub cancellation: &'a CancellationToken,
}

impl PackageNotices<'_> {
    /// Write every license file and the change notice into `candidate`.
    ///
    /// # Errors
    ///
    /// Fails when a packaged source has no license rule, an archive lacks an
    /// expected license file, or an input cannot be read.
    pub fn install(&self, candidate: &Path) -> Result<(), ContractError> {
        let licenses = candidate.join(LICENSES);
        let packaged = packaged_sources(self.lock)?;
        for (source, files) in &packaged {
            install_from_archive(*source, files, self.cache_root, &licenses)?;
        }
        let own = fs::read(self.tools_root.join("LICENSE"))
            .map_err(|_| ContractError::collector("aros-tools has no readable LICENSE file"))?;
        let tools = licenses.join(TOOLS_COMPONENT);
        write_file(&tools.join("LICENSE"), &own)?;
        let crates = collector_notices(&self.tools_root.join("Cargo.lock"), self.vendor)?;
        write_file(&tools.join(CRATE_NOTICES), crates.as_bytes())?;
        for (name, content) in rust_library_notices(self.rust_sysroot)? {
            write_file(&licenses.join(RUST_LIBRARY).join(name), &content)?;
        }

        let overlay = self.overlay.map(SourceOverlay::parse).transpose()?;
        let sources = packaged.iter().map(|(source, _)| *source);
        let notice = change_notice(sources, self.recipe, &self.source_date()?, overlay.as_ref())?;
        write_file(&licenses.join(CHANGE_NOTICE), notice.as_bytes())
    }

    /// Commit date (UTC) of the AROS source commit.
    fn source_date(&self) -> Result<String, ContractError> {
        let seconds = inspection::git(
            self.source_checkout,
            &[
                "show",
                "-s",
                "--format=%ct",
                self.recipe.source().0.as_str(),
            ],
            &[],
            4096,
            self.deadline,
            self.cancellation,
        )?;
        let seconds = std::str::from_utf8(&seconds)
            .ok()
            .and_then(|text| text.trim().parse().ok())
            .ok_or_else(|| ContractError::identity("AROS commit has no valid commit time"))?;
        let mut date = rfc3339(seconds)?;
        date.truncate("YYYY-MM-DD".len());
        Ok(date)
    }
}

type Packaged<'a> = (SourceComponent<'a>, &'static [&'static str]);

/// The lock's sources that enter the package, in lock order.
fn packaged_sources(lock: &SourceLock) -> Result<Vec<Packaged<'_>>, ContractError> {
    let mut packaged = Vec::new();
    for source in lock.source_components() {
        let rule = PACKAGED_SOURCES
            .iter()
            .find(|(component, _)| *component == source.component());
        match rule {
            Some((_, files)) => packaged.push((source, *files)),
            None if source.purpose() == SourcePurpose::ToolchainComponent => {
                return Err(ContractError::collector(format!(
                    "no license files are declared for toolchain component `{}`",
                    source.component()
                )));
            }
            None => {}
        }
    }
    Ok(packaged)
}

/// Copy `expected` from the locked archive to `<licenses>/<component>/`.
fn install_from_archive(
    source: SourceComponent<'_>,
    expected: &[&str],
    cache_root: &Path,
    licenses: &Path,
) -> Result<(), ContractError> {
    let component = source.component();
    let payload = source.payload();
    let unreadable =
        || ContractError::source_use(format!("cannot read the locked {component} archive"));
    let snapshot = snapshot_verified_cache_payload(
        cache_root,
        payload.filename(),
        payload.size(),
        payload.sha256(),
    )
    .map_err(|_| {
        ContractError::source_use(format!(
            "locked {component} source is missing from the verified cache"
        ))
    })?;
    let file = fs::File::open(snapshot.path()).map_err(|_| unreadable())?;
    let mut archive = Archive::new(decoder(payload.filename(), file)?);
    let mut missing = expected.to_vec();
    for (count, entry) in archive.entries().map_err(|_| unreadable())?.enumerate() {
        // The files are few and early exit saves decompressing the rest.
        if missing.is_empty() {
            break;
        }
        if count >= MAX_ENTRIES {
            return Err(unreadable());
        }
        let mut entry = entry.map_err(|_| unreadable())?;
        let relative = {
            let path = entry.path().map_err(|_| unreadable())?;
            below_top_directory(&path)
        };
        let Some(position) = relative
            .as_deref()
            .and_then(|relative| missing.iter().position(|name| *name == relative))
        else {
            continue;
        };
        if !entry.header().entry_type().is_file() || entry.size() > MAX_LICENSE_BYTES {
            return Err(ContractError::source_use(format!(
                "license file `{}` in the locked {component} archive is not a regular text file",
                missing[position]
            )));
        }
        let mut content = Vec::new();
        entry.read_to_end(&mut content).map_err(|_| unreadable())?;
        write_file(
            &licenses.join(component).join(missing.remove(position)),
            &content,
        )?;
    }
    if missing.is_empty() {
        Ok(())
    } else {
        Err(ContractError::source_use(format!(
            "locked {component} archive lacks the expected license files: {}",
            missing.join(", ")
        )))
    }
}

fn decoder(filename: &str, file: fs::File) -> Result<Box<dyn Read>, ContractError> {
    if filename.ends_with(".tar.gz") {
        Ok(Box::new(MultiGzDecoder::new(file)))
    } else if filename.ends_with(".tar.xz") {
        Ok(Box::new(XzDecoder::new_multi_decoder(file)))
    } else if filename.ends_with(".tar.bz2") {
        Ok(Box::new(MultiBzDecoder::new(file)))
    } else {
        Err(ContractError::source_use(format!(
            "cannot read license files from `{filename}`: unsupported archive format"
        )))
    }
}

/// `path` without its first directory, or `None` for anything unusual.
fn below_top_directory(path: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_str()?),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (parts.len() > 1).then(|| parts[1..].join("/"))
}

fn write_file(path: &Path, content: &[u8]) -> Result<(), ContractError> {
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(path, content))
        .and_then(|()| fs::set_permissions(path, fs::Permissions::from_mode(0o644)))
        .map_err(|_| ContractError::collector("cannot write a license file into the candidate"))
}

/// The text of `MODIFIED-SOURCES.md`.
fn change_notice<'a>(
    sources: impl Iterator<Item = SourceComponent<'a>>,
    recipe: &Recipe,
    source_date: &str,
    overlay: Option<&SourceOverlay>,
) -> Result<String, ContractError> {
    let mut changed = String::new();
    let mut unchanged = Vec::new();
    for source in sources {
        let name = format!("{} {}", source.component(), source.version());
        if source.patches().is_empty() {
            unchanged.push(name);
            continue;
        }
        for path in source.patches() {
            let patch = recipe
                .patches()
                .iter()
                .find(|patch| patch.path() == path)
                .ok_or_else(|| ContractError::identity("recipe lacks a source-lock patch"))?;
            let _ = write!(
                changed,
                "- {name} (`{}`)\n  - patch: `{path}`\n  - SHA-256 of the patch: `{}`\n",
                source.payload().filename(),
                patch.sha256()
            );
        }
    }
    let mut notice = format!(
        "# Modified sources\n\n\
         The programs and libraries in this package were built from the source\n\
         archives below. The license files are in the directories next to this file.\n\n\
         ## Sources changed by AROS\n\n\
         The patches are files in the AROS source tree at commit\n\
         `{}`, dated {source_date} (UTC).\n\n",
        recipe.source().0.as_str()
    );
    notice.push_str(if changed.is_empty() {
        "None.\n"
    } else {
        &changed
    });
    notice.push_str("\n## Sources used without a patch\n\n");
    if unchanged.is_empty() {
        notice.push_str("None.\n");
    }
    for name in unchanged {
        let _ = writeln!(notice, "- {name}");
    }
    if let Some(overlay) = overlay {
        let _ = write!(
            notice,
            "\n## Changes to the AROS build files\n\n\
             The AROS source tree was changed before the build. The patches are files\n\
             in the producer repository at commit\n`{}`.\n\n",
            recipe.producer().0.as_str()
        );
        for entry in &overlay.0.entries {
            let _ = write!(
                notice,
                "- {}\n  - patch: `{}`\n  - SHA-256 of the patch: `{}`\n  - origin: commit `{}` in {}\n",
                entry.id,
                entry.patch,
                entry.patch_sha256,
                entry.origin.commit.as_str(),
                entry.origin.repository
            );
            for file in &entry.files {
                let _ = writeln!(notice, "  - changed file: `{}`", file.path);
            }
        }
    }
    Ok(notice)
}

#[cfg(test)]
#[path = "package_licenses_tests.rs"]
mod tests;
