use std::{fs, path::Path, process::Command};

#[test]
fn compiler_features_probe_actual_languages_and_fallbacks() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path();
    let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("engine");
    fs::write(
        src.join("CMakeLists.txt"),
        r#"
cmake_minimum_required(VERSION 3.22)
project(Features LANGUAGES C CXX)
include("@ENGINE@/CompilerFeatures.cmake")
add_library(mixed OBJECT c.c cxx.cpp)
target_compile_options(mixed PRIVATE -Werror)
aros_apply_flags(mixed COMPILE_OPTIONS
    "AROS_PROBE:C:-fno-aros-fake,-ffreestanding"
    "AROS_PROBE:C:-Wno-aros-fake"
    "AROS_PROBE:CXX:-fno-exceptions"
    "SHELL:-include \"@SRC@/first file.h\""
    "SHELL:-include \"@SRC@/second.h\"")
get_target_property(opts mixed COMPILE_OPTIONS)
if(opts MATCHES "aros-fake|AROS_PROBE")
    message(FATAL_ERROR "unresolved capability or unsupported switch")
endif()
"#
        .replace("@ENGINE@", &engine.to_string_lossy())
        .replace("@SRC@", &src.to_string_lossy()),
    )
    .unwrap();
    fs::write(src.join("first file.h"), "#define FIRST 1\n").unwrap();
    fs::write(
        src.join("second.h"),
        "#if !FIRST\n#error header order\n#endif\n#define SECOND 1\n",
    )
    .unwrap();
    fs::write(
        src.join("c.c"),
        "#if __STDC_HOSTED__ || !SECOND\n#error missing C flags\n#endif\nint a;\n",
    )
    .unwrap();
    fs::write(src.join("cxx.cpp"),"#if !__STDC_HOSTED__ || defined(__EXCEPTIONS) || !SECOND\n#error C++ flag isolation\n#endif\nint b;\n").unwrap();
    for args in [
        &["-G", "Ninja", "-S", ".", "-B", "out"][..],
        &["--build", "out"],
    ] {
        let run = Command::new("cmake")
            .current_dir(src)
            .args(args)
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{}{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
    }
}
