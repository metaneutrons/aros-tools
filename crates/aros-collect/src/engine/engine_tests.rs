//! Unit tests of the collection engine.

use super::*;

fn strings(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

fn put_u16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_u64(bytes: &mut [u8], offset: usize, value: u64) {
    bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}

/// Small ELF64 fixture containing only a section-name table and one named
/// section. That is sufficient to exercise the real collection engine.
fn elf64_with_section(section: &str) -> Vec<u8> {
    let mut names = b"\0.shstrtab\0".to_vec();
    let section_name_offset = u32::try_from(names.len()).unwrap();
    names.extend_from_slice(section.as_bytes());
    names.push(0);

    let names_offset = 0x40;
    let section_table_offset = 0x80;
    let mut bytes = vec![0_u8; section_table_offset + 3 * 0x40];
    bytes[..4].copy_from_slice(b"\x7fELF");
    bytes[4] = 2;
    bytes[5] = 1;
    bytes[6] = 1;
    put_u32(&mut bytes, 0x14, 1);
    put_u16(&mut bytes, 0x34, 64);
    put_u64(&mut bytes, 0x28, section_table_offset as u64);
    put_u16(&mut bytes, 0x3a, 0x40);
    put_u16(&mut bytes, 0x3c, 3);
    put_u16(&mut bytes, 0x3e, 1);
    bytes[names_offset..names_offset + names.len()].copy_from_slice(&names);

    let names_header = section_table_offset + 0x40;
    put_u32(&mut bytes, names_header, 1);
    put_u32(&mut bytes, names_header + 4, 3);
    put_u64(&mut bytes, names_header + 0x18, names_offset as u64);
    put_u64(&mut bytes, names_header + 0x20, names.len() as u64);
    put_u64(&mut bytes, names_header + 0x30, 1);

    let section_header = section_table_offset + 2 * 0x40;
    put_u32(&mut bytes, section_header, section_name_offset);
    put_u32(&mut bytes, section_header + 4, 1);
    put_u64(&mut bytes, section_header + 0x30, 1);
    bytes
}

/// An ELF64 relocatable object with one section and the given global
/// symbols, all undefined.
fn elf64_with_undefined(section: &str, undefined: &[&str]) -> Vec<u8> {
    let mut names = b"\0.shstrtab\0".to_vec();
    let section_name = u32::try_from(names.len()).unwrap();
    names.extend_from_slice(section.as_bytes());
    names.push(0);
    let strtab_name = u32::try_from(names.len()).unwrap();
    names.extend_from_slice(b".strtab\0");
    let symtab_name = u32::try_from(names.len()).unwrap();
    names.extend_from_slice(b".symtab\0");

    let mut strings = vec![0_u8];
    let mut symbols = vec![0_u8; 24];
    for name in undefined {
        let mut entry = vec![0_u8; 24];
        entry[..4].copy_from_slice(&u32::try_from(strings.len()).unwrap().to_le_bytes());
        entry[4] = 0x10;
        symbols.extend_from_slice(&entry);
        strings.extend_from_slice(name.as_bytes());
        strings.push(0);
    }

    let names_offset = 0x40;
    let strings_offset = names_offset + names.len();
    let symbols_offset = (strings_offset + strings.len()).next_multiple_of(8);
    let table_offset = (symbols_offset + symbols.len()).next_multiple_of(8);
    let mut bytes = vec![0_u8; table_offset + 5 * 0x40];
    bytes[..4].copy_from_slice(b"\x7fELF");
    bytes[4] = 2;
    bytes[5] = 1;
    bytes[6] = 1;
    put_u16(&mut bytes, 0x10, 1);
    put_u32(&mut bytes, 0x14, 1);
    put_u16(&mut bytes, 0x34, 64);
    put_u64(&mut bytes, 0x28, table_offset as u64);
    put_u16(&mut bytes, 0x3a, 0x40);
    put_u16(&mut bytes, 0x3c, 5);
    put_u16(&mut bytes, 0x3e, 1);
    bytes[names_offset..strings_offset].copy_from_slice(&names);
    bytes[strings_offset..strings_offset + strings.len()].copy_from_slice(&strings);
    bytes[symbols_offset..symbols_offset + symbols.len()].copy_from_slice(&symbols);

    let header = |index: usize| table_offset + index * 0x40;
    put_u32(&mut bytes, header(1), 1);
    put_u32(&mut bytes, header(1) + 4, 3);
    put_u64(&mut bytes, header(1) + 0x18, names_offset as u64);
    put_u64(&mut bytes, header(1) + 0x20, names.len() as u64);
    put_u64(&mut bytes, header(1) + 0x30, 1);
    put_u32(&mut bytes, header(2), section_name);
    put_u32(&mut bytes, header(2) + 4, 1);
    put_u64(&mut bytes, header(2) + 0x30, 1);
    put_u32(&mut bytes, header(3), strtab_name);
    put_u32(&mut bytes, header(3) + 4, 3);
    put_u64(&mut bytes, header(3) + 0x18, strings_offset as u64);
    put_u64(&mut bytes, header(3) + 0x20, strings.len() as u64);
    put_u64(&mut bytes, header(3) + 0x30, 1);
    put_u32(&mut bytes, header(4), symtab_name);
    put_u32(&mut bytes, header(4) + 4, 2);
    put_u64(&mut bytes, header(4) + 0x18, symbols_offset as u64);
    put_u64(&mut bytes, header(4) + 0x20, symbols.len() as u64);
    put_u32(&mut bytes, header(4) + 0x28, 3);
    put_u32(&mut bytes, header(4) + 0x2c, 1);
    put_u64(&mut bytes, header(4) + 0x30, 8);
    put_u64(&mut bytes, header(4) + 0x38, 24);
    bytes
}

fn driver_request(output: &Path, sysroot: &Path) -> EngineRequest {
    EngineRequest {
        name: "collect-aros".into(),
        linker: "test-linker".into(),
        strip: None,
        driver_tool_names: None,
        emulation: None,
        args: vec![
            OsString::from("-o"),
            output.as_os_str().to_owned(),
            OsString::from("input.o"),
            OsString::from("-L/sdk/lib"),
            OsString::from("-lfoo"),
            OsString::from("-lgcc"),
        ],
        output: output.to_path_buf(),
        sysroot: Some(sysroot.to_path_buf()),
        mode: LinkMode::Final,
        strip_output: false,
        ignore_undefined: true,
        undefined_warn_only: false,
        report: None,
        keep_script: None,
        frontend: Frontend::Driver,
    }
}

#[cfg(unix)]
fn test_exit_status(code: i32) -> ExitStatus {
    use std::os::unix::process::ExitStatusExt;

    ExitStatus::from_raw(code << 8)
}

fn output_argument(arguments: &[OsString]) -> PathBuf {
    arguments
        .windows(2)
        .find(|pair| pair[0] == "-o")
        .map(|pair| PathBuf::from(&pair[1]))
        .or_else(|| {
            arguments.iter().find_map(|argument| {
                argument
                    .to_string_lossy()
                    .strip_prefix("-o")
                    .filter(|value| !value.is_empty())
                    .map(PathBuf::from)
            })
        })
        .expect("linker output argument")
}

#[test]
fn only_expected_aliases_select_driver_mode() {
    assert!(is_driver_invocation(Some(OsStr::new("/tmp/collect-aros"))));
    assert!(is_driver_invocation(Some(OsStr::new("collect-aros32"))));
    assert!(is_driver_invocation(Some(OsStr::new(
        "/opt/cross/bin/riscv-aros-collect-aros"
    ))));
    assert!(!is_driver_invocation(Some(OsStr::new("aros-collect"))));
}

#[test]
fn response_parser_preserves_grouping_and_escapes() {
    let parsed = parse_response("-o 'an output.o' one\\ file.o \"two.o\"").unwrap();
    assert_eq!(
        parsed,
        strings(&["-o", "an output.o", "one file.o", "two.o"])
    );
}

#[test]
fn output_replacement_handles_both_spellings() {
    assert_eq!(
        replace_output(&strings(&["-r", "-o", "old.o"]), Path::new("new.o")).unwrap(),
        strings(&["-r", "-o", "new.o"])
    );
    assert_eq!(
        replace_output(&strings(&["-r", "-oold.o"]), Path::new("new.o")).unwrap(),
        strings(&["-r", "-onew.o"])
    );
}

#[test]
fn library_resupply_keeps_the_compiler_support_libraries() {
    let supplied = resupplied_libraries(&strings(&[
        "-L/sysroot/lib",
        "-lfoo",
        "-lgcc",
        "one.a",
        "one.o",
    ]));
    assert_eq!(
        supplied,
        strings(&[
            "--allow-multiple-definition",
            "-L/sysroot/lib",
            "-lfoo",
            "-lgcc",
            "one.a"
        ])
    );
}

#[test]
fn publish_replaces_an_existing_output() {
    let directory = tempfile::tempdir().unwrap();
    let staged = directory.path().join("staged");
    let output = directory.path().join("output");
    fs::write(&staged, b"new").unwrap();
    fs::write(&output, b"old").unwrap();

    publish(&staged, &output).unwrap();

    assert_eq!(fs::read(&output).unwrap(), b"new");
    assert!(!staged.exists());
}

#[test]
fn configured_emulation_is_injected_and_repeated_matching_options_are_safe() {
    let request = parse(
        "riscv-aros-collect-aros".into(),
        "ld.gnu".into(),
        "strip.gnu".into(),
        Some("riscv64elf_aros".into()),
        strings(&[
            "-m",
            "riscv64elf_aros",
            "-mriscv64elf_aros",
            "-o",
            "output.o",
        ]),
    )
    .unwrap();
    assert_eq!(
        collect_user_emulations(&request.args)
            .unwrap()
            .into_iter()
            .map(|selection| selection.value)
            .collect::<Vec<_>>(),
        ["riscv64elf_aros"]
    );
    assert_eq!(
        collect_user_emulations(&strings(&["-m", "riscv64elf_aros", "--", "-m", "other",]))
            .unwrap()
            .into_iter()
            .map(|selection| selection.value)
            .collect::<Vec<_>>(),
        ["riscv64elf_aros"]
    );

    let conflict = parse(
        "riscv-aros-collect-aros".into(),
        "ld.gnu".into(),
        "strip.gnu".into(),
        Some("riscv64elf_aros".into()),
        strings(&["-mriscvelf_aros", "-o", "output.o"]),
    )
    .unwrap_err();
    assert!(format!("{conflict:#}").contains("conflicting emulation"));

    for unsupported in ["--emul=riscvelf_aros", "-mriscv64elf_aros=other"] {
        let error = parse(
            "riscv-aros-collect-aros".into(),
            "ld.gnu".into(),
            "strip.gnu".into(),
            Some("riscv64elf_aros".into()),
            strings(&[unsupported, "-o", "output.o"]),
        )
        .unwrap_err();
        assert!(format!("{error:#}").contains("emulation option"));
    }
}

#[test]
fn declared_driver_emulation_is_normalized_without_an_inferred_mapping() {
    let request = parse_configured(
        "collect-aros".into(),
        "ld".into(),
        "strip".into(),
        Some("riscvelf_aros".into()),
        Some("elf32lriscv"),
        None,
        strings(&["-melf32lriscv", "-m", "riscvelf_aros", "-o", "output.o"]),
    )
    .unwrap();
    assert_eq!(request.emulation.as_deref(), Some("riscvelf_aros"));
    assert_eq!(
        collect_user_emulations(&request.args)
            .unwrap()
            .into_iter()
            .map(|selection| selection.value)
            .collect::<Vec<_>>(),
        ["riscvelf_aros"]
    );

    let inferred = parse_configured(
        "collect-aros".into(),
        "ld".into(),
        "strip".into(),
        Some("riscvelf_aros".into()),
        None,
        None,
        strings(&["-melf32lriscv", "-o", "output.o"]),
    )
    .unwrap_err();
    assert!(format!("{inferred:#}").contains("conflicting emulation"));

    let mismatch = parse_configured(
        "collect-aros".into(),
        "ld".into(),
        "strip".into(),
        Some("riscvelf_aros".into()),
        Some("elf32lriscv"),
        None,
        strings(&["-melf64lriscv", "-o", "output.o"]),
    )
    .unwrap_err();
    assert!(format!("{mismatch:#}").contains("conflicting emulation"));
}

#[test]
fn emulation_scanner_skips_known_operands_and_rejects_ambiguous_options() {
    let parsed = collect_user_emulations(&strings(&[
        "-o",
        "-m-output.o",
        "-T",
        "-m-script.ld",
        "--sysroot",
        "-m-root",
        "--emulation=elf32lriscv",
        "--gc-sections",
    ]))
    .unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].value, "elf32lriscv");

    let ambiguous =
        collect_user_emulations(&strings(&["--unclassified-option", "-melf32lriscv"])).unwrap_err();
    assert!(format!("{ambiguous:#}").contains("ambiguous linker option"));
}

