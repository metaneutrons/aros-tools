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

#[path = "../../aros-common/tests/support/guition.rs"]
pub(crate) mod guition;

use guition::{board, producer};

pub(crate) fn guition_sdk(
    root: &std::path::Path,
) -> (
    aros_common::TargetProfile,
    aros_common::native_consumer_contract::NativeConsumerContract,
) {
    let board = board::selected();
    let (dir, profile) = producer::select(root, &format!("esp32p4-{board}"));
    assert_eq!(profile.transpiler.as_ref().unwrap().variant, "smp");
    let pin = std::env::var("AROS_TEST_NATIVE_CONSUMER_SHA256")
        .expect("pin Guition SDK contract")
        .parse()
        .unwrap();
    let contract = aros_common::native_consumer_contract::load_producer_native_consumer_contract(
        root, &dir, &profile, &pin,
    )
    .unwrap()
    .contract;
    contract.require_native_sdk_link_probes().unwrap();
    assert_eq!(contract.make_variables.get("P4_BOARD").unwrap(), board);
    (profile, contract)
}

pub(crate) enum GuitionContract {
    Build,
    Sdk,
}

impl GuitionContract {
    pub(crate) fn context(self, root: &std::path::Path) -> TargetContext {
        let host = aros_common::target::native_host_key().unwrap();
        macro_rules! fields {
            ($profile:expr,$contract:expr) => {{
                let c = $contract;
                let vars = c.make_variables_for_host(host).unwrap();
                (
                    $profile,
                    c.abi.source_cpu,
                    vars,
                    c.make_include_bindings,
                    c.generated_make_templates,
                    c.inputs,
                )
            }};
        }
        let (profile, cpu, vars, bindings, templates, inputs) = match self {
            Self::Build => {
                let (profile, loaded) = guition::load(root);
                fields!(profile, loaded.contract)
            }
            Self::Sdk => {
                let (profile, contract) = guition_sdk(root);
                fields!(profile, contract)
            }
        };
        let selectors = profile.transpiler.unwrap();
        let generated_make_templates =
            aros_common::native_make_template::resolve_generated_make_templates(
                root,
                &templates,
                &inputs
                    .iter()
                    .map(|i| (i.path.clone(), i.sha256.clone()))
                    .collect(),
            )
            .unwrap();
        TargetContext {
            cpu: Some(cpu),
            platform: Some(profile.platform),
            family: Some(selectors.family),
            variant: Some(selectors.variant),
            toolchain: Some(selectors.toolchain),
            cpu32: Some(selectors.cpu32),
            use_mmu: Some(if selectors.use_mmu { "1" } else { "0" }.into()),
            float_abi: profile.float_abi,
            make_variables: vars,
            make_include_bindings: bindings,
            native_producer_dir: Some(
                PathBuf::from(std::env::var_os("AROS_TEST_NATIVE_PRODUCER").unwrap())
                    .canonicalize()
                    .unwrap(),
            ),
            native_configuration_inputs: inputs
                .into_iter()
                .map(|i| (i.path, i.sha256.to_string()))
                .collect(),
            generated_make_templates,
            ..TargetContext::default()
        }
    }
}
