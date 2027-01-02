cmake_minimum_required(VERSION 3.22)
project(CoreLink C)

set(AROS_TARGET_CPU aarch64)
set(AROS_TOOLCHAIN llvm)
# The stand-ins write their arguments where the linker writes its output.
file(WRITE "${CMAKE_BINARY_DIR}/ld" [=[#!/bin/sh
args="$*"
while [ "$1" != -o ]; do [ "$1" = -Map ] && : > "$2"; shift; done
echo "$args" > "$2"
]=])
file(WRITE "${CMAKE_BINARY_DIR}/strip" [=[#!/bin/sh
args="$*"
while [ $# -gt 1 ]; do shift; done
echo "stripped $args" >> "$1"
]=])
file(CHMOD "${CMAKE_BINARY_DIR}/ld" "${CMAKE_BINARY_DIR}/strip"
    PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE)
set(AROS_LLD_BIN "${CMAKE_BINARY_DIR}/ld")
set(AROS_CORE_STRIP "${CMAKE_BINARY_DIR}/strip")
file(WRITE "${CMAKE_BINARY_DIR}/board.lds" "SECTIONS {}\n")
file(WRITE "${CMAKE_BINARY_DIR}/empty.c" "int aros_core_link_fixture;\n")

include("${CMAKE_CURRENT_LIST_DIR}/../../DefaultLinkSet.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/../../CoreLink.cmake")
function(aros_package_arch_matches out_var arch)
    set(${out_var} FALSE PARENT_SCOPE)
    if(arch STREQUAL "aarch64-native")
        set(${out_var} TRUE PARENT_SCOPE)
    endif()
endfunction()

foreach(_library IN ITEMS autoinit libinit)
    add_library("linklibs-${_library}" STATIC "${CMAKE_BINARY_DIR}/empty.c")
    set_target_properties("linklibs-${_library}" PROPERTIES OUTPUT_NAME "${_library}"
        PREFIX lib SUFFIX .a)
endforeach()

# Modules whose kernel object was already asked for.
foreach(_module IN ITEMS kernel-kernel kernel-exec)
    if(CORE_CASE STREQUAL "not-reusable" AND _module STREQUAL "kernel-exec")
        continue()
    endif()
    set(_object "${CMAKE_BINARY_DIR}/gen/kobj/${_module}.o")
    add_custom_command(OUTPUT "${_object}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${CMAKE_BINARY_DIR}/gen/kobj"
        COMMAND "${CMAKE_COMMAND}" -E touch "${_object}" VERBATIM)
    add_custom_target("${_module}-kickstart-object" DEPENDS "${_object}")
    add_custom_target("${_module}-objects")
    set_property(GLOBAL PROPERTY "AROS_KICKSTART_OBJECTS_${_module}" "${_module}-objects")
endforeach()

if(CORE_CASE MATCHES "^external")
    set(AROS_RPI_CORE_KOBJ_DIR kobjs)
    set(_machine "\\267")
    if(CORE_CASE STREQUAL "external-machine")
        set(_machine "\\076")
    endif()
    file(MAKE_DIRECTORY "${CMAKE_BINARY_DIR}/kobjs")
    foreach(_name IN ITEMS kernel_resource exec_library)
        execute_process(COMMAND sh -c
            "printf '\\177ELF\\002\\001\\001\\000\\000\\000\\000\\000\\000\\000\\000\\000\\001\\000${_machine}\\000' > kobjs/${_name}.o"
            WORKING_DIRECTORY "${CMAKE_BINARY_DIR}" COMMAND_ERROR_IS_FATAL ANY)
    endforeach()
    if(CORE_CASE STREQUAL "external-missing")
        file(REMOVE "${CMAKE_BINARY_DIR}/kobjs/exec_library.o")
    endif()
endif()

set(_arch aarch64-native)
set(_libraries autoinit libinit)
set(_options OPTIONS --emit-relocs)
set(_incomplete "")
if(CORE_CASE STREQUAL "contract")
    set(AROS_NATIVE_BUILD_CONTRACT_VALIDATED TRUE)
elseif(CORE_CASE STREQUAL "other-arch")
    set(_arch arm-native)
elseif(CORE_CASE MATCHES "^arm")
    # This recipe asks for no relocations, the GNU linker writes them anyway.
    set(AROS_TARGET_CPU arm)
    set(_options "")
    if(CORE_CASE STREQUAL "arm-gnu")
        set(AROS_TOOLCHAIN gnu)
        set(AROS_LINKER_BIN "${CMAKE_BINARY_DIR}/ld")
        set(CMAKE_STRIP "${CMAKE_BINARY_DIR}/strip")
    endif()
elseif(CORE_CASE STREQUAL "no-archive")
    list(APPEND _libraries unknown)
elseif(CORE_CASE STREQUAL "incomplete")
    set(_incomplete INCOMPLETE)
endif()
add_custom_target(kernel-board)
aros_link_core(NAME kernel-board OUTPUT "${CMAKE_BINARY_DIR}/gen/boot/core.elf"
    ARCH "${_arch}" RECIPE_DIRECTORY "arch/${_arch}/kernel" ${_incomplete}
    SCRIPT "${CMAKE_BINARY_DIR}/board.lds" ${_options} STRIP --strip-debug
    USELIBS ${_libraries}
    MODULES kernel-kernel kernel-exec MEMBER_NAMES kernel.resource exec.library)
aros_recipe_text(OUTPUT config.txt ARCH aarch64-native LINES "first=1" "[pi5]")
aros_recipe_text(OUTPUT config.txt ARCH arm-native LINES "first=0")

aros_get_core_link(_core)
aros_get_recipe_text(_text config.txt)
string(STRIP "${_text}" _text)
string(REPLACE "\n" ";" _text "${_text}")
if(_core_PROBLEM)
    message(STATUS "core: none (${_core_PROBLEM})")
else()
    message(STATUS "core: ${_core_TARGET}; text: ${_text}")
endif()
