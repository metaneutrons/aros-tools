pub fn build_location(name: &str) -> Option<&'static str> {
    match name {
        "AROS_DEVELOPER" => Some("${AROS_DEVELOPER_DIR}"),
        "AROS_DEBUG" => Some("${AROS_DEVELOPER_DIR}/Debug"),
        "AROS_TESTS" => Some("${AROS_DEVELOPER_DIR}/Debug/Tests"),
        "AROS_DIR_DEVELOPER" => Some("Developer"),
        "AROS_DIR_INCLUDE" => Some("include"),
        "AROS_LIB" => Some("${AROS_DEVELOPER_LIB_DIR}"),
        "AROS_CONTRIB_INCLUDES" => Some("${AROS_DEVELOPER_SDK_DIR}/Extras/include"),
        "AROS_CONTRIB_LIB" => Some("${AROS_DEVELOPER_SDK_DIR}/Extras/lib"),
        "SRCDIR" => Some("${AROS_SOURCE_DIR}"),
        "TOP" => Some("${AROS_BUILD_DIR}"),
        "HOSTDIR" => Some("${AROS_BUILD_DIR}/hosttools"),
        "PORTSDIR" => Some("${AROS_PORTS_DIR}"),
        "PORTSSOURCEDIR" => Some("${AROS_PORTS_SOURCE_DIR}"),
        // Same mapping as includes.rs: the generated per-module tree lives
        // under <build>/gen, not at the build root.
        "GENDIR" => Some("${CMAKE_BINARY_DIR}/gen"),
        "GENINCDIR" => Some("${CMAKE_BINARY_DIR}/GENINCDIR"),
        _ => None,
    }
}

pub fn literal_path_component(value: &str) -> bool {
    !matches!(value, "" | "." | "..")
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+'))
}

pub fn object_directory(relative: &str) -> String {
    let base = build_location("GENDIR").expect("GENDIR is a standard build location");
    if relative.is_empty() {
        base.to_owned()
    } else {
        format!("{base}/{relative}")
    }
}

/// Make and CMake use different names for the target platform. Both
/// compiler definitions and include paths use this exact translation.
pub fn target_parameter(name: &str) -> Option<&'static str> {
    match name {
        // Target parameters are passed through as CMake variables so the
        // transpiler stays target-agnostic.
        "CPU" | "AROS_TARGET_CPU" => Some("${AROS_TARGET_CPU}"),
        "ARCH" | "AROS_TARGET_ARCH" => Some("${AROS_TARGET_PLATFORM}"),
        "AROS_TARGET_PLATFORM" => Some("${AROS_TARGET_LEGACY_PLATFORM}"),
        "FAMILY" | "AROS_TARGET_FAMILY" => Some("${AROS_TARGET_FAMILY}"),
        "AROS_TARGET_CPU32" => Some("${AROS_TARGET_CPU32}"),
        "AROS_TARGET_VARIANT" => Some("${AROS_TARGET_VARIANT}"),
        "AROS_TARGET_ICONSET" => Some("${AROS_TARGET_ICONSET}"),
        _ => None,
    }
}
