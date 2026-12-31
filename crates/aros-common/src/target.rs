use crate::arch::Architecture;
use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

const SDK_TEMPLATES: &str = include_str!("../config/sdk-control/templates.json");

/// Toolchain gate prefixes shared by the SDK producer and standalone LLVM
/// builds. Keep explicit empty values (enabled) distinct from absent keys.
#[must_use]
pub fn sdk_toolchain_prefixes() -> &'static std::collections::BTreeMap<String, String> {
    static PREFIXES: std::sync::LazyLock<std::collections::BTreeMap<String, String>> =
        std::sync::LazyLock::new(|| {
            let templates: serde_json::Value =
                serde_json::from_str(SDK_TEMPLATES).expect("valid embedded SDK templates");
            templates["common"]["contract"]["make_variables"]
                .as_object()
                .expect("SDK make variables")
                .iter()
                .filter(|(name, _)| name.ends_with("_TOOLCHAINSUPPORT"))
                .map(|(name, value)| {
                    (
                        name.clone(),
                        value.as_str().expect("toolchain prefix").to_owned(),
                    )
                })
                .collect()
        });
    &PREFIXES
}

/// Require all selectors of a named distribution, including on SDK-only loads.
/// A fixed-board export must never impersonate a named distribution.
pub(crate) fn validate_preset(
    profile: &TargetProfile,
    variables: &std::collections::BTreeMap<String, String>,
) -> std::result::Result<(), String> {
    #[derive(Deserialize)]
    struct Policy {
        presets: HashMap<String, HashMap<String, String>>,
    }
    let policy: Policy = serde_json::from_str(SDK_TEMPLATES).map_err(|e| e.to_string())?;
    if let Some(preset) = policy.presets.get(&profile.name) {
        for (key, value) in preset {
            if variables.get(key) != Some(value) {
                return Err(format!("{} requires {key}={value}", profile.name));
            }
        }
        let builtin = TargetProfile::parse_config(BUILT_IN_CONFIG, BUILT_IN_CONFIG_PATH)
            .map_err(|e| e.to_string())?;
        let expected = builtin
            .targets
            .iter()
            .find(|p| p.name == profile.name)
            .ok_or("missing built-in preset")?;
        if expected != profile {
            return Err("distribution target differs from the built-in profile".into());
        }
    } else if variables.get("P4_PROFILE").is_some_and(|v| v != "custom") {
        return Err("unexpected distribution profile".into());
    }
    if profile.platform == "esp32p4" && variables.get("P4_BOARD") != Some(&profile.bsp) {
        return Err("P4 board differs from the selected wiring".into());
    }
    Ok(())
}

const BUILT_IN_CONFIG_PATH: &str = "<built-in aros-targets.toml>";
/// Versioned, checkout-independent SDK inputs for the toolchain producer.
#[must_use]
pub fn sdk_control_bundle() -> serde_json::Value {
    serde_json::json!({
        "schema": 1,
        "profiles": BUILT_IN_CONFIG,
        "templates": SDK_TEMPLATES,
        "assets": {
            "sdk-control/guition/config.mk": include_str!("../config/sdk-control/guition/config.mk"),
            "sdk-control/guition/probes/application.c": include_str!("../config/sdk-control/guition/probes/application.c"),
            "sdk-control/guition/probes/application.cpp": include_str!("../config/sdk-control/guition/probes/application.cpp"),
            "sdk-control/llvm/config.mk": include_str!("../config/sdk-control/llvm/config.mk"),
            "sdk-control/llvm/probes/application.c": include_str!("../config/sdk-control/llvm/probes/application.c"),
            "sdk-control/llvm/probes/application.cpp": include_str!("../config/sdk-control/llvm/probes/application.cpp")
        }
    })
}

const BUILT_IN_CONFIG: &str = include_str!("../config/aros-targets.toml");

/// Current native host key shared by producer inspection and consumer lookup.
/// This is a host mapping, not a target profile or qualification claim.
#[must_use]
pub fn native_host_key() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("macos-aarch64"),
        ("macos", "x86_64") => Some("macos-x86_64"),
        ("linux", "x86_64") => Some("linux-x86_64"),
        ("linux", "aarch64") => Some("linux-aarch64"),
        _ => None,
    }
}

