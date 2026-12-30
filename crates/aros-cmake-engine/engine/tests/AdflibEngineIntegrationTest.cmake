cmake_minimum_required(VERSION 3.22)
# External inputs: AROS_TEST_ADFLIB_BUILD AROS_TEST_ADFLIB_TOOLCHAIN_ROOT AROS_TEST_ADFLIB_SDK
include("${CMAKE_CURRENT_LIST_DIR}/EngineTestTree.cmake")

# Use an actual configured pc-x86_64 engine build with host-adflib-fetch
# completed, a matching target toolchain and a qualified native SDK.
foreach(_input IN ITEMS BUILD TOOLCHAIN_ROOT SDK)
    if("$ENV{AROS_TEST_ADFLIB_${_input}}" STREQUAL "")
        message(FATAL_ERROR "Set AROS_TEST_ADFLIB_${_input}")
    endif()
endforeach()
file(REAL_PATH "$ENV{AROS_TEST_ADFLIB_BUILD}" _engine_build)
file(REAL_PATH "$ENV{AROS_TEST_ADFLIB_TOOLCHAIN_ROOT}" _toolchain)
file(REAL_PATH "$ENV{AROS_TEST_ADFLIB_SDK}" _sdk)
set(_upstream "${_engine_build}/Ports/host/adflib/ADFlib-0.10.7")
set(_generated "${_engine_build}/generated_targets.cmake")
set(_archive_input "${_engine_build}/portssources/adflib/v0.10.7.tar.gz")
set(_cross_bin "${_toolchain}/bin")
set(_cross_cc "${_cross_bin}/clang")
set(_cross_ar "${_cross_bin}/llvm-ar")
set(_cross_ranlib "${_cross_bin}/llvm-ranlib")
set(_cross_ld "${_cross_bin}/ld.lld")
set(_cross_readobj "${_cross_bin}/llvm-readobj")
set(_cross_nm "${_cross_bin}/llvm-nm")
find_program(_host_cc NAMES cc REQUIRED NO_CMAKE_FIND_ROOT_PATH)

foreach(_required IN ITEMS
        "${_upstream}/CMakeLists.txt"
        "${_generated}"
        "${_archive_input}"
        "${_sdk}/include/aros/posixc"
        "${_sdk}/include/aros/stdc"
        "${_cross_cc}"
        "${_cross_ar}"
        "${_cross_ranlib}"
        "${_cross_ld}"
        "${_cross_readobj}"
        "${_cross_nm}")
    if(NOT EXISTS "${_required}")
        message(FATAL_ERROR
            "ADFlib real engine integration requires ${_required}")
    endif()
endforeach()

# Hash the fetched source tree before and after the nested host/target builds.
function(_hash_source_tree root output)
    file(GLOB_RECURSE _files LIST_DIRECTORIES FALSE RELATIVE "${root}"
        "${root}/*")
    list(SORT _files)
    set(_manifest "")
    foreach(_relative IN LISTS _files)
        file(SHA256 "${root}/${_relative}" _digest)
        string(APPEND _manifest "${_relative} ${_digest}\n")
    endforeach()
    string(SHA256 _tree_digest "${_manifest}")
    set(${output} "${_tree_digest}" PARENT_SCOPE)
endfunction()

_hash_source_tree("${_upstream}" _source_before)

if(CMAKE_HOST_UNIX)
    set(_temp_base "/tmp")
elseif(DEFINED ENV{TEMP} AND NOT "$ENV{TEMP}" STREQUAL "")
    set(_temp_base "$ENV{TEMP}")
else()
    message(FATAL_ERROR "ADFlib engine integration test needs /tmp or TEMP")
