cmake_minimum_required(VERSION 3.22)
include("${CMAKE_CURRENT_LIST_DIR}/EngineTestTree.cmake")

set(_repo "${AROS_TEST_TREE}")
set(_fixture "${CMAKE_CURRENT_LIST_DIR}/configure-build")
string(RANDOM LENGTH 10 ALPHABET 0123456789abcdef _suffix)
# Keep the physical-path regression deterministic on macOS, where /tmp is a
# symlink to /private/tmp. The fixture must accept that alias while rejecting
# an actual symlink escape below the build root.
if(CMAKE_HOST_UNIX)
    set(_temp_base "/tmp")
elseif(DEFINED ENV{TEMP} AND NOT "$ENV{TEMP}" STREQUAL "")
    set(_temp_base "$ENV{TEMP}")
else()
    message(FATAL_ERROR "configure-build test needs /tmp or TEMP")
endif()
cmake_path(ABSOLUTE_PATH _temp_base NORMALIZE OUTPUT_VARIABLE _temp_base)
set(_root "${_temp_base}/aros-configure-build-${_suffix}")
file(REMOVE_RECURSE "${_root}")
file(MAKE_DIRECTORY "${_root}")

function(_configure name expect_success expected_message)
    set(_build "${_root}/${name}")
    execute_process(
        COMMAND "${CMAKE_COMMAND}" -S "${_fixture}" -B "${_build}" -G Ninja
        "-DAROS_SOURCE_DIR=${AROS_TEST_TREE}"
        "-DAROS_RUST_TOOLS_DIR=${AROS_TEST_TOOLS_DIR}"
        ${AROS_TEST_TOOL_ARGS}
            "-DAROS_REPO_ROOT=${_repo}"
            "-DCONFIGURE_BUILD_CASE=${name}"
        RESULT_VARIABLE _result
        OUTPUT_VARIABLE _stdout
        ERROR_VARIABLE _stderr)
    set(_log "${_stdout}${_stderr}")
    if(expect_success AND NOT _result EQUAL 0)
        message(FATAL_ERROR
            "configure-build ${name} configure failed (${_result})\n${_log}")
    elseif(NOT expect_success AND _result EQUAL 0)
        message(FATAL_ERROR "configure-build ${name} unexpectedly configured")
    endif()
    if(NOT "${expected_message}" STREQUAL "")
        string(FIND "${_log}" "${expected_message}" _found)
        if(_found LESS 0)
            message(FATAL_ERROR
                "configure-build ${name} missed '${expected_message}'\n${_log}")
        endif()
    endif()
    set(CONFIGURED_BUILD "${_build}" PARENT_SCOPE)
endfunction()

_configure(success TRUE "")
set(_build "${CONFIGURED_BUILD}")
file(SHA256
    "${_repo}/workbench/network/WirelessManager/wpa_supplicant/main_amiga.c"
    _wireless_source_before)

file(READ
    "${_build}/.aros-workbench-network-wirelessmanager-configure-contract.cmake"
    _contract)
if(_contract MATCHES "\\$<")
    message(FATAL_ERROR
        "WirelessManager configure contract retained a parent generator expression")
endif()
if(NOT _contract MATCHES "CB_LINKER")
    message(FATAL_ERROR "WirelessManager contract omitted its linker")
endif()
if(NOT _contract MATCHES "SYS/Developer/include/aros/posixc" OR
   NOT _contract MATCHES "SYS/Developer/include/aros/stdc")
    message(FATAL_ERROR
        "WirelessManager C-only configure contract lost SDK namespace defaults:\n${_contract}")
endif()

execute_process(
    COMMAND "${CMAKE_COMMAND}" --build "${_build}"
        --target workbench-network-wirelessmanager
    RESULT_VARIABLE _wireless_result
    OUTPUT_VARIABLE _wireless_stdout
    ERROR_VARIABLE _wireless_stderr)
if(NOT _wireless_result EQUAL 0)
    message(FATAL_ERROR
        "configure-build WirelessManager failed (${_wireless_result})\n${_wireless_stdout}${_wireless_stderr}")
endif()
foreach(_output IN ITEMS
        "${_build}/liblinklibs-mui.a"
        "${_build}/gen/configure/workbench/network/WirelessManager/source/wpa_supplicant/wpa_supplicant"
        "${_build}/gen/configure/workbench/network/WirelessManager/source/wpa_supplicant/wpa_passphrase"
        "${_build}/gen/configure/workbench/network/WirelessManager/source/wpa_supplicant/wpa_cli"
        "${_build}/SYS/C/WirelessManager")
    if(NOT EXISTS "${_output}")
        message(FATAL_ERROR "WirelessManager omitted ${_output}")
    endif()
endforeach()

execute_process(
    COMMAND "${CMAKE_COMMAND}" --build "${_build}"
        --target workbench-network-wirelessmanager
    RESULT_VARIABLE _wireless_noop_result
    OUTPUT_VARIABLE _wireless_noop_stdout
    ERROR_VARIABLE _wireless_noop_stderr)
set(_wireless_noop_log "${_wireless_noop_stdout}${_wireless_noop_stderr}")
if(NOT _wireless_noop_result EQUAL 0 OR
   NOT _wireless_noop_log MATCHES "no work to do")
    message(FATAL_ERROR
        "WirelessManager second build was not a no-op\n${_wireless_noop_log}")
endif()

_configure(success TRUE "")
execute_process(
    COMMAND "${CMAKE_COMMAND}" --build "${CONFIGURED_BUILD}"
        --target workbench-network-wirelessmanager
    RESULT_VARIABLE _reconfigure_result
    OUTPUT_VARIABLE _reconfigure_stdout
    ERROR_VARIABLE _reconfigure_stderr)
set(_reconfigure_log "${_reconfigure_stdout}${_reconfigure_stderr}")
if(NOT _reconfigure_result EQUAL 0 OR
   NOT _reconfigure_log MATCHES "no work to do")
    message(FATAL_ERROR
        "configure-build rebuilt WirelessManager after a no-op reconfigure\n${_reconfigure_log}")
endif()
file(SHA256
    "${_repo}/workbench/network/WirelessManager/wpa_supplicant/main_amiga.c"
    _wireless_source_after)
if(NOT _wireless_source_before STREQUAL _wireless_source_after)
    message(FATAL_ERROR "configure-style runner modified WirelessManager sources")
endif()

# ADFlib's old in-tree configure input inventory is no longer an AROS source:
# the current recipe fetches ADFlib 0.10.7 and builds it with ExternalCMake.
# Keep the configure runner's inventory rejection probes as negative-only
# cases; they cannot claim a product was built from these temporary sentinels.
_configure(bad-inventory FALSE "missing or escaped configure input missing.c")
_configure(escape-binary FALSE "binary directory must be a private child")
_configure(wrong-identity FALSE "target identity differs from the audited")
_configure(symlink-binary FALSE "configure root escapes the build tree")
_configure(symlink-input FALSE "missing or escaped configure input src/adf_env.c")

file(REMOVE_RECURSE "${_root}")
message(STATUS "configure-style build test passed")