#[test]
fn duplicate_output_spellings_are_rejected_before_a_request_is_built() {
    for args in [
        strings(&["-o", "one.o", "-o", "two.o"]),
        strings(&["-oone.o", "--output", "two.o"]),
        strings(&["--output=one.o", "-otwo.o"]),
    ] {
        let error = parse_configured(
            "collect-aros".into(),
            "ld".into(),
            "strip".into(),
            None,
            None,
            None,
            args,
        )
        .unwrap_err();
        assert!(format!("{error:#}").contains("specifies output more than once"));
    }
}

#[cfg(unix)]
#[test]
fn malformed_non_utf8_attached_emulation_is_rejected() {
    use std::os::unix::ffi::OsStringExt;

    let argument = OsString::from_vec(b"-mriscv64elf_aros\xff".to_vec());
    assert!(collect_user_emulations(&[argument]).is_err());
}

#[test]
fn sysroot_validation_does_not_require_a_library_directory() {
    let directory = tempfile::tempdir().unwrap();
    let sysroot = directory.path().join("absent-sdk");
    let args = strings(&["--sysroot", sysroot.to_str().unwrap(), "-o", "output.o"]);
    let multilib = parse(
        "collect-aros32".into(),
        "ld.lld".into(),
        "llvm-strip".into(),
        None,
        args.clone(),
    )
    .unwrap();
    assert!(validate_sysroot(&multilib).is_ok());
    let native = parse(
        "collect-aros".into(),
        "ld.lld".into(),
        "llvm-strip".into(),
        None,
        args,
    )
    .unwrap();
    assert!(validate_sysroot(&native).is_ok());
}

