//! One pinned producer contract per Guition test invocation.
#[path = "producer.rs"]
pub mod producer;
use aros_common::{
    native_build_contract::{load_profile_producer_contract, LoadedNativeBuildContract},
    TargetProfile,
};
use std::path::Path;

pub fn load(root: &Path) -> (TargetProfile, LoadedNativeBuildContract) {
    let board = board::selected();
    let name = format!("esp32p4-{board}");
    let (producer, profile) = producer::select(root, &name);
    assert_eq!(profile.transpiler.as_ref().unwrap().variant, "smp");
    let pin = std::env::var("AROS_TEST_NATIVE_CONTRACT_SHA256")
        .expect("pin Guition contract bytes")
        .parse()
        .unwrap();
    let loaded = load_profile_producer_contract(root, &producer, &profile, &pin).unwrap();
    let vars = loaded
        .contract
        .make_variables_for_host(aros_common::target::native_host_key().unwrap_or(""))
        .unwrap();
    assert_eq!(vars.get("P4_BOARD").map(String::as_str), Some(board));
    (profile, loaded)
}

#[path = "board.rs"]
pub mod board;
