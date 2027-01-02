//! The engine records which recipe makes a file of the system tree.
#![cfg(unix)]

use std::{fs, path::Path, process::Command};

const PROJECT: &str = r#"
cmake_minimum_required(VERSION 3.22)
project(Origins C)
set(AROS_SOURCE_DIR "${CMAKE_SOURCE_DIR}/source")
set(AROS_PORTS_DIR "${CMAKE_BINARY_DIR}/Ports")
set(AROS_BUILD_DIR "${CMAKE_BINARY_DIR}")
set(SYS "${CMAKE_BINARY_DIR}/SYS")
include("${ENGINE}/SystemFiles.cmake")
# The engine defines this function beside the module builder.
function(_aros_module_config out mmake directory target)
    set(${out} "${directory}/${target}.conf" PARENT_SCOPE)
endfunction()
set_property(GLOBAL PROPERTY AROS_METAMAKE_DEFAULT_ROOT AROS)

aros_copy_system_files(NAME fonts RECIPE_DIRECTORY "workbench/fonts"
    COPIES "${AROS_SOURCE_DIR}/a b.font" "${SYS}/Fonts/a b.font")
aros_record_origin(TARGET outside FILES "${CMAKE_BINARY_DIR}/gen/outside")
aros_record_origin(TARGET absolute FILES "${SYS}/one" "${CMAKE_BINARY_DIR}/gen/two"
    RECIPE_DIRECTORY "${AROS_SOURCE_DIR}/rom/dos/" MEMBERS a.library ARCHIVE grub-2.16)
aros_record_origin(TARGET foreign FILES "${SYS}/a \"quoted\" name" RECIPE_DIRECTORY "/elsewhere")
aros_record_tree_origin(TARGET tree SOURCE "${AROS_SOURCE_DIR}/in"
    DESTINATION "${SYS}/Docs" ONLY x y EXCEPT .bak)

file(WRITE "${AROS_PORTS_DIR}/zip/zip-1/main.c" "int main(void) { return 0; }\n")
add_executable(dos "${AROS_PORTS_DIR}/zip/zip-1/main.c")
set_target_properties(dos PROPERTIES OUTPUT_NAME "dos.library"
    RUNTIME_OUTPUT_DIRECTORY "${SYS}/Libs" AROS_CANONICAL_RUNTIME_NAME "dos.library"
    AROS_RECIPE_DIRECTORY "${AROS_SOURCE_DIR}/rom/dos")
# The engine compiles this file as long as the archive is not unpacked.
file(WRITE "${CMAKE_BINARY_DIR}/proxy.c" "int main(void) { return 0; }\n")
aros_record_source_origin("${CMAKE_BINARY_DIR}/proxy.c" "${AROS_PORTS_DIR}/zip/zip-1/src/late")
add_executable(progs-list "${CMAKE_BINARY_DIR}/proxy.c")
set_target_properties(progs-list PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${SYS}/C"
    AROS_LINK_DECLARATION_ID progs)
add_executable(tool "${AROS_PORTS_DIR}/zip/zip-1/main.c")
# The package is not part of the default target, its members are built all the same.
add_custom_target(AROS)
add_custom_target(workbench)
add_dependencies(AROS workbench)
add_dependencies(workbench fonts)
add_custom_target(package)
set_target_properties(package PROPERTIES AROS_ORIGIN_MEMBERS "dos")
set_target_properties(dos PROPERTIES AROS_ORIGIN_COPIES "${SYS}/Libs/dos-copy.library")
set_property(GLOBAL PROPERTY AROS_PACKAGE_TARGETS package)
foreach(fetch zip ids)
    add_custom_target(${fetch})
    set_property(GLOBAL APPEND PROPERTY AROS_FETCH_TARGETS ${fetch})
endforeach()
set_target_properties(zip PROPERTIES
    AROS_FETCH_ARCHIVE zip-1 AROS_FETCH_DESTINATION "${AROS_PORTS_DIR}/zip")
