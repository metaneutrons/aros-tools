//! Fixtures the crate's tests share.
//!
//! They lived in `parser.rs`'s test module, which is private, so a test could
//! not move out of that file without leaving them behind. Splitting the parser
//! means moving tests next to the code they cover, and that needs the fixtures
//! reachable from anywhere in the crate.

use crate::dirs::DirVars;
use crate::parser::TargetContext;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

/// A directory that removes itself, for tests that need a tree on disk.
pub struct TempTree(pub PathBuf);

impl TempTree {
    /// # Panics
    ///
    /// Panics when the process cannot create its uniquely named temporary
    /// test directory.
    #[must_use]
    pub fn new() -> Self {
        let serial = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "aros-parser-include-{}-{serial}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Default for TempTree {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The 30 C sources zstd 1.6.0 ships under `lib/{common,compress,decompress,
/// dictBuilder}`, as listed by the upstream release archive.
pub const ZSTD_1_6_0_SOURCE_STEMS: [&str; 30] = [
    "lib/common/debug",
    "lib/common/entropy_common",
    "lib/common/error_private",
    "lib/common/fse_decompress",
    "lib/common/pool",
    "lib/common/threading",
    "lib/common/xxhash",
    "lib/common/zstd_common",
    "lib/compress/fse_compress",
    "lib/compress/hist",
    "lib/compress/huf_compress",
    "lib/compress/zstd_compress",
    "lib/compress/zstd_compress_literals",
    "lib/compress/zstd_compress_sequences",
    "lib/compress/zstd_compress_superblock",
    "lib/compress/zstd_double_fast",
    "lib/compress/zstd_fast",
    "lib/compress/zstd_lazy",
    "lib/compress/zstd_ldm",
    "lib/compress/zstd_opt",
    "lib/compress/zstd_preSplit",
    "lib/compress/zstdmt_compress",
    "lib/decompress/huf_decompress",
    "lib/decompress/zstd_ddict",
    "lib/decompress/zstd_decompress",
    "lib/decompress/zstd_decompress_block",
    "lib/dictBuilder/cover",
    "lib/dictBuilder/divsufsort",
    "lib/dictBuilder/fastcover",
    "lib/dictBuilder/zdict",
];

/// A materialized ports tree with empty stand-ins for the zstd 1.6.0 sources.
///
/// Upstream selects them with `$(wildcard)`, so the transpiler needs the
/// fetched tree to enumerate them; the content is irrelevant to the parse.
///
/// # Panics
///
/// Panics when the stand-in files cannot be written.
#[must_use]
pub fn zstd_1_6_0_ports() -> TempTree {
    let tree = TempTree::new();
    for stem in ZSTD_1_6_0_SOURCE_STEMS {
        let path = tree.0.join("zstd/zstd-1.6.0").join(format!("{stem}.c"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
    tree
}

/// The explicitly selected AROS source tree used by contract tests.
///
/// The tools repository is deliberately independent of an AROS checkout, so
/// tests which validate real MetaMake declarations must never infer a source
/// tree from the Cargo workspace's location.
///
/// # Panics
///
/// Panics when `AROS_TEST_SOURCE_ROOT` is absent, cannot be resolved or does
/// not contain the required AROS source-tree markers.
#[must_use]
pub fn root() -> PathBuf {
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

/// Historical Mesa 20 oracle, never substituted for the current source tree.
///
/// # Panics
///
/// Panics if the regression checkout is unset or cannot be canonicalized.
#[must_use]
pub fn mesa20_root() -> PathBuf {
    let configured = std::env::var_os("AROS_TEST_MESA20_SOURCE_ROOT")
        .expect("AROS_TEST_MESA20_SOURCE_ROOT must name the pinned Mesa 20 checkout");
    PathBuf::from(configured)
        .canonicalize()
        .expect("AROS_TEST_MESA20_SOURCE_ROOT must resolve to a directory")
}

/// A concrete target profile, the way CMake derives one for a preset.
#[must_use]
pub fn target_context(cpu: &str, platform: &str, float_abi: &str) -> TargetContext {
    TargetContext {
        cpu: Some(cpu.to_owned()),
        platform: Some(platform.to_owned()),
        family: Some(String::new()),
        variant: Some(String::new()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some(if cpu == "x86_64" { "i386" } else { "" }.to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(float_abi.to_owned()),
        ..TargetContext::default()
    }
}

/// The directory variables of the real tree.
#[must_use]
pub fn dirs() -> DirVars {
    DirVars::load(&root())
}
