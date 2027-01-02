cmake_minimum_required(VERSION 3.22)

# The supported top-level targets are bare-metal.  If a caller does not
# provide a toolchain/system explicitly, select CMake's generic platform
# before compiler detection so an Apple-Silicon host cannot inject its native
# `-arch arm64` flag into the target compiler invocation.  Keep an explicit
# caller choice intact for future hosted targets.
if(NOT DEFINED CMAKE_SYSTEM_NAME)
    set(CMAKE_SYSTEM_NAME Generic)
endif()

# Where this engine's own modules are.
#
# Every module addresses its siblings through this rather than through the
# project root, so the engine works whether it sits in a checkout or in a build
# directory. CMAKE_CURRENT_LIST_DIR is the engine's directory at the moment this
# file is read, which is exactly what is wanted and cannot be affected by a
# later add_subdirectory.
# Two layouts are supported while the engine is being moved out of the source
# tree: placed on its own, where the modules sit beside this file, and still
# inside a checkout, where they sit in `cmake/`. AROS.cmake is the marker,
# because it is the module every configuration loads.
if(EXISTS "${CMAKE_CURRENT_LIST_DIR}/AROS.cmake")
    set(_aros_engine_dir "${CMAKE_CURRENT_LIST_DIR}")
elseif(EXISTS "${CMAKE_CURRENT_LIST_DIR}/cmake/AROS.cmake")
    set(_aros_engine_dir "${CMAKE_CURRENT_LIST_DIR}/cmake")
else()
    message(FATAL_ERROR
        "no AROS CMake engine beside ${CMAKE_CURRENT_LIST_DIR} or in its cmake/ "
        "subdirectory")
endif()
set(AROS_CMAKE_ENGINE_DIR "${_aros_engine_dir}" CACHE INTERNAL
    "Directory holding the AROS CMake engine modules")
unset(_aros_engine_dir)
include("${AROS_CMAKE_ENGINE_DIR}/EngineVersion.cmake")

# Where the AROS source tree is.
#
# The engine describes how any tree is built, not one tree, so the tree is an
# input rather than the project. While the engine still ships inside a checkout
# this defaults to that checkout and nothing changes; once the engine is placed
# in a build directory the caller passes -DAROS_SOURCE_DIR explicitly.
#
# It is resolved once, here, and every module reads it. CMAKE_SOURCE_DIR keeps
# its own meaning of "the project being configured" and is used only where that
# is what is meant, such as walking BUILDSYSTEM_TARGETS.
if(NOT DEFINED AROS_SOURCE_DIR OR "${AROS_SOURCE_DIR}" STREQUAL "")
    set(AROS_SOURCE_DIR "${CMAKE_SOURCE_DIR}")
endif()
cmake_path(ABSOLUTE_PATH AROS_SOURCE_DIR NORMALIZE OUTPUT_VARIABLE AROS_SOURCE_DIR)
if(NOT IS_DIRECTORY "${AROS_SOURCE_DIR}")
    message(FATAL_ERROR
        "AROS_SOURCE_DIR does not name a directory: ${AROS_SOURCE_DIR}")
endif()

# Source contracts must be checked before project() can invoke a compiler.
# An absent contract preserves the established LLVM/GNU consumer paths.
include("${AROS_CMAKE_ENGINE_DIR}/NativeBuildContract.cmake")
include("${AROS_CMAKE_ENGINE_DIR}/NativeConsumerContract.cmake")
# A retained binding must never be dropped or switched to the other mode.
foreach(_kind IN ITEMS BUILD CONSUMER)
    foreach(_key IN ITEMS SOURCE_DIR PATH SHA256)
        if(DEFINED AROS_NATIVE_${_kind}_CONTRACT_LOCKED_${_key} AND
           NOT AROS_NATIVE_${_kind}_CONTRACT)
            message(FATAL_ERROR "Retained native ${_kind} binding requires its contract; use a separate build tree")
        endif()
    endforeach()
endforeach()
if(AROS_NATIVE_BUILD_CONTRACT AND AROS_NATIVE_CONSUMER_CONTRACT)
    message(FATAL_ERROR "Select a native build or native consumer contract, never both")
endif()
if(AROS_NATIVE_BUILD_CONTRACT)
    aros_validate_native_build_contract()
    aros_lock_native_build_contract_identity()
elseif(AROS_NATIVE_CONSUMER_CONTRACT)
    aros_validate_native_consumer_contract()
    aros_lock_native_consumer_contract_identity()
elseif(AROS_NATIVE_BUILD_CONTRACT_SHA256 OR AROS_NATIVE_CONSUMER_CONTRACT_SHA256)
    message(FATAL_ERROR
        "A native build contract digest or retained binding requires its contract; "
        "use a separate build tree for a different source contract")
endif()

# Register language-rule overrides after the source contract and identity are
# locked, but before project() initializes any compiler. The override runs
# after toolchain/platform *_FLAGS_INIT values are set and before CMake folds
# those values together with CFLAGS/CXXFLAGS/ASMFLAGS into its cache.
aros_register_sdk_consumer_compiler_option_overrides()

project(AROS-Engine
    VERSION 0.1.0
    LANGUAGES C CXX ASM
)
if(AROS_NATIVE_BUILD_CONTRACT)
    aros_validate_native_build_compiler_target()
elseif(AROS_NATIVE_CONSUMER_CONTRACT)
    aros_validate_native_consumer_compiler_target()
endif()

# Warning policy, before any target exists.
include("${AROS_CMAKE_ENGINE_DIR}/BuildProfile.cmake")
aros_apply_build_profile()


# libc++ deliberately ships C-compatible wrapper headers such as math.h.
# They must precede the target SDK's C headers for C++ compilations so the
# wrapper can add the standard overloads and then reach AROS via include_next.
# C compilations continue to see the SDK directly.
if(AROS_CROSS_TOOLCHAIN_ROOT AND NOT AROS_TOOLCHAIN STREQUAL "gnu")
    # CMake otherwise suppresses this explicit directory because Clang also
    # reports it as implicit. The implicit search class comes after every -I
    # SDK directory, which is precisely the ordering we must override.
    list(REMOVE_ITEM CMAKE_CXX_IMPLICIT_INCLUDE_DIRECTORIES
        "${AROS_CROSS_TOOLCHAIN_ROOT}/include/c++/v1")
    include_directories(BEFORE
        "$<$<COMPILE_LANGUAGE:CXX>:${AROS_CROSS_TOOLCHAIN_ROOT}/include/c++/v1>")
    add_compile_options("$<$<COMPILE_LANGUAGE:CXX>:-nostdinc++>")
    # Only consumers of the POSIX namespace need libc++'s locale API.
    set(_aros_posix_cxx "$<AND:$<COMPILE_LANGUAGE:CXX>,$<NOT:$<BOOL:$<TARGET_PROPERTY:AROS_NO_POSIXC_HEADERS>>>>")
    set(AROS_LIBCXX_FEATURES_HEADER "${AROS_CMAKE_ENGINE_DIR}/LibcxxFeatures.h")
    set(AROS_POSIX_CXX_OPTION
        "$<${_aros_posix_cxx}:SHELL:-imacros '${AROS_LIBCXX_FEATURES_HEADER}'>")
    add_compile_options("${AROS_POSIX_CXX_OPTION}")


    # Target builders legitimately prepend their own SDK namespaces after the
    # directory default above. Finalise every compiling target only after the
    # complete generated graph has been declared, otherwise those later
    # BEFORE additions can place AROS' C math.h ahead of libc++'s wrapper.
    function(_aros_finalize_cxx_wrapper_order)
        get_property(_targets DIRECTORY PROPERTY BUILDSYSTEM_TARGETS)
        set(_wrapper
            "$<$<COMPILE_LANGUAGE:CXX>:${AROS_CROSS_TOOLCHAIN_ROOT}/include/c++/v1>")
        foreach(_target IN LISTS _targets)
            get_target_property(_type "${_target}" TYPE)
            if(NOT _type MATCHES
               "^(EXECUTABLE|STATIC_LIBRARY|SHARED_LIBRARY|MODULE_LIBRARY|OBJECT_LIBRARY)$")
                continue()
            endif()
            get_target_property(_includes "${_target}" INCLUDE_DIRECTORIES)
            if(NOT _includes OR _includes STREQUAL "_includes-NOTFOUND")
                set(_includes "")
            endif()
            list(REMOVE_ITEM _includes "${_wrapper}")
            set_property(TARGET "${_target}" PROPERTY INCLUDE_DIRECTORIES
                "${_wrapper}" ${_includes})
        endforeach()
    endfunction()
    cmake_language(DEFER CALL _aros_finalize_cxx_wrapper_order)
