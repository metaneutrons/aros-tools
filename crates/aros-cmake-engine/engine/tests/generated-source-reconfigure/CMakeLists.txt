cmake_minimum_required(VERSION 3.22)
project(GeneratedSourceReconfigureFixture LANGUAGES C ASM)
list(INSERT CMAKE_MODULE_PATH 0
    "${CMAKE_CURRENT_LIST_DIR}/../arch-quote-includes/cmake")
set(AROS_TARGET_CPU x86_64)
set(AROS_TARGET_PLATFORM pc)
set(AROS_SOURCE_DIR "${CMAKE_BINARY_DIR}/source")
file(MAKE_DIRECTORY "${AROS_SOURCE_DIR}/compiler/startup")
foreach(_name IN ITEMS startup detach)
    file(WRITE "${AROS_SOURCE_DIR}/compiler/startup/${_name}.c" "int unused_${_name};\n")
endforeach()
include("${CMAKE_CURRENT_LIST_DIR}/../../AROS.cmake")
set(_generated "${CMAKE_BINARY_DIR}/gen/generated.c")
add_custom_command(OUTPUT "${_generated}"
    COMMAND "${CMAKE_COMMAND}" -E make_directory "${CMAKE_BINARY_DIR}/gen"
    COMMAND "${CMAKE_COMMAND}" -E copy "${INPUT}" "${_generated}"
    DEPENDS "${INPUT}")
add_library(consumer OBJECT "${ORDINARY}" "${_generated}")
_aros_attach_source_header_dependencies()
get_property(_inputs DIRECTORY PROPERTY CMAKE_CONFIGURE_DEPENDS)
file(WRITE "${CMAKE_BINARY_DIR}/inputs" "${_inputs}")