/// Host compiler asset declaration per host platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostCompilerAssetConfig {
    pub asset: String,
    #[serde(default)]
    pub sha256: Option<String>,
}

/// Declarative host compiler configuration loaded from `aros-targets.toml`.
///
/// This is deliberately separate from the AROS cross-toolchain release lock.
/// The host compiler can bootstrap builds, but it does not contain the AROS
/// target runtimes or C++ standard library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostCompilerConfig {
    pub llvm_version: String,
    pub base_url: String,
    #[serde(default)]
    pub hosts: HashMap<String, HostCompilerAssetConfig>,
}

/// Root structure of `aros-targets.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArosConfig {
    #[serde(default, alias = "toolchain")]
    pub host_compiler: Option<HostCompilerConfig>,
    #[serde(default)]
    pub targets: Vec<TargetProfile>,
}

/// Target Profile representing a specific hardware board or configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TargetProfile {
    pub name: String,
    /// Explicit compiler/runtime profile shared by compatible board presets.
    /// Absence preserves the historic same-named compiler selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toolchain_profile: Option<String>,
    pub arch: Architecture,
    pub platform: String,
    pub bsp: String,
    #[serde(default)]
    pub features: Vec<String>,
    #[serde(default)]
    pub float_abi: Option<String>,
    /// Bootloader the target images are built for.
    ///
    /// Absent means "derive it from the platform", which is what every current
    /// profile wants: only `pc` takes one. Declaring it explicitly stays
    /// possible so a future platform is not forced through this default.
    #[serde(default)]
    pub bootloader: Option<String>,
    /// Complete MetaMake selector context. Source synchronization
    /// refuses a profile that does not declare it.
    #[serde(default)]
    pub transpiler: Option<TranspilerProfile>,
    /// Source-owned public ABI decisions used while bootstrapping SDK headers.
    /// Absence preserves the existing platform contracts; it never enables an
    /// unknown platform implicitly.
    #[serde(default)]
    pub bootstrap_abi: Option<BootstrapAbiProfile>,
    /// Explicit source-relative native build export; never discovered by name.
    #[serde(default)]
    pub native_build_contract: Option<String>,
    /// Source-owned native compiler-consumer graph, without boot/media claims.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_consumer_contract: Option<String>,
    /// Source-owned generic SDK consumer contract, independent of compiler ABI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sdk_consumer_contract: Option<String>,
}

/// Public ABI configuration, independent of runtime SMP enablement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootstrapAbiProfile {
    pub flavour: String,
    pub platform_smp: bool,
}

/// Checkout-owned MetaMake selectors that cannot be inferred from CPU and
/// platform without silently changing target semantics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranspilerProfile {
    pub family: String,
    pub variant: String,
    pub toolchain: String,
    pub cpu32: String,
    pub use_mmu: bool,
    /// Explicit MetaMake OPT_MESAGL selector; absence preserves older profiles.
    #[serde(default)]
    pub mesa_version: Option<String>,
}

impl TargetProfile {
    /// The compiler/runtime identity selected by this source target.
    #[must_use]
    pub fn toolchain_profile(&self) -> &str {
        self.toolchain_profile.as_deref().unwrap_or(&self.name)
    }

    /// The bootloader this profile builds for.
    ///
    /// `CMakePresets.json` set `AROS_TARGET_BOOTLOADER` to `grub2gfx` for the
    /// `pc` platform and to the empty string everywhere else, so the default is
    /// exactly that rule rather than a new decision.
    #[must_use]
    pub fn bootloader(&self) -> &str {
        match self.bootloader.as_deref() {
            Some(explicit) => explicit,
            None if self.platform == "pc" => "grub2gfx",
            None => "",
        }
    }

    /// Load targets from the authoritative configuration file.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be read, parsed, or validated.
    pub fn load_from_file(path: &Path) -> Result<Vec<Self>> {
        Ok(Self::load_config(path)?.targets)
    }

    /// Load the full authoritative configuration, failing on missing or empty data.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be read, parsed, or validated.
    pub fn load_config(path: &Path) -> Result<ArosConfig> {
        let content =
            fs::read_to_string(path).map_err(|error| crate::error::ArosError::Configuration {
                file: path.display().to_string(),
                message: format!("cannot read configuration: {error}"),
            })?;
        parse_config(&content, &path.display().to_string())
    }

