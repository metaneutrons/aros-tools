//! Bind native graphs to one independently pinned, revision-specific SDK export.
use aros_common::{
    Sha256Digest, TargetProfile, measure_regular_file_bounded,
    native_build_contract::load_profile_producer_contract, sha256_bytes,
    target::sdk_control_bundle,
};
use miette::{IntoDiagnostic, Result, WrapErr, bail, miette};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(clap::Args)]
pub struct SyncValidation {
    /// Skip standalone-candidate target-graph validation
    #[arg(long = "no-transpile", action = clap::ArgAction::SetFalse)]
    pub(super) transpile: bool,

    /// Validate native build graphs using this external SDK producer export
    #[arg(
        long,
        value_name = "DIR",
        requires = "native_manifest_sha256",
        conflicts_with = "transpile"
    )]
    native_producer: Option<PathBuf>,

    /// Independently reviewed SHA-256 of the producer's manifest.json
    #[arg(long, value_name = "SHA256", requires = "native_producer")]
    native_manifest_sha256: Option<Sha256Digest>,
}

type Pins = BTreeMap<String, Sha256Digest>;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    revision: String,
    control_sha256: Sha256Digest,
    build_contracts: Pins,
    contracts: Pins,
}

pub(super) struct Producer {
    root: PathBuf,
    builds: Pins,
}

fn read(path: &Path) -> Result<Vec<u8>> {
    measure_regular_file_bounded(path, 1024 * 1024)
        .into_diagnostic()
        .wrap_err_with(|| format!("could not measure {}", path.display()))?
        .map(|(_, bytes)| bytes)
        .ok_or_else(|| miette!("missing producer file {}", path.display()))
}

fn check_catalog<'a>(pins: &Pins, expected: impl Iterator<Item = &'a String>) -> Result<()> {
    if pins.keys().collect::<BTreeSet<_>>() != expected.collect() {
        bail!("producer contract catalog does not match the candidate profiles");
    }
    Ok(())
}

impl SyncValidation {
    pub(super) fn bind(
        &self,
        checkout: &Path,
        commit: &str,
        profiles: &[TargetProfile],
    ) -> Result<Option<Producer>> {
        let (root, pin) = match (&self.native_producer, &self.native_manifest_sha256) {
            (None, None) => return Ok(None),
            (Some(root), Some(pin)) if self.transpile => {
                (root.canonicalize().into_diagnostic()?, pin)
            }
            _ => {
                bail!("native graph validation requires a producer and manifest pin");
            }
        };
        let source = checkout.canonicalize().into_diagnostic()?;
        if root.starts_with(&source) || source.starts_with(&root) {
            bail!("producer must be separate from the candidate");
        }
        let bytes = read(&root.join("manifest.json"))?;
        if &sha256_bytes(&bytes) != pin {
            bail!("producer manifest SHA-256 mismatch");
        }
        let manifest: Manifest = serde_json::from_slice(&bytes).into_diagnostic()?;
        if manifest.schema != 1 || manifest.revision != commit {
            bail!("producer manifest must use schema 1 and candidate revision {commit}");
        }
        let control = sdk_control_bundle();
        if manifest.control_sha256 != sha256_bytes(format!("{control}\n").as_bytes())
            || control["profiles"].as_str().map(str::as_bytes)
                != Some(read(&root.join("aros-targets.toml"))?.as_slice())
            || crate::repo::load_target_profiles(&root)? != profiles
        {
            bail!("producer control bundle or candidate profiles differ from the approved catalog");
        }
        check_catalog(
            &manifest.build_contracts,
            profiles
                .iter()
                .filter_map(|p| p.native_build_contract.as_ref()),
        )?;
        check_catalog(
            &manifest.contracts,
            profiles.iter().flat_map(|p| {
                p.native_consumer_contract
                    .iter()
                    .chain(&p.sdk_consumer_contract)
            }),
        )?;
        for (relative, expected) in &manifest.contracts {
            let file =
                aros_common::canonical_source_file(&root, Path::new(relative)).into_diagnostic()?;
            if &sha256_bytes(&read(&file)?) != expected {
                bail!("producer consumer contract SHA-256 mismatch for {relative}");
            }
        }
        let producer = Producer {
            root,
            builds: manifest.build_contracts,
        };
        for profile in profiles
            .iter()
            .filter(|p| p.native_build_contract.is_some())
        {
            let loaded = load_profile_producer_contract(
                checkout,
                &producer.root,
                profile,
                producer.pin(profile)?,
            )
            .into_diagnostic()?;
            if loaded.contract.source_baseline != commit {
                bail!(
                    "native build contract for {} targets another revision",
                    profile.name
                );
            }
        }
        Ok(Some(producer))
    }
}

