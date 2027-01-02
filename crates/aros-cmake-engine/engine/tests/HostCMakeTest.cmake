cmake_minimum_required(VERSION 3.22)
include("${CMAKE_CURRENT_LIST_DIR}/EngineTestTree.cmake")

# A fetched project is built for the build machine and installed below the
# build tree, where a recipe can run its program.
if(DEFINED ENV{TMPDIR} AND NOT "$ENV{TMPDIR}" STREQUAL "")
    set(_temp_root "$ENV{TMPDIR}")
else()
    set(_temp_root "/tmp")
endif()
string(RANDOM LENGTH 16 ALPHABET 0123456789abcdef _suffix)
set(_root "${_temp_root}/aros host cmake ${_suffix}")
set(_source "${_root}/source")
get_filename_component(_engine "${CMAKE_CURRENT_LIST_DIR}/.." ABSOLUTE)
file(WRITE "${_source}/port/tool-1/main.cpp" [=[
#include <iostream>
int main() { std::cout << LEVEL << std::endl; }
]=])
file(WRITE "${_source}/port/tool-1/CMakeLists.txt" [=[
cmake_minimum_required(VERSION 3.22)
project(Tool CXX)
add_executable(tool main.cpp)
target_compile_definitions(tool PRIVATE "LEVEL=${LEVEL}")
install(TARGETS tool RUNTIME DESTINATION bin)
]=])
file(WRITE "${_source}/CMakeLists.txt" [=[
cmake_minimum_required(VERSION 3.22)
project(HostCMakeFixture NONE)
include("${ENGINE}/NestedJobs.cmake")
include("${ENGINE}/HostCMake.cmake")
set(_stamp "${CMAKE_BINARY_DIR}/ready.stamp")
file(TOUCH "${_stamp}")
add_custom_target(fetch DEPENDS "${_stamp}")
set_target_properties(fetch PROPERTIES
    AROS_FETCH_DESTINATION "${CMAKE_SOURCE_DIR}/port"
    AROS_FETCH_COMPLETION_STAMP "${_stamp}")
aros_build_host_cmake(
    MMAKE_ID host-tool
    SOURCE_DIR "${CMAKE_SOURCE_DIR}/${TOOL_SOURCE}"
    BINARY_DIR "${CMAKE_BINARY_DIR}/${TOOL_BINARY}"
    INSTALL_PREFIX "${CMAKE_BINARY_DIR}/hosttools"
    FETCH_TARGET fetch
    PROVIDER_TARGET host-tool-external
    OPTIONS "-DLEVEL=7" "-DCMAKE_BUILD_TYPE=Release")
add_custom_target(use
    COMMAND "${CMAKE_BINARY_DIR}/hosttools/bin/tool" > "${CMAKE_BINARY_DIR}/level.txt")
add_dependencies(use host-tool-external)
]=])

function(_run label expected)
    execute_process(COMMAND ${ARGN}
        RESULT_VARIABLE _result OUTPUT_VARIABLE _out ERROR_VARIABLE _err)
    string(REGEX REPLACE "[ \t\r\n]+" " " _log "${_out}${_err}")
    if((expected STREQUAL "" AND NOT _result EQUAL 0) OR
       (NOT expected STREQUAL "" AND
        (_result EQUAL 0 OR NOT _log MATCHES "${expected}")))
        message(FATAL_ERROR "${label}: unexpected result ${_result}\n${_out}\n${_err}")
    endif()
endfunction()

set(_configure "${CMAKE_COMMAND}" -S "${_source}" -G Ninja "-DENGINE=${_engine}")
set(_place -DTOOL_SOURCE=port/tool-1 -DTOOL_BINARY=gen/external-cmake/tool)
_run(configure "" ${_configure} -B "${_root}/build" ${_place})
_run(build "" "${CMAKE_COMMAND}" --build "${_root}/build" --target use)
file(READ "${_root}/build/level.txt" _level)
if(NOT _level STREQUAL "7\n")
    message(FATAL_ERROR "the host program printed '${_level}'")
endif()
_run(foreign "source is outside fetch destination" ${_configure} -B "${_root}/foreign"
    -DTOOL_SOURCE=other -DTOOL_BINARY=gen/external-cmake/tool)
_run(shared "must be a private child" ${_configure} -B "${_root}/shared"
    -DTOOL_SOURCE=port/tool-1 -DTOOL_BINARY=gen)
file(REMOVE_RECURSE "${_root}")
message(STATUS "host CMake project test passed")
