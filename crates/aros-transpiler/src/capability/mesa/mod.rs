//! Shared types and inventory handling for Mesa capabilities.

use super::manifest_inventory;

pub mod mesa26;
use std::path::Path;

pub(crate) const V3D_RELATIVE_DIR: &str = "arch/arm-native/soc/broadcom/2708/hidd/v3d";
pub(crate) const V3D_AROS_BUILD_DIR: &str =
    "${AROS_BUILD_DIR}/gen/arch/arm-native/soc/broadcom/2708/hidd/v3d";

pub(crate) fn inventory_stems(
    root: &Path,
    relative: &str,
    variable: &str,
    suffix: &str,
    prefix: &str,
) -> std::result::Result<Vec<String>, String> {
    manifest_inventory(root, relative, variable)?
        .into_iter()
        .map(|source| {
            source
                .strip_suffix(suffix)
                .map(|stem| format!("{prefix}/{stem}"))
                .ok_or_else(|| format!("{relative} {variable} entry lacks {suffix}: {source}"))
        })
        .collect()
}

pub(crate) struct CompileContract {
    pub(crate) defines: Vec<String>,
    pub(crate) undefines: Vec<String>,
    pub(crate) includes: Vec<String>,
    pub(crate) options: Vec<String>,
}
