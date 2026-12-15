cmake_minimum_required(VERSION 3.22)
project(ConfigureBuildFixture C)

if(NOT AROS_REPO_ROOT)
    message(FATAL_ERROR "AROS_REPO_ROOT is required")
endif()
if(NOT CMAKE_HOST_UNIX)
    message(FATAL_ERROR "configure-build fixture requires a POSIX host")
endif()

set(_fixture_dir "${CMAKE_CURRENT_LIST_DIR}")
set(_fixture_tools "${CMAKE_BINARY_DIR}/fixture-tools")
file(MAKE_DIRECTORY "${_fixture_tools}")
file(COPY_FILE "${_fixture_dir}/mock-tool.sh"
    "${_fixture_tools}/mock-tool.sh")
file(COPY_FILE "${_fixture_dir}/mock-linker.sh"
    "${_fixture_tools}/mock-linker.sh")
file(CHMOD
    "${_fixture_tools}/mock-tool.sh"
    "${_fixture_tools}/mock-linker.sh"
    PERMISSIONS
        OWNER_READ OWNER_WRITE OWNER_EXECUTE
        GROUP_READ GROUP_EXECUTE
        WORLD_READ WORLD_EXECUTE)

# The configure-style WirelessManager runner exercises its contract with
# deterministic mock tools. ADFlib's current recipe uses ExternalCMake and is
# qualified separately against the real host and AROS target toolchains.
set(CMAKE_C_COMPILER "${_fixture_tools}/mock-tool.sh")
set(CMAKE_AR "${_fixture_tools}/mock-tool.sh")
set(CMAKE_RANLIB "${_fixture_tools}/mock-tool.sh")
set(AROS_LLD_BIN "${_fixture_tools}/mock-linker.sh")
set(AROS_TARGET_CPU x86_64)
set(AROS_TARGET_PLATFORM pc)
set(AROS_SOURCE_DIR "${AROS_REPO_ROOT}")
set(AROS_CONFIGURE_SOURCE_ROOT "${AROS_REPO_ROOT}")

# Exercise ConfigureBuild with the same directory-level include expression
# used by the real engine. SDK staging is outside this test's scope, so stub
# only BootstrapSDK while loading the full AROS.cmake module.
set(_fixture_modules "${CMAKE_BINARY_DIR}/fixture-modules")
file(MAKE_DIRECTORY "${_fixture_modules}")
file(WRITE "${_fixture_modules}/BootstrapSDK.cmake"
    "function(aros_bootstrap_sdk_includes)\nendfunction()\n")
list(INSERT CMAKE_MODULE_PATH 0 "${_fixture_modules}")
include("${AROS_TEST_ENGINE_DIR}/AROS.cmake")

if(CONFIGURE_BUILD_CASE STREQUAL "bad-inventory" OR
   CONFIGURE_BUILD_CASE STREQUAL "symlink-input")
    # These probes exercise rejection before the runner can produce anything.
    # The synthetic input is deliberately limited to the malformed inventory
    # case; it is never used to claim an ADFlib build succeeded.
    set(_source_root "${CMAKE_BINARY_DIR}/input-source")
    set(_adflib_source "${_source_root}/tools/ADFlib")
    file(MAKE_DIRECTORY "${_adflib_source}/src")
    file(WRITE "${_adflib_source}/src/adf_env.c" "int inventory_probe;\n")
    set(_adflib_manifest "${_adflib_source}/adflib-configure.inputs")
    file(WRITE "${_adflib_manifest}" "src/adf_env.c\n")
    if(CONFIGURE_BUILD_CASE STREQUAL "bad-inventory")
        file(APPEND "${_adflib_manifest}" "missing.c\n")
    else()
        file(REMOVE "${_adflib_source}/src/adf_env.c")
        file(CREATE_LINK "${_fixture_dir}/CMakeLists.txt"
            "${_adflib_source}/src/adf_env.c" SYMBOLIC)
    endif()
    set(AROS_CONFIGURE_SOURCE_ROOT "${_source_root}")
    set(_adflib_binary "${CMAKE_BINARY_DIR}/gen/configure/tools/ADFlib/host")
    aros_build_configure(
        MMAKE_ID host-adflib
        MODE adflib-host
        SOURCE_DIR "${_adflib_source}"
        BINARY_DIR "${_adflib_binary}"
        INSTALL_PREFIX "${CMAKE_BINARY_DIR}/hosttools"
        INPUT_MANIFEST "${_adflib_manifest}"
        PRIVATE_PRODUCTS "${_adflib_binary}/build/libadf.a"
        INSTALL_PRODUCTS "${CMAKE_BINARY_DIR}/hosttools/lib/libadf.a")
