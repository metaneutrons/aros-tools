//! Public CLI parser and closed-schema failure boundaries for image preparation.

#![cfg(unix)]

use aros_common::sha256_bytes;
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

const fn aros() -> &'static str {
    env!("CARGO_BIN_EXE_aros")
}

struct Fixture {
    temporary: TempDir,
    inputs: PathBuf,
    work_parent: PathBuf,
    sentinel: PathBuf,
    sentinel_bytes: Vec<u8>,
}

impl Fixture {
    fn new() -> Self {
        let temporary = tempfile::tempdir().unwrap();
        let inputs = temporary.path().join("inputs.json");
        fs::write(&inputs, b"{}").unwrap();
        let work_parent = temporary.path().join("private-work-parent");
        fs::create_dir(&work_parent).unwrap();
        fs::set_permissions(&work_parent, fs::Permissions::from_mode(0o700)).unwrap();
        let sentinel = work_parent.join("keep.txt");
        let sentinel_bytes = b"user-owned sentinel\n".to_vec();
        fs::write(&sentinel, &sentinel_bytes).unwrap();
        Self {
            temporary,
            inputs,
            work_parent,
            sentinel,
            sentinel_bytes,
        }
    }

    fn base_arguments(&self) -> Vec<String> {
        vec![
            "image".into(),
            "prepare".into(),
            "--preset".into(),
            "test-preset".into(),
            "--source-root".into(),
            self.temporary.path().join("source").display().to_string(),
            "--inputs".into(),
            self.inputs.display().to_string(),
            "--inputs-sha256".into(),
            "0".repeat(64),
            "--work-parent".into(),
            self.work_parent.display().to_string(),
            "--jobs".into(),
            "2".into(),
            "--timeout-seconds".into(),
            "30".into(),
        ]
    }

    fn invoke(&self, arguments: &[String]) -> Output {
        Command::new(aros())
            .current_dir(self.temporary.path())
            .args(arguments)
            .output()
            .expect("public aros binary executes")
    }

    fn assert_parent_untouched(&self) {
        assert_eq!(fs::read(&self.sentinel).unwrap(), self.sentinel_bytes);
        let children = fs::read_dir(&self.work_parent)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<Vec<_>>();
        assert_eq!(children, vec![self.sentinel.file_name().unwrap()]);
    }
}

fn rejected(output: &Output, case: &str) -> String {
    assert!(
        !output.status.success(),
        "{case} unexpectedly succeeded:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn replace_value(arguments: &mut [String], option: &str, value: &str) {
    let index = arguments
        .iter()
        .position(|argument| argument == option)
        .expect("base CLI arguments include requested option");
    arguments[index + 1] = value.into();
}

fn typed_inputs(root: &Path) -> Value {
    let path = |name: &str| root.join(name);
    let source = |name: &str| {
        json!({
            "destination": path(&format!("prepared/{name}")),
            "archive": name,
            "suffix": "tar.xz",
            "sha256": "d".repeat(64),
            "patches": []
        })
    };
    json!({
        "schema_version": 1,
        "format": "aros-native-media-inputs-v1",
        "qualification": "local-byte-lock-only",
        "provider": "esp-idf-bootloader-v1",
        "target_profiles_sha256": "a".repeat(64),
        "native_contract_sha256": "b".repeat(64),
        "wheel_lock": { "path": path("wheel-lock.json"), "sha256": "c".repeat(64) },
        "idf_lock": { "path": path("idf-lock.json"), "sha256": "d".repeat(64) },
        "interpreter": path("python/bin/python3"),
        "runtime_prefix": path("python"),
        "wheel_cache": path("wheel-cache"),
        "idf_source": source("esp-idf"),
        "compiler_source": source("riscv32-esp-elf"),
        "cmake_source": source("cmake"),
        "ninja_source": source("ninja"),
        "idf_root": path("idf"),
        "compiler_root": path("compiler"),
        "cmake_root": path("cmake-root"),
        "cmake": path("cmake-root/bin/cmake"),
        "ninja": path("ninja-root/bin/ninja"),
        "git": path("git/bin/git"),
        "constraints": path("constraints.txt")
    })
}

#[test]
fn binary_parser_requires_all_mandatory_fields() {
    let fixture = Fixture::new();
    let output = fixture.invoke(&["image".into(), "prepare".into()]);
    let stderr = rejected(&output, "missing image prepare arguments");
    for option in [
        "--preset",
        "--source-root",
        "--inputs",
        "--inputs-sha256",
        "--work-parent",
        "--jobs",
        "--timeout-seconds",
    ] {
        assert!(
            stderr.contains(option),
            "missing required {option}: {stderr}"
        );
    }
    fixture.assert_parent_untouched();
}

#[test]
fn binary_parser_rejects_nonpositive_budgets_and_malformed_hashes() {
    let fixture = Fixture::new();
    for (option, value) in [
        ("--jobs", "0"),
        ("--timeout-seconds", "0"),
        ("--inputs-sha256", "not-a-sha256"),
    ] {
        let mut arguments = fixture.base_arguments();
        replace_value(&mut arguments, option, value);
        rejected(&fixture.invoke(&arguments), option);
        fixture.assert_parent_untouched();
    }
}

#[test]
fn closed_schema_and_raw_hash_failures_preserve_the_private_parent() {
    let fixture = Fixture::new();
    let mut wrong_schema = typed_inputs(fixture.temporary.path());
    wrong_schema["schema_version"] = json!(2);
    let raw = serde_json::to_vec(&wrong_schema).unwrap();
    fs::write(&fixture.inputs, &raw).unwrap();

    let mut arguments = fixture.base_arguments();
    replace_value(
        &mut arguments,
        "--inputs-sha256",
        &sha256_bytes(&raw).to_string(),
    );
    rejected(
        &fixture.invoke(&arguments),
        "unsupported native media schema",
    );
    fixture.assert_parent_untouched();

    let mut unknown = typed_inputs(fixture.temporary.path());
    unknown["implicit_defaults"] = json!(true);
    let raw = serde_json::to_vec(&unknown).unwrap();
    fs::write(&fixture.inputs, &raw).unwrap();
    replace_value(
        &mut arguments,
        "--inputs-sha256",
        &sha256_bytes(&raw).to_string(),
    );
    rejected(&fixture.invoke(&arguments), "unknown closed-schema field");
    fixture.assert_parent_untouched();

    replace_value(&mut arguments, "--inputs-sha256", &"0".repeat(64));
    rejected(&fixture.invoke(&arguments), "raw input hash mismatch");
    fixture.assert_parent_untouched();
}
