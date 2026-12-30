//! Byte comparison of the native literal pkg-config recipe and its generated build.
use aros_transpiler::{
    DependencyGraph, TargetContext, generate_cmake, parse_mmakefile_with_context,
};
use std::{fs, path::PathBuf, process::Command};

#[path = "common/gnu_make.rs"]
mod gnu_make;
use gnu_make::gnu_make;

fn checked(cmd: &mut Command) {
    let output = cmd.output().unwrap();
    assert!(
        output.status.success(),
        "{cmd:?}\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn literal_pc_matches_make() {
    let (source, context) = profile();
    let file = source.join("workbench/libs/z/mmakefile.src");
    let parsed = parse_mmakefile_with_context(&file, &source, &context).unwrap();
    assert!(
        parsed.skipped_programs.is_empty(),
        "{:?}",
        parsed.skipped_programs
    );
    assert!(
        parsed.native_graph_errors.is_empty(),
        "{:?}",
        parsed.native_graph_errors
    );
    assert!(
        parsed.capability_errors.is_empty(),
        "{:?}",
        parsed.capability_errors
    );
    assert!(
        parsed
            .targets
            .iter()
            .any(|t| t.mmake_name == "workbench-libs-z" && t.genmodule_abi)
    );
    let rule = parsed
        .sdk_text_rules
        .into_iter()
        .find(|r| r.owner == "workbench-libs-minizip-pkgc")
        .expect("literal pc producer");
    let header_owner = "workbench-libs-minizip-includes-copy";
    let headers = parsed
        .header_transforms
        .into_iter()
        .filter(|r| r.name == header_owner)
        .collect::<Vec<_>>();
    assert_eq!(headers.len(), 5);
    for header in &headers {
        assert!(header.copy_only);
        assert_eq!(header.dependencies, ["zlib-fetch"]);
    }
    let owner = rule.owner.clone();
    let mut graph = DependencyGraph::default();
    graph.sdk_text_rules.push(rule);
    graph.header_transforms = headers;
    let cmake = generate_cmake(&graph);
    let call = cmake
        .split_once("aros_write_sdk_literal_text(\n")
        .unwrap()
        .1
        .split_once("\n)\n")
        .unwrap()
        .0;
    let mut copies = String::new();
    for body in cmake.split("aros_transform_header(\n").skip(1) {
        use std::fmt::Write;
        writeln!(
            copies,
            "aros_transform_header(\n{}\n)",
            body.split_once("\n)\n").unwrap().0
        )
        .unwrap();
    }
    assert_eq!(copies.matches("aros_transform_header(").count(), 5);
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let build = root.join("build");
    let names = ["ioapi.h", "unzip.h", "zip.h", "crypt.h", "ints.h"];
    let fetched = build.join("ports/zlib/zlib/contrib/minizip");
    fs::create_dir_all(&fetched).unwrap();
    for name in names {
        fs::write(fetched.join(name), format!("/* {name} */\n")).unwrap();
    }
    let engine = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../aros-cmake-engine/engine")
        .canonicalize()
        .unwrap();
    fs::write(root.join("CMakeLists.txt"),format!(r#"cmake_minimum_required(VERSION 3.22)
project(literal C)
set(AROS_SOURCE_DIR "{1}")
set(AROS_TARGET_CPU arm)
set(AROS_TARGET_PLATFORM raspi)
if(DEFINED ENV{{AROS_GENMODULE_BIN}})
    set(AROS_GENMODULE_BIN "$ENV{{AROS_GENMODULE_BIN}}")
else()
    # Isolate the header transform like the engine header-transform-boundary fixture.
    set(CMAKE_MODULE_PATH "${{CMAKE_BINARY_DIR}}/fixture-modules")
    file(MAKE_DIRECTORY "${{CMAKE_MODULE_PATH}}")
    file(WRITE "${{CMAKE_MODULE_PATH}}/BootstrapSDK.cmake"
        "function(aros_bootstrap_sdk_includes)\nendfunction()\n")
endif()
include("{0}/AROS.cmake")
set(AROS_BUILD_DIR "${{CMAKE_BINARY_DIR}}")
set(AROS_SYS_DIR "${{CMAKE_BINARY_DIR}}/SYS")
set(AROS_DEVELOPER_LIB_DIR "${{AROS_SYS_DIR}}/Developer/lib")
set(AROS_SDK_INCLUDE_DIR "${{AROS_SYS_DIR}}/Developer/include")
set(AROS_PORTS_DIR "${{CMAKE_BINARY_DIR}}/ports")
add_custom_target(zlib-fetch)
file(WRITE "${{CMAKE_BINARY_DIR}}/stamp" "ready")
set_target_properties(zlib-fetch PROPERTIES AROS_FETCH_COMPLETION_STAMP "${{CMAKE_BINARY_DIR}}/stamp" AROS_FETCH_DESTINATION "${{CMAKE_BINARY_DIR}}/ports")
aros_write_sdk_literal_text(
{call}
)
{copies}
"#,engine.display(),source.display())).unwrap();
    checked(
        Command::new("cmake")
            .arg("-S")
            .arg(&root)
            .arg("-B")
            .arg(&build)
            .args(["-G", "Ninja"]),
    );
    checked(Command::new("cmake").arg("--build").arg(&build).args([
        "--target",
        &owner,
        header_owner,
    ]));
    for name in names {
        assert_eq!(
            fs::read(fetched.join(name)).unwrap(),
            fs::read(build.join("SYS/Developer/include/minizip").join(name)).unwrap()
        );
    }
    let text = fs::read_to_string(file).unwrap();
    let marker = "$(AROS_LIB)/pkgconfig/minizip.pc :";
    let recipe = text
        .split_once(marker)
        .unwrap()
        .1
        .split_once("\n\n")
        .unwrap()
        .0;
    fs::write(root.join("Makefile"),format!("AROS_LIB := lib\nIF := if\nTEST := test\nECHO := echo\nMKDIR := mkdir -p\nNOP := :\n{marker}{recipe}\n")).unwrap();
    checked(
        Command::new(gnu_make())
            .current_dir(&root)
            .args(["-rR", "lib/pkgconfig/minizip.pc"]),
    );
    assert_eq!(
        fs::read(root.join("lib/pkgconfig/minizip.pc")).unwrap(),
        fs::read(build.join("SYS/Developer/lib/pkgconfig/minizip.pc")).unwrap()
    );
}

fn profile() -> (PathBuf, TargetContext) {
    let source = PathBuf::from(std::env::var_os("AROS_TEST_SOURCE_ROOT").unwrap())
        .canonicalize()
        .unwrap();
    let context = TargetContext {
        cpu: Some("arm".into()),
        platform: Some("raspi".into()),
        variant: Some(String::new()),
        toolchain: Some("llvm".into()),
        make_variables: [
            ("ECHO".to_owned(), "echo".to_owned()),
            ("RM".into(), "rm -rf".into()),
            ("ROM_OPTIMIZATION_CFLAGS".into(), String::new()),
        ]
        .into(),
        ..TargetContext::default()
    };
    (source, context)
}

#[test]
fn version_header_matches_make() {
    let (source, context) = profile();
    let file = source.join("workbench/libs/libssh/mmakefile.src");
    let parsed = parse_mmakefile_with_context(&file, &source, &context).unwrap();
    let rule = parsed
        .sdk_text_rules
        .into_iter()
        .find(|r| r.owner == "libssh-genversion")
        .unwrap_or_else(|| panic!("{:?}", parsed.capability_errors));
    assert_eq!(rule.fetch_owner, "libssh-fetch");
    let mut graph = DependencyGraph::default();
    graph.sdk_text_rules.push(rule);
    let cmake = generate_cmake(&graph);
    let call = cmake
        .split_once("aros_transform_sdk_text(\n")
        .unwrap()
        .1
        .split_once("\n)\n")
        .unwrap()
        .0;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let build = root.join("build");
    let rel = "libssh/libssh-0.12.2/include/libssh/libssh_version.h";
    let template = "@libssh_VERSION_MAJOR@ @libssh_VERSION_MAJOR@\r\n@libssh_VERSION_MINOR@.@libssh_VERSION_PATCH@\n@libssh_VERSION_PATCH@";
    for folder in [root.join("native"), build.join("ports")] {
        let path = folder.join(format!("{rel}.cmake"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, template).unwrap();
    }
    let text = fs::read_to_string(file).unwrap();
    let vars = text
        .split_once("LIBSSH_VERSION :=")
        .unwrap()
        .1
        .split_once("# mbedTLS")
        .unwrap()
        .0;
    let rule = text
        .split_once("LIBSSH_VERSION_H :=")
        .unwrap()
        .1
        .split_once("\n\n# src/")
        .unwrap()
        .0;
    fs::write(root.join("Makefile"),format!("PORTSDIR := native\nECHO := echo\nlibssh-fetch:\nLIBSSH_VERSION :={vars}LIBSSH_VERSION_H :={rule}\n")).unwrap();
    checked(
        Command::new(gnu_make())
            .current_dir(&root)
            .args(["-rR", "libssh-genversion"]),
    );
    let engine = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../aros-cmake-engine/engine")
        .canonicalize()
        .unwrap();
    let project = format!(
        r#"cmake_minimum_required(VERSION 3.22)
project(template NONE)
set(AROS_SOURCE_DIR "{1}")
set(AROS_DEVELOPER_LIB_DIR "${{CMAKE_BINARY_DIR}}/Developer/lib")
set(AROS_PORTS_DIR "${{CMAKE_BINARY_DIR}}/ports")
include("{0}/SdkTextRules.cmake")
add_custom_target(libssh-fetch)
file(WRITE "${{CMAKE_BINARY_DIR}}/stamp" "ready")
set_target_properties(libssh-fetch PROPERTIES AROS_FETCH_COMPLETION_STAMP "${{CMAKE_BINARY_DIR}}/stamp" AROS_FETCH_DESTINATION "${{AROS_PORTS_DIR}}/libssh")
aros_transform_sdk_text(
{call}
)
"#,
        engine.display(),
        source.display()
    );
    let configure = || {
        let mut cmd = Command::new("cmake");
        cmd.arg("-S")
            .arg(&root)
            .arg("-B")
            .arg(&build)
            .args(["-G", "Ninja"]);
        cmd
    };
    let list = root.join("CMakeLists.txt");
    fs::write(&list, &project).unwrap();
    checked(&mut configure());
    checked(
        Command::new("cmake")
            .arg("--build")
            .arg(&build)
            .args(["--target", "libssh-genversion"]),
    );
    assert_eq!(
        fs::read(root.join("native").join(rel)).unwrap(),
        fs::read(build.join("ports").join(rel)).unwrap()
    );
    for bad in [
        project.replace("FETCHED_HEADER", ""),
        project.replace(".h.cmake", ".h.other"),
        project.replace("REPLACE_FIRST_PER_LINE", "REPLACE_ALL"),
    ] {
        assert_ne!(bad, project);
        fs::write(&list, bad).unwrap();
        assert!(!configure().output().unwrap().status.success());
    }
}

#[test]
fn guarded_archives_are_owned_by_the_declaring_module() {
    let (source, context) = profile();
    let file = source.join("workbench/libs/vulkan/mmakefile.src");
    let parsed = parse_mmakefile_with_context(&file, &source, &context).unwrap();
    assert_eq!(
        parsed.archive_guards.len(),
        1,
        "{:?} {:?}",
        parsed
            .targets
            .iter()
            .map(|t| (
                &t.target_name,
                &t.module_macro,
                t.genmodule_abi,
                &t.linklib_output_dir
            ))
            .collect::<Vec<_>>(),
        parsed.capability_errors
    );
    let rule = &parsed.archive_guards[0];
    assert_eq!(rule.library, "vulkan");
    assert_eq!(rule.member, "vulkan_loader.o");
    let mut graph = DependencyGraph::default();
    graph.archive_guards = parsed.archive_guards;
    let generated = generate_cmake(&graph);
    let call = generated
        .split_once("aros_guard_client_archives(\n")
        .unwrap()
        .1
        .split_once("\n)\n")
        .unwrap()
        .0;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let build = root.join("build");
    let engine = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../aros-cmake-engine/engine")
        .canonicalize()
        .unwrap();
    fs::write(root.join("stub.c"), "int stub(void){return 1;}\n").unwrap();
    fs::write(root.join("CMakeLists.txt"),format!(r#"cmake_minimum_required(VERSION 3.22)
project(guard C)
set(AROS_SOURCE_DIR "{1}")
set(AROS_DEVELOPER_LIB_DIR "${{CMAKE_BINARY_DIR}}/Developer/lib")
include("{0}/ArchiveGuards.cmake")
foreach(suffix "" "-rel")
    set(lib "workbench-libs-vulkan-linklib${{suffix}}")
    string(REPLACE "-" "_" tail "${{suffix}}")
    add_library("${{lib}}" STATIC stub.c)
    set_target_properties("${{lib}}" PROPERTIES OUTPUT_NAME "vulkan${{tail}}" ARCHIVE_OUTPUT_DIRECTORY "${{AROS_DEVELOPER_LIB_DIR}}")
endforeach()
aros_guard_client_archives(
{call}
)
"#,engine.display(),source.display())).unwrap();
    checked(
        Command::new("cmake")
            .arg("-S")
            .arg(&root)
            .arg("-B")
            .arg(&build)
            .args(["-G", "Ninja"]),
    );
    let rebuild = || {
        let mut cmd = Command::new("cmake");
        cmd.env("ZERO_AR_DATE", "1").arg("--build").arg(&build);
        cmd
    };
    checked(&mut rebuild());
    let lib = build.join("Developer/lib/libvulkan.a");
    let rel = build.join("Developer/lib/libvulkan_rel.a");
    let before = fs::metadata(&lib).unwrap().modified().unwrap();
    checked(&mut rebuild());
    assert_eq!(before, fs::metadata(&lib).unwrap().modified().unwrap());
    let member = root.join("vulkan_loader.o");
    checked(
        Command::new("cc")
            .arg("-c")
            .arg(root.join("stub.c"))
            .arg("-o")
            .arg(&member),
    );
    for path in [&lib, &rel] {
        let original = fs::read(path).unwrap();
        checked(Command::new("ar").arg("r").arg(path).arg(&member));
        checked(&mut rebuild());
        assert_eq!(fs::read(path).unwrap(), original);
    }
    #[cfg(unix)]
    {
        let victim = root.join("outside.a");
        fs::write(&victim, "vulkan_loader.o").unwrap();
        fs::remove_file(&rel).unwrap();
        std::os::unix::fs::symlink(&victim, &rel).unwrap();
        fs::write(&lib, "vulkan_loader.o").unwrap();
        assert!(!rebuild().output().unwrap().status.success());
        assert_eq!(fs::read_to_string(victim).unwrap(), "vulkan_loader.o");
        assert_eq!(fs::read_to_string(lib).unwrap(), "vulkan_loader.o");
    }
}

#[test]
fn archive_guard_rejects_overrides_and_incomplete_configuration() {
    let (source, mut context) = profile();
    let file = source.join("workbench/libs/vulkan/mmakefile.src");
    for (name, value) in [("RM", "true"), ("ECHO", "printf")] {
        let mut changed = context.clone();
        changed
            .make_variables
            .insert(name.to_owned(), value.to_owned());
        let parsed = parse_mmakefile_with_context(&file, &source, &changed).unwrap();
        assert!(parsed.archive_guards.is_empty());
    }
    context
        .make_include_bindings
        .insert("config/aros.cfg".into(), "missing-source-config.mk".into());
    let parsed = parse_mmakefile_with_context(&file, &source, &context).unwrap();
    assert!(parsed.archive_guards.is_empty());
}
