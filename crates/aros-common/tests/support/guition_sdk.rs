use aros_common::{
    native_consumer_contract::{
        load_producer_native_consumer_contract, LoadedNativeConsumerContract,
    },
    TargetProfile,
};
use std::path::{Path, PathBuf};

use super::{board, producer};

pub fn load(root: &Path) -> (PathBuf, TargetProfile, LoadedNativeConsumerContract) {
    let (dir, profile) = producer::select(root, board::preset());
    assert_eq!(profile.transpiler.as_ref().unwrap().variant, "smp");
    let pin = std::env::var("AROS_TEST_NATIVE_CONSUMER_SHA256")
        .expect("pin Guition SDK contract")
        .parse()
        .unwrap();
    let loaded = load_producer_native_consumer_contract(root, &dir, &profile, &pin).unwrap();
    loaded.contract.require_native_sdk_link_probes().unwrap();
    assert_eq!(loaded.contract.make_variables["P4_BOARD"], profile.bsp);
    (dir, profile, loaded)
}
