include_guard(GLOBAL)

# The switches configure.in passes to clang for the code of the target CPU, in
# ISA_X8664_FLAGS, ISA_AARCH64_FLAGS and ISA_ARM_FLAGS. GnuAROS.cmake has the
# same set for GCC.
#
# The loader places every section of a module anywhere in memory, which the
# default code model cannot address. On the standalone PC interrupts run on the
# stack of the current task, so code must not keep data below the stack pointer.
function(aros_llvm_target_options output cpu)
    if(cpu STREQUAL "x86_64")
        set(_options -mcmodel=large -mno-red-zone)
    elseif(cpu STREQUAL "aarch64")
        set(_options -fno-pic -fno-pie -mcmodel=large -mno-outline-atomics)
    elseif(cpu STREQUAL "arm")
        set(_options -mcpu=cortex-a7 -mfpu=neon-vfpv4 -mfloat-abi=hard)
    else()
        set(_options "")
    endif()
    set(${output} "${_options}" PARENT_SCOPE)
endfunction()

# The same switches as one string for CMAKE_<LANG>_FLAGS. These reach every
# target of the build, including those of the 32-bit companion CPU of the PC,
# where clang rejects any code model. -Xarch_ limits it to 64-bit code.
#
# Clang of the release toolchains knows -Xarch_ for every target. Older versions
# know it for Apple targets only and drop the code model with a warning. A third
# argument names a compiler of unknown version. If that one ignores -Xarch_, it
# gets the plain switch: 64-bit code is right, and 32-bit code is an error.
function(aros_llvm_target_flags output cpu)
    aros_llvm_target_options(_options "${cpu}")
    string(JOIN " " _flags ${_options})
    if(cpu STREQUAL "x86_64")
        set(_known TRUE)
        if(ARGC GREATER 2)
            execute_process(
                COMMAND "${ARGV2}" --target=x86_64-unknown-elf -Werror
                    -Xarch_x86_64 -mcmodel=large -x c -c /dev/null -o /dev/null
                RESULT_VARIABLE _result OUTPUT_QUIET ERROR_QUIET)
            if(NOT _result EQUAL 0)
                set(_known FALSE)
            endif()
        endif()
        if(_known)
            string(REPLACE "-mcmodel=" "-Xarch_x86_64 -mcmodel=" _flags "${_flags}")
        endif()
    endif()
    set(${output} "${_flags}" PARENT_SCOPE)
endfunction()
