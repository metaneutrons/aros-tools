//! Admission for a paired ESP application with a linked board package.
//! The split-media assembler must never consume this layout.
use super::{NativeBuildContract, NativeMediaLayout};
use std::path::Path;

pub(super) fn validate(
    root: &Path,
    c: &NativeBuildContract,
) -> Result<crate::Sha256Digest, String> {
    let media = &c.media;
    let NativeMediaLayout::Embedded {
        application_slots,
        ota_metadata,
        recovery_partition,
        bsp_section,
        flash_bytes,
        partition_table_offset,
        image_limit_bytes,
    } = &media.layout
    else {
        return Err("expected paired application slots".into());
    };
    let selectors = [
        ("P4_BOARD", c.board.as_str()),
        ("P4_FLASH_LAYOUT", "ab"),
        ("P4_BOARD_FLASH_MIB", "16"),
        ("P4_WIFI", "0"),
        ("P4_SYSTEM_VOLUME", "flash"),
        ("P4_NO_FLASHDISK_BOOTNODE", ""),
    ];
    if media.geometry_contract.is_some()
        || *flash_bytes != 16 << 20
        || bsp_section != ".p4_bsp"
        || selectors
            .iter()
            .any(|(key, value)| c.make_variables.get(*key).map(String::as_str) != Some(*value))
    {
        return Err("embedded BSP selection conflicts with the board or flash layout".into());
    }
    let read = |name: &str| -> Result<(Vec<u8>, &crate::Sha256Digest), String> {
        let input = c
            .inputs
            .iter()
            .find(|i| i.path == name)
            .ok_or("missing native media input")?;
        let (_, bytes) = crate::measure_regular_file_bounded(&root.join(name), 65536)
            .map_err(|e| e.to_string())?
            .ok_or("missing native media file")?;
        if crate::sha256_bytes(&bytes) != input.sha256 {
            return Err(format!("changed native media input {name}"));
        }
        Ok((bytes, &input.sha256))
    };
    let (csv, pin) = read(&media.partition_table)?;
    let artifact = crate::esp_partition::encode_esp_partition_source(
        &csv,
        pin,
        *partition_table_offset,
        *flash_bytes,
    )?;
    let table = artifact.source;
    let named = |name: &str| {
        table
            .partitions
            .iter()
            .find(|p| p.name == name && p.flags == 0)
            .ok_or_else(|| format!("missing or flagged partition {name}"))
    };
    let first = named(&application_slots[0])?;
    let second = named(&application_slots[1])?;
    let meta = named(ota_metadata)?;
    let recovery = named(recovery_partition)?;
    if table.partitions.iter().filter(|p| p.kind == 0).count() != 2
        || (first.kind, first.subtype, second.kind, second.subtype) != (0, 0x10, 0, 0x11)
        || (meta.kind, meta.subtype, meta.size) != (1, 0, 8192)
        || (recovery.kind, recovery.subtype) != (0x41, 0)
        || recovery.offset.checked_add(recovery.size).map(u64::from) != Some(*flash_bytes)
        || first.size != *image_limit_bytes
        || second.size != *image_limit_bytes
    {
        return Err("incompatible OTA slots, image limit, metadata or recovery geometry".into());
    }
    let config =
        String::from_utf8(read(&media.bootloader_configuration)?.0).map_err(|e| e.to_string())?;
    for (name, value) in [
        (
            "CONFIG_PARTITION_TABLE_OFFSET",
            format!("{partition_table_offset:#x}"),
        ),
        ("CONFIG_IDF_TARGET", format!("\"{}\"", media.chip)),
        ("CONFIG_ESPTOOLPY_FLASHSIZE_16MB", "y".into()),
        ("CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE", "y".into()),
        ("CONFIG_AROS_AB_IMAGE", "y".into()),
    ] {
        let mut values = config
            .lines()
            .filter_map(|line| line.trim().split_once('='))
            .filter(|(k, _)| *k == name);
        if values.next() != Some((name, value.as_str())) || values.next().is_some() {
            return Err(format!("bootloader does not bind {name} uniquely"));
        }
    }
    Ok(artifact.sha256)
}
