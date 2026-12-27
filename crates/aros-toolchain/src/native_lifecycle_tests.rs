use std::fs;
use std::os::unix::fs::symlink;

use super::{install_collector, remove_llvm_config};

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
fn llvm_config_is_removed_but_never_through_a_symlinked_directory() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let prefix = root.join("prefix");
    let outside = root.join("outside");
    fs::create_dir_all(prefix.join("lib/cmake/llvm")).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("llvm-config"), b"keep").unwrap();
    symlink(&outside, prefix.join("bin")).unwrap();
    assert!(remove_llvm_config(&prefix).is_err());
    assert!(outside.join("llvm-config").is_file());

    fs::remove_file(prefix.join("bin")).unwrap();
    fs::rename(&outside, prefix.join("bin")).unwrap();
    remove_llvm_config(&prefix).unwrap();
    assert!(!prefix.join("bin/llvm-config").exists());
    assert!(prefix.join("lib/cmake/llvm").is_dir());
}
