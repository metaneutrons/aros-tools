//! Closed target-side LLVM MCJIT capabilities, distinct from host cross tools.
//!
//! The source, its patches and the CMake options come from the recipe. The
//! component libraries are the products of one LLVM release.

use super::external_cmake::{evaluate_options, option_name};
use super::profile::TargetAbi;
use crate::ast::ExternalCMakeDecl;
use crate::fetch::FetchDecl;
use crate::make_expr::{MakeExprContext, evaluate_make_expr};
use crate::parser::{Invocation, TargetContext, macro_arg, macro_argument_names};
use std::path::PathBuf;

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
    /// release. Every recipe that builds against them has to see the same one,
    /// also a recipe that reads only `OPT_LLVM`.
    pub fn select_default_llvm_version(&mut self) {
        if self.toolchain.as_deref() != Some("llvm") {
            return;
        }
        if self.target_llvm_ver.as_deref().is_none_or(str::is_empty) {
            self.target_llvm_ver = Some(LLVM_VERSION.to_owned());
        }
        if let Some(version) = &self.target_llvm_ver {
            self.make_variables
                .entry("OPT_LLVM".to_owned())
                .or_insert_with(|| version.clone());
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

/// The arguments of the target build. The engine replaces the commands with a
/// build of the listed components.
const ARGUMENTS: [&str; 10] = [
    "cmakebuildcmd",
    "cmakeinstallcmd",
    "extracflags",
    "extracxxflags",
    "extraoptions",
    "gendir",
    "mmake",
    "package",
    "prefix",
    "srcdir",
];

/// Whether this invocation builds the target libraries for a supported ABI.
pub(crate) fn owns(
    relative: &std::path::Path,
    invocation: &Invocation,
    target: Option<&TargetContext>,
) -> bool {
    relative == std::path::Path::new(DIRECTORY)
        && macro_arg(&invocation.args, "mmake").as_deref() == Some(OWNER)
        && target.is_some_and(|target| components(target).is_some())
}

fn components(target: &TargetContext) -> Option<&'static str> {
    if target.toolchain.as_deref() != Some("llvm") {
        return None;
    }
    match TargetAbi::selected(target)? {
        TargetAbi::Pc => Some(include_str!("../../llvm23-x86-static.components")),
        TargetAbi::ArmHard => Some(include_str!("../../llvm23-arm-static.components")),
        TargetAbi::Aarch64 => Some(include_str!("../../llvm23-aarch64-static.components")),
        TargetAbi::Riscv64 | TargetAbi::Riscv32 => None,
    }
}

pub(crate) fn parse(
    invocation: &Invocation,
    context: &MakeExprContext<'_>,
    fetches: &[FetchDecl],
    target: &TargetContext,
) -> Result<ExternalCMakeDecl, String> {
    let manifest = components(target).ok_or("unsupported target profile")?;
    let mut names = macro_argument_names(&invocation.args);
    names.sort();
    if names != ARGUMENTS {
        return Err(format!("argument set {names:?} differs from {ARGUMENTS:?}"));
    }
    let evaluate = |key: &str| {
        let raw = macro_arg(&invocation.args, key).unwrap_or_default();
        evaluate_make_expr(&raw, context)
            .map(|value| value.trim().to_owned())
            .map_err(|reason| format!("{key}={raw} cannot be evaluated: {reason}"))
    };
    let source_dir = evaluate("srcdir")?;
    let mut owners = fetches.iter().filter(|fetch| {
        source_dir
            .strip_prefix(&format!("{}/{}/", fetch.destination, fetch.archive))
            .is_some_and(|directory| directory == "llvm")
    });
    let fetch = owners
        .next()
        .filter(|_| owners.next().is_none())
        .ok_or_else(|| format!("srcdir {source_dir} belongs to no single %fetch"))?;
    let archive = format!("llvm-project-{LLVM_VERSION}.src");
    if fetch.archive != archive {
        return Err(format!(
            "the recipe selects {}, but the component inventory describes {archive}",
            fetch.archive
        ));
    }
    let local_patch_files = fetch
        .patches
        .split_whitespace()
        .filter_map(|patch| patch.split(':').next())
        .filter(|file| !file.is_empty())
        .map(|file| format!("{}/{file}", fetch.patch_origins))
        .collect();
    let mut compile_defines = Vec::new();
    for key in ["extracflags", "extracxxflags"] {
        for flag in super::shell_words(&evaluate(key)?)? {
            let define = flag
                .strip_prefix("-D")
                .ok_or_else(|| format!("{key} contains `{flag}`, which is no definition"))?;
            if !compile_defines.iter().any(|known| known == define) {
                compile_defines.push(define.to_owned());
            }
        }
    }

    let host_tools = vec!["LLVM_TABLEGEN=llvm-tblgen".to_owned()];
    let mut options = vec!["-DCMAKE_DISABLE_PRECOMPILE_HEADERS=ON".to_owned()];
    // The engine builds the host tools itself and passes their paths.
    options.extend(
        evaluate_options(invocation, context)?
            .into_iter()
            .filter(|option| {
                !host_tools
                    .iter()
                    .any(|tool| tool.split_once('=').map(|(name, _)| name) == option_name(option))
            }),
    );

    let components = manifest
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let prefix = LLVM23_PREFIX;
    Ok(ExternalCMakeDecl {
        mmake_name: OWNER.to_owned(),
        source_dir,
        binary_dir: "${AROS_BUILD_DIR}/gen/external-cmake/workbench/libs/llvm/target".to_owned(),
        install_prefix: prefix.to_owned(),
        fetch_target: fetch.name.clone(),
        local_patch_files,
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
        host_tools,
        host_tool_options: HOST_TOOL_OPTIONS.map(str::to_owned).to_vec(),
        compile_defines,
        dir_path: PathBuf::from(DIRECTORY),
    })
}

#[cfg(test)]
mod tests {
    /// The provider links the group as a whole, so a broken list would show
    /// up only in the final link of a renderer.
    #[test]
    fn component_inventories_are_complete_and_unique() {
        for manifest in [
            include_str!("../../llvm23-x86-static.components"),
            include_str!("../../llvm23-arm-static.components"),
            include_str!("../../llvm23-aarch64-static.components"),
        ] {
            let mut seen = std::collections::HashSet::new();
            for name in manifest
                .lines()
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
            {
                assert!(name.starts_with("LLVM"), "{name}");
                assert!(name.bytes().all(|byte| byte.is_ascii_alphanumeric()));
                assert!(seen.insert(name), "{name} occurs twice");
            }
            for required in ["LLVMMCJIT", "LLVMPasses", "LLVMHipStdPar", "LLVMIRPrinter"] {
                assert!(seen.contains(required), "{required}");
            }
        }
    }
}
