# AROS engine: SDK header bootstrap

include("${CMAKE_CURRENT_LIST_DIR}/Executable.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/Origins.cmake")

# Standalone builds consume the same header template as configure.
# Read only literal top-level defaults. Do not execute shell fragments or
# accidentally select a value from a different platform's case arm.
function(aros_native_config_header output flavour platform_abi exec_smp privilege)
    set(_configure "${AROS_SOURCE_DIR}/configure.in")
    set(_template "${AROS_SOURCE_DIR}/config/config.h.in")
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${_configure}")
    foreach(_name IN ITEMS aros_amigaos_compliance aros_nominal_width
            aros_nominal_height aros_nominal_depth aros_nesting_supervisor
            aros_serial_debug aros_palm_debug_hack)
        file(STRINGS "${_configure}" _defaults REGEX "^${_name}=")
        list(LENGTH _defaults _count)
        if(NOT _count EQUAL 1 OR NOT _defaults MATCHES "^${_name}=([0-9]+|\"[0-9]+\")$")
            message(FATAL_ERROR "Ambiguous native configure default for ${_name}")
        endif()
        string(REPLACE "\"" "" ${_name} "${CMAKE_MATCH_1}")
    endforeach()
    set(aros_flavour_uc "${flavour}")
    set(PLATFORM_EXECSMP "${platform_abi}")
    set(ENABLE_EXECSMP "${exec_smp}")
    set(PLATFORM_RISCVMMODE "${privilege}")
    set(aros_enable_mmu 0)
    if(AROS_ENABLE_MMU)
        set(aros_enable_mmu 1)
    endif()
    foreach(_disabled IN ITEMS aros_mungwall_debug aros_stack_debug aros_modules_debug)
        set(${_disabled} 0)
    endforeach()
    foreach(_unused IN ITEMS CLASSIC_VARIANT_DEFINE PLATFORM_EXECWXSEG
            DO_XSHM_SUPPORT DO_VIDMODE_SUPPORT ENABLE_DBUS ENABLE_X11)
        set(${_unused} "")
    endforeach()
    configure_file("${_template}" "${output}" @ONLY)
endfunction()

# Platform ABI padding is independent of whether this kernel enables SMP.
# configure sets PLATFORM_EXECSMP for these targets even in uniprocessor builds.
# Omitting it changes public Exec/pthread layouts relative to released libc++.
function(aros_platform_abi_config cpu platform output)
    if(DEFINED AROS_ABI_PLATFORM_SMP)
        if(NOT AROS_ABI_PLATFORM_SMP MATCHES "^(ON|OFF)$")
            message(FATAL_ERROR "AROS_ABI_PLATFORM_SMP must be explicit ON or OFF")
        endif()
        if(AROS_ABI_PLATFORM_SMP STREQUAL "ON")
            set(${output} "#define __AROSPLATFORM_SMP__" PARENT_SCOPE)
        else()
            set(${output} "" PARENT_SCOPE)
        endif()
    elseif((platform STREQUAL "pc" AND cpu MATCHES "^(i386|x86_64)$") OR
       (platform STREQUAL "raspi" AND cpu MATCHES "^(arm|aarch64)$") OR
       (platform STREQUAL "opensbi" AND cpu STREQUAL "riscv64"))
        set(${output} "#define __AROSPLATFORM_SMP__" PARENT_SCOPE)
    else()
        message(FATAL_ERROR
            "No platform ABI contract is known for '${platform}-${cpu}'; "
            "mirror configure's PLATFORM_EXECSMP before enabling this target")
    endif()
endfunction()

