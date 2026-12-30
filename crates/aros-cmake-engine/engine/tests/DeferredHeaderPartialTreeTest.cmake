cmake_minimum_required(VERSION 3.22)
include("${CMAKE_CURRENT_LIST_DIR}/EngineTestTree.cmake")
find_program(_clang NAMES clang REQUIRED)
# The consumer is a freestanding ELF archive, not a Darwin host binary.
# Keep host architecture flags out of both positive and refusal configurations.

if(DEFINED ENV{TMPDIR} AND NOT "$ENV{TMPDIR}" STREQUAL "")
    set(_temp_root "$ENV{TMPDIR}")
else()
    set(_temp_root "/tmp")
endif()
string(RANDOM LENGTH 16 ALPHABET 0123456789abcdef _suffix)
set(_build "${_temp_root}/aros-deferred-header-${_suffix}")
set(_source "${CMAKE_CURRENT_LIST_DIR}/deferred-header-partial-tree")

foreach(_pass RANGE 1 2)
    execute_process(
        COMMAND "${CMAKE_COMMAND}" -S "${_source}" -B "${_build}" -G Ninja
            -DCMAKE_SYSTEM_NAME=Generic
            "-DCMAKE_C_COMPILER=${_clang}"
            "-DAROS_SOURCE_DIR=${AROS_TEST_TREE}"
            "-DAROS_RUST_TOOLS_DIR=${AROS_TEST_TOOLS_DIR}"
            ${AROS_TEST_TOOL_ARGS}
        RESULT_VARIABLE _configure_result
        OUTPUT_VARIABLE _configure_stdout
        ERROR_VARIABLE _configure_stderr)
    if(NOT _configure_result EQUAL 0)
        message(FATAL_ERROR
            "deferred-header configure failed on pass ${_pass}\n"
            "${_configure_stdout}\n${_configure_stderr}")
    endif()
    if(_pass EQUAL 2)
        file(REMOVE "${_build}/Ports/fixture/generated.h")
    endif()
    execute_process(
        COMMAND "${CMAKE_COMMAND}" --build "${_build}" --target consumer native-program
        RESULT_VARIABLE _build_result
        OUTPUT_VARIABLE _build_stdout
        ERROR_VARIABLE _build_stderr)
    if(NOT _build_result EQUAL 0)
        message(FATAL_ERROR
            "deferred-header build failed on pass ${_pass}\n"
            "${_build_stdout}\n${_build_stderr}")
    endif()
    execute_process(COMMAND "${_build}/hosttools/sample-check"
        COMMAND_ERROR_IS_FATAL ANY)
    foreach(_root IN ITEMS Ports/fixture SYS/Developer/include GENINCDIR)
        file(READ "${_build}/${_root}/generated.h" _generated)
        if(NOT _generated STREQUAL "#define FIXTURE_HEADER_VALUE 42\n")
            message(FATAL_ERROR "generated header missing or stale in ${_root}")
        endif()
    endforeach()
endforeach()

file(READ "${_build}/SYS/Developer/include/zlib.h" _staged)
if(NOT _staged STREQUAL "#define FIXTURE_HEADER_VALUE 42\n")
    message(FATAL_ERROR "staged header does not match the completed fetch")
endif()
foreach(_include_root IN ITEMS "${_build}/SYS/Developer/include" "${_build}/GENINCDIR")
    if(NOT EXISTS "${_include_root}/optional-present.h" OR
       EXISTS "${_include_root}/optional-absent.h")
        message(FATAL_ERROR "optional headers do not match the completed fetch")
    endif()
endforeach()
# An SDK header reached through -idirafter must trigger a rebuild, and a
# blanket warning suppression in host flags must not override strict mode.
file(APPEND "${_build}/SYS/Developer/include/generated.h" "#warning changed_host_dependency\n")
execute_process(
    COMMAND "${CMAKE_COMMAND}" --build "${_build}" --target native-program
    RESULT_VARIABLE _warning_result
    OUTPUT_VARIABLE _warning_stdout ERROR_VARIABLE _warning_stderr)
if(_warning_result EQUAL 0 OR NOT "${_warning_stdout}${_warning_stderr}" MATCHES "changed_host_dependency")
    message(FATAL_ERROR "host dependency change did not trigger a strict rebuild")
endif()
set(_ambiguous_build "${_build}-ambiguous")
execute_process(
    COMMAND "${CMAKE_COMMAND}" -S "${_source}" -B "${_ambiguous_build}" -G Ninja
        -DCMAKE_SYSTEM_NAME=Generic
        "-DCMAKE_C_COMPILER=${_clang}" "-DAMBIGUOUS_FETCH_OWNER=ON"
        "-DAROS_SOURCE_DIR=${AROS_TEST_TREE}"
        "-DAROS_RUST_TOOLS_DIR=${AROS_TEST_TOOLS_DIR}"
        ${AROS_TEST_TOOL_ARGS}
    RESULT_VARIABLE _ambiguous_result
    OUTPUT_VARIABLE _ambiguous_stdout
    ERROR_VARIABLE _ambiguous_stderr)
if(_ambiguous_result EQUAL 0 OR NOT _ambiguous_stderr MATCHES "ambiguous fetch owners")
    message(FATAL_ERROR "ambiguous fetched-header owners did not fail closed\n${_ambiguous_stdout}\n${_ambiguous_stderr}")
endif()
file(REMOVE_RECURSE "${_ambiguous_build}")
file(REMOVE_RECURSE "${_build}")
message(STATUS "partial fetched-header staging test passed")