#[test]
fn a_library_free_compiler_probe_accepts_a_sysroot_without_sdk_files() {
    let directory = tempfile::tempdir().unwrap();
    let sysroot = directory.path().join("absent-sdk");
    let request = parse(
        "collect-aros".into(),
        "ld.lld".into(),
        "llvm-strip".into(),
        None,
        strings(&[
            "--sysroot",
            sysroot.to_str().unwrap(),
            "-Llib",
            "probe.o",
            "-o",
            "conftest",
        ]),
    )
    .unwrap();

    assert_eq!(request.sysroot.as_deref(), Some(sysroot.as_path()));
    assert!(validate_sysroot(&request).is_ok());
}

#[test]
fn sysroot_validation_still_rejects_relative_roots() {
    let request = parse(
        "collect-aros".into(),
        "ld.lld".into(),
        "llvm-strip".into(),
        None,
        strings(&["--sysroot", "relative/sysroot", "-o", "output.o"]),
    )
    .unwrap();

    let error = validate_sysroot(&request).unwrap_err();
    assert!(format!("{error:#}").contains("--sysroot must be absolute"));
}

#[test]
fn a_discovered_target_input_still_requires_a_sysroot() {
    let request = parse(
        "collect-aros".into(),
        "ld.lld".into(),
        "llvm-strip".into(),
        None,
        strings(&["-o", "output.o"]),
    )
    .unwrap();

    let error = require_sysroot_library(&request, "libpthread.a").unwrap_err();
    assert!(format!("{error:#}").contains("pass an absolute AROS Developer sysroot"));
}