# Mirror configure.in's PLATFORM_RISCVMMODE selection. The firmware entry
# privilege determines the CSR set and trap return instruction independently
# of SMP, paging, compiler family and the board profile.
function(aros_riscv_privilege_config cpu platform output)
    set(_define "")
    if(cpu MATCHES "^riscv(32|64)?$")
        if(platform MATCHES "^(esp32p4|virt)$" AND NOT cpu STREQUAL "riscv64")
            set(_define "#define __AROSPLATFORM_RISCV_MMODE__")
        elseif(NOT platform MATCHES "^(sbi|opensbi)$")
            message(FATAL_ERROR
                "No RISC-V privilege contract for '${platform}-${cpu}'; "
                "check configure.in before enabling this target")
        endif()
    endif()
    set(${output} "${_define}" PARENT_SCOPE)
endfunction()

# Whether Exec runs on several CPUs. A native contract states it. Otherwise it
# is what configure.in sets for the platform without a condition: only such an
# assignment stands at the first indentation level of the platform's case arm.
# One inside a nested case depends on a variant that this build does not select.
function(aros_exec_smp_config platform output)
    set(_define "#define __AROSEXEC_SMP__")
    set(_smp OFF)
    if(AROS_NATIVE_BUILD_EXEC_SMP OR AROS_NATIVE_CONSUMER_EXEC_SMP)
        set(_smp ON)
    elseif(NOT DEFINED AROS_NATIVE_BUILD_EXEC_SMP AND
           NOT DEFINED AROS_NATIVE_CONSUMER_EXEC_SMP AND
           EXISTS "${AROS_SOURCE_DIR}/configure.in")
        set(_in_arm OFF)
        file(STRINGS "${AROS_SOURCE_DIR}/configure.in" _lines
            REGEX "^    [a-z0-9|-]+\\)$|^        ENABLE_EXECSMP=")
        foreach(_line IN LISTS _lines)
            if(_line MATCHES "^    ([a-z0-9|-]+)\\)$")
                string(REPLACE "|" ";" _names "${CMAKE_MATCH_1}")
                set(_in_arm OFF)
                if(platform IN_LIST _names)
                    set(_in_arm ON)
                endif()
            elseif(_in_arm AND _line STREQUAL "        ENABLE_EXECSMP=\"${_define}\"")
                set(_smp ON)
            endif()
        endforeach()
    endif()
    if(_smp)
        set(${output} "${_define}" PARENT_SCOPE)
    else()
        set(${output} "" PARENT_SCOPE)
    endif()
endfunction()

