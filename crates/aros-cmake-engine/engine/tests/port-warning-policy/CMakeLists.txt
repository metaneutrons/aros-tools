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
set_property(TARGET fixture-fetch PROPERTY AROS_FETCH_DESTINATION "${_port}")
set_property(TARGET fixture-fetch PROPERTY AROS_FETCH_COMPLETION_STAMP "${_stamp}")

# A Python generator turns fetched Port code into a C source under the build
# tree, outside AROS_PORTS_DIR. Its output is Port code as well.
set(_generator_root "${_port}/package")
file(MAKE_DIRECTORY "${_generator_root}")
file(WRITE "${_generator_root}/generator.py"
    "import sys\nsys.stdout.write('int port_generated(void) "
    "{ int value = 1; value = value; return value; }\\n')\n")
set(_gen_root "${CMAKE_BINARY_DIR}/gen/fixture")
aros_generate_python_outputs(
    OWNER fixture-generate
    SOURCE_ROOT "${_generator_root}"
    BUILD_ROOT "${_gen_root}"
    FETCH_TARGET fixture-fetch
    JOB
        SCRIPT generator.py
        OUTPUT generated/port_generated.c)

# An AROS-owned source generated next to it, without a Port generator, stays
# strict. The generated-strict probe makes it warn.
if(STRICT_PROBE STREQUAL "GENERATED")
    set(_aros_generated_body
        "int aros_generated(void) { int value = 1; value = value; return value; }")
else()
    set(_aros_generated_body "int aros_generated(void) { return 1; }")
endif()
set(_aros_template "${CMAKE_BINARY_DIR}/aros_generated.c.in")
file(WRITE "${_aros_template}" "${_aros_generated_body}\n")
set(_aros_generated "${_gen_root}/generated/aros_generated.c")
add_custom_command(OUTPUT "${_aros_generated}"
    COMMAND "${CMAKE_COMMAND}" -E copy "${_aros_template}" "${_aros_generated}"
    DEPENDS "${_aros_template}"
    VERBATIM)

aros_resolve_sources(_port_sources "${_port}" LANGUAGE C
    SOURCES present fetched)
if(STRICT_PROBE STREQUAL "SOURCE")
    set(_aros_source "${CMAKE_CURRENT_LIST_DIR}/aros_warning.c")
else()
    set(_aros_source "${CMAKE_CURRENT_LIST_DIR}/aros_clean.c")
endif()
add_library(mixed STATIC "${_aros_source}" ${_port_sources}
    "${_gen_root}/generated/port_generated.c" "${_aros_generated}")
target_compile_options(mixed PRIVATE -Wall -Wself-assign)
add_dependencies(mixed fixture-fetch)

_aros_relax_port_warning_policy()