endif()

include("${AROS_CMAKE_ENGINE_DIR}/ToolchainIdentity.cmake")
include("${AROS_CMAKE_ENGINE_DIR}/Executable.cmake")
include("${AROS_CMAKE_ENGINE_DIR}/ArosTools.cmake")
aros_configure_rust_tools()
aros_lock_build_tree_toolchain()

include("${AROS_CMAKE_ENGINE_DIR}/EnableLLVMObjectiveC.cmake")

message(STATUS "🚀 Initializing the AROS build engine (v0.1.0)...")
message(STATUS "Target: ${AROS_TARGET_CPU}-${AROS_TARGET_PLATFORM}")

# A target is described by two variables. AROS_TARGET_CPU is the instruction
# set (x86_64, aarch64, arm, m68k), AROS_TARGET_PLATFORM the machine (pc,
# raspi, amiga, darwin). Together they name the arch/ directories that
# AROS_ARCH_SOURCE_DIRS accepts.
#
# The historic build calls the second one AROS_TARGET_ARCH, which reads like a
# CPU name and is not one, so the transpiler maps an mmakefile's
# $(AROS_TARGET_ARCH) onto AROS_TARGET_PLATFORM (packages.rs:98). A cache entry
# of that name is therefore ambiguous, and nothing here reads it. It used to be
# in the presets holding a CPU value, where CMake reported it as unused and
# nobody noticed.
if(DEFINED AROS_TARGET_ARCH)
    message(WARNING
        "AROS_TARGET_ARCH is not read by this build and has been ignored. "
        "The historic build uses that name for what is AROS_TARGET_PLATFORM "
        "here; pass AROS_TARGET_CPU and AROS_TARGET_PLATFORM instead.")
endif()

# The reference configure pairs every x86_64 target with i386 for the few
# bootstrap rules that explicitly build a 32-bit companion (for example the
# GRUB EFI helper). Other target CPUs have no companion value.
if(NOT DEFINED AROS_TARGET_CPU32)
    if(AROS_TARGET_CPU STREQUAL "x86_64")
        set(AROS_TARGET_CPU32 "i386")
    else()
        set(AROS_TARGET_CPU32 "")
    endif()
endif()

# Values used by target-dependent MetaMake conditionals. Keep them as named
# cache settings so the transpiler receives configuration, never Rust-side
# architecture guesses. Bare-metal pc and raspi use an empty MetaMake FAMILY;
# hosted targets may later set it to unix. The four current presets pin both
# Clang and the LLVM MetaMake lane explicitly, so neither the compiler commands
# nor the generated graph depend on the host's default compiler. A release
# toolchain file overrides those names with its verified prefix-owned tools.
# MMU follows the reference default.
set(AROS_TARGET_VARIANT "" CACHE STRING "MetaMake target variant")
set(AROS_TARGET_FAMILY "" CACHE STRING
    "Historic MetaMake target family (empty for bare-metal targets)")
if(CMAKE_C_COMPILER_ID MATCHES "Clang")
    set(_aros_default_toolchain "llvm")
elseif(CMAKE_C_COMPILER_ID STREQUAL "GNU")
    set(_aros_default_toolchain "gnu")
else()
    set(_aros_default_toolchain "")
endif()
set(AROS_TOOLCHAIN "${_aros_default_toolchain}" CACHE STRING
    "MetaMake target toolchain family")
set_property(CACHE AROS_TOOLCHAIN PROPERTY STRINGS llvm gnu)
if(AROS_TARGET_PLATFORM STREQUAL "pc")
    set(_aros_default_bootloader "grub2gfx")
else()
    set(_aros_default_bootloader "")
endif()
set(AROS_TARGET_BOOTLOADER "${_aros_default_bootloader}" CACHE STRING
    "MetaMake target bootloader lane")
set_property(CACHE AROS_TARGET_BOOTLOADER PROPERTY STRINGS "" grub grub2 grub2gfx)
option(AROS_ENABLE_MMU "Include the MetaMake MMU kernel sources" ON)
set(GCC_CONFIG_FLOAT_ABI "" CACHE STRING
    "MetaMake ARM floating-point ABI (for example hard or soft)")

# Upstream selectors. The CMake path passes an explicit empty value unless
# configured otherwise. Generic MetaMake declarations retain their source
# defaults. The audited target LLVM provider selects its supported release
# when no version was requested.
set(AROS_MESA_VERSION "" CACHE STRING
    "MetaMake OPT_MESAGL selector passed to aros-transpiler")
set(AROS_TARGET_LLVM_VER "" CACHE STRING
    "MetaMake TARGET_LLVM_VER selector passed to aros-transpiler")
set(AROS_TARGET_LLVM_RUNTIMES_STYLE "" CACHE STRING
    "MetaMake TARGET_LLVM_RUNTIMES_STYLE selector passed to aros-transpiler")
set(AROS_TARGET_RUST "" CACHE STRING
    "MetaMake TARGET_RUST selector passed to aros-transpiler")
set(AROS_TARGET_RUST_VER "" CACHE STRING
    "MetaMake TARGET_RUST_VER selector passed to aros-transpiler")

# MetaMake calls the compound machine/CPU selector AROS_TARGET_PLATFORM. Keep
# that legacy spelling distinct from this build's machine-only platform value
# so generated meta-target names expand unambiguously. Match configure.in
# and TargetContext::legacy_platform() for SMP and PC builds.
if(NOT AROS_TARGET_VARIANT MATCHES "^(smp)?$" AND NOT AROS_TARGET_PLATFORM STREQUAL "pc")
    set(AROS_TARGET_LEGACY_PLATFORM
        "${AROS_TARGET_VARIANT}-${AROS_TARGET_CPU}")
else()
    set(AROS_TARGET_LEGACY_PLATFORM
        "${AROS_TARGET_PLATFORM}-${AROS_TARGET_CPU}")
endif()

# 1. Compiler Cache Integration (sccache / ccache)
include("${AROS_CMAKE_ENGINE_DIR}/CompilerCache.cmake")

# 2. Target Platform Setup & Core Macros
include("${AROS_CMAKE_ENGINE_DIR}/AROS.cmake")

# 3. Tools that run on the build machine, and the header rules using them.
include("${AROS_CMAKE_ENGINE_DIR}/HostTools.cmake")
include("${AROS_CMAKE_ENGINE_DIR}/FlexCatSources.cmake")
include("${AROS_CMAKE_ENGINE_DIR}/IlbmSources.cmake")

