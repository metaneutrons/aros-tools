//! The AROS recipe builds the host library. The tools additionally
//! publish the same patched public API for the selected target.
use super::{profile::LlvmAbi, require_file_fingerprint};
use crate::{
    ast::ExternalCMakeDecl, fetch::FetchDecl, fingerprints::fingerprint, parser::TargetContext,
};
use std::path::Path;

pub const DIR: &str = "tools/ADFlib";
const PATCH: &str = "adflib-0.10.7-aros.diff";
const HEADERS: &[&str] = &[
    "adf_bitm.h",
    "adf_blk.h",
    "adf_blk_hd.h",
    "adf_cache.h",
    "adf_dev.h",
    "adf_dev_driver.h",
    "adf_dev_driver_dump.h",
    "adf_dev_driver_nativ.h",
    "adf_dev_driver_ramdisk.h",
    "adf_dev_drivers.h",
    "adf_dev_flop.h",
    "adf_dev_hd.h",
    "adf_dev_hdfile.h",
    "adf_dev_type.h",
    "adf_dir.h",
    "adf_env.h",
    "adf_err.h",
    "adf_file.h",
    "adf_file_block.h",
    "adf_file_util.h",
    "adf_limits.h",
    "adf_prefix.h",
    "adf_raw.h",
    "adf_salv.h",
    "adf_str.h",
    "adf_types.h",
    "adf_vector.h",
    "adf_version.h",
    "adf_vol.h",
    "adflib.h",
];

pub fn fetch(root: &Path) -> Result<FetchDecl, String> {
    for (name, key) in [("mmakefile.src", "adflib-recipe"), (PATCH, "adflib-patch")] {
        require_file_fingerprint(
            root,
            &format!("{DIR}/{name}"),
            fingerprint(key)?,
            "ADFlib 0.10.7",
        )?;
    }
    Ok(FetchDecl {
        name: "host-adflib-fetch".into(),
        archive: "v0.10.7".into(),
        suffixes: "tar.gz".into(),
        origins: "https://github.com/adflib/ADFlib/archive/refs/tags".into(),
        checksums:
            "v0.10.7.tar.gz=sha256:7670749f3da56c6321ec14a879f69ed12e8c6cb57fcced70f20926c67b4367d6"
                .into(),
        normalization: String::new(),
        normalized_size: String::new(),
        base: String::new(),
        location: "${AROS_PORTS_SOURCE_DIR}/adflib".into(),
        destination: "${AROS_PORTS_DIR}/host/adflib".into(),
        patch_origins: format!("${{AROS_SOURCE_DIR}}/{DIR}"),
        patches: format!("{PATCH}:ADFlib-0.10.7:-f,-p1"),
        dir: DIR.into(),
    })
}

pub fn builds(
    root: &Path,
    target: Option<&TargetContext>,
    fetches: &[FetchDecl],
) -> Result<[ExternalCMakeDecl; 2], String> {
    let context = target.ok_or("ADFlib requires a target profile")?;
    LlvmAbi::require(context, "ADFlib")?;
    let input = fetch(root)?;
    if fetches != std::slice::from_ref(&input) {
        return Err("ADFlib source fetch changed".into());
    }
    Ok([true, false].map(|host_build| {
        let (owner, prefix) = if host_build {
            ("host-adflib", "${AROS_BUILD_DIR}/hosttools")
        } else {
            ("linklib-adflib", "${AROS_BUILD_DIR}/SYS/Developer")
        };
        ExternalCMakeDecl {
            host_build,
            install_subdir: Some("src".into()),
            mmake_name: owner.into(),
            source_dir: format!("{}/ADFlib-0.10.7", input.destination),
            binary_dir: format!("${{AROS_BUILD_DIR}}/gen/external-cmake/{owner}"),
            install_prefix: prefix.into(),
            fetch_target: input.name.clone(),
            local_patch_files: vec![format!("{}/{PATCH}", input.patch_origins)],
            provided_library: "adf".into(),
            provider_target: format!("{owner}-external-adf"),
            library_products: vec![format!("{prefix}/lib/libadf.a")],
            header_products: HEADERS
                .iter()
                .map(|name| format!("{prefix}/include/adf/{name}"))
                .collect(),
            public_include_dirs: vec![format!("{prefix}/include"), format!("{prefix}/include/adf")],
            options: [
                "-DADFLIB_ENABLE_TESTS=OFF",
                "-DBUILD_SHARED_LIBS=OFF",
                "-DCMAKE_INSTALL_LIBDIR=lib",
            ]
            .map(str::to_owned)
            .to_vec(),
            build_targets: vec!["adf".into()],
            auxiliary_products: Vec::new(),
            install_components: Vec::new(),
            library_group: false,
            host_tools: Vec::new(),
            compile_defines: Vec::new(),
            dir_path: DIR.into(),
        }
    }))
}
