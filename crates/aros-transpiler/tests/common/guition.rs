//! One pinned producer contract per Guition test invocation.
use aros_common::{
    native_build_contract::{load_bound_native_build_contract, LoadedNativeBuildContract},
    TargetProfile,
};
use std::path::Path;

pub fn load(root: &Path) -> (TargetProfile, LoadedNativeBuildContract) {
    let board = match std::env::var("AROS_TEST_P4_BOARD").as_deref() {
        Ok("jc1060p470c-v1") => "jc1060p470c-v1",
        Ok("jc1060p470c-v2") | Err(std::env::VarError::NotPresent) => "jc1060p470c-v2",
        other => panic!("unsupported Guition board selection {other:?}"),
    };
    let name = format!("esp32p4-{board}");
    let profiles = TargetProfile::load_config_or_builtin(&root.join("aros-targets.toml")).unwrap();
    let profile = profiles
        .targets
        .into_iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("missing profile {name}"));
    assert_eq!(profile.transpiler.as_ref().unwrap().variant, "smp");
    let loaded = load_bound_native_build_contract(
        root,
        Path::new(profile.native_build_contract.as_deref().unwrap()),
        &profile,
    )
    .unwrap();
    assert_eq!(
        loaded.sha256.as_str(),
        std::env::var("AROS_TEST_NATIVE_CONTRACT_SHA256").expect("pin Guition contract bytes")
    );
    let vars = loaded
        .contract
        .make_variables_for_host(aros_common::target::native_host_key().unwrap_or(""))
        .unwrap();
    assert_eq!(vars.get("P4_BOARD").map(String::as_str), Some(board));
    (profile, loaded)
}
