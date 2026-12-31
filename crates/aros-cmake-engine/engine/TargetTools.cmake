include_guard(GLOBAL)
include("${CMAKE_CURRENT_LIST_DIR}/LlvmTargetOptions.cmake")

# What a generated compiler or linker wrapper has to know about the compiler
# family. Everything else in such a wrapper is the same for GNU and LLVM.

# The switches that make the C compiler generate code for the target CPU.
function(aros_target_isa_flags output)
    if(AROS_TOOLCHAIN STREQUAL "gnu")
        # The compiler name selects the target, GNU has no --target.
        set(_flags ${AROS_GNU_TARGET_COMPILE_OPTIONS})
    else()
        set(_triple "${AROS_TARGET_TRIPLE}")
        if(NOT AROS_CROSS_TOOLCHAIN_ROOT)
            if(AROS_TARGET_CPU STREQUAL "arm")
                set(_triple "arm-none-eabi")
            else()
                set(_triple "${AROS_TARGET_CPU}-unknown-elf")
            endif()
        endif()
        set(_flags "--target=${_triple}")
        aros_llvm_target_options(_options "${AROS_TARGET_CPU}")
        list(APPEND _flags ${_options})
    endif()
    set(${output} "${_flags}" PARENT_SCOPE)
endfunction()

# The switches for the 32-bit companion CPU of the PC, which are ISA_X86_FLAGS
# in configure.in. The GNU compiler has both word sizes in one driver. It keeps
# the 64-bit code model of the target switches unless that is replaced as well.
function(aros_target_32bit_isa_flags output)
    if(AROS_TOOLCHAIN STREQUAL "gnu")
        set(_flags -m32 -march=i486 -mcmodel=32)
    else()
        # The single-argument form: `-target <triple>` as two list items is split
        # by CMake and clang then reads the triple as a file name.
        # The code model of the 64-bit switches is unused then, see
        # aros_llvm_target_flags. That must not fail a build with -Werror.
        set(_flags "--target=i386-unknown-aros" -Wno-unused-command-line-argument)
    endif()
    set(${output} "${_flags}" PARENT_SCOPE)
endfunction()

# The linker of the selected family.
function(aros_target_linker output)
    if(AROS_TOOLCHAIN STREQUAL "gnu")
        set(_linker "${AROS_LINKER_BIN}")
    else()
        set(_linker "${AROS_LLD_BIN}")
    endif()
    set(${output} "${_linker}" PARENT_SCOPE)
endfunction()

# The options that LDFLAGS of config/make.cfg.in gives every link of the CPU. On
# aarch64 the first of several definitions wins. The SD card driver of the
# Raspberry Pi relies on it.
function(aros_target_link_options output)
    set(_options "")
    if(AROS_TARGET_CPU STREQUAL "aarch64")
        set(_options --allow-multiple-definition)
    endif()
    set(${output} "${_options}" PARENT_SCOPE)
endfunction()

# The command that links an AROS program, up to its inputs. UNDEFINED is error
# or ignore. aros-collect takes the linker as an argument. The collector of a
# GNU toolchain knows its own, and tells the two cases apart by the link mode:
# a final link checks the symbols, -Ur does not. A third argument names the
# file aros-collect lists the symbol sets in. The GNU collector has no such list.
function(aros_target_link_command output undefined)
    if(NOT undefined MATCHES "^(error|ignore)$")
        message(FATAL_ERROR "aros_target_link_command: unknown mode '${undefined}'")
    endif()
    set(_command "${AROS_COLLECT_BIN}")
    if(NOT AROS_TOOLCHAIN STREQUAL "gnu")
        aros_target_linker(_linker)
        list(APPEND _command --ld "${_linker}")
        if(ARGC GREATER 2)
            list(APPEND _command --report "${ARGV2}")
        endif()
        if(undefined STREQUAL "error")
            list(APPEND _command --undefined-symbols error)
        endif()
        list(APPEND _command -- -r)
    elseif(undefined STREQUAL "ignore")
        list(APPEND _command -Ur)
    endif()
    aros_target_link_options(_options)
    list(APPEND _command ${_options})
    set(${output} "${_command}" PARENT_SCOPE)
endfunction()

# A binary utility that reads and writes the objects of the target. TOOL is nm,
# objcopy or strip. A GNU toolchain brings its own, which CMake already knows.
# LLVM tools are searched in the toolchain first, then in the usual places.
macro(aros_find_target_tool variable tool)
    string(TOUPPER "${tool}" _aros_tool_role)
    if(AROS_TOOLCHAIN STREQUAL "gnu")
        set(${variable} "${CMAKE_${_aros_tool_role}}")
    else()
        get_filename_component(_aros_tool_cc_dir "${CMAKE_C_COMPILER}" DIRECTORY)
        find_program(${variable} NAMES llvm-${tool} ${ARGN}
            HINTS "${AROS_CROSS_TOOLCHAIN_ROOT}/bin" "${_aros_tool_cc_dir}"
                  "$ENV{HOME}/.aros/toolchain/bin"
                  "/opt/homebrew/opt/llvm/bin" "/usr/local/opt/llvm/bin")
    endif()
endmacro()

# The command that links a program without any AROS part, such as the PC
# bootstrap. OPTIONS are written for the compiler driver. Clang takes them as
# they are. The driver of a GNU AROS toolchain always calls the collector, which
# accepts only the word size of the toolchain, so its linker is called directly.
function(aros_standalone_link_command output)
    if(NOT AROS_TOOLCHAIN STREQUAL "gnu")
        aros_target_linker(_linker)
        set(${output} "${CMAKE_C_COMPILER}" "-fuse-ld=${_linker}" -static ${ARGN} PARENT_SCOPE)
        return()
    endif()
    set(_command "${AROS_LINKER_BIN}" -static)
    foreach(_option IN LISTS ARGN)
        if(_option MATCHES "^-Wl,(.+)$")
            string(REPLACE "," ";" _words "${CMAKE_MATCH_1}")
            list(APPEND _command ${_words})
        elseif(_option STREQUAL "-m32" AND AROS_TARGET_CPU STREQUAL "x86_64")
            list(APPEND _command -m elf_i386)
        elseif(_option MATCHES "^-(L|l|T)")
            list(APPEND _command "${_option}")
        elseif(NOT _option MATCHES "^-(static|static-libgcc|nostdlib|nostartfiles|nodefaultlibs|no-pie|mcmodel=32|m(arch|tune|abi)=.*|m64)$")
            message(FATAL_ERROR "standalone link: no linker switch for '${_option}'")
        endif()
    endforeach()
    set(${output} "${_command}" PARENT_SCOPE)
endfunction()
