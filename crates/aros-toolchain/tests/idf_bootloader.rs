//! Validate the IDF bootloader input lock without external vendor files.
#![cfg(unix)]

use aros_common::sha256_bytes;
use aros_toolchain::idf_bootloader::bind_idf_bootloader_lock;

fn fixture() -> serde_json::Value {
    serde_json::json!({
        "schema_version":1, "format":"aros-idf-bootloader-v1", "qualification":"local-byte-lock-only",
        "host":format!("{}-{}",std::env::consts::OS,std::env::consts::ARCH),
        "idf_version":"6.0.1", "compiler_prefix":"riscv32-esp-elf",
        "idf_tree_sha256":"1".repeat(64), "idf_source_receipt_sha256":"9".repeat(64), "compiler_tree_sha256":"2".repeat(64),
        "compiler_source_receipt_sha256":"a".repeat(64),
        "cmake_source_receipt_sha256":"b".repeat(64),
        "ninja_source_receipt_sha256":"c".repeat(64),
        "cmake_tree_sha256":"3".repeat(64), "ninja_sha256":"4".repeat(64),
        "git_sha256":"5".repeat(64), "requirements_sha256":"6".repeat(64),
        "constraints_sha256":"7".repeat(64), "wheel_lock_sha256":"8".repeat(64)
    })
}

#[test]
fn lock_requires_exact_closed_local_byte_identity() {
    let value = fixture();
    let raw = serde_json::to_vec(&value).unwrap();
    bind_idf_bootloader_lock(&raw, &sha256_bytes(&raw)).unwrap();
    assert!(bind_idf_bootloader_lock(&raw, &sha256_bytes(b"changed")).is_err());
    for (key, changed) in [
        ("schema_version", serde_json::json!(2)),
        ("format", serde_json::json!("other")),
        ("qualification", serde_json::json!("release-qualified")),
        ("host", serde_json::json!("other-host")),
        ("compiler_prefix", serde_json::json!("../outside")),
        ("idf_version", serde_json::json!("6.0.1;command")),
        ("idf_tree_sha256", serde_json::json!("unknown")),
        ("idf_source_receipt_sha256", serde_json::json!("unknown")),
        (
            "compiler_source_receipt_sha256",
            serde_json::json!("unknown"),
        ),
        ("cmake_source_receipt_sha256", serde_json::json!("unknown")),
        ("ninja_source_receipt_sha256", serde_json::json!("unknown")),
        ("script", serde_json::json!("run-anything")),
    ] {
        let mut value = fixture();
        value[key] = changed;
        let raw = serde_json::to_vec(&value).unwrap();
        assert!(
            bind_idf_bootloader_lock(&raw, &sha256_bytes(&raw)).is_err(),
            "{key}"
        );
    }
}