# aros_generate_asm_header(<sdk_inc> <geninc>)
#
# Compiles compiler/include/asm.c to assembly and turns the .ascii strings it
# contains into aros/<cpu>/asm.h, in both include roots.
#
# The token differs by toolchain: GNU as emits .asciz, LLVM emits .ascii
# (see compiler/include/mmakefile.src:160).
function(aros_generate_asm_header sdk_inc geninc)
    set(_src "${AROS_SOURCE_DIR}/compiler/include/asm.c")
    if(NOT EXISTS "${_src}")
        return()
    endif()

    set(_asm "${CMAKE_BINARY_DIR}/asm.s")
    set(_incs
        "-I${AROS_SOURCE_DIR}/compiler/include"
        "-I${AROS_SOURCE_DIR}/arch/all-native/include"
        "-I${geninc}"
        "-I${sdk_inc}"
        "-I${AROS_SOURCE_DIR}/rom/exec"
        "-I${AROS_SOURCE_DIR}/rom/kernel"
    )
    # The architecture directories that apply, same selection as the includes.
    foreach(d "${AROS_TARGET_CPU}-${AROS_TARGET_PLATFORM}" "all-${AROS_TARGET_PLATFORM}"
              "${AROS_TARGET_CPU}-all" "all-native")
        foreach(m exec kernel)
            if(IS_DIRECTORY "${AROS_SOURCE_DIR}/arch/${d}/${m}")
                list(APPEND _incs "-I${AROS_SOURCE_DIR}/arch/${d}/${m}")
            endif()
        endforeach()
    endforeach()

    if(AROS_CROSS_TOOLCHAIN_ROOT AND AROS_TARGET_TRIPLE)
        set(_compiler_target "${AROS_TARGET_TRIPLE}")
    else()
        set(_compiler_target "${AROS_TARGET_CPU}-unknown-elf")
    endif()
    if(AROS_TOOLCHAIN STREQUAL "gnu")
        if(NOT AROS_GNU_TARGET_COMPILE_OPTIONS)
            message(FATAL_ERROR "GNU SDK header generation requires manifest-bound target options")
        endif()
        set(_target_options ${AROS_GNU_TARGET_COMPILE_OPTIONS})
    else()
        set(_target_options -target "${_compiler_target}")
    endif()
    execute_process(
        COMMAND "${CMAKE_C_COMPILER}"
                ${_target_options}
                -ffreestanding -fno-builtin
                ${_incs}
                -S "${_src}" -o "${_asm}"
        RESULT_VARIABLE _res
        ERROR_VARIABLE _err
        OUTPUT_QUIET
    )
    if(NOT _res EQUAL 0 OR NOT EXISTS "${_asm}")
        message(FATAL_ERROR
            "The AROS engine could not generate required aros/${AROS_TARGET_CPU}/asm.h "
            "with ${CMAKE_C_COMPILER} (exit ${_res}).\n${_err}")
    endif()

    file(STRINGS "${_asm}" _lines REGEX "\\.(ascii|asciz)")
    set(_out "")
    foreach(line IN LISTS _lines)
        # Take the first quoted field and drop the `$` markers, as the
        # reference's `cut -d'"' -f2 | sed 's/\$//g'` does.
        if(line MATCHES "\"([^\"]*)\"")
            set(_text "${CMAKE_MATCH_1}")
            string(REPLACE "$" "" _text "${_text}")
            string(APPEND _out "${_text}\n")
        endif()
    endforeach()

    if(_out STREQUAL "")
        message(FATAL_ERROR
            "The AROS engine generated no definitions for required "
            "aros/${AROS_TARGET_CPU}/asm.h from ${_asm}")
    endif()

    foreach(root "${sdk_inc}" "${geninc}")
        file(WRITE "${root}/aros/${AROS_TARGET_CPU}/asm.h" "${_out}")
    endforeach()
    aros_record_engine_origin("${sdk_inc}/aros/${AROS_TARGET_CPU}/asm.h" "${_src}")
    string(REGEX MATCHALL "\n" _nl "${_out}")
    list(LENGTH _nl _n)
    message(STATUS "🔧 AROS engine: generated aros/${AROS_TARGET_CPU}/asm.h (${_n} lines)")
endfunction()

# Build metadata that lives beside headers in the AROS source tree. None of it
# is SDK content, and several directories that feed the SDK root carry a file
# of the same name with different content (compiler/include versus
# compiler/crt/*/include), so letting it through made the published SDK depend
# on which copy happened to win.
set(_AROS_SDK_HEADER_TREE_EXCLUDED_NAMES
    mmakefile.src mmakefile geninc.cfg.in .gitignore .cvsignore)

