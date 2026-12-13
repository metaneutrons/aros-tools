//! Explicit qualification against fresh locked external producer outputs.
//! Never discovers a checkout or substitutes a retained Make payload.

use std::io::Read;
use std::path::{Path, PathBuf};

use aros_common::{open_regular_file_nofollow, Sha256Digest};
use aros_verify::esp_image::{verify_esp_image, EspImagePolicy};
use aros_verify::esp_partition::verify_esp_partition_table;

#[path = "../../aros-common/tests/support/guition.rs"]
mod guition;

fn explicit_path(variable: &str) -> PathBuf {
    std::env::var_os(variable).map_or_else(|| panic!("set {variable}"), PathBuf::from)
}

fn explicit_sha256(
    variable: &str,
    value: Result<String, std::env::VarError>,
) -> Result<Sha256Digest, String> {
    let value = value.map_err(|_| format!("set {variable}"))?;
    Sha256Digest::parse(&value).map_err(|_| format!("{variable} must be a valid SHA-256"))
}

fn bounded_read(path: &Path, maximum: u64) -> Vec<u8> {
    let mut file = open_regular_file_nofollow(path).unwrap();
    assert!(file.metadata().unwrap().len() <= maximum);
    let mut bytes = Vec::new();
    file.by_ref()
        .take(maximum + 1)
        .read_to_end(&mut bytes)
        .unwrap();
    assert!(bytes.len() as u64 <= maximum);
    bytes
}

#[test]
fn explicit_sha256_requires_a_present_valid_value() {
    let variable = "AROS_TEST_NATIVE_MEDIA_CONTRACT_SHA256";
    let expected = "1".repeat(64);

    assert_eq!(
        explicit_sha256(variable, Ok(expected.clone()))
            .unwrap()
            .as_str(),
        expected
    );
    assert!(explicit_sha256(variable, Err(std::env::VarError::NotPresent)).is_err());
    assert!(explicit_sha256(variable, Ok("not-a-sha256".to_owned())).is_err());
}

#[test]
#[ignore = "requires explicit P4 source, fresh locked IDF bootloader/table outputs, and contract/bootloader SHA-256 pins"]
fn source_resolved_geometry_verifies_actual_external_bootloader_and_both_tables() {
    let root = explicit_path("AROS_TEST_NATIVE_MEDIA_SOURCE");
    let expected_contract_sha256 = explicit_sha256(
        "AROS_TEST_NATIVE_MEDIA_CONTRACT_SHA256",
        std::env::var("AROS_TEST_NATIVE_MEDIA_CONTRACT_SHA256"),
    )
    .expect("explicit native media contract pin is a valid SHA-256");
    let (profile, loaded) = guition::load(&root);
    assert_eq!(loaded.sha256, expected_contract_sha256);
    let (policy, partition, expected_size, expected_table) = match &loaded.contract.media.layout {
        aros_common::native_build_contract::NativeMediaLayout::Embedded {
            flash_bytes,
            partition_table_offset,
            image_limit_bytes,
            ..
        } => {
            let (bound, geometry) = aros_common::native_media::resolve_profile_embedded_media(
                &root,
                &explicit_path("AROS_TEST_NATIVE_PRODUCER"),
                &profile,
                &expected_contract_sha256,
            )
            .unwrap();
            let artifact = bound.artifact;
            assert_eq!(
                loaded.partition_table_sha256.as_ref(),
                Some(&artifact.sha256)
            );
            assert_eq!(loaded.embedded_media.as_ref(), Some(&geometry));
            if let Some(desktop) = geometry.desktop {
                check_desktop(&root, &desktop);
            }
            let policy = EspImagePolicy {
                chip_id: geometry.chip_id,
                revision_min: geometry.revision_min,
                revision_max: geometry.revision_max,
                flash_bytes: *flash_bytes,
                maximum_image_bytes: u64::from(
                    *partition_table_offset - geometry.bootloader_offset,
                ),
            };
            check_combined_application(EspImagePolicy {
                maximum_image_bytes: u64::from(*image_limit_bytes),
                ..policy
            });
            (
                policy,
                artifact,
                22720,
                "a2433d9bc23619a466652972e29fbe1dcb129a4fffe34e6b20841d116c2d0404",
            )
        }
        aros_common::native_build_contract::NativeMediaLayout::Split { .. } => {
            let media = aros_common::native_media::resolve_producer_native_media(
                &root,
                &loaded.path,
                &profile,
                &expected_contract_sha256,
            )
            .unwrap();
            let geometry = &media.binding.geometry;
            let slot = media
                .binding
                .layout
                .slots
                .iter()
                .find(|slot| slot.role == "bootloader")
                .unwrap();
            let policy = EspImagePolicy {
                chip_id: geometry.chip_id,
                revision_min: geometry.revision_min,
                revision_max: geometry.revision_max,
                flash_bytes: geometry.flash_bytes,
                maximum_image_bytes: slot.range.end - slot.range.start,
            };
            (
                policy,
                media.partition.artifact,
                22544,
                "1011273e9c756cbbee22c1ba09794acb3bdc04f088d3a3154e61df0330b91b96",
            )
        }
    };
    let bytes = bounded_read(
        &explicit_path("AROS_TEST_NATIVE_MEDIA_BOOTLOADER"),
        policy.maximum_image_bytes,
    );
    let image = verify_esp_image(&bytes, policy).unwrap();
    // IDF embeds source-owned compilation timestamps. Bind this exact run's
    // reviewed artifact rather than requiring a different historical image.
    // Never infer the expected digest from the bytes under test.
    let expected_image = Sha256Digest::parse(
        &std::env::var("AROS_TEST_NATIVE_MEDIA_BOOTLOADER_SHA256")
            .expect("set the independently measured bootloader SHA-256"),
    )
    .expect("explicit bootloader pin is a valid SHA-256");
    assert_eq!(image.sha256, expected_image);
    assert_eq!(image.size_bytes, expected_size);
    for changed_policy in [
        EspImagePolicy {
            chip_id: policy.chip_id + 1,
            ..policy
        },
        EspImagePolicy {
            revision_min: policy.revision_min + 1,
            ..policy
        },
        EspImagePolicy {
            revision_max: policy.revision_max + 1,
            ..policy
        },
        EspImagePolicy {
            flash_bytes: policy.flash_bytes / 2,
            ..policy
        },
        EspImagePolicy {
            maximum_image_bytes: image.size_bytes as u64 - 1,
            ..policy
        },
    ] {
        assert!(verify_esp_image(&bytes, changed_policy).is_err());
    }
    let vendor_table = bounded_read(&explicit_path("AROS_TEST_NATIVE_MEDIA_VENDOR_TABLE"), 3072);
    assert_eq!(vendor_table, partition.bytes);
    let verify = |bytes: &[u8]| {
        verify_esp_partition_table(
            bytes,
            partition.table_offset,
            partition.flash_bytes,
            &partition.source.partitions,
        )
    };
    let table = verify(&partition.bytes).unwrap();
    assert_eq!(verify(&vendor_table).unwrap(), table);
    assert_eq!(table.sha256.as_str(), expected_table);
    for index in [0, 2, 4, 12, 28, 224, 225, 240, 256, 3071] {
        let mut changed = vendor_table.clone();
        changed[index] ^= 1;
        assert!(
            verify(&changed).is_err(),
            "accepted table mutation at {index}"
        );
    }
    // This verifies external containers and source-consistent layout only.
    // There are intentionally no fake native core, BSP or Developer artifacts.
}

