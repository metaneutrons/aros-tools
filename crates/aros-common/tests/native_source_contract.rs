//! Explicit local qualification of the selected, checkout-owned P4 export.
//! Ordinary CI never silently imports a maintainer checkout.

use aros_common::native_build_contract::load_bound_native_build_contract;
#[path = "support/guition.rs"]
mod guition;
use std::fs;
use std::path::{Path, PathBuf};

#[test]
#[ignore = "requires the explicitly selected isolated P4 source export"]
fn selected_p4_export_binds_every_actual_source_input() {
    let root = PathBuf::from(
        std::env::var_os("AROS_TEST_P4_SOURCE").expect("set isolated P4 source root"),
    );
    let (selected, loaded) = guition::load(&root);
    let profile = &selected;
    let relative = Path::new(profile.native_build_contract.as_deref().unwrap());
    // The caller pins the actual selected export, rather than silently
    // reusing an earlier qualification's contract digest.
    let expected = aros_common::Sha256Digest::parse(
        &std::env::var("AROS_TEST_NATIVE_CONTRACT_SHA256")
            .expect("pin the selected isolated source contract bytes"),
    )
    .unwrap();
    let producer = PathBuf::from(std::env::var_os("AROS_TEST_NATIVE_PRODUCER").unwrap());
    let resolve = |root: &Path, owner: &Path| {
        aros_common::native_media::resolve_profile_embedded_media(root, owner, profile, &expected)
    };
    let media = resolve(&root, &producer).unwrap();
    let (artifact, geometry) = &media;
    assert_eq!(artifact.binding.table_offset, 0x20000);
    assert_eq!(artifact.binding.flash_bytes, 16 << 20);
    assert_eq!(geometry.chip_id, 18);
    assert_eq!(geometry.revision_min, 100);
    assert_eq!(geometry.revision_max, 199);
    assert_eq!(geometry.bootloader_offset, 0x2000);
    assert_eq!(geometry.partition_table_sha256, artifact.artifact.sha256);
    let [first, second] = &geometry.application_slots;
    let meta = &geometry.ota_metadata;
    let recovery = &geometry.recovery;
    for (part, name, kind, subtype, offset, size) in [
        (first, "ota_0", 0, 0x10, 0x40000, 0x0050_0000),
        (second, "ota_1", 0, 0x11, 0x0054_0000, 0x0050_0000),
        (meta, "otadata", 1, 0, 0x28000, 0x2000),
        (recovery, "recovery", 0x41, 0, 0x00a4_0000, 0x005c_0000),
    ] {
        assert_eq!(
            (
                part.name.as_str(),
                part.kind,
                part.subtype,
                part.offset,
                part.size,
                part.flags
            ),
            (name, kind, subtype, offset, size, 0)
        );
    }
    let distribution = profile.name == "esp32p4-guition";
    assert_eq!(geometry.desktop.is_some(), distribution);
    if let Some(sd) = &geometry.desktop {
        assert_eq!(sd.image, "aros-desktop-sd.img");
        assert_eq!(
            (
                sd.size_bytes,
                sd.partition_start_sector,
                sd.fat_bits,
                sd.writable
            ),
            (64 << 20, 2048, 32, true)
        );
    }
    assert_eq!(loaded.contract.inputs.len(), 92);
    // next declares a live pkgconfig owner. It must not be excused as disabled.
    let recipe = "workbench/libs/tiff/mmakefile.src";
    let tiff = fs::read_to_string(root.join(recipe)).unwrap();
    assert!(
        tiff.lines()
            .any(|l| l == "#MM- linklibs-tiff : workbench-libs-tiff-pkgconfig")
    );
    assert!(
        tiff.lines()
            .any(|l| l == "#MM workbench-libs-tiff-pkgconfig : libtiff-fetch")
    );
    assert!(!loaded
        .contract
        .optional_meta_dependencies
        .iter()
        .any(|edge| edge.recipe == recipe && edge.dependency == "workbench-libs-tiff-pkgconfig"));
    assert_eq!(artifact.binding.source_contract_sha256, expected);
    assert_eq!(artifact.binding.contract_inputs, loaded.contract.inputs);
    assert_eq!(
        artifact.artifact.sha256.as_str(),
        "a2433d9bc23619a466652972e29fbe1dcb129a4fffe34e6b20841d116c2d0404"
    );
    assert_eq!(artifact.artifact.bytes.len(), 3072);
    assert_eq!(
        loaded.contract.source_baseline,
        std::env::var("AROS_TEST_P4_SOURCE_EXPECTED_HEAD").expect("pin exact next revision")
    );
    for required in [
        "arch/riscv-esp32p4/bootloader/project/CMakeLists.txt",
        "arch/riscv-esp32p4/bootloader/project/main/CMakeLists.txt",
        "arch/riscv-esp32p4/bootloader/project/main/main.c",
        "arch/riscv-esp32p4/image/mmakefile.src",
        "arch/riscv-esp32p4/image/content/S/Startup-Sequence.sd",
        "arch/riscv-esp32p4/image/mkfat32.py",
        "arch/riscv-esp32p4/kernel/jd9165_profile.h",
        "arch/riscv-esp32p4/network/mmakefile.src",
        "workbench/libs/tiff/mmakefile.src",
        "compiler/autoinit/auto",
        "compiler/autoinit/mmakefile.src",
        "workbench/libs/zstd/mmakefile.src",
        "compiler/libinit/mmakefile.src",
        "compiler/libinit/libentry.c",
        "compiler/libinit/kickentry.c",
        "config/features.in",
        "rom/utility/mmakefile.src",
        "rom/aros/mmakefile.src",
        "rom/aros/arosinquirea.c",
    ] {
        assert!(
            loaded
                .contract
                .inputs
                .iter()
                .any(|input| input.path == required)
        );
    }
    let generate = |root: &Path| {
        aros_common::esp_partition::encode_bound_native_partition_table(
            root,
            relative,
            profile,
            &expected,
            0x20000,
            16 << 20,
        )
    };
    // Every counterprobe changes a private file, never the selected checkout.
    let isolated = tempfile::tempdir().unwrap();
    let contract_copy = isolated.path().join(relative);
    fs::create_dir_all(contract_copy.parent().unwrap()).unwrap();
    fs::copy(&loaded.path, &contract_copy).unwrap();
    for input in &loaded.contract.inputs {
        let destination = isolated.path().join(&input.path);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        let owner = aros_common::native_build_contract::input_owner(&root, &producer, &input.path);
        fs::copy(owner.join(&input.path), destination).unwrap();
    }
    assert_eq!(
        load_bound_native_build_contract(isolated.path(), relative, profile)
            .unwrap()
            .sha256,
        loaded.sha256
    );
    for input in &loaded.contract.inputs {
        let path = isolated.path().join(&input.path);
        let original = fs::read(&path).unwrap();
        let mut altered = original.clone();
        altered.push(0);
        fs::write(&path, altered).unwrap();
        let error =
            load_bound_native_build_contract(isolated.path(), relative, profile).unwrap_err();
        assert!(
            error.to_string().contains("SHA-256 differs"),
            "{}: {error}",
            input.path
        );
        assert!(
            generate(isolated.path())
                .unwrap_err()
                .contains("SHA-256 differs"),
            "partition generation accepted altered {}",
            input.path
        );
        assert!(
            resolve(isolated.path(), isolated.path())
                .unwrap_err()
                .contains("SHA-256 differs")
        );
        fs::write(path, original).unwrap();
    }
    assert_eq!(
        generate(isolated.path()).unwrap().artifact,
        artifact.artifact
    );
    assert_eq!(resolve(isolated.path(), isolated.path()).unwrap(), media);
    if let Some(parent) = std::env::var_os("AROS_TEST_NATIVE_PARTITION_EVIDENCE_PARENT") {
        let evidence = tempfile::Builder::new()
            .prefix("rv3-bound-native-partition.")
            .tempdir_in(parent)
            .unwrap()
            .keep();
        fs::write(
            evidence.join("partition-table.bin"),
            &artifact.artifact.bytes,
        )
        .unwrap();
        fs::write(
            evidence.join("source-binding.json"),
            serde_json::to_vec_pretty(&artifact.binding).unwrap(),
        )
        .unwrap();
        fs::write(
            evidence.join("media-binding.json"),
            serde_json::to_vec_pretty(geometry).unwrap(),
        )
        .unwrap();
        eprintln!(
            "Bound native partition proof retained at {}",
            evidence.display()
        );
    }
}
