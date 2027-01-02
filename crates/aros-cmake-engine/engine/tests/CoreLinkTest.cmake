# A hand-written kernel link uses the kernel objects of this build. Without one
# of them there is no link at all: a loadable module in its place links but does
# not boot.
cmake_minimum_required(VERSION 3.22)

if(NOT DEFINED TEST_BINARY_DIR)
    string(RANDOM LENGTH 16 ALPHABET 0123456789abcdef _suffix)
    set(TEST_BINARY_DIR "/tmp/aros-core-link-${_suffix}")
endif()
set(_source "${CMAKE_CURRENT_LIST_DIR}/core-link")
find_program(_ninja NAMES ninja REQUIRED)

# _case(<name> <expected configure text> [BUILD <expected linker arguments>])
function(_case name expected)
    cmake_parse_arguments(ARG "" "BUILD" "" ${ARGN})
    set(_build "${TEST_BINARY_DIR}/${name}")
    execute_process(
        COMMAND "${CMAKE_COMMAND}" -S "${_source}" -B "${_build}" -G Ninja "-DCORE_CASE=${name}"
        RESULT_VARIABLE _result OUTPUT_VARIABLE _log ERROR_VARIABLE _log)
    if(NOT _result EQUAL 0)
        message(FATAL_ERROR "${name}: configure failed\n${_log}")
    endif()
    string(FIND "${_log}" "${expected}" _found)
    if(_found LESS 0)
        message(FATAL_ERROR "${name}: expected '${expected}'\n${_log}")
    endif()
    if(NOT ARG_BUILD)
        return()
    endif()
    execute_process(
        COMMAND "${CMAKE_COMMAND}" --build "${_build}" --target kernel-board
        RESULT_VARIABLE _result OUTPUT_VARIABLE _log ERROR_VARIABLE _log)
    if(NOT _result EQUAL 0)
        message(FATAL_ERROR "${name}: build failed\n${_log}")
    endif()
    file(READ "${_build}/gen/boot/core.debug.elf" _arguments)
    string(REPLACE "${_build}/" "" _arguments "${_arguments}")
    string(STRIP "${_arguments}" _arguments)
    if(NOT _arguments STREQUAL "${ARG_BUILD}")
        message(FATAL_ERROR "${name}: linked with\n  ${_arguments}\nnot\n  ${ARG_BUILD}")
    endif()
    file(READ "${_build}/gen/boot/core.elf" _stripped)
    if(NOT _stripped MATCHES "stripped --strip-debug")
        message(FATAL_ERROR "${name}: core.elf was not stripped")
    endif()
endfunction()

set(_tail "libautoinit.a liblibinit.a")
set(_head "--emit-relocs -Map gen/boot/core.map -T board.lds -o gen/boot/core.debug.elf")
_case(own "core: kernel-board-core; text: first=1;[pi5]"
    BUILD "${_head} gen/kobj/kernel-kernel.o gen/kobj/kernel-exec.o ${_tail}")
_case(arm "core: kernel-board-core"
    BUILD "${_head} gen/kobj/kernel-kernel.o gen/kobj/kernel-exec.o ${_tail}")
string(REPLACE "--emit-relocs " "" _gnu_head "${_head}")
_case(arm-gnu "core: kernel-board-core"
    BUILD "${_gnu_head} gen/kobj/kernel-kernel.o gen/kobj/kernel-exec.o ${_tail}")
_case(external "core: kernel-board-core"
    BUILD "${_head} kobjs/kernel_resource.o kobjs/exec_library.o ${_tail}")
_case(external-machine "not a relocatable aarch64 object")
_case(external-missing "missing kernel object")
_case(not-reusable "kernel-exec has no reusable objects for exec.library")
_case(incomplete "the recipe names a kernel object without a target")
_case(no-archive "no archive for -lunknown")
_case(other-arch "core: none (no recipe of this target links a kernel)")
_case(contract "core: none (no recipe of this target links a kernel)")
message(STATUS "hand-written kernel links verified")