    /// Parse an already bounded source-owned configuration without a fallback.
    ///
    /// # Errors
    ///
    /// Returns an error for malformed or invalid target declarations.
    pub fn parse_config(content: &str, label: &str) -> Result<ArosConfig> {
        parse_config(content, label)
    }

    /// Load a checkout override when present, otherwise use the profiles and
    /// host-compiler contract embedded in this aros-tools build.
    ///
    /// A malformed or unreadable checkout override never falls back silently:
    /// only an absent `aros-targets.toml` selects the built-in contract.
    ///
    /// # Errors
    ///
    /// Returns an error when an existing override cannot be read, parsed, or
    /// validated, or when the built-in contract is invalid.
    pub fn load_config_or_builtin(path: &Path) -> Result<ArosConfig> {
        match fs::symlink_metadata(path) {
            Ok(_) => Self::load_config(path),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                parse_config(BUILT_IN_CONFIG, BUILT_IN_CONFIG_PATH)
            }
            Err(error) => Err(crate::error::ArosError::Configuration {
                file: path.display().to_string(),
                message: format!("cannot inspect configuration: {error}"),
            }),
        }
    }
}

fn parse_config(content: &str, label: &str) -> Result<ArosConfig> {
    let config: ArosConfig =
        toml::from_str(content).map_err(|error| crate::error::ArosError::Configuration {
            file: label.to_owned(),
            message: error.to_string(),
        })?;
    validate_config(label, &config)?;
    Ok(config)
}

fn validate_config(label: &str, config: &ArosConfig) -> Result<()> {
    let invalid = |message: String| crate::error::ArosError::Configuration {
        file: label.to_owned(),
        message,
    };
    if config.targets.is_empty() {
        return Err(invalid("the required `targets` array is empty".to_string()));
    }
    let mut names = HashSet::new();
    for (index, target) in config.targets.iter().enumerate() {
        if !safe_token(&target.name) {
            return Err(invalid(format!(
                "targets[{index}].name must be a non-empty portable token"
            )));
        }
        if !names.insert(target.name.as_str()) {
            return Err(invalid(format!(
                "target name {:?} is declared more than once",
                target.name
            )));
        }
        if target
            .toolchain_profile
            .as_deref()
            .is_some_and(|value| !safe_token(value) || matches!(value, "." | ".."))
        {
            return Err(invalid(format!(
                "target {:?} has an invalid toolchain_profile token",
                target.name
            )));
        }
        for (field, value) in [("platform", &target.platform), ("bsp", &target.bsp)] {
            if !safe_token(value) {
                return Err(invalid(format!(
                    "target {:?} has an invalid {field} token",
                    target.name
                )));
            }
        }
        let mut features = HashSet::new();
        for feature in &target.features {
            if !safe_token(feature) || !features.insert(feature.as_str()) {
                return Err(invalid(format!(
                    "target {:?} has an invalid or duplicate feature {feature:?}",
                    target.name
                )));
            }
        }
        if target
            .float_abi
            .as_deref()
            .is_some_and(|value| !safe_token(value))
        {
            return Err(invalid(format!(
                "target {:?} has an invalid float_abi token",
                target.name
            )));
        }
        if let Some(transpiler) = &target.transpiler {
            for (field, value, empty_allowed) in [
                ("family", &transpiler.family, true),
                ("variant", &transpiler.variant, true),
                ("toolchain", &transpiler.toolchain, false),
                ("cpu32", &transpiler.cpu32, true),
            ] {
                if (!empty_allowed && value.is_empty()) || (!value.is_empty() && !safe_token(value))
                {
                    return Err(invalid(format!(
                        "target {:?} has an invalid transpiler.{field} token",
                        target.name
                    )));
                }
            }
            if transpiler
                .mesa_version
                .as_deref()
                .is_some_and(|value| !safe_token(value))
            {
                return Err(invalid(format!(
                    "target {:?} has an invalid transpiler.mesa_version token",
                    target.name
                )));
            }
        }
        if let Some(abi) = &target.bootstrap_abi
            && !matches!(abi.flavour.as_str(), "native" | "standalone" | "emulation")
        {
            return Err(invalid(format!(
                "target {:?} has an unsupported bootstrap_abi.flavour",
                target.name
            )));
        }
        for (field, path) in [
            ("native_build_contract", &target.native_build_contract),
            ("native_consumer_contract", &target.native_consumer_contract),
            ("sdk_consumer_contract", &target.sdk_consumer_contract),
        ] {
            let Some(path) = path else { continue };
            if path.len() > 1024
                || path.split('/').any(|part| {
                    !safe_token(part) || matches!(part, "." | "..") || part.starts_with('-')
                })
            {
                return Err(invalid(format!(
                    "target {:?} has an unsafe {field} path",
                    target.name
                )));
            }
        }
    }
    if let Some(host) = &config.host_compiler {
        if host.llvm_version.trim().is_empty() || host.base_url.trim().is_empty() {
            return Err(invalid(
                "host_compiler requires non-empty llvm_version and base_url".to_string(),
            ));
        }
        for (key, asset) in &host.hosts {
            if !safe_token(key) || asset.asset.trim().is_empty() {
                return Err(invalid(format!(
                    "host_compiler host {key:?} has an invalid key or empty asset"
                )));
            }
            if asset
                .sha256
                .as_deref()
                .is_some_and(|value| crate::Sha256Digest::parse(value).is_err())
            {
                return Err(invalid(format!(
                    "host_compiler host {key:?} has an invalid SHA-256 digest"
                )));
            }
        }
    }
    Ok(())
}

