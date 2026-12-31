//! The three local `%build_with_configure` declarations.
//!
//! ADFlib twice, host and target, and wpa_supplicant once. The macro they use
//! hands a build an open-ended configure environment; the downstream
//! `aros_build_configure` re-checks the same product and path shape
//! independently, and the runner it generates is a closed contract rather than
//! shell text. What is decided here is which of the three audited capabilities
//! a declaration is, and it fails closed for anything else.

use super::require_exact_macro_arguments;
use crate::ast::ConfigureBuildDecl;
use crate::parser::{Invocation, TargetContext, macro_arg};
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path};

const ADFLIB_CONFIGURE_DIR: &str = "tools/ADFlib";
const ADFLIB_CONFIGURE_MANIFEST: &str = "tools/ADFlib/adflib-configure.inputs";
const WIRELESS_CONFIGURE_DIR: &str = "workbench/network/WirelessManager/wpa_supplicant";
const WIRELESS_CONFIGURE_SOURCE_ROOT: &str = "workbench/network/WirelessManager";
const WIRELESS_CONFIGURE_MANIFEST: &str = "manifests/wirelessmanager-configure.inputs";

const ADFLIB_PUBLIC_HEADERS: &[&str] = &[
    "adf_defs.h",
    "adf_blk.h",
    "adf_err.h",
    "adf_str.h",
    "adflib.h",
    "adf_bitm.h",
    "adf_cache.h",
    "adf_dir.h",
    "adf_disk.h",
    "adf_dump.h",
    "adf_env.h",
    "adf_file.h",
    "adf_hd.h",
    "adf_link.h",
    "adf_raw.h",
    "adf_salv.h",
    "adf_util.h",
    "defendian.h",
    "hd_blk.h",
    "prefix.h",
    "adf_nativ.h",
];

/// Verifies the complete source allowlist before a configure-style capability
/// is admitted. Content is deliberately not pinned: CMake snapshots live
/// hashes into the runner contract and watches every listed file for changes.
fn validate_configure_input_manifest(
    root: &Path,
    source_dir: &str,
    manifest: &str,
) -> std::result::Result<(), String> {
    let local;
    let body = if manifest == WIRELESS_CONFIGURE_MANIFEST {
        for (file, key) in [
            (
                "workbench/network/WirelessManager/wpa_supplicant/mmakefile.src",
                "wireless-recipe",
            ),
            (
                "workbench/network/WirelessManager/wpa_supplicant/Makefile",
                "wireless-makefile",
            ),
            (
                "workbench/network/WirelessManager/wpa_supplicant/configure",
                "wireless-configure",
            ),
            (
                "workbench/network/WirelessManager/wpa_supplicant/.config",
                "wireless-options",
            ),
        ] {
            super::require_file_fingerprint(
                root,
                file,
                crate::fingerprints::fingerprint(key)?,
                "WirelessManager configure",
            )?;
        }
        aros_cmake_engine::file(manifest)
            .ok_or_else(|| format!("missing embedded input manifest {manifest}"))?
    } else {
        local = fs::read_to_string(root.join(manifest))
            .map_err(|reason| format!("cannot read input manifest {manifest}: {reason}"))?;
        &local
    };
    let source_root = root.join(source_dir);
    let mut paths = HashSet::new();
    let mut count = 0usize;
    for (index, line) in body.lines().enumerate() {
        let relative = line.trim();
        if relative != line || relative.is_empty() {
            return Err(format!(
                "input manifest {manifest}:{} is not one canonical relative path",
                index + 1
            ));
        }
        let path = Path::new(relative);
        if relative.is_empty()
            || path.is_absolute()
            || path
                .components()
                .any(|component| !matches!(component, Component::Normal(_)))
        {
            return Err(format!(
                "input manifest {manifest}:{} has an unsafe path `{relative}`",
                index + 1
            ));
        }
        if !paths.insert(relative.to_owned()) {
            return Err(format!(
                "input manifest {manifest}:{} repeats `{relative}`",
                index + 1
            ));
        }
        let input = source_root.join(path);
        let metadata = fs::symlink_metadata(&input).map_err(|reason| {
            format!(
                "input manifest {manifest}:{} cannot read {relative}: {reason}",
                index + 1
            )
        })?;
        if !metadata.is_file() {
            return Err(format!(
                "input manifest {manifest}:{} does not name a regular file: {relative}",
                index + 1
            ));
        }
        count += 1;
    }
    if count == 0 {
        return Err(format!("input manifest {manifest} is empty"));
    }
    Ok(())
}

