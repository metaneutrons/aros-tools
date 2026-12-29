//! Closed target-side LLVM MCJIT capabilities, distinct from host cross tools.
//!
//! No Make shell predicate or wildcard patch command is executed. The audited
//! release layout uses the ordinary fetch engine and local AROS patch tracking.

use super::profile::LlvmAbi;
use super::require_file_fingerprint;
use crate::{
    ast::ExternalCMakeDecl, fetch::FetchDecl, fingerprints::fingerprint, parser::TargetContext,
};
use std::path::{Path, PathBuf};

pub(crate) const OWNER: &str = "workbench-libs-llvm";
pub(crate) const DIRECTORY: &str = "workbench/libs/llvm";
pub(crate) const LLVM_VERSION: &str = "23.1.0";
pub(crate) const LLVM23_PREFIX: &str = "${AROS_BUILD_DIR}/gen/external-install/llvm23";

/// The recipe's `llvm-host-tblgen` options that matter for `llvm-tblgen` alone.
const HOST_TOOL_OPTIONS: [&str; 14] = [
    "-DCMAKE_POLICY_VERSION_MINIMUM=3.5",
    "-DCMAKE_BUILD_TYPE=Release",
    "-DLLVM_TARGETS_TO_BUILD=",
    "-DLLVM_ENABLE_PROJECTS=",
    "-DLLVM_ENABLE_RUNTIMES=",
    "-DLLVM_ENABLE_ASSERTIONS=OFF",
    "-DLLVM_ENABLE_BINDINGS=OFF",
    "-DLLVM_INCLUDE_DOCS=OFF",
    "-DLLVM_INCLUDE_TESTS=OFF",
    "-DLLVM_INCLUDE_EXAMPLES=OFF",
    "-DLLVM_INCLUDE_BENCHMARKS=OFF",
    "-DLLVM_ENABLE_LIBXML2=OFF",
    "-DLLVM_ENABLE_ZLIB=OFF",
    "-DLLVM_ENABLE_ZSTD=OFF",
];

impl TargetContext {
    /// Without a requested version the target libraries use the supported
    /// release. Every recipe that builds against them has to see the same one.
    pub fn select_default_llvm_version(&mut self) {
        if self.toolchain.as_deref() == Some("llvm")
            && self.target_llvm_ver.as_deref().is_none_or(str::is_empty)
        {
            self.target_llvm_ver = Some(LLVM_VERSION.to_owned());
        }
    }
}

pub(crate) fn require_supported_version(target: &TargetContext) -> Result<(), String> {
    match target.target_llvm_ver.as_deref() {
        None | Some("" | LLVM_VERSION) => Ok(()),
        Some(version) => Err(format!(
            "unsupported TARGET_LLVM_VER={version}; target libraries require LLVM {LLVM_VERSION}"
        )),
    }
}

pub(super) fn check_version_config(root: &Path) -> Result<(), String> {
    require_file_fingerprint(
        root,
        "workbench/libs/llvm/llvm-version.cfg",
        fingerprint("llvm-version-config")?,
        "LLVM target version selection",
    )
}