# AHI is admitted only for the three audited targets, with either compiler. Its
# configure-style build needs the historical Perl SFD compiler, which is
# materialised as a private host product rather than discovered through PATH.
# Keep the interpreter identity explicit so generated targets cannot silently
# select a different host implementation.
set(_aros_ahi_supported_profile FALSE)
if(AROS_ENABLE_MMU)
    if(AROS_TARGET_CPU STREQUAL "x86_64" AND
       AROS_TARGET_PLATFORM STREQUAL "pc")
        set(_aros_ahi_supported_profile TRUE)
    elseif(AROS_TARGET_CPU STREQUAL "arm" AND
           AROS_TARGET_PLATFORM STREQUAL "raspi" AND
           GCC_CONFIG_FLOAT_ABI STREQUAL "hard")
        set(_aros_ahi_supported_profile TRUE)
    elseif(AROS_TARGET_CPU STREQUAL "aarch64" AND
           AROS_TARGET_PLATFORM STREQUAL "raspi")
        set(_aros_ahi_supported_profile TRUE)
    endif()
endif()
if(_aros_ahi_supported_profile)
    set(AROS_HOST_PERL "/usr/bin/perl")
    find_program(AROS_AHI_MAKE NAMES gmake make)
    set(AROS_AHI_MAKE "${AROS_AHI_MAKE}" CACHE FILEPATH
        "GNU make executable for the closed AHI build")
    aros_path_is_executable("${AROS_HOST_PERL}" _aros_host_perl_executable)
    if(NOT _aros_host_perl_executable)
        message(FATAL_ERROR
            "AHI requires the explicit executable Perl interpreter ${AROS_HOST_PERL}")
    endif()
    include("${AROS_CMAKE_ENGINE_DIR}/SfdHeaders.cmake")
    include("${AROS_CMAKE_ENGINE_DIR}/AhiBuild.cmake")
    _aros_sfd_prepare_tool()
endif()

include("${AROS_CMAKE_ENGINE_DIR}/Icons.cmake")
set(AROS_DEFER_LEGACY_HEADERS TRUE)
include("${AROS_CMAKE_ENGINE_DIR}/GeneratedHeaders.cmake")
unset(AROS_DEFER_LEGACY_HEADERS)

# 4. Dynamic Target Transpilation
set(TRANSPILER_BIN "${AROS_TRANSPILER_BIN}")
set(GENERATED_TARGETS_CMAKE "${CMAKE_BINARY_DIR}/generated_targets.cmake")

aros_path_is_executable("${TRANSPILER_BIN}" _aros_transpiler_executable)
if(NOT _aros_transpiler_executable)
    message(FATAL_ERROR
        "The AROS engine requires the executable aros-transpiler at ${TRANSPILER_BIN}. "
        "Install a complete aros-tools release, or set AROS_RUST_TOOLS_DIR / "
        "AROS_TRANSPILER_BIN explicitly.")
endif()

message(STATUS "⚡ AROS engine: Running Rust aros-transpiler on mmakefile tree...")
aros_native_transpiler_arguments(_aros_native_transpiler_args)
if(AROS_ENABLE_MMU)
    set(_aros_transpiler_use_mmu "1")
else()
    set(_aros_transpiler_use_mmu "0")
endif()
set(_aros_inventory_prepare_args "")
if(AROS_NATIVE_BUILD_CONTRACT OR AROS_NATIVE_CONSUMER_CONTRACT)
    list(APPEND _aros_inventory_prepare_args "--source-inventory-only")
endif()
execute_process(
    COMMAND "${TRANSPILER_BIN}"
            ${_aros_inventory_prepare_args}
            ${_aros_native_transpiler_args}
            "--source-dir" "${AROS_SOURCE_DIR}"
            "--output" "${GENERATED_TARGETS_CMAKE}"
            "--ports-dir" "${AROS_PORTS_DIR}"
            "--cpu" "${AROS_TARGET_CPU}"
            "--platform" "${AROS_TARGET_PLATFORM}"
            "--family" "${AROS_TARGET_FAMILY}"
            "--variant" "${AROS_TARGET_VARIANT}"
            "--bootloader" "${AROS_TARGET_BOOTLOADER}"
            "--toolchain" "${AROS_TOOLCHAIN}"
            "--cpu32" "${AROS_TARGET_CPU32}"
            "--use-mmu" "${_aros_transpiler_use_mmu}"
            "--float-abi" "${GCC_CONFIG_FLOAT_ABI}"
            "--mesa-version" "${AROS_MESA_VERSION}"
            "--target-llvm-ver" "${AROS_TARGET_LLVM_VER}"
            "--target-llvm-runtimes-style" "${AROS_TARGET_LLVM_RUNTIMES_STYLE}"
            "--target-rust" "${AROS_TARGET_RUST}"
            "--target-rust-ver" "${AROS_TARGET_RUST_VER}"
            "--target-gcc-ver" "${AROS_GNU_GCC_VERSION}"
            "--target-binutils-ver" "${AROS_GNU_BINUTILS_VERSION}"
            "--build-dir" "${CMAKE_BINARY_DIR}"
    RESULT_VARIABLE TRANSPILER_RES
    ERROR_VARIABLE _aros_transpiler_error
)
set(_aros_source_inventory_manifest
    "${CMAKE_BINARY_DIR}/generated_targets.source-inventory.cmake")
if(NOT TRANSPILER_RES EQUAL 0 OR NOT EXISTS "${_aros_source_inventory_manifest}" OR
   (NOT AROS_NATIVE_BUILD_CONTRACT AND NOT AROS_NATIVE_CONSUMER_CONTRACT AND
    NOT EXISTS "${GENERATED_TARGETS_CMAKE}"))
    message(FATAL_ERROR
        "AROS engine: source inventory preparation failed (${TRANSPILER_RES}): "
        "${_aros_source_inventory_manifest}.\n${_aros_transpiler_error}")
endif()

# A Make wildcard below PORTSDIR cannot be turned into compilation units until
# its archive has been unpacked. The same applies to exact transitive header
# ownership when the public and private headers both live in fetched trees. The
# first pass writes only owning fetch declarations, never a partial build graph.
# Materialise inventories, then require the full export before including a graph.
include("${_aros_source_inventory_manifest}")
if(AROS_SOURCE_INVENTORY_FETCH_COUNT GREATER 0)
    math(EXPR _aros_source_inventory_last
        "${AROS_SOURCE_INVENTORY_FETCH_COUNT} - 1")
    foreach(_index RANGE 0 ${_aros_source_inventory_last})
        aros_fetch_source_inventory(
            NAME "${AROS_SOURCE_INVENTORY_FETCH_${_index}_NAME}"
            ARCHIVE "${AROS_SOURCE_INVENTORY_FETCH_${_index}_ARCHIVE}"
            SUFFIXES "${AROS_SOURCE_INVENTORY_FETCH_${_index}_SUFFIXES}"
            ORIGINS "${AROS_SOURCE_INVENTORY_FETCH_${_index}_ORIGINS}"
            CHECKSUMS "${AROS_SOURCE_INVENTORY_FETCH_${_index}_CHECKSUMS}"
            NORMALIZATION "${AROS_SOURCE_INVENTORY_FETCH_${_index}_NORMALIZATION}"
            NORMALIZED_SIZE "${AROS_SOURCE_INVENTORY_FETCH_${_index}_NORMALIZED_SIZE}"
            LOCATION "${AROS_SOURCE_INVENTORY_FETCH_${_index}_LOCATION}"
            DESTINATION "${AROS_SOURCE_INVENTORY_FETCH_${_index}_DESTINATION}"
            BASE "${AROS_SOURCE_INVENTORY_FETCH_${_index}_BASE}"
            PATCH_ORIGINS "${AROS_SOURCE_INVENTORY_FETCH_${_index}_PATCH_ORIGINS}"
            PATCHES "${AROS_SOURCE_INVENTORY_FETCH_${_index}_PATCHES}")
    endforeach()