endif()
cmake_path(ABSOLUTE_PATH _temp_base NORMALIZE OUTPUT_VARIABLE _temp_base)
string(RANDOM LENGTH 10 ALPHABET 0123456789abcdef _suffix)
set(_root "${_temp_base}/aros-adflib-engine-${_suffix}")
set(_source "${_root}/probe")
set(_build "${_root}/build")
file(MAKE_DIRECTORY "${_source}")
set(_probe_source "${_source}/probe.c")
file(WRITE "${_probe_source}" [=[
#include <stdio.h>
#include <adf/adflib.h>
int main(void) {
    puts(adfGetVersionNumber());
    return 0;
}
]=])
file(WRITE "${_source}/CMakeLists.txt" [=[
cmake_minimum_required(VERSION 3.22)
set(CMAKE_SYSTEM_NAME Generic)
set(CMAKE_TRY_COMPILE_TARGET_TYPE STATIC_LIBRARY)
project(AdfProbe C)
list(INSERT CMAKE_MODULE_PATH 0 "${ENGINE}/tests/external-cmake/cmake")
set(AROS_TARGET_CPU x86_64)
set(AROS_TARGET_PLATFORM pc)
set(AROS_PORTS_SOURCE_DIR "${ENGINE_BUILD}/portssources")
include("${ENGINE}/AROS.cmake")
set(AROS_PORTS_DIR "${ENGINE_BUILD}/Ports")
set(AROS_SDK_INCLUDE_DIR "${SDK}/include")
set(AROS_GENINC_DIR "${CMAKE_BINARY_DIR}/geninc")
file(MAKE_DIRECTORY "${AROS_GENINC_DIR}")
add_custom_target(host-adflib-fetch)
set_property(TARGET host-adflib-fetch PROPERTY AROS_FETCH_DESTINATION "${AROS_PORTS_DIR}/host/adflib")
set_property(TARGET host-adflib-fetch PROPERTY AROS_FETCH_COMPLETION_STAMP "${ENGINE_BUILD}/portssources/adflib/v0.10.7.tar.gz")
]=])
# Exercise the exact pair emitted by the transpiler, without copying a second
# list of flags, products or header names into the fixture.
file(READ "${_generated}" _graph)
foreach(_owner IN ITEMS host-adflib linklib-adflib)
    string(REGEX MATCHALL "aros_build_external_cmake[(][^()]*MMAKE_ID ${_owner}\n[^()]*[)]" _blocks "${_graph}")
    list(LENGTH _blocks _count)
    if(NOT _count EQUAL 1)
        message(FATAL_ERROR "Expected one generated ${_owner} declaration")
    endif()
    file(APPEND "${_source}/CMakeLists.txt" "${_blocks}\n")
endforeach()
file(APPEND "${_source}/CMakeLists.txt" [=[
add_library(adflib-target-api-probe OBJECT probe.c)
target_compile_options(adflib-target-api-probe PRIVATE "-I${SDK}/include/aros/posixc" "-I${SDK}/include/aros/stdc" "-I${SDK}/include")
target_link_libraries(adflib-target-api-probe PRIVATE linklib-adflib-external-adf)
]=])

set(_configure_args
    -S "${_source}"
    -B "${_build}"
    -G Ninja
    "-DENGINE=${AROS_TEST_ENGINE_DIR}"
    "-DENGINE_BUILD=${_engine_build}"
    "-DAROS_SOURCE_DIR=${AROS_TEST_TREE}"
    "-DSDK=${_sdk}"
    "-DCMAKE_C_COMPILER=${_cross_cc}"
    "-DCMAKE_AR=${_cross_ar}"
    "-DCMAKE_RANLIB=${_cross_ranlib}"
    "-DCMAKE_C_FLAGS=--target=x86_64-unknown-aros --sysroot=${_sdk} -mcmodel=large -mno-red-zone")

execute_process(
    COMMAND "${CMAKE_COMMAND}" ${_configure_args}
    RESULT_VARIABLE _configure_result
    OUTPUT_VARIABLE _configure_stdout
    ERROR_VARIABLE _configure_stderr)
if(NOT _configure_result EQUAL 0)
    message(FATAL_ERROR
        "ADFlib engine integration configure failed (${_configure_result})\n"
        "${_configure_stdout}${_configure_stderr}")
endif()

