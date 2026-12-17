//! Admission for a paired ESP application with a linked board package.
//! The split-media assembler must never consume this layout.
use super::{NativeBuildContract, NativeMediaLayout};
use std::path::Path;

/// An SD volume is an independent output, never a partition in SPI flash.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DesktopVolume {
    pub image: String,
    pub size_bytes: u64,
    pub partition_start_sector: u32,
    pub fat_bits: u8,
    pub writable: bool,
}

/// Validated source geometry only. Neither slot is selected for flashing.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct EmbeddedMedia {
    pub partition_table_sha256: crate::Sha256Digest,
    pub chip_id: u16,
    pub revision_min: u16,
    pub revision_max: u16,
    pub bootloader_offset: u32,
    pub application_slots: [crate::esp_partition::EspPartition; 2],
    pub ota_metadata: crate::esp_partition::EspPartition,
    pub recovery: crate::esp_partition::EspPartition,
    pub desktop: Option<DesktopVolume>,
}

pub(super) fn validate(
    root: &Path,
    producer: &Path,
    c: &NativeBuildContract,
) -> Result<EmbeddedMedia, String> {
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
    let distribution = c
        .make_variables
        .get("P4_PROFILE")
        .is_some_and(|v| v == "guition");
    let selectors = [
        ("P4_BOARD", c.board.as_str()),
        ("P4_FLASH_LAYOUT", "ab"),
        ("P4_BOARD_FLASH_MIB", "16"),
        ("P4_WIFI", if distribution { "1" } else { "0" }),
        (
            "P4_SYSTEM_VOLUME",
            if distribution { "sd" } else { "flash" },
        ),
        ("P4_PANEL", if distribution { "auto" } else { "board" }),
        ("P4_AB_IMAGE_LIMIT", "0x500000"),
        ("P4_NO_FLASHDISK_BOOTNODE", ""),
    ];
    if media.geometry_contract.is_some()
        || c.package.limit_from_board != "P4_BOARD_CORE_LIMIT"
        || media.chip != "esp32p4"
        || *flash_bytes != 16 << 20
        || *partition_table_offset != 0x20000
        || *image_limit_bytes != 0x0050_0000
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
        let owner = super::input_owner(root, producer, name);
        let (_, bytes) = crate::measure_regular_file_bounded(&owner.join(name), 65536)
            .map_err(|e| e.to_string())?
            .ok_or("missing native media file")?;
        if crate::sha256_bytes(&bytes) != input.sha256 {
            return Err(format!("changed native media input {name}"));
        }
        Ok((bytes, &input.sha256))
    };
    let text = |name: &str| String::from_utf8(read(name)?.0).map_err(|e| e.to_string());
    let board = c
        .make_include_bindings
        .get(&media.board_rules)
        .ok_or("missing board projection")?;
    check_board(&text(board)?, distribution, &c.board)?;
    let desktop = if distribution {
        for input in [
            "image/mkfat32.py",
            "image/content/S/Startup-Sequence.sd",
            "image/content/S/Startup-Sequence.common",
            "network/mmakefile.src",
            "sdmmc/mmakefile.src",
            "kernel/jd9165_profile.h",
        ] {
            if !c
                .inputs
                .iter()
                .any(|i| i.path == format!("arch/riscv-esp32p4/{input}"))
            {
                return Err(format!("missing distribution input {input}"));
            }
        }
        Some(desktop_volume(&text(
            "arch/riscv-esp32p4/image/mmakefile.src",
        )?)?)
    } else {
        None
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
        || (first.offset, second.offset, meta.offset, recovery.offset)
            != (0x40000, 0x0054_0000, 0x28000, 0x00a4_0000)
        || first.size != *image_limit_bytes
        || second.size != *image_limit_bytes
    {
        return Err("incompatible OTA slots, image limit, metadata or recovery geometry".into());
    }
    let config = text(&media.bootloader_configuration)?;
    for (name, value) in [
        (
            "CONFIG_PARTITION_TABLE_OFFSET",
            format!("{partition_table_offset:#x}"),
        ),
        ("CONFIG_IDF_TARGET", format!("\"{}\"", media.chip)),
        ("CONFIG_ESPTOOLPY_FLASHSIZE_16MB", "y".into()),
        ("CONFIG_ESP32P4_REV_MIN_100", "y".into()),
        ("CONFIG_ESP32P4_SELECTS_REV_LESS_V3", "y".into()),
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
    Ok(EmbeddedMedia {
        partition_table_sha256: artifact.sha256,
        chip_id: 18,
        revision_min: 100,
        revision_max: 199,
        bootloader_offset: 0x2000,
        application_slots: [first.clone(), second.clone()],
        ota_metadata: meta.clone(),
        recovery: recovery.clone(),
        desktop,
    })
}

fn assignment<'a>(recipe: &'a str, key: &str) -> Result<&'a str, String> {
    let mut values = recipe
        .lines()
        .filter_map(|line| line.split_once(":="))
        .filter(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim());
    match (values.next(), values.next()) {
        (Some(value), None) => Ok(value),
        _ => Err(format!("missing or ambiguous {key}")),
    }
}

