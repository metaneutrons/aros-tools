use aros_common::TargetProfile;
use std::path::{Path, PathBuf};

pub fn select(root: &Path, name: &str) -> (PathBuf, TargetProfile) {
    let producer = std::path::PathBuf::from(
        std::env::var_os("AROS_TEST_NATIVE_PRODUCER").expect("select a producer export directory"),
    )
    .canonicalize()
    .unwrap();
    assert!(!producer.starts_with(root.canonicalize().unwrap()));
    let config =
        aros_common::canonical_source_file(&producer, Path::new("aros-targets.toml")).unwrap();
    assert!(config.is_file());
    let profiles = TargetProfile::load_config(&config).unwrap();
    let mut selected = profiles.targets.into_iter().filter(|p| p.name == name);
    let profile = selected
        .next()
        .unwrap_or_else(|| panic!("missing profile {name}"));
    assert!(selected.next().is_none(), "ambiguous profile {name}");
    (producer, profile)
}