function(_build target expected_build_marker)
    execute_process(
        COMMAND "${CMAKE_COMMAND}" --build "${_build}" --target "${target}"
            --parallel 4
        RESULT_VARIABLE _result
        OUTPUT_VARIABLE _stdout
        ERROR_VARIABLE _stderr)
    set(_log "${_stdout}${_stderr}")
    if(NOT _result EQUAL 0)
        message(FATAL_ERROR
            "ADFlib engine integration build ${target} failed (${_result})\n${_log}")
    endif()
    if(NOT "${expected_build_marker}" STREQUAL "")
        string(FIND "${_log}" "${expected_build_marker}" _marker_found)
        if(_marker_found LESS 0)
            message(FATAL_ERROR
                "ADFlib engine integration build ${target} did not run its real producer:\n${_log}")
        endif()
    elseif(_log MATCHES "Building external CMake target")
        message(FATAL_ERROR
            "ADFlib engine integration build ${target} was expected to be a no-op:\n${_log}")
    endif()
    set(_build_log "${_log}" PARENT_SCOPE)
endfunction()

# The archive format records member timestamps, so rebuilding can change the
# container digest while preserving every compiled object. Compare extracted
# member names and bytes for repair checks instead of treating metadata as code.
function(_archive_content_digest archive label output)
    set(_extract "${_root}/archive-${label}")
    file(REMOVE_RECURSE "${_extract}")
    file(MAKE_DIRECTORY "${_extract}")
    execute_process(
        COMMAND "${_cross_ar}" x "${archive}"
        WORKING_DIRECTORY "${_extract}"
        RESULT_VARIABLE _result
        OUTPUT_VARIABLE _stdout
        ERROR_VARIABLE _stderr)
    if(NOT _result EQUAL 0)
        message(FATAL_ERROR
            "could not inspect ADFlib archive ${archive} (${_result})\n${_stdout}${_stderr}")
    endif()
    file(GLOB _members LIST_DIRECTORIES FALSE "${_extract}/*")
    list(SORT _members)
    if(NOT _members)
        message(FATAL_ERROR "ADFlib archive has no object members: ${archive}")
    endif()
    set(_manifest "")
    foreach(_member IN LISTS _members)
        file(SHA256 "${_member}" _digest)
        get_filename_component(_name "${_member}" NAME)
        string(APPEND _manifest "${_name} ${_digest}\n")
    endforeach()
    string(SHA256 _content_digest "${_manifest}")
    set(${output} "${_content_digest}" PARENT_SCOPE)
endfunction()

set(_host_private "${_build}/gen/external-cmake/host-adflib/src/libadf.a")
set(_host_archive "${_build}/hosttools/lib/libadf.a")
set(_target_private "${_build}/gen/external-cmake/linklib-adflib/src/libadf.a")
set(_target_archive "${_build}/SYS/Developer/lib/libadf.a")
set(_host_header "${_build}/hosttools/include/adf/adflib.h")
set(_target_header "${_build}/SYS/Developer/include/adf/adflib.h")

_build(host-adflib "Building external CMake target host-adflib")
foreach(_product IN ITEMS "${_host_private}" "${_host_archive}" "${_host_header}")
    if(NOT EXISTS "${_product}" OR IS_DIRECTORY "${_product}")
        message(FATAL_ERROR "ADFlib host build omitted ${_product}")
    endif()
    file(SIZE "${_product}" _size)
    if(_size EQUAL 0)
        message(FATAL_ERROR "ADFlib host build created an empty product: ${_product}")
    endif()
endforeach()
file(SHA256 "${_host_private}" _host_private_digest)
file(SHA256 "${_host_archive}" _host_digest)
if(NOT _host_private_digest STREQUAL _host_digest)
    message(FATAL_ERROR "installed host ADFlib differs from its private CMake product")
endif()
_archive_content_digest("${_host_archive}" host-before-repair _host_content_digest)

_build(host-adflib "")
if(NOT _build_log MATCHES "no work to do")
    message(FATAL_ERROR "unchanged host ADFlib build was not a no-op:\n${_build_log}")
