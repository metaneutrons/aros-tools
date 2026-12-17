//! An extension is a separate obligation. Never count it as native coverage.
pub const TARGET: &str = "linklib-adflib";
const HOST: &str = "host-adflib";

fn expected(host: bool) -> String {
    let (role, owner, prefix) = if host {
        ("    HOST_BUILD\n", HOST, "${AROS_BUILD_DIR}/hosttools")
    } else {
        ("", TARGET, "${AROS_BUILD_DIR}/SYS/Developer")
    };
    let headers = aros_common::ADFLIB_HEADERS
        .iter()
        .map(|name| format!(r#""{prefix}/include/adf/{name}""#))
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        r#"aros_build_external_cmake(
{role}    INSTALL_SUBDIR "src"
    MMAKE_ID {owner}
    SOURCE_DIR "${{AROS_PORTS_DIR}}/host/adflib/ADFlib-0.10.7"
    BINARY_DIR "${{AROS_BUILD_DIR}}/gen/external-cmake/{owner}"
    INSTALL_PREFIX "{prefix}"
    FETCH_TARGET "host-adflib-fetch"
    PROVIDED_LIBRARY "adf"
    LIBRARY_PRODUCTS "{prefix}/lib/libadf.a"
    HEADER_PRODUCTS {headers}
    PUBLIC_INCLUDE_DIRS "{prefix}/include" "{prefix}/include/adf"
    OPTIONS "-DADFLIB_ENABLE_TESTS=OFF" "-DBUILD_SHARED_LIBS=OFF" "-DCMAKE_INSTALL_LIBDIR=lib"
    BUILD_TARGETS "adf"
)"#
    )
}

pub fn validate_pair(text: &str) -> bool {
    [true, false].into_iter().all(|host| {
        let id = if host { HOST } else { TARGET };
        let key = format!("MMAKE_ID {id}");
        text.lines().filter(|line| line.trim() == key).count() == 1
            && text
                .split("\n\n")
                .any(|block| block.trim() == expected(host))
    })
}

#[test]
fn providers_require_separate_roles_and_complete_products() {
    let pair = format!("{}\n\n{}", expected(true), expected(false));
    assert!(validate_pair(&pair));
    for malformed in [
        expected(true),
        format!("{pair}\n\n{}", expected(false)),
        pair.replace("HOST_BUILD", ""),
        pair.replace("SYS/Developer/lib/libadf.a", "hosttools/lib/libadf.a"),
        pair.replace("adf_dev_drivers.h", "wrong.h"),
    ] {
        assert!(!validate_pair(&malformed));
    }
}
