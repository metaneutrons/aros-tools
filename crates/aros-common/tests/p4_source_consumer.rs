//! Opt-in checks of the actual source-owned P4 compiler-consumer declaration.
//! Contract validation is not native build, package, media or boot evidence.

use aros_common::native_consumer_contract::load_bound_native_consumer_contract;
#[path = "support/board.rs"]
mod board;
#[path = "support/producer.rs"]
mod producer;
use std::{fs, path::Path};

#[test]
#[ignore = "requires AROS_TEST_P4_SOURCE with the current native SDK declaration"]
fn source_owned_p4_sdk_contract_is_bound_and_rejects_drift() {
    let source = std::env::var_os("AROS_TEST_P4_SOURCE")
        .expect("AROS_TEST_P4_SOURCE selects the source checkout");
    let root = Path::new(&source);
    let board = board::selected();
    let (producer, selected) = producer::select(root, &format!("esp32p4-{board}"));
    let profile = &selected;
    assert_eq!(profile.transpiler.as_ref().unwrap().variant, "smp");
    let relative = Path::new(profile.native_consumer_contract.as_deref().unwrap());
    let pin = std::env::var("AROS_TEST_NATIVE_CONSUMER_SHA256")
        .expect("pin native consumer contract")
        .parse()
        .unwrap();
    let binding = aros_common::native_consumer_contract::load_producer_native_consumer_contract(
        root, &producer, profile, &pin,
    )
    .unwrap();
    let contract = &binding.contract;
    assert_eq!(contract.roots, ["core-linklibs", "includes", "linklibs"]);
    let probes = contract.require_native_sdk_link_probes().unwrap();
    assert_eq!(
        probes.c.source,
        "arch/riscv-esp32p4/native-sdk/probes/application.c"
    );
    assert_eq!(
        probes.cxx.source,
        "arch/riscv-esp32p4/native-sdk/probes/application.cpp"
    );
    assert!(probes.c.libraries.is_empty());
    assert!(probes.cxx.libraries.is_empty());
    assert!(contract
        .inputs
        .iter()
        .any(|input| input.path == probes.c.source));
    assert!(contract
        .inputs
        .iter()
        .any(|input| input.path == probes.cxx.source));
    assert_eq!(contract.abi.source_cpu, "riscv");
    assert_eq!(contract.abi.target_triple, "riscv-aros");
    assert_eq!(contract.abi.isa, "rv32imafc_zicsr_zifencei_zaamo_zalrsc");
    assert_eq!(contract.abi.abi, "ilp32f");
    assert_eq!(contract.abi.code_model, "medany");
    assert!(contract.abi.platform_smp);
    assert!(!contract.abi.use_mmu);
    assert_eq!(contract.make_variables["AROS_TOOLCHAIN_RELEASE"], "0");
    assert_eq!(
        contract.make_variables["CROSSTOOLS_PORTS_INCLUDES"],
        "ports-includes"
    );
    assert_eq!(
        contract.generated_make_templates["compiler/include/geninc.cfg"].substitutions
            ["@ENABLE_EXECSMP@"],
        "#define __AROSEXEC_SMP__"
    );
    let linker_script = "arch/riscv-esp32p4/boot/kobj-romtag.ld";
    assert!(contract
        .inputs
        .iter()
        .any(|input| input.path == linker_script));

    // Copy only the explicitly measured regular inputs into an isolated root.
    // Counterprobes never alter the original source or any build tree.
    let isolated = tempfile::tempdir().unwrap();
    for input in &contract.inputs {
        let destination = isolated.path().join(&input.path);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        let owner = if input.path == "aros-targets.toml" {
            producer.as_path()
        } else {
            root
        };
        fs::copy(owner.join(&input.path), destination).unwrap();
    }
    let contract_path = isolated.path().join(relative);
    fs::create_dir_all(contract_path.parent().unwrap()).unwrap();
    let original = fs::read(&binding.path).unwrap();
    fs::write(&contract_path, &original).unwrap();
    load_bound_native_consumer_contract(isolated.path(), relative, profile).unwrap();

    // The v2 source seal includes both actual application fixtures. A changed
    // copy is rejected without touching the source checkout or build tree.
    let c_probe_path = isolated.path().join(&probes.c.source);
    let original_c_probe = fs::read(&c_probe_path).unwrap();
    fs::write(&c_probe_path, b"/* changed isolated application probe */\n").unwrap();
    let failure = load_bound_native_consumer_contract(isolated.path(), relative, profile)
        .unwrap_err()
        .to_string();
    assert!(failure.contains("measured source input digest differs"));
    fs::write(&c_probe_path, original_c_probe).unwrap();
    load_bound_native_consumer_contract(isolated.path(), relative, profile).unwrap();

    let mut missing_probes: serde_json::Value = serde_json::from_slice(&original).unwrap();
    missing_probes
        .as_object_mut()
        .unwrap()
        .remove("native_sdk_link_probes");
    fs::write(&contract_path, serde_json::to_vec(&missing_probes).unwrap()).unwrap();
    let failure = load_bound_native_consumer_contract(isolated.path(), relative, profile)
        .unwrap_err()
        .to_string();
    assert!(failure.contains("v2 contract requires ordinary SDK links"));
    fs::write(&contract_path, &original).unwrap();
    load_bound_native_consumer_contract(isolated.path(), relative, profile).unwrap();

    for (field, value, reason) in [
        (
            "use_mmu",
            serde_json::json!(true),
            "abi.use_mmu true does not match profile transpiler.use_mmu false",
        ),
        (
            "platform_smp",
            serde_json::json!(false),
            "abi.platform_smp false does not match profile bootstrap ABI platform_smp true",
        ),
        (
            "isa",
            serde_json::json!("rv64imafdc_zicsr_zifencei"),
            "abi.isa width does not match selected target architecture",
        ),
    ] {
        let mut incompatible: serde_json::Value = serde_json::from_slice(&original).unwrap();
        incompatible["abi"][field] = value;
        fs::write(&contract_path, serde_json::to_vec(&incompatible).unwrap()).unwrap();
        let failure = load_bound_native_consumer_contract(isolated.path(), relative, profile)
            .unwrap_err()
            .to_string();
        assert!(failure.contains(reason), "{field}: {failure}");
    }

    fs::write(&contract_path, &original).unwrap();
    let profile_path = isolated.path().join("aros-targets.toml");
    let old_profile = fs::read(&profile_path).unwrap();
    let mut changed_profile = old_profile.clone();
    changed_profile.extend_from_slice(b"\n# isolated stale-seal counterprobe\n");
    fs::write(&profile_path, changed_profile).unwrap();
    let failure = load_bound_native_consumer_contract(isolated.path(), relative, profile)
        .unwrap_err()
        .to_string();
    assert!(failure.contains("requires the selected source profile document"));
    fs::write(&profile_path, old_profile).unwrap();
    load_bound_native_consumer_contract(isolated.path(), relative, profile).unwrap();

    let script = isolated.path().join(linker_script);
    let old_script = fs::read(&script).unwrap();
    fs::write(&script, b"altered isolated linker contract\n").unwrap();
    let failure = load_bound_native_consumer_contract(isolated.path(), relative, profile)
        .unwrap_err()
        .to_string();
    assert!(failure.contains("measured source input digest differs"));
    fs::write(&script, old_script).unwrap();
    load_bound_native_consumer_contract(isolated.path(), relative, profile).unwrap();
}