endif()
if(AROS_NATIVE_BUILD_CONTRACT OR AROS_NATIVE_CONSUMER_CONTRACT OR
   AROS_SOURCE_INVENTORY_FETCH_COUNT GREATER 0)
    execute_process(
        COMMAND "${TRANSPILER_BIN}"
                ${_aros_native_transpiler_args}
                "--source-dir" "${AROS_SOURCE_DIR}"
                "--output" "${GENERATED_TARGETS_CMAKE}"
                "--ports-dir" "${AROS_PORTS_DIR}"
                "--cpu" "${AROS_TARGET_CPU}"
                "--platform" "${AROS_TARGET_PLATFORM}"
                "--family" "${AROS_TARGET_FAMILY}"
                "--variant" "${AROS_TARGET_VARIANT}"
                "--bootloader" "${AROS_TARGET_BOOTLOADER}"
                "--toolchain" "${AROS_TOOLCHAIN}"
                "--cpu32" "${AROS_TARGET_CPU32}"
                "--use-mmu" "${_aros_transpiler_use_mmu}"
                "--float-abi" "${GCC_CONFIG_FLOAT_ABI}"
                "--mesa-version" "${AROS_MESA_VERSION}"
                "--target-llvm-ver" "${AROS_TARGET_LLVM_VER}"
                "--target-llvm-runtimes-style" "${AROS_TARGET_LLVM_RUNTIMES_STYLE}"
                "--target-rust" "${AROS_TARGET_RUST}"
                "--target-rust-ver" "${AROS_TARGET_RUST_VER}"
                "--target-gcc-ver" "${AROS_GNU_GCC_VERSION}"
                "--target-binutils-ver" "${AROS_GNU_BINUTILS_VERSION}"
                "--build-dir" "${CMAKE_BINARY_DIR}"
        RESULT_VARIABLE TRANSPILER_RES
        ERROR_VARIABLE _aros_transpiler_error)
    if(NOT TRANSPILER_RES EQUAL 0 OR NOT EXISTS "${GENERATED_TARGETS_CMAKE}")
        message(FATAL_ERROR
            "AROS engine: transpiler failed after fetching source inventories "
            "(${TRANSPILER_RES}).\n${_aros_transpiler_error}")
    endif()
    include("${_aros_source_inventory_manifest}")
    if(AROS_SOURCE_INVENTORY_FETCH_COUNT GREATER 0)
        message(FATAL_ERROR
            "Fetched source inventories remain unresolved after the second transpiler pass")
    endif()
endif()

# What produced the file above, recorded so the run can be repeated outside
# CMake: `aros golden` replays this argv with a different --output to compare a
# changed transpiler against a captured baseline. The scoped arguments are
# derived during configuration, and they change the output, so a golden run
# that re-derived them would not be comparing the same run. OPEN-POINTS 13.
#
# The argv is written out twice rather than expanded from one list, because an
# unquoted CMake list discards its empty elements when it expands into a
# command, and three of these values are legitimately empty: `--variant ""` is
# how the transpiler is told "the ordinary variant". `aros golden capture`
# checks the record end to end by comparing its own first run against the file
# this run just wrote, so a record that drifts from the call is reported rather
# than trusted.
set(_aros_transpiler_record
    ${_aros_native_transpiler_args}
    "--source-dir" "${AROS_SOURCE_DIR}"
    "--output" "${GENERATED_TARGETS_CMAKE}"
    "--ports-dir" "${AROS_PORTS_DIR}"
    "--cpu" "${AROS_TARGET_CPU}"
    "--platform" "${AROS_TARGET_PLATFORM}"
    "--family" "${AROS_TARGET_FAMILY}"
    "--variant" "${AROS_TARGET_VARIANT}"
    "--bootloader" "${AROS_TARGET_BOOTLOADER}"
    "--toolchain" "${AROS_TOOLCHAIN}"
    "--cpu32" "${AROS_TARGET_CPU32}"
    "--use-mmu" "${_aros_transpiler_use_mmu}"
    "--float-abi" "${GCC_CONFIG_FLOAT_ABI}"
    "--mesa-version" "${AROS_MESA_VERSION}"
    "--target-llvm-ver" "${AROS_TARGET_LLVM_VER}"
    "--target-llvm-runtimes-style" "${AROS_TARGET_LLVM_RUNTIMES_STYLE}"
    "--target-rust" "${AROS_TARGET_RUST}"
    "--target-rust-ver" "${AROS_TARGET_RUST_VER}"
    "--target-gcc-ver" "${AROS_GNU_GCC_VERSION}"
    "--target-binutils-ver" "${AROS_GNU_BINUTILS_VERSION}"
    "--build-dir" "${CMAKE_BINARY_DIR}")
string(REPLACE ";" "\n" _aros_transpiler_invocation "${_aros_transpiler_record}")
file(WRITE "${GENERATED_TARGETS_CMAKE}.invocation"
    "${_aros_transpiler_invocation}\n")
include("${AROS_CMAKE_ENGINE_DIR}/DefaultLinkSet.cmake")
include("${AROS_CMAKE_ENGINE_DIR}/BinaryObjects.cmake")
include("${AROS_CMAKE_ENGINE_DIR}/ObjectArrays.cmake")
include("${AROS_CMAKE_ENGINE_DIR}/KickstartObjects.cmake")
include("${AROS_CMAKE_ENGINE_DIR}/CoreLink.cmake")
include("${AROS_CMAKE_ENGINE_DIR}/StandaloneLink.cmake")
include("${AROS_CMAKE_ENGINE_DIR}/HostGeneratedHeaders.cmake")
include("${GENERATED_TARGETS_CMAKE}")
aros_resolve_legacy_headers()

# Validate the actual owner after registering the transpiled include rules.
if(NOT IS_DIRECTORY "${_acpica_subset}" AND
   EXISTS "${AROS_SOURCE_DIR}/arch/all-native/acpica/include/acpica.h")
    get_property(_provider GLOBAL PROPERTY AROS_HEADER_TREE_acpica)
    if(NOT _provider OR NOT TARGET "${_provider}")
        message(WARNING "No staged header provider for acpica/actypes.h")
    else()
        foreach(_consumer IN ITEMS kernel-kernel kernel-kernel-objs)
            if(TARGET "${_consumer}")
                add_dependencies("${_consumer}" "${_provider}")
            endif()
        endforeach()
    endif()
endif()

# The classic demos-images-setup rule lives in a hand-written mmakefile rather
# than an mmakefile.src declaration. Bind its exact generated headers to the
# consumer before Ninja is allowed to compile demowin.c.
include("${AROS_CMAKE_ENGINE_DIR}/DemosImages.cmake")
aros_add_demos_images()
include("${AROS_CMAKE_ENGINE_DIR}/Mesa26Runtime.cmake")
aros_configure_mesa26_runtime()
include("${AROS_CMAKE_ENGINE_DIR}/RuntimeProbes.cmake")

# Compiler depfiles cannot express the producer of a header which was absent
# when compilation started. Once the complete generated graph exists, attach
# ordinary source consumers to the %copy_includes owners they reference.
_aros_attach_source_header_dependencies()

# Warnings as errors apply to AROS-owned code, not to fetched Port sources.
_aros_relax_port_warning_policy()

# The target compiler's spec appends a default set of archives to every link,
# and our rule invokes ld.lld directly, so nothing else would. This runs here
# because generated_targets.cmake creates both the archives and the artefacts
# that consume them.
aros_apply_default_link_set()

# Architecture overrides that resolved to no file at all.
aros_report_arch_override_gaps()