endif()
file(REMOVE "${_host_archive}")
_build(host-adflib "Building external CMake target host-adflib")
if(NOT EXISTS "${_host_archive}")
    message(FATAL_ERROR "host ADFlib install product was not repaired")
endif()
_archive_content_digest("${_host_private}" host-private-after-repair
    _host_private_repaired_content_digest)
_archive_content_digest("${_host_archive}" host-after-repair
    _host_repaired_content_digest)
if(NOT _host_repaired_content_digest STREQUAL _host_content_digest OR
   NOT _host_private_repaired_content_digest STREQUAL _host_content_digest)
    message(FATAL_ERROR "host ADFlib repair changed or mismatched compiled archive members")
endif()

_build(adflib-target-api-probe
    "Building external CMake target linklib-adflib")
foreach(_product IN ITEMS
        "${_target_private}" "${_target_archive}" "${_target_header}")
    if(NOT EXISTS "${_product}" OR IS_DIRECTORY "${_product}")
        message(FATAL_ERROR "ADFlib AROS target build omitted ${_product}")
    endif()
    file(SIZE "${_product}" _size)
    if(_size EQUAL 0)
        message(FATAL_ERROR "ADFlib AROS target build created an empty product: ${_product}")
    endif()
endforeach()
file(SHA256 "${_target_private}" _target_private_digest)
file(SHA256 "${_target_archive}" _target_digest)
if(NOT _target_private_digest STREQUAL _target_digest)
    message(FATAL_ERROR "installed target ADFlib differs from its private CMake product")
endif()
_archive_content_digest("${_target_archive}" target-before-repair
    _target_content_digest)

_build(adflib-target-api-probe "")
if(_build_log MATCHES "Building external CMake target|Building C object")
    message(FATAL_ERROR
        "unchanged target ADFlib build rebuilt a product or consumer:\n${_build_log}")
endif()
file(REMOVE "${_target_archive}")
_build(adflib-target-api-probe
    "Building external CMake target linklib-adflib")
if(NOT EXISTS "${_target_archive}")
    message(FATAL_ERROR "target ADFlib install product was not repaired")
endif()
_archive_content_digest("${_target_private}" target-private-after-repair
    _target_private_repaired_content_digest)
_archive_content_digest("${_target_archive}" target-after-repair
    _target_repaired_content_digest)
if(NOT _target_repaired_content_digest STREQUAL _target_content_digest OR
   NOT _target_private_repaired_content_digest STREQUAL _target_content_digest)
    message(FATAL_ERROR "target ADFlib repair changed or mismatched compiled archive members")
endif()

# The host output must link and run. The target probe compiles through the
# engine-created interface, then LLD must resolve its ADFlib API reference from
# the real AROS archive while retaining ELF x86-64 output.
execute_process(
    COMMAND "${_host_cc}" "-I${_build}/hosttools/include"
        "${_probe_source}" "${_host_archive}" -o "${_build}/host-api-probe"
    RESULT_VARIABLE _host_link_result
    OUTPUT_VARIABLE _host_link_stdout
    ERROR_VARIABLE _host_link_stderr)
if(NOT _host_link_result EQUAL 0)
    message(FATAL_ERROR
        "real host ADFlib API link failed (${_host_link_result})\n"
        "${_host_link_stdout}${_host_link_stderr}")
endif()
execute_process(
    COMMAND "${_build}/host-api-probe"
    RESULT_VARIABLE _host_run_result
    OUTPUT_VARIABLE _host_run_stdout
    ERROR_VARIABLE _host_run_stderr)
string(STRIP "${_host_run_stdout}" _host_version)
if(NOT _host_run_result EQUAL 0 OR NOT _host_version STREQUAL "0.10.7")
    message(FATAL_ERROR
        "real host ADFlib API probe returned '${_host_version}' (${_host_run_result})\n"
        "${_host_run_stderr}")
endif()

file(GLOB_RECURSE _target_probe_objects LIST_DIRECTORIES FALSE
    "${_build}/CMakeFiles/adflib-target-api-probe.dir/*.o"
    "${_build}/CMakeFiles/adflib-target-api-probe.dir/*.obj")