# _aros_bootstrap_stage_headers(<run> <source-dir> <dest-subdir>
#                               [KEEP_FIRST] [OPTIONAL])
#
# Stages one source include tree into the SDK include root. file(COPY) decides
# between two files of the same destination by comparing timestamps: equal
# timestamps keep the first copy, different ones take the last. That outcome
# comes from how the source tree was extracted, so it differs between hosts.
# This stages by content instead and records every destination within <run>:
#
#   * identical content from several trees is fine;
#   * different content from several trees is a configure error, unless this
#     tree is declared KEEP_FIRST, which names the earlier tree authoritative
#     for exactly these destinations.
function(_aros_bootstrap_stage_headers run source destination)
    cmake_parse_arguments(PARSE_ARGV 3 _stage "KEEP_FIRST;OPTIONAL" "" "")
    if(NOT IS_DIRECTORY "${source}")
        if(_stage_OPTIONAL)
            return()
        endif()
        message(FATAL_ERROR "SDK header source directory is missing: ${source}")
    endif()
    file(GLOB_RECURSE _files LIST_DIRECTORIES FALSE
        RELATIVE "${source}" "${source}/*")
    list(SORT _files)
    foreach(_relative IN LISTS _files)
        get_filename_component(_name "${_relative}" NAME)
        if(_name IN_LIST _AROS_SDK_HEADER_TREE_EXCLUDED_NAMES OR
           _relative MATCHES "(^|/)(CVS|\\.svn|\\.git[^/]*)(/|$)")
            continue()
        endif()
        if(destination STREQUAL "")
            set(_published "${_relative}")
        else()
            set(_published "${destination}/${_relative}")
        endif()
        file(SHA256 "${source}/${_relative}" _hash)
        set(_property "AROS_SDK_STAGED:${run}:${_published}")
        get_property(_claim GLOBAL PROPERTY "${_property}")
        if(NOT "${_claim}" STREQUAL "")
            string(REGEX MATCH "^([0-9a-f]+) (.*)$" _unused "${_claim}")
            if(CMAKE_MATCH_1 STREQUAL _hash)
                continue()
            endif()
            if(_stage_KEEP_FIRST)
                continue()
            endif()
            message(FATAL_ERROR
                "SDK include path '${_published}' is produced by two source "
                "files with different content:\n  ${CMAKE_MATCH_2}\n  "
                "${source}/${_relative}\n"
                "Which one wins must not depend on the host. Exclude one or "
                "declare an explicit precedence.")
        endif()
        set_property(GLOBAL PROPERTY "${_property}"
            "${_hash} ${source}/${_relative}")
        get_filename_component(_parent "${AROS_SDK_INCLUDE_DIR}/${_published}" DIRECTORY)
        file(MAKE_DIRECTORY "${_parent}")
        file(COPY_FILE "${source}/${_relative}"
            "${AROS_SDK_INCLUDE_DIR}/${_published}" ONLY_IF_DIFFERENT)
        aros_record_engine_origin(
            "${AROS_SDK_INCLUDE_DIR}/${_published}" "${source}/${_relative}")
    endforeach()
endfunction()