else()
    set(_source_root "${AROS_REPO_ROOT}")
    set(AROS_CONFIGURE_SOURCE_ROOT "${_source_root}")
    set(_wireless_source "${_source_root}/workbench/network/WirelessManager")
    set(_wireless_manifest
        "${AROS_TEST_ENGINE_DIR}/manifests/wirelessmanager-configure.inputs")
    set(_wireless_binary
        "${CMAKE_BINARY_DIR}/gen/configure/workbench/network/WirelessManager")
    set(_wireless_prefix "${CMAKE_BINARY_DIR}/SYS")
    set(_wireless_id workbench-network-wirelessmanager)
    if(CONFIGURE_BUILD_CASE STREQUAL "escape-binary")
        set(_wireless_binary "${CMAKE_BINARY_DIR}/escaped")
    elseif(CONFIGURE_BUILD_CASE STREQUAL "wrong-identity")
        set(_wireless_id wrong-wirelessmanager-target)
    elseif(CONFIGURE_BUILD_CASE STREQUAL "symlink-binary")
        set(_escaped_configure "${CMAKE_BINARY_DIR}/../configure-escaped")
        file(MAKE_DIRECTORY "${_escaped_configure}" "${CMAKE_BINARY_DIR}/gen")
        file(CREATE_LINK "${_escaped_configure}"
            "${CMAKE_BINARY_DIR}/gen/configure" SYMBOLIC)
    endif()

    # aros_build_configure asks the link-library target where its archive is.
    # This fixture uses a non-empty sentinel because only WirelessManager's
    # runner contract, not the MUI archive implementation, is under test here.
    set(_mui_archive "${CMAKE_BINARY_DIR}/liblinklibs-mui.a")
    set(_mui_stub "${CMAKE_BINARY_DIR}/fixture-mui-stub")
    file(WRITE "${_mui_stub}" "!<arch>\n")
    add_custom_command(
        OUTPUT "${_mui_archive}"
        COMMAND "${CMAKE_COMMAND}" -E copy "${_mui_stub}" "${_mui_archive}"
        VERBATIM)
    add_custom_target(configure-fixture-mui DEPENDS "${_mui_archive}")
    add_library(linklibs-mui STATIC IMPORTED)
    set_target_properties(linklibs-mui PROPERTIES
        IMPORTED_LOCATION "${_mui_archive}")

    aros_build_configure(
        MMAKE_ID "${_wireless_id}"
        MODE wirelessmanager
        SOURCE_DIR "${_wireless_source}"
        BINARY_DIR "${_wireless_binary}"
        INSTALL_PREFIX "${_wireless_prefix}"
        INPUT_MANIFEST "${_wireless_manifest}"
        PRIVATE_PRODUCTS
            "${_wireless_binary}/source/wpa_supplicant/wpa_supplicant"
            "${_wireless_binary}/source/wpa_supplicant/wpa_passphrase"
            "${_wireless_binary}/source/wpa_supplicant/wpa_cli"
        INSTALL_PRODUCTS "${_wireless_prefix}/C/WirelessManager"
        DEPENDENCY_TARGETS linklibs-mui)
endif()
