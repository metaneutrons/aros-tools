//! Library base and version of a module, read from its config.

use super::{ModuleDeclaration, parse_conf_variant};
use std::io::ErrorKind;
use std::path::Path;

/// What a module config says about the module that programs open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleIdentity {
    /// Name of the library base, such as `DOSBase`.
    pub lib_base: String,
    /// Version and revision, if the config states them.
    pub version: Option<(u32, u32)>,
}

/// Reads the identity of the module `name`. `overrides` is the config of a
/// declaration with `confoverride=`, read after `config`.
///
/// # Errors
/// Fails if a file cannot be read or contradicts itself.
pub fn module_identity(
    name: &str,
    config: &Path,
    overrides: Option<&Path>,
) -> std::io::Result<ModuleIdentity> {
    let declaration = ModuleDeclaration {
        name: name.to_owned(),
        mod_type: String::new(),
        base_config: overrides.map(|_| config.to_path_buf()),
    };
    let path = overrides.unwrap_or(config);
    let root = path.parent().unwrap_or_else(|| Path::new(""));
    let module = parse_conf_variant(path, root, Some(&declaration))?.ok_or_else(|| {
        std::io::Error::new(
            ErrorKind::InvalidInput,
            format!("'{}' is no module config", path.display()),
        )
    })?;
    Ok(ModuleIdentity {
        lib_base: module.lib_base,
        version: module
            .states_version
            .then_some((module.major_version, module.minor_version)),
    })
}
