use aros_transpiler::dirs::DirVars;
use std::path::{Path, PathBuf};

#[allow(
    dead_code,
    reason = "not every integration binary uses the current-source oracle"
)]
pub fn source_root() -> PathBuf {
    let configured = std::env::var_os("AROS_TEST_SOURCE_ROOT").unwrap_or_else(|| {
        panic!("AROS_TEST_SOURCE_ROOT must name the AROS checkout used by source-contract tests")
    });
    let root = PathBuf::from(configured)
        .canonicalize()
        .expect("AROS_TEST_SOURCE_ROOT must resolve to a directory");
    for marker in ["configure", "Makefile.in", "arch", "compiler", "rom"] {
        assert!(
            root.join(marker).exists(),
            "AROS_TEST_SOURCE_ROOT is missing required marker {marker}"
        );
    }
    root
}

/// Directories of `root` with an unpacked Mesa port. `mesa.cfg` probes the port
/// with `$(wildcard …)`, and so do the recipes, so flags are only known once it is there.
#[allow(dead_code, reason = "only the Mesa integration binaries need a port")]
pub fn dirs_with_mesa(root: &Path) -> (tempfile::TempDir, DirVars) {
    let ports = tempfile::tempdir().expect("temporary ports");
    for directory in [
        "util",
        "gallium/auxiliary",
        "gallium/drivers/llvmpipe",
        "gallium/drivers/nouveau",
    ] {
        std::fs::create_dir_all(ports.path().join("mesa/mesa-26.3.0/src").join(directory))
            .expect("materialized Mesa source");
    }
    for file in ["gallivm/lp_bld_init.c", "gallivm/lp_bld_misc.cpp"] {
        let file = ports
            .path()
            .join("mesa/mesa-26.3.0/src/gallium/auxiliary")
            .join(file);
        std::fs::create_dir_all(file.parent().expect("parent")).expect("directory");
        std::fs::write(file, "").expect("Mesa source");
    }
    let mut dirs = DirVars::load(root);
    dirs.set_materialized_path("AROS_PORTS_DIR", ports.path().to_owned());
    (ports, dirs)
}