# %rule_link_binary declarations this configuration could not build.
aros_report_binary_object_gaps()
aros_report_object_array_gaps()

# Kickstart members that could not get their own object.
aros_report_kickstart_gaps()

# Programs that are standalone executables rather than AROS modules.
aros_finalize_standalone_links()

# Companion-CPU archives can include headers written by host tools. Their
# declarations are discovered in either order, so bind them after the complete
# generated graph has been included.
aros_attach_host_header_dependencies()

# Host-tool headers that could not be generated.
aros_report_host_header_gaps()

# Legacy graphs use bootstrap objects outside the generated declarations.
# Native graphs instead bind source-owned roles before creating consumers;
# these legacy aggregate adapters do not add or guess native producers.
if(AROS_CROSS_TOOLCHAIN_ROOT)
    aros_bind_cxx_startup_target("linklibs-startup")
endif()
aros_bind_c_startup_target("linklibs-startup")

# The universal SDK deliberately exposes hostlib.resource's public API even
# when the selected runtime is not a hosted one. `rom/mmakefile.src` puts this
# exact includes target in `includes-generate`; without it, WinDebug and other
# source-tree consumers encounter a missing proto/hostlib.h long after the
# relevant generated-header rule was discarded by architecture filtering.
# A hosted profile declares hostlib.resource itself, and since that module
# owns its ABI it already materialises these headers; then only the
# includes-generate edge is added here, as for icon.library below.
if(TARGET "includes-generate")
    if(NOT TARGET "kernel-hostlib-includes-generated")
        if(NOT TARGET "kernel-hostlib-includes")
            add_custom_target("kernel-hostlib-includes")
        endif()
        aros_materialize_genmodule_headers(
            NAME kernel-hostlib-includes-generated
            OWNER kernel-hostlib-includes
            CONFIG "arch/all-hosted/hostlib/hostlib.conf"
            MODULE hostlib
            MODTYPE resource
            INCLUDE_NAME hostlib)
        _aros_register_genmodule_public_includes("kernel-hostlib-includes")
    endif()
    aros_add_target_dependency("includes-generate" "kernel-hostlib-includes")
endif()

# icon.library and Wanderer's private Icon MUI class share a .conf stem.
# BootstrapSDK intentionally withholds ambiguous shared headers; the legacy
# `includes` closure selects icon.library for linklibs-amiga. Materialise that
# exact declaration as the real producer rather than letting configure-time
# traversal order decide the SDK API.
# Since every modtype=library module builds its client archive, icon.library's
# own ABI support already materialises this exact declaration. Keep the
# special case only for the configurations where it does not.
if(TARGET "workbench-libs-icon-includes" AND
   NOT TARGET "workbench-libs-icon-includes-generated")
    aros_materialize_genmodule_headers(
        NAME workbench-libs-icon-includes-generated
        OWNER workbench-libs-icon-includes
        CONFIG "${AROS_SOURCE_DIR}/workbench/libs/icon/icon.conf"
        MODULE icon
        MODTYPE library
        INCLUDE_NAME icon)
endif()

# libpng's historical build rewrites a fetched prebuilt header before
# linklibs-png-nostdio compiles. It is a real SDK-only output rather than a
# configure-time placeholder, so retain its fetch ordering.
if(TARGET "libpng-fetch" OR TARGET "workbench-libs-png-generated")
    if(NOT TARGET "libpng-fetch" OR
       NOT TARGET "workbench-libs-png-generated")
        message(FATAL_ERROR
            "libpng pnglibconf staging requires both generated targets")
    endif()
    include("${AROS_CMAKE_ENGINE_DIR}/PngLibconf.cmake")
    aros_stage_pnglibconf(
        NAME workbench-libs-png-generated-pnglibconf
        FETCH_TARGET libpng-fetch
        OWNER workbench-libs-png-generated
        PORTS_DIR "${AROS_PORTS_DIR}"
        SDK_INCLUDE_DIR "${AROS_SDK_INCLUDE_DIR}")
endif()

# FreeType publishes its ordinary SDK headers via %copy_includes, but replaces
# ftoption.h with the target's configuration before the aggregate `includes`
# target can satisfy any FreeType consumer.  Keep the historic generated
# header as a fetch-dependent output; using the port source as an include path
# would accidentally expose FreeType's unconfigured defaults.
if(TARGET "freetype2-fetch" OR TARGET "workbench-libs-freetype-genincludes")
    if(NOT TARGET "freetype2-fetch" OR
       NOT TARGET "workbench-libs-freetype-genincludes")
        message(FATAL_ERROR
            "FreeType option staging requires both generated targets")
    endif()
    include("${AROS_CMAKE_ENGINE_DIR}/FreetypeOptions.cmake")
    # The ordinary and module FreeType link libraries compile the configured
    # FreeType sources directly.  The demos' ftcommon library independently
    # includes freetype/freetype.h before either final demo program exists.
    # Bind every direct compiler consumer, rather than relying on the
    # aggregate `includes`/`linklibs` siblings to happen to finish first.
    aros_stage_freetype_options(
        NAME workbench-libs-freetype-genincludes-ftoption
        FETCH_TARGET freetype2-fetch
        OWNER workbench-libs-freetype-genincludes
        CONSUMERS
            workbench-libs-freetype-linklib
            workbench-libs-freetype-module-linklib
            test-freetype-lib-ftcommon
        INPUT "${AROS_PORTS_DIR}/freetype2/freetype-2.14.3/include/freetype/config/ftoption.h"
        OUTPUT "${AROS_SDK_INCLUDE_DIR}/freetype/config/ftoption.h")
endif()

# libde265 and libheif both configure private version headers after fetching
# their immutable ports.  The generated `*-genfiles` meta targets are only
# aggregate identities; make their real headers explicit so direct CMake/Ninja
# consumers cannot race the port fetch or compile against an absent template
# output.
if(TARGET "linklibs-de265-fetch" OR
   TARGET "datatypes-heic-linklibs-de265-genfiles")
    if(NOT TARGET "linklibs-de265-fetch" OR
       NOT TARGET "datatypes-heic-linklibs-de265-genfiles")
        message(FATAL_ERROR
            "libde265 version-header staging requires its fetch and genfiles targets")
    endif()
    include("${AROS_CMAKE_ENGINE_DIR}/HeicVersionHeaders.cmake")
    aros_stage_heic_version_header(
        NAME datatypes-heic-linklibs-de265-version-header
        FETCH_TARGET linklibs-de265-fetch
        OWNER datatypes-heic-linklibs-de265-genfiles
        KIND DE265
        INPUT "libde265/de265-version.h.in"
        OUTPUT "${AROS_GEN_DIR}/workbench/classes/datatypes/heic/libde265/de265-version.h")
endif()

if(TARGET "linklibs-heif-fetch" OR
   TARGET "datatypes-heic-linklibs-heif-genfiles")
    if(NOT TARGET "linklibs-heif-fetch" OR
       NOT TARGET "datatypes-heic-linklibs-heif-genfiles")
        message(FATAL_ERROR
            "libheif version-header staging requires its fetch and genfiles targets")
    endif()
    include("${AROS_CMAKE_ENGINE_DIR}/HeicVersionHeaders.cmake")
    aros_stage_heic_version_header(
        NAME datatypes-heic-linklibs-heif-version-header
        FETCH_TARGET linklibs-heif-fetch
        OWNER datatypes-heic-linklibs-heif-genfiles
        KIND HEIF
        INPUT "libheif/api/libheif/heif_version.h.in"
        OUTPUT "${AROS_GEN_DIR}/workbench/classes/datatypes/heic/libheif/heif_version.h")
endif()

