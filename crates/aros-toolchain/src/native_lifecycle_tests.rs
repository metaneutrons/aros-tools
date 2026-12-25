use std::fs;
use std::os::unix::fs::symlink;

use super::{install_collector, remove_producer_only_llvm_inputs};

#[test]
fn collector_install_rejects_a_compiler_bin_symlink_before_writing() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let target = root.join("target/release");
    let prefix = root.join("prefix");
    let outside = root.join("outside");
    fs::create_dir_all(&target).unwrap();
    fs::create_dir(&prefix).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(target.join("aros-collect"), b"collector").unwrap();
    symlink(&outside, prefix.join("bin")).unwrap();

    assert!(install_collector(&root.join("target"), &prefix, "pc-x86_64").is_err());
    assert!(!outside.join("aros-collect").exists());
}

#[test]
fn llvm_cleanup_rejects_a_symlinked_parent_before_deletion() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let prefix = root.join("prefix");
    let outside = root.join("outside");
    fs::create_dir_all(prefix.join("bin")).unwrap();
    fs::create_dir_all(outside.join("cmake/llvm")).unwrap();
    fs::write(outside.join("cmake/llvm/sentinel"), b"keep").unwrap();
    symlink(&outside, prefix.join("lib")).unwrap();

    assert!(remove_producer_only_llvm_inputs(&prefix).is_err());
    assert!(outside.join("cmake/llvm/sentinel").is_file());
}
