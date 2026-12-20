//! Fingerprints for opaque capability inputs the transpiler expands into
//! hard-coded jobs.
//!
//! The values are in `capability-fingerprints.pins`, next to this crate's
//! manifest. That file states the narrow admission policy and reasoning.
//! Download archives, ordinary repository files and local patches are
//! deliberately excluded.

const FINGERPRINTS: &str = include_str!("../capability-fingerprints.pins");
const FILE: &str = "aros-transpiler/capability-fingerprints.pins";

/// Returns one embedded capability fingerprint by name.
///
/// # Errors
///
/// Returns an error if the embedded capability data is malformed or the name
/// is absent.
pub fn fingerprint(name: &str) -> Result<&'static str, String> {
    aros_common::pins::try_pin(FINGERPRINTS, FILE, name)
}

// Shared with standalone CMake. A malformed entry must fail even when
// another entry happens to match the requested file.
pub(crate) fn mesa_patches() -> Result<Vec<&'static str>, String> {
    let source =
        aros_cmake_engine::file("Mesa26Patches.sha256").ok_or("missing Mesa patch fingerprints")?;
    reviewed_digests(source)
}

fn reviewed_digests(source: &str) -> Result<Vec<&str>, String> {
    let mut values = Vec::new();
    for line in source.lines() {
        let digest = aros_common::Sha256Digest::parse(line).map_err(|error| error.to_string())?;
        if digest.to_string() != line || values.contains(&line) {
            return Err(format!("duplicate or noncanonical patch digest {line:?}"));
        }
        values.push(line);
    }
    if values.is_empty() {
        return Err("empty patch fingerprint set".into());
    }
    Ok(values)
}

/// Validates the complete embedded fingerprint registry at process startup.
///
/// # Errors
///
/// Returns an error for malformed values, duplicate names, missing names, or
/// entries which are not used by this binary.
pub fn validate() -> Result<(), String> {
    mesa_patches()?;
    let entries = aros_common::pins::try_entries(FINGERPRINTS, FILE)?;
    let mut names = std::collections::BTreeSet::new();
    for (name, value) in &entries {
        if !names.insert(*name) {
            return Err(format!("{FILE}: duplicate fingerprint name {name}"));
        }
        if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(format!("{FILE}: {name} is not a sha256: {value:?}"));
        }
    }
    for name in NAMES {
        let _ = fingerprint(name)?;
    }
    if names.len() != NAMES.len() {
        return Err(format!(
            "{FILE}: contains {} entries but this binary declares {} names",
            names.len(),
            NAMES.len()
        ));
    }
    Ok(())
}

/// Every fingerprint this crate looks up.
pub const NAMES: &[&str] = &[
    "mesa26-lvp-generator",
    "mesa26-nvk-generator",
    "mesa26-vulkan-runtime-generator",
    "mesa26-vulkan-wsi-generator",
    "mesa26-nv-push-generator",
    "mesa26-amd-common-generator",
    "mesa26-aco-generator",
    "mesa26-gl-dispatch-recipe",
    "mesa26-egl-recipe",
    "mesa26-config",
    "mesa26-compiler-recipe",
    "mesa26-compiler-manifest",
    "mesa26-core-recipe",
    "mesa26-core-manifest",
    "mesa26-galliumaux-recipe",
    "mesa26-galliumaux-recipe-llvmpipe-only",
    "mesa26-galliumaux-manifest",
    "mesa26-util-recipe",
    "mesa26-util-manifest",
    "mesa26-v3d-recipe",
    "mesa26-v3d-recipe-device-tree",
    "mesa26-v3d-manifest",
    "mesa26-vc4-recipe",
    "mesa26-vc4-manifest",
    "mesa26-gallivm-recipe",
    "mesa26-gallivm-manifest",
    "mesa26-llvmpipe-recipe",
    "mesa26-llvmpipe-hidd-recipe",
    "llvm-target-recipe",
    "llvm-version-config",
    "llvm-target-patch",
    "adflib-recipe",
    "adflib-patch",
    "adflib-iso-patch",
    "wireless-recipe",
    "wireless-makefile",
    "wireless-configure",
    "wireless-options",
    "mesa26-llvm-config",
    "mesa26-fetch-recipe",
    "nvgfx-recipe",
    "nvgfx-drm-inventory",
];

#[cfg(test)]
mod tests {
    use super::{FILE, FINGERPRINTS, NAMES};
    use std::collections::BTreeSet;

    #[test]
    fn every_entry_is_a_unique_named_digest() {
        let entries = aros_common::pins::entries(FINGERPRINTS, FILE);
        assert_eq!(entries.len(), NAMES.len(), "{} entries", entries.len());
        let mut seen = BTreeSet::new();
        for (name, value) in entries {
            assert!(
                !name.is_empty()
                    && name
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "{name} is not a kebab-case name"
            );
            assert!(
                value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()),
                "{name} is not a sha256"
            );
            assert!(seen.insert(name), "{name} occurs twice");
        }
    }

    #[test]
    fn every_name_the_crate_uses_resolves() {
        for name in super::NAMES {
            let _ = super::fingerprint(name).unwrap();
        }
    }

    #[test]
    fn reviewed_digests_reject_ambiguous_or_malformed_lists() {
        let hex = "a".repeat(64);
        for bad in [
            String::new(),
            hex.to_uppercase(),
            format!("{hex}\n{hex}"),
            format!("{hex}\ninvalid"),
            format!("{hex}\n\n"),
        ] {
            assert!(super::reviewed_digests(&bad).is_err());
        }
    }

    #[test]
    fn complete_registry_passes_non_panicking_validation() {
        super::validate().unwrap();
    }
}