impl Producer {
    fn pin(&self, profile: &TargetProfile) -> Result<&Sha256Digest> {
        profile
            .native_build_contract
            .as_ref()
            .and_then(|key| self.builds.get(key))
            .ok_or_else(|| miette!("missing producer build contract for {}", profile.name))
    }

    pub(super) fn configure(&self, command: &mut Command, profile: &TargetProfile) -> Result<()> {
        command
            .args(["--native-profile", &profile.name, "--native-producer"])
            .arg(&self.root)
            .args(["--native-contract-sha256", self.pin(profile)?.as_str()]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn native_options_are_atomic_and_require_graph_validation() {
        let hash = "a".repeat(64);
        let root = "--native-producer";
        let pin = "--native-manifest-sha256";
        for args in [
            vec![root, "sdk"],
            vec![pin, &hash],
            vec![root, "sdk", pin, "bad"],
            vec![root, "sdk", pin, &hash, "--no-transpile"],
        ] {
            assert!(
                crate::Cli::try_parse_from(["aros", "source", "sync"].into_iter().chain(args))
                    .is_err()
            );
        }
        crate::Cli::try_parse_from(["aros", "source", "sync", root, "sdk", pin, &hash]).unwrap();
    }

    #[test]
    fn configured_export_binds_each_native_profile_to_its_own_pin() {
        let Some(dir) = std::env::var_os("AROS_TEST_NATIVE_PRODUCER") else {
            return;
        };
        let root = PathBuf::from(dir);
        let source = PathBuf::from(std::env::var_os("AROS_TEST_SOURCE_ROOT").unwrap());
        let revision = std::env::var("AROS_TEST_REVISION").unwrap();
        let profiles = crate::repo::load_target_profiles(&source).unwrap();
        let bytes = read(&root.join("manifest.json")).unwrap();
        let options = SyncValidation {
            transpile: true,
            native_producer: Some(root.clone()),
            native_manifest_sha256: Some(sha256_bytes(&bytes)),
        };
        let producer = options
            .bind(&source, &revision, &profiles)
            .unwrap()
            .unwrap();
        assert!(!producer.builds.is_empty());
        for profile in profiles {
            let Some(relative) = &profile.native_build_contract else {
                assert!(producer.pin(&profile).is_err());
                continue;
            };
            let expected = sha256_bytes(&read(&root.join(relative)).unwrap());
            let mut command = Command::new("aros-transpiler");
            producer.configure(&mut command, &profile).unwrap();
            let arguments = command.get_args().collect::<Vec<_>>();
            assert_eq!(arguments[0], "--native-profile");
            assert_eq!(arguments[1], profile.name.as_str());
            assert_eq!(arguments[2], "--native-producer");
            assert_eq!(arguments[3], root.canonicalize().unwrap().as_os_str());
            assert_eq!(arguments[4], "--native-contract-sha256");
            assert_eq!(arguments[5], expected.as_str());
        }
    }

    #[test]
    fn rejects_drift_before_launching_the_transpiler() {
        let source = tempfile::tempdir().unwrap();
        let export = tempfile::tempdir().unwrap();
        let profiles = crate::repo::load_target_profiles(source.path()).unwrap();
        let control = sdk_control_bundle();
        let catalog = control["profiles"].as_str().unwrap();
        let manifest = serde_json::json!({
            "schema": 1, "revision": "candidate",
            "control_sha256": sha256_bytes(format!("{control}\n").as_bytes()),
            "contracts": {}, "build_contracts": {}
        });
        let bytes = serde_json::to_vec(&manifest).unwrap();
        std::fs::write(export.path().join("manifest.json"), &bytes).unwrap();
        let reject = |pin, commit: &str, reason: &str| {
            let options = SyncValidation {
                transpile: true,
                native_producer: Some(export.path().to_owned()),
                native_manifest_sha256: Some(pin),
            };
            let error = options
                .bind(source.path(), commit, &profiles)
                .err()
                .unwrap();
            assert!(error.to_string().contains(reason), "{error}");
        };
        reject(sha256_bytes(b"other"), "candidate", "SHA-256 mismatch");
        reject(sha256_bytes(&bytes), "another", "candidate revision");
        let file = export.path().join("aros-targets.toml");
        std::fs::write(&file, format!("{catalog}\n")).unwrap();
        reject(sha256_bytes(&bytes), "candidate", "approved catalog");
        std::fs::write(file, catalog).unwrap();
        reject(sha256_bytes(&bytes), "candidate", "contract catalog");
    }
}
