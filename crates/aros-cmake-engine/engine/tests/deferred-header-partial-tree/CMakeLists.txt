cmake_minimum_required(VERSION 3.22)
project(DeferredHeaderPartialTree LANGUAGES C)

# The fixture tests fetched header ordering, not SDK bootstrap.
list(INSERT CMAKE_MODULE_PATH 0
    "${CMAKE_CURRENT_LIST_DIR}/../source-resolution/cmake")
set(AROS_TARGET_CPU x86_64)
set(AROS_TARGET_PLATFORM pc)
set(AROS_PORTS_DIR "${CMAKE_BINARY_DIR}/Ports")
include("${CMAKE_CURRENT_LIST_DIR}/../../AROS.cmake")

set(_port "${AROS_PORTS_DIR}/fixture")
set(_stamp "${CMAKE_BINARY_DIR}/fixture-fetch.stamp")
file(MAKE_DIRECTORY "${_port}")
if(NOT EXISTS "${_stamp}")
    # An interrupted fetch left a misleading source directory and stale file.
    file(WRITE "${_port}/zlib.h" "#error stale unfetched header\n")
endif()
add_custom_command(OUTPUT "${_stamp}"
    COMMAND "${CMAKE_COMMAND}" -E copy
        "${CMAKE_CURRENT_LIST_DIR}/zlib.h" "${_port}/zlib.h"
    COMMAND "${CMAKE_COMMAND}" -E copy
        "${CMAKE_CURRENT_LIST_DIR}/zlib.h" "${_port}/optional-present.h"
    COMMAND "${CMAKE_COMMAND}" -E touch "${_stamp}"
    DEPENDS "${CMAKE_CURRENT_LIST_DIR}/zlib.h"
    VERBATIM)
add_custom_target(fixture-fetch DEPENDS "${_stamp}")
set_property(TARGET fixture-fetch PROPERTY AROS_FETCH_DESTINATION "${_port}")
set_property(TARGET fixture-fetch PROPERTY AROS_FETCH_COMPLETION_STAMP "${_stamp}")
set_property(GLOBAL APPEND PROPERTY AROS_FETCH_TARGETS fixture-fetch)

if(AMBIGUOUS_FETCH_OWNER)
    add_custom_target(fixture-fetch-duplicate)
    set_property(TARGET fixture-fetch-duplicate PROPERTY AROS_FETCH_DESTINATION "${_port}/")
    set_property(GLOBAL APPEND PROPERTY AROS_FETCH_TARGETS fixture-fetch-duplicate)
endif()

# One required header comes from an independent generator in the fetch tree.
# The consumer must pull in the file rule even when the fetch is already warm.
add_custom_command(OUTPUT "${_port}/generated.h"
    COMMAND "${CMAKE_COMMAND}" -E copy "${_port}/zlib.h" "${_port}/generated.h"
    DEPENDS "${_stamp}" VERBATIM)
aros_copy_includes(
    NAME fixture-headers DEST "." SOURCE "${_port}" PATTERNS "zlib.h" "generated.h"
    OPTIONAL_PATTERNS "optional-present.h" "optional-absent.h")
add_library(consumer STATIC "${CMAKE_CURRENT_LIST_DIR}/consumer.c")
target_include_directories(consumer PRIVATE "${AROS_SDK_INCLUDE_DIR}")
add_dependencies(consumer fixture-headers)

# A native consumer uses the same generated namespace without inheriting the
# cross compiler or allowing an SDK header to shadow the system C library.
find_program(AROS_HOST_CC NAMES cc clang REQUIRED NO_CMAKE_FIND_ROOT_PATH)
set(AROS_HOST_TOOL_DIR "${CMAKE_BINARY_DIR}/hosttools")
set(CMAKE_COMPILE_WARNING_AS_ERROR ON)
set(AROS_HOST_CFLAGS -O2 -w)
file(WRITE "${AROS_GENINC_DIR}/stdlib.h" "#error host libc shadowed by SDK\n")
aros_add_linklib(HOST_COMPILER TARGET sample MMAKE_ID native-archive
    DIRECTORY "${CMAKE_CURRENT_LIST_DIR}" SOURCES native_library
    INCLUDES "${AROS_GENINC_DIR}"
    COMPILE_OPTIONS "AROS_PROBE:C:-fnever-supported,-fomit-frame-pointer")
add_dependencies(native-archive fixture-headers)
aros_add_program(HOST_COMPILER TARGET sample-check MMAKE_ID native-program
    DIRECTORY "${CMAKE_CURRENT_LIST_DIR}" SOURCES native_main
    INSTALL_DIR "${AROS_HOST_TOOL_DIR}"
    USELIBS sample LIBS native-archive HOST_LINK_OPTIONS -lm)
