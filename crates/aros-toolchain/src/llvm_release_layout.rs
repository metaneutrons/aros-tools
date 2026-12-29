//! Relocatable install layout for native LLVM compiler candidates.
//!
//! Upstream's `tools/crosstools/llvm` records the build's `AROS/Developer`
//! tree as Clang's default sysroot, installs programs through an absolute
//! `CMAKE_INSTALL_BINDIR`, and compiles the target libraries with the source
//! path in every `__FILE__`. The package gate (AX0601) rejects such paths,
//! and they make two otherwise equal builds differ.
//!
//! The engine passes `MetaMake` variables on the `crosstools` command line,
//! which override the recipe's own assignments:
//!
//! - `LLVM_BIN_DIR` is relative, so the installed CMake package finds the
//!   tools relative to its own location.
//! - `LLVM_TARGETS` is the last upstream option that concerns the options
//!   below. It carries them behind the target list, because replacing
//!   `LLVM_CMAKEOPTIONS` itself would drop upstream's option set. Clang gets
//!   no default sysroot and a resource directory with the full version, where
//!   upstream installs compiler-rt. zlib and libedit are off: `CMake` would
//!   otherwise link the libraries of the build host.
//! - The target flags carry the producer prefix maps. Upstream's 32-bit
//!   compiler-rt has its own fixed flags; `LLVM_CRT_TARGET32` is its last
//!   option and carries the mapped flags.
//! - Compiler-rt and the C++ runtimes configure for the system `Generic`.
//!   Upstream leaves the runtimes on the build host's system, which would let
//!   `CMake` add that system's settings to AROS libraries.
//!
//! After the build, [`LlvmReleaseLayout::finalize`] removes the copy of the
//! builtins that upstream keeps for Clang's default resource directory, and
//! the build path of `llvm-lit` in `LLVMConfig.cmake`. The CMake package
//! stays: upstream's `make sdk` builds compiler-rt against it.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::ContractError;
use crate::release_layout::{make_safe_path, neutral_prefix_maps};

/// First LLVM version whose target libraries upstream builds through
/// LLVM's `runtimes` directory, with the options given here.
const FIRST_UMBRELLA_VERSION: u64 = 23;
const CMAKE_CONFIG: &str = "lib/cmake/llvm/LLVMConfig.cmake";
const LIT_SETTING: &str = "set(LLVM_DEFAULT_EXTERNAL_LIT ";
const MAX_CMAKE_CONFIG_BYTES: u64 = 1024 * 1024;

/// The relocatable layout of one LLVM candidate.
#[derive(Debug, Clone)]
pub struct LlvmReleaseLayout {
    candidate: PathBuf,
    version: String,
    major: u64,
}

impl LlvmReleaseLayout {
    /// The layout of LLVM `version` installed in `candidate`.
    ///
    /// # Errors
    ///
    /// Rejects a relative or make-unsafe path and a version without a number.
    pub fn describe(candidate: &Path, version: &str) -> Result<Self, ContractError> {
        if !make_safe_path(candidate) {
            return Err(ContractError::invalid(
                "LLVM release candidate prefix is not an absolute path usable in make arguments",
            ));
        }
        let major = version
            .split('.')
            .next()
            .and_then(|major| major.parse().ok())
            .ok_or_else(|| ContractError::invalid("LLVM version has no major number"))?;
        Ok(Self {
            candidate: candidate.to_owned(),
            version: version.to_owned(),
            major,
        })
    }

    /// Value for upstream's `--with-aros-toolchain-install`.
    pub fn install_dir(&self) -> &Path {
        &self.candidate
    }

    /// The producer's prefix maps, followed by the candidate's.
    pub fn all_prefix_maps(&self, producer_maps: &str) -> String {
        format!(
            "{} {}",
            producer_maps.trim(),
            neutral_prefix_maps(&[&self.candidate])
        )
    }