# The GRUB2 host-tool lanes above produce the real BIOS and EFI generators,
# but the historic ISO recipe's asset staging is a separate, output-producing
# build/media step. A source-selected SDK consumer uses the same profile
# selectors without owning that build graph, so do not infer build authority
# from the board or host capability alone. Only a freshly revalidated generic
# SDK consumer binding excludes this legacy fallback; ordinary builds retain
# the fail-closed concrete-lane checks below.
function(_aros_grub_iso_assets_fallback_required out_required)
    set(_aros_sdk_consumer_selection FALSE)
    if(AROS_NATIVE_CONSUMER_CONTRACT OR AROS_NATIVE_CONSUMER_CONTRACT_VALIDATED)
        if(NOT COMMAND _aros_native_source_selection_validated)
            message(FATAL_ERROR
                "GRUB2 ISO asset staging cannot verify the selected source contract")
        endif()
        _aros_native_source_selection_validated(_aros_source_selected)
        get_property(_aros_consumer_schema GLOBAL PROPERTY
            AROS_NATIVE_CONSUMER_VALIDATED_SCHEMA)
        if(_aros_source_selected AND
           _aros_consumer_schema STREQUAL "aros-sdk-consumer-validation-v1")
            set(_aros_sdk_consumer_selection TRUE)
        endif()
    endif()

    set(_aros_required FALSE)
    if(NOT _aros_sdk_consumer_selection AND
       AROS_TARGET_CPU STREQUAL "x86_64" AND
       AROS_TARGET_PLATFORM STREQUAL "pc" AND
       AROS_GRUB2_HOST_LANES_AVAILABLE)
        foreach(_aros_grub_host_lane IN ITEMS
                grub2-host grub2-efi-host grub2-efi32-host)
            if(NOT TARGET "${_aros_grub_host_lane}")
                message(FATAL_ERROR
                    "GRUB2 ISO asset staging requires ${_aros_grub_host_lane}")
            endif()
        endforeach()
        set(_aros_required TRUE)
    endif()
    set(${out_required} "${_aros_required}" PARENT_SCOPE)
endfunction()

_aros_grub_iso_assets_fallback_required(_aros_stage_legacy_grub_iso)
if(_aros_stage_legacy_grub_iso)
    include("${AROS_CMAKE_ENGINE_DIR}/GrubIsoAssets.cmake")
    aros_stage_grub2_iso_assets(
        MODE x86_64
        BINARY_DIR "${CMAKE_BINARY_DIR}/gen/grub2-iso-assets/x86_64"
        SYS_DIR "${CMAKE_BINARY_DIR}/SYS"
        HOST_PC "${CMAKE_BINARY_DIR}/hosttools/grub2/pc"
        HOST_EFI64 "${CMAKE_BINARY_DIR}/hosttools/grub2/efi-x86_64"
        HOST_EFI32 "${CMAKE_BINARY_DIR}/hosttools/grub2/efi-i386")
    include("${AROS_CMAKE_ENGINE_DIR}/PcBootIso.cmake")
    aros_add_pc_boot_iso()
endif()

# 4a. Configure-time diagnostics accumulated by the CMake target helpers. The
#     report writer sorts and deduplicates stable machine-readable entries and
#     removes an old report when its cause has gone away.
function(_aros_write_property_report property_name report_name description)
    get_property(_entries GLOBAL PROPERTY "${property_name}")
    set(_report "${CMAKE_BINARY_DIR}/${report_name}")
    if(_entries)
        list(SORT _entries)
        list(REMOVE_DUPLICATES _entries)
        list(LENGTH _entries _count)
        string(REPLACE ";" "\n" _body "${_entries}")
        file(WRITE "${_report}" "${_body}\n")
        message(WARNING
            "${_count} ${description} -> ${_report}")
    else()
        file(REMOVE "${_report}")
    endif()
endfunction()

_aros_write_property_report(
    AROS_ICON_OUTPUT_CONFLICTS
    "generated_targets.icon-output-conflicts.txt"
    "icon output conflict(s); the first declaration is used")
_aros_write_property_report(
    AROS_ICON_MISSING_INPUTS
    "generated_targets.missing-icon-inputs.txt"
    "missing icon input(s)")
_aros_write_property_report(
    AROS_ICON_MISSING_HOST_TOOL
    "generated_targets.missing-icon-host-tool.txt"
    "icon declaration(s) without a usable host ilbmtoicon")
_aros_write_property_report(
    AROS_SKIPPED_SOURCE_LANGUAGE_LANES
    "generated_targets.skipped-source-languages.txt"
    "source-language lane(s) skipped")
_aros_write_property_report(
    AROS_EMPTY_CONCRETE_TARGETS
    "generated_targets.empty-concrete-targets.txt"
    "concrete declaration(s) resolved to zero sources")
_aros_write_property_report(
    AROS_MISSING_SOURCES
    "generated_targets.missing-sources.txt"
    "declared source(s) that resolved to no file")

get_property(_icon_targets GLOBAL PROPERTY AROS_ICON_TARGETS)
get_property(_icon_outputs GLOBAL PROPERTY AROS_ICON_OUTPUTS)
if(_icon_targets)
    list(REMOVE_DUPLICATES _icon_targets)
    list(LENGTH _icon_targets _n_icon_targets)
else()
    set(_n_icon_targets 0)
endif()
if(_icon_outputs)
    list(REMOVE_DUPLICATES _icon_outputs)
    list(LENGTH _icon_outputs _n_icon_outputs)
else()
    set(_n_icon_outputs 0)
endif()
if(_n_icon_targets OR _n_icon_outputs)
    message(STATUS
        "🖼️  AROS engine: ${_n_icon_targets} icon target(s), "
        "${_n_icon_outputs} unique .info output rule(s)")
endif()

# A parallel build of includes and linklibs must respect the same ordering
# as native Make. Order the actual compile targets, not only their aggregates.
if(TARGET ports-includes)
    get_property(_consumers GLOBAL PROPERTY AROS_SDK_CONSUMERS)
    list(REMOVE_DUPLICATES _consumers)
    foreach(_consumer IN LISTS _consumers)
        add_dependencies("${_consumer}" ports-includes)
    endforeach()
endif()

# 4b. Attach the generated headers recorded in GeneratedHeaders.cmake to the
#     targets that include them. Done here because the targets only exist once
#     generated_targets.cmake has run.
get_property(_gen_header_deps GLOBAL PROPERTY AROS_GENERATED_HEADER_DEPS)
set(_gen_header_missing "")
foreach(_pair IN LISTS _gen_header_deps)
    string(FIND "${_pair}" "|" _sep)
    if(_sep LESS 0)
        continue()
    endif()
    string(SUBSTRING "${_pair}" 0 ${_sep} _tgt)
    math(EXPR _rest "${_sep} + 1")
    string(SUBSTRING "${_pair}" ${_rest} -1 _hdr)

    if(NOT TARGET ${_tgt})
        # The module is not part of this target's build; nothing to attach to.
        continue()
    endif()

    get_filename_component(_hdr_name "${_hdr}" NAME)
    string(MAKE_C_IDENTIFIER "${_tgt}-${_hdr_name}" _stamp)
    if(NOT TARGET gen-${_stamp})
        add_custom_target(gen-${_stamp} DEPENDS "${_hdr}")
    endif()
    add_dependencies(${_tgt} gen-${_stamp})
    # The module's own sources are compiled into several targets (module, link
    # library, kernel object); each carries the same dependency.
    foreach(_suffix linklib kobj objs)
        if(TARGET ${_tgt}-${_suffix})
            add_dependencies(${_tgt}-${_suffix} gen-${_stamp})
        endif()
    endforeach()