fn configure_profile_is_supported(
    target: Option<&TargetContext>,
) -> std::result::Result<(), String> {
    let Some(profile) = target else {
        return Err("configure-style capability requires a concrete target profile".to_owned());
    };
    super::profile::TargetAbi::require(profile, "configure-style capability").map(|_| ())
}

/// The engine gives these products different execution contracts. Keep
/// profile exclusions, unsupported macros and invalid recipes distinct.
pub(crate) enum Product {
    Configure(Box<ConfigureBuildDecl>),
    HostTools(crate::ast::GrubBuildDecl),
    Subsystem(crate::ast::AhiBuildDecl),
}
pub(crate) enum Rejection {
    Unmodelled(String),
    Excluded(String),
    Invalid(String),
}
pub(crate) fn resolve(
    invocation: &Invocation,
    recipe: &super::configure_package::Recipe<'_>,
) -> Result<Product, Rejection> {
    use super::profile::TargetAbi;
    let (root, relative, target) = (recipe.root, recipe.relative_dir, recipe.target);
    let abi = target.and_then(TargetAbi::selected);
    if let Some(decl) = super::ahi::parse(root, invocation, relative, target).map_err(|reason| {
        if matches!(abi, Some(TargetAbi::Riscv64 | TargetAbi::Riscv32)) {
            Rejection::Excluded(reason)
        } else {
            Rejection::Invalid(reason)
        }
    })? {
        return Ok(Product::Subsystem(decl));
    }
    if let Some(decl) =
        super::grub2::parse(root, invocation, relative, target).map_err(|reason| {
            if abi.is_some_and(|abi| abi != TargetAbi::Pc) {
                Rejection::Excluded(reason)
            } else {
                Rejection::Invalid(reason)
            }
        })?
    {
        return Ok(Product::HostTools(decl));
    }
    if [ADFLIB_CONFIGURE_DIR, WIRELESS_CONFIGURE_DIR]
        .iter()
        .any(|dir| relative == Path::new(dir))
    {
        parse(root, invocation, relative, target).map_err(Rejection::Invalid)
    } else {
        super::configure_package::parse(invocation, recipe).map_err(Rejection::Unmodelled)
    }
    .map(|build| Product::Configure(Box::new(build)))
}

