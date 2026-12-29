//! Family-specific install layout of a native compiler candidate.
//!
//! Upstream builds a compiler for use in place: it records the install
//! directory, the build SDK and the source tree. A release package must work
//! wherever it is unpacked and must not depend on the build directory, so
//! each compiler family has a layout that the engine applies through
//! configure flags and `MetaMake` variables. The AROS source stays unchanged.

use std::path::Path;
use std::process::Command;

use crate::ContractError;
use crate::gnu_release_layout::GnuReleaseLayout;
use crate::llvm_release_layout::LlvmReleaseLayout;
use crate::package_licenses::PackageNotices;
use crate::producer_environment::ProducerEnvironment;
use crate::source_lock::{CompilerFamily, SourceLock};

/// Neutral name of the installed compiler in recorded paths.
pub const NEUTRAL_PREFIX: &str = "/aros-toolchain";

/// The release layout of one candidate.
#[derive(Debug, Clone)]
pub enum ReleaseLayout {
    /// GCC and Binutils, installed through a neutral configure prefix.
    Gnu(GnuReleaseLayout),
    /// Clang, LLD and the LLVM target libraries.
    Llvm(LlvmReleaseLayout),
}

impl ReleaseLayout {
    /// The layout for the compiler family of `lock`.
    ///
    /// # Errors
    ///
    /// Fails when a path cannot be used in make arguments or the private
    /// staging directory of a GNU build cannot be created.
    pub fn select(
        lock: &SourceLock,
        work_root: &Path,
        candidate: &Path,
    ) -> Result<Self, ContractError> {
        match lock.family() {
            CompilerFamily::Gnu => GnuReleaseLayout::create(work_root, candidate).map(Self::Gnu),
            CompilerFamily::Llvm => {
                LlvmReleaseLayout::describe(candidate, lock.version()).map(Self::Llvm)
            }
        }
    }

    /// The GNU layout, which alone has a private zstd build.
    pub const fn gnu(&self) -> Option<&GnuReleaseLayout> {
        match self {
            Self::Gnu(layout) => Some(layout),
            Self::Llvm(_) => None,
        }
    }

    /// Value for upstream's `--with-aros-toolchain-install`.
    pub fn install_dir(&self) -> &Path {
        match self {
            Self::Gnu(layout) => layout.install_dir(),
            Self::Llvm(layout) => layout.install_dir(),
        }
    }

    /// Host flags for the AROS configure, which binds them into
    /// `HOST_*FLAGS`. The candidate's own maps follow the producer's.
    pub fn apply_to_configure(&self, configure: &mut Command, producer_maps: &str) {
        let maps = match self {
            Self::Gnu(layout) => layout.all_prefix_maps(producer_maps),
            Self::Llvm(layout) => layout.all_prefix_maps(producer_maps),
        };
        configure.env("CFLAGS", &maps).env("CXXFLAGS", &maps);
    }

    /// Add the layout variables to the `crosstools` make for the configured
    /// `build` tree.
    ///
    /// # Errors
    ///
    /// Fails when the GNU build inputs cannot be prepared.
    pub fn apply_to_compiler(
        &self,
        compiler: &mut Command,
        build: &Path,
        producer_maps: &str,
    ) -> Result<(), ContractError> {
        match self {
            Self::Gnu(layout) => layout.apply_to_compiler(compiler, build, producer_maps)?,
            Self::Llvm(layout) => {
                compiler.args(layout.make_arguments(&layout.all_prefix_maps(producer_maps)));
            }
        }
        // Configure has already bound the host prefix maps in HOST_*FLAGS.
        // Importing CFLAGS/CXXFLAGS into make retains their export attribute:
        // source-owned target assignments then leak ISA flags into host tools.
        compiler.env_remove("CFLAGS").env_remove("CXXFLAGS");
        Ok(())
    }

    /// Finalize the candidate after the `crosstools` make and install its
    /// license files. Returns a command that strips host programs, if the
    /// family needs one.
    ///
    /// # Errors
    ///
    /// Fails when the candidate has an unexpected shape or a license file is
    /// missing.
    pub fn finalize(
        &self,
        build: &Path,
        environment: &ProducerEnvironment,
        notices: &PackageNotices<'_>,
    ) -> Result<Option<Command>, ContractError> {
        match self {
            Self::Gnu(layout) => layout.finalize(build, environment, notices),
            Self::Llvm(layout) => {
                layout.finalize()?;
                notices.install(layout.install_dir())?;
                // Upstream installs with `cmake --install --strip`.
                Ok(None)
            }
        }
    }
}

/// Prefix maps that turn each of `paths` into [`NEUTRAL_PREFIX`].
///
/// They must follow the producer's own maps: GCC applies the last matching
/// map, and a path may lie below another mapped root.
pub fn neutral_prefix_maps(paths: &[&Path]) -> String {
    paths
        .iter()
        .flat_map(|from| {
            let from = from.display();
            ["file", "debug", "macro"]
                .map(|kind| format!("-f{kind}-prefix-map={from}={NEUTRAL_PREFIX}"))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Paths end up unquoted in make arguments and compiler flags.
pub fn make_safe_path(path: &Path) -> bool {
    path.is_absolute()
        && path.to_str().is_some_and(|value| {
            value.bytes().all(|byte| {
                !byte.is_ascii_whitespace()
                    && !byte.is_ascii_control()
                    && !matches!(byte, b'=' | b'$' | b'"' | b'\'' | b'\\' | b'#' | b'%')
            })
        })
}