#[test]
fn a_discovered_target_input_still_requires_a_regular_file_in_the_multilib_directory() {
    let directory = tempfile::tempdir().unwrap();
    let sysroot = directory.path().join("sysroot");
    fs::create_dir(&sysroot).unwrap();
    let request = parse(
        "collect-aros32".into(),
        "ld.lld".into(),
        "llvm-strip".into(),
        None,
        strings(&["--sysroot", sysroot.to_str().unwrap(), "-o", "output.o"]),
    )
    .unwrap();

    let error = require_sysroot_library(&request, "libpthread.a").unwrap_err();
    let message = format!("{error:#}");
    assert!(
        message.contains("collector-required sysroot input is missing"),
        "{message}"
    );
    assert!(message.contains("sysroot/lib32/libpthread.a"), "{message}");
}

#[cfg(unix)]
#[test]
fn a_bad_first_link_never_replaces_the_existing_output() {
    let directory = tempfile::tempdir().unwrap();
    let sysroot = directory.path().join("sysroot");
    fs::create_dir_all(sysroot.join("lib")).unwrap();
    let output = directory.path().join("output.o");
    fs::write(&output, b"previous good output").unwrap();
    let request = parse(
        "collect-aros".into(),
        "test-linker".into(),
        "test-strip".into(),
        None,
        vec![
            OsString::from("--sysroot"),
            sysroot.into_os_string(),
            OsString::from("-o"),
            output.clone().into_os_string(),
        ],
    )
    .unwrap();

    let logger = Logger::open(
        &crate::observability::RuntimeOptions::default(),
        "collect-aros",
    )
    .unwrap();
    let execute = |_tool: &Path, _invocation: Option<&str>, arguments: &[OsString]| {
        fs::write(output_argument(arguments), b"not an ELF")?;
        Ok(test_exit_status(0))
    };

    assert!(run_with(&request, &logger, &mut Vec::new(), execute).is_err());
    assert_eq!(fs::read(output).unwrap(), b"previous good output");
}