fn check_board(board: &str, distribution: bool, wiring: &str) -> Result<(), String> {
    for (key, value) in [
        ("P4_BOARD", wiring),
        ("P4_BOARD_REV_MIN", "100"),
        ("P4_BOARD_REV_MAX", "199"),
        ("P4_BOARD_FLASH_SIZE", "16MB"),
        ("P4_BOARD_CORE_LIMIT", "0x500000"),
        ("P4_BOARD_FLASHDISK_SIZE_BYTES", "0x5c0000"),
        ("P4_BSP_SUFFIX", if distribution { "-wifi" } else { "" }),
    ] {
        if assignment(board, key)? != value {
            return Err(format!("inconsistent board projection for {key}"));
        }
    }
    let flags = assignment(board, "P4_BOARD_CPPFLAGS")?;
    let panel = match wiring {
        "jc1060p470c-v1" => "-DP4_JC1060_PANEL_V1=1",
        "jc1060p470c-v2" => "-DP4_JC1060_PANEL_V2=1",
        _ => return Err("unknown Guition wiring".into()),
    };
    let expected = ["-DP4_BOARD_JC1060P470C=1", panel]
        .into_iter()
        .chain(distribution.then_some("-DP4_JD9165_AUTO=1"))
        .chain(["-DP4_BOARD_FLASH_MIB=16", "-DP4_FLASH_LAYOUT_AB=1"]);
    if flags.split_whitespace().ne(expected) {
        return Err("board flags disagree with selected layout or panel".into());
    }
    Ok(())
}

fn desktop_volume(recipe: &str) -> Result<DesktopVolume, String> {
    const DEPENDENCIES: &str = concat!(
        "#MM kernel-distribution-esp32p4-riscv : ",
        "kernel-package-esp32p4-ab kernel-basevolume-esp32p4-riscv"
    );
    let (_, sd) = recipe
        .split_once("ifeq ($(P4_SYSTEM_VOLUME),sd)")
        .ok_or("missing SD selection")?;
    let (sd, _) = sd
        .split_once("\nelse\n")
        .ok_or("unterminated SD selection")?;
    let image = assignment(sd, "BASEVOLUME")?
        .strip_prefix("$(IMAGEDIR)/")
        .ok_or("unbound SD image path")?;
    let format = [
        "--size-mb",
        "64",
        "--part-start",
        "2048",
        "--fat-bits",
        "32",
        "--writable",
    ];
    if assignment(sd, "IMAGEDIR")? != "$(AROSARCHDIR)"
        || image != "aros-desktop-sd.img"
        || assignment(sd, "STARTUP")? != "$(STARTUP).sd"
        || assignment(sd, "BASE_FORMAT")?.split_whitespace().ne(format)
        || !recipe.lines().any(|line| line == DEPENDENCIES)
    {
        return Err("unsupported desktop SD recipe or distribution dependencies".into());
    }
    Ok(DesktopVolume {
        image: image.into(),
        size_bytes: 64 << 20,
        partition_start_sector: 2048,
        fat_bits: 32,
        writable: true,
    })
}