function(aros_bootstrap_sdk_includes)
    if(NOT DEFINED AROS_SDK_INCLUDE_DIR OR "${AROS_SDK_INCLUDE_DIR}" STREQUAL "")
        message(FATAL_ERROR "SDK bootstrap requires the resolved SDK include root")
    endif()
    set(SDK_INC "${AROS_SDK_INCLUDE_DIR}")
    set(GEN_INC "${AROS_GENINC_DIR}")
    file(MAKE_DIRECTORY "${SDK_INC}/aros")
    # One run id per call: a destination claimed in an earlier call of the
    # same CMake process must not make this call's trees look conflicting.
    get_property(_run GLOBAL PROPERTY AROS_SDK_STAGE_RUN)
    if("${_run}" STREQUAL "")
        set(_run 0)
    endif()
    math(EXPR _run "${_run} + 1")
    set_property(GLOBAL PROPERTY AROS_SDK_STAGE_RUN "${_run}")

    # 1. Copy core system headers from compiler/include/
    _aros_bootstrap_stage_headers("${_run}"
        "${AROS_SOURCE_DIR}/compiler/include" "")
    # The historic compiler-includes target publishes this architecture
    # dispatcher to both include roots.  Keep the generated root in sync too:
    # an existing build tree may still contain a same-named header staged by a
    # formerly unfiltered foreign architecture, and GENINCDIR is searched
    # before the freshly bootstrapped SDK.
    file(MAKE_DIRECTORY "${GEN_INC}/asm")
    file(COPY_FILE
        "${AROS_SOURCE_DIR}/compiler/include/asm/cpu.h"
        "${GEN_INC}/asm/cpu.h"
        ONLY_IF_DIFFERENT)
    # The SMP execution path is a separate switch from the ABI padding below.
    aros_exec_smp_config("${AROS_TARGET_PLATFORM}" _aros_exec_smp)
    if(EXISTS "${SDK_INC}/exec/execbase.inc")
        file(COPY_FILE "${SDK_INC}/exec/execbase.inc"
            "${SDK_INC}/exec/execbase.h" ONLY_IF_DIFFERENT)
        aros_record_engine_origin("${SDK_INC}/exec/execbase.h"
            "${AROS_SOURCE_DIR}/compiler/include/exec/execbase.inc")
        # compiler/include/mmakefile.src removes the fields an SMP Exec does
        # not keep, line by line, when it stages execbase.h. asm.c, which is
        # compiled below against this copy, must see the same layout.
        if(_aros_exec_smp)
            file(READ "${SDK_INC}/exec/execbase.h" _execbase)
            string(ASCII 10 _nl)
            set(_smp_fields ThisTask Quantum Elapsed IDNestCnt TDNestCnt)
            set(_smp_types "IPTR         " "WORD         " "WORD         " "UBYTE        " "UBYTE        ")
            set(_smp_names SMPPrivate1 SMPPrivate2 SMPPrivate3 SMPPrivate4 SMPPrivate5)
            foreach(_index RANGE 0 4)
                list(GET _smp_fields ${_index} _field)
                list(GET _smp_types ${_index} _type)
                list(GET _smp_names ${_index} _name)
                string(REGEX REPLACE
                    "(^|${_nl})[^${_nl}]*${_field};[^${_nl}]*"
                    "\\1    ${_type}${_name};" _execbase "${_execbase}")
            endforeach()
            file(WRITE "${SDK_INC}/exec/execbase.h" "${_execbase}")
        endif()
    endif()

    # 2. Copy AROS support headers into aros/
    _aros_bootstrap_stage_headers("${_run}"
        "${AROS_SOURCE_DIR}/compiler/arossupport/include" "aros")
    if(EXISTS "${AROS_SOURCE_DIR}/compiler/autoinit/autoinit.h")
        file(COPY_FILE "${AROS_SOURCE_DIR}/compiler/autoinit/autoinit.h"
            "${SDK_INC}/aros/autoinit.h" ONLY_IF_DIFFERENT)
        aros_record_engine_origin("${SDK_INC}/aros/autoinit.h"
            "${AROS_SOURCE_DIR}/compiler/autoinit/autoinit.h")
    endif()

    # 3. Copy CRT and POSIX headers (stdio.h, stdlib.h, string.h, alloca.h, unistd.h, etc.)
    # stdc and posixc both ship root-level stdio.h, time.h and eleven more
    # headers with different content. The stdc copy is the one the published
    # SDK has always carried, so posixc's is explicitly the later, losing one.
    _aros_bootstrap_stage_headers("${_run}"
        "${AROS_SOURCE_DIR}/compiler/crt/stdc/include/aros/stdc" "" OPTIONAL)
    _aros_bootstrap_stage_headers("${_run}"
        "${AROS_SOURCE_DIR}/compiler/crt/posixc/include/aros/posixc" ""
        KEEP_FIRST OPTIONAL)
    _aros_bootstrap_stage_headers("${_run}"
        "${AROS_SOURCE_DIR}/compiler/crt/posixc/include" "" OPTIONAL)
    _aros_bootstrap_stage_headers("${_run}"
        "${AROS_SOURCE_DIR}/compiler/crt/stdc/include" "" OPTIONAL)

    # 4. Copy Architecture-specific headers into their expected subdirectories
    _aros_bootstrap_stage_headers("${_run}"
        "${AROS_SOURCE_DIR}/arch/x86_64-all/include/aros" "aros/x86_64" OPTIONAL)
    _aros_bootstrap_stage_headers("${_run}"
        "${AROS_SOURCE_DIR}/arch/i386-all/include/aros" "aros/i386" OPTIONAL)

    _aros_bootstrap_stage_headers("${_run}"
        "${AROS_SOURCE_DIR}/arch/aarch64-all/include/aros" "aros/aarch64" OPTIONAL)

    _aros_bootstrap_stage_headers("${_run}"
        "${AROS_SOURCE_DIR}/arch/arm-all/include/aros" "aros/arm" OPTIONAL)
    _aros_bootstrap_stage_headers("${_run}"
        "${AROS_SOURCE_DIR}/arch/arm-all/include/aros-armel" "aros/arm" OPTIONAL)

    _aros_bootstrap_stage_headers("${_run}"
        "${AROS_SOURCE_DIR}/arch/riscv64-all/include/aros" "aros/riscv64" OPTIONAL)

    # A source-owned CPU namespace may extend the profiles without extending
    # a Rust board enum. Preserve the established staging above, and stage a
    # declared shared CPU's headers when that namespace is new (e.g. riscv-all).
    if(NOT AROS_TARGET_CPU MATCHES "^(x86_64|i386|aarch64|arm|riscv64)$" AND
       IS_DIRECTORY "${AROS_SOURCE_DIR}/arch/${AROS_TARGET_CPU}-all/include/aros")
        _aros_bootstrap_stage_headers("${_run}"
            "${AROS_SOURCE_DIR}/arch/${AROS_TARGET_CPU}-all/include/aros"
            "aros/${AROS_TARGET_CPU}")
    endif()

    # IRQ types header
    if(AROS_TARGET_CPU STREQUAL "x86_64" OR AROS_TARGET_CPU STREQUAL "i386")
        if(EXISTS "${AROS_SOURCE_DIR}/arch/i386-all/include/irqtypes.h")
            file(COPY_FILE
                "${AROS_SOURCE_DIR}/arch/i386-all/include/irqtypes.h"
                "${SDK_INC}/aros/irqtypes.h" ONLY_IF_DIFFERENT)
            aros_record_engine_origin("${SDK_INC}/aros/irqtypes.h"
                "${AROS_SOURCE_DIR}/arch/i386-all/include/irqtypes.h")
        endif()
    else()
        file(WRITE "${SDK_INC}/aros/irqtypes.h"
"#ifndef AROS_IRQTYPES_H\n#define AROS_IRQTYPES_H\n#define IRQTYPE_STANDARD (1 << 0)\n#endif\n"
        )
    endif()

    # 5. Boost is staged later from the compiler/boost %fetch input.
    # Do not copy the host's headers here: that made macOS and Linux SDKs
    # silently differ before the target's ports-includes closure had run.

    # 6. Generate aros/config.h
    #
    # The flavour follows the target, as configure derives it from the platform
    # case: `pc)` at configure:10727 sets aros_flavour="standalone" for both
    # i386 and x86_64, `r*pi)` at :11213 sets it for arm and aarch64, and
    # `opensbi)` at :11305 selects the same standalone flavour for RISC-V.
    # AROS_FLAVOUR_NATIVE, which this file used to state for every target, is
    # what configure picks for classic Amiga-like ports, and it is wrong for all
    # three presets here.
    #
    # It is not a cosmetic difference. Whole function bodies are inside
    # `#if (AROS_FLAVOUR & AROS_FLAVOUR_STANDALONE)`: with NATIVE the mask is
    # 1 & 2 = 0, so rom/exec/superstate.c compiled down to `return NULL` and
    # `core_APIC_Probe` (arch/all-pc/kernel/apic.c:41) freed its descriptor and
    # returned NULL, which made ictl_Initialize panic with "Failed to allocate
    # APIC descriptor". arch/x86_64-all/kernel/cpu_init.c:26 silently skipped
    # the XSAVE/AVX context path for the same reason.
    #
    # A platform this does not know must not inherit a flavour by accident.
    if(DEFINED AROS_ABI_FLAVOUR)
        if(NOT DEFINED AROS_ABI_PLATFORM_SMP OR
           NOT AROS_ABI_FLAVOUR MATCHES "^(native|standalone|emulation)$")
            message(FATAL_ERROR "Explicit bootstrap ABI requires a valid flavour and platform_smp")
        endif()
        string(TOUPPER "${AROS_ABI_FLAVOUR}" _abi_flavour)
        set(_aros_flavour "AROS_FLAVOUR_${_abi_flavour}")
    elseif(DEFINED AROS_ABI_PLATFORM_SMP)
        message(FATAL_ERROR "Explicit bootstrap ABI requires flavour and platform_smp together")
    elseif(AROS_TARGET_PLATFORM STREQUAL "pc" OR
       AROS_TARGET_PLATFORM STREQUAL "raspi" OR
       AROS_TARGET_PLATFORM STREQUAL "opensbi")
        set(_aros_flavour "AROS_FLAVOUR_STANDALONE")
    else()
        message(FATAL_ERROR
            "No AROS_FLAVOUR is known for platform '${AROS_TARGET_PLATFORM}'. "
            "configure derives it per platform case (see configure:10727 for pc, "
            ":11213 for raspi, and :11305 for opensbi); add this one rather than "
            "letting it default.")
    endif()

    aros_platform_abi_config("${AROS_TARGET_CPU}" "${AROS_TARGET_PLATFORM}"
        _aros_platform_abi)
    aros_riscv_privilege_config("${AROS_TARGET_CPU}" "${AROS_TARGET_PLATFORM}"
        _aros_riscv_privilege)

    set(CONFIG_H "${SDK_INC}/aros/config.h")
    # This header is consumed below, during the same configure pass, by
    # aros_generate_asm_header().  file(GENERATE) defers the write until the
    # generation phase and therefore makes a pristine build depend on a stale
    # config.h from an earlier configure.  The contents contain no generator
    # expressions, so publish them immediately and deterministically.
    # Standalone Exec also depends on unconditional source definitions such
    # as DEBUG_TIMESTAMP. Never substitute a partial header for a real tree.
    if(AROS_NATIVE_BUILD_CONTRACT_VALIDATED OR
       (_aros_flavour STREQUAL "AROS_FLAVOUR_STANDALONE" AND
        (EXISTS "${AROS_SOURCE_DIR}/config/config.h.in" OR
         EXISTS "${AROS_SOURCE_DIR}/configure.in")))
        aros_native_config_header("${CONFIG_H}" "${_aros_flavour}"
            "${_aros_platform_abi}" "${_aros_exec_smp}" "${_aros_riscv_privilege}")
        aros_record_engine_origin("${CONFIG_H}" "${AROS_SOURCE_DIR}/config/config.h.in")
    else()
        file(WRITE "${CONFIG_H}"
"/* AROS engine v0.1.0: Auto-generated aros/config.h */
#ifndef AROS_CONFIG_H
#define AROS_CONFIG_H

#define AROS_FLAVOUR_NATIVE             1
#define AROS_FLAVOUR_STANDALONE         2
#define AROS_FLAVOUR_EMULATION          4
#define AROS_FLAVOUR_LINKLIB            8
#define AROS_FLAVOUR_BINCOMPAT          16
#define AROS_FLAVOUR                    ${_aros_flavour}
#define AROS_DOS_PACKETS                1
#define AROS_AMIGAOS_COMPLIANCE         1

/* Public ABI padding; this does not enable the SMP execution path. */
${_aros_platform_abi}
${_aros_exec_smp}
${_aros_riscv_privilege}

#define AROS_NOMINAL_WIDTH              640
#define AROS_NOMINAL_HEIGHT             480
#define AROS_NOMINAL_DEPTH              8

#define AROS_SERIAL_DEBUG               1
#define AROS_MODULES_DEBUG              1

#endif /* AROS_CONFIG_H */
")
    endif()

    # 7. Run pure-Rust aros-genmodule to generate proto/, clib/, defines/,
    #    interface/ and the per-module <mod>_libdefs.h.
    #
    #    Public headers go to the shared SDK; <mod>_libdefs.h goes to a
    #    per-module directory under AROS_GEN_DIR, because it is module-private
    #    (LIBBASE, LIBBASETYPE, the cdefprivate block) and 26 .conf stems occur
    #    more than once in the tree. aros_apply_includes() puts the matching
    #    directory on each target's include path.
    set(AROS_GEN_DIR "${CMAKE_BINARY_DIR}/gen")

    # Older builds wrote <mod>_libdefs.h into the shared SDK. Those copies would
    # win over the per-module ones, because directory-level include paths are
    # searched before target-level ones. Remove them so the move takes effect in
    # an existing build tree, not only in a fresh one.
    file(GLOB _stale_libdefs "${SDK_INC}/*_libdefs.h")
    if(_stale_libdefs)
        list(LENGTH _stale_libdefs _n_stale)
        message(STATUS "🧹 AROS engine: removing ${_n_stale} stale <mod>_libdefs.h from the shared SDK")
        file(REMOVE ${_stale_libdefs})
    endif()
    # genmodule takes the list space-separated, CMake stores it with semicolons.
    string(REPLACE ";" " " _arch_dirs_arg "${AROS_ARCH_SOURCE_DIRS}")
    if(DEFINED AROS_GENMODULE_BIN)
        aros_path_is_executable("${AROS_GENMODULE_BIN}" _aros_genmodule_executable)
    else()
        set(_aros_genmodule_executable FALSE)
    endif()
    if(NOT _aros_genmodule_executable)
        message(FATAL_ERROR
            "The AROS engine requires executable aros-genmodule at "
            "${AROS_GENMODULE_BIN}. Install a complete aros-tools release, or "
            "set AROS_RUST_TOOLS_DIR / AROS_GENMODULE_BIN explicitly.")
    endif()
    execute_process(
        COMMAND "${AROS_GENMODULE_BIN}"
                "--scan-dir" "${AROS_SOURCE_DIR}"
                "--output-root" "${CMAKE_BINARY_DIR}"
                "--output-inc" "${SDK_INC}"
                "--output-gen" "${AROS_GEN_DIR}"
                # The library bases this tree declares, for `ninja symbol-audit`.
                # A relocatable module leaves them undefined on purpose, and the
                # audit needs the list to tell that apart from a real gap.
                "--output-libbases" "${CMAKE_BINARY_DIR}/symbol-audit/libbases.txt"
                "--output-origins" "${CMAKE_BINARY_DIR}/symbol-audit/header-origins.txt"
                "--arch-dirs" "${_arch_dirs_arg}"
        RESULT_VARIABLE GENMODULE_RES
        ERROR_VARIABLE _aros_genmodule_error
    )
    if(NOT GENMODULE_RES EQUAL 0)
        message(FATAL_ERROR
            "AROS engine: SDK generator failed (${GENMODULE_RES}).\n"
            "${_aros_genmodule_error}")
    endif()
    # Each line names a header and the directory of the config it is made from.
    set(_origins "")
    if(EXISTS "${CMAKE_BINARY_DIR}/symbol-audit/header-origins.txt")
        file(STRINGS "${CMAKE_BINARY_DIR}/symbol-audit/header-origins.txt" _origins)
    endif()
    foreach(_line IN LISTS _origins)
        if(_line MATCHES "^([^\t]+)\t([^\t]+)$")
            aros_record_engine_origin("${SDK_INC}/${CMAKE_MATCH_1}"
                "${AROS_SOURCE_DIR}/${CMAKE_MATCH_2}/config")
        endif()
    endforeach()

    # 8. aros/<cpu>/asm.h, needed by every assembly source.
    #
    # Not a copy but a code generation step: compiler/include/asm.c is compiled
    # to assembly, and the .ascii strings it emits are the header's contents.
    # This mirrors compiler/include/mmakefile.src:170. Without it every .s/.S
    # file fails at `#include <aros/<cpu>/asm.h>`, which is what the
    # architecture-specific source overrides consist of.
    aros_generate_asm_header("${SDK_INC}" "${CMAKE_BINARY_DIR}/GENINCDIR")

    message(STATUS "✅ AROS engine: SDK include tree populated at: ${SDK_INC}")
endfunction()