#[cfg(unix)]
#[test]
fn direct_frontend_skips_an_empty_second_pass() {
    let directory = tempfile::tempdir().unwrap();
    let fixture = directory.path().join("fixture.o");
    let output = directory.path().join("output.o");
    fs::write(&fixture, elf64_with_section(".text")).unwrap();
    fs::write(&output, b"previous output").unwrap();
    let logger = Logger::open(
        &crate::observability::RuntimeOptions::default(),
        "aros-collect",
    )
    .unwrap();
    let request = EngineRequest {
        name: "aros-collect".into(),
        linker: "test-linker".into(),
        strip: None,
        driver_tool_names: None,
        emulation: None,
        args: vec![
            OsString::from("-r"),
            OsString::from("-o"),
            output.clone().into_os_string(),
            OsString::from("input.o"),
        ],
        output: output.clone(),
        sysroot: None,
        mode: LinkMode::CollectRelocatable,
        strip_output: false,
        ignore_undefined: true,
        undefined_warn_only: false,
        report: None,
        keep_script: None,
        frontend: Frontend::Direct,
    };
    let mut calls = 0;
    let mut execute = |_tool: &Path, _invocation: Option<&str>, arguments: &[OsString]| {
        calls += 1;
        fs::copy(&fixture, output_argument(arguments))?;
        Ok(test_exit_status(0))
    };

    run_with(&request, &logger, &mut Vec::new(), &mut execute).unwrap();

    assert_eq!(fs::read(&output).unwrap(), fs::read(&fixture).unwrap());
    assert_eq!(calls, 1);
    assert!(!adjacent(&output, ".collect-pre").exists());
    assert!(!adjacent(&output, ".collect-final").exists());
    assert!(!adjacent(&output, ".collect-sets.ld").exists());
}

#[cfg(unix)]
#[test]
fn direct_second_pass_failure_is_atomic_and_keeps_an_explicit_script() {
    let directory = tempfile::tempdir().unwrap();
    let fixture = directory.path().join("fixture.o");
    let output = directory.path().join("output.o");
    let script = directory.path().join("sets.ld");
    fs::write(&fixture, elf64_with_section(".aros.set.INITLIB.10")).unwrap();
    fs::write(&output, b"previous good output").unwrap();
    let logger = Logger::open(
        &crate::observability::RuntimeOptions::default(),
        "aros-collect",
    )
    .unwrap();
    let request = EngineRequest {
        name: "aros-collect".into(),
        linker: "test-linker".into(),
        strip: None,
        driver_tool_names: None,
        emulation: None,
        args: vec![
            OsString::from("-r"),
            OsString::from("-o"),
            output.clone().into_os_string(),
            OsString::from("input.o"),
        ],
        output: output.clone(),
        sysroot: None,
        mode: LinkMode::CollectRelocatable,
        strip_output: false,
        ignore_undefined: true,
        undefined_warn_only: false,
        report: None,
        keep_script: Some(script.clone()),
        frontend: Frontend::Direct,
    };
    let mut calls = 0;
    let mut execute = |_tool: &Path, _invocation: Option<&str>, arguments: &[OsString]| {
        calls += 1;
        let target = output_argument(arguments);
        if calls == 1 {
            fs::copy(&fixture, target)?;
            Ok(test_exit_status(0))
        } else {
            fs::write(target, b"incomplete second pass")?;
            Ok(test_exit_status(23))
        }
    };

    let error = run_with(&request, &logger, &mut Vec::new(), &mut execute).unwrap_err();

    assert_eq!(error.diagnostic().code, DiagnosticCode::CollectorSecondLink);
    assert_eq!(
        error.diagnostic().context.as_ref().unwrap().exit_code,
        Some(23)
    );
    assert_eq!(fs::read(&output).unwrap(), b"previous good output");
    assert_eq!(calls, 2);
    assert!(
        fs::read_to_string(script)
            .unwrap()
            .contains("__INITLIB_LIST__")
    );
    assert!(!adjacent(&output, ".collect-pre").exists());
    assert!(!adjacent(&output, ".collect-final").exists());
}