/// Parses the deliberately small, local-source subset of
/// `%build_with_configure`.  No legacy command/environment text is forwarded:
/// a target is admitted only when its identity, argument set, profile and full
/// source manifest match one of these closed contracts.
pub(crate) fn parse(
    root: &Path,
    invocation: &Invocation,
    relative_dir: &Path,
    target: Option<&TargetContext>,
) -> std::result::Result<ConfigureBuildDecl, String> {
    configure_profile_is_supported(target)?;
    let mmake = macro_arg(&invocation.args, "mmake")
        .ok_or_else(|| "missing required mmake= argument".to_owned())?;

    if relative_dir == Path::new(ADFLIB_CONFIGURE_DIR)
        && matches!(mmake.as_str(), "host-adflib" | "linklib-adflib")
    {
        let host = mmake == "host-adflib";
        let lane = if host { "host" } else { "target" };
        if host {
            require_exact_macro_arguments(
                invocation,
                &[
                    ("mmake", "host-adflib"),
                    ("compiler", "host"),
                    ("prefix", "$(CROSSTOOLSDIR)"),
                ],
            )?;
        } else {
            require_exact_macro_arguments(
                invocation,
                &[
                    ("mmake", "linklib-adflib"),
                    ("prefix", "$(AROS_DEVELOPER)"),
                    ("extraoptions", "$(AROSADFLIB_OPTS)"),
                    ("config_env_extra", "$(AROSADFLIB_ENV)"),
                    ("use_build_env", "yes"),
                    ("nlsflag", "no"),
                    ("xflag", "no"),
                ],
            )?;
        }
        validate_configure_input_manifest(root, ADFLIB_CONFIGURE_DIR, ADFLIB_CONFIGURE_MANIFEST)?;
        let binary_dir = format!("${{AROS_BUILD_DIR}}/gen/configure/{ADFLIB_CONFIGURE_DIR}/{lane}");
        let install_prefix = if host {
            "${AROS_BUILD_DIR}/hosttools"
        } else {
            "${AROS_BUILD_DIR}/SYS/Developer"
        }
        .to_owned();
        let mut install_products = vec![format!("{install_prefix}/lib/libadf.a")];
        install_products.extend(
            ADFLIB_PUBLIC_HEADERS
                .iter()
                .map(|header| format!("{install_prefix}/include/{header}")),
        );
        install_products.push(format!("{install_prefix}/lib/pkgconfig/adflib.pc"));
        return Ok(ConfigureBuildDecl {
            provider_target: (!host).then(|| format!("{mmake}-configure-adf")),
            provided_library: (!host).then(|| "adf".to_owned()),
            mmake_name: mmake,
            mode: format!("adflib-{lane}"),
            source_dir: format!("${{AROS_SOURCE_DIR}}/{ADFLIB_CONFIGURE_DIR}"),
            private_products: vec![format!("{binary_dir}/build/libadf.a")],
            binary_dir,
            install_prefix,
            input_manifest: format!("${{AROS_SOURCE_DIR}}/{ADFLIB_CONFIGURE_MANIFEST}"),
            install_products,
            dependency_targets: Vec::new(),
            package: None,
            dir_path: relative_dir.to_path_buf(),
        });
    }
    if relative_dir == Path::new(WIRELESS_CONFIGURE_DIR)
        && mmake == "workbench-network-wirelessmanager"
    {
        require_wireless_arguments(invocation)?;
        validate_configure_input_manifest(
            root,
            WIRELESS_CONFIGURE_SOURCE_ROOT,
            WIRELESS_CONFIGURE_MANIFEST,
        )?;
        let binary_dir =
            "${AROS_BUILD_DIR}/gen/configure/workbench/network/WirelessManager".to_owned();
        let private_root = format!("{binary_dir}/source/wpa_supplicant");
        return Ok(ConfigureBuildDecl {
            mmake_name: mmake,
            mode: "wirelessmanager".to_owned(),
            source_dir: "${AROS_SOURCE_DIR}/workbench/network/WirelessManager".to_owned(),
            binary_dir,
            install_prefix: "${AROS_BUILD_DIR}/SYS".to_owned(),
            input_manifest: format!("${{AROS_CMAKE_ENGINE_DIR}}/{WIRELESS_CONFIGURE_MANIFEST}"),
            private_products: ["wpa_supplicant", "wpa_passphrase", "wpa_cli"]
                .into_iter()
                .map(|product| format!("{private_root}/{product}"))
                .collect(),
            install_products: vec!["${AROS_BUILD_DIR}/SYS/C/WirelessManager".to_owned()],
            dependency_targets: vec!["linklibs-mui".to_owned()],
            provided_library: None,
            provider_target: None,
            package: None,
            dir_path: relative_dir.to_path_buf(),
        });
    }

    Err("unsupported configure-style capability (modelled: tools/ADFlib mmake=host-adflib,linklib-adflib; workbench/network/WirelessManager/wpa_supplicant mmake=workbench-network-wirelessmanager)".to_owned())
}

fn require_wireless_arguments(invocation: &Invocation) -> std::result::Result<(), String> {
    // The upstream make recipe added dependency-file generation. The private
    // CMake build owns its dependency tracking, so the new argument changes
    // no product output, but its exact value remains part of the source
    // capability and must never turn into an arbitrary CFLAGS pass-through.
    if macro_arg(&invocation.args, "extracflags").is_some() {
        require_exact_macro_arguments(
            invocation,
            &[
                ("mmake", "workbench-network-wirelessmanager"),
                ("install_env", "BINDIR=$(AROS_C)"),
                ("use_build_env", "yes"),
                ("extracflags", "$(OPTIMIZATION_CFLAGS) -MD"),
            ],
        )
    } else {
        require_exact_macro_arguments(
            invocation,
            &[
                ("mmake", "workbench-network-wirelessmanager"),
                ("install_env", "BINDIR=$(AROS_C)"),
                ("use_build_env", "yes"),
            ],
        )
    }
}

#[cfg(test)]
mod wireless_argument_tests {
    use super::*;

    fn invocation(extra: &str) -> Invocation {
        Invocation {
            name: "build_with_configure".to_owned(),
            args: format!(
                "mmake=workbench-network-wirelessmanager install_env=\"BINDIR=$(AROS_C)\" use_build_env=yes {extra}"
            ),
            line: 1,
        }
    }

    #[test]
    fn accepts_only_the_two_audited_wireless_forms() {
        assert!(require_wireless_arguments(&invocation("")).is_ok());
        assert!(
            require_wireless_arguments(&invocation("extracflags=\"$(OPTIMIZATION_CFLAGS) -MD\""))
                .is_ok()
        );
        assert!(require_wireless_arguments(&invocation("extracflags=\"-O0 -MD\"")).is_err());
        assert!(
            require_wireless_arguments(&invocation(
                "extracflags=\"$(OPTIMIZATION_CFLAGS) -MD\" extra=unexpected"
            ))
            .is_err()
        );
    }
}