list(LENGTH _target_probe_objects _target_probe_object_count)
if(NOT _target_probe_object_count EQUAL 1)
    message(FATAL_ERROR
        "target ADFlib API probe produced ${_target_probe_object_count} object files")
endif()
list(GET _target_probe_objects 0 _target_probe_object)
execute_process(
    COMMAND "${_cross_nm}" --undefined-only "${_target_probe_object}"
    RESULT_VARIABLE _target_undefined_result
    OUTPUT_VARIABLE _target_undefined
    ERROR_VARIABLE _target_undefined_stderr)
if(NOT _target_undefined_result EQUAL 0 OR
   NOT _target_undefined MATCHES "adfGetVersionNumber")
    message(FATAL_ERROR
        "target ADFlib probe did not reference the public API symbol:\n"
        "${_target_undefined}${_target_undefined_stderr}")
endif()
set(_target_linked "${_build}/target-api-linked.o")
execute_process(
    COMMAND "${_cross_ld}" -r -o "${_target_linked}"
        "${_target_probe_object}" "${_target_archive}"
    RESULT_VARIABLE _target_link_result
    OUTPUT_VARIABLE _target_link_stdout
    ERROR_VARIABLE _target_link_stderr)
if(NOT _target_link_result EQUAL 0)
    message(FATAL_ERROR
        "real AROS target ADFlib API link failed (${_target_link_result})\n"
        "${_target_link_stdout}${_target_link_stderr}")
endif()
execute_process(
    COMMAND "${_cross_nm}" --defined-only "${_target_linked}"
    RESULT_VARIABLE _target_defined_result
    OUTPUT_VARIABLE _target_defined
    ERROR_VARIABLE _target_defined_stderr)
if(NOT _target_defined_result EQUAL 0 OR
   NOT _target_defined MATCHES "[ \t]T adfGetVersionNumber")
    message(FATAL_ERROR
        "target ADFlib link did not resolve its API symbol from the archive:\n"
        "${_target_defined}${_target_defined_stderr}")
endif()
execute_process(
    COMMAND "${_cross_readobj}" --file-headers "${_target_archive}"
    RESULT_VARIABLE _target_format_result
    OUTPUT_VARIABLE _target_format
    ERROR_VARIABLE _target_format_stderr)
if(NOT _target_format_result EQUAL 0 OR
   NOT _target_format MATCHES "Format: elf64-x86-64" OR
   NOT _target_format MATCHES "EM_X86_64")
    message(FATAL_ERROR
        "ADFlib target archive is not ELF x86-64:\n"
        "${_target_format}${_target_format_stderr}")
endif()

execute_process(
    COMMAND "${CMAKE_COMMAND}" ${_configure_args}
    RESULT_VARIABLE _reconfigure_result
    OUTPUT_VARIABLE _reconfigure_stdout
    ERROR_VARIABLE _reconfigure_stderr)
if(NOT _reconfigure_result EQUAL 0)
    message(FATAL_ERROR
        "ADFlib engine integration reconfigure failed (${_reconfigure_result})\n"
        "${_reconfigure_stdout}${_reconfigure_stderr}")
endif()
_build(host-adflib "")
if(NOT _build_log MATCHES "no work to do")
    message(FATAL_ERROR "host ADFlib rebuilt after no-op reconfigure:\n${_build_log}")
endif()
_build(adflib-target-api-probe "")
if(_build_log MATCHES "Building external CMake target|Building C object")
    message(FATAL_ERROR
        "target ADFlib rebuilt after no-op reconfigure:\n${_build_log}")
endif()

_hash_source_tree("${_upstream}" _source_after)
if(NOT _source_before STREQUAL _source_after)
    message(FATAL_ERROR "ADFlib ExternalCMake integration modified fetched source")
endif()

file(REMOVE_RECURSE "${_root}")
message(STATUS
    "ADFlib real host and AROS target engine integration test passed")
