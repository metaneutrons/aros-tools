//! Shared types and inventory handling for Mesa capabilities.

use super::parse_inventory;

pub mod mesa26;
use std::path::Path;

pub(crate) const V3D_RELATIVE_DIR: &str = "arch/arm-native/soc/broadcom/2708/hidd/v3d";
pub(crate) const V3D_AROS_BUILD_DIR: &str =
    "${AROS_BUILD_DIR}/gen/arch/arm-native/soc/broadcom/2708/hidd/v3d";

// These inventories belong to the engine. A source tree may not silently
// shadow a reviewed inventory with a different set of compilation units.
fn embedded(relative: &str) -> Result<&'static str, String> {
    match relative {
        "workbench/libs/mesa/libcompiler/compiler-26.3.0.sources" => Ok(include_str!(
            "../../../inventories/mesa-26.3.0/compiler-26.3.0.sources"
        )),
        "workbench/libs/mesa/libgalliumaux/galliumaux-26.3.0.sources" => Ok(include_str!(
            "../../../inventories/mesa-26.3.0/galliumaux-26.3.0.sources"
        )),
        "workbench/libs/mesa/libgalliumvm/gallivm-26.3.0.sources" => Ok(include_str!(
            "../../../inventories/mesa-26.3.0/gallivm-26.3.0.sources"
        )),
        "workbench/libs/mesa/libmesa/mesa-26.3.0.sources" => Ok(include_str!(
            "../../../inventories/mesa-26.3.0/mesa-26.3.0.sources"
        )),
        "workbench/libs/mesa/libmesautil/mesautil-26.3.0.sources" => Ok(include_str!(
            "../../../inventories/mesa-26.3.0/mesautil-26.3.0.sources"
        )),
        "arch/arm-native/soc/broadcom/2708/hidd/v3d/v3d-26.3.0.sources" => Ok(include_str!(
            "../../../inventories/mesa-26.3.0/v3d-26.3.0.sources"
        )),
        "arch/arm-native/soc/broadcom/2708/hidd/vc4gallium/vc4-26.3.0.sources" => Ok(include_str!(
            "../../../inventories/mesa-26.3.0/vc4-26.3.0.sources"
        )),
        _ => Err(format!("unknown Mesa inventory {relative}")),
    }
}

fn verify_inventory(root: &Path, relative: &str, digest: &str, family: &str) -> Result<(), String> {
    let bytes = embedded(relative)?.as_bytes();
    if aros_common::sha256_bytes(bytes).to_string() != digest {
        return Err(format!("{family}: embedded inventory drift in {relative}"));
    }
    match std::fs::symlink_metadata(root.join(relative)) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Ok(meta) if meta.is_file() => {
            super::require_file_fingerprint(root, relative, digest, family)
        }
        _ => Err(format!("{family}: invalid source inventory {relative}")),
    }
}

pub(crate) fn inventory_stems(
    _root: &Path,
    relative: &str,
    variable: &str,
    suffix: &str,
    prefix: &str,
) -> std::result::Result<Vec<String>, String> {
    parse_inventory(embedded(relative)?, relative, variable)?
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