set_target_properties(ids PROPERTIES AROS_FETCH_ARCHIVE pci.ids AROS_FETCH_DESTINATION "."
    AROS_FETCH_LOCATION "${CMAKE_BINARY_DIR}/downloads")
"#;

fn configure(root: &Path) -> Vec<serde_json::Value> {
    let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("engine");
    let output = Command::new("cmake")
        .arg("-S")
        .arg(root)
        .arg("-B")
        .arg(root.join("build"))
        .arg(format!("-DENGINE={}", engine.display()))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    fs::read_to_string(root.join("build/aros-origins.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn every_kind_of_output_below_sys_is_recorded() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("source/rom/dos")).unwrap();
    fs::write(root.join("source/rom/dos/dos.conf"), "").unwrap();
    fs::write(root.join("source/a b.font"), "font").unwrap();
    fs::write(root.join("CMakeLists.txt"), PROJECT).unwrap();
    let records = configure(&root);
    assert_eq!(records, configure(&root), "a second run changes nothing");

    let build = root.join("build");
    let path = |path: &str| build.join(path).to_str().unwrap().to_owned();
    let of = |target: &str| {
        let found: Vec<_> = records.iter().filter(|r| r["target"] == target).collect();
        assert_eq!(found.len(), 1, "{target}: {found:?}");
        found[0].clone()
    };
    assert_eq!(records[0]["kind"], "build");
    assert_eq!(
        records[0]["built"],
        serde_json::json!(["AROS", "dos", "fonts", "package", "workbench"])
    );
    let fonts = of("fonts");
    assert_eq!(fonts["directory"], "workbench/fonts");
    assert_eq!(fonts["files"][0], path("SYS/Fonts/a b.font"));
    assert!(records.iter().all(|r| r["target"] != "outside"));
    assert!(records.iter().all(|r| r["target"] != "tool"));
    let absolute = of("absolute");
    assert_eq!(absolute["directory"], "rom/dos");
    assert_eq!(absolute["files"], serde_json::json!([path("SYS/one")]));
    assert_eq!(absolute["archive"], "grub-2.16");
    assert_eq!(absolute["members"][0], "a.library");
    assert!(of("foreign")["directory"].is_null());
    assert_eq!(of("foreign")["files"][0], path("SYS/a \"quoted\" name"));
    let tree = of("tree");
    assert_eq!(tree["destination"], path("SYS/Docs"));
    assert_eq!(tree["only"], serde_json::json!(["x", "y"]));
    assert_eq!(tree["except"], serde_json::json!([".bak"]));
    let dos = records
        .iter()
        .find(|r| r["kind"] == "linked" && r["target"] == "dos")
        .unwrap();
    assert_eq!(dos["file"], path("SYS/Libs/dos.library"));
    assert_eq!(dos["directory"], "rom/dos");
    assert_eq!(dos["module"], "dos.library");
    assert!(
        dos["config"]
            .as_str()
            .unwrap()
            .ends_with("rom/dos/dos.conf")
    );
    assert_eq!(dos["sources"][0], path("Ports/zip/zip-1"));
    let copy = records
        .iter()
        .find(|r| r["kind"] == "files" && r["target"] == "dos")
        .unwrap();
    assert_eq!(copy["directory"], "rom/dos");
    assert_eq!(copy["files"][0], path("SYS/Libs/dos-copy.library"));
    assert_eq!(of("progs")["file"], path("SYS/C/progs-list"));
    assert!(of("progs")["module"].is_null());
    assert_eq!(of("progs")["sources"][0], path("Ports/zip/zip-1/src"));
    let archives: Vec<_> = records.iter().filter(|r| r["kind"] == "archive").collect();
    assert_eq!(archives[0]["port"], "zip");
    assert_eq!(archives[0]["destination"], path("Ports/zip"));
    assert!(archives[1]["port"].is_null());
    assert_eq!(archives[1]["destination"], path("downloads/pci.ids"));
}