#[test]
fn only_strong_references_outside_the_script_take_a_library_member() {
    let object = |names: &[&str]| read_object_bytes(&elf64_with_undefined(".text", names));
    assert!(!has_library_references(&object(&[])));
    assert!(!has_library_references(&object(&[
        "__eh_frame_start",
        "_end"
    ])));
    assert!(has_library_references(&object(&[
        "__eh_frame_start",
        "NewList"
    ])));
}

fn read_object_bytes(bytes: &[u8]) -> Object {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("object.o");
    fs::write(&path, bytes).unwrap();
    read_object(&path).unwrap()
}

#[cfg(unix)]
#[test]
fn a_clean_final_link_allocates_commons_without_a_merge_pass() {
    let directory = tempfile::tempdir().unwrap();
    let fixture = directory.path().join("fixture.o");
    let output = directory.path().join("program");
    fs::write(&fixture, elf64_with_section(".text")).unwrap();
    let logger = Logger::open(
        &crate::observability::RuntimeOptions::default(),
        "collect-aros",
    )
    .unwrap();
    let request = driver_request(&output, directory.path());
    let mut links = Vec::new();
    let mut execute = |_tool: &Path, _invocation: Option<&str>, arguments: &[OsString]| {
        links.push(arguments.to_vec());
        fs::copy(&fixture, output_argument(arguments))?;
        Ok(test_exit_status(0))
    };

    run_with(&request, &logger, &mut Vec::new(), &mut execute).unwrap();

    assert_eq!(links.len(), 2);
    let second = &links[1];
    assert!(second.iter().any(|argument| argument == "-d"));
    assert!(!second.iter().any(|argument| argument == "-lfoo"));
}

#[cfg(unix)]
#[test]
fn extra_files_and_libraries_are_merged_before_the_sets_are_read() {
    let directory = tempfile::tempdir().unwrap();
    let first = directory.path().join("first.o");
    let merged = directory.path().join("merged.o");
    let output = directory.path().join("program");
    let library = directory.path().join("lib");
    fs::create_dir(&library).unwrap();
    fs::write(library.join("libpthread.a"), b"!<arch>\n").unwrap();
    fs::write(
        &first,
        elf64_with_undefined(".text", &["pthread_mutex_lock", "NewList"]),
    )
    .unwrap();
    fs::write(&merged, elf64_with_section(".aros.set.INITLIB.10")).unwrap();
    let logger = Logger::open(
        &crate::observability::RuntimeOptions::default(),
        "collect-aros",
    )
    .unwrap();
    let mut request = driver_request(&output, directory.path());
    request.keep_script = Some(directory.path().join("sets.ld"));
    let mut links = Vec::new();
    let mut execute = |_tool: &Path, _invocation: Option<&str>, arguments: &[OsString]| {
        links.push(arguments.to_vec());
        let source = if links.len() == 1 { &first } else { &merged };
        fs::copy(source, output_argument(arguments))?;
        Ok(test_exit_status(0))
    };

    run_with(&request, &logger, &mut Vec::new(), &mut execute).unwrap();

    assert_eq!(links.len(), 3, "first, one merge pass, final");
    let merge = &links[1];
    let staged = adjacent(&output, ".collect-pre").into_os_string();
    assert_eq!(merge[..2], strings(&["-r", "-o"]));
    assert_eq!(merge[3], staged);
    assert_eq!(merge[4], library.join("libpthread.a").into_os_string());
    assert!(merge.iter().any(|argument| argument == "-lfoo"));
    assert!(merge.iter().any(|argument| argument == "-lgcc"));
    let second = &links[2];
    assert_eq!(
        second[3],
        adjacent(&output, ".collect-merge0").into_os_string()
    );
    assert!(
        !second
            .iter()
            .any(|argument| argument.to_string_lossy().ends_with("libpthread.a"))
    );
    assert!(
        fs::read_to_string(directory.path().join("sets.ld"))
            .unwrap()
            .contains("__INITLIB_LIST__")
    );
    assert!(!adjacent(&output, ".collect-merge0").exists());
}