fn safe_token(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'+'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatible_board_targets_select_an_explicit_shared_compiler_profile() {
        let base = "[[targets]]\nname='board-a'\narch='riscv32'\nplatform='custom'\nbsp='custom'\n";
        let default = parse_config(base, "fixture").unwrap();
        assert_eq!(default.targets[0].toolchain_profile(), "board-a");
        let shared = parse_config(
            &format!(
                "{base}toolchain_profile='rv32-aros'\n{}toolchain_profile='rv32-aros'\n",
                base.replace("board-a", "board-b")
            ),
            "fixture",
        )
        .unwrap();
        assert_eq!(shared.targets.len(), 2);
        assert!(
            shared
                .targets
                .iter()
                .all(|profile| profile.toolchain_profile() == "rv32-aros")
        );
        for value in ["", ".", "..", "../other", "https://remote", "two profiles"] {
            assert!(
                parse_config(&format!("{base}toolchain_profile='{value}'\n"), "fixture").is_err()
            );
        }
    }

    #[test]
    fn bootstrap_abi_is_explicit_complete_and_closed() {
        let base = "[[targets]]\nname='arbitrary-board'\narch='riscv32'\nplatform='custom'\nbsp='custom'\n";
        let config = parse_config(
            &format!("{base}[targets.bootstrap_abi]\nflavour='standalone'\nplatform_smp=false\n"),
            "fixture",
        )
        .unwrap();
        assert_eq!(
            config.targets[0].bootstrap_abi.as_ref().unwrap(),
            &BootstrapAbiProfile {
                flavour: "standalone".into(),
                platform_smp: false,
            }
        );
        for fields in [
            "flavour='unknown'\nplatform_smp=false\n",
            "flavour='standalone'\n",
            "platform_smp=false\n",
            "flavour='standalone'\nplatform_smp=false\ncommand='unsafe'\n",
            "flavour='standalone'\nplatform_smp='OFF'\n",
        ] {
            assert!(
                parse_config(
                    &format!("{base}[targets.bootstrap_abi]\n{fields}"),
                    "fixture"
                )
                .is_err()
            );
        }
    }

    #[test]
    fn accepts_legacy_toolchain_table_as_host_compiler() {
        let config: ArosConfig = toml::from_str(
            r#"
                [toolchain]
                llvm_version = "18.1.8"
                base_url = "https://example.invalid/llvm"

                [toolchain.hosts.linux-x86_64]
                asset = "llvm.tar.xz"
            "#,
        )
        .unwrap();

        let host_compiler = config.host_compiler.unwrap();
        assert_eq!(host_compiler.llvm_version, "18.1.8");
        assert_eq!(host_compiler.hosts["linux-x86_64"].asset, "llvm.tar.xz");
    }

    #[test]
    fn missing_configuration_fails_closed() {
        let directory = tempfile::tempdir().unwrap();
        let error =
            TargetProfile::load_from_file(&directory.path().join("missing.toml")).unwrap_err();
        assert!(matches!(error, crate::ArosError::Configuration { .. }));
    }

    #[test]
    fn absent_checkout_configuration_uses_complete_built_in_contract() {
        let directory = tempfile::tempdir().unwrap();
        let config =
            TargetProfile::load_config_or_builtin(&directory.path().join("aros-targets.toml"))
                .unwrap();

        assert!(config.host_compiler.is_some());
        assert_eq!(
            config
                .targets
                .iter()
                .map(|profile| profile.name.as_str())
                .collect::<Vec<_>>(),
            [
                "pc-x86_64",
                "rpi-aarch64",
                "arm-raspi",
                "opensbi-riscv64",
                "pc-x86_64-gnu",
                "rpi-aarch64-gnu",
                "arm-raspi-gnu",
                "esp32p4",
                "esp32p4-guition",
                "esp32p4-jc1060p470c-v1",
                "esp32p4-jc1060p470c-v2"
            ]
        );
        assert!(
            config
                .targets
                .iter()
                .all(|profile| profile.transpiler.is_some())
        );
    }

    #[test]
    fn malformed_checkout_override_never_falls_back_to_built_ins() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("aros-targets.toml");
        fs::write(&path, "not valid toml = [").unwrap();

        let error = TargetProfile::load_config_or_builtin(&path).unwrap_err();
        assert!(matches!(error, crate::ArosError::Configuration { .. }));
        assert!(error.to_string().contains(&path.display().to_string()));
    }

    #[test]
    fn empty_target_list_fails_closed() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("aros-targets.toml");
        fs::write(&path, "[host_compiler]\nllvm_version='18'\nbase_url='x'\n").unwrap();
        let error = TargetProfile::load_from_file(&path).unwrap_err();
        assert!(matches!(error, crate::ArosError::Configuration { .. }));
    }

    #[test]
    fn duplicate_targets_and_unknown_fields_fail_closed() {
        for content in [
            "[[targets]]\nname='same'\narch='arm'\nplatform='raspi'\nbsp='one'\n\
             [[targets]]\nname='same'\narch='arm'\nplatform='raspi'\nbsp='two'\n",
            "[[targets]]\nname='arm'\narch='arm'\nplatform='raspi'\nbsp='one'\ntypo=true\n",
        ] {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("aros-targets.toml");
            fs::write(&path, content).unwrap();
            assert!(matches!(
                TargetProfile::load_from_file(&path),
                Err(crate::ArosError::Configuration { .. })
            ));
        }
    }

    #[test]
    fn explicit_transpiler_context_is_typed_and_closed() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("aros-targets.toml");
        fs::write(
            &path,
            "[[targets]]\nname='pc-x86_64'\narch='x86_64'\nplatform='pc'\nbsp='generic'\n\
             [targets.transpiler]\nfamily=''\nvariant=''\ntoolchain='llvm'\ncpu32='i386'\nuse_mmu=true\nmesa_version='26.0.0'\n",
        )
        .unwrap();
        let profile = TargetProfile::load_from_file(&path).unwrap().remove(0);
        let context = profile.transpiler.unwrap();
        assert_eq!(context.toolchain, "llvm");
        assert_eq!(context.cpu32, "i386");
        assert!(context.use_mmu);
        assert_eq!(context.mesa_version.as_deref(), Some("26.0.0"));

        let unsafe_version = directory.path().join("unsafe-version.toml");
        fs::write(
            &unsafe_version,
            "[[targets]]\nname='pc'\narch='x86_64'\nplatform='pc'\nbsp='generic'\n\
             [targets.transpiler]\nfamily=''\nvariant=''\ntoolchain='llvm'\ncpu32='i386'\nuse_mmu=true\nmesa_version='26.0.0;bad'\n",
        )
        .unwrap();
        assert!(
            TargetProfile::load_from_file(&unsafe_version)
                .unwrap_err()
                .to_string()
                .contains("invalid transpiler.mesa_version")
        );

        let unknown = directory.path().join("unknown.toml");
        fs::write(
            &unknown,
            "[[targets]]\nname='pc'\narch='x86_64'\nplatform='pc'\nbsp='generic'\n\
             [targets.transpiler]\nfamily=''\nvariant=''\ntoolchain='llvm'\ncpu32='i386'\nuse_mmu=true\ntypo=true\n",
        )
        .unwrap();
        assert!(TargetProfile::load_from_file(&unknown).is_err());
    }
}