endforeach()

# 4c. Targets excluded from `all` because their sources belong to another
#     architecture. Reported, not silent: the count is how many declarations
#     this configuration deliberately does not build.
get_property(_foreign GLOBAL PROPERTY AROS_FOREIGN_ARCH_TARGETS)
if(_foreign)
    list(LENGTH _foreign _n_foreign)
    set(_foreign_report "${CMAKE_BINARY_DIR}/generated_targets.foreign-arch-targets.txt")
    string(REPLACE ";" "\n" _foreign_body "${_foreign}")
    file(WRITE "${_foreign_report}" "${_foreign_body}\n")
    message(STATUS
        "🚫 AROS engine: ${_n_foreign} target(s) kept out of `all` (other architecture) -> "
        "${_foreign_report}")
else()
    # Removed when empty. A report left behind outlives its cause and the next
    # reader takes it for the current state.
    file(REMOVE "${CMAKE_BINARY_DIR}/generated_targets.foreign-arch-targets.txt")
endif()

# 5. Report what SDK header staging produced (populated while including
#    generated_targets.cmake above).
get_property(_staged GLOBAL PROPERTY AROS_STAGED_HEADERS)
get_property(_empty GLOBAL PROPERTY AROS_STAGED_RULES_EMPTY)
message(STATUS "📥 AROS engine: staged ${_staged} SDK header(s); ${_empty} staging rule(s) matched nothing")

# Hand-written header staging rules nobody has accounted for. Treated as a
# warning rather than a note: an unhandled rule means a header silently never
# reaches the SDK, which surfaces far away from its cause.
get_property(_adhoc_unknown GLOBAL PROPERTY AROS_ADHOC_HEADERS_UNKNOWN)
if(_adhoc_unknown)
    list(LENGTH _adhoc_unknown _n_adhoc)
    string(REPLACE ";" "\n    " _adhoc_pretty "${_adhoc_unknown}")
    message(WARNING
        "${_n_adhoc} hand-written header staging rule(s) have no static CMake counterpart.\n"
        "Add an aros_stage_header() call and list the target in "
        "AROS_ADHOC_HEADERS_HANDLED, or record it in "
        "AROS_ADHOC_HEADERS_OUT_OF_SCOPE (both in cmake/AROS.cmake):\n"
        "    ${_adhoc_pretty}")
endif()

# 5b. Uninitialised git submodules. Several build inputs live in submodules,
#     notably the translation catalogues under rom/*/catalogs: rom/dos's
#     dos.cd is the source both errorlist.h and strings.h are generated from,
#     so without it dos.library does not compile. That failure shows up as an
#     undeclared MSG_STRING_* identifier, which says nothing about its cause,
#     hence the check here.
find_package(Git QUIET)
if(GIT_FOUND AND EXISTS "${AROS_SOURCE_DIR}/.gitmodules")
    execute_process(
        COMMAND "${GIT_EXECUTABLE}" submodule status
        WORKING_DIRECTORY "${AROS_SOURCE_DIR}"
        OUTPUT_VARIABLE _submodule_status
        ERROR_QUIET
        OUTPUT_STRIP_TRAILING_WHITESPACE)
    string(REPLACE "\n" ";" _submodule_lines "${_submodule_status}")
    set(_submodules_missing "")
    foreach(_line IN LISTS _submodule_lines)
        # A leading "-" marks a submodule that is not checked out.
        if(_line MATCHES "^-[0-9a-f]+ +(.+)$")
            list(APPEND _submodules_missing "${CMAKE_MATCH_1}")
        endif()
    endforeach()
    if(_submodules_missing)
        list(LENGTH _submodules_missing _n_submodules)
        set(_submodule_report
            "${CMAKE_BINARY_DIR}/generated_targets.uninitialised-submodules.txt")
        string(REPLACE ";" "\n" _submodule_body "${_submodules_missing}")
        file(WRITE "${_submodule_report}" "${_submodule_body}\n")
        message(WARNING
            "${_n_submodules} git submodule(s) are not checked out, so their "
            "files are absent from the source tree. Anything generated from "
            "them fails to build, with an error that points at the consumer "
            "rather than the missing input. Run\n"
            "    git submodule update --init --recursive\n"
            "or initialise individual paths. Full list:\n"
            "    ${_submodule_report}")
    else()
        file(REMOVE
            "${CMAKE_BINARY_DIR}/generated_targets.uninitialised-submodules.txt")
    endif()
endif()

# 5d. Header staging skipped because it belongs to another architecture.
get_property(_foreign_staging GLOBAL PROPERTY AROS_STAGING_FOREIGN_ARCH)
if(_foreign_staging)
    list(LENGTH _foreign_staging _n_fs)
    message(STATUS
        "🚫 AROS engine: ${_n_fs} header staging rule(s) skipped (other architecture)")
endif()

# 5c. `ninja verify` compares what we emitted against the historic build's own
#     macro expansion. Not part of `all`: it shells out to genmf for every
#     mmakefile, which takes about half a minute on a cold cache.
find_program(AROS_PYTHON3 NAMES python3)
if(AROS_PYTHON3 AND EXISTS "${AROS_VERIFY_BIN}")
    add_custom_target(verify
        COMMAND "${AROS_VERIFY_BIN}"
                --source "${AROS_SOURCE_DIR}"
                --generated "${GENERATED_TARGETS_CMAKE}"
                --work "${CMAKE_BINARY_DIR}/verify"
                --build-dir "${CMAKE_BINARY_DIR}"
                --cpu "${AROS_TARGET_CPU}"
                --platform "${AROS_TARGET_PLATFORM}"
                --toolchain "${AROS_TOOLCHAIN}"
                --bootloader "${AROS_TARGET_BOOTLOADER}"
        COMMENT "Comparing transpiled targets against the genmf expansion"
        USES_TERMINAL
        VERBATIM)
    add_custom_target(verify-report
        COMMAND "${AROS_VERIFY_BIN}"
                --source "${AROS_SOURCE_DIR}"
                --generated "${GENERATED_TARGETS_CMAKE}"
                --work "${CMAKE_BINARY_DIR}/verify"
                --build-dir "${CMAKE_BINARY_DIR}"
                --cpu "${AROS_TARGET_CPU}"
                --platform "${AROS_TARGET_PLATFORM}"
                --toolchain "${AROS_TOOLCHAIN}"
                --bootloader "${AROS_TARGET_BOOTLOADER}"
                --no-gate
        COMMENT "Same comparison, reporting only"
        USES_TERMINAL
        VERBATIM)
endif()

# 6. Aggregate target for the third-party fetches declared via %fetch. Not part
#    of `all`: fetching reaches out to the network and stays explicit.
get_property(_fetch_targets GLOBAL PROPERTY AROS_FETCH_TARGETS)
if(_fetch_targets)
    add_custom_target(fetch-ports DEPENDS ${_fetch_targets})
    list(LENGTH _fetch_targets _n_fetch)
    message(STATUS "🌐 AROS engine: ${_n_fetch} third-party fetch target(s); run 'ninja fetch-ports' to download")
endif()

# 7. Kickstart packages. Must come after generated_targets.cmake, because the
#    package definitions reference the transpiled module targets.
include("${AROS_CMAKE_ENGINE_DIR}/Kickstart.cmake")

# 8. Symbol audit. Answers the one question a green build cannot: whether a
#    module has any undefined symbols left, and so any chance of loading.
include("${AROS_CMAKE_ENGINE_DIR}/SymbolAudit.cmake")

# 8. Explicit, opt-in roots for the boot core and distribution closure. These
#    are deliberately separate from `all`: broadening the default build would
#    hide rather than expose the remaining direct-recipe/output gaps.
include("${AROS_CMAKE_ENGINE_DIR}/RootTargets.cmake")

