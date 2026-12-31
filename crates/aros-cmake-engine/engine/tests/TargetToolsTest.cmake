# What a generated wrapper or link rule has to know about the compiler family.
cmake_minimum_required(VERSION 3.22)
include("${CMAKE_CURRENT_LIST_DIR}/../TargetTools.cmake")

function(_expect what actual)
    if(NOT "${actual}" STREQUAL "${ARGN}")
        message(FATAL_ERROR "${what}: expected '${ARGN}', got '${actual}'")
    endif()
endfunction()

set(CMAKE_C_COMPILER /tools/cc)
set(CMAKE_NM /tools/target-nm)
set(AROS_COLLECT_BIN /tools/collect)
set(AROS_LLD_BIN /tools/ld.lld)
set(AROS_LINKER_BIN /tools/x86_64-aros-ld)
set(AROS_GNU_TARGET_COMPILE_OPTIONS -m64)
set(AROS_TARGET_CPU x86_64)
set(AROS_TARGET_TRIPLE x86_64-unknown-aros)
set(_driver -m32 -nostdlib "-Wl,-T,/boot.lds" "-Wl,-Map,/boot.map" -L/lib32 -static-libgcc)

set(AROS_TOOLCHAIN llvm)
aros_target_isa_flags(_flags)
_expect("development flags" "${_flags}" --target=x86_64-unknown-elf
    -mcmodel=large -mno-red-zone)
set(AROS_CROSS_TOOLCHAIN_ROOT /tools)
aros_target_isa_flags(_flags)
_expect("LLVM flags" "${_flags}" --target=x86_64-unknown-aros
    -mcmodel=large -mno-red-zone)
# clang knows no code model for the 32-bit companion CPU.
aros_llvm_target_flags(_flags x86_64)
_expect("LLVM language flags" "${_flags}" "-Xarch_x86_64 -mcmodel=large -mno-red-zone")
# A compiler that ignores -Xarch_ must not lose the code model.
find_program(_true NAMES true REQUIRED)
find_program(_false NAMES false REQUIRED)
aros_llvm_target_flags(_flags x86_64 "${_true}")
_expect("LLVM language flags, -Xarch_ known" "${_flags}"
    "-Xarch_x86_64 -mcmodel=large -mno-red-zone")
aros_llvm_target_flags(_flags x86_64 "${_false}")
_expect("LLVM language flags, -Xarch_ ignored" "${_flags}" "-mcmodel=large -mno-red-zone")
aros_target_32bit_isa_flags(_flags_32)
_expect("LLVM 32-bit flags" "${_flags_32}"
    --target=i386-unknown-aros -Wno-unused-command-line-argument)
aros_llvm_target_flags(_flags aarch64)
_expect("LLVM AArch64 flags" "${_flags}"
    "-fno-pic -fno-pie -mcmodel=large -mno-outline-atomics")
aros_llvm_target_flags(_flags arm)
_expect("LLVM ARM flags" "${_flags}"
    "-mcpu=cortex-a7 -mfpu=neon-vfpv4 -mfloat-abi=hard")
aros_target_link_command(_link error)
_expect("LLVM final link" "${_link}"
    /tools/collect --ld /tools/ld.lld --undefined-symbols error -- -r)
aros_target_link_command(_link ignore /sets.txt)
_expect("LLVM partial link" "${_link}"
    /tools/collect --ld /tools/ld.lld --report /sets.txt -- -r)
aros_standalone_link_command(_link ${_driver})
_expect("LLVM standalone link" "${_link}"
    /tools/cc -fuse-ld=/tools/ld.lld -static ${_driver})

set(AROS_TOOLCHAIN gnu)
aros_target_isa_flags(_flags)
_expect("GNU flags" "${_flags}" -m64)
aros_target_linker(_linker)
_expect("GNU linker" "${_linker}" /tools/x86_64-aros-ld)
aros_target_link_command(_link error)
_expect("GNU final link" "${_link}" /tools/collect)
aros_target_link_command(_link ignore /sets.txt)
_expect("GNU partial link" "${_link}" /tools/collect -Ur)
aros_target_32bit_isa_flags(_flags_32)
_expect("GNU 32-bit flags" "${_flags_32}" -m32 -march=i486 -mcmodel=32)
aros_standalone_link_command(_link ${_flags_32} -nostdlib)
_expect("GNU 32-bit link" "${_link}" /tools/x86_64-aros-ld -static -m elf_i386)
aros_standalone_link_command(_link ${_driver})
_expect("GNU standalone link" "${_link}" /tools/x86_64-aros-ld -static
    -m elf_i386 -T /boot.lds -Map /boot.map -L/lib32)
aros_find_target_tool(_nm nm)
_expect("GNU nm" "${_nm}" /tools/target-nm)

# LDFLAGS of config/make.cfg.in: only aarch64 lets the first definition win.
set(AROS_TARGET_CPU aarch64)
aros_target_link_command(_link ignore)
_expect("aarch64 GNU link" "${_link}" /tools/collect -Ur --allow-multiple-definition)
set(AROS_TOOLCHAIN llvm)
aros_target_link_command(_link error)
_expect("aarch64 LLVM link" "${_link}" /tools/collect --ld /tools/ld.lld
    --undefined-symbols error -- -r --allow-multiple-definition)
set(AROS_TOOLCHAIN gnu)
set(AROS_TARGET_CPU x86_64)

# An option without a known linker spelling must stop the configuration.
if(PROBE)
    aros_standalone_link_command(_link -mcmodel=kernel)
    return()
endif()
execute_process(COMMAND "${CMAKE_COMMAND}" -DPROBE=1 -P "${CMAKE_CURRENT_LIST_FILE}"
    RESULT_VARIABLE _result OUTPUT_QUIET ERROR_VARIABLE _log)
if(_result EQUAL 0 OR NOT _log MATCHES "no linker switch for")
    message(FATAL_ERROR "an unknown driver option was accepted\n${_log}")
endif()
message(STATUS "target tools test passed")