pub(crate) fn admit(
    root: &Path,
    relative: &Path,
    target: Option<&TargetContext>,
) -> Result<Option<(FetchDecl, ExternalCMakeDecl)>, String> {
    if relative != Path::new(DIRECTORY) {
        return Ok(None);
    }
    let Some(target) = target else {
        return Ok(None);
    };

    let Some(abi) = LlvmAbi::selected(target) else {
        return Ok(None);
    };
    let (backend, manifest) = match abi {
        LlvmAbi::Pc => ("X86", include_str!("../../llvm23-x86-static.components")),
        LlvmAbi::ArmHard => ("ARM", include_str!("../../llvm23-arm-static.components")),
        LlvmAbi::Aarch64 => (
            "AArch64",
            include_str!("../../llvm23-aarch64-static.components"),
        ),
        LlvmAbi::Riscv64 => return Ok(None),
    };
    let triple = format!("{}-unknown-aros", abi.cpu());
    let prefix = LLVM23_PREFIX;
    require_file_fingerprint(
        root,
        "workbench/libs/llvm/mmakefile.src",
        fingerprint("llvm-target-recipe")?,
        "LLVM 23 static target MCJIT",
    )?;
    check_version_config(root)?;
    let archive = format!("llvm-project-{LLVM_VERSION}.src");
    let patch_name = format!("llvm-{LLVM_VERSION}.src-aros.diff");
    let patch = format!("tools/crosstools/llvm/{patch_name}");
    let fetch = FetchDecl {
        name: "workbench-libs-llvm-project-fetch".to_owned(),
        archive: archive.clone(),
        suffixes: "tar.xz".to_owned(),
        origins: format!(
            "https://github.com/llvm/llvm-project/releases/download/llvmorg-{LLVM_VERSION}"
        ),
        checksums: format!(
            "{archive}.tar.xz=sha256:ab1f0e3ec52448c33e8782eaf0422504b87c7b016b22514653ee0d8fcee479ff"
        ),
        normalization: String::new(),
        normalized_size: String::new(),
        location: "${AROS_PORTS_SOURCE_DIR}".to_owned(),
        destination: "${AROS_PORTS_DIR}/llvm/llvm-project".to_owned(),
        base: String::new(),
        patch_origins: "${AROS_SOURCE_DIR}/tools/crosstools/llvm".to_owned(),
        patches: format!("{patch_name}:{archive}/llvm:-p2"),
        dir: DIRECTORY.to_owned(),
    };
    let metadata = std::fs::symlink_metadata(root.join(&patch))
        .map_err(|error| format!("missing LLVM target patch: {error}"))?;
    if !metadata.file_type().is_file() {
        return Err("LLVM target patch must be a regular source file".to_owned());
    }
    require_file_fingerprint(
        root,
        &patch,
        fingerprint("llvm-target-patch")?,
        "LLVM target patch",
    )?;
    let components = manifest
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut unique = std::collections::HashSet::new();
    if components.is_empty()
        || ["LLVMMCJIT", "LLVMPasses", "LLVMHipStdPar", "LLVMIRPrinter"]
            .iter()
            .any(|required| !components.iter().any(|name| name == required))
        || components.iter().any(|name| {
            !name.starts_with("LLVM")
                || !name.bytes().all(|byte| byte.is_ascii_alphanumeric())
                || !unique.insert(name)
        })
    {
        return Err(format!(
            "invalid closed LLVM {LLVM_VERSION} static component inventory"
        ));
    }
    let mut options = [
        "-DCMAKE_DISABLE_PRECOMPILE_HEADERS=ON",
        "-DCMAKE_POLICY_VERSION_MINIMUM=3.5",
        "-DCMAKE_BUILD_TYPE=Release",
        "-DLLVM_ENABLE_PROJECTS=",
        "-DLLVM_ENABLE_RUNTIMES=",
        "-DLLVM_ENABLE_ASSERTIONS=OFF",
        "-DLLVM_ENABLE_BINDINGS=OFF",
        "-DLLVM_ENABLE_DOXYGEN=OFF",
        "-DLLVM_ENABLE_RTTI=ON",
        "-DLLVM_BUILD_LLVM_DYLIB=OFF",
        "-DLLVM_LINK_LLVM_DYLIB=OFF",
        "-DLLVM_INCLUDE_DOCS=OFF",
        "-DLLVM_INCLUDE_TESTS=OFF",
        "-DLLVM_INCLUDE_EXAMPLES=OFF",
        "-DLLVM_INCLUDE_BENCHMARKS=OFF",
        "-DLLVM_ENABLE_TERMINFO=OFF",
        "-DLLVM_ENABLE_LIBXML2=OFF",
        "-DLLVM_ENABLE_ZLIB=OFF",
        "-DLLVM_ENABLE_ZSTD=OFF",
        "-DLLVM_ENABLE_CURL=OFF",
        "-DLLVM_NO_DEAD_STRIP=ON",
        "-DBUILD_SHARED_LIBS=OFF",
        "-DHAVE_LIBDL:INTERNAL=0",
        "-DHAVE_LIBRT:INTERNAL=0",
        "-DUNIX=ON",
        "-DCMAKE_POSITION_INDEPENDENT_CODE=OFF",
        "-DLLVM_ENABLE_PIC=OFF",
        "-DLLVM_BUILD_TOOLS=OFF",
        "-DLLVM_INCLUDE_TOOLS=OFF",
        "-DLLVM_INCLUDE_UTILS=OFF",
        "-DLLVM_BUILD_UTILS=OFF",
    ]
    .map(str::to_owned)
    .to_vec();
    // LLVM_HOST_TRIPLE names where these libraries run, not the build machine.
    options.splice(
        3..3,
        [
            format!("-DLLVM_TARGETS_TO_BUILD={backend}"),
            format!("-DLLVM_DEFAULT_TARGET_TRIPLE={triple}"),
            format!("-DLLVM_HOST_TRIPLE={triple}"),
        ],
    );
    let declaration = ExternalCMakeDecl {
        mmake_name: OWNER.to_owned(),
        source_dir: format!("{}/{archive}/llvm", fetch.destination),
        binary_dir: "${AROS_BUILD_DIR}/gen/external-cmake/workbench/libs/llvm/target".to_owned(),
        install_prefix: prefix.to_owned(),
        fetch_target: fetch.name.clone(),
        local_patch_files: vec![format!("${{AROS_SOURCE_DIR}}/{patch}")],
        provided_library: "LLVM".to_owned(),
        provider_target: "workbench-libs-llvm-external-LLVM".to_owned(),
        library_products: components
            .iter()
            .map(|name| format!("{prefix}/lib/lib{name}.a"))
            .collect(),
        header_products: [
            "llvm/Config/llvm-config.h",
            "llvm/Config/abi-breaking.h",
            "llvm/ExecutionEngine/ObjectCache.h",
            "llvm/ExecutionEngine/RTDyldMemoryManager.h",
            "llvm-c/Core.h",
            "llvm-c/ExecutionEngine.h",
            "llvm-c/Target.h",
            "llvm-c/Analysis.h",
        ]
        .map(|header| format!("{prefix}/include/{header}"))
        .to_vec(),
        auxiliary_products: Vec::new(),
        public_include_dirs: vec![format!("{prefix}/include")],
        options,
        host_build: false,
        install_subdir: None,
        build_targets: components,
        install_components: vec!["llvm-headers".to_owned()],
        library_group: true,
        host_tools: vec!["LLVM_TABLEGEN=llvm-tblgen".to_owned()],
        host_tool_options: HOST_TOOL_OPTIONS.map(str::to_owned).to_vec(),
        compile_defines: vec!["_GNU_SOURCE".to_owned()],
        dir_path: PathBuf::from(DIRECTORY),
    };
    Ok(Some((fetch, declaration)))
}