    /// `MetaMake` variables for upstream's `crosstools` target. `maps` is the
    /// complete prefix map sequence. Make expands the referenced variables
    /// where the recipe uses the overridden name.
    pub fn make_arguments(&self, maps: &str) -> Vec<String> {
        // Upstream copies `llvm-as` from the build tree. With the install run
        // path it does not record that tree. macOS uses `@loader_path`.
        let run_path = if cfg!(target_os = "macos") {
            ""
        } else {
            " -DCMAKE_BUILD_WITH_INSTALL_RPATH=ON"
        };
        let flags32 = format!("--target=$(AROS_TARGET_CPU32)-unknown-aros -B$(AROS_LIB32) {maps}");
        let mut arguments = vec![
            "LLVM_BIN_DIR=bin".to_owned(),
            format!(
                "LLVM_TARGETS=$(LLVM_TARGET_CPU) -DDEFAULT_SYSROOT= \
                 -DCLANG_RESOURCE_DIR=../lib/clang/$(LLVM_VERSION) \
                 -DLLVM_ENABLE_ZLIB=OFF -DLLVM_ENABLE_LIBEDIT=OFF \
                 -DLLVM_APPEND_VC_REV=OFF{run_path}"
            ),
            format!(
                "LLVM_TARGET_FLAGS=--target=$(AROS_TARGET_CPU)-unknown-aros $(ISA_FLAGS) {maps}"
            ),
            format!(
                "LLVM_CRT_TARGET32=$(AROS_TARGET_CPU32) \
                 -DCMAKE_C_FLAGS=\"{flags32}\" -DCMAKE_CXX_FLAGS=\"{flags32}\""
            ),
        ];
        if self.major >= FIRST_UMBRELLA_VERSION {
            // UNIX is what the runtimes test for a system with POSIX threads.
            // Compiler-rt gets the same variable and would add its JIT
            // runtime (ORC), which needs builtins that do not exist yet.
            arguments.push(
                "LLVM_CONFIG_OPT=-DLLVM_CMAKE_DIR=$(CROSSTOOLSDIR)/lib/cmake/llvm -Wno-dev \
                 -DLLVM_OMIT_EXPORTS_FROM_CONFIG=ON -DCMAKE_SYSTEM_NAME=Generic -DUNIX=ON \
                 -DCOMPILER_RT_BUILD_ORC=OFF"
                    .to_owned(),
            );
        }
        arguments
    }

    /// Remove the duplicate builtins and the recorded `llvm-lit` path.
    ///
    /// # Errors
    ///
    /// Fails when the duplicate directory holds anything but copies of the
    /// builtins, or a file cannot be read or changed.
    pub fn finalize(&self) -> Result<(), ContractError> {
        self.remove_builtins_copy()?;
        neutralize_cmake_config(&self.candidate.join(CMAKE_CONFIG))
    }

    /// Clang searches the full-version directory. Two copies would leave it
    /// open which one a consumer means.
    fn remove_builtins_copy(&self) -> Result<(), ContractError> {
        let clang = self.candidate.join("lib/clang");
        let copy = clang.join(self.major.to_string());
        let original = clang.join(&self.version);
        if copy == original || fs::symlink_metadata(&copy).is_err() {
            return Ok(());
        }
        // Clang's headers in the copy would mean that the resource directory
        // was not applied.
        require_only(&copy, "lib")?;
        require_only(&copy.join("lib"), "aros")?;
        for path in entries(&copy.join("lib/aros"))? {
            let name = path.file_name().unwrap_or_default();
            let same = fs::symlink_metadata(&path)
                .is_ok_and(|metadata| metadata.file_type().is_file())
                && read(&path)? == read(&original.join("lib/aros").join(name))?;
            if !same {
                return Err(ContractError::collector(
                    "LLVM's default resource directory differs from the versioned one",
                ));
            }
        }
        fs::remove_dir_all(&copy)
            .map_err(|_| ContractError::collector("cannot remove the duplicate LLVM builtins"))
    }
}

fn require_only(directory: &Path, name: &str) -> Result<(), ContractError> {
    if entries(directory)? == [directory.join(name)] {
        Ok(())
    } else {
        Err(ContractError::collector(
            "LLVM's default resource directory holds more than the builtins",
        ))
    }
}

fn entries(directory: &Path) -> Result<Vec<PathBuf>, ContractError> {
    let unreadable = || ContractError::collector("cannot read an LLVM resource directory");
    if !fs::symlink_metadata(directory).is_ok_and(|metadata| metadata.file_type().is_dir()) {
        return Err(unreadable());
    }
    fs::read_dir(directory)
        .map_err(|_| unreadable())?
        .map(|entry| entry.map(|entry| entry.path()).map_err(|_| unreadable()))
        .collect()
}

fn read(path: &Path) -> Result<Vec<u8>, ContractError> {
    fs::read(path).map_err(|_| ContractError::collector("cannot read an LLVM builtins library"))
}

/// `LLVMConfig.cmake` names `llvm-lit` in the build tree, which no package
/// contains. LLVM's own modules treat an empty value as "not available".
fn neutralize_cmake_config(path: &Path) -> Result<(), ContractError> {
    match fs::symlink_metadata(path) {
        Ok(metadata)
            if metadata.file_type().is_file() && metadata.len() <= MAX_CMAKE_CONFIG_BYTES => {}
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        _ => {
            return Err(ContractError::collector(
                "LLVMConfig.cmake is not a regular file of the expected size",
            ));
        }
    }
    let content = fs::read_to_string(path)
        .map_err(|_| ContractError::collector("cannot read LLVMConfig.cmake"))?;
    let rewritten = content
        .split_inclusive('\n')
        .map(|line| {
            if line.starts_with(LIT_SETTING) {
                "set(LLVM_DEFAULT_EXTERNAL_LIT \"\")\n"
            } else {
                line
            }
        })
        .collect::<String>();
    if rewritten == content {
        return Ok(());
    }
    fs::write(path, rewritten)
        .map_err(|_| ContractError::collector("cannot rewrite LLVMConfig.cmake"))
}

#[cfg(test)]
#[path = "llvm_release_layout_tests.rs"]
mod tests;
