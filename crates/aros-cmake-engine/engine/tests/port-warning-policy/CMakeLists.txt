cmake_minimum_required(VERSION 3.22)
project(PortWarningPolicy LANGUAGES C)

# Warnings as errors cover AROS sources, not fetched Port sources.
list(INSERT CMAKE_MODULE_PATH 0
    "${CMAKE_CURRENT_LIST_DIR}/../source-resolution/cmake")
set(AROS_TARGET_CPU x86_64)
set(AROS_TARGET_PLATFORM pc)
set(AROS_PORTS_DIR "${CMAKE_BINARY_DIR}/Ports")
include("${CMAKE_CURRENT_LIST_DIR}/../../AROS.cmake")
set(CMAKE_COMPILE_WARNING_AS_ERROR ON)

# One Port source is present at configure time, the other is fetched later and
# reaches the compiler through an aros-port-sources proxy.
set(_port "${AROS_PORTS_DIR}/fixture")
file(MAKE_DIRECTORY "${_port}")
file(WRITE "${_port}/present.c"
    "int port_present(void) { int value = 1; value = value; return value; }\n")
set(_stamp "${CMAKE_BINARY_DIR}/fixture-fetch.stamp")
add_custom_command(OUTPUT "${_stamp}"
    COMMAND "${CMAKE_COMMAND}" -E copy
        "${CMAKE_CURRENT_LIST_DIR}/fetched.c" "${_port}/fetched.c"
    COMMAND "${CMAKE_COMMAND}" -E touch "${_stamp}"
    DEPENDS "${CMAKE_CURRENT_LIST_DIR}/fetched.c"
    VERBATIM)
add_custom_target(fixture-fetch DEPENDS "${_stamp}")

aros_resolve_sources(_port_sources "${_port}" LANGUAGE C
    SOURCES present fetched)
if(STRICT_PROBE)
    set(_aros_source "${CMAKE_CURRENT_LIST_DIR}/aros_warning.c")
else()
    set(_aros_source "${CMAKE_CURRENT_LIST_DIR}/aros_clean.c")
endif()
add_library(mixed STATIC "${_aros_source}" ${_port_sources})
target_compile_options(mixed PRIVATE -Wall -Wself-assign)
add_dependencies(mixed fixture-fetch)

_aros_relax_port_warning_policy()
