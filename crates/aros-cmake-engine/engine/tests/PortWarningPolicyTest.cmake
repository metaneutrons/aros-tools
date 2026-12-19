cmake_minimum_required(VERSION 3.22)
include("${CMAKE_CURRENT_LIST_DIR}/EngineTestTree.cmake")
find_program(_clang NAMES clang REQUIRED)

if(DEFINED ENV{TMPDIR} AND NOT "$ENV{TMPDIR}" STREQUAL "")
    set(_temp_root "$ENV{TMPDIR}")
else()
    set(_temp_root "/tmp")
endif()
string(RANDOM LENGTH 16 ALPHABET 0123456789abcdef _suffix)
set(_build_root "${_temp_root}/aros-port-warning-${_suffix}")
set(_source "${CMAKE_CURRENT_LIST_DIR}/port-warning-policy")

function(_port_warning_build name probe out_result out_log)
    set(_build "${_build_root}/${name}")
    execute_process(
        COMMAND "${CMAKE_COMMAND}" -S "${_source}" -B "${_build}" -G Ninja
            -DCMAKE_SYSTEM_NAME=Generic
            "-DCMAKE_C_COMPILER=${_clang}"
            "-DSTRICT_PROBE=${probe}"
            "-DAROS_SOURCE_DIR=${AROS_TEST_TREE}"
            "-DAROS_RUST_TOOLS_DIR=${AROS_TEST_TOOLS_DIR}"
            ${AROS_TEST_TOOL_ARGS}
        RESULT_VARIABLE _configure_result
        OUTPUT_VARIABLE _configure_stdout
        ERROR_VARIABLE _configure_stderr)
    if(NOT _configure_result EQUAL 0)
        message(FATAL_ERROR "port-warning ${name} configure failed\n"
            "${_configure_stdout}\n${_configure_stderr}")
    endif()
    if(NOT _configure_stdout MATCHES "AROS: 3 Port source\\(s\\) report warnings")
        message(FATAL_ERROR "port-warning ${name}: expected three relaxed Port sources\n"
            "${_configure_stdout}")
    endif()
    execute_process(
        COMMAND "${CMAKE_COMMAND}" --build "${_build}" --target mixed -- -k 0
        RESULT_VARIABLE _build_result
        OUTPUT_VARIABLE _build_stdout
        ERROR_VARIABLE _build_stderr)
    set(${out_result} "${_build_result}" PARENT_SCOPE)
    set(${out_log} "${_build_stdout}\n${_build_stderr}" PARENT_SCOPE)
endfunction()

# Positive probe: all three Port sources warn, nothing fails.
_port_warning_build(relaxed OFF _result _log)
if(NOT _result EQUAL 0)
    message(FATAL_ERROR "Port warnings failed the build\n${_log}")
endif()
foreach(_name IN ITEMS present fetched port_generated)
    if(NOT _log MATCHES "${_name}[^\n]*warning: explicitly assigning")
        message(FATAL_ERROR "Port source ${_name} did not report its warning\n${_log}")
    endif()
endforeach()

# Counter-probe: an AROS source in the same target stays strict.
_port_warning_build(strict SOURCE _result _log)
if(_result EQUAL 0 OR NOT _log MATCHES "aros_warning\\.c[^\n]*error: explicitly assigning")
    message(FATAL_ERROR "AROS source warning was not an error\n${_log}")
endif()

# Counter-probe: an AROS source generated without a Port generator stays
# strict, even in the build directory of a Port generator.
_port_warning_build(generated GENERATED _result _log)
if(_result EQUAL 0 OR NOT _log MATCHES "aros_generated\\.c[^\n]*error: explicitly assigning")
    message(FATAL_ERROR "generated AROS source warning was not an error\n${_log}")
endif()

file(REMOVE_RECURSE "${_build_root}")
message(STATUS "Port warning policy test passed")
