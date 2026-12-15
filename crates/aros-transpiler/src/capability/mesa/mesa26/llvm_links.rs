//! LLVM link requirements for the pinned Mesa recipes.
use super::{Path, TargetContext, TargetDefinition, PRIVATE_LIBDIR, VERSION};

pub(crate) fn apply_llvm_links(
    rel_dir: &Path,
    target: Option<&TargetContext>,
    targets: &mut [TargetDefinition],
) {
    // LLVM is a structured multi-archive provider, not a configure-time SDK
    // wildcard. Its consumers acquire both the real build edge and includes.
    if target.is_some_and(|context| context.mesa_version.as_deref() == Some(VERSION)) {
        for declaration in targets {
            if matches!(
                declaration.mmake_name.as_str(),
                "mesa3d-linklib-galliumvm"
                    | "mesa3d-linklib-llvmpipe"
                    | "mesa3d-linklib-galliumdrawllvm"
                    | "hidd-llvmpipe"
            ) {
                declaration.use_libs.push("LLVM".to_owned());
            }
            if declaration.mmake_name == "hidd-llvmpipe"
                && rel_dir == Path::new("workbench/hidds/llvmpipe")
            {
                declaration.use_libs = [
                    "llvmpipe",
                    "galliumvm",
                    "compiler",
                    "galliumdrawllvm",
                    "galliumtess",
                    "galliumauxiliary",
                    "mesautil",
                    "LLVM",
                    "z",
                    "pthread",
                    "posixc_rel",
                    "stdc_rel",
                ]
                .map(str::to_owned)
                .to_vec();
                // The source recipe deliberately retains the complete MCJIT
                // helper archive. Preserve that semantics without importing
                // its unresolved SDK LLVM wildcard or Make shell expansion.
                declaration.link_options = vec![
                    format!("-L{PRIVATE_LIBDIR}"),
                    "--whole-archive".to_owned(),
                    "-lgalliumvm".to_owned(),
                    "--no-whole-archive".to_owned(),
                ];
            }
        }
    }
}