fn check_combined_application(policy: EspImagePolicy) {
    let bytes = bounded_read(
        &explicit_path("AROS_TEST_NATIVE_MEDIA_APP"),
        policy.maximum_image_bytes,
    );
    let image = verify_esp_image(&bytes, policy).unwrap();
    // The standalone factory partition limit does not apply to a linked
    // package. It must fit inside one actual segment of the verified app.
    let largest = image.segments.iter().map(|s| s.size_bytes).max().unwrap();
    let package = bounded_read(&explicit_path("AROS_TEST_NATIVE_MEDIA_BSP"), largest as u64);
    assert!(!package.is_empty());
    let mut matches = image.segments.iter().flat_map(|segment| {
        let start = segment.file_offset;
        bytes[start..start + segment.size_bytes]
            .windows(package.len())
            .enumerate()
            .filter(|(_, slice)| *slice == package.as_slice())
            .map(move |(offset, _)| start + offset)
    });
    let position = matches
        .next()
        .expect("BSP absent from application segments");
    assert!(matches.next().is_none(), "multiple embedded packages");
    let mut changed = bytes.clone();
    changed[position] ^= 1;
    assert!(verify_esp_image(&changed, policy).is_err());
}

fn check_desktop(root: &Path, sd: &aros_common::native_build_contract::DesktopVolume) {
    let path = explicit_path("AROS_TEST_NATIVE_MEDIA_SD");
    assert_eq!(path.file_name().unwrap().to_str(), Some(sd.image.as_str()));
    let bytes = bounded_read(&path, sd.size_bytes);
    assert_eq!(bytes.len() as u64, sd.size_bytes);
    let field =
        |data: &[u8], offset| u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap());
    assert_eq!(bytes[450], 0x0b);
    assert_eq!(&bytes[510..512], &[0x55, 0xaa]);
    assert!(bytes[462..510].iter().all(|b| *b == 0));
    let start = field(&bytes, 454);
    assert_eq!(start, sd.partition_start_sector);
    let sectors = field(&bytes, 458);
    assert_eq!(u64::from(start + sectors) * 512, sd.size_bytes);
    let vbr = &bytes[start as usize * 512..][..512];
    assert_eq!(&vbr[510..], &[0x55, 0xaa]);
    assert_eq!(&vbr[11..13], &512_u16.to_le_bytes());
    assert_eq!(field(vbr, 28), start);
    assert_eq!(field(vbr, 32), sectors);
    assert_eq!(&vbr[71..82], b"AROSP4DESK ");
    assert_eq!(&vbr[82..90], b"FAT32   ");
    let startup = root.join("arch/riscv-esp32p4/image/content/S");
    let script = ["Startup-Sequence.sd", "Startup-Sequence.common"]
        .map(|name| bounded_read(&startup.join(name), 65536))
        .concat();
    assert!(!script.is_empty());
    assert_eq!(
        bytes
            .chunks(512)
            .enumerate()
            .filter(|(index, _)| bytes[index * 512..].starts_with(&script))
            .count(),
        1,
        "expected the exact SD desktop startup script once"
    );
}