# 9. Raspberry Pi boot payload. This is deliberately after Kickstart: the
#    Pi image embeds the core ELF and the Pi BSP package generated from the
#    transpiled target graph.
include("${AROS_CMAKE_ENGINE_DIR}/RaspberryPi.cmake")

# 10. OpenSBI/UEFI removable-media payload for reviewed RISC-V boards.
include("${AROS_CMAKE_ENGINE_DIR}/OpenSbiUefi.cmake")

# Compare every concrete declaration against a freshly generated upstream
# libdefs header. This is a build target rather than a configure-time glob: in
# an incremental tree the old reference files may exist but be stale.
aros_add_libdefs_audit_target()

# Match MetaMake's configured default invocation for classic graphs. A
# validated native selection may export only SDK producers without the AROS
# product root; retain the strict classic closure whenever that root is present.
aros_limit_all_for_selected_source_graph(AROS)

if(AROS_NATIVE_BUILD_CONTRACT)
    # Use canonical source module/archive identities, never a board-name map
    # or an already linked Make payload. Each source group compiles afresh,
    # then passes through its source-shaped collected/localized KOBJ link.
    include("${AROS_CMAKE_ENGINE_DIR}/SourceNativeKobj.cmake")
    set(_native_runtime_names "")
    foreach(_resource IN LISTS AROS_NATIVE_BUILD_CORE_RESOURCES)
        list(APPEND _native_runtime_names "${_resource}.resource")
    endforeach()
    foreach(_library IN LISTS AROS_NATIVE_BUILD_CORE_LIBRARIES)
        list(APPEND _native_runtime_names "${_library}.library")
    endforeach()
    foreach(_device IN LISTS AROS_NATIVE_BUILD_CORE_DEVICES)
        list(APPEND _native_runtime_names "${_device}.device")
    endforeach()
    aros_resolve_native_core_modules(_native_core_modules ${_native_runtime_names})
    aros_resolve_native_core_linklibs(_native_core_linklibs
        ${AROS_NATIVE_BUILD_CORE_LINK_LIBRARIES})
    aros_path_is_executable("${AROS_VERIFY_BIN}" _native_verify_executable)
    if(NOT _native_verify_executable)
        message(FATAL_ERROR "Native core requires the owned aros-verify executable")
    endif()
    aros_resolve_direct_collector(_native_collector)
    foreach(_module IN LISTS _native_core_modules)
        aros_add_source_native_kobj(NAME "${_module}-native-kobj"
            OWNER "${_module}"
            OUTPUT "${AROS_BOOT_ARCH_DIR}/kobjs/${_module}.o"
            LINKER "${AROS_LINKER_BIN}" COLLECTOR "${_native_collector}"
            NM "${CMAKE_NM}" OBJCOPY "${CMAKE_OBJCOPY}"
            LIBDIR "${AROS_DEVELOPER_LIB_DIR}")
    endforeach()
    set(_binary_args "")
    if(AROS_NATIVE_BUILD_MEDIA_APPLICATION_SLOTS)
        set(_binary_target "native-binary-${AROS_TARGET_PROFILE}")
        aros_add_native_binary_object(
            NAME "${_binary_target}" PRODUCER "${AROS_NATIVE_BUILD_PACKAGE_TARGET}"
            PACKAGE "${AROS_CORE_BINARY_PACKAGE}" OUTPUT "${AROS_CORE_BINARY_OBJECT}"
            OBJCOPY "${CMAKE_OBJCOPY}" FORMAT "${AROS_CORE_BINARY_FORMAT}"
            ARCH "${AROS_CORE_BINARY_ARCH}" SECTION "${AROS_CORE_BINARY_SECTION}"
            RECIPE "${AROS_SOURCE_DIR}/${AROS_NATIVE_BUILD_CORE_RECIPE}")
        set(_binary_args BINARY_TARGET "${_binary_target}")
    elseif(DEFINED AROS_CORE_BINARY_OBJECT)
        message(FATAL_ERROR "Unexpected binary input for a split native core")
    endif()
    aros_add_native_core(
        ${_binary_args}
        NAME "native-core-link-${AROS_TARGET_PROFILE}"
        OUTPUT "${AROS_BOOT_ARCH_DIR}/core.elf"
        LINKER_SCRIPT "${AROS_SOURCE_DIR}/${AROS_NATIVE_BUILD_CORE_LINKER_SCRIPT}"
        MODULES ${_native_core_modules}
        LINKLIBS ${_native_core_linklibs}
        BUILTINS "${AROS_CROSS_TOOLCHAIN_BUILTINS_ARCHIVE}"
        LINKER "${AROS_LINKER_BIN}")
    set(_native_core_report "${AROS_BOOT_ARCH_DIR}/core.verified.json")
    set(_native_contract_deps "${AROS_NATIVE_BUILD_CONTRACT_PATH}")
    foreach(_input IN LISTS AROS_NATIVE_BUILD_INPUT_PATHS)
        _aros_native_input_root(_input_root "${AROS_SOURCE_DIR}" "${_input}")
        list(APPEND _native_contract_deps "${_input_root}/${_input}")
    endforeach()
    _aros_native_producer_arguments(_native_verify_args)
    _aros_native_input_root(_catalogue_root "${AROS_SOURCE_DIR}" "aros-targets.toml")
    file(RELATIVE_PATH _native_contract_relative "${_catalogue_root}"
        "${AROS_NATIVE_BUILD_CONTRACT_PATH}")
    add_custom_command(
        OUTPUT "${_native_core_report}"
        COMMAND "${CMAKE_COMMAND}" -E rm -f "${_native_core_report}"
        COMMAND "${AROS_VERIFY_BIN}" native-core ${_native_verify_args}
                --source "${AROS_SOURCE_DIR}" --profile "${AROS_TARGET_PROFILE}"
                --contract "${_native_contract_relative}"
                --contract-sha256 "${AROS_NATIVE_BUILD_CONTRACT_SHA256}"
                --toolchain-prefix "${AROS_CROSS_TOOLCHAIN_ROOT}"
                --elf "${AROS_BOOT_ARCH_DIR}/core.elf"
                --report "${_native_core_report}"
        DEPENDS "${AROS_BOOT_ARCH_DIR}/core.elf" "${AROS_VERIFY_BIN}"
                ${_native_contract_deps}
        COMMENT "Verify native core ABI and source-bound SRAM/XIP references"
        VERBATIM)
    add_custom_target("native-core-${AROS_TARGET_PROFILE}" DEPENDS "${_native_core_report}")
    # A native core now requires the owned verifier, never the script named in
    # the data contract. Complete package and locked bootloader gates remain.
endif()

get_property(_outside_default_root GLOBAL PROPERTY
    AROS_OUTSIDE_DEFAULT_ROOT_TARGETS)
if(_outside_default_root)
    list(LENGTH _outside_default_root _outside_default_root_count)
    set(_outside_default_root_report
        "${CMAKE_BINARY_DIR}/generated_targets.outside-default-root.txt")
    string(REPLACE ";" "\n" _outside_default_root_body
        "${_outside_default_root}")
    file(WRITE "${_outside_default_root_report}"
        "${_outside_default_root_body}\n")
    message(STATUS
        "🚧 AROS engine: ${_outside_default_root_count} explicit/manual target(s) "
        "kept out of MetaMake's default AROS closure -> "
        "${_outside_default_root_report}")
else()
    file(REMOVE
        "${CMAKE_BINARY_DIR}/generated_targets.outside-default-root.txt")
endif()

message(STATUS "✅ AROS engine (v0.1.0): configuration complete.")
