# Where this engine's modules are. Set by the engine's CMakeLists.txt in a
# normal configure; derived here so a module included on its own -- which the
# focused CMake fixtures do -- still resolves its siblings.
if(NOT DEFINED AROS_CMAKE_ENGINE_DIR OR "${AROS_CMAKE_ENGINE_DIR}" STREQUAL "")
    set(AROS_CMAKE_ENGINE_DIR "${CMAKE_CURRENT_LIST_DIR}")
endif()
# AROS engine: core CMake module (v0.1.0)
# Modern Multi-Platform Build System for AROS

include(CMakeParseArguments)
include("${CMAKE_CURRENT_LIST_DIR}/CompilerFeatures.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/NestedJobs.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/HostCMake.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/TargetTools.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/NativeConsumerContract.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/ArchitectureMetadata.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/ArchitectureEndpoints.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/ModuleMacroContract.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/ModuleSourceGroups.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/ModuleKobjInputs.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/QuoteIncludes.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/Executable.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/GenmoduleManifest.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/GenmoduleTargets.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/GenmoduleHeaders.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/DirectorySetup.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/GenmoduleHeaderRules.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/GenmoduleWritefilesRules.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/HostCFileGenerator.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/SfdHeaders.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/HostHeaderRules.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/HostHeaderAggregates.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/SdkTextRules.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/SourceTextRules.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/SourceValueRules.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/SourceLiteralTextRules.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/SdkFileCopies.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/SdkAssetRules.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/Origins.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/SystemFiles.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/SdkObjects.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/LiteralObjects.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/AssemblyHeaders.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/SourceArchives.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/ArchiveGuards.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/PythonGenerators.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/Mesa26GalliumCoreAPI.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/TransitiveHeaderBindings.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/SourceInventory.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/LibdefsAudit.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/DefaultBuildClosure.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/RuntimeModuleOutputs.cmake")
# aros_add_program calls aros_standalone_link_wanted, so the module that
# defines it belongs here rather than only in the top-level CMakeLists: a
# fixture that includes AROS.cmake on its own got "Unknown CMake command"
# (OPEN-POINTS 45). include_guard makes the top-level include a no-op.
include("${CMAKE_CURRENT_LIST_DIR}/StandaloneLink.cmake")
# The arch/ subdirectories this configuration may build from. Directory names
# there are <cpu>-<platform> with "all" as a wildcard, plus "native" as a
# pseudo-platform shared by every non-hosted target.
#
# A CPU also admits the ones it is backward compatible with, because AROS
# relies on that: compiler/include/asm/io.h forwards to <asm/i386/io.h> for
# __x86_64__ as well, and arch/x86_64-pc/boot lists kernel-pc-i386-serial and
# kernel-pc-i386-parallel among its BSP modules. Ordered least to most
# specific, since header staging copies in this order and the last write wins.
#
# The same set is used for header staging, the per-target gate, package
# declarations and genmodule's --arch-dirs, so they cannot drift apart.
set(AROS_ARCH_COMPATIBLE_CPUS "${AROS_TARGET_CPU}")
if(AROS_TARGET_CPU STREQUAL "x86_64")
    list(PREPEND AROS_ARCH_COMPATIBLE_CPUS "i386")
elseif(AROS_TARGET_CPU STREQUAL "aarch64")
    list(PREPEND AROS_ARCH_COMPATIBLE_CPUS "arm")
elseif(AROS_TARGET_CPU STREQUAL "riscv64")
    list(PREPEND AROS_ARCH_COMPATIBLE_CPUS "riscv")
endif()

set(AROS_ARCH_SOURCE_DIRS "all-native")
foreach(_cpu IN LISTS AROS_ARCH_COMPATIBLE_CPUS)
    list(APPEND AROS_ARCH_SOURCE_DIRS
        "${_cpu}-all"
        "${_cpu}-native"
        "all-${AROS_TARGET_PLATFORM}"
        "${_cpu}-${AROS_TARGET_PLATFORM}")
endforeach()
list(REMOVE_DUPLICATES AROS_ARCH_SOURCE_DIRS)

# Packages need the narrower set. Sources and headers may come from a
# compatible CPU, but a package belongs to exactly one architecture:
# arch/i386-pc and arch/x86_64-pc both declare $(AROSARCHDIR)/aros-bsp.pkg,
# and only one of them may write it.
set(AROS_ARCH_PACKAGE_DIRS
    "all-native"
    "${AROS_TARGET_CPU}-all"
    "${AROS_TARGET_CPU}-native"
    "all-${AROS_TARGET_PLATFORM}"
    "${AROS_TARGET_CPU}-${AROS_TARGET_PLATFORM}")
list(REMOVE_DUPLICATES AROS_ARCH_PACKAGE_DIRS)

# Through the module path, not a fixed path: a focused fixture supplies its own
# BootstrapSDK stub by putting its directory first in CMAKE_MODULE_PATH. That
# used to work because CMAKE_SOURCE_DIR named the fixture; with the engine
# outside any tree the module path is what expresses it.
list(APPEND CMAKE_MODULE_PATH "${AROS_CMAKE_ENGINE_DIR}")
include(BootstrapSDK)

# Target output directories.  These mirror config/make.cfg.in:97-124 and the
# effective defaults written by genmodule; keeping the complete module layout
# here prevents individual builders from inventing their own approximation of
# the system tree.  genmodule deliberately spells DataTypes with a capital T
# (tools/genmodule/config.c:294-297), despite make.cfg.in's Datatypes spelling.
set(AROS_BUILD_DIR "${CMAKE_BINARY_DIR}")
set(AROS_SYS_DIR "${AROS_BUILD_DIR}/SYS")
set(AROS_BOOT_DIR "${AROS_SYS_DIR}/boot")
set(AROS_BOOT_ARCH_DIR "${AROS_BOOT_DIR}/${AROS_TARGET_PLATFORM}")
set(AROS_C_DIR "${AROS_SYS_DIR}/C")
set(AROS_CLASSES_DIR "${AROS_SYS_DIR}/Classes")
set(AROS_DATATYPES_DIR "${AROS_CLASSES_DIR}/DataTypes")
set(AROS_GADGETS_DIR "${AROS_CLASSES_DIR}/Gadgets")
set(AROS_CLASSIMAGES_DIR "${AROS_CLASSES_DIR}/Images")
set(AROS_ZUNE_CLASSES_DIR "${AROS_CLASSES_DIR}/Zune")
set(AROS_USB_CLASSES_DIR "${AROS_CLASSES_DIR}/USB")
set(AROS_BLUETOOTH_CLASSES_DIR "${AROS_CLASSES_DIR}/Bluetooth")
set(AROS_DEVS_DIR "${AROS_SYS_DIR}/Devs")
set(AROS_RESOURCES_DIR "${AROS_DEVS_DIR}")
set(AROS_DRIVERS_DIR "${AROS_DEVS_DIR}/Drivers")
set(AROS_PRINTERS_DIR "${AROS_DEVS_DIR}/Printers")
set(AROS_FS_DIR "${AROS_SYS_DIR}/L")
set(AROS_LIBS_DIR "${AROS_SYS_DIR}/Libs")
set(AROS_DEVELOPER_DIR "${AROS_SYS_DIR}/Developer")
set(AROS_DEVELOPER_INCLUDE_DIR "${AROS_DEVELOPER_DIR}/include")
set(AROS_DEVELOPER_LIB_DIR "${AROS_DEVELOPER_DIR}/lib")
set(AROS_DEVELOPER_BIN_DIR "${AROS_DEVELOPER_DIR}/bin")
set(AROS_DEVELOPER_MAN1_DIR "${AROS_DEVELOPER_DIR}/man/man1")
set(AROS_DEVELOPER_SDK_DIR "${AROS_DEVELOPER_DIR}/SDK")
set(AROS_DEVELOPER_FD_DIR "${AROS_DEVELOPER_SDK_DIR}/fd")

# genmodule keeps module-private headers outside the shared SDK tree.  This is
# an output-root contract for later generated-file rules as well, so establish
# it in directory scope rather than only inside the bootstrap helper.
set(AROS_GEN_DIR "${CMAKE_BINARY_DIR}/gen")
aros_resolve_sdk_include_root(AROS_SDK_INCLUDE_DIR)
set(AROS_GENINC_DIR "${CMAKE_BINARY_DIR}/GENINCDIR")

# Release compilers intentionally have no producer build directory embedded as
# DEFAULT_SYSROOT.  Match config/features.in's external-toolchain contract:
# every consumer supplies its own Developer tree explicitly.  This path also
# provides cxx-startup.o to the locked direct-ld.lld C++ partial link.
set(AROS_TARGET_SYSROOT "${AROS_DEVELOPER_DIR}")

file(MAKE_DIRECTORY
    "${AROS_BOOT_ARCH_DIR}"
    "${AROS_C_DIR}"
    "${AROS_DATATYPES_DIR}"
    "${AROS_GADGETS_DIR}"
    "${AROS_CLASSIMAGES_DIR}"
    "${AROS_ZUNE_CLASSES_DIR}"
    "${AROS_USB_CLASSES_DIR}"
    "${AROS_BLUETOOTH_CLASSES_DIR}"
    "${AROS_RESOURCES_DIR}"
    "${AROS_DRIVERS_DIR}"
    "${AROS_PRINTERS_DIR}"
    "${AROS_FS_DIR}"
    "${AROS_LIBS_DIR}"
    "${AROS_DEVELOPER_INCLUDE_DIR}"
    "${AROS_DEVELOPER_LIB_DIR}"
    "${AROS_DEVELOPER_FD_DIR}")

# Bootstrap SDK Includes
aros_bootstrap_sdk_includes()

# %rule_link_prog supplies startup.o by default. It is an explicit object,
# not a linker default: aros-collect calls ld.lld directly. Without it a
# program such as Compositor starts at its first unrelated .text function.
# Link templates are constructed while this module is loaded. Native owners
# are declared later by the source graph, but the link-visible SDK paths are
# already part of the program driver contract and cannot be deferred to then.
set(_aros_c_startup_output "${AROS_DEVELOPER_LIB_DIR}/startup.o")
set(_aros_c_detach_output "${AROS_DEVELOPER_LIB_DIR}/detach.o")
set(_aros_cxx_startup_output "${AROS_DEVELOPER_LIB_DIR}/cxx-startup.o")
set(_aros_source_sdk_consumer FALSE)
if(AROS_NATIVE_CONSUMER_CONTRACT OR AROS_NATIVE_CONSUMER_CONTRACT_VALIDATED)
    _aros_native_source_selection_validated(_aros_source_sdk_consumer)
endif()
if(NOT AROS_NATIVE_BUILD_CONTRACT_VALIDATED AND NOT _aros_source_sdk_consumer)
set(_aros_c_startup_source "${AROS_SOURCE_DIR}/compiler/startup/startup.c")
if(NOT EXISTS "${_aros_c_startup_source}")
    message(FATAL_ERROR "AROS program startup source is missing: ${_aros_c_startup_source}")
endif()
set(_aros_c_startup_output "${AROS_DEVELOPER_LIB_DIR}/startup.o")
add_library(aros-c-startup-objects OBJECT EXCLUDE_FROM_ALL
    "${_aros_c_startup_source}")
set_target_properties(aros-c-startup-objects PROPERTIES
    POSITION_INDEPENDENT_CODE OFF)
add_custom_command(
    OUTPUT "${_aros_c_startup_output}"
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different
        "$<TARGET_OBJECTS:aros-c-startup-objects>"
        "${_aros_c_startup_output}"
    DEPENDS "$<TARGET_OBJECTS:aros-c-startup-objects>"
    COMMENT "Publishing startup.o for AROS programs"
    COMMAND_EXPAND_LISTS
    VERBATIM)
add_custom_target(aros-c-startup DEPENDS "${_aros_c_startup_output}")
add_dependencies(aros-c-startup aros-c-startup-objects)
set(AROS_C_STARTUP_TARGET "aros-c-startup")
aros_record_engine_origin("${_aros_c_startup_output}"
    "${AROS_SOURCE_DIR}/compiler/startup/startup.c")

# The native driver adds detach.o for a declared detached program. Keep this
# separate from startup.o: ordinary programs and usestartup=no must not inherit
# its process hand-off behaviour.
set(_aros_c_detach_output "${AROS_DEVELOPER_LIB_DIR}/detach.o")
add_library(aros-c-detach-objects OBJECT EXCLUDE_FROM_ALL
    "${AROS_SOURCE_DIR}/compiler/startup/detach.c")
set_target_properties(aros-c-detach-objects PROPERTIES POSITION_INDEPENDENT_CODE OFF)
add_custom_command(
    OUTPUT "${_aros_c_detach_output}"
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different
        "$<TARGET_OBJECTS:aros-c-detach-objects>" "${_aros_c_detach_output}"
    DEPENDS "$<TARGET_OBJECTS:aros-c-detach-objects>"
    COMMENT "Publishing detach.o for detached AROS programs"
    COMMAND_EXPAND_LISTS VERBATIM)
add_custom_target(aros-c-detach DEPENDS "${_aros_c_detach_output}")
add_dependencies(aros-c-detach aros-c-detach-objects)
set(AROS_C_DETACH_TARGET "aros-c-detach")
aros_record_engine_origin("${_aros_c_detach_output}"
    "${AROS_SOURCE_DIR}/compiler/startup/detach.c")

# AROS' normal clang++ driver adds this object to C++ links.  Locked CMake
# consumers deliberately use the prefix-owned ld.lld directly, so the
# transpiled graph must publish and name that equivalent input explicitly.
# The historic make graph produces it under AROS_LIB, but the CMake graph has
# no concrete owner for compiler/startup's raw object rules.  The source is
# named against the AROS tree: it used to be reached relative to this module,
# which worked only while the module sat inside the checkout.
if(AROS_CROSS_TOOLCHAIN_ROOT)
    set(_aros_cxx_startup_source
        "${AROS_SOURCE_DIR}/compiler/startup/cxx-startup.c")
    if(NOT EXISTS "${_aros_cxx_startup_source}")
        message(FATAL_ERROR
            "Locked AROS C++ consumer cannot find cxx-startup source: "
            "${_aros_cxx_startup_source}")
    endif()
    set(_aros_cxx_startup_output "${AROS_DEVELOPER_LIB_DIR}/cxx-startup.o")
    add_library(aros-cxx-startup-objects OBJECT EXCLUDE_FROM_ALL
        "${_aros_cxx_startup_source}")
    set_target_properties(aros-cxx-startup-objects PROPERTIES
        POSITION_INDEPENDENT_CODE OFF)
    add_custom_command(
        OUTPUT "${_aros_cxx_startup_output}"
        COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "$<TARGET_OBJECTS:aros-cxx-startup-objects>"
            "${_aros_cxx_startup_output}"
        DEPENDS "$<TARGET_OBJECTS:aros-cxx-startup-objects>"
        COMMENT "Publishing cxx-startup.o for locked AROS C++ partial links"
        COMMAND_EXPAND_LISTS
        VERBATIM)
    add_custom_target(aros-cxx-startup DEPENDS "${_aros_cxx_startup_output}")
    add_dependencies(aros-cxx-startup aros-cxx-startup-objects)
    set(AROS_CXX_STARTUP_TARGET "aros-cxx-startup")
    aros_record_engine_origin("${_aros_cxx_startup_output}"
        "${AROS_SOURCE_DIR}/compiler/startup/cxx-startup.c")
endif()
endif()

# AppleClang does not ship the ELF utilities needed by target archives, AHI
# and GRUB. Direct preset builds may discover a complete LLVM installation;
# locked builds never enter this path because every tool was fixed by the
# release toolchain before project(). Prefer PATH everywhere, with Homebrew's
# queryable LLVM prefix as the macOS fallback (no host-specific absolute path).
if(NOT AROS_CROSS_TOOLCHAIN_ROOT AND
   CMAKE_C_COMPILER_ID MATCHES "Clang")
    find_program(_aros_development_objcopy NAMES llvm-objcopy NO_CACHE)
    if(_aros_development_objcopy)
        cmake_path(GET _aros_development_objcopy PARENT_PATH
            _aros_development_llvm_bin)
    elseif(CMAKE_HOST_SYSTEM_NAME STREQUAL "Darwin")
        find_program(_aros_homebrew NAMES brew NO_CACHE)
        if(_aros_homebrew)
            execute_process(
                COMMAND "${_aros_homebrew}" --prefix llvm
                RESULT_VARIABLE _aros_brew_llvm_result
                OUTPUT_VARIABLE _aros_brew_llvm_prefix
                ERROR_QUIET
                OUTPUT_STRIP_TRAILING_WHITESPACE)
            if(_aros_brew_llvm_result EQUAL 0 AND
               IS_DIRECTORY "${_aros_brew_llvm_prefix}/bin" AND
               EXISTS "${_aros_brew_llvm_prefix}/bin/llvm-objcopy")
                set(_aros_development_llvm_bin
                    "${_aros_brew_llvm_prefix}/bin")
            endif()
        endif()
    endif()
    if(_aros_development_llvm_bin)
        foreach(_aros_tool_pair IN ITEMS
                "CMAKE_AR|llvm-ar"
                "CMAKE_RANLIB|llvm-ranlib"
                "CMAKE_NM|llvm-nm"
                "CMAKE_STRIP|llvm-strip"
                "CMAKE_OBJCOPY|llvm-objcopy"
                "CMAKE_OBJDUMP|llvm-objdump")
            string(REPLACE "|" ";" _aros_tool_fields "${_aros_tool_pair}")
            list(GET _aros_tool_fields 0 _aros_cmake_tool)
            list(GET _aros_tool_fields 1 _aros_llvm_tool)
            set(_aros_tool_path
                "${_aros_development_llvm_bin}/${_aros_llvm_tool}")
            if(EXISTS "${_aros_tool_path}" AND
               NOT IS_DIRECTORY "${_aros_tool_path}")
                set(${_aros_cmake_tool} "${_aros_tool_path}"
                    CACHE FILEPATH "LLVM target utility" FORCE)
                # The cache set alone was not enough. CMake's compiler
                # detection leaves CMAKE_AR and friends as ordinary variables in
                # this scope, and an ordinary variable shadows the cache entry
                # of the same name. So the cache read llvm-ar while every
                # generated rule kept using /usr/bin/ar, and on an ELF object
                # the macOS ar answers
                #
                #     ranlib: warning: archive member '...obj' not a mach-o file
                #
                # and writes a 96-byte archive with no members. All 119 static
                # libraries in this build were empty, which is why strlen,
                # memset and the rest of the C runtime read as undefined across
                # hundreds of modules while being defined in the tree.
                set(${_aros_cmake_tool} "${_aros_tool_path}")
            endif()
        endforeach()
        message(STATUS
            "The AROS engine uses LLVM target utilities from "
            "${_aros_development_llvm_bin}")
    endif()
endif()

# Restated because CMake assembles CMAKE_<LANG>_ARCHIVE_* while configuring the
# language, which happens in project() before this file runs. Without this the
# rules keep whichever ar was current then, and the override above never
# reaches them.
#
# An archive member header records the uid, gid and mtime of whoever ran ar.
# Without the deterministic modifier two hosts (or two users) build different
# bytes from identical objects, and the SDK package then differs across hosts
# (qualify-v2-full 43312235510: uid 1001/1001 on the Linux runners, 501/20 on
# macOS). GNU ar and llvm-ar both accept D. Apple's ar does not, so it is left
# alone and the SDK producer's cross-host comparison remains the guard there.
set(AROS_AR_DETERMINISTIC "")
if(CMAKE_AR)
    execute_process(
        COMMAND "${CMAKE_AR}" --version
        RESULT_VARIABLE _aros_ar_version_result
        OUTPUT_VARIABLE _aros_ar_version
        ERROR_QUIET
        OUTPUT_STRIP_TRAILING_WHITESPACE)
    if(_aros_ar_version_result EQUAL 0 AND
       _aros_ar_version MATCHES "GNU|LLVM")
        set(AROS_AR_DETERMINISTIC "D")
    endif()
endif()
foreach(_aros_archive_lang C CXX ASM)
    set(CMAKE_${_aros_archive_lang}_ARCHIVE_CREATE
        "<CMAKE_AR> qc${AROS_AR_DETERMINISTIC} <TARGET> <LINK_FLAGS> <OBJECTS>")
    set(CMAKE_${_aros_archive_lang}_ARCHIVE_APPEND
        "<CMAKE_AR> q${AROS_AR_DETERMINISTIC} <TARGET> <OBJECTS>")
    set(CMAKE_${_aros_archive_lang}_ARCHIVE_FINISH
        "<CMAKE_RANLIB> <TARGET>")
endforeach()


# Canonical AROS ELF linker rules. A locked release toolchain defines the
# linker before project() and must stay entirely inside its immutable prefix.
# The direct-CMake development path may discover an ld.lld from PATH.
if(AROS_CROSS_TOOLCHAIN_ROOT AND AROS_TOOLCHAIN STREQUAL "gnu")
    if(NOT IS_ABSOLUTE "${AROS_LINKER_BIN}" OR
       NOT EXISTS "${AROS_LINKER_BIN}" OR IS_DIRECTORY "${AROS_LINKER_BIN}")
        message(FATAL_ERROR "Locked GNU AROS build lacks its validated linker role")
    endif()
    file(REAL_PATH "${AROS_CROSS_TOOLCHAIN_ROOT}" _aros_gnu_root)
    file(REAL_PATH "${AROS_LINKER_BIN}" _aros_gnu_linker)
    cmake_path(IS_PREFIX _aros_gnu_root "${_aros_gnu_linker}" NORMALIZE _aros_gnu_linker_owned)
    if(NOT _aros_gnu_linker_owned)
        message(FATAL_ERROR "Locked GNU AROS linker escapes its validated prefix")
    endif()
    set(_aros_module_linker "${AROS_LINKER_BIN}")
elseif(AROS_CROSS_TOOLCHAIN_ROOT)
    if(NOT AROS_LLD_BIN STREQUAL
            "${AROS_CROSS_TOOLCHAIN_ROOT}/bin/ld.lld")
        message(FATAL_ERROR
            "Locked AROS build must use its prefix-owned ld.lld")
    endif()
    set(_aros_module_linker "${AROS_LLD_BIN}")
else()
    find_program(AROS_LLD_BIN NAMES ld.lld)
    set(_aros_module_linker "${AROS_LLD_BIN}")
endif()
if(_aros_module_linker)
    # CMake 3.27+ may ask a detected LLD to write link dependencies by adding
    # the compiler-driver spelling `-Xlinker --dependency-file=...`. The rules
    # below deliberately invoke aros-collect and ld.lld directly, so forwarding
    # a driver-only option makes a Linux cold build fail at its first link.
    # Object and archive dependencies are already explicit in the generated
    # Ninja graph; disable only CMake's linker-assisted supplement.
    set(CMAKE_LINK_DEPENDS_USE_LINKER FALSE)

    # Every link below runs through aros-collect rather than calling ld.lld
    # directly, and that is not a wrapper for convenience.
    #
    # For an AROS target the linker the compiler spec names is not ld but
    # collect-aros (config/elf-specs.in `*linker:` -> scripts/aros-ld.in:5), and
    # TARGET_LD is the same wrapper (configure:18209; use_ld_wrapper is
    # unconditionally yes). It links twice: `ld -r` over the inputs, then
    # `ld -r -T <generated script>` over that result, and the script is what
    # lays each .aros.set.* section out as the array the code reads
    # (tools/collect-aros/gensets.c:69). A plain `-r`, which is what this rule
    # used to be, is exactly the mode collect-aros stops early in
    # (collect-aros.c:184), so every symbol set in this build was the empty weak
    # `{0, 0}` of DEFINESET and no INITLIB, OPENLIB, LIBS or CTORS function had
    # ever run. OPEN-POINTS point 32 has the measurements.
    # Direct module consumers may provide an exact binary. Otherwise use the
    # installed suite, independent of the source checkout's location.
    if(NOT AROS_COLLECT_BIN)
        find_program(AROS_COLLECT_BIN NAMES aros-collect)
    endif()
    aros_path_is_executable("${AROS_COLLECT_BIN}" _aros_collect_executable)
    if(NOT _aros_collect_executable)
        message(FATAL_ERROR
            "The AROS engine requires executable aros-collect at ${AROS_COLLECT_BIN}. "
            "Install aros-tools, or set AROS_COLLECT_BIN explicitly. Without "
            "it every symbol set links empty.")
    endif()
    if(AROS_TOOLCHAIN STREQUAL "gnu")
        # The inventory-bound collector is the toolchain's own front end. It
        # reads its linker and emulation from the compiler-bound descriptor
        # and refuses the direct `--ld` form that aros-collect takes.
        # Request the collector's second pass. A plain -r leaves the set
        # functions and library version symbols unresolved in the module.
        set(_aros_link "\"${AROS_COLLECT_BIN}\" -Ur")
    else()
        # These rules publish finished programs and modules. Like the
        # reference's final link (collect-aros.c:928), audit the strong
        # undefined symbols: the strict profile fails on them, the relaxed
        # profile reports them and publishes.
        if(AROS_EFFECTIVE_BUILD_PROFILE STREQUAL "strict")
            set(_aros_undefined_symbols error)
        else()
            set(_aros_undefined_symbols warn)
        endif()
        set(_aros_link "\"${AROS_COLLECT_BIN}\" --ld \"${_aros_module_linker}\" --undefined-symbols ${_aros_undefined_symbols} -- -r")
    endif()
    aros_target_link_options(_aros_link_options)
    foreach(_option IN LISTS _aros_link_options)
        string(APPEND _aros_link " ${_option}")
    endforeach()

    set(_aros_c_builtins_link_arg "")
    if(AROS_CROSS_TOOLCHAIN_ROOT)
        if(NOT IS_ABSOLUTE "${AROS_CROSS_TOOLCHAIN_BUILTINS_ARCHIVE}" OR
           NOT EXISTS "${AROS_CROSS_TOOLCHAIN_BUILTINS_ARCHIVE}" OR
           IS_DIRECTORY "${AROS_CROSS_TOOLCHAIN_BUILTINS_ARCHIVE}")
            message(FATAL_ERROR
                "Locked AROS C links require the validated prefix compiler runtime archive")
        endif()
        if(AROS_TOOLCHAIN STREQUAL "gnu")
            file(REAL_PATH "${AROS_CROSS_TOOLCHAIN_BUILTINS_ARCHIVE}" _aros_gnu_builtins)
            cmake_path(IS_PREFIX _aros_gnu_root "${_aros_gnu_builtins}" NORMALIZE _aros_gnu_builtins_owned)
            if(NOT _aros_gnu_builtins_owned)
                message(FATAL_ERROR "Locked GNU AROS compiler runtime escapes its validated prefix")
            endif()
        endif()
        # MetaMake adds TARGET_C_LIBS to target-module links. Clang emits
        # compiler-rt calls from ordinary C too; aros-collect invokes ld.lld
        # directly, so no compiler driver supplies this archive implicitly.
        set(_aros_c_builtins_link_arg
            " \"${AROS_CROSS_TOOLCHAIN_BUILTINS_ARCHIVE}\"")
    endif()
    set(CMAKE_C_LINK_EXECUTABLE
        "${_aros_link} --sysroot=\"${AROS_TARGET_SYSROOT}\" <LINK_FLAGS> <OBJECTS> -o <TARGET> <LINK_LIBRARIES>${_aros_c_builtins_link_arg}")
    set(CMAKE_C_CREATE_SHARED_MODULE
        "${_aros_link} --sysroot=\"${AROS_TARGET_SYSROOT}\" <LINK_FLAGS> <OBJECTS> -o <TARGET> <LINK_LIBRARIES>${_aros_c_builtins_link_arg}")
    if(AROS_CROSS_TOOLCHAIN_ROOT)
        if(NOT AROS_CROSS_TOOLCHAIN_CXX_RUNTIME_LIBRARIES)
            message(FATAL_ERROR
                "Locked AROS C++ links require the validated prefix runtime list from "
                "cmake/toolchains/AROS.cmake")
        endif()
        list(LENGTH AROS_CROSS_TOOLCHAIN_CXX_RUNTIME_LIBRARIES
            _aros_cxx_runtime_library_count)
        if(AROS_TOOLCHAIN STREQUAL "gnu")
            set(_aros_expected_cxx_runtime_count 3)
        else()
            set(_aros_expected_cxx_runtime_count 4)
        endif()
        if(NOT _aros_cxx_runtime_library_count EQUAL _aros_expected_cxx_runtime_count)
            message(FATAL_ERROR
                "Locked AROS C++ links require the exact ${AROS_TOOLCHAIN} runtime set "
                "from the release prefix")
        endif()
        set(_aros_cxx_runtime_link_args "")
        foreach(_aros_cxx_runtime_library
                IN LISTS AROS_CROSS_TOOLCHAIN_CXX_RUNTIME_LIBRARIES)
            if(NOT IS_ABSOLUTE "${_aros_cxx_runtime_library}")
                message(FATAL_ERROR
                    "Locked AROS C++ runtime archive is not an absolute prefix path: "
                    "${_aros_cxx_runtime_library}")
            endif()
            if(AROS_TOOLCHAIN STREQUAL "gnu")
                if(NOT EXISTS "${_aros_cxx_runtime_library}" OR
                   IS_DIRECTORY "${_aros_cxx_runtime_library}")
                    message(FATAL_ERROR "Locked GNU AROS C++ runtime archive is missing")
                endif()
                file(REAL_PATH "${_aros_cxx_runtime_library}" _aros_gnu_cxx_runtime)
                cmake_path(IS_PREFIX _aros_gnu_root "${_aros_gnu_cxx_runtime}" NORMALIZE _aros_gnu_cxx_owned)
                if(NOT _aros_gnu_cxx_owned)
                    message(FATAL_ERROR "Locked GNU AROS C++ runtime escapes its validated prefix")
                endif()
            endif()
            string(APPEND _aros_cxx_runtime_link_args
                " \"${_aros_cxx_runtime_library}\"")
        endforeach()

        # `alwayscxxlink=yes` is a real upstream ABI contract.  Link locked
        # C++ modules through the prefix-owned lld directly instead of the
        # AROS clang++ driver: that driver delegates to collect-aros, whose
        # build-local configuration is intentionally absent from relocatable
        # release prefixes.  Name cxx-startup.o and the four validated runtime
        # archives explicitly, so this partial link has neither driver defaults
        # nor host-PATH resolution.
        set(_aros_cxx_partial_link
            "${_aros_link} --sysroot=\"${AROS_TARGET_SYSROOT}\" <LINK_FLAGS> \"${_aros_cxx_startup_output}\" <OBJECTS> -o <TARGET> <LINK_LIBRARIES> --start-group${_aros_cxx_runtime_link_args} --end-group")
        set(CMAKE_CXX_LINK_EXECUTABLE "${_aros_cxx_partial_link}")
        set(CMAKE_CXX_CREATE_SHARED_MODULE "${_aros_cxx_partial_link}")
    else()
        set(CMAKE_CXX_LINK_EXECUTABLE
            "${_aros_link} <LINK_FLAGS> <OBJECTS> -o <TARGET> <LINK_LIBRARIES>")
        set(CMAKE_CXX_CREATE_SHARED_MODULE
            "${_aros_link} <LINK_FLAGS> <OBJECTS> -o <TARGET> <LINK_LIBRARIES>")
    endif()
endif()

# Target architecture compilation options
if(AROS_CROSS_TOOLCHAIN_ROOT)
    if(NOT AROS_TARGET_TRIPLE)
        message(FATAL_ERROR "Locked AROS build lacks AROS_TARGET_TRIPLE")
    endif()
    if(NOT AROS_TOOLCHAIN STREQUAL "gnu")
        add_compile_options("--target=${AROS_TARGET_TRIPLE}")
    endif()
    add_compile_options("--sysroot=${AROS_TARGET_SYSROOT}")
else()
    if(AROS_TARGET_CPU STREQUAL "arm")
        # Fixed at ARMv7 (Pi 2 and later). The tree's raspi BSP is bcm2835, i.e.
        # Pi 1, whose ARMv6 core cannot run this code; covering it would need
        # per-BSP flags and three source sites reworked. Anything from Pi 3 on
        # runs the rpi-aarch64 target instead, so no supported board is lost.
        add_compile_options(-target arm-none-eabi)
    elseif(AROS_TARGET_CPU MATCHES "^(x86_64|aarch64)$")
        add_compile_options(-target ${AROS_TARGET_CPU}-unknown-elf)
    endif()
    aros_llvm_target_flags(_aros_target_flags "${AROS_TARGET_CPU}"
        "${CMAKE_C_COMPILER}")
    # Single words, because nested projects copy these options into their flags.
    separate_arguments(_aros_target_flags UNIX_COMMAND "${_aros_target_flags}")
    add_compile_options(${_aros_target_flags})
endif()

add_compile_definitions(
    __AROS__=1
    __AROS_VERSION__=1
    # config/specs.in injects these into every target-compiler invocation.
    # The bare LLVM driver does not read the installed AROS specs, so retain
    # the historic Amiga-compatibility branch selection explicitly. Network
    # sources such as lineread.c use this to choose bsdsocket's recv() over
    # an undeclared hosted POSIX read().
    AMIGA=1
    _AMIGA=1
)

# Build-date stamps. 52 mmakefiles put the current date into a define via
# $(shell date '+<fmt>'); the transpiler maps those two formats onto these
# variables. Evaluated once per configure rather than per compile, so a build
# is at least consistent within itself.
include("${CMAKE_CURRENT_LIST_DIR}/BuildTimestamp.cmake")

# Native GNU target.cfg leaves GCC's builtin selection to the recipe.
# A global -ffreestanding also disables builtins, even without -fno-builtin.
#
# Only C is freestanding, as in upstream's configure. C++ code uses the C++
# library. The one of GCC refuses a freestanding compiler, Clang then mangles
# main and reports standard features such as _Complex as extensions.
set(AROS_FREESTANDING_C_OPTION
    "$<$<NOT:$<COMPILE_LANGUAGE:CXX>>:-ffreestanding>")
if(NOT (AROS_NATIVE_BUILD_CONTRACT_VALIDATED AND AROS_TOOLCHAIN STREQUAL "gnu"))
    add_compile_options("${AROS_FREESTANDING_C_OPTION}" -fno-builtin -fno-strict-aliasing)
else()
    # Make records source and generated diagnostics relative to SRCDIR and TOP.
    add_compile_options("-fmacro-prefix-map=${AROS_SOURCE_DIR}/="
                        "-fmacro-prefix-map=${CMAKE_BINARY_DIR}/=")
endif()
add_compile_options(
    # Some Linux distributions configure Clang with stack-protector-strong as
    # a driver default.  A freestanding target has no host runtime providing
    # __stack_chk_fail, and inheriting the host default also makes identical
    # presets produce different objects.  State the bare-metal contract.
    -fno-stack-protector
    -fno-common
    -Wall
    -Wextra
    -Wno-unused-parameter
)

# The generated trees come first. Search the POSIX and standard-C namespaces
# before the shared SDK root unless the compile declaration disables POSIX.
# GNU AROS specs inject these namespaces as -idirafter paths, while the common
# SDK root is a built-in system directory. Clang's AROS driver also reports the
# sysroot directories as built-in system directories and discards explicit
# duplicate -I entries. Its own stdint.h would then come before the one of the
# SDK, and the two define intmax_t differently. An LLVM build therefore disables
# those implicit include paths. The directories below remain the only authority.
# -nostdlibinc leaves Clang's resource headers available, unlike -nostdinc.
#
# The historic build has no -I into the source tree at all: compiler/include
# is staged into the SDK by %copy_includes, and genmodule then writes over what
# it supersedes, so the generated header is the one that gets found. Keeping
# compiler/include ahead of the SDK inverted that, and the hand-written
# clib/input_protos.h -- which predates genmodule and still declares
# PeekQualifier through AROS_LP0 -- shadowed the generated one.
function(_aros_configure_default_sdk_header_context)
    if(AROS_TOOLCHAIN STREQUAL "llvm")
        add_compile_options(-nostdlibinc)
    endif()

    set(AROS_DEFAULT_POSIXC_INCLUDE
        "$<$<NOT:$<BOOL:$<TARGET_PROPERTY:AROS_NO_POSIXC_HEADERS>>>:${AROS_SDK_INCLUDE_DIR}/aros/posixc>")
    set(AROS_DEFAULT_POSIXC_INCLUDE "${AROS_DEFAULT_POSIXC_INCLUDE}" PARENT_SCOPE)
    # GCC ignores -I duplicates of implicit system roots. Only mark the
    # namespaces SYSTEM when the common SDK root is itself implicit. With
    # a separate SDK tree, -I would otherwise outrank both namespaces.
    set(_sysroot "${CMAKE_SYSROOT}")
    if(CMAKE_SYSROOT_COMPILE)
        set(_sysroot "${CMAKE_SYSROOT_COMPILE}")
    endif()
    if(AROS_CROSS_TOOLCHAIN_ROOT)
        set(_sysroot "${AROS_TARGET_SYSROOT}")
    endif()
    set(_implicit_sdk "${_sysroot}/include")
    cmake_path(NORMAL_PATH _implicit_sdk)
    set(_namespaces "${AROS_DEFAULT_POSIXC_INCLUDE}" "${AROS_SDK_INCLUDE_DIR}/aros/stdc")
    set(_client_headers ${_namespaces})
    if(AROS_TOOLCHAIN STREQUAL "gnu")
        list(PREPEND _client_headers "${AROS_GENINC_DIR}")
    endif()
    set(AROS_CLIENT_HEADER_PATHS "${_client_headers}" PARENT_SCOPE)
    set(_system FALSE)
    if(AROS_TOOLCHAIN STREQUAL "gnu" AND _sysroot AND
       _implicit_sdk STREQUAL AROS_SDK_INCLUDE_DIR)
        set(_system TRUE)
        include_directories(SYSTEM ${_namespaces})
        set(_namespaces "")
    endif()
    set(AROS_SYSTEM_NAMESPACES "${_system}" PARENT_SCOPE)
    include_directories(
        "${AROS_GENINC_DIR}"
        ${_namespaces}
        "${AROS_SDK_INCLUDE_DIR}"
        "${AROS_SOURCE_DIR}/compiler/include"
        "${AROS_SOURCE_DIR}/arch/all-native/include"
    )
endfunction()

_aros_configure_default_sdk_header_context()

# Closed local-source runners for the audited `%build_with_configure`
# capabilities.  Kept in a separate module because the implementation also
# serves focused repair/no-op regression fixtures.
include("${CMAKE_CURRENT_LIST_DIR}/ConfigureBuild.cmake")

# Packages of the target system that bring their own configure script.
include("${CMAKE_CURRENT_LIST_DIR}/ConfigurePackage.cmake")

# Closed, versioned GRUB host-tool lanes selected by the transpiler. Like the
# configure helper, its implementation carries the complete audited runner
# contract and is also exercised by focused repair/no-op fixtures.
include("${CMAKE_CURRENT_LIST_DIR}/GrubBuild.cmake")

# =============================================================================
# SDK header staging
# =============================================================================
#
# Modules publish public headers via %copy_includes. The historic macro copies
# them into two include roots: the target SDK ($(AROS_INCLUDES)) and the host
# tool tree ($(GENINCDIR)). Headers referenced with a category prefix such as
# <oop/oop.h> or <hidd/hidd.h> can only be found this way, because the prefix
# is part of the #include and no search path supplies it.
#
# The transpiler turns each declaration into an aros_copy_includes() call; the
# glob is resolved here rather than in the transpiler, so adding a header needs
# no regeneration by hand.

# Counters so the configure output states what was staged.
set_property(GLOBAL PROPERTY AROS_STAGED_HEADERS 0)
set_property(GLOBAL PROPERTY AROS_STAGED_RULES_EMPTY 0)
set_property(GLOBAL PROPERTY AROS_STAGED_HEADER_BINDINGS "")
set(_AROS_DEFERRED_HEADER_REPORT
    "${CMAKE_BINARY_DIR}/generated_targets.deferred-header-staging.txt")
file(REMOVE "${_AROS_DEFERRED_HEADER_REPORT}")

# aros_copy_includes([NAME <mmake>] DEST <subdir> SOURCE <src-relative dir>
#                    PATTERNS <globs...> [EXCLUDES <literal names...>]
#                    [FLATTEN] [ALLOW_FOREIGN_ARCH])
#
# FLATTEN mirrors the macro's $(notdir ...) behaviour, which applies when the
# declaration passes dir=. Without it the listed relative path is preserved.

# Joins a %copy_includes destination and file name into the canonical spelling
# used by output paths and by genmodule's literal-include bindings.  In
# particular, MetaMake's conventional `path=.` must bind `<zlib.h>`, not the
# textually different `<./zlib.h>`.
function(_aros_staged_header_path out_var dest name)
    set(_path "${dest}/${name}")
    cmake_path(NORMAL_PATH _path)
    set(${out_var} "${_path}" PARENT_SCOPE)
endfunction()

# aros_record_load_set(NAME <set> MEMBERS <targets...>)
#
# Records that these targets are loaded together, so `ninja symbol-audit` can
# resolve their undefined symbols against each other instead of demanding that
# every module be self-contained.
#
# This is what the audit was missing. A kickstart member may legitimately call
# into another member: the members are relocated as one unit, so the reference
# to it is satisfied then. Checking each artefact alone reported those as gaps,
# which is why the remaining count was an upper bound rather than a defect
# count. rom/intuition declares no uselibs and the reference links no C library
# into it either, so its calls into the rest of the kickstart are correct.
#
# KIND separates the two loaders, and they differ in exactly one place.
# bootstrap/elfloader.c:157 resolves an undefined `SysBase` in a kickstart
# member to the default base and fails on anything else;
# rom/dos/internalloadseg_elf.c:509 fails on any undefined symbol at all, with
# no exception. So a kickstart member may leave SysBase open and a separately
# loaded module may not.
#
# Only targets that produce a file are recorded; a transpiler meta-target has
# no TARGET_FILE.
function(aros_record_load_set)
    set(oneValueArgs NAME KIND)
    set(multiValueArgs MEMBERS)
    cmake_parse_arguments(LS "" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})
    if(NOT LS_NAME OR NOT LS_MEMBERS)
        return()
    endif()
    set(_paths "")
    foreach(_member IN LISTS LS_MEMBERS)
        if(TARGET "${_member}")
            get_target_property(_type "${_member}" TYPE)
            if(_type STREQUAL "EXECUTABLE" OR _type STREQUAL "STATIC_LIBRARY"
               OR _type STREQUAL "SHARED_LIBRARY"
               OR _type STREQUAL "MODULE_LIBRARY")
                list(APPEND _paths "$<TARGET_FILE:${_member}>")
            endif()
        endif()
    endforeach()
    if(NOT _paths)
        return()
    endif()
    get_property(_sets GLOBAL PROPERTY AROS_LOAD_SETS)
    string(REPLACE ";" "\t" _joined "${_paths}")
    list(APPEND _sets "${LS_KIND}\t${LS_NAME}\t${_joined}")
    set_property(GLOBAL PROPERTY AROS_LOAD_SETS "${_sets}")
endfunction()

# aros_arch_path_matches(<out-var> <path>)
#
# Whether a path under arch/ belongs to this configuration. A path outside
# arch/ is architecture-neutral and always matches.
#
# Used by everything that consumes a source location: header staging, the
# per-target gate and the package declarations. Without it the SDK ends up
# holding another architecture's headers, and which one wins depends on parse
# order: arch/m68k-amiga/include/asm/cpu.h replaced the x86_64 one, so every
# kernel source using rdmsri, wrcr or struct PML4E stopped compiling.
function(aros_arch_path_matches out_var path)
    # Works on the raw string: staging sources arrive relative to the source
    # tree, target directories absolute, and file(RELATIVE_PATH) rejects a
    # relative input.
    string(REPLACE "${AROS_SOURCE_DIR}/" "" _rel "${path}")
    if(NOT _rel MATCHES "^arch/([^/]+)")
        set(${out_var} TRUE PARENT_SCOPE)
        return()
    endif()
    if(CMAKE_MATCH_1 IN_LIST AROS_ARCH_SOURCE_DIRS)
        set(${out_var} TRUE PARENT_SCOPE)
    else()
        set(${out_var} FALSE PARENT_SCOPE)
    endif()
endfunction()

# Header copies and handwritten transforms may contribute outputs to the same
# source-owned MetaMake endpoint. Only these registered staging aggregates may
# be joined; an unrelated target with the same spelling remains a collision.
function(_aros_header_staging_aggregate owner)
    if(NOT "${owner}" MATCHES "^[A-Za-z0-9][A-Za-z0-9_.+-]*$")
        message(FATAL_ERROR "Header staging: unsafe aggregate owner '${owner}'")
    endif()
    string(SHA256 key "${owner}")
    get_property(registered GLOBAL PROPERTY "AROS_HEADER_STAGING_AGGREGATE_${key}")
    if(TARGET "${owner}")
        get_target_property(kind "${owner}" TYPE)
        if(NOT "${registered}" STREQUAL "${owner}" OR NOT kind STREQUAL "UTILITY")
            message(FATAL_ERROR "Header staging owner '${owner}' was already declared outside header staging")
        endif()
    else()
        add_custom_target("${owner}")
        set_property(GLOBAL PROPERTY "AROS_HEADER_STAGING_AGGREGATE_${key}" "${owner}")
    endif()
endfunction()

function(aros_copy_includes)
    set(options FLATTEN ALLOW_FOREIGN_ARCH PROVEN_EMPTY)
    set(oneValueArgs NAME DEST SOURCE RECIPE_DIRECTORY)
    set(multiValueArgs PATTERNS OPTIONAL_PATTERNS EXCLUDES)
    cmake_parse_arguments(CI "${options}" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if(CI_PROVEN_EMPTY AND (NOT CI_NAME OR NOT "${CI_NAME}" MATCHES "^[A-Za-z0-9][A-Za-z0-9_-]*$" OR
            NOT CI_DEST STREQUAL "." OR NOT CI_SOURCE OR CI_PATTERNS OR CI_OPTIONAL_PATTERNS OR CI_EXCLUDES OR
            CI_FLATTEN OR CI_UNPARSED_ARGUMENTS))
        message(FATAL_ERROR "Empty include copy: requires one named, proven empty source declaration")
    endif()
    if(NOT CI_DEST OR NOT CI_SOURCE OR (NOT CI_PATTERNS AND NOT CI_OPTIONAL_PATTERNS AND NOT CI_PROVEN_EMPTY))
        return()
    endif()

    foreach(_optional_header IN LISTS CI_OPTIONAL_PATTERNS)
        if(NOT _optional_header MATCHES "^[A-Za-z0-9_][A-Za-z0-9_.-]*$")
            message(FATAL_ERROR "${CI_NAME}: invalid optional header name '${_optional_header}'")
        endif()
    endforeach()

    # Headers from another architecture must not reach the SDK on their own:
    # they may land under the same name as the right ones. ALLOW_FOREIGN_ARCH
    # marks the ones the source tree publishes for every target.
    aros_arch_path_matches(_arch_ok "${CI_SOURCE}")
    if(NOT _arch_ok AND NOT CI_ALLOW_FOREIGN_ARCH)
        get_property(_skipped GLOBAL PROPERTY AROS_STAGING_FOREIGN_ARCH)
        list(APPEND _skipped "${CI_SOURCE} -> ${CI_DEST}")
        set_property(GLOBAL PROPERTY AROS_STAGING_FOREIGN_ARCH "${_skipped}")
        # Only literal in-tree namespace copies can supply private headers.
        # Reuse the normal glob, flatten and exclusion rules below.
        if(NOT CI_FLATTEN OR NOT CI_SOURCE MATCHES "^arch/[A-Za-z0-9_./+-]+$"
           OR NOT CI_DEST MATCHES "^[A-Za-z0-9_+-][A-Za-z0-9_./+-]*$"
           OR "${CI_SOURCE}/${CI_DEST}" MATCHES "(^|/)[.][.](/|$)"
           OR NOT CI_PATTERNS STREQUAL "*.h" OR CI_OPTIONAL_PATTERNS
           OR NOT IS_DIRECTORY "${AROS_SOURCE_DIR}/${CI_SOURCE}")
            return()
        endif()
        set(_private_copy TRUE)
    else()
        set(_private_copy FALSE)
    endif()

    # Give every named declaration its real MetaMake identity before the graph
    # phase.  Several declarations may contribute to one target (Mesa stages
    # GL, KHR, EGL and Vulkan through mesa3d-includes-copy).
    if(CI_NAME AND NOT _private_copy)
        _aros_header_staging_aggregate("${CI_NAME}")
    endif()
    if(CI_PROVEN_EMPTY)
        return()
    endif()

    # A source directory is normally relative to the source tree, but a module
    # may also stage headers out of a fetched port, which lives under the build
    # tree. Those arrive already absolute.
    if(IS_ABSOLUTE "${CI_SOURCE}")
        set(SRC_ABS "${CI_SOURCE}")
    else()
        set(SRC_ABS "${AROS_SOURCE_DIR}/${CI_SOURCE}")
    endif()
    # A fetched destination may already exist before its completion stamp:
    # another configure step can create an empty parent, and an interrupted
    # fetch can leave a partial tree.  Directory existence alone must never
    # turn an unfinished port into configure-time header inputs.
    set(_fetch_owner "")
    set(_fetch_owner_len -1)
    set(_fetch_owner_candidates "")
    get_property(_fetch_targets GLOBAL PROPERTY AROS_FETCH_TARGETS)
    foreach(_fetch IN LISTS _fetch_targets)
        if(NOT TARGET "${_fetch}")
            continue()
        endif()
        get_property(_fetch_dest TARGET "${_fetch}" PROPERTY AROS_FETCH_DESTINATION)
        if(NOT _fetch_dest)
            continue()
        endif()
        string(REGEX REPLACE "/+$" "" _fetch_dest "${_fetch_dest}")
        string(LENGTH "${_fetch_dest}" _fetch_len)
        string(FIND "${SRC_ABS}" "${_fetch_dest}/" _fetch_prefix)
        if("${SRC_ABS}" STREQUAL "${_fetch_dest}" OR _fetch_prefix EQUAL 0)
            if(_fetch_len GREATER _fetch_owner_len)
                set(_fetch_owner "${_fetch}")
                set(_fetch_owner_len "${_fetch_len}")
                set(_fetch_owner_candidates "${_fetch}")
            elseif(_fetch_len EQUAL _fetch_owner_len)
                list(APPEND _fetch_owner_candidates "${_fetch}")
            endif()
        endif()
    endforeach()
    list(REMOVE_DUPLICATES _fetch_owner_candidates)
    list(LENGTH _fetch_owner_candidates _fetch_owner_count)
    if(_fetch_owner_count GREATER 1)
        message(FATAL_ERROR
            "${CI_NAME}: ambiguous fetch owners for ${SRC_ABS}: ${_fetch_owner_candidates}")
    endif()
    if(_fetch_owner AND CI_NAME AND CI_DEST AND "*.h" IN_LIST CI_PATTERNS)
        set_property(GLOBAL PROPERTY "AROS_HEADER_TREE_${CI_DEST}" "${CI_NAME}")
    endif()
    set(_fetch_incomplete FALSE)
    if(_fetch_owner)
        get_property(_fetch_stamp TARGET "${_fetch_owner}" PROPERTY
            AROS_FETCH_COMPLETION_STAMP)
        if(NOT _fetch_stamp OR NOT EXISTS "${_fetch_stamp}")
            set(_fetch_incomplete TRUE)
        endif()
    endif()
    # Generated input files must retain the same producer on cold and warm runs.
    set(_generated_inputs "")
    if(_fetch_owner AND CI_NAME)
        # A fetch stamp only covers archive members. Literal generated headers
        # also need their file rule, including when a previous run left a copy.
        foreach(_pattern IN LISTS CI_PATTERNS)
            if(_pattern MATCHES "[*?\\[]")
                continue()
            endif()
            set(_input "${SRC_ABS}/${_pattern}")
            get_source_file_property(_generated "${_input}" GENERATED)
            if(_generated)
                list(APPEND _generated_inputs "${_input}")
            endif()
        endforeach()
    elseif(CI_NAME AND CI_PATTERNS AND NOT CI_OPTIONAL_PATTERNS)
        foreach(_pattern IN LISTS CI_PATTERNS)
            string(SHA256 _key "${SRC_ABS}/${_pattern}")
            get_property(_producer GLOBAL PROPERTY "AROS_PYTHON_OUTPUT_OWNER_${_key}")
            if(NOT _producer)
                set(_generated_inputs "")
                break()
            endif()
            list(APPEND _generated_inputs "${SRC_ABS}/${_pattern}")
        endforeach()
    endif()
    if(NOT IS_DIRECTORY "${SRC_ABS}" OR _fetch_incomplete OR _generated_inputs)
        # A cache-empty or incomplete fetched port cannot be globbed at
        # configure time. An explicit file list has stable output names;
        # bind those outputs to their MetaMake owner after the fetch.

        set(_unsupported "")
        if(NOT CI_NAME)
            set(_unsupported "has no mmake owner")
        elseif(NOT _fetch_owner AND NOT _generated_inputs)
            set(_unsupported "has no matching %fetch destination owner")
        endif()
        if(_unsupported)
            set(_note "${CI_NAME}|${SRC_ABS}|${_unsupported}")
            set_property(GLOBAL APPEND PROPERTY
                AROS_DEFERRED_HEADER_UNSUPPORTED "${_note}")
            return()
        endif()

        foreach(_pattern IN LISTS CI_PATTERNS CI_OPTIONAL_PATTERNS)
            set(_optional "")
            if(_pattern IN_LIST CI_OPTIONAL_PATTERNS AND NOT _pattern IN_LIST CI_PATTERNS)
                set(_optional OPTIONAL_LITERAL)
            endif()
            if(_optional OR _pattern MATCHES "[*?\\[]")
                set(_glob_args
                    NAME "${CI_NAME}"
                    SOURCE "${SRC_ABS}"
                    DEST "${CI_DEST}"
                    PATTERN "${_pattern}"
                    FETCH "${_fetch_owner}" ${_optional})
                if(CI_EXCLUDES)
                    list(APPEND _glob_args EXCLUDES ${CI_EXCLUDES})
                endif()
                if(CI_FLATTEN)
                    list(APPEND _glob_args FLATTEN)
                endif()
                if(CI_RECIPE_DIRECTORY)
                    list(APPEND _glob_args RECIPE_DIRECTORY "${CI_RECIPE_DIRECTORY}")
                endif()
                _aros_materialize_deferred_header_glob(${_glob_args})
                continue()
            endif()
            if(CI_FLATTEN)
                get_filename_component(_name "${_pattern}" NAME)
            else()
                set(_name "${_pattern}")
            endif()
            # Keep explicit fetched files consistent with the existing-source
            # path below. A bounded `filter-out` may contain literal entries
            # alongside a wildcard; those literals must not be materialised
            # merely because the port source was absent at configure time.
            if(_name IN_LIST CI_EXCLUDES)
                continue()
            endif()
            _aros_staged_header_path(
                _header_path "${CI_DEST}" "${_name}")
            set(_source "${SRC_ABS}/${_pattern}")
            set(_sdk_output "${AROS_SDK_INCLUDE_DIR}/${_header_path}")
            set(_gen_output "${AROS_GENINC_DIR}/${_header_path}")
            string(SHA256 _copy_hash
                "${CI_NAME}|${_header_path}|${_source}")
            string(SUBSTRING "${_copy_hash}" 0 16 _copy_hash)
            set_property(GLOBAL APPEND PROPERTY
                AROS_DEFERRED_HEADER_HASHES "${_copy_hash}")
            set_property(GLOBAL PROPERTY
                "AROS_DEFERRED_HEADER_${_copy_hash}_SOURCE" "${_source}")
            set_property(GLOBAL PROPERTY
                "AROS_DEFERRED_HEADER_${_copy_hash}_SDK" "${_sdk_output}")
            set_property(GLOBAL PROPERTY
                "AROS_DEFERRED_HEADER_${_copy_hash}_GEN" "${_gen_output}")
            set(_dependency "${_fetch_owner}")
            if(_source IN_LIST _generated_inputs)
                set(_dependency "${_source}")
            endif()
            set_property(GLOBAL PROPERTY
                "AROS_DEFERRED_HEADER_${_copy_hash}_DEPENDENCY" "${_dependency}")
            set_property(GLOBAL PROPERTY
                "AROS_DEFERRED_HEADER_${_copy_hash}_TARGET" "${CI_NAME}")
            set_property(GLOBAL PROPERTY
                "AROS_DEFERRED_HEADER_${_copy_hash}_LABEL"
                "${CI_NAME}|${_header_path}|${_source}")
            set_property(GLOBAL APPEND PROPERTY AROS_STAGED_HEADER_BINDINGS
                "${_header_path}|${CI_NAME}|${_copy_hash}|${_source}")
            aros_record_origin(TARGET "${CI_NAME}"
                RECIPE_DIRECTORY "${CI_RECIPE_DIRECTORY}"
                FILES "${_sdk_output}" SOURCES "${_source}")
            # Unlike a glob, an explicit port header has a stable name at
            # configure time.  Materialising it now preserves the historic
            # owner edge (for example ports-includes -> bzlib.h) while the
            # custom command remains lazy until that owner is requested.
            _aros_materialize_deferred_header("${_copy_hash}")
        endforeach()
        return()
    endif()

    set(FOUND "")
    foreach(pat IN LISTS CI_PATTERNS CI_OPTIONAL_PATTERNS)
        file(GLOB matches RELATIVE "${SRC_ABS}" "${SRC_ABS}/${pat}")
        list(APPEND FOUND ${matches})
    endforeach()
    if(NOT FOUND)
        get_property(n GLOBAL PROPERTY AROS_STAGED_RULES_EMPTY)
        math(EXPR n "${n} + 1")
        set_property(GLOBAL PROPERTY AROS_STAGED_RULES_EMPTY ${n})
        return()
    endif()
    list(REMOVE_DUPLICATES FOUND)

    if(CI_EXCLUDES)
        set(_filtered_found "")
        foreach(_found IN LISTS FOUND)
            if(CI_FLATTEN)
                get_filename_component(_published_name "${_found}" NAME)
            else()
                set(_published_name "${_found}")
            endif()
            if(NOT _published_name IN_LIST CI_EXCLUDES)
                list(APPEND _filtered_found "${_found}")
            endif()
        endforeach()
        set(FOUND "${_filtered_found}")
    endif()

    get_property(count GLOBAL PROPERTY AROS_STAGED_HEADERS)
    foreach(rel IN LISTS FOUND)
        if(CI_FLATTEN)
            get_filename_component(name "${rel}" NAME)
        else()
            set(name "${rel}")
        endif()
        _aros_staged_header_path(
            _header_path "${CI_DEST}" "${name}")

        if(_private_copy)
            if(NOT IS_DIRECTORY "${SRC_ABS}/${rel}" AND NOT IS_SYMLINK "${SRC_ABS}/${rel}")
                _aros_private_header("${_header_path}" "" "${SRC_ABS}/${rel}")
            endif()
            continue()
        endif()

        # A public header of another architecture never replaces a header that
        # an earlier copy already published under the same name.
        if(NOT _arch_ok)
            get_property(_published GLOBAL PROPERTY AROS_STAGED_HEADER_BINDINGS)
            string(FIND ";${_published}" ";${_header_path}|" _taken)
            if(NOT _taken EQUAL -1)
                continue()
            endif()
        endif()

        # configure_file(COPYONLY) copies only on change and registers the
        # source as a configure dependency, so editing a public header
        # re-stages it on the next build.
        foreach(root "${AROS_SDK_INCLUDE_DIR}" "${AROS_GENINC_DIR}")
            configure_file("${SRC_ABS}/${rel}" "${root}/${_header_path}" COPYONLY)
        endforeach()
        if(CI_NAME)
            aros_record_origin(TARGET "${CI_NAME}"
                RECIPE_DIRECTORY "${CI_RECIPE_DIRECTORY}"
                FILES "${AROS_SDK_INCLUDE_DIR}/${_header_path}"
                SOURCES "${SRC_ABS}/${rel}")
        else()
            aros_record_engine_origin(
                "${AROS_SDK_INCLUDE_DIR}/${_header_path}" "${SRC_ABS}/${rel}")
        endif()
        if(CI_NAME)
            set_property(GLOBAL APPEND PROPERTY AROS_STAGED_HEADER_BINDINGS
                "${_header_path}|${CI_NAME}||${SRC_ABS}/${rel}")
        endif()
        math(EXPR count "${count} + 1")
    endforeach()
    set_property(GLOBAL PROPERTY AROS_STAGED_HEADERS ${count})
endfunction()

# aros_copy_dir_recursive(NAME <mmake-id> SOURCE <absolute-or-source-relative>
#                         DESTINATION <build-tree-directory>
#                         [DEPENDS <target>...] [FILES <basename>...]
#                         [EXCLUDE_FILES <suffix>...])
#
# Materialises the safe subset of MetaMake's %copy_dir_recursive.  A fetched
# source tree does not exist while CMake configures, so the copy has one real
# stamp output and waits for the owning fetch completion stamp.  In-tree
# directories are tracked through their concrete files instead.  Copies retain
# MetaMake's overlay semantics, so sibling declarations may safely stage into
# nested destination directories.  The destination is deliberately confined to
# the build tree: this helper models staged build products, not arbitrary host
# filesystem writes.  With FILES only those basenames of SOURCE are copied, as
# MetaMake's %copy_files_q does; each must be a plain name without a separator
# or a leading dot-dot, and a missing file stops the build.  EXCLUDE_FILES is
# excludefiles= of %copy_dir_recursive: files whose path ends with one of the
# suffixes stay out of a whole-directory copy.
function(aros_copy_dir_recursive)
    set(oneValueArgs NAME SOURCE DESTINATION RECIPE_DIRECTORY ORIGIN_TARGET)
    set(multiValueArgs DEPENDS FILES EXCLUDE_FILES)
    cmake_parse_arguments(CDR "" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if(CDR_UNPARSED_ARGUMENTS OR CDR_KEYWORDS_MISSING_VALUES OR
       NOT CDR_NAME OR NOT CDR_SOURCE OR NOT CDR_DESTINATION)
        message(FATAL_ERROR
            "aros_copy_dir_recursive: NAME, SOURCE and DESTINATION are required")
    endif()

    if(NOT TARGET "${CDR_NAME}")
        add_custom_target("${CDR_NAME}")
    endif()

    foreach(_cdr_file IN LISTS CDR_FILES)
        if(_cdr_file STREQUAL "" OR _cdr_file MATCHES "[/\\\\]" OR
           _cdr_file STREQUAL "." OR _cdr_file STREQUAL ".." OR
           _cdr_file MATCHES "^\\.\\.")
            message(FATAL_ERROR
                "${CDR_NAME}: %copy_files_q file is not a plain basename: '${_cdr_file}'")
        endif()
    endforeach()

    if(IS_ABSOLUTE "${CDR_SOURCE}")
        set(_source "${CDR_SOURCE}")
    else()
        set(_source "${AROS_SOURCE_DIR}/${CDR_SOURCE}")
    endif()
    cmake_path(NORMAL_PATH _source)

    if(NOT IS_ABSOLUTE "${CDR_DESTINATION}")
        message(FATAL_ERROR
            "${CDR_NAME}: %copy_dir_recursive destination must be absolute: "
            "${CDR_DESTINATION}")
    endif()
    set(_destination "${CDR_DESTINATION}")
    cmake_path(NORMAL_PATH _destination)
    cmake_path(ABSOLUTE_PATH CMAKE_BINARY_DIR NORMALIZE
        OUTPUT_VARIABLE _binary_root)
    cmake_path(IS_PREFIX _binary_root "${_destination}" NORMALIZE
        _destination_owned)
    if(NOT _destination_owned OR _destination STREQUAL _binary_root)
        message(FATAL_ERROR
            "${CDR_NAME}: %copy_dir_recursive destination is outside the build tree: "
            "${_destination}")
    endif()

    # Pick the deepest fetched-port owner, matching the deferred literal
    # %copy_includes logic above.  A port may unpack several nested trees.
    set(_fetch_owner "")
    set(_fetch_owner_len -1)
    get_property(_fetch_targets GLOBAL PROPERTY AROS_FETCH_TARGETS)
    foreach(_fetch IN LISTS _fetch_targets)
        if(NOT TARGET "${_fetch}")
            continue()
        endif()
        get_property(_fetch_dest TARGET "${_fetch}" PROPERTY
            AROS_FETCH_DESTINATION)
        if(NOT _fetch_dest)
            continue()
        endif()
        cmake_path(NORMAL_PATH _fetch_dest)
        string(LENGTH "${_fetch_dest}" _fetch_len)
        string(FIND "${_source}" "${_fetch_dest}/" _fetch_prefix)
        if(("${_source}" STREQUAL "${_fetch_dest}" OR _fetch_prefix EQUAL 0)
           AND _fetch_len GREATER _fetch_owner_len)
            set(_fetch_owner "${_fetch}")
            set(_fetch_owner_len "${_fetch_len}")
        endif()
    endforeach()

    set(_dependencies "")
    foreach(_dependency_target IN LISTS CDR_DEPENDS)
        if(NOT TARGET "${_dependency_target}")
            message(FATAL_ERROR
                "${CDR_NAME}: %copy_dir_recursive dependency target is missing: "
                "${_dependency_target}")
        endif()
        get_property(_dependency_stamp TARGET "${_dependency_target}" PROPERTY
            AROS_FETCH_COMPLETION_STAMP)
        if(_dependency_stamp)
            list(APPEND _dependencies "${_dependency_stamp}")
        else()
            list(APPEND _dependencies "${_dependency_target}")
        endif()
    endforeach()
    if(_fetch_owner)
        get_property(_fetch_stamp TARGET "${_fetch_owner}" PROPERTY
            AROS_FETCH_COMPLETION_STAMP)
        if(NOT _fetch_stamp)
            message(FATAL_ERROR
                "${CDR_NAME}: fetch owner ${_fetch_owner} has no completion stamp")
        endif()
        list(APPEND _dependencies "${_fetch_stamp}")
    endif()
    if(IS_DIRECTORY "${_source}")
        # Concrete in-tree assets should retrigger the staging rule when any
        # payload changes.  Fetched ports are immutable after their completion
        # stamp, so their stamp is the correct dependency instead.
        if(CDR_FILES AND CDR_DEPENDS)
            # Fetched files in a directory that other recipes use as well.
            set(_source_inputs "")
        elseif(CDR_FILES)
            set(_source_inputs "")
            foreach(_cdr_file IN LISTS CDR_FILES)
                if(NOT EXISTS "${_source}/${_cdr_file}" OR
                   IS_DIRECTORY "${_source}/${_cdr_file}")
                    message(FATAL_ERROR
                        "${CDR_NAME}: %copy_files_q input is not a file: "
                        "${_source}/${_cdr_file}")
                endif()
                list(APPEND _source_inputs "${_source}/${_cdr_file}")
            endforeach()
        else()
            file(GLOB_RECURSE _source_inputs CONFIGURE_DEPENDS
                LIST_DIRECTORIES FALSE "${_source}/*")
        endif()
        list(APPEND _dependencies ${_source_inputs})
    elseif(NOT _dependencies)
        message(FATAL_ERROR
            "${CDR_NAME}: %copy_dir_recursive source is absent and has no "
            "declared or matching dependency owner: ${_source}")
    endif()
    list(REMOVE_DUPLICATES _dependencies)

    set(_copy_files "")
    set(_copy_hash_input "${CDR_NAME}|${_source}|${_destination}")
    if(CDR_FILES)
        string(JOIN ";" _copy_files ${CDR_FILES})
        string(APPEND _copy_hash_input "|${_copy_files}")
    endif()
    string(JOIN ";" _copy_excludes ${CDR_EXCLUDE_FILES})
    if(CDR_EXCLUDE_FILES)
        string(APPEND _copy_hash_input "|without|${_copy_excludes}")
    endif()
    string(SHA256 _copy_hash "${_copy_hash_input}")
    string(SUBSTRING "${_copy_hash}" 0 16 _copy_hash)
    set(_stamp
        "${CMAKE_BINARY_DIR}/CMakeFiles/aros-copy-dir-${_copy_hash}.stamp")
    set(_copy_target "aros-copy-dir-${_copy_hash}")
    if(NOT TARGET "${_copy_target}")
        add_custom_command(
            OUTPUT "${_stamp}"
            COMMAND "${CMAKE_COMMAND}"
                "-DAROS_COPY_DIR_SOURCE=${_source}"
                "-DAROS_COPY_DIR_DESTINATION=${_destination}"
                "-DAROS_COPY_DIR_STAMP=${_stamp}"
                "-DAROS_COPY_DIR_FILES=${_copy_files}"
                "-DAROS_COPY_DIR_EXCLUDE_FILES=${_copy_excludes}"
                -P "${AROS_CMAKE_ENGINE_DIR}/CopyDirRecursive.cmake"
            DEPENDS ${_dependencies}
            COMMENT "Staging recursive directory ${CDR_NAME}"
            VERBATIM)
        add_custom_target("${_copy_target}" DEPENDS "${_stamp}")
    endif()
    add_dependencies("${CDR_NAME}" "${_copy_target}")
    # Directory copies into the shared header roots are producers too.
    # Depend on the copy action, not the aggregate and its unrelated siblings.
    foreach(_root IN ITEMS "${AROS_GENINC_DIR}" "${AROS_SDK_INCLUDE_DIR}")
        if(IS_ABSOLUTE "${_root}")
            cmake_path(IS_PREFIX _root "${_destination}" NORMALIZE _public_headers)
            if(_public_headers)
                _aros_register_genmodule_public_includes("${_copy_target}")
                break()
            endif()
        endif()
    endforeach()
    set_property(TARGET "${CDR_NAME}" PROPERTY
        AROS_RECURSIVE_COPY_TARGET "${_copy_target}")
    # The name of a lifted copy is private, its recipe has another one.
    if(NOT CDR_ORIGIN_TARGET)
        set(CDR_ORIGIN_TARGET "${CDR_NAME}")
    endif()
    aros_record_tree_origin(TARGET "${CDR_ORIGIN_TARGET}"
        RECIPE_DIRECTORY "${CDR_RECIPE_DIRECTORY}"
        SOURCE "${_source}" DESTINATION "${_destination}"
        ONLY ${CDR_FILES} EXCEPT ${CDR_EXCLUDE_FILES})
endfunction()

# A wildcard header list from a fetched port cannot name its outputs while
# CMake configures: the port's source directory materialises only after its
# fetch completion stamp.  Keep the list as one real build-time staging rule
# instead of letting cache state decide which headers enter the graph.
function(_aros_materialize_deferred_header_glob)
    set(options FLATTEN OPTIONAL_LITERAL)
    set(oneValueArgs NAME SOURCE DEST PATTERN FETCH RECIPE_DIRECTORY)
    set(multiValueArgs EXCLUDES)
    cmake_parse_arguments(DHG "${options}" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if(DHG_UNPARSED_ARGUMENTS OR DHG_KEYWORDS_MISSING_VALUES OR
       NOT DHG_NAME OR NOT DHG_SOURCE OR NOT DHG_DEST OR NOT DHG_PATTERN OR
       NOT DHG_FETCH)
        message(FATAL_ERROR
            "_aros_materialize_deferred_header_glob requires NAME, SOURCE, DEST, "
            "PATTERN and FETCH")
    endif()
    if(NOT TARGET "${DHG_NAME}" OR NOT TARGET "${DHG_FETCH}")
        message(FATAL_ERROR
            "${DHG_NAME}: deferred header glob has no declared owner or fetch target")
    endif()
    if(DHG_OPTIONAL_LITERAL)
        if(NOT DHG_PATTERN MATCHES "^[A-Za-z0-9_][A-Za-z0-9_.-]*$")
            message(FATAL_ERROR "${DHG_NAME}: invalid optional header name '${DHG_PATTERN}'")
        endif()
    elseif(NOT DHG_PATTERN MATCHES "[*?\\[]")
        message(FATAL_ERROR
            "${DHG_NAME}: deferred header staging requires a glob pattern")
    endif()
    foreach(_exclude IN LISTS DHG_EXCLUDES)
        # Do not encode these as one character-class regex: CMake's regex
        # escaping treats `\\n`/`\\r` as ordinary letters, which would reject
        # a legitimate name such as ftoption.h in a cold fetched-port build.
        string(FIND "${_exclude}" ";" _exclude_semicolon)
        string(FIND "${_exclude}" "|" _exclude_pipe)
        string(FIND "${_exclude}" "\n" _exclude_newline)
        string(FIND "${_exclude}" "\r" _exclude_carriage_return)
        if(NOT _exclude_semicolon EQUAL -1 OR
           NOT _exclude_pipe EQUAL -1 OR
           NOT _exclude_newline EQUAL -1 OR
           NOT _exclude_carriage_return EQUAL -1 OR
           _exclude MATCHES "(^|/)\\.\\.(/|$)" OR
           IS_ABSOLUTE "${_exclude}")
            message(FATAL_ERROR
                "${DHG_NAME}: invalid literal header exclusion '${_exclude}'")
        endif()
    endforeach()

    get_property(_fetch_stamp TARGET "${DHG_FETCH}" PROPERTY
        AROS_FETCH_COMPLETION_STAMP)
    if(NOT _fetch_stamp)
        message(FATAL_ERROR
            "${DHG_NAME}: ${DHG_FETCH} has no fetch completion stamp")
    endif()

    if(DHG_FLATTEN)
        set(_flatten 1)
    else()
        set(_flatten 0)
    endif()
    string(JOIN "|" _excludes ${DHG_EXCLUDES})
    string(SHA256 _copy_hash
        "${DHG_NAME}|${DHG_SOURCE}|${DHG_DEST}|${DHG_PATTERN}|${_excludes}|${_flatten}")
    string(SUBSTRING "${_copy_hash}" 0 16 _copy_hash)
    set(_stamp
        "${CMAKE_BINARY_DIR}/CMakeFiles/aros-copy-includes-glob-${_copy_hash}.stamp")
    set(_copy_target "aros-copy-includes-glob-${_copy_hash}")
    set(_stage_script "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/StageHeaderGlob.cmake")
    if(NOT EXISTS "${_stage_script}")
        message(FATAL_ERROR "${DHG_NAME}: missing header-glob staging script")
    endif()
    if(NOT TARGET "${_copy_target}")
        add_custom_command(
            OUTPUT "${_stamp}"
            COMMAND "${CMAKE_COMMAND}"
                "-DAROS_STAGE_HEADERS_SOURCE=${DHG_SOURCE}"
                "-DAROS_STAGE_HEADERS_DEST=${DHG_DEST}"
                "-DAROS_STAGE_HEADERS_PATTERN=${DHG_PATTERN}"
                "-DAROS_STAGE_HEADERS_EXCLUDES=${_excludes}"
                "-DAROS_STAGE_HEADERS_FLATTEN=${_flatten}"
                "-DAROS_STAGE_HEADERS_OPTIONAL_LITERAL=${DHG_OPTIONAL_LITERAL}"
                "-DAROS_STAGE_HEADERS_SDK_ROOT=${AROS_SDK_INCLUDE_DIR}"
                "-DAROS_STAGE_HEADERS_GEN_ROOT=${AROS_GENINC_DIR}"
                "-DAROS_STAGE_HEADERS_STAMP=${_stamp}"
                -P "${_stage_script}"
            DEPENDS "${_fetch_stamp}" "${_stage_script}"
            COMMENT "Staging fetched header group ${DHG_NAME}"
            VERBATIM)
        add_custom_target("${_copy_target}" DEPENDS "${_stamp}")
        aros_record_installed_origin(TARGET "${DHG_NAME}"
            RECIPE_DIRECTORY "${DHG_RECIPE_DIRECTORY}"
            MANIFEST "${_stamp}" SOURCE "${DHG_SOURCE}")
    endif()
    add_dependencies("${DHG_NAME}" "${_copy_target}")
endfunction()

function(_aros_materialize_deferred_header hash)
    get_property(_done GLOBAL PROPERTY
        "AROS_DEFERRED_HEADER_${hash}_MATERIALIZED")
    if(_done)
        return()
    endif()
    foreach(_field IN ITEMS SOURCE SDK GEN DEPENDENCY TARGET LABEL)
        get_property(_${_field} GLOBAL PROPERTY
            "AROS_DEFERRED_HEADER_${hash}_${_field}")
    endforeach()
    if(NOT _SOURCE OR NOT _SDK OR NOT _GEN OR NOT _DEPENDENCY OR NOT _TARGET)
        return()
    endif()
    get_filename_component(_sdk_dir "${_SDK}" DIRECTORY)
    get_filename_component(_gen_dir "${_GEN}" DIRECTORY)
    add_custom_command(
        OUTPUT "${_SDK}" "${_GEN}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory
            "${_sdk_dir}" "${_gen_dir}"
        COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${_SOURCE}" "${_SDK}"
        COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${_SOURCE}" "${_GEN}"
        DEPENDS "${_DEPENDENCY}"
        COMMENT "Staging header ${_LABEL}"
        VERBATIM)
    set(_copy_target "aros-copy-includes-${hash}")
    add_custom_target("${_copy_target}" DEPENDS "${_SDK}" "${_GEN}")
    add_dependencies("${_TARGET}" "${_copy_target}")
    set_property(GLOBAL PROPERTY
        "AROS_DEFERRED_HEADER_${hash}_MATERIALIZED" TRUE)
endfunction()

# _aros_add_genmodule_quote_dirs(<target> <dir>...)
#
# Puts genmodule's own output directories on the quoted-include search path,
# ahead of everything aros_apply_include_dirs() contributes.
#
# The module's libdefs is reached as `#include LC_LIBDEFS_FILE`, which expands to
# a quoted name, and a quoted include searches every -iquote path before any -I.
# The genmodule directories were only ever added with target_include_directories,
# i.e. as -I, while `${CMAKE_BINARY_DIR}/gen/<module>` goes on as -iquote. So any
# same-named header sitting in the gen/ tree wins over the file the build
# actually generates, no matter that the -I order says otherwise.
#
# That is not a theoretical ordering nicety. 338 of the 340 modules whose libdefs
# existed in both trees were compiling against a stale gen/ copy, 307 of them
# with a different FUNCTIONS_COUNT -- which sizes a library base's jump table, so
# MakeFunctions wrote past the allocation. For kernel.resource that landed on the
# ROM MemHeader in SysBase->MemList. OPEN-POINTS 27g and 50.
#
# Only the genmodule directories are added here. The SDK's posixc and stdc paths
# accompany them in the -I lists but are deliberately left off: promoting those
# to -iquote would move them ahead of the architecture directories, and
# aros_apply_include_dirs() records what that breaks.
function(_aros_add_genmodule_quote_dirs target)
    if(NOT TARGET "${target}")
        return()
    endif()
    set(_quotes "")
    foreach(_dir IN LISTS ARGN)
        if(_dir)
            list(APPEND _quotes "-iquote${_dir}")
        endif()
    endforeach()
    if(_quotes)
        set_property(TARGET "${target}" PROPERTY AROS_PRIVATE_MODULE_QUOTES "${_quotes}")
        aros_add_quote_options("${target}" BEFORE ${_quotes})
    endif()
endfunction()

# Adds dependencies for literal headers included by a genmodule config and by
# their already-staged in-tree headers.  The config text is copied into
# generated prototypes and link stubs, so CMake's compiler dependency scanner
# cannot discover a missing fetched header until after compilation has already
# started.  Binding the transitive include chain to its `%copy_includes` owners
# closes that cache-empty ordering gap generically.
function(_aros_attach_bound_header_dependencies target owners deferred_hashes)
    if(NOT TARGET "${target}")
        return()
    endif()

    # One public header may include siblings from another declaration sharing
    # the same mmake target (GL/gl.h pulls GL/glext.h and KHR/khrplatform.h).
    # Once any deferred binding reaches an owner, materialise its complete
    # declared header set rather than parsing files which do not exist yet.
    get_property(_all_deferred GLOBAL PROPERTY AROS_DEFERRED_HEADER_HASHES)
    foreach(_deferred_hash IN LISTS deferred_hashes)
        get_property(_deferred_owner GLOBAL PROPERTY
            "AROS_DEFERRED_HEADER_${_deferred_hash}_TARGET")
        foreach(_candidate IN LISTS _all_deferred)
            get_property(_candidate_owner GLOBAL PROPERTY
                "AROS_DEFERRED_HEADER_${_candidate}_TARGET")
            if("${_candidate_owner}" STREQUAL "${_deferred_owner}")
                _aros_materialize_deferred_header("${_candidate}")
            endif()
        endforeach()
    endforeach()
    foreach(_owner IN LISTS owners)
        if(TARGET "${_owner}" AND NOT "${_owner}" STREQUAL "${target}")
            add_dependencies("${target}" "${_owner}")
        endif()
    endforeach()
endfunction()

function(_aros_add_genmodule_config_header_dependencies target config)
    if(NOT TARGET "${target}" OR NOT EXISTS "${config}")
        return()
    endif()
    # The transitive header-owner edges are derived from the declaration text
    # during configuration, so they must be recalculated after it changes.
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
        "${config}")
    _aros_collect_transitive_header_bindings(
        _owners _deferred_hashes "${config}")
    _aros_attach_bound_header_dependencies(
        "${target}" "${_owners}" "${_deferred_hashes}")
endfunction()

# Bind ordinary compiled sources to the %copy_includes declarations whose
# public headers they consume. Compiler depfiles cannot order a missing header:
# they are written only after compilation succeeds. This configure-time pass
# closes that cold-build gap for every compiled target, including fetched Port
# sources reached through aros_resolve_sources() wrappers.
function(_aros_attach_source_header_dependencies)
    _aros_prepare_staged_header_binding_index()
    get_property(_targets DIRECTORY PROPERTY BUILDSYSTEM_TARGETS)
    foreach(_target IN LISTS _targets)
        get_target_property(_type "${_target}" TYPE)
        get_target_property(_host_program_sources "${_target}"
            AROS_HOST_TARGET_SOURCES)
        if(NOT _type MATCHES
           "^(EXECUTABLE|STATIC_LIBRARY|SHARED_LIBRARY|MODULE_LIBRARY|OBJECT_LIBRARY)$"
           AND NOT _host_program_sources)
            continue()
        endif()
        if(_host_program_sources)
            set(_sources ${_host_program_sources})
            set(_source_dir "")
        else()
            get_target_property(_sources "${_target}" SOURCES)
            get_target_property(_source_dir "${_target}" SOURCE_DIR)
        endif()
        set(_scan_sources "")
        foreach(_source IN LISTS _sources)
            if(_source MATCHES "^\\$<")
                continue()
            endif()
            if(IS_ABSOLUTE "${_source}")
                set(_source_path "${_source}")
            else()
                set(_source_path "${_source_dir}/${_source}")
            endif()
            cmake_path(NORMAL_PATH _source_path)
            if(EXISTS "${_source_path}" AND NOT IS_DIRECTORY "${_source_path}")
                list(APPEND _scan_sources "${_source_path}")
                # A source that the build writes would start a new
                # configuration each time, and that one the next build step.
                get_source_file_property(_generated "${_source_path}" GENERATED)
                if(NOT _generated)
                    set_property(DIRECTORY APPEND PROPERTY
                        CMAKE_CONFIGURE_DEPENDS "${_source_path}")
                endif()
            endif()
        endforeach()
        if(NOT _scan_sources)
            continue()
        endif()
        _aros_collect_transitive_header_bindings(
            _owners _deferred_hashes TARGET "${_target}" ${_scan_sources})
        _aros_attach_bound_header_dependencies(
            "${_target}" "${_owners}" "${_deferred_hashes}")
    endforeach()
endfunction()

# CMAKE_COMPILE_WARNING_AS_ERROR is a contract for AROS-owned code. Fetched
# third-party Port sources keep their upstream warning behaviour: each one,
# whether compiled from the Ports tree or through an aros-port-sources proxy,
# gets -Wno-error after the target's -Werror. Warnings are still reported, and
# AROS sources in the same target stay strict.
function(_aros_relax_port_warning_policy)
    if(NOT CMAKE_COMPILE_WARNING_AS_ERROR OR NOT AROS_PORTS_DIR)
        return()
    endif()
    set(_roots "${AROS_PORTS_DIR}" "${CMAKE_BINARY_DIR}/CMakeFiles/aros-port-sources")
    set(_prefixes "")
    foreach(_root IN LISTS _roots)
        cmake_path(ABSOLUTE_PATH _root BASE_DIRECTORY "${CMAKE_BINARY_DIR}" NORMALIZE)
        string(REGEX REPLACE "/+$" "" _root "${_root}")
        list(APPEND _prefixes "${_root}/")
    endforeach()
    get_property(_generated GLOBAL PROPERTY AROS_PORT_GENERATED_SOURCES)
    get_property(_targets DIRECTORY PROPERTY BUILDSYSTEM_TARGETS)
    set(_relaxed 0)
    foreach(_target IN LISTS _targets)
        get_target_property(_type "${_target}" TYPE)
        if(NOT _type MATCHES
           "^(EXECUTABLE|STATIC_LIBRARY|SHARED_LIBRARY|MODULE_LIBRARY|OBJECT_LIBRARY)$")
            continue()
        endif()
        get_target_property(_sources "${_target}" SOURCES)
        get_target_property(_source_dir "${_target}" SOURCE_DIR)
        foreach(_source IN LISTS _sources)
            if(_source MATCHES "^\\$<")
                continue()
            endif()
            if(IS_ABSOLUTE "${_source}")
                set(_source_path "${_source}")
            else()
                set(_source_path "${_source_dir}/${_source}")
            endif()
            cmake_path(NORMAL_PATH _source_path)
            set(_is_port FALSE)
            if(_source_path IN_LIST _generated)
                set(_is_port TRUE)
            endif()
            foreach(_prefix IN LISTS _prefixes)
                string(FIND "${_source_path}" "${_prefix}" _position)
                if(_position EQUAL 0)
                    set(_is_port TRUE)
                    break()
                endif()
            endforeach()
            if(NOT _is_port)
                continue()
            endif()
            get_property(_options SOURCE "${_source}"
                TARGET_DIRECTORY "${_target}" PROPERTY COMPILE_OPTIONS)
            if(NOT "-Wno-error" IN_LIST _options)
                set_property(SOURCE "${_source}" TARGET_DIRECTORY "${_target}"
                    APPEND PROPERTY COMPILE_OPTIONS "-Wno-error")
                math(EXPR _relaxed "${_relaxed} + 1")
            endif()
        endforeach()
    endforeach()
    message(STATUS
        "AROS: ${_relaxed} Port source(s) report warnings without treating them as errors")
endfunction()

function(_aros_write_deferred_header_report)
    get_property(_entries GLOBAL PROPERTY AROS_DEFERRED_HEADER_UNSUPPORTED)
    get_property(_hashes GLOBAL PROPERTY AROS_DEFERRED_HEADER_HASHES)
    list(REMOVE_DUPLICATES _hashes)
    foreach(_hash IN LISTS _hashes)
        get_property(_done GLOBAL PROPERTY
            "AROS_DEFERRED_HEADER_${_hash}_MATERIALIZED")
        if(NOT _done)
            get_property(_label GLOBAL PROPERTY
                "AROS_DEFERRED_HEADER_${_hash}_LABEL")
            list(APPEND _entries "${_label}|no declared genmodule consumer")
        endif()
    endforeach()
    if(_entries)
        list(SORT _entries)
        list(REMOVE_DUPLICATES _entries)
        string(REPLACE ";" "\n" _body "${_entries}")
        file(WRITE "${_AROS_DEFERRED_HEADER_REPORT}" "${_body}\n")
        list(LENGTH _entries _count)
        message(WARNING
            "${_count} deferred header staging rule(s) remain unsupported or "
            "unbound -> ${_AROS_DEFERRED_HEADER_REPORT}")
    else()
        file(REMOVE "${_AROS_DEFERRED_HEADER_REPORT}")
    endif()
endfunction()
cmake_language(DEFER CALL _aros_write_deferred_header_report)

# aros_stage_header(SOURCE <src-relative file> DEST <root-relative file>)
#
# Stages a single header, optionally under a different name. A handful of
# modules publish headers through a hand-written Make rule rather than
# %copy_includes; those rules are arbitrary Make and cannot be transpiled
# generically, so the ones that matter are listed explicitly below.
function(aros_stage_header)
    set(oneValueArgs SOURCE DEST)
    cmake_parse_arguments(SH "" "${oneValueArgs}" "" ${ARGN})
    if(NOT SH_SOURCE OR NOT SH_DEST)
        return()
    endif()
    set(src "${AROS_SOURCE_DIR}/${SH_SOURCE}")
    if(NOT EXISTS "${src}")
        return()
    endif()
    foreach(root "${AROS_SDK_INCLUDE_DIR}" "${AROS_GENINC_DIR}")
        configure_file("${src}" "${root}/${SH_DEST}" COPYONLY)
    endforeach()
    aros_record_engine_origin("${AROS_SDK_INCLUDE_DIR}/${SH_DEST}" "${src}")
    get_property(count GLOBAL PROPERTY AROS_STAGED_HEADERS)
    math(EXPR count "${count} + 1")
    set_property(GLOBAL PROPERTY AROS_STAGED_HEADERS ${count})
endfunction()

# --- Hand-written staging rules ---------------------------------------------
#
# Some mmakefiles stage headers with a plain Make rule targeting
# `$(AROS_INCLUDES)/...` instead of %copy_includes. Those recipes are arbitrary
# Make (renames, generator tools, pattern rules), so they get a static
# counterpart here. The transpiler detects every such rule in the tree and
# declares it via aros_adhoc_header_rule(); anything not listed as handled or
# deliberately out of scope below is reported at configure time, so a rule
# added upstream is noticed here and not as a missing header much later.

# Rules with a counterpart in this file. Keys are the rule's target path
# relative to the include root.
set(AROS_ADHOC_HEADERS_HANDLED
    "hidd/pci.h"
    "hidd/thunderbolt.h"
    # Counterpart in cmake/PngLibconf.cmake, installed after libpng fetch.
    "pnglibconf.h"
    # Counterparts in cmake/GeneratedHeaders.cmake.
    "$(CURDIR)/dosboot/nomedia_image.h"
    "$(CURDIR)/bootpic_image.h"
    # libraries/mui.h is generated there by buildincludes; these are the three
    # rules that build it, copy it into the SDK and create its directory.
    "libraries/mui.h"
    "libraries/mui.h $(AROS_INCLUDES)/libraries"
    "libraries $(AROS_INCLUDES)/libraries"
    # The BSD socket header tree, staged there as well.
    "%"
)

# Rules deliberately out of scope, with the reason. Same key format; a trailing
# "*" matches a prefix.
set(AROS_ADHOC_HEADERS_OUT_OF_SCOPE
    # Bootstrapped directly by BootstrapSDK.cmake from compiler/include.
    "%.h" "%.hpp" "exec/execbase.h"
    # Host-tool generated, and only for architectures we do not build.
    "aros/m68k/*" "aros/i386/*" "aros/%.h" "asm/%.h" "exec/%.h" "aros/$(CPU)/asm.h"
    # Directory-creation rule, not a header (compiler/include/mmakefile.src:177).
    "aros/$(CPU)"
    "clib/cia_protos.h" "defines/cia.h" "proto/cia.h"
    # Hosted ports only.
    "sigcore.h"
    # Third-party libraries, not part of a bootable kickstart.
    "tiffconf.h" "tifftypes.h" "tiffinline.h"
    "libraries"
    # A pattern rule whose destination is a directory category, not a file.
    "hidd/%.h"
    # isapnp is x86 legacy and in no package.
    "$(CURDIR)/version.h"
    # libtiff's config header, substituted from a template in the port.
    "$(CURDIR)/tif_config.h"
)

# Files whose rules are ignored wholesale, because the whole subtree is out of
# scope for a bootable target.
#
# workbench/libs/ used to be listed here and should not have been: it hid the
# rules for libraries/mui.h, which 215 compile failures depended on, and for
# reqtools.h with another 62. Ignoring a subtree wholesale silences exactly the
# reports this mechanism exists for.
set(AROS_ADHOC_HEADER_FILES_IGNORED
    "arch/.unmaintained/"
    "tools/"
)

set_property(GLOBAL PROPERTY AROS_ADHOC_HEADERS_UNKNOWN "")

# aros_adhoc_header_rule(FILE <mmakefile> LINE <n> ROOT <root> DEST <path>
#                        PREREQS <text>)
#
# Called from the generated target file for every hand-written header rule the
# transpiler found. Records the ones nobody has accounted for.
#
# ROOT is the generated root the target sits in. $(AROS_INCLUDES) and
# $(GENINCDIR) mean the header is staged into the SDK; $(GENDIR) means it is
# private to its own module. The allowlists below key on DEST alone, which
# stays unambiguous because a $(GENDIR) destination is always prefixed with
# $(CURDIR).
function(aros_adhoc_header_rule)
    set(oneValueArgs FILE LINE ROOT DEST PREREQS)
    cmake_parse_arguments(AR "" "${oneValueArgs}" "" ${ARGN})
    if(NOT AR_DEST)
        return()
    endif()

    # Exact Python/Bison capabilities are declared before the residual header
    # audit. If one already owns this build-tree output, the dependency-only
    # or target-specific-variable line is not an unhandled staging rule.
    separate_arguments(_adhoc_destinations UNIX_COMMAND "${AR_DEST}")
    set(_adhoc_all_owned TRUE)
    foreach(_adhoc_destination IN LISTS _adhoc_destinations)
        if(IS_ABSOLUTE "${_adhoc_destination}")
            set(_adhoc_output "${_adhoc_destination}")
        else()
            set(_adhoc_output "${AR_ROOT}${_adhoc_destination}")
        endif()
        if(NOT _adhoc_output MATCHES "^${CMAKE_BINARY_DIR}/")
            set(_adhoc_all_owned FALSE)
            break()
        endif()
        string(SHA256 _adhoc_output_key "${_adhoc_output}")
        get_property(_adhoc_python_owner GLOBAL PROPERTY
            "AROS_PYTHON_OUTPUT_OWNER_${_adhoc_output_key}")
        if(NOT _adhoc_python_owner)
            set(_adhoc_all_owned FALSE)
            break()
        endif()
    endforeach()
    if(_adhoc_destinations AND _adhoc_all_owned)
        return()
    endif()

    foreach(prefix IN LISTS AROS_ADHOC_HEADER_FILES_IGNORED)
        if(AR_FILE MATCHES "^${prefix}")
            return()
        endif()
    endforeach()

    # compiler/softfloat/mmakefile.src:291 generates its private platform.h
    # through cmake/GeneratedHeaders.cmake.  Keep this ownership file-specific:
    # a broad $(CURDIR)/platform.h allowlist would hide an unrelated future
    # hand-written header rule with the same legacy spelling.
    if(AR_FILE STREQUAL "compiler/softfloat/mmakefile.src" AND
       AR_DEST STREQUAL "$(CURDIR)/platform.h")
        return()
    endif()

    # workbench/libs/freetype2/mmakefile.src:165 generates ftoption.h from
    # the fetched FreeType source with four target-specific substitutions.
    # Its exact CMake counterpart is installed after the generated graph in
    # FreetypeOptions.cmake.  Keep this file-specific so a newly added
    # FreeType header rule is still reported rather than hidden by a prefix.
    if(AR_FILE STREQUAL "workbench/libs/freetype2/mmakefile.src" AND
       AR_DEST STREQUAL "freetype/config/$(FT2OPTIONFILE)")
        return()
    endif()

    # The two HEIC port headers are concrete, fetch-dependent outputs of
    # HeicVersionHeaders.cmake. Keep this acknowledgement file-specific so a
    # future datatype rule still reaches the unknown-rule audit.
    if(AR_FILE STREQUAL "workbench/classes/datatypes/heic/mmakefile.src" AND
       (AR_DEST STREQUAL "$(CURDIR)/libde265/de265-version.h" OR
        AR_DEST STREQUAL "$(CURDIR)/libheif/heif_version.h"))
        return()
    endif()

    if(AR_DEST IN_LIST AROS_ADHOC_HEADERS_HANDLED)
        return()
    endif()

    foreach(pat IN LISTS AROS_ADHOC_HEADERS_OUT_OF_SCOPE)
        if(AR_DEST STREQUAL pat)
            return()
        endif()
        if(pat MATCHES "\\*$")
            string(REGEX REPLACE "\\*$" "" stem "${pat}")
            if(AR_DEST MATCHES "^${stem}")
                return()
            endif()
        endif()
    endforeach()

    get_property(unknown GLOBAL PROPERTY AROS_ADHOC_HEADERS_UNKNOWN)
    list(APPEND unknown
         "${AR_ROOT}${AR_DEST} <- ${AR_PREREQS}  (${AR_FILE}:${AR_LINE})")
    set_property(GLOBAL PROPERTY AROS_ADHOC_HEADERS_UNKNOWN "${unknown}")
endfunction()

# Counterparts for the handled rules above. Both rename on the way in.
#   rom/hidds/pci/mmakefile.src:17
aros_stage_header(SOURCE "rom/hidds/pci/include/pci_hidd.h" DEST "hidd/pci.h")
#   rom/hidds/thunderbolt/mmakefile.src:8
aros_stage_header(SOURCE "rom/hidds/thunderbolt/include/thunderbolt_hidd.h"
                  DEST "hidd/thunderbolt.h")

# =============================================================================
# Include path propagation
# =============================================================================
#
# The historic build feeds each module's USER_INCLUDES into its CFLAGS. The
# transpiler resolves those into an INCLUDES list, plus an ARCH_INCLUDES list of
# "<tag>|<path>" pairs coming from %set_archincludes declarations in the arch/
# tree. The tags that apply to this configuration are computed once here.
#
# MetaMake FAMILY is empty for the bare-metal pc/raspi targets; hosted ports
# may set it to "unix". Keep the standalone include usable without the
# top-level cache declaration, but do not infer FAMILY from the platform.
if(NOT DEFINED AROS_TARGET_FAMILY)
    set(AROS_TARGET_FAMILY "")
endif()

# Tag forms used by %set_archincludes across the tree, most specific first:
# "<platform>-<cpu>", "<platform>", "<cpu>", an explicit nonempty FAMILY,
# then the bare-metal group "native".
set(AROS_ARCH_INCLUDE_TAGS
    "${AROS_TARGET_PLATFORM}-${AROS_TARGET_CPU}"
    "${AROS_TARGET_PLATFORM}"
    "${AROS_TARGET_CPU}"
)
if(NOT "${AROS_TARGET_FAMILY}" STREQUAL "")
    list(APPEND AROS_ARCH_INCLUDE_TAGS "${AROS_TARGET_FAMILY}")
endif()
list(APPEND AROS_ARCH_INCLUDE_TAGS "native")


# aros_gate_arch(<target> <directory>)
#
# Keeps a target out of `all` when its sources live under an arch/ directory
# belonging to a different architecture. The transpiler is target-agnostic and
# emits every declaration it finds, so without this `ninja all` tries to build
# the PowerPC and Windows-hosted kernels against an x86 SDK. 45 objects failed
# that way, with errors that look like missing headers.
#
# Excluded rather than dropped: the target stays in the build graph and can be
# named explicitly, which is what makes it possible to check whether it would
# build at all.
function(aros_gate_arch target directory)
    if(NOT directory OR NOT TARGET ${target})
        return()
    endif()
    set_property(TARGET ${target} PROPERTY AROS_RECIPE_DIRECTORY "${directory}")
    file(RELATIVE_PATH _rel "${AROS_SOURCE_DIR}" "${directory}")
    if(NOT _rel MATCHES "^arch/([^/]+)")
        return()
    endif()
    set(_arch_dir "${CMAKE_MATCH_1}")
    if(_arch_dir IN_LIST AROS_ARCH_SOURCE_DIRS)
        return()
    endif()
    set_target_properties(${target} PROPERTIES EXCLUDE_FROM_ALL TRUE)
    set_property(TARGET ${target} PROPERTY AROS_FOREIGN_ARCH TRUE)
    get_property(_n GLOBAL PROPERTY AROS_FOREIGN_ARCH_TARGETS)
    list(APPEND _n "${target} (arch/${_arch_dir})")
    set_property(GLOBAL PROPERTY AROS_FOREIGN_ARCH_TARGETS "${_n}")
endfunction()

# aros_gate_platform(TARGET <target> PLATFORMS <platform>... [REASON <text>])
#
# Keeps an otherwise source-tree-neutral target out of `all` when it is tied
# to a particular hosted platform. Unlike a target below arch/, there is no
# directory name from which aros_gate_arch() can infer that restriction. The
# target remains addressable for its supported platform and is reported at
# configure time instead of failing later on an unavailable hosted API.
# aros_apply_includes(<target> [MODULE_DIR <dir>] INCLUDES <dirs...>
#                     ARCH_INCLUDES <tag|dir...>)
#
# Adds the include directories the transpiler resolved. Non-existent
# directories are dropped: an unmapped Make variable or a stale path then shows
# up as a missing header rather than as a confusing CMake include entry.
#
# MODULE_DIR is the module's own source directory. config/make.tmpl:31 passes it
# to every compile, and modules rely on it: a `##begin cdefprivate` block
# typically does `#include "<mod>_intern.h"`, and that block ends up in
# <mod>_libdefs.h under the SDK, from where the private header is only reachable
# through the search path.
function(aros_apply_includes target_name)
    # The port header owners may be declared later in the generated file.
    set_property(GLOBAL APPEND PROPERTY AROS_SDK_CONSUMERS "${target_name}")
    set(oneValueArgs MODULE_DIR)
    set(multiValueArgs INCLUDES ARCH_INCLUDES)
    cmake_parse_arguments(INC "" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    # A header name can exist at several levels, and the first match wins, so
    # order matters:
    #
    #   1. the module's generated tree (its private <mod>_libdefs.h)
    #   2. ARCH_INCLUDES from %set_archincludes
    #   3. INCLUDES, i.e. the mmakefile's USER_INCLUDES
    #   4. MODULE_DIR last
    #
    # Step 2 precedes step 3 because that is where the reference puts it:
    # rom/exec writes
    #   PRIV_EXEC_INCLUDES = $(TARGET_EXEC_INCLUDES) -I$(SRCDIR)/rom/exec ...
    # with the architecture variable first, and the transpiler emits that
    # variable separately as ARCH_INCLUDES, losing its position in the list.
    # With rom/exec first, rom/exec/exec_platform.h would shadow
    # arch/all-pc/exec/exec_platform.h and the kernel headers it pulls in would
    # never be reached.
    #
    # MODULE_DIR is only the implicit fallback that lets `#include "x_intern.h"`
    # resolve; the reference build passes it as an -iquote path, which does not
    # take part in `<...>` lookup at all. Putting it first would let
    # rom/timer/timer_platform.h shadow arch/all-pc/timer/timer_platform.h,
    # and the platform struct would come out missing its fields.
    set(GEN_DIRS "")
    set(ARCH_DIRS "")
    set(NAMESPACE_DIRS "")
    set(GENERIC_DIRS "")
    set(FALLBACK_DIRS "")

    if(INC_MODULE_DIR AND IS_DIRECTORY "${INC_MODULE_DIR}")
        file(RELATIVE_PATH _rel "${AROS_SOURCE_DIR}" "${INC_MODULE_DIR}")
        if(_rel AND NOT _rel MATCHES "^\\.\\.")
            set(_gen "${CMAKE_BINARY_DIR}/gen/${_rel}")
            if(IS_DIRECTORY "${_gen}")
                list(APPEND GEN_DIRS "${_gen}")
            endif()
        endif()
        list(APPEND FALLBACK_DIRS "${INC_MODULE_DIR}")
    endif()

    # Reproduce these libc namespaces in their semantic order before the
    # common SDK root. The fixed order is semantic. Do not inherit a
    # reversed order from an assignment assembled through several Make variables.
    foreach(_namespace IN ITEMS
            "${AROS_SDK_INCLUDE_DIR}/aros/posixc"
            "${AROS_SDK_INCLUDE_DIR}/aros/stdc")
        if(_namespace IN_LIST INC_INCLUDES)
            file(MAKE_DIRECTORY "${_namespace}")
            list(APPEND NAMESPACE_DIRS "${_namespace}")
        endif()
    endforeach()

    set(_binary_root "${CMAKE_BINARY_DIR}")
    set(_ports_root "${AROS_PORTS_DIR}")
    cmake_path(NORMAL_PATH _binary_root)
    if(_ports_root)
        cmake_path(NORMAL_PATH _ports_root)
    endif()

    set(_port_includes "")
    foreach(d IN LISTS INC_INCLUDES)
        if(d IN_LIST NAMESPACE_DIRS)
            continue()
        endif()
        # A path inside the build tree normally holds generated files, so it
        # may not exist yet at configure time: rom/dos asks for
        # -I$(GENDIR)/$(CURDIR)/dos, which only appears once its catalog
        # headers are built. Fetch-owned paths below Ports are the exception:
        # keep the include entry, but never pre-create an archive's extraction
        # root. aros-fetch is the sole owner of those trees and deliberately
        # rejects an existing destination without a completion stamp.
        cmake_path(IS_PREFIX _binary_root "${d}" NORMALIZE _in_build)
        set(_in_ports FALSE)
        if(_ports_root)
            cmake_path(IS_PREFIX _ports_root "${d}" NORMALIZE _in_ports)
        endif()
        # Behind the SDK, for the quoted form too. Zune classes and codesets
        # keep a copy of <libraries/mui.h> next to headers of their own.
        if(d IN_LIST AROS_LATE_INCLUDES)
            if(_in_build OR IS_DIRECTORY "${d}")
                target_compile_options(${target_name} PRIVATE "-idirafter${d}")
            endif()
            continue()
        endif()
        if(_in_ports)
            list(APPEND _port_includes "${d}")
        endif()
        if(_in_build)
            if(NOT _in_ports)
                file(MAKE_DIRECTORY "${d}")
            endif()
            list(APPEND GENERIC_DIRS "${d}")
        elseif(IS_DIRECTORY "${d}")
            list(APPEND GENERIC_DIRS "${d}")
        endif()
    endforeach()

    if(NAMESPACE_DIRS)
        list(REMOVE_DUPLICATES NAMESPACE_DIRS)
        if(AROS_SYSTEM_NAMESPACES)
            target_include_directories(${target_name} SYSTEM BEFORE PRIVATE ${NAMESPACE_DIRS})
        else()
            set(_angle_namespaces ${NAMESPACE_DIRS})
            if(AROS_TOOLCHAIN STREQUAL "gnu")
                list(PREPEND _angle_namespaces "${AROS_GENINC_DIR}")
            endif()
            target_include_directories(${target_name} BEFORE PRIVATE ${_angle_namespaces})
        endif()
    endif()

    foreach(pair IN LISTS INC_ARCH_INCLUDES)
        # Split "<tag>|<path>"; a path may not contain "|".
        string(FIND "${pair}" "|" sep)
        if(sep LESS 0)
            continue()
        endif()
        string(SUBSTRING "${pair}" 0 ${sep} tag)
        math(EXPR rest "${sep} + 1")
        string(SUBSTRING "${pair}" ${rest} -1 path)

        if(NOT tag IN_LIST AROS_ARCH_INCLUDE_TAGS)
            continue()
        endif()
        if(IS_DIRECTORY "${path}")
            list(APPEND ARCH_DIRS "${path}")
        endif()
    endforeach()

    # Implicit module paths are quote-only, just as compile_q's CFLAGS_IQUOTE.
    # Making either the generated module tree or MODULE_DIR an -I directory
    # lets private names (e.g. classes/string.h) shadow libc <string.h>, even
    # when the runtime namespace is correctly marked SYSTEM. Explicit source
    # INCLUDES and ARCH_INCLUDES retain their ordinary angle-header lookup.
    set(DIRS ${ARCH_DIRS} ${GENERIC_DIRS})
    # What a recipe names with -iquote only stays out of the <...> lookup. BFS
    # keeps a <stdint.h> of its own in such a directory.
    if(AROS_QUOTE_INCLUDES)
        list(REMOVE_ITEM DIRS ${AROS_QUOTE_INCLUDES})
        list(REMOVE_ITEM _port_includes ${AROS_QUOTE_INCLUDES})
    endif()

    if(DIRS)
        list(REMOVE_DUPLICATES DIRS)
        # A leading, explicit private include tree supplies the module's
        # platform headers. Do not let inherited SDK directories shadow it.
        # Keep architecture overrides first and implicit paths quote-only.
        if(INC_MODULE_DIR AND GENERIC_DIRS)
            list(GET GENERIC_DIRS 0 _first_include)
            if(_first_include STREQUAL "${INC_MODULE_DIR}/include")
                target_include_directories(${target_name} BEFORE PRIVATE
                    ${ARCH_DIRS} "${_first_include}")
                list(REMOVE_ITEM DIRS ${ARCH_DIRS} "${_first_include}")
            endif()
        endif()
        if(DIRS AND _port_includes)
            # The SDK roots keep their place behind the C and POSIX namespaces.
            # A recipe that names $(AROS_INCLUDES) would otherwise get the plain
            # C <errno.h> and <time.h> of the root instead of the POSIX ones.
            set(_sdk_roots ${DIRS})
            list(REMOVE_ITEM DIRS "${AROS_SDK_INCLUDE_DIR}" "${AROS_GENINC_DIR}")
            if(DIRS)
                list(REMOVE_ITEM _sdk_roots ${DIRS})
                target_include_directories(${target_name} BEFORE PRIVATE ${DIRS})
            endif()
            target_include_directories(${target_name} PRIVATE ${_sdk_roots})
        elseif(DIRS)
            target_include_directories(${target_name} PRIVATE ${DIRS})
        endif()
    endif()

    # A generated header can share its name with a system header: rom/dos
    # generates strings.h, and the SDK also stages the POSIX strings.h. The
    # historic build has no conflict, because %build_catalogs writes the
    # generated one next to the sources, where `#include "strings.h"` finds it
    # before any -I path.
    #
    # -iquote reproduces that without writing into the source tree: it applies
    # only to the quoted form and is searched ahead of every -I, so `<strings.h>`
    # still reaches the POSIX header.
    #
    # The order has to be the same as for -I, ARCH_DIRS included. Leaving them
    # out put every -iquote path ahead of every architecture path, so
    # `#include "kernel_debug.h"` in arch/x86_64-pc/kernel resolved to
    # rom/kernel's header instead of arch/all-pc's, and __cli went missing.
    #
    # A port can wrap a system header and reach the real one with
    # #include_next. That continues behind the directory of the wrapper, so a
    # directory in both lists finds the wrapper again and never the system
    # header. The directories of a recipe that builds a port are therefore only
    # in the -I list, as in the historic build, and lead it instead.
    set(QUOTE_DIRS
        ${GEN_DIRS} ${ARCH_DIRS} ${NAMESPACE_DIRS}
        ${GENERIC_DIRS} ${FALLBACK_DIRS})
    if(_port_includes)
        set(QUOTE_DIRS ${GEN_DIRS} ${ARCH_DIRS} ${NAMESPACE_DIRS}
            ${AROS_QUOTE_INCLUDES} ${FALLBACK_DIRS})
        list(REMOVE_ITEM QUOTE_DIRS ${_port_includes})
    endif()
    if(QUOTE_DIRS)
        list(REMOVE_DUPLICATES QUOTE_DIRS)
        set(_quote_options "")
        foreach(d IN LISTS QUOTE_DIRS)
            list(APPEND _quote_options "-iquote${d}")
        endforeach()
        aros_add_quote_options(${target_name} ${_quote_options})
    endif()
endfunction()

# Bind one complete MetaMake library list after all currently available target
# names are known.  Keeping this separate from the public helper lets a
# forward reference retain its original group and item order instead of
# splitting the link line into "already declared" and "declared later"
# fragments.
function(_aros_bind_link_libraries target_name)
    if(NOT TARGET "${target_name}")
        return()
    endif()

    set(CLEAN_LIBS "")
    set(_client_namespace_includes "")
    foreach(lib ${ARGN})
        if(lib STREQUAL "debug" OR lib STREQUAL "optimized" OR lib STREQUAL "general")
            # Avoid CMake build-type keywords
        elseif(TARGET ${lib})
            get_target_property(_archive "${lib}" AROS_GENERATED_ARCHIVE)
            if(_archive)
                add_dependencies("${target_name}" "${lib}")
                list(APPEND CLEAN_LIBS "${_archive}")
            else()
                list(APPEND CLEAN_LIBS "${lib}")
            endif()
            get_target_property(_namespace_includes "${lib}"
                AROS_CLIENT_NAMESPACE_INCLUDES)
            if(_namespace_includes AND
               NOT _namespace_includes STREQUAL
                   "_namespace_includes-NOTFOUND")
                foreach(_namespace_include IN LISTS _namespace_includes)
                    if(_namespace_include STREQUAL
                       "${AROS_SDK_INCLUDE_DIR}/aros/posixc")
                        # A provider's relative-runtime prototype namespace is
                        # implicit on its consumer, unlike source INCLUDES.
                        list(APPEND _client_namespace_includes
                            "${AROS_DEFAULT_POSIXC_INCLUDE}")
                    else()
                        list(APPEND _client_namespace_includes
                            "${_namespace_include}")
                    endif()
                endforeach()
            endif()
        endif()
    endforeach()
    if(_client_namespace_includes)
        list(REMOVE_DUPLICATES _client_namespace_includes)
        # A client archive whose config declares relative C-runtime libraries
        # exposes prototypes using those namespaces.  Propagate only those
        # proven include roots to its consumers.
        #
        # Not BEFORE. This call runs after the target's own prepends, so BEFORE
        # put the propagated namespace ahead of everything, including the
        # target's own. compiler-posixc links stdc_rel, so it came out with
        # aros/stdc first and aros/posixc second, and a bare <limits.h> then
        # resolved to the C99 variant instead of the POSIX superset that
        # includes it. 179 build steps failed on PASS_MAX, PATH_MAX, off_t,
        # EBADF and EISDIR while every header was staged correctly.
        #
        # Appending is sufficient for the stated purpose: the directory-level
        # include_directories() above already lists aros/posixc and aros/stdc,
        # in that order, ahead of the common SDK root, so a propagated
        # namespace needs no help to be found before it.
        target_include_directories(${target_name} PRIVATE
            ${_client_namespace_includes})
    endif()
    if(CLEAN_LIBS)
        # MetaMake's link_module_q rescans the explicit uselibs/rellibs as a
        # group. Keep the marker tokens in the link-item lane. The canonical
        # AROS rule invokes ld.lld directly, while a development host without
        # LLD retains CMake's compiler-driver rule and must forward the same
        # tokens through that driver explicitly.
        if(AROS_LLD_BIN OR AROS_LINKER_BIN)
            set(_group_start --start-group)
            set(_group_end --end-group)
        else()
            set(_group_start -Wl,--start-group)
            set(_group_end -Wl,--end-group)
        endif()
        target_link_libraries(${target_name} PRIVATE
            ${_group_start} ${CLEAN_LIBS} ${_group_end})
    endif()
endfunction()

# Helper to filter CMake keyword collisions in link libraries.  Generated
# declarations are sorted for reproducibility, not dependency order, so a
# consumer may legitimately precede its provider.  CMake's TARGET predicate is
# false for that forward reference at the point the consumer macro runs.  Save
# the complete invocation and bind it once every concrete declaration exists;
# truly unknown names are still discarded by _aros_bind_link_libraries, as
# they were before.
function(aros_link_libraries target_name)
    if(NOT TARGET "${target_name}")
        return()
    endif()

    set(_has_forward_reference FALSE)
    foreach(lib ${ARGN})
        if(lib STREQUAL "debug" OR lib STREQUAL "optimized" OR
           lib STREQUAL "general")
            continue()
        endif()
        if(NOT TARGET "${lib}")
            set(_has_forward_reference TRUE)
            break()
        endif()
    endforeach()

    if(NOT _has_forward_reference)
        _aros_bind_link_libraries("${target_name}" ${ARGN})
        return()
    endif()

    get_property(_serial GLOBAL PROPERTY AROS_DEFERRED_LINK_SERIAL)
    if(NOT _serial)
        set(_serial 0)
    endif()
    math(EXPR _serial "${_serial} + 1")
    set_property(GLOBAL PROPERTY AROS_DEFERRED_LINK_SERIAL "${_serial}")
    set_property(GLOBAL APPEND PROPERTY AROS_DEFERRED_LINK_IDS "${_serial}")
    set_property(GLOBAL PROPERTY
        "AROS_DEFERRED_LINK_${_serial}_TARGET" "${target_name}")
    set_property(GLOBAL PROPERTY
        "AROS_DEFERRED_LINK_${_serial}_LIBRARIES" "${ARGN}")

    # The generated file finalises immediately after its concrete target
    # section.  This directory-end fallback also covers hand-written callers
    # which introduce another forward reference later in configuration.
    cmake_language(DEFER CALL aros_finalize_link_libraries)
endfunction()

function(aros_finalize_link_libraries)
    get_property(_ids GLOBAL PROPERTY AROS_DEFERRED_LINK_IDS)
    if(NOT _ids)
        return()
    endif()

    # Clear the queue before binding so this function is idempotent and a
    # directory-end deferred call cannot replay an already applied link list.
    set_property(GLOBAL PROPERTY AROS_DEFERRED_LINK_IDS "")
    foreach(_id IN LISTS _ids)
        get_property(_target GLOBAL PROPERTY
            "AROS_DEFERRED_LINK_${_id}_TARGET")
        get_property(_libraries GLOBAL PROPERTY
            "AROS_DEFERRED_LINK_${_id}_LIBRARIES")
        if(TARGET "${_target}")
            _aros_bind_link_libraries("${_target}" ${_libraries})
        endif()
        set_property(GLOBAL PROPERTY
            "AROS_DEFERRED_LINK_${_id}_TARGET" "")
        set_property(GLOBAL PROPERTY
            "AROS_DEFERRED_LINK_${_id}_LIBRARIES" "")
    endforeach()
endfunction()

# Apply the graph-validated declaration-local USER_LDFLAGS snapshot. MetaMake
# places this lane after the objects. Only `-l<name>` items with a proven public
# archive producer or an exact matching private `-L` directory reach this
# point. CMake may therefore emit them in <LINK_LIBRARIES> even though the
# canonical rule invokes ld.lld rather than a compiler driver.
function(aros_apply_link_options target_name)
    if(TARGET "${target_name}" AND ARGN)
        target_link_directories("${target_name}" PRIVATE
            "${AROS_DEVELOPER_LIB_DIR}")
        # CMake normally appends transitive interface libraries after all
        # direct operands. An explicit archive pattern occupies a position
        # in the native link line, including relative to later -l options.
        set(_ordered "")
        set(_in_group FALSE)
        foreach(_item IN LISTS ARGN)
            if(_item MATCHES "^--(start|end)-group$")
                string(COMPARE EQUAL "${_item}" "--start-group" _in_group)
            endif()
            if(NOT (AROS_LLD_BIN OR AROS_LINKER_BIN) AND
               _item MATCHES "^--(start-group|end-group|wrap=[A-Za-z_][A-Za-z0-9_]*)$")
                list(APPEND _ordered "-Wl,${_item}")
                continue()
            endif()
            if(TARGET "${_item}")
                get_property(_group TARGET "${_item}" PROPERTY AROS_ORDERED_ARCHIVE_GROUP)
                if(_group)
                    add_dependencies("${target_name}" "${_item}")
                    if(_in_group)
                        # The recipe rescans these archives itself, and a
                        # linker rejects a group inside a group.
                        get_property(_group TARGET "${_item}" PROPERTY AROS_ORDERED_ARCHIVES)
                    endif()
                    list(APPEND _ordered ${_group})
                    continue()
                endif()
            endif()
            list(APPEND _ordered "${_item}")
        endforeach()
        target_link_libraries("${target_name}" PRIVATE ${_ordered})
    endif()
endfunction()

# MetaMake library prerequisites order compilation without linking the
# archives. Carry only the public header contract across these edges. Walk
# from providers after all edges exist, stopping at non-library consumers.
# A metatarget with the provider as its only prerequisite is another name for
# it, as in `<owner>-$(AROS_TOOLCHAIN)` rules which select the provider.
function(_aros_bind_external_headers)
    get_property(_providers GLOBAL PROPERTY AROS_EXTERNAL_HEADER_PROVIDERS)
    foreach(_provider IN LISTS _providers)
        get_property(_interface TARGET "${_provider}" PROPERTY AROS_EXTERNAL_INTERFACE_TARGET)
        get_property(_dirs TARGET "${_interface}" PROPERTY INTERFACE_INCLUDE_DIRECTORIES)
        set(_queue "${_provider}")
        get_property(_aliases TARGET "${_provider}" PROPERTY AROS_HEADER_ALIASES)
        foreach(_alias IN LISTS _aliases)
            get_property(_prerequisites TARGET "${_alias}" PROPERTY MANUALLY_ADDED_DEPENDENCIES)
            list(REMOVE_DUPLICATES _prerequisites)
            if("${_prerequisites}" STREQUAL "${_provider}")
                list(APPEND _queue "${_alias}")
            endif()
        endforeach()
        set(_seen "")
        while(_queue)
            list(POP_FRONT _queue _node)
            get_property(_consumers TARGET "${_node}" PROPERTY AROS_HEADER_CONSUMERS)
            foreach(_consumer IN LISTS _consumers)
                if(_consumer IN_LIST _seen)
                    continue()
                endif()
                list(APPEND _seen "${_consumer}")
                add_dependencies("${_consumer}" "${_provider}")
                target_include_directories("${_consumer}" PRIVATE ${_dirs})
                get_target_property(_kind "${_consumer}" TYPE)
                if(_kind STREQUAL "STATIC_LIBRARY")
                    list(APPEND _queue "${_consumer}")
                endif()
            endforeach()
        endwhile()
    endforeach()
endfunction()

# Attach a generated MetaMake edge and mirror it to %build_progs members.
# CMake dependencies point from an aggregate to its prerequisites, so a fetch
# attached only to the aggregate does not constrain a direct Ninja build of an
# individual program. The group records its realised member targets below.
function(aros_add_target_dependency target_name dependency)
    if(NOT TARGET "${target_name}" OR NOT TARGET "${dependency}")
        return()
    endif()
    get_target_property(_target_is_foreign "${target_name}" AROS_FOREIGN_ARCH)
    get_target_property(_dependency_is_foreign "${dependency}" AROS_FOREIGN_ARCH)
    if(_dependency_is_foreign AND NOT _target_is_foreign)
        # EXCLUDE_FROM_ALL alone is not transitive: a common meta target can
        # otherwise pull an ARM-only producer back into an x86 build. Make's
        # architecture-selected directory graph has no such edge.
        return()
    endif()
    add_dependencies("${target_name}" "${dependency}")

    # A recursive-copy owner wraps a stamp-producing custom target. An edge
    # on the wrapper alone makes the copy and its prerequisite siblings.
    # Mirror it to the command target so #MM prerequisites complete before
    # staging bytes, including dependencies declared after the copy helper.
    get_property(_copy_target TARGET "${target_name}"
        PROPERTY AROS_RECURSIVE_COPY_TARGET)
    if(_copy_target)
        if(NOT TARGET "${_copy_target}")
            message(FATAL_ERROR
                "${target_name}: recursive copy command target is missing: ${_copy_target}")
        endif()
        add_dependencies("${_copy_target}" "${dependency}")
    endif()

    # Output-producing #MM prerequisites may publish a private generated
    # include directory. Apply it only to compilable consumers, preserving
    # quoted-include semantics and avoiding directory-wide global includes.
    get_property(_generated_include TARGET "${dependency}"
        PROPERTY AROS_GENERATED_INCLUDE_DIRECTORY)
    get_target_property(_dependency_type "${dependency}" TYPE)
    get_property(_external TARGET "${dependency}" PROPERTY AROS_EXTERNAL_INTERFACE_TARGET SET)
    get_target_property(_target_type "${target_name}" TYPE)
    if(_external AND _target_type STREQUAL "UTILITY")
        set_property(TARGET "${dependency}" APPEND PROPERTY
            AROS_HEADER_ALIASES "${target_name}")
    endif()
    set(_include_consumers "${target_name}")
    get_target_property(_sdk_objects "${target_name}" AROS_SDK_OBJECT_COMPILE_TARGETS)
    if(_sdk_objects AND NOT _sdk_objects STREQUAL "_sdk_objects-NOTFOUND")
        list(APPEND _include_consumers ${_sdk_objects})
    endif()
    _aros_literal_header_consumers("${target_name}" _literal_consumers)
    list(APPEND _include_consumers ${_literal_consumers})

    get_target_property(_members "${target_name}" AROS_PROGRAM_GROUP_MEMBERS)
    if(_members AND NOT _members STREQUAL "_members-NOTFOUND")
        list(APPEND _include_consumers ${_members})
    endif()
    list(REMOVE_DUPLICATES _include_consumers)
    foreach(_consumer IN LISTS _include_consumers)
        if(NOT TARGET "${_consumer}")
            continue()
        endif()
        if(NOT "${_consumer}" STREQUAL "${target_name}")
            add_dependencies("${_consumer}" "${dependency}")
        endif()
        get_target_property(_consumer_type "${_consumer}" TYPE)
        if(NOT _consumer_type MATCHES
                "^(EXECUTABLE|STATIC_LIBRARY|SHARED_LIBRARY|MODULE_LIBRARY|OBJECT_LIBRARY)$")
            continue()
        endif()
        if(_external OR _dependency_type MATCHES "^(STATIC_LIBRARY|UTILITY)$")
            set_property(TARGET "${dependency}" APPEND PROPERTY
                AROS_HEADER_CONSUMERS "${_consumer}")
        endif()
        if(_generated_include)
            get_target_property(_attached "${_consumer}"
                AROS_GENERATED_DEPENDENCY_INCLUDE_DIRS)
            if(NOT "${_generated_include}" IN_LIST _attached)
                aros_add_quote_options("${_consumer}" BEFORE
                    "-iquote${_generated_include}")
                set_property(TARGET "${_consumer}" APPEND PROPERTY
                    AROS_GENERATED_DEPENDENCY_INCLUDE_DIRS
                    "${_generated_include}")
            endif()
        endif()
    endforeach()
endfunction()

# The generated full-tree graph creates linklibs-startup only after this
# module is loaded. Bind its aggregate edge at that point, while preserving a
# fail-closed error if a locked consumer ever loses the linker-visible object.
function(aros_bind_cxx_startup_target target_name)
    if(AROS_NATIVE_CONSUMER_CONTRACT OR AROS_NATIVE_CONSUMER_CONTRACT_VALIDATED)
        _aros_native_source_selection_validated(_source_selected)
        return()
    endif()
    if(AROS_NATIVE_BUILD_CONTRACT_VALIDATED)
        # Source-derived owners carry their own prerequisite edges. Actual
        # C++ consumers validate their required role when they are created.
        return()
    endif()
    if(NOT AROS_CROSS_TOOLCHAIN_ROOT)
        return()
    endif()
    if(NOT TARGET "${target_name}")
        message(FATAL_ERROR
            "Locked AROS C++ consumer requires aggregate target ${target_name}")
    endif()
    if(NOT AROS_CXX_STARTUP_TARGET OR
       NOT TARGET "${AROS_CXX_STARTUP_TARGET}")
        message(FATAL_ERROR
            "Locked AROS C++ consumer has no cxx-startup producer target")
    endif()
    # A plain edge: the aggregate may own these objects itself, and an edge
    # mirrored to its compile targets would close a cycle.
    add_dependencies("${target_name}" "${AROS_CXX_STARTUP_TARGET}")
endfunction()

function(aros_bind_c_startup_target target_name)
    if(AROS_NATIVE_CONSUMER_CONTRACT OR AROS_NATIVE_CONSUMER_CONTRACT_VALIDATED)
        _aros_native_source_selection_validated(_source_selected)
        return()
    endif()
    if(AROS_NATIVE_BUILD_CONTRACT_VALIDATED)
        # No legacy guessed objects or header edges in a source-native graph.
        # The program consumer checks the source-owned startup role itself.
        return()
    endif()
    if(NOT TARGET "${target_name}" OR
       NOT TARGET "${AROS_C_STARTUP_TARGET}")
        message(FATAL_ERROR
            "AROS program startup requires aggregate ${target_name} and a producer")
    endif()
    foreach(_include_target IN ITEMS compiler-stdc-includes
            compiler-posixc-includes kernel-task-includes kernel-dos-includes)
        if(NOT TARGET "${_include_target}")
            message(FATAL_ERROR
                "AROS program startup requires generated headers from ${_include_target}")
        endif()
        aros_add_target_dependency(aros-c-startup-objects "${_include_target}")
        aros_add_target_dependency(aros-c-detach-objects "${_include_target}")
    endforeach()
    add_dependencies("${target_name}" "${AROS_C_STARTUP_TARGET}")
    # The startup aggregate publishes detach.o even for builds without
    # detached programs. Only detached programs link this object.
    add_dependencies("${target_name}" "${AROS_C_DETACH_TARGET}")
endfunction()

function(aros_attach_program_startup target_name no_startup)
    if(no_startup)
        return()
    endif()
    if(NOT TARGET "${target_name}" OR
       NOT TARGET "${AROS_C_STARTUP_TARGET}")
        message(FATAL_ERROR "${target_name}: AROS program startup producer is missing")
    endif()
    add_dependencies("${target_name}" "${AROS_C_STARTUP_TARGET}")
    target_link_libraries("${target_name}" PRIVATE "${_aros_c_startup_output}")
    if(ARGN)
        if(NOT AROS_C_DETACH_TARGET OR NOT TARGET "${AROS_C_DETACH_TARGET}")
            message(FATAL_ERROR "${target_name}: AROS detached startup producer is missing")
        endif()
        add_dependencies("${target_name}" "${AROS_C_DETACH_TARGET}")
        target_link_libraries("${target_name}" PRIVATE "${_aros_c_detach_output}")
    endif()
endfunction()

# A fetched source named without its suffix cannot be a Ninja source node: the
# archive is deliberately absent at configure time. Marking that path GENERATED
# looks tempting, but CMake then gives it target-order dependencies. If two
# dependent targets compile the same port source, those synthetic dependencies
# form a cycle through the shared file.
#
# Use an ordinary, configure-time proxy instead. The owning target's fetch
# dependency orders compilation after unpacking, while the preprocessor records
# the real source in its depfile. Including rather than copying also preserves
# quoted-include lookup relative to the upstream source. C++ needs several
# candidates because imported projects use .cpp, .cxx, .cc, .c++ and .C.
function(_aros_source_object_stem out_var source)
    string(SHA256 _key "${source}")
    get_property(_logical GLOBAL PROPERTY "AROS_SOURCE_OBJECT_STEM_${_key}")
    if(NOT _logical)
        get_filename_component(_logical "${source}" NAME_WLE)
    endif()
    set(${out_var} "${_logical}" PARENT_SCOPE)
endfunction()

function(_aros_port_source_proxy out_var source_stem language explicit_suffix)
    # The hash becomes the physical proxy name and, for linklib members, the
    # archived object name. Key it on the stem relative to the build roots, so
    # the same source gets the same name under every work directory
    # (libcodesets.a carried <hash>.c.obj, a different one per runner path).
    set(_hash_stem "${source_stem}")
    foreach(_root_pair IN ITEMS
            "AROS_PORTS_SOURCE_DIR|@ports-source@"
            "AROS_PORTS_DIR|@ports@"
            "CMAKE_BINARY_DIR|@build@"
            "CMAKE_SOURCE_DIR|@source@")
        string(REPLACE "|" ";" _root_fields "${_root_pair}")
        list(GET _root_fields 0 _root_variable)
        list(GET _root_fields 1 _root_token)
        if(${_root_variable})
            string(REPLACE "${${_root_variable}}" "${_root_token}"
                _hash_stem "${_hash_stem}")
        endif()
    endforeach()
    string(SHA256 _source_hash
        "${language}|${explicit_suffix}|${_hash_stem}")
    set(_proxy_dir "${CMAKE_BINARY_DIR}/CMakeFiles/aros-port-sources")
    if(language STREQUAL "CXX")
        set(_proxy_suffix ".cpp")
        set(_candidate_suffixes ".cpp" ".cxx" ".cc" ".c++" ".C")
    elseif(language STREQUAL "OBJC")
        set(_proxy_suffix ".m")
        set(_candidate_suffixes ".m")
    elseif(language STREQUAL "ASM")
        if(source_stem MATCHES "\\.s$")
            set(_proxy_suffix ".s")
        else()
            set(_proxy_suffix ".S")
        endif()
        set(_candidate_suffixes "")
    else()
        set(_proxy_suffix ".c")
        set(_candidate_suffixes ".c")
    endif()
    set(_proxy "${_proxy_dir}/${_source_hash}${_proxy_suffix}")
    if("${ARGV4}" STREQUAL "EXISTING_ONLY" AND NOT EXISTS "${_proxy}")
        return()
    endif()
    # The physical proxy name is a hash, but Make's object basename remains
    # the original declaration's name. Keep that identity independently of
    # whether the fetched source already exists at configure time.
    if(explicit_suffix)
        get_filename_component(_logical_stem "${source_stem}" NAME_WLE)
    else()
        get_filename_component(_logical_stem "${source_stem}" NAME)
    endif()
    string(SHA256 _proxy_key "${_proxy}")
    set_property(GLOBAL PROPERTY "AROS_SOURCE_OBJECT_STEM_${_proxy_key}"
        "${_logical_stem}")
    aros_record_source_origin("${_proxy}" "${source_stem}")

    get_property(_proxy_created GLOBAL PROPERTY
        "AROS_PORT_SOURCE_PROXY_${_source_hash}")
    if(NOT _proxy_created)
        file(MAKE_DIRECTORY "${_proxy_dir}")
        string(CONCAT _content
            "/* Generated by aros_resolve_sources; do not edit. */\n"
            "#if !defined(__has_include)\n"
            "# error The compiler cannot select an unfetched AROS port source\n"
            "#endif\n")
        set(_branch "if")
        set(_candidate_comments "")
        set(_candidates "${source_stem}")
        if(NOT explicit_suffix)
            foreach(_suffix IN LISTS _candidate_suffixes)
                list(APPEND _candidates "${source_stem}${_suffix}")
            endforeach()
        endif()
        foreach(_candidate IN LISTS _candidates)
            string(REPLACE "\\" "\\\\" _include_source "${_candidate}")
            string(REPLACE "\"" "\\\"" _include_source "${_include_source}")
            string(APPEND _content
                "#${_branch} __has_include(\"${_include_source}\")\n"
                "# include \"${_include_source}\"\n")
            string(APPEND _candidate_comments " *   ${_candidate}\n")
            set(_branch "elif")
        endforeach()
        string(APPEND _content
            "#else\n"
            "/* Expected one of:\n${_candidate_comments} */\n"
            "# error Fetched AROS port source was not found; check the fetch dependency\n"
            "#endif\n")
        set(_write_proxy TRUE)
        if(EXISTS "${_proxy}" AND NOT IS_DIRECTORY "${_proxy}")
            file(READ "${_proxy}" _existing_content)
            if(_existing_content STREQUAL _content)
                set(_write_proxy FALSE)
            endif()
        endif()
        if(_write_proxy)
            file(WRITE "${_proxy}" "${_content}")
        endif()
        set_property(GLOBAL PROPERTY
            "AROS_PORT_SOURCE_PROXY_${_source_hash}" TRUE)
    endif()

    if(NOT language STREQUAL "C")
        set_source_files_properties("${_proxy}" PROPERTIES
            LANGUAGE "${language}")
    endif()
    set(${out_var} "${_proxy}" PARENT_SCOPE)
endfunction()

# Resolve source files with or without extensions.  Legacy positional calls
# retain the old .c/.cpp/.S/.s search.  New transpiler output supplies a
# LANGUAGE lane so an extensionless source in an unfetched port can be kept in
# the graph without guessing C versus C++.
#
#   aros_resolve_sources(<out> <module-dir> <legacy-sources...>)
#   aros_resolve_sources(<out> <module-dir>
#       LANGUAGE <C|CXX|OBJC|ASM> SOURCES <sources...>)
function(aros_resolve_sources out_var dir)
    set(oneValueArgs LANGUAGE MMAKE_ID OUT_GAPS)
    set(multiValueArgs SOURCES)
    cmake_parse_arguments(RS "ARCH_PROBE" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if(RS_SOURCES)
        set(_sources ${RS_SOURCES})
    else()
        set(_sources ${RS_UNPARSED_ARGUMENTS})
    endif()

    if(RS_LANGUAGE STREQUAL "OBJC")
        get_property(_enabled_languages GLOBAL PROPERTY ENABLED_LANGUAGES)
        if(NOT "OBJC" IN_LIST _enabled_languages)
            if(_sources)
                string(REPLACE ";" ", " _source_list "${_sources}")
                message(WARNING
                    "Objective-C source lane in '${dir}' is skipped because "
                    "the OBJC language is not enabled: ${_source_list}")
                get_property(_skipped GLOBAL PROPERTY
                    AROS_SKIPPED_SOURCE_LANGUAGE_LANES)
                list(APPEND _skipped
                    "${RS_MMAKE_ID}|OBJC|${dir}|${_source_list}|language-not-enabled")
                set_property(GLOBAL PROPERTY
                    AROS_SKIPPED_SOURCE_LANGUAGE_LANES "${_skipped}")
            endif()
            set(${out_var} "" PARENT_SCOPE)
            if(RS_OUT_GAPS)
                set(${RS_OUT_GAPS} "${_sources}" PARENT_SCOPE)
            endif()
            return()
        endif()
    endif()

    if(RS_LANGUAGE STREQUAL "C")
        set(_suffixes ".c")
    elseif(RS_LANGUAGE STREQUAL "CXX")
        set(_suffixes ".cpp" ".cxx" ".cc" ".c++" ".C")
    elseif(RS_LANGUAGE STREQUAL "OBJC")
        set(_suffixes ".m")
    elseif(RS_LANGUAGE STREQUAL "ASM")
        set(_suffixes ".S" ".s")
    else()
        set(_suffixes ".c" ".cpp" ".S" ".s")
    endif()

    set(_ports_root "${AROS_PORTS_DIR}")
    if(_ports_root)
        cmake_path(ABSOLUTE_PATH _ports_root
            BASE_DIRECTORY "${CMAKE_BINARY_DIR}" NORMALIZE)
    endif()

    set(RESOLVED "")
    set(_source_gaps "")
    foreach(src IN LISTS _sources)
        if(IS_ABSOLUTE "${src}")
            set(_source_stem "${src}")
        else()
            set(_source_stem "${dir}/${src}")
        endif()
        cmake_path(ABSOLUTE_PATH _source_stem
            BASE_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}" NORMALIZE)

        set(_candidates "${_source_stem}")
        foreach(_suffix IN LISTS _suffixes)
            list(APPEND _candidates "${_source_stem}${_suffix}")
        endforeach()

        set(_resolved "")
        # Exact registered generator products take precedence over filesystem
        # probes. On a case-insensitive host a generated lowercase `.s` also
        # satisfies EXISTS for the earlier `.S` candidate, but those spellings
        # have different preprocessing semantics and CMake object identities.
        foreach(_candidate IN LISTS _candidates)
            string(SHA256 _generated_output_key "${_candidate}")
            # Paired hand-written FlexCat rules generate a C translation unit
            # next to a module in MetaMake. CMake rehomes it under gen/ to
            # keep the source tree clean; consult that exact nominal-path map
            # before touching the filesystem so a stale source-tree locale.c
            # can never win over the declared output.
            get_property(_flexcat_generated_source GLOBAL PROPERTY
                "AROS_FLEXCAT_GENERATED_SOURCE_${_generated_output_key}")
            if(_flexcat_generated_source)
                set(_resolved "${_flexcat_generated_source}")
                set_source_files_properties("${_resolved}" PROPERTIES GENERATED TRUE)
                if(RS_LANGUAGE AND NOT RS_LANGUAGE STREQUAL "C")
                    set_source_files_properties("${_resolved}" PROPERTIES
                        LANGUAGE "${RS_LANGUAGE}")
                endif()
                list(APPEND RESOLVED "${_resolved}")
                break()
            endif()
            get_property(_generated_output_owner GLOBAL PROPERTY
                "AROS_PYTHON_OUTPUT_OWNER_${_generated_output_key}")
            if(NOT _generated_output_owner)
                continue()
            endif()
            set(_resolved "${_candidate}")
            set_source_files_properties("${_resolved}" PROPERTIES GENERATED TRUE)
            if(RS_LANGUAGE AND NOT RS_LANGUAGE STREQUAL "C")
                set_source_files_properties("${_resolved}" PROPERTIES
                    LANGUAGE "${RS_LANGUAGE}")
            endif()
            list(APPEND RESOLVED "${_resolved}")
            break()
        endforeach()
        if(_resolved)
            continue()
        endif()

        # Sources below an audited generator's fetched source root stay behind
        # their cold-configure proxies after fetch as well. This prevents a
        # normal reconfigure from replacing every object node with a differently
        # named direct source path.
        set(_stable_port_source FALSE)
        get_property(_stable_source_roots GLOBAL PROPERTY
            AROS_STABLE_PORT_SOURCE_ROOTS)
        foreach(_stable_source_root IN LISTS _stable_source_roots)
            cmake_path(IS_PREFIX _stable_source_root "${_source_stem}"
                NORMALIZE _inside_stable_source_root)
            if(_inside_stable_source_root)
                set(_stable_port_source TRUE)
                break()
            endif()
        endforeach()

        if(NOT _stable_port_source)
            foreach(_candidate IN LISTS _candidates)
                if(EXISTS "${_candidate}" AND NOT IS_DIRECTORY "${_candidate}")
                    set(_resolved "${_candidate}")
                    break()
                endif()
            endforeach()
        endif()
        # Missing in-tree sources remain rejected.  Only the fetched-port root
        # is allowed to contribute sources that do not exist at configure time;
        # NORMALIZE prevents a Ports/../ path from escaping that root.
        set(_is_port_source FALSE)
        if(_ports_root)
            cmake_path(IS_PREFIX _ports_root "${_source_stem}"
                NORMALIZE _is_port_source)
        endif()
        if(_is_port_source)
            set(_explicit_source_suffix FALSE)
            if(_source_stem MATCHES
               "\\.(c|C|cc|cp|cpp|CPP|cxx|m|mm|M|s|S|asm)$" OR
               _source_stem MATCHES "\\.c\\+\\+$")
                set(_explicit_source_suffix TRUE)
            endif()

            set(_proxy_language "${RS_LANGUAGE}")
            if(NOT _proxy_language AND _explicit_source_suffix)
                if(_source_stem MATCHES "\\.(C|cc|cp|cpp|CPP|cxx)$" OR
                   _source_stem MATCHES "\\.c\\+\\+$")
                    set(_proxy_language CXX)
                elseif(_source_stem MATCHES "\\.(m|mm|M)$")
                    set(_proxy_language OBJC)
                elseif(_source_stem MATCHES "\\.(s|S|asm)$")
                    set(_proxy_language ASM)
                else()
                    set(_proxy_language C)
                endif()
            endif()

            # Keep the original archive member when the fetched source
            # appears between configurations. Registered generators already
            # won above. Existing direct inputs do not need a new proxy.
            if(_resolved AND _proxy_language)
                _aros_port_source_proxy(_resolved "${_source_stem}"
                    "${_proxy_language}" "${_explicit_source_suffix}" EXISTING_ONLY)
            endif()
        endif()
        if(_resolved)
            # Explicit non-C lanes are authoritative even when an upstream
            # project gives the file an unusual or extensionless name.
            if(RS_LANGUAGE AND NOT RS_LANGUAGE STREQUAL "C")
                set_source_files_properties("${_resolved}" PROPERTIES
                    LANGUAGE "${RS_LANGUAGE}")
            endif()
            list(APPEND RESOLVED "${_resolved}")
            continue()
        endif()

        if(NOT _is_port_source)
            # A declared in-tree source that resolves to nothing used to be
            # dropped here in silence, so a target quietly built with fewer
            # objects than its declaration names. That is how
            # `linklibs-udis86` came to be missing its generated itab.c with
            # nothing to say so: the compile then failed on `itab.h` instead,
            # one step removed from the cause.
            # Architecture candidates share an object namespace. The caller
            # validates the effective provider after checking all matching tags.
            if(RS_ARCH_PROBE)
                continue()
            endif()
            get_property(_missing GLOBAL PROPERTY AROS_MISSING_SOURCES)
            list(APPEND _missing "${RS_MMAKE_ID}|${dir}|${src}")
            set_property(GLOBAL PROPERTY AROS_MISSING_SOURCES "${_missing}")
            list(APPEND _source_gaps "${src}")
            continue()
        endif()

        # Route every absent port source through an existing proxy. Even an
        # explicit path must not be a shared GENERATED Ninja node (see the
        # cycle explanation on _aros_port_source_proxy).
        if(_proxy_language STREQUAL "ASM" AND
           NOT _explicit_source_suffix)
            # There is no safe extensionless fallback for assembly: .S and .s
            # differ in preprocessing semantics. Require an explicit suffix.
            message(WARNING
                "Cannot infer .S versus .s for fetched assembly source '${src}'; "
                "the declaration is not emitted")
            list(APPEND _source_gaps "${src}")
        elseif(_proxy_language)
            if(_proxy_language STREQUAL "OBJC")
                get_property(_enabled_languages GLOBAL PROPERTY ENABLED_LANGUAGES)
                if(NOT "OBJC" IN_LIST _enabled_languages)
                    message(WARNING
                        "Fetched Objective-C source '${src}' is skipped because "
                        "the OBJC language is not enabled")
                    continue()
                endif()
            endif()
            _aros_port_source_proxy(_resolved "${_source_stem}"
                "${_proxy_language}" "${_explicit_source_suffix}")
            list(APPEND RESOLVED "${_resolved}")
        else()
            list(APPEND _source_gaps "${src}")
        endif()
    endforeach()
    set(${out_var} "${RESOLVED}" PARENT_SCOPE)
    if(RS_OUT_GAPS)
        set(${RS_OUT_GAPS} "${_source_gaps}" PARENT_SCOPE)
    endif()
endfunction()

function(aros_resolve_source_lanes out_var dir)
    set(oneValueArgs MMAKE_ID OUT_C OUT_CXX OUT_OBJC OUT_ASM OUT_GAPS)
    set(multiValueArgs SOURCES CXX_SOURCES OBJC_SOURCES ASM_SOURCES)
    cmake_parse_arguments(SL "" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    aros_resolve_sources(_c_sources "${dir}"
        LANGUAGE C MMAKE_ID "${SL_MMAKE_ID}" OUT_GAPS _c_gaps SOURCES ${SL_SOURCES})
    aros_resolve_sources(_cxx_sources "${dir}"
        LANGUAGE CXX MMAKE_ID "${SL_MMAKE_ID}" OUT_GAPS _cxx_gaps SOURCES ${SL_CXX_SOURCES})
    aros_resolve_sources(_objc_sources "${dir}"
        LANGUAGE OBJC MMAKE_ID "${SL_MMAKE_ID}" OUT_GAPS _objc_gaps SOURCES ${SL_OBJC_SOURCES})
    aros_resolve_sources(_asm_sources "${dir}"
        LANGUAGE ASM MMAKE_ID "${SL_MMAKE_ID}" OUT_GAPS _asm_gaps SOURCES ${SL_ASM_SOURCES})

    set(_resolved
        ${_c_sources}
        ${_cxx_sources}
        ${_objc_sources}
        ${_asm_sources})
    list(REMOVE_ITEM _resolved "")
    set(${out_var} "${_resolved}" PARENT_SCOPE)
    if(SL_OUT_GAPS)
        set(${SL_OUT_GAPS} "${_c_gaps};${_cxx_gaps};${_objc_gaps};${_asm_gaps}" PARENT_SCOPE)
    endif()
    # Retain the language lanes for consumers whose source macro defines an
    # object ordering. The ordinary runtime target still receives the same
    # flattened list; a KOBJ must not reconstruct its lanes from that list.
    foreach(_lane IN ITEMS C CXX OBJC ASM)
        if(SL_OUT_${_lane})
            string(TOLOWER "${_lane}" _lower_lane)
            set(${SL_OUT_${_lane}} "${_${_lower_lane}_sources}" PARENT_SCOPE)
        endif()
    endforeach()
endfunction()

# Record a concrete declaration only after generic and architecture sources
# have both been resolved. Reporting in aros_resolve_source_lanes is too early:
# a valid architecture-only target starts with an empty generic lane.
function(aros_report_empty_concrete_target)
    set(oneValueArgs MMAKE_ID DIRECTORY)
    set(multiValueArgs RESOLVED_SOURCES SOURCES CXX_SOURCES OBJC_SOURCES
        ASM_SOURCES ARCH_SOURCES)
    cmake_parse_arguments(EC "" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if(EC_RESOLVED_SOURCES OR NOT EC_MMAKE_ID)
        return()
    endif()

    set(_declared_lanes "")
    set(_empty_lane_reasons "")
    get_property(_enabled_languages GLOBAL PROPERTY ENABLED_LANGUAGES)
    foreach(_lane IN ITEMS C CXX OBJC ASM ARCH)
        if(_lane STREQUAL "C")
            set(_declared ${EC_SOURCES})
        elseif(_lane STREQUAL "CXX")
            set(_declared ${EC_CXX_SOURCES})
        elseif(_lane STREQUAL "OBJC")
            set(_declared ${EC_OBJC_SOURCES})
        elseif(_lane STREQUAL "ASM")
            set(_declared ${EC_ASM_SOURCES})
        else()
            set(_declared ${EC_ARCH_SOURCES})
        endif()
        if(NOT _declared)
            continue()
        endif()

        string(REPLACE ";" "," _declared_csv "${_declared}")
        string(REPLACE "|" "%7C" _declared_csv "${_declared_csv}")
        list(APPEND _declared_lanes "${_lane}=[${_declared_csv}]")
        if(_lane STREQUAL "OBJC" AND
           NOT "OBJC" IN_LIST _enabled_languages)
            list(APPEND _empty_lane_reasons
                "${_lane}=language-not-enabled")
        else()
            list(APPEND _empty_lane_reasons
                "${_lane}=source-paths-not-resolved")
        endif()
    endforeach()

    if(NOT _declared_lanes)
        return()
    endif()
    string(JOIN "," _declared_summary ${_declared_lanes})
    string(JOIN "," _reason_summary ${_empty_lane_reasons})
    get_property(_empty_targets GLOBAL PROPERTY AROS_EMPTY_CONCRETE_TARGETS)
    list(APPEND _empty_targets
        "${EC_MMAKE_ID}|${EC_DIRECTORY}|${_declared_summary}|${_reason_summary}")
    set_property(GLOBAL PROPERTY AROS_EMPTY_CONCRETE_TARGETS
        "${_empty_targets}")
endfunction()

# =============================================================================
# Third-party source fetching
# =============================================================================
#
# Some modules build against sources that are not in the tree; ACPICA is the one
# that matters here, since libraries/acpica.h pulls headers out of the unpacked
# archive. The transpiler turns each %fetch declaration into an
# aros_fetch_archive() call.
#
# Downloading is delegated to the validated Rust aros-fetch tool. The upstream
# scripts/fetch.sh remains available to the unmodified GNU Make build, but the
# The CMake path never silently falls back to the shell implementation.
# These targets are deliberately NOT part of `all`: fetching
# reaches out to the network, so it stays an explicit step.
#
#   ninja fetch-ports          # everything
#   ninja acpica-fetch         # one archive

set(AROS_PORTS_DIR "${CMAKE_BINARY_DIR}/Ports"
    CACHE PATH "Where fetched third-party sources are unpacked")
set(AROS_PORTS_SOURCE_DIR "${CMAKE_BINARY_DIR}/portssources"
    CACHE PATH "Where downloaded third-party archives are kept")
set(AROS_FETCH_OFFLINE OFF CACHE BOOL
    "Prohibit network access while fetching third-party sources")
set(AROS_FETCH_REQUIRE_CHECKSUMS OFF CACHE BOOL
    "Require every third-party archive to declare an explicit SHA-256")

if(NOT AROS_FETCH_BIN)
    find_program(AROS_FETCH_BIN NAMES aros-fetch)
endif()

set_property(GLOBAL PROPERTY AROS_FETCH_TARGETS "")

# aros_fetch_archive(NAME <t> ARCHIVE <a> SUFFIXES <s> ORIGINS <o>
#                    [CHECKSUMS <filename=sha256:digest...>]
#                    [NORMALIZATION <explicit-representation> NORMALIZED_SIZE <bytes>]
#                    LOCATION <l> DESTINATION <d> [BASE <b>]
#                    PATCH_ORIGINS <po> PATCHES <p>
#                    [SOURCE_DIR <audited-source>
#                     LOCAL_PATCH_FILES <files...>])
#
# Declares a fetch target. The recipe mirrors the %fetch macro's invocation of
# aros-fetch. The completion stamp is keyed by the concrete target but lives in
# CMakeFiles, outside both the optionally shared archive cache and the
# receipt-protected source tree. An archive may be shared by several profiles,
# but each profile still has to unpack and patch its own Ports tree.
function(aros_fetch_archive)
    set(oneValueArgs NAME ARCHIVE SUFFIXES ORIGINS CHECKSUMS NORMALIZATION NORMALIZED_SIZE LOCATION DESTINATION BASE
        PATCH_ORIGINS PATCHES SOURCE_DIR)
    set(multiValueArgs LOCAL_PATCH_FILES)
    cmake_parse_arguments(FA "" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    # Empty LOCATION/BASE/SUFFIXES values are part of the legacy %fetch
    # contract, and cmake_parse_arguments reports them as missing values.
    # Unknown positional tokens are still always malformed; the audited
    # SOURCE_DIR/PATCH trio is validated independently below.
    if(FA_UNPARSED_ARGUMENTS)
        message(FATAL_ERROR "aros_fetch_archive received malformed arguments")
    endif()

    if(NOT FA_NAME OR NOT FA_ARCHIVE OR NOT FA_DESTINATION)
        return()
    endif()
    aros_path_is_executable("${AROS_FETCH_BIN}" _aros_fetch_executable)
    if(NOT _aros_fetch_executable)
        message(FATAL_ERROR
            "${FA_NAME}: required aros-fetch executable is unavailable at ${AROS_FETCH_BIN}. "
            "Run `aros build-tools build` or set AROS_FETCH_BIN explicitly.")
    endif()
    if(TARGET ${FA_NAME})
        return()
    endif()

    # The macro falls back to the unpack directory when no location is given.
    set(_loc "${FA_LOCATION}")
    if(NOT _loc)
        set(_loc "${FA_DESTINATION}")
    endif()
    set(_base "${FA_BASE}")
    if(NOT _base)
        set(_base "${FA_DESTINATION}")
    endif()
    aros_fetch_completion_stamp(_stamp "${FA_NAME}")
    cmake_path(GET _stamp PARENT_PATH _stamp_directory)
    set(_legacy_stamp "${FA_DESTINATION}/.${FA_ARCHIVE}-fetched")

    # Strict external-CMake profiles track their in-tree patches directly.
    # Refresh their copied patch inputs and request a validated staged source
    # replacement. Never delete the live source before aros-fetch verifies its
    # archive/patch contract: a failed fetch must preserve the previous tree.
    set(_patch_refresh_commands "")
    set(_patch_dependency_args "")
    if(FA_SOURCE_DIR OR FA_LOCAL_PATCH_FILES)
        if(NOT FA_SOURCE_DIR OR NOT FA_LOCAL_PATCH_FILES)
            message(FATAL_ERROR
                "${FA_NAME}: SOURCE_DIR and LOCAL_PATCH_FILES must be declared together")
        endif()
        list(LENGTH FA_LOCAL_PATCH_FILES _local_patch_count)

        set(_destination "${FA_DESTINATION}")
        set(_source "${FA_SOURCE_DIR}")
        set(_patch_base "${_base}")
        foreach(_path_var IN ITEMS _destination _source _patch_base)
            if("${${_path_var}}" MATCHES "[;\"$\\\r\n]")
                message(FATAL_ERROR
                    "${FA_NAME}: unsafe audited fetch path '${${_path_var}}'")
            endif()
            cmake_path(ABSOLUTE_PATH ${_path_var}
                BASE_DIRECTORY "${CMAKE_BINARY_DIR}" NORMALIZE
                OUTPUT_VARIABLE ${_path_var})
        endforeach()
        cmake_path(IS_PREFIX _destination "${_source}" NORMALIZE
            _source_owned)
        if(NOT _source_owned OR _source STREQUAL _destination)
            message(FATAL_ERROR
                "${FA_NAME}: audited source must be a private child of the fetch destination: ${_source}")
        endif()
        cmake_path(RELATIVE_PATH _source BASE_DIRECTORY "${_destination}"
            OUTPUT_VARIABLE _source_relative)

        separate_arguments(_patch_specs UNIX_COMMAND "${FA_PATCHES}")
        set(_local_patch_inputs "")
        math(EXPR _last_local_patch "${_local_patch_count} - 1")
        foreach(_index RANGE 0 ${_last_local_patch})
            list(GET FA_LOCAL_PATCH_FILES ${_index} _raw_patch)

            if("${_raw_patch}" MATCHES "[;\"$\\\r\n]")
                message(FATAL_ERROR
                    "${FA_NAME}: unsafe local patch path '${_raw_patch}'")
            endif()
            set(_patch "${_raw_patch}")
            cmake_path(ABSOLUTE_PATH _patch
                BASE_DIRECTORY "${AROS_SOURCE_DIR}" NORMALIZE
                OUTPUT_VARIABLE _patch)
            cmake_path(ABSOLUTE_PATH AROS_SOURCE_DIR NORMALIZE
                OUTPUT_VARIABLE _source_root)
            cmake_path(IS_PREFIX _source_root "${_patch}" NORMALIZE
                _patch_owned)
            cmake_path(IS_PREFIX _destination "${_patch}" NORMALIZE
                _patch_in_destination)
            cmake_path(IS_PREFIX _patch_base "${_patch}" NORMALIZE
                _patch_in_base)
            if(NOT _patch_owned OR _patch STREQUAL _source_root OR
               _patch_in_destination OR _patch_in_base OR
               NOT EXISTS "${_patch}" OR IS_DIRECTORY "${_patch}")
                message(FATAL_ERROR
                    "${FA_NAME}: local patch is missing or outside the source tree: ${_patch}")
            endif()

            cmake_path(GET _patch FILENAME _patch_name)
            set(_matching_spec_count 0)
            foreach(_patch_spec IN LISTS _patch_specs)
                string(REPLACE ":" ";" _patch_fields "${_patch_spec}")
                list(GET _patch_fields 0 _spec_name)
                list(LENGTH _patch_fields _patch_field_count)
                if(_patch_field_count GREATER 1)
                    list(GET _patch_fields 1 _spec_subdir)
                else()
                    set(_spec_subdir "")
                endif()
                # A project may live below the unpacked archive that the patch
                # is rooted at, as LLVM does in its monorepo.
                set(_spec_owns_source FALSE)
                if(_spec_subdir)
                    cmake_path(IS_PREFIX _spec_subdir "${_source_relative}"
                        NORMALIZE _spec_owns_source)
                endif()
                if(_spec_name STREQUAL _patch_name AND _spec_owns_source)
                    math(EXPR _matching_spec_count "${_matching_spec_count} + 1")
                endif()
            endforeach()
            if(NOT _matching_spec_count EQUAL 1)
                message(FATAL_ERROR
                    "${FA_NAME}: local patch ${_patch_name} must have exactly one spec rooted at or above ${_source_relative}")
            endif()

            list(APPEND _local_patch_inputs "${_patch}")
        endforeach()

        foreach(_index RANGE 0 ${_last_local_patch})
            list(GET _local_patch_inputs ${_index} _patch)
            cmake_path(GET _patch FILENAME _patch_name)
            list(APPEND _patch_refresh_commands
                COMMAND "${CMAKE_COMMAND}" -E copy_if_different
                    "${_patch}" "${_patch_base}/${_patch_name}")
        endforeach()
        set(_patch_dependency_args DEPENDS
            ${_local_patch_inputs})
    elseif(FA_PATCHES AND IS_DIRECTORY "${FA_PATCH_ORIGINS}")
        # A local patch is a fetch input even when the declaration does
        # not grant replacement of a published source tree. Let aros-fetch
        # check its receipt instead of accepting an obsolete completion stamp.
        separate_arguments(_specs UNIX_COMMAND "${FA_PATCHES}")
        set(_inputs "")
        foreach(_spec IN LISTS _specs)
            if(_spec MATCHES "^([A-Za-z0-9_][A-Za-z0-9_.+-]*)(:|$)")
                set(_input "${FA_PATCH_ORIGINS}/${CMAKE_MATCH_1}")
                if(EXISTS "${_input}" AND NOT IS_DIRECTORY "${_input}")
                    list(APPEND _inputs "${_input}")
                endif()
            endif()
        endforeach()
        if(_inputs)
            set(_patch_dependency_args DEPENDS ${_inputs})
        endif()
    endif()

    set(_fetch_policy_args "")
    if(FA_SOURCE_DIR AND FA_LOCAL_PATCH_FILES)
        list(APPEND _fetch_policy_args --force)
    endif()
    if(AROS_FETCH_OFFLINE)
        list(APPEND _fetch_policy_args --offline)
    endif()
    if(AROS_FETCH_REQUIRE_CHECKSUMS)
        list(APPEND _fetch_policy_args --require-checksums)
    endif()
    aros_fetch_representation_arguments(_representation_args
        "${FA_NORMALIZATION}" "${FA_NORMALIZED_SIZE}")

    add_custom_command(
        OUTPUT "${_stamp}"
        COMMAND ${CMAKE_COMMAND} -E make_directory "${_stamp_directory}"
        COMMAND ${CMAKE_COMMAND} -E make_directory "${_loc}"
        COMMAND ${CMAKE_COMMAND} -E make_directory "${_base}"
        COMMAND ${CMAKE_COMMAND} -E make_directory "${FA_DESTINATION}"
        # Remove only the completion marker written by older engine versions.
        # It was CMake state, not fetched payload, and invalidates aros-fetch's
        # receipt when left inside the destination during an engine upgrade.
        COMMAND ${CMAKE_COMMAND} -E rm -f "${_legacy_stamp}"
        ${_patch_refresh_commands}
        COMMAND "${AROS_FETCH_BIN}"
                --archive-origins "${FA_ORIGINS}"
                --archive "${FA_ARCHIVE}"
                --suffixes "${FA_SUFFIXES}"
                --checksums "${FA_CHECKSUMS}"
                ${_representation_args}
                --location "${_loc}"
                --destination "${FA_DESTINATION}"
                --base "${_base}"
                --patch-origins "${FA_PATCH_ORIGINS}"
                --patches "${FA_PATCHES}"
                ${_fetch_policy_args}
        COMMAND ${CMAKE_COMMAND} -E touch "${_stamp}"
        ${_patch_dependency_args}
        COMMENT "🌐 Fetching ${FA_ARCHIVE}"
        VERBATIM
    )
    add_custom_target(${FA_NAME} DEPENDS "${_stamp}")
    set_property(TARGET ${FA_NAME} PROPERTY AROS_FETCH_ARCHIVE "${FA_ARCHIVE}")
    set_property(TARGET ${FA_NAME} PROPERTY
        AROS_FETCH_DESTINATION "${FA_DESTINATION}")
    set_property(TARGET ${FA_NAME} PROPERTY AROS_FETCH_LOCATION "${_loc}")
    set_property(TARGET ${FA_NAME} PROPERTY
        AROS_FETCH_COMPLETION_STAMP "${_stamp}")

    get_property(_all GLOBAL PROPERTY AROS_FETCH_TARGETS)
    list(APPEND _all "${FA_NAME}")
    set_property(GLOBAL PROPERTY AROS_FETCH_TARGETS "${_all}")
endfunction()

# aros_build_external_cmake(
#     MMAKE_ID <target>
#     SOURCE_DIR <fetched-source>
#     BINARY_DIR <private-build-dir>
#     INSTALL_PREFIX <build-tree-prefix>
#     FETCH_TARGET <fetch-owner>
#     PROVIDED_LIBRARY <uselibs-name>
#     OPTIONS <cmake-options...>
#     LIBRARY_PRODUCTS <installed-archives...>
#     [HEADER_PRODUCTS <installed-headers...>]
#     [AUXILIARY_PRODUCTS <installed-metadata...>]
#     [BUILD_TARGETS <closed-upstream-targets...>]
#     [INSTALL_COMPONENTS <closed-header-components...>]
#     [HOST_TOOLS <cmake-key=build-target...>]
#     [HOST_TOOL_OPTIONS <cmake-options...>]
#     [COMPILE_DEFINES <target-definitions...>]
#     [LIBRARY_GROUP]
#     PUBLIC_INCLUDE_DIRS <installed-include-dirs...>)
#
# Materialises the deliberately small, audited subset of
# %build_with_cmake. The transpiler proves which declaration owns the source,
# options and installed products; this helper independently validates every
# path and produces one output-tracked configure/build/install rule. It is not
# an escape hatch for arbitrary configure commands.
# Component builds stage only declared archives from the private lib directory.
# Host tools are built for this machine from the same source, as the recipes do;
# they never come from a target output tree. External consumers share the generated public SDK header barrier.
function(aros_build_external_cmake)
    set(oneValueArgs MMAKE_ID SOURCE_DIR BINARY_DIR INSTALL_PREFIX
        FETCH_TARGET PROVIDED_LIBRARY INSTALL_SUBDIR RECIPE_DIRECTORY)
    set(multiValueArgs OPTIONS LIBRARY_PRODUCTS HEADER_PRODUCTS
        AUXILIARY_PRODUCTS PUBLIC_INCLUDE_DIRS BUILD_TARGETS INSTALL_COMPONENTS HOST_TOOLS
        HOST_TOOL_OPTIONS COMPILE_DEFINES)
    cmake_parse_arguments(PARSE_ARGV 0 EC "LIBRARY_GROUP;HOST_BUILD" "${oneValueArgs}" "${multiValueArgs}")

    if(EC_UNPARSED_ARGUMENTS OR EC_KEYWORDS_MISSING_VALUES)
        message(FATAL_ERROR
            "aros_build_external_cmake received malformed arguments")
    endif()
    foreach(_required IN ITEMS MMAKE_ID SOURCE_DIR BINARY_DIR INSTALL_PREFIX
        FETCH_TARGET PROVIDED_LIBRARY)
        if(NOT EC_${_required})
            message(FATAL_ERROR
                "aros_build_external_cmake requires ${_required}")
        endif()
    endforeach()
    if(NOT EC_LIBRARY_PRODUCTS OR NOT EC_PUBLIC_INCLUDE_DIRS)
        message(FATAL_ERROR
            "${EC_MMAKE_ID}: external CMake library requires products and public includes")
    endif()
    foreach(_name IN ITEMS EC_MMAKE_ID EC_FETCH_TARGET EC_PROVIDED_LIBRARY)
        if(NOT "${${_name}}" MATCHES "^[A-Za-z0-9_.+-]+$")
            message(FATAL_ERROR
                "${EC_MMAKE_ID}: invalid external CMake target/library name '${${_name}}'")
        endif()
    endforeach()
    if(TARGET "${EC_MMAKE_ID}")
        message(FATAL_ERROR
            "${EC_MMAKE_ID}: external CMake target was already declared")
    endif()
    set(_interface_target
        "${EC_MMAKE_ID}-external-${EC_PROVIDED_LIBRARY}")
    if(TARGET "${_interface_target}")
        message(FATAL_ERROR
            "${EC_MMAKE_ID}: external CMake interface target already exists")
    endif()
    if(NOT TARGET "${EC_FETCH_TARGET}")
        message(FATAL_ERROR
            "${EC_MMAKE_ID}: missing fetch target ${EC_FETCH_TARGET}")
    endif()
    get_property(_fetch_destination TARGET "${EC_FETCH_TARGET}"
        PROPERTY AROS_FETCH_DESTINATION)
    get_property(_fetch_stamp TARGET "${EC_FETCH_TARGET}"
        PROPERTY AROS_FETCH_COMPLETION_STAMP)
    if(NOT _fetch_destination OR NOT _fetch_stamp)
        message(FATAL_ERROR
            "${EC_MMAKE_ID}: ${EC_FETCH_TARGET} is not a complete fetch owner")
    endif()

    cmake_path(ABSOLUTE_PATH CMAKE_BINARY_DIR
        NORMALIZE OUTPUT_VARIABLE _build_root)
    set(_raw_source "${EC_SOURCE_DIR}")
    set(_raw_binary "${EC_BINARY_DIR}")
    set(_raw_prefix "${EC_INSTALL_PREFIX}")
    set(_raw_fetch "${_fetch_destination}")
    foreach(_kind IN ITEMS source binary prefix fetch)
        set(_raw_path "${_raw_${_kind}}")
        string(FIND "${_raw_path}" ";" _semicolon)
        string(FIND "${_raw_path}" "$" _dollar)
        string(FIND "${_raw_path}" "\\" _backslash)
        string(FIND "${_raw_path}" "\n" _newline)
        if(NOT _semicolon EQUAL -1 OR NOT _dollar EQUAL -1 OR
           NOT _backslash EQUAL -1 OR NOT _newline EQUAL -1)
            message(FATAL_ERROR
                "${EC_MMAKE_ID}: unsafe external CMake ${_kind} path '${_raw_path}'")
        endif()
        set(_normal_path "${_raw_path}")
        cmake_path(ABSOLUTE_PATH _normal_path
            BASE_DIRECTORY "${_build_root}" NORMALIZE
            OUTPUT_VARIABLE _${_kind})
    endforeach()

    cmake_path(IS_PREFIX _fetch "${_source}" NORMALIZE _source_owned)
    if(NOT _source_owned)
        message(FATAL_ERROR
            "${EC_MMAKE_ID}: source is outside fetch destination: ${_source}")
    endif()
    cmake_path(IS_PREFIX _build_root "${_binary}" NORMALIZE _binary_owned)
    set(_external_binary_root "${_build_root}/gen/external-cmake")
    cmake_path(NORMAL_PATH _external_binary_root)
    cmake_path(IS_PREFIX _external_binary_root "${_binary}"
        NORMALIZE _binary_helper_owned)
    if(NOT _binary_owned OR NOT _binary_helper_owned OR
       _binary STREQUAL _external_binary_root)
        message(FATAL_ERROR
            "${EC_MMAKE_ID}: external binary directory must be a private child of ${_external_binary_root}: ${_binary}")
    endif()
    string(SHA256 _binary_key "${_binary}")
    get_property(_binary_owner GLOBAL PROPERTY
        "AROS_EXTERNAL_BINARY_OWNER_${_binary_key}")
    if(_binary_owner AND NOT _binary_owner STREQUAL EC_MMAKE_ID)
        message(FATAL_ERROR
            "${EC_MMAKE_ID}: external binary directory is already owned by ${_binary_owner}: ${_binary}")
    endif()
    set_property(GLOBAL PROPERTY
        "AROS_EXTERNAL_BINARY_OWNER_${_binary_key}" "${EC_MMAKE_ID}")
    cmake_path(IS_PREFIX _build_root "${_prefix}" NORMALIZE _prefix_owned)
    if(NOT _prefix_owned OR _prefix STREQUAL _build_root)
        message(FATAL_ERROR
            "${EC_MMAKE_ID}: external install prefix escapes the build tree: ${_prefix}")
    endif()
    foreach(_kind IN ITEMS source fetch prefix)
        cmake_path(IS_PREFIX _binary "${_${_kind}}"
            NORMALIZE _binary_contains_owned_path)
        cmake_path(IS_PREFIX _${_kind} "${_binary}"
            NORMALIZE _owned_path_contains_binary)
        if(_binary_contains_owned_path OR _owned_path_contains_binary)
            message(FATAL_ERROR
                "${EC_MMAKE_ID}: external binary directory overlaps ${_kind}: ${_${_kind}}")
        endif()
    endforeach()
    set(_products "")
    set(_library_products "")
    set(_header_products "")
    foreach(_kind IN ITEMS LIBRARY_PRODUCTS HEADER_PRODUCTS AUXILIARY_PRODUCTS)
        foreach(_raw_product IN LISTS EC_${_kind})
            if(_raw_product MATCHES "[;\"$\\\r\n]")
                message(FATAL_ERROR
                    "${EC_MMAKE_ID}: unsafe external product path '${_raw_product}'")
            endif()
            set(_product "${_raw_product}")
            cmake_path(ABSOLUTE_PATH _product
                BASE_DIRECTORY "${_prefix}" NORMALIZE
                OUTPUT_VARIABLE _product)
            cmake_path(IS_PREFIX _prefix "${_product}" NORMALIZE _inside_prefix)
            if(NOT _inside_prefix OR _product STREQUAL _prefix)
                message(FATAL_ERROR
                    "${EC_MMAKE_ID}: external product escapes install prefix: ${_product}")
            endif()
            list(APPEND _products "${_product}")
            if(_kind STREQUAL "LIBRARY_PRODUCTS")
                list(APPEND _library_products "${_product}")
            else()
                list(APPEND _header_products "${_product}")
            endif()
        endforeach()
    endforeach()
    list(LENGTH EC_LIBRARY_PRODUCTS _declared_library_count)
    list(LENGTH EC_HEADER_PRODUCTS _declared_header_count)
    list(LENGTH EC_AUXILIARY_PRODUCTS _declared_auxiliary_count)
    math(EXPR _declared_product_count
        "${_declared_library_count} + ${_declared_header_count} + ${_declared_auxiliary_count}")
    list(REMOVE_DUPLICATES _products)
    aros_record_origin(TARGET "${EC_MMAKE_ID}"
        RECIPE_DIRECTORY "${EC_RECIPE_DIRECTORY}"
        FILES ${_products} SOURCES "${EC_SOURCE_DIR}")
    list(LENGTH _products _product_count)
    if(NOT _declared_product_count EQUAL _product_count)
        message(FATAL_ERROR
            "${EC_MMAKE_ID}: duplicate external product")
    endif()
    list(LENGTH _library_products _library_count)
    set(_expected_archive
        "${_prefix}/lib/${CMAKE_STATIC_LIBRARY_PREFIX}${EC_PROVIDED_LIBRARY}${CMAKE_STATIC_LIBRARY_SUFFIX}")
    cmake_path(NORMAL_PATH _expected_archive)
    if(NOT EC_LIBRARY_GROUP AND (NOT _library_count EQUAL 1 OR
       NOT _expected_archive IN_LIST _library_products))
        message(FATAL_ERROR
            "${EC_MMAKE_ID}: provided library must install exactly ${_expected_archive}")
    endif()
    if(EC_LIBRARY_GROUP AND NOT EC_BUILD_TARGETS)
        message(FATAL_ERROR "${EC_MMAKE_ID}: component library group requires explicit build targets")
    endif()
    if(EC_INSTALL_SUBDIR)
        if(NOT EC_INSTALL_SUBDIR MATCHES "^[A-Za-z0-9_][A-Za-z0-9_-]*$" OR
           NOT EC_BUILD_TARGETS OR EC_INSTALL_COMPONENTS OR EC_LIBRARY_GROUP)
            message(FATAL_ERROR "${EC_MMAKE_ID}: invalid staged subdirectory install")
        endif()
    elseif(EC_BUILD_TARGETS AND NOT EC_INSTALL_COMPONENTS)
        message(FATAL_ERROR "${EC_MMAKE_ID}: selective build requires explicit install components")
    endif()
    foreach(_component IN LISTS EC_BUILD_TARGETS EC_INSTALL_COMPONENTS)
        if(NOT _component MATCHES "^[A-Za-z0-9_.+-]+$")
            message(FATAL_ERROR "${EC_MMAKE_ID}: invalid external build/install component ${_component}")
        endif()
    endforeach()
    foreach(_product IN LISTS _products)
        string(SHA256 _product_key "${_product}")
        get_property(_previous_owner GLOBAL PROPERTY
            "AROS_EXTERNAL_PRODUCT_OWNER_${_product_key}")
        if(_previous_owner AND NOT _previous_owner STREQUAL EC_MMAKE_ID)
            message(FATAL_ERROR
                "${EC_MMAKE_ID}: ${_product} is already owned by ${_previous_owner}")
        endif()
        set_property(GLOBAL PROPERTY
            "AROS_EXTERNAL_PRODUCT_OWNER_${_product_key}" "${EC_MMAKE_ID}")
    endforeach()
    foreach(_library IN LISTS _library_products)
        cmake_path(GET _library FILENAME _archive_name)
        if(NOT _archive_name MATCHES "^lib([A-Za-z0-9_.+-]+)\\.a$")
            message(FATAL_ERROR "${EC_MMAKE_ID}: component is not a static archive: ${_library}")
        endif()
        _aros_claim_linklib_archive("${EC_MMAKE_ID}" "${_prefix}/lib" "${CMAKE_MATCH_1}")
    endforeach()

    set(_public_include_dirs "")
    foreach(_raw_include IN LISTS EC_PUBLIC_INCLUDE_DIRS)
        if(_raw_include MATCHES "[;\"$\\\r\n]")
            message(FATAL_ERROR
                "${EC_MMAKE_ID}: unsafe public include path '${_raw_include}'")
        endif()
        set(_include "${_raw_include}")
        cmake_path(ABSOLUTE_PATH _include
            BASE_DIRECTORY "${_prefix}" NORMALIZE OUTPUT_VARIABLE _include)
        cmake_path(IS_PREFIX _prefix "${_include}" NORMALIZE _inside_prefix)
        if(NOT _inside_prefix OR _include STREQUAL _prefix)
            message(FATAL_ERROR
                "${EC_MMAKE_ID}: public include directory escapes install prefix: ${_include}")
        endif()
        list(APPEND _public_include_dirs "${_include}")
    endforeach()
    list(REMOVE_DUPLICATES _public_include_dirs)

    foreach(_option IN LISTS EC_OPTIONS EC_HOST_TOOL_OPTIONS)
        string(FIND "${_option}" ";" _semicolon)
        string(FIND "${_option}" "\n" _newline)
        if(NOT _semicolon EQUAL -1 OR NOT _newline EQUAL -1 OR
           NOT _option MATCHES "^(-D[A-Za-z_][A-Za-z0-9_]*(:[A-Za-z]+)?=[A-Za-z0-9_.+:/=-]*|-Wno-error=dev)$")
            message(FATAL_ERROR
                "${EC_MMAKE_ID}: unsafe external CMake option '${_option}'")
        endif()
        if(_option MATCHES
           "^-DCMAKE_(INSTALL_PREFIX|TOOLCHAIN_FILE|SYSTEM_NAME|SYSTEM_PROCESSOR|C_COMPILER|CXX_COMPILER|ASM_COMPILER|AR|RANLIB|C_FLAGS|CXX_FLAGS|ASM_FLAGS|EXE_LINKER_FLAGS|TRY_COMPILE_TARGET_TYPE)(:|=)")
            message(FATAL_ERROR
                "${EC_MMAKE_ID}: external option overrides a forced toolchain setting: ${_option}")
        endif()
    endforeach()

    # Reuse the parent directory's target options/definitions so a nested
    # build selects the exact same ISA and AROS ABI. Bare-metal Clang has no
    # installed AROS specs, hence the explicit POSIX/stdc namespace order.
    get_directory_property(_parent_options COMPILE_OPTIONS)
    get_directory_property(_parent_definitions COMPILE_DEFINITIONS)
    get_directory_property(_parent_includes INCLUDE_DIRECTORIES)
    set(_target_flags "")
    foreach(_define IN LISTS EC_COMPILE_DEFINES)
        if(NOT _define MATCHES "^[A-Za-z_][A-Za-z0-9_]*(=[A-Za-z0-9_.+-]+)?$")
            message(FATAL_ERROR "${EC_MMAKE_ID}: invalid external compile definition ${_define}")
        endif()
        list(APPEND _target_flags "-D${_define}")
    endforeach()
    foreach(_option IN LISTS _parent_options)
        if(_option STREQUAL "$<$<COMPILE_LANGUAGE:CXX>:-nostdinc++>" OR
           (DEFINED AROS_POSIX_CXX_OPTION AND _option STREQUAL AROS_POSIX_CXX_OPTION))
            # Reapplied to the nested C++ flags below together with the
            # explicit libc++ include root.
            continue()
        endif()
        if(_option STREQUAL AROS_FREESTANDING_C_OPTION)
            # Left out of the nested C++ flags below.
            set(_option "-ffreestanding")
        endif()
        if(_option MATCHES "[;\r\n]" OR _option MATCHES "^\\$<")
            message(FATAL_ERROR
                "${EC_MMAKE_ID}: unsupported parent compile option '${_option}'")
        endif()
        list(APPEND _target_flags "${_option}")
    endforeach()
    foreach(_definition IN LISTS _parent_definitions)
        if(_definition MATCHES "[;\r\n]" OR _definition MATCHES "^\\$<")
            message(FATAL_ERROR
                "${EC_MMAKE_ID}: unsupported parent compile definition '${_definition}'")
        endif()
        list(APPEND _target_flags "-D${_definition}")
    endforeach()
    set(_external_includes
        "${AROS_SDK_INCLUDE_DIR}/aros/posixc"
        "${AROS_SDK_INCLUDE_DIR}/aros/stdc")
    list(APPEND _external_includes ${_parent_includes})
    list(REMOVE_DUPLICATES _external_includes)
    foreach(_include IN LISTS _external_includes)
        if(_include STREQUAL AROS_DEFAULT_POSIXC_INCLUDE)
            # A nested configure build receives the concrete namespace above,
            # not a native-target generator expression from its parent.
            continue()
        endif()
        if(_include STREQUAL
           "$<$<COMPILE_LANGUAGE:CXX>:${AROS_CROSS_TOOLCHAIN_ROOT}/include/c++/v1>")
            # The nested build receives this language-specific root below.
            # It cannot be copied into the common C/CXX/ASM flag list.
            continue()
        endif()
        if(_include MATCHES "[;\r\n]" OR _include MATCHES "^\\$<")
            message(FATAL_ERROR
                "${EC_MMAKE_ID}: unsupported parent include '${_include}'")
        endif()
        # CMAKE_<LANG>_FLAGS is a command-line string rather than a CMake
        # argument list. Preserve an include root containing whitespace when
        # the nested generator parses that string into compiler arguments.
        if(AROS_TOOLCHAIN STREQUAL "gnu" AND
           (_include STREQUAL "${AROS_SDK_INCLUDE_DIR}/aros/posixc" OR
            _include STREQUAL "${AROS_SDK_INCLUDE_DIR}/aros/stdc"))
            list(APPEND _target_flags "-isystem \"${_include}\"")
        else()
            list(APPEND _target_flags "-I\"${_include}\"")
        endif()
    endforeach()
    string(JOIN " " _target_flags_string ${_target_flags})
    # C++ is hosted here as well, see AROS_FREESTANDING_C_OPTION.
    # -fno-builtin stays, so builtin selection is unchanged.
    set(_cxx_target_flags ${_target_flags})
    list(REMOVE_ITEM _cxx_target_flags "-ffreestanding")
    string(JOIN " " _cxx_target_flags_string ${_cxx_target_flags})
    foreach(_language IN ITEMS C CXX ASM)
        set(_parent_language_flags "${CMAKE_${_language}_FLAGS}")
        if(_parent_language_flags MATCHES "[;\r\n]")
            message(FATAL_ERROR
                "${EC_MMAKE_ID}: unsafe parent ${_language} flags")
        endif()
        if(_language STREQUAL "CXX")
            set(_language_target_flags "${_cxx_target_flags_string}")
        else()
            set(_language_target_flags "${_target_flags_string}")
        endif()
        string(STRIP
            "${_parent_language_flags} ${_language_target_flags}"
            _${_language}_flags)
    endforeach()
    if(AROS_CROSS_TOOLCHAIN_ROOT)
        # libc++'s C-compatible wrappers must be searched before the AROS SDK
        # in nested C++ builds for the same reason as in the parent graph.
        string(PREPEND _CXX_flags
            "-nostdinc++ -I\"${AROS_CROSS_TOOLCHAIN_ROOT}/include/c++/v1\" ")
    endif()

    # Nested CMake builds always receive the POSIX namespace. Keep the
    # parent's feature defaults scoped to C++ in the child as well.
    if(DEFINED AROS_POSIX_CXX_OPTION AND AROS_POSIX_CXX_OPTION IN_LIST _parent_options)
        string(PREPEND _CXX_flags "-imacros \"${AROS_LIBCXX_FEATURES_HEADER}\" ")
    endif()

    cmake_path(GET CMAKE_CURRENT_FUNCTION_LIST_DIR PARENT_PATH
        _aros_source_root)
    set(_output_verifier
        "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/VerifyOutputs.cmake")

    # Ninja and Make both trust a successful custom command even if it failed
    # to create one of its declared outputs. Verify the complete install
    # contract before writing the success stamp. file(GENERATE) preserves the
    # manifest timestamp across no-op reconfigures.
    set(_products_manifest
        "${CMAKE_CURRENT_BINARY_DIR}/.aros-${EC_MMAKE_ID}-products.cmake")
    set(_products_manifest_content "set(EXPECTED_OUTPUTS\n")
    foreach(_product IN LISTS _products)
        string(APPEND _products_manifest_content "    \"${_product}\"\n")
    endforeach()
    string(APPEND _products_manifest_content ")\n")
    file(GENERATE OUTPUT "${_products_manifest}"
        CONTENT "${_products_manifest_content}")

    set(_forced_options
        "-DCMAKE_SYSTEM_NAME=AROS"
        "-DCMAKE_SYSTEM_VERSION=1"
        "-DCMAKE_SYSTEM_PROCESSOR=${AROS_TARGET_CPU}"
        "-DCMAKE_MODULE_PATH=${AROS_SOURCE_DIR}/config/cmake"
        "-DCMAKE_TRY_COMPILE_TARGET_TYPE=STATIC_LIBRARY"
        "-DBUILD_SHARED_LIBS=OFF"
        "-DCMAKE_INSTALL_PREFIX=${_prefix}"
        "-DCMAKE_C_COMPILER=${CMAKE_C_COMPILER}"
        "-DAROS_EXTERNAL_CXX_COMPILER=${CMAKE_CXX_COMPILER}"
        "-DAROS_EXTERNAL_ASM_COMPILER=${CMAKE_ASM_COMPILER}"
        "-DCMAKE_AR=${CMAKE_AR}"
        "-DCMAKE_RANLIB=${CMAKE_RANLIB}"
        "-DCMAKE_C_FLAGS=${_C_flags}"
        "-DAROS_EXTERNAL_CXX_FLAGS=${_CXX_flags}"
        "-DAROS_EXTERNAL_ASM_FLAGS=${_ASM_flags}")
    if(EC_HOST_BUILD)
        if(EC_HOST_TOOLS OR EC_COMPILE_DEFINES OR EC_LIBRARY_GROUP)
            message(FATAL_ERROR "${EC_MMAKE_ID}: host library cannot consume target options")
        endif()
        if(AROS_HOST_CC)
            set(_native_cc "${AROS_HOST_CC}")
        else()
            find_program(_native_cc NAMES cc REQUIRED NO_CMAKE_FIND_ROOT_PATH)
        endif()
        set(_forced_options "-DCMAKE_C_COMPILER=${_native_cc}"
            "-DBUILD_SHARED_LIBS=OFF" "-DCMAKE_INSTALL_PREFIX=${_prefix}")
    endif()
    set(_host_inputs "")
    set(_host_keys "")
    set(_host_tools "")
    set(_host_binary "${_build_root}/hosttools/external-cmake/${EC_MMAKE_ID}")
    foreach(_binding IN LISTS EC_HOST_TOOLS)
        if(NOT _binding MATCHES "^([A-Z][A-Z0-9_]+)=([A-Za-z0-9_.+-]+)$")
            message(FATAL_ERROR "${EC_MMAKE_ID}: invalid host-tool binding '${_binding}'")
        endif()
        set(_key "${CMAKE_MATCH_1}")
        set(_tool "${CMAKE_MATCH_2}")
        if(_key IN_LIST _host_keys)
            message(FATAL_ERROR "${EC_MMAKE_ID}: duplicate host-tool binding ${_key}")
        endif()
        list(APPEND _host_keys "${_key}")
        list(APPEND _host_tools "${_tool}")
        set(_executable "${_host_binary}/bin/${_tool}")
        foreach(_option IN LISTS EC_OPTIONS)
            if(_option MATCHES "^-D${_key}(:|=)")
                message(FATAL_ERROR "${EC_MMAKE_ID}: option overrides host-tool binding ${_key}")
            endif()
        endforeach()
        list(APPEND _forced_options "-D${_key}=${_executable}")
        list(APPEND _host_inputs "${_executable}")
    endforeach()
    if(EC_HOST_TOOL_OPTIONS AND NOT _host_tools)
        message(FATAL_ERROR "${EC_MMAKE_ID}: host-tool options require host tools")
    endif()
    # Pass the frontend policy, not CMake's derived launcher variables. CMake
    # implements compiler launchers for C/C++ only; each nested build must
    # apply the same explicit policy through CompilerCache.cmake.
    if(DEFINED AROS_COMPILER_CACHE_MODE)
        list(APPEND _forced_options
            "-DAROS_COMPILER_CACHE_MODE=${AROS_COMPILER_CACHE_MODE}")
        if(DEFINED AROS_COMPILER_CACHE_EXECUTABLE AND
           NOT AROS_COMPILER_CACHE_EXECUTABLE STREQUAL "")
            list(APPEND _forced_options
                "-DAROS_COMPILER_CACHE_EXECUTABLE=${AROS_COMPILER_CACHE_EXECUTABLE}")
        endif()
    endif()

    # External CMake projects are fetched third-party code (FETCH_TARGET is
    # required). Like Port-only targets, they keep their own warning policy
    # and do not inherit CMAKE_COMPILE_WARNING_AS_ERROR.
    # Load after the policy arguments so external projects get the same
    # launcher policy even if they never include the AROS toolchain file.
    set(_defaults "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/ExternalCompilerDefaults.cmake")
    list(APPEND _forced_options -C "${_defaults}")
    list(APPEND _host_inputs "${_defaults}" "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/CompilerCache.cmake")

    # Nested CMake depfiles are not visible to the parent Ninja graph. Check
    # the complete staged public SDK at build time (after generated headers),
    # including additions/deletions, and change this shared byproduct only
    # when its contents change. Reconfiguring alone must not rebuild LLVM.
    set(_sdk_contract "${CMAKE_BINARY_DIR}/gen/external-cmake/sdk.contract")
    if(EC_HOST_BUILD)
        set(_sdk_contract "")
    elseif(NOT TARGET aros-external-sdk-contract)
        add_custom_target(aros-external-sdk-contract
            COMMAND "${CMAKE_COMMAND}"
                "-DSDK_ROOT=${AROS_SDK_INCLUDE_DIR}"
                "-DGEN_ROOT=${AROS_GENINC_DIR}"
                "-DOUTPUT=${_sdk_contract}"
                -P "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/ExternalSdkContract.cmake"
            BYPRODUCTS "${_sdk_contract}"
            COMMENT "Checking external producer SDK contract"
            VERBATIM)
        set_property(TARGET aros-external-sdk-contract PROPERTY
            AROS_EXTERNAL_SDK_CHECK TRUE)
    endif()
    set(_stamp "${_binary}/.aros-${EC_MMAKE_ID}-installed")
    if(_host_tools)
        # These programs run during the target build. Build them for this
        # machine from the same source, apart from the target build tree.
        set(_host_compilers "")
        foreach(_lang IN ITEMS C CXX)
            if(_lang STREQUAL "C")
                set(_compiler "${AROS_HOST_CC}")
                set(_fallback cc)
            else()
                set(_compiler "${AROS_HOST_CXX}")
                set(_fallback c++)
            endif()
            if(NOT _compiler)
                set(_compiler "${_fallback}")
            endif()
            list(APPEND _host_compilers "-DCMAKE_${_lang}_COMPILER=${_compiler}")
        endforeach()
        aros_nested_build_pool(_pool)
        set(_host_cache_options ${_forced_options})
        list(FILTER _host_cache_options INCLUDE REGEX "^-DAROS_COMPILER_CACHE_")
        set(_host_executables "")
        foreach(_tool IN LISTS _host_tools)
            list(APPEND _host_executables "${_host_binary}/bin/${_tool}")
        endforeach()
        add_custom_command(
            OUTPUT ${_host_executables}
            COMMAND "${CMAKE_COMMAND}" -E rm -rf "${_host_binary}"
            COMMAND "${CMAKE_COMMAND}" -S "${_source}" -B "${_host_binary}"
                -G "${CMAKE_GENERATOR}"
                "-DCMAKE_MAKE_PROGRAM=${CMAKE_MAKE_PROGRAM}"
                ${EC_HOST_TOOL_OPTIONS}
                "-DCMAKE_RUNTIME_OUTPUT_DIRECTORY=${_host_binary}/bin"
                ${_host_compilers}
                ${_host_cache_options}
                -C "${_defaults}"
            COMMAND "${CMAKE_COMMAND}" --build "${_host_binary}" --target ${_host_tools}
            DEPENDS "${_fetch_stamp}" "${_defaults}"
                "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/CompilerCache.cmake"
            COMMENT "Building host tools of ${EC_MMAKE_ID}"
            ${_pool}
            VERBATIM
            COMMAND_EXPAND_LISTS)
    endif()
    # Apple ranlib refreshes the archive index timestamp on install. Keep
    # configure, build and install under the same deterministic environment.
    set(_external_cmake "${CMAKE_COMMAND}" -E env ZERO_AR_DATE=1 "${CMAKE_COMMAND}")
    set(_build_command ${_external_cmake} --build "${_binary}")
    set(_install_commands "")
    if(EC_INSTALL_SUBDIR)
        # Isolate incidental upstream installs (private headers, examples).
        # Only the products bound to this provider may enter the public prefix.
        set(_stage "${_binary}/install")
        list(REMOVE_ITEM _forced_options "-DCMAKE_INSTALL_PREFIX=${_prefix}")
        list(APPEND _forced_options "-DCMAKE_INSTALL_PREFIX=${_stage}")
        list(APPEND _build_command --target ${EC_BUILD_TARGETS})
        list(APPEND _install_commands COMMAND ${_external_cmake} --install
            "${_binary}/${EC_INSTALL_SUBDIR}")
        foreach(_product IN LISTS _products)
            cmake_path(RELATIVE_PATH _product BASE_DIRECTORY "${_prefix}" OUTPUT_VARIABLE _relative)
            cmake_path(GET _product PARENT_PATH _parent)
            list(APPEND _install_commands
                COMMAND "${CMAKE_COMMAND}" -E make_directory "${_parent}"
                COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${_stage}/${_relative}" "${_product}")
        endforeach()
    elseif(EC_BUILD_TARGETS)
        list(APPEND _build_command --target ${EC_BUILD_TARGETS})
        foreach(_component IN LISTS EC_INSTALL_COMPONENTS)
            list(APPEND _install_commands COMMAND ${_external_cmake} --install "${_binary}" --component "${_component}")
            aros_record_installed_origin(TARGET "${EC_MMAKE_ID}"
                RECIPE_DIRECTORY "${EC_RECIPE_DIRECTORY}" SOURCE "${EC_SOURCE_DIR}"
                MANIFEST "${_binary}/install_manifest_${_component}.txt")
        endforeach()
        list(APPEND _install_commands COMMAND "${CMAKE_COMMAND}" -E make_directory "${_prefix}/lib")
        foreach(_library IN LISTS _library_products)
            cmake_path(GET _library FILENAME _archive_name)
            list(APPEND _install_commands COMMAND "${CMAKE_COMMAND}" -E copy_if_different
                "${_binary}/lib/${_archive_name}" "${_library}")
        endforeach()
    else()
        list(APPEND _install_commands COMMAND ${_external_cmake} --install "${_binary}")
        # The products are only a part of what the project installs.
        aros_record_installed_origin(TARGET "${EC_MMAKE_ID}"
            RECIPE_DIRECTORY "${EC_RECIPE_DIRECTORY}" SOURCE "${EC_SOURCE_DIR}"
            MANIFEST "${_binary}/install_manifest.txt")
    endif()
    aros_nested_build_pool(_pool)
    add_custom_command(
        OUTPUT "${_stamp}" ${_products}
        # The rule runs only when an input/contract changed or a product is
        # missing. A clean private cache prevents a source-version change or
        # removed option from surviving in the nested CMakeCache.txt.
        COMMAND "${CMAKE_COMMAND}" -E rm -rf "${_binary}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${_binary}" "${_prefix}"
        COMMAND ${_external_cmake} -S "${_source}" -B "${_binary}"
            -G "${CMAKE_GENERATOR}"
            "-DCMAKE_MAKE_PROGRAM=${CMAKE_MAKE_PROGRAM}"
            ${EC_OPTIONS}
            ${_forced_options}
        COMMAND ${_build_command}
        # CMake's ordinary install freshness check compares size/timestamps,
        # not bytes. A fast equal-sized ABI rebuild can otherwise leave the
        # old installed archive in place. Remove only declared build products
        # after a successful build, before installing their replacements.
        COMMAND "${CMAKE_COMMAND}" -E rm -f ${_products}
        ${_install_commands}
        COMMAND "${CMAKE_COMMAND}"
            "-DMANIFEST=${_products_manifest}"
            -P "${_output_verifier}"
        COMMAND "${CMAKE_COMMAND}" -E touch "${_stamp}"
        DEPENDS "${_fetch_stamp}" "${_output_verifier}"
            "${_products_manifest}" "${_sdk_contract}" ${_host_inputs}
        COMMENT "Building external CMake target ${EC_MMAKE_ID}"
        ${_pool}
        VERBATIM
        COMMAND_EXPAND_LISTS)
    add_custom_target("${EC_MMAKE_ID}"
        DEPENDS "${_stamp}" ${_products})

    add_library("${_interface_target}" INTERFACE)
    add_dependencies("${_interface_target}" "${EC_MMAKE_ID}")
    if(EC_LIBRARY_GROUP)
        if(CMAKE_VERSION VERSION_LESS 3.24)
            message(FATAL_ERROR "${EC_MMAKE_ID}: external archive groups require CMake 3.24 or newer")
        endif()
        # Collector availability alone does not select its link rule. Without
        # LLD the compiler driver still owns links and needs forwarded flags.
        if(AROS_LLD_BIN OR AROS_LINKER_BIN)
            set(_group_start "--start-group")
            set(_group_end "--end-group")
        else()
            set(_group_start "-Wl,--start-group")
            set(_group_end "-Wl,--end-group")
        endif()
        # Bare repeated end markers in transitive INTERFACE_LINK_LIBRARIES
        # are de-duplicated by CMake. A second group then nests in the first
        # and LLD rejects it. Model this as a real group so CMake owns both
        # boundaries. Cache variables make the feature visible at the end of
        # the directory scope, when link generator expressions are evaluated.
        set(CMAKE_LINK_GROUP_USING_aros_rescan "${_group_start};${_group_end}"
            CACHE INTERNAL "AROS collector/driver rescan group" FORCE)
        set(CMAKE_LINK_GROUP_USING_aros_rescan_SUPPORTED TRUE
            CACHE INTERNAL "AROS rescan group support" FORCE)
        list(JOIN _library_products "," _group_libraries)
        set(_group "$<LINK_GROUP:aros_rescan,${_group_libraries}>")
        target_link_libraries("${_interface_target}" INTERFACE "${_group}")
        set_property(TARGET "${_interface_target}" PROPERTY AROS_ORDERED_ARCHIVE_GROUP "${_group}")
        set_property(TARGET "${_interface_target}" PROPERTY AROS_ORDERED_ARCHIVES "${_library_products}")
    else()
        target_link_libraries("${_interface_target}" INTERFACE "${_expected_archive}")
    endif()
    target_include_directories("${_interface_target}" INTERFACE
        ${_public_include_dirs})
    if(EC_HOST_BUILD)
        _aros_register_host_library("${_interface_target}" "${EC_MMAKE_ID}"
            "${EC_PROVIDED_LIBRARY}" "${_library_products}" "${_header_products}"
            "${_public_include_dirs}" "${EC_LIBRARY_GROUP}")
        set_property(TARGET "${EC_MMAKE_ID}" PROPERTY
            AROS_EXTERNAL_INTERFACE_TARGET "${_interface_target}")
        return()
    endif()
    set_property(TARGET "${EC_MMAKE_ID}" PROPERTY
        AROS_EXTERNAL_INTERFACE_TARGET "${_interface_target}")
    if(EC_HEADER_PRODUCTS)
        get_property(_registered GLOBAL PROPERTY AROS_EXTERNAL_HEADER_PROVIDERS SET)
        if(NOT _registered)
            cmake_language(DEFER CALL _aros_bind_external_headers)
        endif()
        set_property(GLOBAL APPEND PROPERTY AROS_EXTERNAL_HEADER_PROVIDERS "${EC_MMAKE_ID}")
    endif()
endfunction()

# aros_generate_defines_header(OWNER <mmake> OUTPUT <file>
#                              DEFINES "<identifier> <literal>"...
#                              [DEPENDS <make-source-files...>]
#                              [CONSUMERS <compile-targets...>])
#
# Materialises the deliberately narrow literal `echo "#define ..."` recipe
# shape accepted by the transpiler. The output is always a build product below
# CMAKE_BINARY_DIR; no configure-time placeholder is created.
function(aros_generate_defines_header)
    set(oneValueArgs OWNER OUTPUT)
    set(multiValueArgs DEFINES DEPENDS CONSUMERS)
    cmake_parse_arguments(DH "" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if(DH_UNPARSED_ARGUMENTS OR DH_KEYWORDS_MISSING_VALUES)
        message(FATAL_ERROR
            "aros_generate_defines_header received malformed arguments")
    endif()
    if(NOT DH_OWNER OR NOT DH_OUTPUT OR NOT DH_DEFINES)
        message(FATAL_ERROR
            "aros_generate_defines_header requires OWNER, OUTPUT and DEFINES")
    endif()
    if(TARGET "${DH_OWNER}")
        message(FATAL_ERROR
            "aros_generate_defines_header owner '${DH_OWNER}' was already declared")
    endif()

    cmake_path(ABSOLUTE_PATH CMAKE_BINARY_DIR
        NORMALIZE OUTPUT_VARIABLE _binary_root)
    cmake_path(ABSOLUTE_PATH DH_OUTPUT
        BASE_DIRECTORY "${_binary_root}" NORMALIZE OUTPUT_VARIABLE _output)
    cmake_path(IS_PREFIX _binary_root "${_output}" NORMALIZE _inside_build)
    if(NOT _inside_build OR _output STREQUAL _binary_root)
        message(FATAL_ERROR
            "${DH_OWNER}: defines-header output escapes the build tree: ${_output}")
    endif()

    set(_define_names "")
    foreach(_definition IN LISTS DH_DEFINES)
        if(NOT _definition MATCHES
           "^([A-Za-z_][A-Za-z0-9_]*) ([A-Za-z0-9_+.,:/<>=!&|%*~?@#^()-]+)$")
            message(FATAL_ERROR
                "${DH_OWNER}: invalid literal define payload: '${_definition}'")
        endif()
        set(_define_name "${CMAKE_MATCH_1}")
        if(_define_name IN_LIST _define_names)
            message(FATAL_ERROR
                "${DH_OWNER}: duplicate literal define: ${_define_name}")
        endif()
        list(APPEND _define_names "${_define_name}")
    endforeach()

    string(SHA256 _output_key "${_output}")
    get_property(_previous_owner GLOBAL PROPERTY
        "AROS_DEFINE_HEADER_OWNER_${_output_key}")
    if(_previous_owner AND NOT _previous_owner STREQUAL DH_OWNER)
        message(FATAL_ERROR
            "${DH_OWNER}: ${_output} is already owned by ${_previous_owner}")
    endif()
    set_property(GLOBAL PROPERTY
        "AROS_DEFINE_HEADER_OWNER_${_output_key}" "${DH_OWNER}")

    set(_dependencies "")
    foreach(_dependency IN LISTS DH_DEPENDS)
        cmake_path(ABSOLUTE_PATH _dependency
            BASE_DIRECTORY "${AROS_SOURCE_DIR}"
            NORMALIZE OUTPUT_VARIABLE _dependency_abs)
        if(NOT EXISTS "${_dependency_abs}" OR IS_DIRECTORY "${_dependency_abs}")
            message(FATAL_ERROR
                "${DH_OWNER}: missing defines-header dependency ${_dependency_abs}")
        endif()
        list(APPEND _dependencies "${_dependency_abs}")
    endforeach()
    list(REMOVE_DUPLICATES _dependencies)
    if(_dependencies)
        set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
            ${_dependencies})
    endif()

    set(_writer "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/WriteDefinesHeader.cmake")
    get_filename_component(_output_dir "${_output}" DIRECTORY)
    add_custom_command(
        OUTPUT "${_output}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${_output_dir}"
        COMMAND "${CMAKE_COMMAND}"
            "-DBINARY_ROOT=${_binary_root}"
            "-DOUTPUT=${_output}"
            "-DDEFINES=${DH_DEFINES}"
            -P "${_writer}"
        # The standalone writer preserves mtime when contents are identical.
        # A build rule must nevertheless make its declared OUTPUT newer than
        # a changed dependency, otherwise Makefile generators rerun forever.
        COMMAND "${CMAKE_COMMAND}" -E touch "${_output}"
        DEPENDS "${_writer}" ${_dependencies}
        COMMENT "Generating literal defines header ${_output}"
        VERBATIM)
    add_custom_target("${DH_OWNER}" DEPENDS "${_output}")

    list(REMOVE_DUPLICATES DH_CONSUMERS)
    foreach(_consumer IN LISTS DH_CONSUMERS)
        if(NOT TARGET "${_consumer}")
            message(FATAL_ERROR
                "${DH_OWNER}: missing defines-header consumer ${_consumer}")
        endif()
        get_target_property(_consumer_type "${_consumer}" TYPE)
        if(_consumer_type STREQUAL "UTILITY")
            message(FATAL_ERROR
                "${DH_OWNER}: defines-header consumer ${_consumer} does not compile")
        endif()
        if(NOT _consumer STREQUAL DH_OWNER)
            add_dependencies("${_consumer}" "${DH_OWNER}")
        endif()
        target_include_directories("${_consumer}" BEFORE PRIVATE "${_output_dir}")
    endforeach()
endfunction()

function(aros_generate_bison_output)
    set(oneValueArgs OWNER INPUT OUTPUT)
    cmake_parse_arguments(BO "" "${oneValueArgs}" "" ${ARGN})
    if(NOT BO_OWNER OR NOT BO_INPUT OR NOT BO_OUTPUT)
        message(FATAL_ERROR
            "aros_generate_bison_output requires OWNER, INPUT and OUTPUT")
    endif()
    if(NOT TARGET "${BO_OWNER}")
        message(FATAL_ERROR
            "${BO_OWNER}: Bison output consumer target does not exist")
    endif()
    cmake_path(ABSOLUTE_PATH BO_INPUT NORMALIZE OUTPUT_VARIABLE _input)
    cmake_path(ABSOLUTE_PATH BO_OUTPUT NORMALIZE OUTPUT_VARIABLE _output)
    cmake_path(ABSOLUTE_PATH AROS_SOURCE_DIR NORMALIZE OUTPUT_VARIABLE _source_root)
    cmake_path(ABSOLUTE_PATH CMAKE_BINARY_DIR NORMALIZE OUTPUT_VARIABLE _build_root)
    cmake_path(IS_PREFIX _source_root "${_input}" NORMALIZE _input_allowed)
    cmake_path(IS_PREFIX _build_root "${_output}" NORMALIZE _output_allowed)
    if(NOT _input_allowed OR NOT _output_allowed OR
       NOT _input MATCHES "\\.y$" OR NOT _output MATCHES "\\.c$")
        message(FATAL_ERROR
            "${BO_OWNER}: unsafe Bison input/output contract: ${_input} -> ${_output}")
    endif()

    find_program(_aros_bison NAMES bison
        PATHS /opt/homebrew/opt/bison/bin /usr/local/opt/bison/bin
        NO_DEFAULT_PATH)
    if(NOT _aros_bison)
        find_program(_aros_bison NAMES bison)
    endif()
    if(NOT _aros_bison)
        message(FATAL_ERROR
            "${BO_OWNER}: the exact MetaMake recipe requires a host Bison executable")
    endif()
    execute_process(
        COMMAND "${_aros_bison}" --version
        RESULT_VARIABLE _bison_result
        OUTPUT_VARIABLE _bison_version
        ERROR_VARIABLE _bison_error
        OUTPUT_STRIP_TRAILING_WHITESPACE
        TIMEOUT 10)
    if(NOT _bison_result EQUAL 0)
        message(FATAL_ERROR
            "${BO_OWNER}: host Bison is not executable: ${_bison_error}")
    endif()

    get_filename_component(_output_dir "${_output}" DIRECTORY)
    string(SHA256 _output_key "${_output}")
    string(SUBSTRING "${_output_key}" 0 16 _output_suffix)
    set(_product_owner "${BO_OWNER}--bison-${_output_suffix}")
    add_custom_command(
        OUTPUT "${_output}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${_output_dir}"
        COMMAND "${_aros_bison}" -o "${_output}" "${_input}"
        DEPENDS "${_input}"
        COMMENT "Generating ${_output} with ${_bison_version}"
        VERBATIM)
    add_custom_target("${_product_owner}" DEPENDS "${_output}")
    add_dependencies("${BO_OWNER}" "${_product_owner}")
    target_include_directories("${BO_OWNER}" BEFORE PRIVATE "${_output_dir}")
endfunction()

# aros_transform_header(NAME <mmake> INPUT <file> OUTPUT <file>
#                       [RECIPE_DIRECTORY <src-relative dir>]
#                       [COPY_ONLY | [WHOLE_LINE_CONTAINING] MATCH <literal> REPLACEMENT <literal> |
#                        SUBSTITUTIONS <token replacement...>]
#                       [DEPENDS <fetch-targets...>]
#                       [CONSUMERS <compile-targets...>])
#
# Materialises the deliberately narrow hand-written Make-recipe subset the
# transpiler can prove safe: a line-anchored literal sed substitution.  The
# output is a normal Ninja product, never a configure-time placeholder.
function(aros_transform_header)
    set(oneValueArgs NAME INPUT OUTPUT MATCH REPLACEMENT GENERATED_INPUT_OWNER
        RECIPE_DIRECTORY)
    set(multiValueArgs DEPENDS CONSUMERS SUBSTITUTIONS)
    cmake_parse_arguments(PARSE_ARGV 0 TH "COPY_ONLY;WHOLE_LINE_CONTAINING" "${oneValueArgs}" "${multiValueArgs}")

    if(TH_UNPARSED_ARGUMENTS OR TH_KEYWORDS_MISSING_VALUES OR
       NOT TH_NAME OR NOT TH_INPUT OR NOT TH_OUTPUT OR
       (NOT TH_COPY_ONLY AND NOT TH_MATCH AND NOT TH_SUBSTITUTIONS))
        message(FATAL_ERROR
            "aros_transform_header requires NAME, INPUT, OUTPUT and a safe operation")
    endif()
    if((TH_COPY_ONLY AND (TH_MATCH OR DEFINED TH_REPLACEMENT OR TH_SUBSTITUTIONS OR TH_WHOLE_LINE_CONTAINING)) OR
       (TH_SUBSTITUTIONS AND (TH_MATCH OR DEFINED TH_REPLACEMENT OR TH_WHOLE_LINE_CONTAINING)) OR
       (NOT TH_COPY_ONLY AND NOT TH_SUBSTITUTIONS AND NOT DEFINED TH_REPLACEMENT))
        message(FATAL_ERROR "${TH_NAME}: transformed header requires exactly one operation")
    endif()
    if(NOT "${TH_GENERATED_INPUT_OWNER}" STREQUAL "" AND
       NOT "${TH_GENERATED_INPUT_OWNER}" MATCHES "^[A-Za-z0-9][A-Za-z0-9_.+-]*$")
        message(FATAL_ERROR
            "${TH_NAME}: generated transform input owner is not a registered header owner")
    endif()
    _aros_header_staging_aggregate("${TH_NAME}")

    cmake_path(ABSOLUTE_PATH TH_INPUT NORMALIZE OUTPUT_VARIABLE _input)
    cmake_path(ABSOLUTE_PATH TH_OUTPUT NORMALIZE OUTPUT_VARIABLE _output)
    if(NOT IS_ABSOLUTE "${TH_OUTPUT}" OR TH_OUTPUT MATCHES "[;\"\r\n$]")
        message(FATAL_ERROR "${TH_NAME}: transformed header output must be a safe absolute path")
    endif()
    cmake_path(ABSOLUTE_PATH CMAKE_BINARY_DIR NORMALIZE OUTPUT_VARIABLE _binary_root)
    cmake_path(IS_PREFIX _binary_root "${_output}" NORMALIZE _inside_binary)
    if(NOT _inside_binary OR _output STREQUAL _binary_root)
        message(FATAL_ERROR "${TH_NAME}: transformed header output escapes binary directory: ${_output}")
    endif()
    set(_output_allowed FALSE)
    foreach(_root IN ITEMS
            "${AROS_SDK_INCLUDE_DIR}"
            "${AROS_GENINC_DIR}"
            "${CMAKE_BINARY_DIR}/gen")
        cmake_path(ABSOLUTE_PATH _root NORMALIZE OUTPUT_VARIABLE _allowed_root)
        cmake_path(IS_PREFIX _allowed_root "${_output}" NORMALIZE _inside)
        if(_inside AND NOT _output STREQUAL _allowed_root)
            set(_output_allowed TRUE)
            set(_output_root "${_allowed_root}")
        endif()
    endforeach()
    if(NOT _output_allowed)
        message(FATAL_ERROR
            "${TH_NAME}: transformed header output escapes generated roots: ${_output}")
    endif()

    # Include roots can themselves sit below a symlinked directory. Walking
    # from the binary root, rather than only below the include root, catches
    # that escape and prevents two aliases from evading the output claim.
    file(RELATIVE_PATH _relative_output "${_binary_root}" "${_output}")
    string(REPLACE "/" ";" _output_components "${_relative_output}")
    set(_output_probe "${_binary_root}")
    foreach(_component IN LISTS _output_components)
        set(_output_probe "${_output_probe}/${_component}")
        if(IS_SYMLINK "${_output_probe}")
            message(FATAL_ERROR
                "${TH_NAME}: transformed header output crosses a symlink: ${_output_probe}")
        endif()
    endforeach()
    file(REAL_PATH "${_binary_root}" _binary_real)
    # REAL_PATH requires an existing path on current CMake. A fresh header
    # normally has neither its leaf nor its parent directories yet; resolve
    # its nearest existing ancestor after the complete lexical/symlink walk.
    set(_existing_output "${_output}")
    while(NOT EXISTS "${_existing_output}")
        cmake_path(GET _existing_output PARENT_PATH _existing_output)
    endwhile()
    file(REAL_PATH "${_existing_output}" _output_real)
    cmake_path(IS_PREFIX _binary_real "${_output_real}" NORMALIZE _physical_inside)
    if(NOT _physical_inside)
        message(FATAL_ERROR
            "${TH_NAME}: transformed header output escapes physical binary directory: ${_output}")
    endif()

    set(_input_allowed FALSE)
    set(_generated_input FALSE)
    if(NOT "${TH_GENERATED_INPUT_OWNER}" STREQUAL "")
        # Generated-input chains are admitted only for an exact output already
        # registered by this helper. Restrict the path to the same build-local
        # include roots used for transform outputs; an existing source file or
        # arbitrary cached file is not evidence of a producer.
        foreach(_root IN ITEMS
                "${AROS_SDK_INCLUDE_DIR}"
                "${AROS_GENINC_DIR}"
                "${CMAKE_BINARY_DIR}/gen")
            cmake_path(ABSOLUTE_PATH _root NORMALIZE OUTPUT_VARIABLE _allowed_root)
            cmake_path(IS_PREFIX _allowed_root "${_input}" NORMALIZE _inside)
            if(_inside AND NOT _input STREQUAL _allowed_root)
                set(_input_allowed TRUE)
                set(_input_root "${_allowed_root}")
            endif()
        endforeach()
        if(NOT _input_allowed)
            message(FATAL_ERROR
                "${TH_NAME}: generated transform input is outside generated include roots: ${_input}")
        endif()

        string(SHA256 _input_key "${_input}")
        get_property(_registered_input_owner GLOBAL PROPERTY
            "AROS_TRANSFORM_HEADER_OWNER_${_input_key}")
        if("${_registered_input_owner}" STREQUAL "")
            message(FATAL_ERROR
                "${TH_NAME}: generated transform input has no registered header producer: ${_input}")
        endif()
        if(NOT _registered_input_owner STREQUAL TH_GENERATED_INPUT_OWNER)
            message(FATAL_ERROR
                "${TH_NAME}: generated transform input ${_input} is owned by "
                "${_registered_input_owner}, not ${TH_GENERATED_INPUT_OWNER}")
        endif()
        string(SUBSTRING "${_input_key}" 0 16 _input_suffix)
        set(_input_output_owner "${_registered_input_owner}--header-${_input_suffix}")
        if(NOT TARGET "${_input_output_owner}")
            message(FATAL_ERROR
                "${TH_NAME}: registered generated input ${_input} has no completed producer target")
        endif()

        # The registered producer previously validated this path as an output.
        # Recheck the current tree in case it was replaced before this chain
        # declaration, including symlinked ancestors below the build root.
        file(RELATIVE_PATH _relative_input "${_binary_root}" "${_input}")
        string(REPLACE "/" ";" _input_components "${_relative_input}")
        set(_input_probe "${_binary_root}")
        foreach(_component IN LISTS _input_components)
            set(_input_probe "${_input_probe}/${_component}")
            if(IS_SYMLINK "${_input_probe}")
                message(FATAL_ERROR
                    "${TH_NAME}: generated transform input crosses a symlink: ${_input_probe}")
            endif()
        endforeach()
        set(_generated_input TRUE)
    else()
        # Three roots, not two: with the engine placed in a build directory the
        # project root is the engine, so the AROS tree has to be named separately or
        # every input read from it would be rejected as an escape.
        foreach(_root IN ITEMS
                "${AROS_SOURCE_DIR}" "${CMAKE_SOURCE_DIR}" "${CMAKE_BINARY_DIR}")
            cmake_path(ABSOLUTE_PATH _root NORMALIZE OUTPUT_VARIABLE _allowed_root)
            cmake_path(IS_PREFIX _allowed_root "${_input}" NORMALIZE _inside)
            if(_inside)
                set(_input_allowed TRUE)
                set(_input_root "${_allowed_root}")
            endif()
        endforeach()
    endif()
    if(NOT _input_allowed OR _input STREQUAL _output)
        message(FATAL_ERROR
            "${TH_NAME}: invalid transformed header input: ${_input}")
    endif()

    string(SHA256 _output_key "${_output}")
    get_property(_previous_owner GLOBAL PROPERTY
        "AROS_TRANSFORM_HEADER_OWNER_${_output_key}")
    if(_previous_owner)
        message(FATAL_ERROR
            "${TH_NAME}: ${_output} is already owned by ${_previous_owner}")
    endif()
    set_property(GLOBAL PROPERTY
        "AROS_TRANSFORM_HEADER_OWNER_${_output_key}" "${TH_NAME}")

    set(_dep_files "")
    if(TH_COPY_ONLY)
        list(APPEND _dep_files "${AROS_CMAKE_ENGINE_DIR}/CopyHeader.cmake")
    elseif(TH_SUBSTITUTIONS)
        list(APPEND _dep_files "${AROS_CMAKE_ENGINE_DIR}/SubstituteHeader.cmake")
    elseif(TH_WHOLE_LINE_CONTAINING)
        list(APPEND _dep_files "${AROS_CMAKE_ENGINE_DIR}/ReplaceHeaderLine.cmake")
    elseif(NOT TH_COPY_ONLY)
        list(APPEND _dep_files "${AROS_CMAKE_ENGINE_DIR}/TransformHeader.cmake")
    endif()
    set(_input_fetch_owner "")
    foreach(_dependency IN LISTS TH_DEPENDS)
        if(NOT TARGET "${_dependency}")
            message(FATAL_ERROR
                "${TH_NAME}: missing transform dependency ${_dependency}")
        endif()
        get_property(_fetch_destination TARGET "${_dependency}"
            PROPERTY AROS_FETCH_DESTINATION)
        get_property(_fetch_stamp TARGET "${_dependency}"
            PROPERTY AROS_FETCH_COMPLETION_STAMP)
        if(_fetch_stamp)
            list(APPEND _dep_files "${_fetch_stamp}")
            if(_fetch_destination)
                cmake_path(ABSOLUTE_PATH _fetch_destination NORMALIZE
                    OUTPUT_VARIABLE _fetch_destination)
                cmake_path(IS_PREFIX _fetch_destination "${_input}" NORMALIZE
                    _input_below_fetch)
                if(_input_below_fetch)
                    set(_input_fetch_owner "${_dependency}")
                    set(_input_root "${_fetch_destination}")
                endif()
            endif()
        else()
            list(APPEND _dep_files "${_dependency}")
        endif()
    endforeach()
    if(_input_fetch_owner AND _generated_input)
        message(FATAL_ERROR
            "${TH_NAME}: generated transform input has both a header producer and fetch owner: ${_input}")
    elseif(_input_fetch_owner)
        # A source below a fetch destination does not exist in a clean build
        # tree. Naming it as a Ninja file prerequisite would fail graph
        # validation before the fetch stamp gets a chance to materialise it.
        # The content-locked completion stamp is the dependency contract.
    elseif(_generated_input)
        # Keep the file-level edge so Ninja orders a cold chain and repairs a
        # deleted intermediate output; the owner check above is not a substitute
        # for the generated-file dependency.
        list(APPEND _dep_files "${_input}")
    elseif(EXISTS "${_input}")
        list(APPEND _dep_files "${_input}")
    else()
        message(FATAL_ERROR
            "${TH_NAME}: transform input ${_input} does not exist and is not "
            "owned by a declared fetch dependency")
    endif()

    get_filename_component(_output_dir "${_output}" DIRECTORY)
    if(TH_COPY_ONLY)
        add_custom_command(
            OUTPUT "${_output}"
            COMMAND "${CMAKE_COMMAND}"
                "-DINPUT=${_input}" "-DOUTPUT=${_output}"
                "-DINPUT_ROOT=${_input_root}" "-DOUTPUT_ROOT=${_output_root}"
                "-DBINARY_ROOT=${_binary_root}"
                -P "${AROS_CMAKE_ENGINE_DIR}/CopyHeader.cmake"
            DEPENDS ${_dep_files}
            COMMENT "Copying generated header ${_output}"
            VERBATIM)
    elseif(TH_SUBSTITUTIONS)
        list(LENGTH TH_SUBSTITUTIONS _substitution_count)
        math(EXPR _substitution_remainder "${_substitution_count} % 2")
        if(_substitution_remainder OR _substitution_count LESS 2)
            message(FATAL_ERROR
                "${TH_NAME}: template substitutions must be token/replacement pairs")
        endif()
        add_custom_command(
            OUTPUT "${_output}"
            COMMAND "${CMAKE_COMMAND}" -E make_directory "${_output_dir}"
            COMMAND "${CMAKE_COMMAND}"
                "-DINPUT=${_input}"
                "-DOUTPUT=${_output}"
                "-DSUBSTITUTIONS=${TH_SUBSTITUTIONS}"
                -P "${AROS_CMAKE_ENGINE_DIR}/SubstituteHeader.cmake"
            DEPENDS ${_dep_files}
            COMMENT "Substituting generated header ${_output}"
            VERBATIM)
    elseif(TH_WHOLE_LINE_CONTAINING)
        # Newlines and semicolons belong to the replacement bytes, not to
        # Ninja command serialization. Keep them in a private generated input.
        set(_replacement_file "${_binary_root}/gen/header-rules/${_output_key}.txt")
        foreach(_probe IN ITEMS "${_binary_root}/gen"
                "${_binary_root}/gen/header-rules" "${_replacement_file}")
            if(IS_SYMLINK "${_probe}")
                message(FATAL_ERROR "${TH_NAME}: replacement input crosses a symlink: ${_probe}")
            endif()
        endforeach()
        if(EXISTS "${_replacement_file}")
            unset(_header_regular_test)
            find_program(_header_regular_test NAMES test PATHS /usr/bin /bin
                NO_DEFAULT_PATH NO_CACHE REQUIRED)
            execute_process(COMMAND "${_header_regular_test}" -f "${_replacement_file}"
                RESULT_VARIABLE _replacement_regular TIMEOUT 10)
            if(NOT "${_replacement_regular}" STREQUAL "0")
                message(FATAL_ERROR "${TH_NAME}: replacement input is not a regular file")
            endif()
        endif()
        string(LENGTH "${TH_REPLACEMENT}" _replacement_length)
        if(_replacement_length GREATER 1048576 OR "${TH_REPLACEMENT}" MATCHES "\\$<")
            message(FATAL_ERROR "${TH_NAME}: replacement input is oversized or contains a generator expression")
        endif()
        file(GENERATE OUTPUT "${_replacement_file}" CONTENT "${TH_REPLACEMENT}")
        add_custom_command(
            OUTPUT "${_output}"
            COMMAND "${CMAKE_COMMAND}"
                "-DINPUT=${_input}"
                "-DOUTPUT=${_output}"
                "-DTOKEN=${TH_MATCH}"
                "-DREPLACEMENT_FILE=${_replacement_file}"
                "-DINPUT_ROOT=${_input_root}"
                "-DOUTPUT_ROOT=${_output_root}"
                "-DBINARY_ROOT=${_binary_root}"
                -P "${AROS_CMAKE_ENGINE_DIR}/ReplaceHeaderLine.cmake"
            DEPENDS ${_dep_files} "${_replacement_file}"
            COMMENT "Replacing matching header lines ${_output}"
            VERBATIM)
    else()
        add_custom_command(
            OUTPUT "${_output}"
            COMMAND "${CMAKE_COMMAND}" -E make_directory "${_output_dir}"
            COMMAND "${CMAKE_COMMAND}"
                "-DINPUT=${_input}"
                "-DOUTPUT=${_output}"
                "-DMATCH_TEXT=${TH_MATCH}"
                "-DREPLACEMENT=${TH_REPLACEMENT}"
                -P "${AROS_CMAKE_ENGINE_DIR}/TransformHeader.cmake"
            DEPENDS ${_dep_files}
            COMMENT "Generating transformed header ${_output}"
            VERBATIM)
    endif()
    string(SUBSTRING "${_output_key}" 0 16 _output_suffix)
    set(_output_owner "${TH_NAME}--header-${_output_suffix}")
    if(TARGET "${_output_owner}")
        message(FATAL_ERROR
            "${TH_NAME}: duplicate transformed-header product target ${_output_owner}")
    endif()
    add_custom_target("${_output_owner}" DEPENDS "${_output}")
    add_dependencies("${TH_NAME}" "${_output_owner}")
    aros_record_origin(TARGET "${TH_NAME}" RECIPE_DIRECTORY "${TH_RECIPE_DIRECTORY}"
        FILES "${_output}" SOURCES "${_input}")

    foreach(_consumer IN LISTS TH_CONSUMERS)
        if(NOT TARGET "${_consumer}")
            message(FATAL_ERROR
                "${TH_NAME}: missing transformed-header consumer ${_consumer}")
        endif()
        if(NOT _consumer STREQUAL TH_NAME)
            add_dependencies("${_consumer}" "${TH_NAME}")
        endif()
    endforeach()
endfunction()

# aros_mark_preprocessed_asm(<sources...>)
#
# AROS assembly sources use preprocessor directives regardless of case, e.g.
# arch/x86_64-all/exec/execstubs.s opens with `#define PUSH ...`. CMake hands
# `.s` to the assembler without running the preprocessor, so those files must
# be compiled as `assembler-with-cpp` explicitly. `.S` already implies it.
function(aros_mark_preprocessed_asm)
    foreach(src ${ARGN})
        if(src MATCHES "\\.[sS]$")
            set_source_files_properties("${src}" PROPERTIES
                LANGUAGE ASM
                COMPILE_OPTIONS "-x;assembler-with-cpp"
            )
        endif()
    endforeach()
endfunction()

# aros_resolve_arch_sources(<out_sources> <out_dropped> <module_dir>
#                           SOURCES <names...> ARCH_SOURCES <tag|dir|files...>)
#
# Applies architecture-specific source overrides. For every declaration whose
# tag applies to this target, the named files are taken from the architecture
# directory and the same-named generic sources are dropped.
#
# This mirrors config/make.tmpl:1661, where the generic list is filtered against
# the architecture object names. Overriding by base name is what lets
# arch/x86_64-all/exec/stackswap.S replace rom/exec/stackswap.c, whose generic
# body is only an `#error`.
# aros_set_arch_source_options(<tag>|<dir>|<file>|<option> ...)
#
# Codegen options that belong to one architecture lane's own sources.
#
# Per file, not per target. `arch/i386-all/hidd/gfx` compiles rgbconv_sse.c with
# -msse2 and rgbconv_avx.c with -mavx2, and the baseline dispatcher beside them
# must stay baseline ISA -- its own comment says so, because it is the code that
# always runs and decides at runtime which implementation to install. Applying
# either flag to the whole target would defeat that. And once a lane is attached
# to another lane the tag no longer separates them, so the file has to.
function(aros_set_arch_source_options)
    set_property(GLOBAL PROPERTY AROS_ARCH_SOURCE_OPTIONS "${ARGN}")
endfunction()

# _aros_apply_arch_source_options(<tag> <dir> <name> <resolved-path>)
function(_aros_apply_arch_source_options tag dir name path)
    get_property(_entries GLOBAL PROPERTY AROS_ARCH_SOURCE_OPTIONS)
    set(_options "")
    foreach(_entry IN LISTS _entries)
        string(REPLACE "|" ";" _parts "${_entry}")
        list(LENGTH _parts _n)
        if(NOT _n EQUAL 4)
            continue()
        endif()
        list(GET _parts 0 _tag)
        list(GET _parts 1 _dir)
        list(GET _parts 2 _file)
        list(GET _parts 3 _option)
        if(_tag STREQUAL tag AND _dir STREQUAL dir AND _file STREQUAL name)
            if(_option MATCHES "^-iquote(.+)$")
                set(_quote "${CMAKE_MATCH_1}")
                get_source_file_property(_previous "${path}" AROS_ARCH_QUOTE_INCLUDE)
                if(_previous AND NOT _previous STREQUAL "NOTFOUND" AND
                   NOT _previous STREQUAL _quote)
                    message(FATAL_ERROR "Conflicting architecture quote paths for ${path}")
                endif()
                set_source_files_properties("${path}" PROPERTIES
                    AROS_ARCH_QUOTE_INCLUDE "${_quote}")
            else()
                list(APPEND _options "${_option}")
            endif()
        endif()
    endforeach()
    if(NOT _options)
        return()
    endif()
    list(REMOVE_DUPLICATES _options)
    get_source_file_property(_existing "${path}" COMPILE_OPTIONS)
    if(_existing AND NOT _existing STREQUAL "NOTFOUND")
        list(APPEND _options ${_existing})
        list(REMOVE_DUPLICATES _options)
    endif()
    set_source_files_properties("${path}" PROPERTIES
        COMPILE_OPTIONS "${_options}")
endfunction()

function(aros_resolve_arch_sources out_sources out_dropped module_dir)
    set(oneValueArgs OUT_ARCH OUT_OVERRIDES OUT_GAPS)
    set(multiValueArgs SOURCES ARCH_SOURCES)
    cmake_parse_arguments(AS "" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    set(OVERRIDE_NAMES "")
    set(ARCH_FILES "")
    set(CLAIMED_NAMES "")
    set(DECLARED_NAMES "")

    # Two architecture directories can declare the same file, and both tags can
    # apply: for raspi-aarch64, arch/aarch64-all/exec (arch=aarch64) and
    # arch/aarch64-native/exec (arch=raspi-aarch64) both provide cachecleare and
    # preparecontext. Taking both yields duplicate symbols at link time.
    #
    # Walk the tags most specific first -- that is the order
    # AROS_ARCH_INCLUDE_TAGS is built in -- and let the first declaration to
    # claim a base name keep it.
    foreach(want_tag IN LISTS AROS_ARCH_INCLUDE_TAGS)
        foreach(entry IN LISTS AS_ARCH_SOURCES)
            # "<tag>|<dir>|<f1>,<f2>,..."
            string(REPLACE "|" ";" parts "${entry}")
            list(LENGTH parts n)
            if(NOT n EQUAL 3)
                continue()
            endif()
            list(GET parts 0 tag)
            list(GET parts 1 dir)
            list(GET parts 2 names)

            if(NOT tag STREQUAL want_tag)
                continue()
            endif()

            set(abs_dir "${AROS_SOURCE_DIR}/${dir}")
            string(REPLACE "," ";" name_list "${names}")
            # Native KOBJ callers require a complete selected input set,
            # including declarations whose entire directory is absent.
            if(AS_OUT_GAPS)
                list(APPEND DECLARED_NAMES ${name_list})
            endif()
            if(NOT IS_DIRECTORY "${abs_dir}")
                continue()
            endif()

            foreach(nm IN LISTS name_list)
                list(APPEND DECLARED_NAMES "${nm}")
                if(nm IN_LIST CLAIMED_NAMES)
                    continue()
                endif()
                aros_resolve_sources(RESOLVED "${abs_dir}" ARCH_PROBE SOURCES "${nm}")
                # Claim, and override the generic source, only when this
                # directory really provides the file.
                #
                # config/make.tmpl:2919 filters the generic list against
                # $(basename $(notdir $(wildcard $(OBJDIR)/arch/*.o))), so a
                # name that produced no arch object overrides nothing. Claiming
                # on declaration instead dropped the file entirely whenever a
                # more specific declaration named it without holding it, and
                # two arch declarations of one target share that object
                # directory precisely so they can do that:
                # arch/x86_64-pc/kernel names kernel_bootmem, the file lives in
                # arch/all-native/kernel, and rom/kernel lost krnAllocBootMem.
                if(NOT RESOLVED)
                    continue()
                endif()
                foreach(_resolved_path IN LISTS RESOLVED)
                    _aros_apply_arch_source_options(
                        "${tag}" "${dir}" "${nm}" "${_resolved_path}")
                endforeach()
                list(APPEND CLAIMED_NAMES "${nm}")
                list(APPEND OVERRIDE_NAMES "${nm}")
                foreach(f IN LISTS RESOLVED)
                    list(APPEND ARCH_FILES "${f}")
                endforeach()
            endforeach()
        endforeach()
    endforeach()

    # config/make.tmpl collects the objects with $(wildcard .../arch/*.o), which
    # GNU Make sorts by name. The order decides which of two definitions wins.
    set(_keyed "")
    foreach(_file IN LISTS ARCH_FILES)
        get_filename_component(_name "${_file}" NAME_WE)
        list(APPEND _keyed "${_name}|${_file}")
    endforeach()
    list(SORT _keyed)
    list(TRANSFORM _keyed REPLACE "^[^|]*[|]" "")
    set(ARCH_FILES "${_keyed}")

    # A name every applicable declaration asked for and none could provide is
    # a real gap: neither an arch file nor, if the generic list has one, a
    # reason to keep believing the generic one is unwanted.
    set(_unprovided "")
    if(DECLARED_NAMES)
        list(REMOVE_DUPLICATES DECLARED_NAMES)
        foreach(nm IN LISTS DECLARED_NAMES)
            if(NOT nm IN_LIST CLAIMED_NAMES)
                # Only a concrete generic input in the selected module can
                # fill an absent override. Native KOBJ requires an arch object.
                if(NOT AS_OUT_GAPS)
                    set(_generic_provider "")
                    foreach(_input IN LISTS AS_SOURCES)
                        get_filename_component(_stem "${_input}" NAME_WE)
                        if(_stem STREQUAL nm AND EXISTS "${_input}" AND NOT IS_DIRECTORY "${_input}")
                            set(_generic_provider "${_input}")
                            break()
                        endif()
                    endforeach()
                    if(_generic_provider)
                        continue()
                    endif()
                endif()
                set_property(GLOBAL APPEND PROPERTY AROS_MISSING_SOURCES
                    "|${module_dir}|${nm}")
                list(APPEND _unprovided "${nm}")
                set_property(GLOBAL APPEND PROPERTY AROS_ARCH_OVERRIDE_GAPS
                    "${module_dir}: ${nm}")
            endif()
        endforeach()
    endif()

    if(AS_OUT_ARCH)
        set(${AS_OUT_ARCH} "${ARCH_FILES}" PARENT_SCOPE)
    endif()
    if(AS_OUT_GAPS)
        set(${AS_OUT_GAPS} "${_unprovided}" PARENT_SCOPE)
    endif()
    if(AS_OUT_OVERRIDES)
        set(${AS_OUT_OVERRIDES} "${OVERRIDE_NAMES}" PARENT_SCOPE)
    endif()
    if(NOT OVERRIDE_NAMES)
        set(${out_sources} "" PARENT_SCOPE)
        set(${out_dropped} "" PARENT_SCOPE)
        return()
    endif()
    list(REMOVE_DUPLICATES OVERRIDE_NAMES)

    set(KEPT "")
    set(DROPPED "")
    foreach(src IN LISTS AS_SOURCES)
        get_filename_component(base "${src}" NAME_WE)
        if(base IN_LIST OVERRIDE_NAMES)
            list(APPEND DROPPED "${base}")
        else()
            list(APPEND KEPT "${src}")
        endif()
    endforeach()

    # Architecture objects come first in the link, as in the reference build.
    set(${out_sources} "${ARCH_FILES};${KEPT}" PARENT_SCOPE)
    set(${out_dropped} "${DROPPED}" PARENT_SCOPE)
endfunction()

# Client archives preserve the source order in config/make.tmpl: generic
# linklibfiles not shadowed by an architecture object, then the architecture
# linklib objects, then genmodule's generated client stubs. The ordinary
# module-source resolver puts architecture sources first, so use its exact
# selected architecture set and replacement names while ordering this lane
# independently.
function(aros_resolve_arch_linklib_sources out_sources out_dropped module_dir)
    set(oneValueArgs)
    set(multiValueArgs SOURCES ARCH_SOURCES)
    cmake_parse_arguments(AL "" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    aros_resolve_arch_sources(_unused_sources _dropped "${module_dir}"
        OUT_ARCH _arch_sources
        OUT_OVERRIDES _override_names
        SOURCES ${AL_SOURCES}
        ARCH_SOURCES ${AL_ARCH_SOURCES})

    set(_kept_generic_sources "")
    foreach(_source IN LISTS AL_SOURCES)
        get_filename_component(_basename "${_source}" NAME_WE)
        if(NOT _basename IN_LIST _override_names)
            list(APPEND _kept_generic_sources "${_source}")
        endif()
    endforeach()
    set(${out_sources} "${_kept_generic_sources};${_arch_sources}" PARENT_SCOPE)
    set(${out_dropped} "${_dropped}" PARENT_SCOPE)
endfunction()

# aros_report_arch_override_gaps()
#
# Names an architecture declaration asked for that no applicable architecture
# directory holds. Each one is a source the reference build compiles and we do
# not, so it is written out rather than left implicit.
function(aros_report_arch_override_gaps)
    get_property(_gaps GLOBAL PROPERTY AROS_ARCH_OVERRIDE_GAPS)
    set(_report "${CMAKE_BINARY_DIR}/generated_targets.arch-override-gaps.txt")
    if(NOT _gaps)
        file(REMOVE "${_report}")
        return()
    endif()
    list(REMOVE_DUPLICATES _gaps)
    list(SORT _gaps)
    string(REPLACE ";" "\n" _body "${_gaps}")
    file(WRITE "${_report}" "${_body}\n")
    list(LENGTH _gaps _count)
    message(STATUS
        "⚠️  ${_count} architecture source override(s) name a file no applicable "
        "arch directory holds -> ${_report}")
endfunction()

# _aros_module_install_dir(<out-var> <default-dir> <requested-dir>)
#
# Resolves an optional moduledir= override.  build_module_core prefixes a
# relative moduledir with $(AROSDIR) (make.tmpl:2661), while values derived from
# variables such as $(AROS_DEVS) are already absolute.  Generated CMake uses the
# same contract through the public INSTALL_DIR argument on each module builder.
function(_aros_module_install_dir out_var default_dir requested_dir)
    if(requested_dir)
        if(IS_ABSOLUTE "${requested_dir}")
            set(_result "${requested_dir}")
        else()
            set(_result "${AROS_SYS_DIR}/${requested_dir}")
        endif()
    else()
        set(_result "${default_dir}")
    endif()
    cmake_path(NORMAL_PATH _result)
    set(${out_var} "${_result}" PARENT_SCOPE)
endfunction()

# _aros_module_output_name(<out-var> <base-name> <default-suffix>
#                          <requested-suffix>)
#
# MODSUFFIX in %build_module replaces the module type as the runtime suffix.
# A handler is the sole dash-separated form. An empty effective suffix is used
# by %build_module_simple's printer type, whose runtime file has no extension.
function(_aros_module_output_name out_var base_name default_suffix requested_suffix)
    if(requested_suffix)
        set(_suffix "${requested_suffix}")
    else()
        set(_suffix "${default_suffix}")
    endif()

    if(_suffix STREQUAL "handler")
        set(_result "${base_name}-handler")
    elseif(_suffix)
        set(_result "${base_name}.${_suffix}")
    else()
        set(_result "${base_name}")
    endif()
    set(${out_var} "${_result}" PARENT_SCOPE)
endfunction()

# _aros_generate_module_support(<prefix>
#     TARGET <module-name> MMAKE_ID <target-id> DIRECTORY <source-dir>
#     MODTYPE <type> [MODSUFFIX <suffix>] [ABI])
#
# Runs the reference tools/genmodule against the declaration's exact .conf and
# optional confoverride. All generation is declaration-private first. Public
# headers are then copied into the three
# include roots the CMake build and the system image expose.  Keeping the
# private root is essential for duplicate config stems: the global Rust scan is
# intentionally broad and currently lets rom/usb/classes/arosx/arosx.conf race
# rom/usb/classes/arosx/include/arosx.conf for the same SDK files.
# Every modtype tools/genmodule/config.c:249 accepts. Kept as a list so a
# misspelling still fails here rather than inside the generator.
set(AROS_GENMODULE_MODTYPES
    library class mcc mui mcp device resource gadget image datatype
    usbclass btclass hidd handler hook)

# aros_set_module_config(<mmake-id> <config-path>)
#
# The `.conf` a declaration names with `conffile=`. 81 of the 83 declarations
# that state one give a file whose stem is not modname -- con_handler.conf for
# modname=con, gauge.conf for modname=Gauge, VMM_Handler.conf for modname=VMM --
# and both lookups below used to derive `<modname>.conf` and find nothing. For
# con-handler that meant no genmodule scaffolding at all, so con_handler.c's
# `extern const char GM_UNIQUENAME(LibName)[]` stayed undefined and the ELF
# loader refused the whole boot over it.
#
# Kept in a global keyed by the declaration id rather than threaded through
# every module builder's argument list: the two places that need it both have
# the id, and eight builder signatures do not have to learn a field they only
# forward.
#
# The two directories receive the generated headers and the function
# description of a module that does not publish into the SDK.
function(aros_set_module_include_directory owner directory fd_directory)
    foreach(_directory IN ITEMS "${directory}" "${fd_directory}")
        cmake_path(IS_PREFIX CMAKE_BINARY_DIR "${_directory}" NORMALIZE _inside)
        if(NOT _inside OR "${_directory}" STREQUAL "${CMAKE_BINARY_DIR}" OR
           "${_directory}" STREQUAL "${AROS_GEN_DIR}")
            message(FATAL_ERROR "${owner} declares an unsafe module header directory")
        endif()
    endforeach()
    string(SHA256 _id "${owner}")
    set_property(GLOBAL PROPERTY "AROS_MODULE_INCLUDE_${_id}" "${directory}")
    set_property(GLOBAL PROPERTY "AROS_MODULE_FD_${_id}" "${fd_directory}")
endfunction()

# aros_publish_module_headers(<owner>)
#
# The source tree's `includes` target reaches the generated headers of this
# owner although its directory belongs to another architecture. MetaMake runs
# that recipe for every target, so the headers are public.
function(aros_publish_module_headers owner)
    string(SHA256 _id "${owner}")
    set_property(GLOBAL PROPERTY "AROS_MODULE_PUBLIC_HEADERS_${_id}" TRUE)
endfunction()

function(aros_set_module_config mmake config)
    string(MAKE_C_IDENTIFIER "${mmake}" _key)
    set_property(GLOBAL PROPERTY "AROS_MODULE_CONFIG_${_key}" "${config}")
endfunction()

# The source's full build_module/build_module_abi form produces public ABI
# inputs; build_module_library does not. No CPU or board policy lives here.
function(aros_set_module_abi mmake)
    string(MAKE_C_IDENTIFIER "${mmake}" _key)
    set_property(GLOBAL PROPERTY "AROS_MODULE_ABI_${_key}" TRUE)
endfunction()

# aros_set_module_config_override(<mmake-id> <override-path>)
#
# MetaMake's `confoverride=` is passed to the reference genmodule as `-o`.
# It may change the allocated library base type, so omitting it is unsafe.
function(aros_set_module_config_override mmake override)
    string(MAKE_C_IDENTIFIER "${mmake}" _key)
    set_property(GLOBAL PROPERTY "AROS_MODULE_CONFIG_OVERRIDE_${_key}" "${override}")
endfunction()

# _aros_module_config(<out-var> <mmake-id> <directory> <target>)
#
# The declaration's own config when it named one, and `<target>.conf` in the
# module directory otherwise, which is what a declaration without `conffile=`
# means.
function(_aros_module_config out_var mmake directory target)
    string(MAKE_C_IDENTIFIER "${mmake}" _key)
    get_property(_explicit GLOBAL PROPERTY "AROS_MODULE_CONFIG_${_key}")
    if(_explicit)
        set(${out_var} "${_explicit}" PARENT_SCOPE)
    else()
        set(${out_var} "${directory}/${target}.conf" PARENT_SCOPE)
    endif()
endfunction()

function(_aros_generate_module_support out_prefix)
    set(options ABI SOURCES_ONLY)
    set(oneValueArgs TARGET MMAKE_ID DIRECTORY MODTYPE MODSUFFIX)
    cmake_parse_arguments(GM "${options}" "${oneValueArgs}" "" ${ARGN})

    if(NOT GM_TARGET OR NOT GM_MMAKE_ID OR NOT GM_DIRECTORY OR NOT GM_MODTYPE)
        message(FATAL_ERROR
            "_aros_generate_module_support: TARGET, MMAKE_ID, DIRECTORY and MODTYPE are required")
    endif()
    if(NOT GM_MODTYPE IN_LIST AROS_GENMODULE_MODTYPES)
        message(FATAL_ERROR
            "${GM_MMAKE_ID}: '${GM_MODTYPE}' is not a genmodule module type")
    endif()
    if(GM_ABI AND GM_SOURCES_ONLY)
        message(FATAL_ERROR
            "${GM_MMAKE_ID}: ABI and SOURCES_ONLY are mutually exclusive")
    endif()
    if(NOT AROS_HOST_GENMODULE)
        message(FATAL_ERROR
            "${GM_MMAKE_ID}: legacy genmodule host tool was not registered")
    endif()

    cmake_path(ABSOLUTE_PATH GM_DIRECTORY NORMALIZE OUTPUT_VARIABLE _module_dir)
    _aros_module_config(_conf "${GM_MMAKE_ID}" "${_module_dir}" "${GM_TARGET}")
    if(NOT EXISTS "${_conf}")
        message(FATAL_ERROR "${GM_MMAKE_ID}: missing genmodule config ${_conf}")
    endif()
    file(REAL_PATH "${AROS_SOURCE_DIR}" _source_real)
    file(REAL_PATH "${_conf}" _config_real)
    set(_source_real_path "${_source_real}")
    cmake_path(IS_PREFIX _source_real_path "${_config_real}" NORMALIZE _config_inside)
    if(NOT _config_inside)
        message(FATAL_ERROR
            "${GM_MMAKE_ID}: genmodule config resolves outside the source tree: ${_config_real}")
    endif()
    file(RELATIVE_PATH _config_rel "${_source_real}" "${_config_real}")
    _aros_genmodule_header_validate_relative(
        "${_config_rel}" "${GM_MMAKE_ID} genmodule config" FALSE)
    string(MAKE_C_IDENTIFIER "${GM_MMAKE_ID}" _override_key)
    get_property(_override GLOBAL PROPERTY
        "AROS_MODULE_CONFIG_OVERRIDE_${_override_key}")
    if(_override AND NOT EXISTS "${_override}")
        message(FATAL_ERROR
            "${GM_MMAKE_ID}: missing genmodule config override ${_override}")
    endif()

    file(RELATIVE_PATH _module_rel "${AROS_SOURCE_DIR}" "${_module_dir}")
    if(_module_rel MATCHES "^\\.\\." OR IS_ABSOLUTE "${_module_rel}")
        string(SHA256 _module_rel "${_module_dir}")
    endif()
    string(MAKE_C_IDENTIFIER "${GM_MMAKE_ID}" _safe_id)
    set(_root "${CMAKE_BINARY_DIR}/genmodule/${_module_rel}/${_safe_id}")
    set(_gen_dir "${_root}/gen")
    set(_include_dir "${_root}/include")
    set(_stub_dir "${_root}/linklib")
    set(_fd_dir "${_root}/fd")

    set(_opts -c "${_config_rel}")
    if(_override)
        list(APPEND _opts -o "${_override}")
    endif()
    set(_config_inputs "${_conf}")
    if(_override)
        list(APPEND _config_inputs "${_override}")
    endif()
    if(GM_MODSUFFIX)
        list(APPEND _opts -s "${GM_MODSUFFIX}")
    endif()

    set(_manifest_override_args "")
    if(_override)
        list(APPEND _manifest_override_args CONFIG_OVERRIDE "${_override}")
    endif()
    aros_genmodule_writefiles_manifest(_manifest
        CONFIG "${_conf}"
        ${_manifest_override_args}
        MODULE "${GM_TARGET}"
        MODTYPE "${GM_MODTYPE}"
        GEN_DIR "${_gen_dir}"
        STUB_DIR "${_stub_dir}")

    set(_include_rel
        "clib/${_manifest_INCLUDE_NAME}_protos.h"
        "inline/${_manifest_INCLUDE_NAME}.h"
        "defines/${_manifest_INCLUDE_NAME}.h"
        "defines/${_manifest_INCLUDE_NAME}_LVO.h"
        "proto/${_manifest_INCLUDE_NAME}.h")
    set(_private_headers "")
    set(_published_headers "")
    set(_publish_commands "")
    set(_private_include_dirs
        "${_include_dir}/clib" "${_include_dir}/inline"
        "${_include_dir}/defines" "${_include_dir}/proto"
        "${_include_dir}/interface")
    # The SDK include root and Developer include root normally coincide. In
    # configurations which spell the same root differently, constructing the
    # custom-command outputs from the raw values declares duplicate Ninja
    # outputs. Normalize and deduplicate only this producer's publication
    # roots; each distinct root still receives the generated headers.
    set(_public_roots "")
    # Explicitly selected foreign modules still get their private headers.
    # Their ABI must never overwrite the selected platform's shared SDK. Only
    # aros_publish_module_headers makes such headers public, under a name no
    # module of the selected platform has.
    aros_arch_path_matches(_audit_arch_ok "${_module_dir}")
    string(SHA256 _include_key "${GM_MMAKE_ID}")
    get_property(_declared_root GLOBAL PROPERTY "AROS_MODULE_INCLUDE_${_include_key}")
    get_property(_foreign_public GLOBAL PROPERTY "AROS_MODULE_PUBLIC_HEADERS_${_include_key}")
    set(_shared_roots "")
    set(_interface_rel "")
    if(_declared_root)
        list(APPEND _public_roots "${_declared_root}")
        set(_shared_roots "${AROS_SDK_INCLUDE_DIR}" "${AROS_GENINC_DIR}"
            "${AROS_DEVELOPER_INCLUDE_DIR}")
        # The class headers of a module with its own tree belong there too.
        file(STRINGS "${_conf}" _interface_lines
            REGEX "^interfacename[ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]*$")
        foreach(_line IN LISTS _interface_lines)
            string(REGEX REPLACE "^interfacename[ \t]+([A-Za-z0-9_]+).*" "\\1"
                _interface "${_line}")
            list(APPEND _interface_rel "interface/${_interface}.h")
        endforeach()
        list(REMOVE_DUPLICATES _interface_rel)
        # genmodule writes them even where it writes no function headers.
        if(NOT _manifest_HAS_INCLUDES)
            set(_include_rel "")
        endif()
        list(APPEND _include_rel ${_interface_rel})
    elseif(_audit_arch_ok OR _foreign_public)
        foreach(_public_root
                "${AROS_SDK_INCLUDE_DIR}"
                "${AROS_GENINC_DIR}"
                "${AROS_DEVELOPER_INCLUDE_DIR}")
            cmake_path(ABSOLUTE_PATH _public_root
                BASE_DIRECTORY "${CMAKE_BINARY_DIR}" NORMALIZE
                OUTPUT_VARIABLE _normalized_public_root)
            list(FIND _public_roots "${_normalized_public_root}" _root_index)
            if(_root_index EQUAL -1)
                list(APPEND _public_roots "${_normalized_public_root}")
            endif()
        endforeach()
    endif()
    set(_publish_dirs "")
    foreach(_public_root IN LISTS _public_roots)
        list(APPEND _publish_dirs
            "${_public_root}/clib" "${_public_root}/inline"
            "${_public_root}/defines" "${_public_root}/proto"
            "${_public_root}/interface")
    endforeach()
    foreach(_rel IN LISTS _include_rel)
        set(_private "${_include_dir}/${_rel}")
        list(APPEND _private_headers "${_private}")
        foreach(_public_root IN LISTS _public_roots)
            set(_public "${_public_root}/${_rel}")
            if(_declared_root)
                _aros_genmodule_header_check_output("${_public}" "${CMAKE_BINARY_DIR}" "${GM_MMAKE_ID}")
            endif()
            list(APPEND _published_headers "${_public}")
            list(APPEND _publish_commands
                COMMAND "${CMAKE_COMMAND}" -E copy_if_different
                    "${_private}" "${_public}")
        endforeach()
    endforeach()

    # SOURCES_ONLY skips the public headers for two reasons. genmodule emits
    # them only under `options includes` (tools/genmodule/genmodule.c:39), so
    # declaring the five outputs for a module that states `noincludes` would
    # make Ninja fail on a rule that legitimately wrote nothing. And the SDK
    # header story is already owned by the Rust aros-genmodule's configure-time
    # scan; publishing 265 more modules into the same three roots would put
    # same-named headers into a race whose winner is parse order.
    set(_includes_target "")
    if((_manifest_HAS_INCLUDES OR _interface_rel) AND
       (NOT GM_SOURCES_ONLY OR (NOT _audit_arch_ok AND NOT _public_roots)))
        # BootstrapSDK's broad configure-time scan may just have written one of
        # these paths from a same-named, non-ABI config.  Remove only the outputs
        # this exact declaration owns; Ninja will now require the rule below and
        # cannot consume the transient wrong arosx headers.
        if(_published_headers)
            file(REMOVE ${_published_headers})
        endif()
        # The scan also writes the headers of a module with its own tree into
        # the shared SDK, where they would be found first. Another declaration
        # that really publishes the same name keeps its file.
        foreach(_shared_root IN LISTS _shared_roots)
            foreach(_rel IN LISTS _include_rel)
                set(_shared "${_shared_root}/${_rel}")
                cmake_path(ABSOLUTE_PATH _shared
                    BASE_DIRECTORY "${CMAKE_BINARY_DIR}" NORMALIZE)
                string(SHA256 _shared_key "${_shared}")
                get_property(_shared_owner GLOBAL PROPERTY
                    "AROS_GENMODULE_PUBLISHED_HEADER_${_shared_key}")
                if(NOT _shared_owner)
                    file(REMOVE "${_shared}")
                endif()
            endforeach()
        endforeach()
        add_custom_command(
            OUTPUT ${_private_headers} ${_published_headers}
            COMMAND "${CMAKE_COMMAND}" -E make_directory
                "${_include_dir}" ${_private_include_dirs} ${_publish_dirs}
            COMMAND "${AROS_HOST_GENMODULE}" ${_opts} -d "${_include_dir}"
                writeincludes "${GM_TARGET}" "${GM_MODTYPE}"
            ${_publish_commands}
            WORKING_DIRECTORY "${_source_real}"
            DEPENDS "${AROS_HOST_GENMODULE}" ${_config_inputs}
            COMMENT "Generating exact ${GM_TARGET}.${GM_MODTYPE} ABI headers"
            VERBATIM)
        set(_includes_target "${GM_MMAKE_ID}-includes-generated")
        add_custom_target("${_includes_target}" DEPENDS ${_private_headers} ${_published_headers})
        if(NOT _public_roots)
            foreach(_rel IN LISTS _include_rel)
                _aros_private_header("${_rel}" "${_includes_target}" "${_include_dir}")
            endforeach()
            if(GM_SOURCES_ONLY)
                set(_includes_target "")
            endif()
        endif()
        # The bootstrap copies were removed above, so these exist only once
        # the build ran. Record the owner of each for configure-time consumers
        # that need to name a header before it is written (AHI).
        foreach(_published IN LISTS _published_headers)
            cmake_path(NORMAL_PATH _published OUTPUT_VARIABLE _published_path)
            string(SHA256 _published_key "${_published_path}")
            set_property(GLOBAL PROPERTY
                "AROS_GENMODULE_PUBLISHED_HEADER_${_published_key}" "${_includes_target}")
        endforeach()
    else()
        set(_published_headers "")
        if(NOT GM_SOURCES_ONLY)
            # MetaMake still exposes its includes phony for noincludes
            # modules. libdefs remain a real ABI product; the reference
            # genmodule entry point suppresses headers/FD for noincludes.
            set(_includes_target "${GM_MMAKE_ID}-includes-generated")
            add_custom_target("${_includes_target}")
        endif()
    endif()

    get_property(_version GLOBAL PROPERTY "AROS_MODULE_VERSION_${GM_MMAKE_ID}")
    set(_version_args "")
    if(NOT "${_version}" STREQUAL "")
        list(APPEND _version_args -v "${_version}")
    endif()
    set(_libdefs "${_gen_dir}/${GM_TARGET}_libdefs.h")
    add_custom_command(
        OUTPUT "${_libdefs}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${_gen_dir}"
        COMMAND "${AROS_HOST_GENMODULE}" ${_opts} -d "${_gen_dir}"
            ${_version_args} writelibdefs "${GM_TARGET}" "${GM_MODTYPE}"
        WORKING_DIRECTORY "${_source_real}"
        DEPENDS "${AROS_HOST_GENMODULE}" ${_config_inputs}
        COMMENT "Generating exact ${GM_TARGET}.${GM_MODTYPE} libdefs"
        VERBATIM)
    set(_libdefs_target "${GM_MMAKE_ID}-libdefs-generated")
    add_custom_target("${_libdefs_target}" DEPENDS "${_libdefs}")
    if(_includes_target)
        # The full Make macro's includes endpoint also requires libdefs,
        # including modules whose config explicitly states noincludes.
        add_dependencies("${_includes_target}" "${_libdefs_target}")
    endif()
    # Only an existing Rust header with the same module name can shadow this
    # declaration's exact reference header. Most explicit conffile users have
    # no such broad output and therefore resolve directly to the reference.
    # Check both the declaration directory and the config directory: MetaMake
    # permits those to differ, and the broad scanner owns the latter.
    if(_audit_arch_ok)
        get_filename_component(_conf_dir "${_conf}" DIRECTORY)
        file(RELATIVE_PATH _conf_rel "${AROS_SOURCE_DIR}" "${_conf_dir}")
        set(_rust_candidates
            "${AROS_GEN_DIR}/${_module_rel}/${GM_TARGET}_libdefs.h"
            "${AROS_GEN_DIR}/${_conf_rel}/${GM_TARGET}_libdefs.h")
        list(REMOVE_DUPLICATES _rust_candidates)
        set(_candidate_index 0)
        foreach(_rust_libdefs IN LISTS _rust_candidates)
            if(EXISTS "${_rust_libdefs}" AND NOT IS_DIRECTORY "${_rust_libdefs}")
                math(EXPR _candidate_index "${_candidate_index} + 1")
                aros_register_libdefs_audit(
                    "${GM_MMAKE_ID}#${_candidate_index}"
                    "${_rust_libdefs}" "${_libdefs}")
            endif()
        endforeach()
    endif()

    set(_start "${_gen_dir}/${GM_TARGET}_start.c")
    set(_end "${_gen_dir}/${GM_TARGET}_end.c")
    set(_entrypoints "${_gen_dir}/${GM_TARGET}${GM_MODTYPE}.entrypoints")
    set(_normal_linklib_sources
        ${_manifest_NORMAL_STUBS}
        ${_manifest_NORMAL_AUTOINIT}
        ${_manifest_NORMAL_GETLIBBASE})
    set(_rel_linklib_sources
        ${_manifest_REL_STUBS}
        ${_manifest_REL_AUTOINIT}
        ${_manifest_REL_GETLIBBASE})
    set(_stub_sources ${_normal_linklib_sources})
    set_source_files_properties(${_manifest_ALL_OUTPUTS} PROPERTIES GENERATED TRUE)

    add_custom_command(
        OUTPUT ${_manifest_ALL_OUTPUTS}
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${_gen_dir}" "${_stub_dir}"
        COMMAND "${AROS_HOST_GENMODULE}" ${_opts}
            -d "${_gen_dir}" -l "${_stub_dir}"
            writefiles "${GM_TARGET}" "${GM_MODTYPE}"
        WORKING_DIRECTORY "${_source_real}"
        DEPENDS "${AROS_HOST_GENMODULE}" ${_config_inputs} "${_libdefs}"
        COMMENT "Generating ${GM_TARGET}.${GM_MODTYPE} module support sources"
        VERBATIM)

    # The MetaMake graph names <mmake>-genmodfiles directly.  Bind that public
    # identity to the real writefiles outputs here; the transpiler's later
    # guarded meta-target declaration then reuses it and may add genmakefile
    # ordering without turning the generation step back into an empty phony.
    set(_genmodfiles_target "${GM_MMAKE_ID}-genmodfiles-generated")
    add_custom_target("${_genmodfiles_target}"
        DEPENDS ${_manifest_ALL_OUTPUTS})
    _aros_genmodule_alias("${GM_MMAKE_ID}-genmodfiles"
        "${_genmodfiles_target}")

    set(_fd "")
    set(_fd_target "")
    # genmodule.c's WRITEFD entry calls writefd only with includes and a
    # non-empty function list. Use the complete base+override manifest instead
    # of rescanning the base config, which misses override-supplied functions.
    if(GM_ABI AND _manifest_HAS_FUNCTIONS AND _manifest_HAS_INCLUDES)
        set(_private_fd "${_fd_dir}/${_manifest_INCLUDE_NAME}_lib.fd")
        get_property(_public_fd_dir GLOBAL PROPERTY "AROS_MODULE_FD_${_include_key}")
        if(NOT _public_fd_dir)
            set(_public_fd_dir "${AROS_DEVELOPER_FD_DIR}")
        endif()
        set(_fd "${_public_fd_dir}/${_manifest_INCLUDE_NAME}_lib.fd")
        file(REMOVE "${_fd}")
        add_custom_command(
            OUTPUT "${_private_fd}" "${_fd}"
            COMMAND "${CMAKE_COMMAND}" -E make_directory
                "${_fd_dir}" "${_public_fd_dir}"
            COMMAND "${AROS_HOST_GENMODULE}" ${_opts} -d "${_fd_dir}"
                writefd "${GM_TARGET}" "${GM_MODTYPE}"
            COMMAND "${CMAKE_COMMAND}" -E copy_if_different
                "${_private_fd}" "${_fd}"
            WORKING_DIRECTORY "${_source_real}"
            DEPENDS "${AROS_HOST_GENMODULE}" ${_config_inputs}
            COMMENT "Generating ${GM_TARGET}.${GM_MODTYPE} FD"
            VERBATIM)
        set(_fd_target "${GM_MMAKE_ID}-fd-generated")
        add_custom_target("${_fd_target}" DEPENDS "${_fd}")
    endif()

    aros_record_origin(TARGET "${GM_MMAKE_ID}" RECIPE_DIRECTORY "${GM_DIRECTORY}"
        FILES ${_published_headers} ${_fd} SOURCES "${_conf}")

    set(${out_prefix}_ROOT "${_root}" PARENT_SCOPE)
    set(${out_prefix}_GEN_DIR "${_gen_dir}" PARENT_SCOPE)
    set(${out_prefix}_INCLUDE_DIR "${_include_dir}" PARENT_SCOPE)
    set(${out_prefix}_HEADERS "${_published_headers}" PARENT_SCOPE)
    set(${out_prefix}_INCLUDES_TARGET "${_includes_target}" PARENT_SCOPE)
    set(${out_prefix}_LIBDEFS "${_libdefs}" PARENT_SCOPE)
    set(${out_prefix}_START "${_start}" PARENT_SCOPE)
    set(${out_prefix}_END "${_end}" PARENT_SCOPE)
    # These are exact products of the declaration-owned genmodule invocation,
    # not paths inferred from a runtime name or a board-specific convention.
    set_property(GLOBAL PROPERTY "AROS_MODULE_START_${GM_MMAKE_ID}" "${_start}")
    set_property(GLOBAL PROPERTY "AROS_MODULE_END_${GM_MMAKE_ID}" "${_end}")
    set(${out_prefix}_ENTRYPOINTS "${_entrypoints}" PARENT_SCOPE)
    set(${out_prefix}_STUB_SOURCES "${_stub_sources}" PARENT_SCOPE)
    set(${out_prefix}_NORMAL_LINKLIB_SOURCES
        "${_normal_linklib_sources}" PARENT_SCOPE)
    set(${out_prefix}_REL_LINKLIB_SOURCES
        "${_rel_linklib_sources}" PARENT_SCOPE)
    set(${out_prefix}_HAS_REL_LINKLIB
        "${_manifest_HAS_REL_LINKLIB}" PARENT_SCOPE)
    set(${out_prefix}_RELLIBS "${_manifest_RELLIBS}" PARENT_SCOPE)
    set(${out_prefix}_RUNTIME_DEFINES
        "${_manifest_RUNTIME_DEFINES}" PARENT_SCOPE)
    set(${out_prefix}_LINKLIB_DEFINES
        "${_manifest_LINKLIB_DEFINES}" PARENT_SCOPE)
    set(${out_prefix}_GENMODFILES_TARGET "${_genmodfiles_target}" PARENT_SCOPE)
    set(${out_prefix}_FD "${_fd}" PARENT_SCOPE)
    set(${out_prefix}_FD_TARGET "${_fd_target}" PARENT_SCOPE)
endfunction()

# aros_mirror_module_objects(<module> <sources>)
#
# A second compilation of the module's own sources, as an object library, so a
# kickstart member can be linked twice: once as the loadable module and once as
# the kickstart object, which uses a different library set entirely
# (cmake/KickstartObjects.cmake).
#
# The compile state is copied from the finished module target rather than
# reconstructed, so the two compilations cannot drift. It does mean the member's
# sources are compiled twice; three modules are members of the pc-x86_64
# kickstart, and the alternative is restructuring every module builder around an
# object library.
function(aros_mirror_module_objects module)
    set(_objects "${module}-objs")
    if(TARGET "${_objects}" OR NOT TARGET "${module}")
        return()
    endif()
    get_target_property(_sources "${module}" SOURCES)
    if(NOT _sources)
        return()
    endif()
    # $<TARGET_OBJECTS:> yields only what the library compiles, so a source
    # that is already an object -- the wrapped SMP trampoline is one -- has to
    # be carried separately or it silently leaves the kickstart object without
    # _binary_smpbootstrap_start.
    set(_compiled "")
    set(_external "")
    foreach(_source IN LISTS _sources)
        get_source_file_property(_is_object "${_source}" EXTERNAL_OBJECT)
        if(_is_object)
            list(APPEND _external "${_source}")
        else()
            list(APPEND _compiled "${_source}")
        endif()
    endforeach()
    if(NOT _compiled)
        return()
    endif()
    set_property(GLOBAL PROPERTY
        "AROS_KICKSTART_EXTOBJS_${module}" "${_external}")
    add_library("${_objects}" OBJECT ${_compiled})
    set_target_properties("${_objects}" PROPERTIES LINKER_LANGUAGE C)
    foreach(_property INCLUDE_DIRECTORIES COMPILE_DEFINITIONS COMPILE_OPTIONS)
        get_target_property(_value "${module}" ${_property})
        if(_value AND NOT _value STREQUAL "_value-NOTFOUND")
            set_property(TARGET "${_objects}" PROPERTY ${_property} "${_value}")
        endif()
    endforeach()
    # The generated sources have to exist before this compiles too.
    get_target_property(_deps "${module}" MANUALLY_ADDED_DEPENDENCIES)
    if(_deps AND NOT _deps STREQUAL "_deps-NOTFOUND")
        add_dependencies("${_objects}" ${_deps})
    endif()
    set_property(GLOBAL PROPERTY "AROS_KICKSTART_OBJECTS_${module}" "${_objects}")
endfunction()

# aros_apply_32bit_isa(<target>)
#
# Compiles a declaration for the 32-bit companion CPU.
#
# The reference states this as `ISA_FLAGS := $(ISA_32_FLAGS)` and gets the value
# from Autoconf (configure.in:1463, `--target=i386-unknown-aros` for llvm).
# There is no Autoconf here, so this substitutes the 32-bit form of the triple
# this build already chooses per CPU at cmake/AROS.cmake:301 -- the same
# substitution, one CPU down. Without it gen/lib32 holds 64-bit objects and the
# 32-bit PC bootstrap cannot link against them.
function(aros_apply_32bit_isa target)
    if(NOT TARGET "${target}" OR NOT AROS_TARGET_CPU32)
        return()
    endif()
    if(NOT AROS_TARGET_CPU STREQUAL "x86_64" OR NOT AROS_TARGET_CPU32 STREQUAL "i386")
        message(FATAL_ERROR
            "${target}: unsupported 32-bit companion ${AROS_TARGET_CPU32} "
            "for ${AROS_TARGET_CPU}")
    endif()
    if(NOT AROS_TOOLCHAIN STREQUAL "gnu")
        # The locked x86_64 release contract validates that the same prefix also
        # contains libclang_rt.builtins-i386.a, so a release toolchain is
        # explicitly dual-target here rather than single-triple.
        set(_companion_triple "i386-unknown-aros")
        if(AROS_CROSS_TOOLCHAIN_ROOT AND
           NOT AROS_CROSS_TOOLCHAIN_COMPANION_TRIPLE STREQUAL _companion_triple)
            message(FATAL_ERROR
                "${target}: locked toolchain does not declare the required "
                "companion triple ${_companion_triple}")
        endif()
    endif()
    aros_target_32bit_isa_flags(_isa_32)
    target_compile_options("${target}" PRIVATE ${_isa_32})
    set_property(TARGET "${target}" PROPERTY AROS_VARIANT_32BIT TRUE)
    set_property(GLOBAL APPEND PROPERTY AROS_32BIT_TARGETS "${target}")
endfunction()

# aros_module_is_kickstart_member(<out-var> <arch-list>)
#
# Whether the module belongs to a kickstart of the configured architecture. The
# transpiler marks the member with every kickstart architecture that claims it,
# because a module can be in another architecture's kickstart and must not grow
# a second artefact here for that one.
function(aros_module_is_kickstart_member out_var)
    set(${out_var} FALSE PARENT_SCOPE)
    foreach(_arch IN LISTS ARGN)
        aros_package_arch_matches(_matches "${_arch}")
        if(_matches)
            set(${out_var} TRUE PARENT_SCOPE)
            return()
        endif()
    endforeach()
endfunction()

# aros_module_scaffolding(<out-sources> <prefix> MODTYPE <t> TARGET <name>
#                         MMAKE_ID <id> DIRECTORY <dir> [MODSUFFIX <s>])
#
# The generated `<mod>_start.c` and `<mod>_end.c` a module needs to be a module
# at all: the start file carries the romtag and the init entry
# (tools/genmodule/writestart.c) and the end file the marker the romtag scanner
# leaps to (tools/genmodule/writeend.c:44). Only aros_add_library asked for
# them, so 265 declarations with a genmodule config -- every resource, device,
# hidd, gadget, datatype, mcc and custom module target -- were built without an
# entry point. rom/kernel is the visible case: kernel_init.c references its own
# kernel_End and kernel_FuncTable, and nothing generated them.
#
# Returns an empty source list when the declaration has no config -- the one it
# names with `conffile=`, or `<name>.conf` when it names none. That is not a
# defect; a hand-written module has nothing for genmodule to read. The caller
# does not have to check.
#
# Sets <prefix>_GEN_DIR, <prefix>_INCLUDE_DIR, <prefix>_GENMODFILES_TARGET and
# <prefix>_RUNTIME_DEFINES for aros_attach_module_scaffolding.
function(aros_module_scaffolding out_sources out_prefix)
    set(oneValueArgs MODTYPE TARGET MMAKE_ID DIRECTORY MODSUFFIX)
    cmake_parse_arguments(MS "" "${oneValueArgs}" "" ${ARGN})

    set(${out_sources} "" PARENT_SCOPE)
    set(${out_prefix}_GEN_DIR "" PARENT_SCOPE)
    set(${out_prefix}_INCLUDE_DIR "" PARENT_SCOPE)
    set(${out_prefix}_GENMODFILES_TARGET "" PARENT_SCOPE)
    set(${out_prefix}_RUNTIME_DEFINES "" PARENT_SCOPE)
    if(NOT MS_TARGET OR NOT MS_MMAKE_ID OR NOT MS_DIRECTORY OR NOT MS_MODTYPE)
        return()
    endif()
    _aros_module_config(_ms_conf "${MS_MMAKE_ID}" "${MS_DIRECTORY}" "${MS_TARGET}")
    if(NOT EXISTS "${_ms_conf}")
        return()
    endif()
    # A declaration that already owns the full generation must not get a second
    # one under the same private root.
    if(TARGET "${MS_MMAKE_ID}-genmodfiles-generated")
        return()
    endif()

    string(MAKE_C_IDENTIFIER "${MS_MMAKE_ID}" _abi_key)
    get_property(_source_abi GLOBAL PROPERTY "AROS_MODULE_ABI_${_abi_key}")
    # MetaMake never reads another architecture's mmakefiles, so Make never
    # generates such a module's headers. Owning them here would put every
    # foreign HIDD and resource behind the public-includes barrier that each
    # compile waits for, and remove the bootstrap copies of same-named
    # headers of the selected architecture.
    # A module whose headers the source publishes for every target is the
    # exception.
    if(_source_abi)
        string(SHA256 _publish_id "${MS_MMAKE_ID}")
        get_property(_publishes GLOBAL PROPERTY
            "AROS_MODULE_PUBLIC_HEADERS_${_publish_id}")
        if(NOT _publishes)
            aros_arch_path_matches(_source_abi "${MS_DIRECTORY}")
        endif()
    endif()
    if(_source_abi)
        set(_generation_mode ABI)
    else()
        set(_generation_mode SOURCES_ONLY)
    endif()
    _aros_generate_module_support(_ms ${_generation_mode}
        TARGET "${MS_TARGET}"
        MMAKE_ID "${MS_MMAKE_ID}"
        DIRECTORY "${MS_DIRECTORY}"
        MODTYPE "${MS_MODTYPE}"
        MODSUFFIX "${MS_MODSUFFIX}")

    if(_source_abi)
        _aros_genmodule_alias("${MS_MMAKE_ID}-includes" "${_ms_INCLUDES_TARGET}")
        if(_ms_FD_TARGET)
            _aros_genmodule_alias("${MS_MMAKE_ID}-fd" "${_ms_FD_TARGET}")
            add_dependencies("${_ms_INCLUDES_TARGET}" "${_ms_FD_TARGET}")
        endif()
        _aros_register_genmodule_public_includes("${_ms_INCLUDES_TARGET}")
    endif()

    set(${out_sources} "${_ms_START}" "${_ms_END}" PARENT_SCOPE)
    set(${out_prefix}_GEN_DIR "${_ms_GEN_DIR}" PARENT_SCOPE)
    set(${out_prefix}_INCLUDE_DIR "${_ms_INCLUDE_DIR}" PARENT_SCOPE)
    set(${out_prefix}_GENMODFILES_TARGET
        "${_ms_GENMODFILES_TARGET}" PARENT_SCOPE)
    set(${out_prefix}_RUNTIME_DEFINES
        "${_ms_RUNTIME_DEFINES}" PARENT_SCOPE)
endfunction()

# aros_place_module_scaffolding(<sources-var> <scaffold-list>)
#
# Order matters, and only in one direction: the generated start file has to come
# first and the end file last.
#
# config/make.tmpl:2681 puts `$(addsuffix .o,$(_STARTFILES))` at the head of a
# module's object list, and :2712 passes the end object separately so the link
# rule can put it at the tail. Both are load-bearing:
#
#   bootstrap/elfloader.c:676  takes the first executable section of the
#                              loaded image as the entry point, so the start
#                              file's code must be the first code there
#   tools/genmodule/writeend.c:44
#                              the End marker must be the last thing in the
#                              module, because the romtag's rt_EndSkip points
#                              at it
#
# Appending both put kernel_init's text first in the kickstart, so the bootstrap
# jumped into the middle of it. The trace ran off into zeroed memory and stopped
# on a stray 0x2f:
#
#   v=06 IP=0008:000000000031052f
function(aros_place_module_scaffolding sources_var scaffold)
    list(LENGTH scaffold _count)
    if(_count EQUAL 0)
        return()
    endif()
    if(NOT _count EQUAL 2)
        message(FATAL_ERROR
            "aros_place_module_scaffolding: expected a start and an end file, got: ${scaffold}")
    endif()
    list(GET scaffold 0 _start)
    list(GET scaffold 1 _end)
    set(_sources "${_start}" ${${sources_var}} "${_end}")
    set(${sources_var} "${_sources}" PARENT_SCOPE)
endfunction()

# aros_attach_module_scaffolding(<target> <prefix> <directory> <module>)
#
# Puts the private generated tree ahead of every other include path, so the
# generated start file finds its own `<mod>_libdefs.h`, and orders the target
# after the generation step.
function(aros_attach_module_scaffolding target prefix directory module)
    if(NOT TARGET "${target}" OR NOT ${prefix}_GEN_DIR)
        return()
    endif()
    target_include_directories("${target}" BEFORE PRIVATE
        "${${prefix}_INCLUDE_DIR}" "${${prefix}_GEN_DIR}")
    _aros_add_genmodule_quote_dirs("${target}"
        "${${prefix}_INCLUDE_DIR}" "${${prefix}_GEN_DIR}")
    if(${prefix}_RUNTIME_DEFINES)
        target_compile_definitions("${target}" PRIVATE
            ${${prefix}_RUNTIME_DEFINES})
    endif()
    _aros_add_genmodule_config_header_dependencies(
        "${target}" "${directory}/${module}.conf")
    if(${prefix}_GENMODFILES_TARGET AND TARGET "${${prefix}_GENMODFILES_TARGET}")
        add_dependencies("${target}" "${${prefix}_GENMODFILES_TARGET}")
    endif()
endfunction()

# Select the linker language for a runtime module or program.  Upstream's
# C++ compile rule claims the linker whenever `cxxfiles=` is non-empty;
# `alwayscxxlink=yes` is the additional force for C/ASM-only wrappers such as
# Mesa's HIDDs.  The release C++ partial-link rule supplies libc++, libc++abi
# and libunwind, so forcing a C++ source through the naked C linker loses part
# of the target ABI contract.
function(_aros_set_module_linker_language target always_cxx_link)
    set(multiValueArgs CXX_SOURCES)
    cmake_parse_arguments(ML "" "" "${multiValueArgs}" ${ARGN})
    if(always_cxx_link OR ML_CXX_SOURCES)
        set_target_properties("${target}" PROPERTIES LINKER_LANGUAGE CXX)
        if(AROS_CROSS_TOOLCHAIN_ROOT)
            if(NOT AROS_CXX_STARTUP_TARGET OR
               NOT TARGET "${AROS_CXX_STARTUP_TARGET}")
                message(FATAL_ERROR
                    "${target}: locked C++ link has no cxx-startup producer target")
            endif()
            add_dependencies("${target}" "${AROS_CXX_STARTUP_TARGET}")
        endif()
    else()
        set_target_properties("${target}" PROPERTIES LINKER_LANGUAGE C)
    endif()
endfunction()

# aros_add_module_abi(TARGET <name> MMAKE_ID <id> DIRECTORY <dir>
#                     MODTYPE <type> [MODSUFFIX <suffix>] ...)
#
# %build_module_abi has no runtime module.  Its concrete product is the static
# client link library, accompanied by public headers and an FD.  Keep the main
# mmake identity as its aggregate: graph-wide dependencies such as
# core-linklibs belong there, while linklibs-<name> must reach the archive
# without inheriting that main-target closure.
function(aros_add_module_abi)
    set(oneValueArgs TARGET MMAKE_ID DIRECTORY MODTYPE MODSUFFIX)
    set(multiValueArgs LIBS USELIBS INCLUDES ARCH_INCLUDES
        DEFINES UNDEFINES COMPILE_OPTIONS
        ARCH_DEFINES ARCH_COMPILE_OPTIONS)
    cmake_parse_arguments(ARG "" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if(NOT ARG_TARGET OR NOT ARG_MMAKE_ID OR NOT ARG_DIRECTORY OR NOT ARG_MODTYPE)
        message(FATAL_ERROR
            "aros_add_module_abi: TARGET, MMAKE_ID, DIRECTORY and MODTYPE are required")
    endif()
    if(TARGET "${ARG_MMAKE_ID}")
        message(FATAL_ERROR "aros_add_module_abi: duplicate target ${ARG_MMAKE_ID}")
    endif()

    _aros_generate_module_support(_gm ABI
        TARGET "${ARG_TARGET}"
        MMAKE_ID "${ARG_MMAKE_ID}"
        DIRECTORY "${ARG_DIRECTORY}"
        MODTYPE "${ARG_MODTYPE}"
        MODSUFFIX "${ARG_MODSUFFIX}")

    if(_gm_FD_TARGET)
        _aros_bind_genmodule_abi_targets("${ARG_MMAKE_ID}"
            "${_gm_INCLUDES_TARGET}" "${_gm_FD_TARGET}")
    else()
        # A config without functions yields headers but no FD.
        # Publish only the real includes endpoint then.
        _aros_genmodule_alias("${ARG_MMAKE_ID}-includes"
            "${_gm_INCLUDES_TARGET}")
    endif()

    add_library("${ARG_MMAKE_ID}-linklib" STATIC EXCLUDE_FROM_ALL
        ${_gm_STUB_SOURCES})
    set_target_properties("${ARG_MMAKE_ID}-linklib" PROPERTIES
        OUTPUT_NAME "${ARG_TARGET}"
        ARCHIVE_OUTPUT_DIRECTORY "${AROS_DEVELOPER_LIB_DIR}"
        LINKER_LANGUAGE C)
    target_include_directories("${ARG_MMAKE_ID}-linklib" BEFORE PRIVATE
        "${_gm_INCLUDE_DIR}" "${_gm_GEN_DIR}"
        ${AROS_CLIENT_HEADER_PATHS})
    _aros_add_genmodule_quote_dirs("${ARG_MMAKE_ID}-linklib"
        "${_gm_INCLUDE_DIR}" "${_gm_GEN_DIR}")
    add_dependencies("${ARG_MMAKE_ID}-linklib" "${_gm_INCLUDES_TARGET}")
    if(_gm_FD_TARGET)
        add_dependencies("${ARG_MMAKE_ID}-linklib" "${_gm_FD_TARGET}")
    endif()
    _aros_add_genmodule_config_header_dependencies(
        "${ARG_MMAKE_ID}-linklib"
        "${ARG_DIRECTORY}/${ARG_TARGET}.conf")
    aros_gate_arch("${ARG_MMAKE_ID}-linklib" "${ARG_DIRECTORY}")
    aros_apply_includes("${ARG_MMAKE_ID}-linklib"
        MODULE_DIR "${ARG_DIRECTORY}"
        INCLUDES ${ARG_INCLUDES}
        ARCH_INCLUDES ${ARG_ARCH_INCLUDES})
    aros_apply_flags("${ARG_MMAKE_ID}-linklib"
        DEFINES ${ARG_DEFINES}
        UNDEFINES ${ARG_UNDEFINES}
        COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
        ARCH_DEFINES ${ARG_ARCH_DEFINES}
        ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS})

    add_custom_target("${ARG_MMAKE_ID}")
    add_dependencies("${ARG_MMAKE_ID}"
        "${ARG_MMAKE_ID}-includes"
        "${ARG_MMAKE_ID}-linklib")
    if(_gm_FD_TARGET)
        add_dependencies("${ARG_MMAKE_ID}" "${ARG_MMAKE_ID}-fd")
    endif()
    _aros_genmodule_alias("includes-${ARG_TARGET}" "${ARG_MMAKE_ID}-includes")
    _aros_genmodule_alias("includes-${ARG_TARGET}_rel" "${ARG_MMAKE_ID}-includes")
    _aros_genmodule_alias("linklibs-${ARG_TARGET}" "${ARG_MMAKE_ID}-linklib")
    _aros_genmodule_alias("linklibs-${ARG_TARGET}_rel" "${ARG_MMAKE_ID}-linklib")
    _aros_genmodule_alias(includes-all "${ARG_MMAKE_ID}-includes")
    _aros_register_genmodule_public_includes("${_gm_INCLUDES_TARGET}")
endfunction()

# aros_add_module_headers(TARGET <name> MMAKE_ID <id> DIRECTORY <dir>
#                        MODTYPE <type> [MODSUFFIX <suffix>])
#
# A source declaration can own real genmodule ABI outputs without owning a
# runtime module or client archive. Keep this builder deliberately narrower
# than aros_add_module_abi: it binds only the generated includes/FD endpoints
# and their public include aliases. In particular, this must not create the
# MMAKE_ID aggregate, an owner-linklib target, or any linklibs-* alias.
function(aros_add_module_headers)
    set(options ALLOW_NO_PUBLIC_HEADERS)
    set(oneValueArgs TARGET MMAKE_ID DIRECTORY MODTYPE MODSUFFIX)
    # Preserve semicolons in quoted arguments so unknown/runtime inputs cannot
    # be hidden by the parser's normal list expansion.
    cmake_parse_arguments(PARSE_ARGV 0 ARG "${options}" "${oneValueArgs}" "")

    if(ARG_UNPARSED_ARGUMENTS)
        message(FATAL_ERROR
            "aros_add_module_headers: unknown or unsupported arguments: "
            "${ARG_UNPARSED_ARGUMENTS}")
    endif()
    if(ARG_KEYWORDS_MISSING_VALUES)
        message(FATAL_ERROR
            "aros_add_module_headers: missing values for: "
            "${ARG_KEYWORDS_MISSING_VALUES}")
    endif()
    foreach(_required TARGET MMAKE_ID DIRECTORY MODTYPE)
        if(NOT ARG_${_required})
            message(FATAL_ERROR
                "aros_add_module_headers: ${_required} is required")
        endif()
    endforeach()
    if(TARGET "${ARG_MMAKE_ID}" OR TARGET "${ARG_MMAKE_ID}-linklib")
        message(FATAL_ERROR
            "${ARG_MMAKE_ID}: headers-only module cannot reuse an existing "
            "runtime or linklib target")
    endif()

    # This existing helper validates the module type, required host tool, the
    # declaration's config (including conffile=), and any registered override.
    _aros_generate_module_support(_gm ABI
        TARGET "${ARG_TARGET}"
        MMAKE_ID "${ARG_MMAKE_ID}"
        DIRECTORY "${ARG_DIRECTORY}"
        MODTYPE "${ARG_MODTYPE}"
        MODSUFFIX "${ARG_MODSUFFIX}")

    if(NOT _gm_INCLUDES_TARGET OR NOT _gm_HEADERS)
        if(NOT ARG_ALLOW_NO_PUBLIC_HEADERS)
            message(FATAL_ERROR
                "${ARG_MMAKE_ID}: headers-only module config does not produce "
                "public genmodule headers")
        endif()
        # Native selection reached only this module's generated aliases and
        # its config (a device, resource or HIDD, for instance) publishes no
        # headers. The aliases the selection named are then empty endpoints;
        # nothing else of the module is built.
        foreach(_suffix IN ITEMS includes fd)
            if(NOT TARGET "${ARG_MMAKE_ID}-${_suffix}")
                add_custom_target("${ARG_MMAKE_ID}-${_suffix}")
            endif()
        endforeach()
        return()
    endif()

    if(_gm_FD_TARGET)
        _aros_bind_genmodule_abi_targets("${ARG_MMAKE_ID}"
            "${_gm_INCLUDES_TARGET}" "${_gm_FD_TARGET}")
    else()
        # Some valid genmodule configs have public headers but no functions,
        # hence no FD. Publish only the real includes endpoint in that case.
        _aros_genmodule_alias("${ARG_MMAKE_ID}-includes"
            "${_gm_INCLUDES_TARGET}")
    endif()

    _aros_genmodule_alias("includes-${ARG_TARGET}"
        "${ARG_MMAKE_ID}-includes")
    _aros_genmodule_alias("includes-${ARG_TARGET}_rel"
        "${ARG_MMAKE_ID}-includes")
    _aros_genmodule_alias(includes-all "${ARG_MMAKE_ID}-includes")
    _aros_register_genmodule_public_includes("${_gm_INCLUDES_TARGET}")
endfunction()

# A renamed client archive can share its secondary name with an explicitly
# linked static implementation. Native ar updates that second archive with
# both sets of members. Keep one writer, and keep the primary stub-only.
function(_aros_publish_client_archive owner directory name suffix libraries uses)
    set(_provider "linklibs-${name}")
    if("${name}" IN_LIST uses AND "${_provider}" IN_LIST libraries AND TARGET "${_provider}")
        get_target_property(_implementation "${_provider}" AROS_DEFAULT_ARCHIVE)
        if(_implementation STREQUAL name AND "${suffix}" STREQUAL "" AND
           "${directory}" STREQUAL "${AROS_DEVELOPER_LIB_DIR}")
            get_property(_client TARGET "${_provider}" PROPERTY AROS_SECONDARY_ARCHIVE_CLIENT)
            if(_client)
                message(FATAL_ERROR
                    "${owner}: secondary archive of ${_provider} is already owned by ${_client}")
            endif()
            set_property(TARGET "${_provider}" PROPERTY AROS_SECONDARY_ARCHIVE_CLIENT "${owner}")
            # The implementation already depends on the client (the native
            # linklibs alias). Reuse its compiled objects without a reverse
            # dependency or a second archive writer.
            _aros_claim_linklib_archive("${_provider}" "${directory}" "${name}")
            target_sources("${_provider}" PRIVATE "$<TARGET_OBJECTS:${owner}>")
            set_target_properties("${_provider}" PROPERTIES
                OUTPUT_NAME "${name}" ARCHIVE_OUTPUT_DIRECTORY "${directory}")
            return()
        endif()
    endif()
    _aros_claim_linklib_archive("${owner}" "${directory}" "${name}${suffix}")
    set(_output "${directory}/lib${name}${suffix}.a")
    add_custom_command(TARGET "${owner}" POST_BUILD
        BYPRODUCTS "${_output}"
        COMMAND "${CMAKE_COMMAND}" -E copy_if_different "$<TARGET_FILE:${owner}>" "${_output}"
        COMMENT "Publishing ${name} client link library" VERBATIM)
    set_property(TARGET "${owner}" APPEND PROPERTY AROS_ORIGIN_COPIES "${_output}")
endfunction()

# Macro: aros_add_library
function(_aros_publish_library_client_aliases owner target linklib_name includes_target)
    _aros_genmodule_alias("includes-${target}" "${owner}-includes")
    _aros_genmodule_alias("includes-${target}_rel" "${owner}-includes")
    foreach(name IN ITEMS "${target}" "${linklib_name}")
        if(NOT name STREQUAL "")
            if(TARGET "${owner}-linklib")
                _aros_genmodule_alias("linklibs-${name}" "${owner}-linklib")
            endif()
            if(TARGET "${owner}-linklib-rel")
                _aros_genmodule_alias("linklibs-${name}_rel" "${owner}-linklib-rel")
            endif()
        endif()
    endforeach()
    _aros_genmodule_alias(includes-all "${owner}-includes")
    _aros_register_genmodule_public_includes("${includes_target}")
endfunction()

function(_aros_hidd_output_directory out directory owner)
    aros_arch_path_matches(_native "${directory}")
    if(NOT _native)
        # Excluded foreign HIDDs cannot own a native loader path.
        string(SHA256 _foreign_owner "${owner}")
        set(${out} "${CMAKE_BINARY_DIR}/gen/foreign-modules/${_foreign_owner}" PARENT_SCOPE)
    endif()
endfunction()

function(aros_add_library)
    set(options ALWAYS_CXX_LINK GENMODULE_ONLY GENMODULE_LINKLIBS NO_CLIENT_ARCHIVES
        NO_NORMAL_CLIENT_ARCHIVE NO_RELATIVE_CLIENT_ARCHIVE CLIENTS_ONLY)
    # DEFAULT_MODTYPE belongs here, and its absence was not harmless. It is
    # read at :4067, so it looked declared; it was not, so `DEFAULT_MODTYPE mcc`
    # from aros_add_mcc extended whatever multi-value argument came before it in
    # the emitted call -- SOURCES. The 48 gadget, mcc and datatype declarations
    # therefore each gained two sources named `DEFAULT_MODTYPE` and their
    # modtype, and lost the modtype itself, so their genmodule scaffolding was
    # generated as `library`: `error superclass specified when not a BOOPSI
    # class`. The generated-source report added beside this is what showed the
    # two bogus sources.
    set(oneValueArgs TARGET MMAKE_ID DIRECTORY INSTALL_DIR
        MODSUFFIX DEFAULT_MODTYPE DEFAULT_INSTALL_DIR DEFAULT_MODSUFFIX
        LINKLIB_NAME OUTPUT_DIR)
    set(multiValueArgs SOURCES CXX_SOURCES OBJC_SOURCES ASM_SOURCES
        LIBS USELIBS INCLUDES ARCH_INCLUDES
        DEFINES UNDEFINES COMPILE_OPTIONS ARCH_SOURCES
        ARCH_DEFINES ARCH_COMPILE_OPTIONS LINK_OPTIONS
        LINKLIB_SOURCES ARCH_LINKLIB_SOURCES LINKLIB_OBJECT_SOURCES KICKSTART_MEMBER)
    cmake_parse_arguments(ARG "${options}" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})
    if(ARG_CLIENTS_ONLY)
        _aros_native_source_selection_validated(_source_selected)
        if(NOT _source_selected OR ARG_NO_CLIENT_ARCHIVES OR
           (ARG_NO_NORMAL_CLIENT_ARCHIVE AND ARG_NO_RELATIVE_CLIENT_ARCHIVE) OR
           (NOT ARG_GENMODULE_ONLY AND NOT ARG_GENMODULE_LINKLIBS AND NOT ARG_LINKLIB_NAME))
            message(FATAL_ERROR "${ARG_MMAKE_ID}: CLIENTS_ONLY requires a source-selected client archive")
        endif()
        if(TARGET "${ARG_MMAKE_ID}")
            message(FATAL_ERROR "${ARG_MMAKE_ID}: CLIENTS_ONLY cannot reuse a runtime target")
        endif()
    endif()

    if(ARG_ARCH_LINKLIB_SOURCES AND
       (ARG_GENMODULE_ONLY OR
        (NOT ARG_GENMODULE_LINKLIBS AND NOT ARG_LINKLIB_NAME)))
        message(FATAL_ERROR
            "${ARG_MMAKE_ID}: ARCH_LINKLIB_SOURCES requires sourceful client archives")
    endif()

    # make.tmpl puts a module's client archives in its libdir=, or privately
    # below $(GENDIR)/$(CURDIR) when the module has a suffix, and only
    # otherwise in the SDK library directory. The transpiler resolves that
    # rule and passes a private directory as OUTPUT_DIR.
    set(_client_archive_dir "${AROS_DEVELOPER_LIB_DIR}")
    if(ARG_DEFAULT_MODTYPE)
        set(_library_modtype "${ARG_DEFAULT_MODTYPE}")
    else()
        set(_library_modtype "library")
    endif()
    # Keep the loader's module identity when sharing the client builder.
    set(_module_name_define __AROS_LIBNAME__)
    if(_library_modtype STREQUAL "device")
        set(_module_name_define __AROS_DEVNAME__)
    elseif(_library_modtype STREQUAL "resource")
        set(_module_name_define __AROS_RESNAME__)
    elseif(_library_modtype STREQUAL "hidd")
        set(_module_name_define __AROS_HIDDNAME__)
    endif()
    set(_client_libsuffix "")
    if(NOT _library_modtype STREQUAL "library")
        set(_client_libsuffix ".${_library_modtype}")
    endif()
    if(ARG_OUTPUT_DIR)
        _aros_validate_linklib_output_directory(
            _client_archive_dir "${ARG_MMAKE_ID}" "${ARG_OUTPUT_DIR}")
    endif()

    if(ARG_NO_CLIENT_ARCHIVES OR ARG_NO_NORMAL_CLIENT_ARCHIVE OR ARG_NO_RELATIVE_CLIENT_ARCHIVE)
        _aros_native_source_selection_validated(_source_selected)
        if(NOT _source_selected OR ARG_GENMODULE_ONLY)
            message(FATAL_ERROR "${ARG_MMAKE_ID}: NO_CLIENT_ARCHIVES requires a selected native runtime declaration")
        endif()
    endif()
    if(ARG_NO_CLIENT_ARCHIVES)
        set(ARG_NO_NORMAL_CLIENT_ARCHIVE TRUE)
        set(ARG_NO_RELATIVE_CLIENT_ARCHIVE TRUE)
    endif()
    if(ARG_GENMODULE_ONLY)
        if(NOT ARG_TARGET OR NOT ARG_MMAKE_ID OR NOT ARG_DIRECTORY)
            message(FATAL_ERROR
                "aros_add_library(GENMODULE_ONLY): TARGET, MMAKE_ID and DIRECTORY are required")
        endif()
        if(ARG_SOURCES OR ARG_CXX_SOURCES OR ARG_OBJC_SOURCES OR
           ARG_ASM_SOURCES OR ARG_ARCH_SOURCES)
            message(FATAL_ERROR
                "${ARG_MMAKE_ID}: GENMODULE_ONLY is only valid for an explicitly source-free module")
        endif()
        if(TARGET "${ARG_MMAKE_ID}")
            message(FATAL_ERROR "aros_add_library: duplicate target ${ARG_MMAKE_ID}")
        endif()

        # A source-free full module may also have no exported functions (the
        # version.library skeleton is the only current case).  genmodule then
        # deliberately emits no FD file, so keep this path on its historical
        # headers/linklib contract instead of declaring a nonexistent output.
        _aros_generate_module_support(_gm
            TARGET "${ARG_TARGET}"
            MMAKE_ID "${ARG_MMAKE_ID}"
            DIRECTORY "${ARG_DIRECTORY}"
            MODTYPE "${_library_modtype}"
            MODSUFFIX "${ARG_MODSUFFIX}")

        _aros_genmodule_alias("${ARG_MMAKE_ID}-includes"
            "${_gm_INCLUDES_TARGET}")
        _aros_claim_linklib_archive("${ARG_MMAKE_ID}-linklib"
            "${_client_archive_dir}" "${ARG_TARGET}${_client_libsuffix}")
        add_library("${ARG_MMAKE_ID}-linklib" STATIC ${_gm_STUB_SOURCES})
        set_target_properties("${ARG_MMAKE_ID}-linklib" PROPERTIES
            OUTPUT_NAME "${ARG_TARGET}${_client_libsuffix}"
            ARCHIVE_OUTPUT_DIRECTORY "${_client_archive_dir}"
            LINKER_LANGUAGE C)
        target_include_directories("${ARG_MMAKE_ID}-linklib" BEFORE PRIVATE
            "${_gm_INCLUDE_DIR}" "${_gm_GEN_DIR}"
            ${AROS_CLIENT_HEADER_PATHS})
        _aros_add_genmodule_quote_dirs("${ARG_MMAKE_ID}-linklib"
            "${_gm_INCLUDE_DIR}" "${_gm_GEN_DIR}")
        _aros_add_genmodule_config_header_dependencies(
            "${ARG_MMAKE_ID}-linklib"
            "${ARG_DIRECTORY}/${ARG_TARGET}.conf")
        aros_gate_arch("${ARG_MMAKE_ID}-linklib" "${ARG_DIRECTORY}")
        aros_apply_includes("${ARG_MMAKE_ID}-linklib"
            MODULE_DIR "${ARG_DIRECTORY}"
            INCLUDES ${ARG_INCLUDES}
            ARCH_INCLUDES ${ARG_ARCH_INCLUDES})
        aros_apply_flags("${ARG_MMAKE_ID}-linklib"
            DEFINES ${ARG_DEFINES}
            UNDEFINES ${ARG_UNDEFINES}
            COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
            ARCH_DEFINES ${ARG_ARCH_DEFINES}
            ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS})
        add_dependencies("${ARG_MMAKE_ID}-linklib" "${ARG_MMAKE_ID}-includes")
        if(ARG_CLIENTS_ONLY)
            _aros_publish_library_client_aliases("${ARG_MMAKE_ID}" "${ARG_TARGET}"
                "${ARG_LINKLIB_NAME}" "${_gm_INCLUDES_TARGET}")
            return()
        endif()

        if(ARG_DEFAULT_INSTALL_DIR)
            set(_default_install_dir "${ARG_DEFAULT_INSTALL_DIR}")
        else()
            set(_default_install_dir "${AROS_LIBS_DIR}")
        endif()
        if(ARG_DEFAULT_MODSUFFIX)
            set(_default_modsuffix "${ARG_DEFAULT_MODSUFFIX}")
        else()
            set(_default_modsuffix "library")
        endif()
        _aros_module_install_dir(_install_dir
            "${_default_install_dir}" "${ARG_INSTALL_DIR}")
        _aros_module_output_name(_output_name "${ARG_TARGET}"
            "${_default_modsuffix}" "${ARG_MODSUFFIX}")

        # nostartup=yes adds compiler/libinit/libentry.o in make.tmpl:2684-2688;
        # compile its source into this otherwise generator-only module.
        add_executable("${ARG_MMAKE_ID}"
            "${AROS_SOURCE_DIR}/compiler/libinit/libentry.c"
            "${_gm_START}"
            "${_gm_END}")
        target_compile_definitions("${ARG_MMAKE_ID}" PRIVATE
            LC_LIBDEFS_FILE="${ARG_TARGET}_libdefs.h"
            ${_module_name_define}=${ARG_TARGET}
            __AROS_MODNAME__=${ARG_TARGET})
        target_include_directories("${ARG_MMAKE_ID}" BEFORE PRIVATE
            "${_gm_INCLUDE_DIR}" "${_gm_GEN_DIR}"
            ${AROS_CLIENT_HEADER_PATHS})
        _aros_add_genmodule_quote_dirs("${ARG_MMAKE_ID}"
            "${_gm_INCLUDE_DIR}" "${_gm_GEN_DIR}")
        set_target_properties("${ARG_MMAKE_ID}" PROPERTIES
            OUTPUT_NAME "${_output_name}"
            RUNTIME_OUTPUT_DIRECTORY "${_install_dir}")
        aros_register_runtime_module_output("${ARG_MMAKE_ID}"
            "${_install_dir}" "${_output_name}")
        _aros_set_module_linker_language("${ARG_MMAKE_ID}"
            "${ARG_ALWAYS_CXX_LINK}"
            CXX_SOURCES ${ARG_CXX_SOURCES})
        add_dependencies("${ARG_MMAKE_ID}"
            "${ARG_MMAKE_ID}-includes"
            "${ARG_MMAKE_ID}-linklib")
        aros_gate_arch("${ARG_MMAKE_ID}" "${ARG_DIRECTORY}")
        aros_apply_includes("${ARG_MMAKE_ID}"
            MODULE_DIR "${ARG_DIRECTORY}"
            INCLUDES ${ARG_INCLUDES}
            ARCH_INCLUDES ${ARG_ARCH_INCLUDES})
        aros_apply_flags("${ARG_MMAKE_ID}"
            DEFINES ${ARG_DEFINES}
            UNDEFINES ${ARG_UNDEFINES}
            COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
            ARCH_DEFINES ${ARG_ARCH_DEFINES}
            ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS})
        aros_apply_link_options("${ARG_MMAKE_ID}" ${ARG_LINK_OPTIONS})
        if(ARG_LIBS)
            aros_link_libraries("${ARG_MMAKE_ID}" ${ARG_LIBS})
        endif()

        _aros_genmodule_alias("includes-${ARG_TARGET}" "${ARG_MMAKE_ID}-includes")
        _aros_genmodule_alias("includes-${ARG_TARGET}_rel" "${ARG_MMAKE_ID}-includes")
        _aros_genmodule_alias("linklibs-${ARG_TARGET}" "${ARG_MMAKE_ID}-linklib")
        _aros_genmodule_alias("linklibs-${ARG_TARGET}_rel" "${ARG_MMAKE_ID}-linklib")
        _aros_genmodule_alias(includes-all "${ARG_MMAKE_ID}-includes")
        _aros_register_genmodule_public_includes("${_gm_INCLUDES_TARGET}")
        return()
    endif()

    if((NOT ARG_SOURCES AND NOT ARG_CXX_SOURCES AND
        NOT ARG_OBJC_SOURCES AND NOT ARG_ASM_SOURCES AND
        NOT ARG_ARCH_SOURCES) OR
       NOT ARG_MMAKE_ID)
        return()
    endif()

    # Sourceful full modules opt in only when their declaration publishes a
    # client archive or the dependency graph proves that another enabled
    # module needs their relative provider.  Both cases carry an exact parsed
    # linklibfiles/linklibobjs manifest; unrelated legacy libraries stay on the
    # ordinary runtime-only path.
    set(_has_genmodule FALSE)
    if(ARG_GENMODULE_LINKLIBS OR ARG_LINKLIB_NAME)
        _aros_generate_module_support(_gm ABI
            TARGET "${ARG_TARGET}"
            MMAKE_ID "${ARG_MMAKE_ID}"
            DIRECTORY "${ARG_DIRECTORY}"
            MODTYPE "${_library_modtype}"
            MODSUFFIX "${ARG_MODSUFFIX}")
        set(_has_genmodule TRUE)

        if(_gm_FD_TARGET)
            _aros_bind_genmodule_abi_targets("${ARG_MMAKE_ID}"
                "${_gm_INCLUDES_TARGET}" "${_gm_FD_TARGET}")
        else()
            # genmodule deliberately emits no FD for an empty function list,
            # even when a sourceful module still publishes a client archive.
            _aros_genmodule_alias("${ARG_MMAKE_ID}-includes"
                "${_gm_INCLUDES_TARGET}")
        endif()

        if(NOT ARG_NO_NORMAL_CLIENT_ARCHIVE OR NOT ARG_NO_RELATIVE_CLIENT_ARCHIVE)
        aros_resolve_source_lanes(_linklib_sources "${ARG_DIRECTORY}"
            MMAKE_ID "${ARG_MMAKE_ID}-linklib-inputs"
            SOURCES ${ARG_LINKLIB_SOURCES})
        set(_generic_linklib_sources "${_linklib_sources}")
        if(ARG_ARCH_LINKLIB_SOURCES)
            aros_resolve_arch_linklib_sources(_arch_linklib_sources
                _arch_linklib_dropped "${ARG_DIRECTORY}"
                SOURCES ${_linklib_sources}
                ARCH_SOURCES ${ARG_ARCH_LINKLIB_SOURCES})
            set(_linklib_sources "${_arch_linklib_sources}")
            list(REMOVE_ITEM _linklib_sources "")
        endif()
        aros_resolve_source_lanes(_linklib_object_sources "${ARG_DIRECTORY}"
            MMAKE_ID "${ARG_MMAKE_ID}-linklib-object-inputs"
            SOURCES ${ARG_LINKLIB_OBJECT_SOURCES})

        set(_linklib_object_target "")
        set(_linklib_object_stamp "")
        set(_linklib_object_stamp_target "")
        if(_linklib_object_sources)
            add_library("${ARG_MMAKE_ID}-linklib-objects" OBJECT
                ${_linklib_object_sources})
            set(_linklib_object_target
                "${ARG_MMAKE_ID}-linklib-objects")
            target_include_directories(
                "${ARG_MMAKE_ID}-linklib-objects" BEFORE PRIVATE
                "${_gm_INCLUDE_DIR}" "${_gm_GEN_DIR}"
                ${AROS_CLIENT_HEADER_PATHS})
            _aros_add_genmodule_quote_dirs(
                "${ARG_MMAKE_ID}-linklib-objects"
                "${_gm_INCLUDE_DIR}" "${_gm_GEN_DIR}")
            target_compile_definitions(
                "${ARG_MMAKE_ID}-linklib-objects" PRIVATE
                LC_LIBDEFS_FILE="${ARG_TARGET}_libdefs.h"
                ${_gm_RUNTIME_DEFINES})
            add_dependencies("${ARG_MMAKE_ID}-linklib-objects"
                "${ARG_MMAKE_ID}-includes" "${_gm_GENMODFILES_TARGET}")
            _aros_add_genmodule_config_header_dependencies(
                "${ARG_MMAKE_ID}-linklib-objects"
                "${ARG_DIRECTORY}/${ARG_TARGET}.conf")
            aros_gate_arch(
                "${ARG_MMAKE_ID}-linklib-objects" "${ARG_DIRECTORY}")
            aros_apply_includes("${ARG_MMAKE_ID}-linklib-objects"
                MODULE_DIR "${ARG_DIRECTORY}"
                INCLUDES ${ARG_INCLUDES}
                ARCH_INCLUDES ${ARG_ARCH_INCLUDES})
            aros_apply_flags("${ARG_MMAKE_ID}-linklib-objects"
                DEFINES ${ARG_DEFINES}
                UNDEFINES ${ARG_UNDEFINES}
                COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
                ARCH_DEFINES ${ARG_ARCH_DEFINES}
                ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS})

            # CMake always places TARGET_OBJECTS before ordinary archive
            # sources, whereas MetaMake appends linklibobjs last.  A separate
            # stamp gives the client archives a real, content-sensitive link
            # dependency while their POST_BUILD step below preserves the
            # legacy member order.
            set(_linklib_object_stamp
                "${CMAKE_CURRENT_BINARY_DIR}/CMakeFiles/${ARG_MMAKE_ID}-linklib-objects.ready")
            set(_linklib_object_stamp_target
                "${ARG_MMAKE_ID}-linklib-objects-ready")
            add_custom_command(
                OUTPUT "${_linklib_object_stamp}"
                COMMAND "${CMAKE_COMMAND}" -E touch
                    "${_linklib_object_stamp}"
                DEPENDS "$<TARGET_OBJECTS:${_linklib_object_target}>"
                COMMENT "Tracking exact linklibobjs for ${ARG_MMAKE_ID}"
                COMMAND_EXPAND_LISTS
                VERBATIM)
            add_custom_target("${_linklib_object_stamp_target}"
                DEPENDS "${_linklib_object_stamp}")
            add_dependencies("${_linklib_object_stamp_target}"
                "${_linklib_object_target}")
        endif()

        # make.tmpl archives generic linklibfiles that survive basename
        # replacement first, architecture linklib objects second, generated
        # client stubs next, and precompiled linklibobjs last. CMake places
        # $<TARGET_OBJECTS:...> before ordinary sources regardless of its
        # textual position, so linklibobjs are appended explicitly below.
        # Classic publishes linklibname as the primary archive, with the
        # module spelling additionally emitted only when the lower-case
        # names differ. Keep the source's explicit case for the primary.
        set(_client_archive_name "${ARG_TARGET}")
        if(ARG_LINKLIB_NAME)
            set(_client_archive_name "${ARG_LINKLIB_NAME}")
        endif()
        string(TOLOWER "${_client_archive_name}" _client_archive_name_lower)
        string(TOLOWER "${ARG_TARGET}" _client_module_name_lower)
        set(_normal_archive_name "${_client_archive_name}${_client_libsuffix}")
        set(_relative_archive_name "${_client_archive_name}_rel${_client_libsuffix}")
        set(_normal_client_has_archive FALSE)
        set(_relative_client_has_archive FALSE)
        set(_client_link_targets "")
        if(NOT ARG_NO_NORMAL_CLIENT_ARCHIVE)
        set(_normal_client_sources
            ${_linklib_sources}
            ${_gm_NORMAL_LINKLIB_SOURCES})
        if(NOT _normal_client_sources AND NOT _linklib_object_sources)
            # make.tmpl:2586 leaves LINKLIB empty when the source-owned
            # client lists are empty. Its phony endpoint still orders ABI
            # generation; it does not manufacture an empty SDK archive.
            add_custom_target("${ARG_MMAKE_ID}-linklib")
            add_dependencies("${ARG_MMAKE_ID}-linklib"
                "${ARG_MMAKE_ID}-includes" "${_gm_GENMODFILES_TARGET}")
        else()
        set(_normal_client_has_archive TRUE)
        _aros_claim_linklib_archive("${ARG_MMAKE_ID}-linklib"
            "${_client_archive_dir}" "${_normal_archive_name}")
        add_library("${ARG_MMAKE_ID}-linklib" STATIC
            ${_normal_client_sources})
        set_property(TARGET "${ARG_MMAKE_ID}-linklib" PROPERTY
            AROS_GENERIC_LINKLIB_SOURCES "${_generic_linklib_sources}")
        set_target_properties("${ARG_MMAKE_ID}-linklib" PROPERTIES
            OUTPUT_NAME "${_normal_archive_name}"
            ARCHIVE_OUTPUT_DIRECTORY "${_client_archive_dir}"
            LINKER_LANGUAGE C)
        list(APPEND _client_link_targets "${ARG_MMAKE_ID}-linklib")
        endif()
        endif()

        set(_client_namespace_includes "")
        foreach(_rellib IN LISTS _gm_RELLIBS)
            if(_rellib STREQUAL "posixc" OR _rellib STREQUAL "stdc")
                list(APPEND _client_namespace_includes
                    "${AROS_SDK_INCLUDE_DIR}/aros/${_rellib}")
            endif()
        endforeach()

        # make.tmpl builds the relative archive for the rellinklib option and
        # also for every module with own or architecture linklibfiles.
        if((_gm_HAS_REL_LINKLIB OR _linklib_sources) AND
           NOT ARG_NO_RELATIVE_CLIENT_ARCHIVE)
            set(_rel_client_sources
                ${_linklib_sources}
                ${_gm_REL_LINKLIB_SOURCES})
            if(NOT _rel_client_sources AND NOT _linklib_object_sources)
                add_custom_target("${ARG_MMAKE_ID}-linklib-rel")
                add_dependencies("${ARG_MMAKE_ID}-linklib-rel"
                    "${ARG_MMAKE_ID}-includes" "${_gm_GENMODFILES_TARGET}")
            else()
            set(_relative_client_has_archive TRUE)
            _aros_claim_linklib_archive("${ARG_MMAKE_ID}-linklib-rel"
                "${_client_archive_dir}" "${_relative_archive_name}")
            add_library("${ARG_MMAKE_ID}-linklib-rel" STATIC
                ${_rel_client_sources})
            set_property(TARGET "${ARG_MMAKE_ID}-linklib-rel" PROPERTY
                AROS_GENERIC_LINKLIB_SOURCES "${_generic_linklib_sources}")
            set_target_properties("${ARG_MMAKE_ID}-linklib-rel" PROPERTIES
                OUTPUT_NAME "${_relative_archive_name}"
                ARCHIVE_OUTPUT_DIRECTORY "${_client_archive_dir}"
                LINKER_LANGUAGE C)
            list(APPEND _client_link_targets
                "${ARG_MMAKE_ID}-linklib-rel")
            endif()
        endif()

        foreach(_client_target IN LISTS _client_link_targets)
            if(_client_namespace_includes)
                set_property(TARGET "${_client_target}" PROPERTY
                    AROS_CLIENT_NAMESPACE_INCLUDES
                    "${_client_namespace_includes}")
            endif()
            if(_linklib_object_target)
                add_dependencies("${_client_target}"
                    "${_linklib_object_stamp_target}")
                if(_client_target STREQUAL "${ARG_MMAKE_ID}-linklib-rel")
                    set(_client_sources "${_rel_client_sources}")
                    set(_client_anchor_sources
                        "${_gm_REL_LINKLIB_SOURCES}")
                else()
                    set(_client_sources "${_normal_client_sources}")
                    set(_client_anchor_sources
                        "${_gm_NORMAL_LINKLIB_SOURCES}")
                endif()
                if(NOT _client_anchor_sources)
                    set(_client_anchor_sources "${_client_sources}")
                endif()
                list(GET _client_anchor_sources 0
                    _linklib_dependency_anchor)
                set_property(SOURCE "${_linklib_dependency_anchor}" APPEND
                    PROPERTY OBJECT_DEPENDS "${_linklib_object_stamp}")
                add_custom_command(TARGET "${_client_target}" POST_BUILD
                    COMMAND "${CMAKE_AR}" "q${AROS_AR_DETERMINISTIC}"
                        "$<TARGET_FILE:${_client_target}>"
                        "$<TARGET_OBJECTS:${_linklib_object_target}>"
                    COMMAND "${CMAKE_RANLIB}"
                        "$<TARGET_FILE:${_client_target}>"
                    COMMENT "Appending exact linklibobjs to ${_client_target}"
                    COMMAND_EXPAND_LISTS
                    VERBATIM)
            endif()
            target_include_directories("${_client_target}" BEFORE PRIVATE
                "${_gm_INCLUDE_DIR}" "${_gm_GEN_DIR}"
                ${AROS_CLIENT_HEADER_PATHS})
            _aros_add_genmodule_quote_dirs("${_client_target}"
                "${_gm_INCLUDE_DIR}" "${_gm_GEN_DIR}")
            target_compile_definitions("${_client_target}" PRIVATE
                LC_LIBDEFS_FILE="${ARG_TARGET}_libdefs.h"
                ${_gm_LINKLIB_DEFINES})
            _aros_add_genmodule_config_header_dependencies(
                "${_client_target}"
                "${ARG_DIRECTORY}/${ARG_TARGET}.conf")
            aros_gate_arch("${_client_target}" "${ARG_DIRECTORY}")
            aros_apply_includes("${_client_target}"
                MODULE_DIR "${ARG_DIRECTORY}"
                INCLUDES ${ARG_INCLUDES}
                ARCH_INCLUDES ${ARG_ARCH_INCLUDES})
            aros_apply_flags("${_client_target}"
                DEFINES ${ARG_DEFINES}
                UNDEFINES ${ARG_UNDEFINES}
                COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
                ARCH_DEFINES ${ARG_ARCH_DEFINES}
                ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS})
            add_dependencies("${_client_target}"
                "${ARG_MMAKE_ID}-includes" "${_gm_GENMODFILES_TARGET}")
        endforeach()

        # Classic <mmake>-linklib builds both LINKLIB and RELLINKLIB.
        # Keep the second archive an ordering dependency only. Never pass it
        # to a normal client link or manufacture a suppressed variant.
        if(_normal_client_has_archive AND _relative_client_has_archive)
            add_dependencies("${ARG_MMAKE_ID}-linklib" "${ARG_MMAKE_ID}-linklib-rel")
        endif()

        # Both required source spellings share one compilation owner per
        # variant. Never suppress the module spelling to conceal a collision.
        if(NOT _client_archive_name_lower STREQUAL _client_module_name_lower)
            if(_normal_client_has_archive)
                _aros_publish_client_archive(
                    "${ARG_MMAKE_ID}-linklib" "${_client_archive_dir}" "${ARG_TARGET}"
                    "${_client_libsuffix}" "${ARG_LIBS}" "${ARG_USELIBS}")
            endif()
            if(_relative_client_has_archive)
                _aros_claim_linklib_archive("${ARG_MMAKE_ID}-linklib-rel"
                    "${_client_archive_dir}" "${ARG_TARGET}_rel${_client_libsuffix}")
                set(_rel_linklib_alias
                    "${_client_archive_dir}/lib${ARG_TARGET}_rel${_client_libsuffix}.a")
                add_custom_command(
                    TARGET "${ARG_MMAKE_ID}-linklib-rel" POST_BUILD
                    BYPRODUCTS "${_rel_linklib_alias}"
                    COMMAND "${CMAKE_COMMAND}" -E copy_if_different
                        "$<TARGET_FILE:${ARG_MMAKE_ID}-linklib-rel>"
                        "${_rel_linklib_alias}"
                COMMENT "Publishing ${ARG_TARGET}_rel client link library"
                    VERBATIM)
                set_property(TARGET "${ARG_MMAKE_ID}-linklib-rel" APPEND PROPERTY
                    AROS_ORIGIN_COPIES "${_rel_linklib_alias}")
            endif()
        endif()
        endif()
    endif()

    if(ARG_CLIENTS_ONLY)
        if(NOT _has_genmodule OR
           (NOT TARGET "${ARG_MMAKE_ID}-linklib" AND NOT TARGET "${ARG_MMAKE_ID}-linklib-rel"))
            message(FATAL_ERROR "${ARG_MMAKE_ID}: CLIENTS_ONLY produced no client archive")
        endif()
        _aros_publish_library_client_aliases("${ARG_MMAKE_ID}" "${ARG_TARGET}"
            "${ARG_LINKLIB_NAME}" "${_gm_INCLUDES_TARGET}")
        return()
    endif()

    aros_resolve_source_lanes(RESOLVED_SOURCES "${ARG_DIRECTORY}"
        MMAKE_ID "${ARG_MMAKE_ID}"
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES})
    if(ARG_ARCH_SOURCES)
        aros_resolve_arch_sources(_ARCH_RESOLVED _ARCH_DROPPED "${ARG_DIRECTORY}"
            SOURCES ${RESOLVED_SOURCES}
            ARCH_SOURCES ${ARG_ARCH_SOURCES}
        )
        if(_ARCH_RESOLVED)
            set(RESOLVED_SOURCES "${_ARCH_RESOLVED}")
            list(REMOVE_ITEM RESOLVED_SOURCES "")
        endif()
    endif()
    aros_report_empty_concrete_target(
        MMAKE_ID "${ARG_MMAKE_ID}"
        DIRECTORY "${ARG_DIRECTORY}"
        RESOLVED_SOURCES ${RESOLVED_SOURCES}
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES}
        ARCH_SOURCES ${ARG_ARCH_SOURCES})
    aros_mark_preprocessed_asm(${RESOLVED_SOURCES})

    if(RESOLVED_SOURCES)
        if(_has_genmodule)
            aros_place_module_scaffolding(RESOLVED_SOURCES "${_gm_START};${_gm_END}")
        endif()
        # aros_add_gadget, aros_add_mcc and aros_add_datatype come through here,
        # and their module type is not `library`. The full generation above runs
        # only for a declaration with a client archive, so without this the 48
        # of them get no start or end file either.
        if(ARG_DEFAULT_MODTYPE)
            set(_library_modtype "${ARG_DEFAULT_MODTYPE}")
        else()
            set(_library_modtype "library")
        endif()
        aros_module_scaffolding(_scaffold_sources _scaffold
            MODTYPE "${_library_modtype}"
            TARGET "${ARG_TARGET}"
            MMAKE_ID "${ARG_MMAKE_ID}"
            DIRECTORY "${ARG_DIRECTORY}"
            MODSUFFIX "${ARG_MODSUFFIX}")
        aros_place_module_scaffolding(RESOLVED_SOURCES "${_scaffold_sources}")
        if(ARG_DEFAULT_INSTALL_DIR)
            set(_default_install_dir "${ARG_DEFAULT_INSTALL_DIR}")
        else()
            set(_default_install_dir "${AROS_LIBS_DIR}")
        endif()
        if(ARG_DEFAULT_MODSUFFIX)
            set(_default_modsuffix "${ARG_DEFAULT_MODSUFFIX}")
        else()
            set(_default_modsuffix "library")
        endif()
        _aros_module_install_dir(_install_dir
            "${_default_install_dir}" "${ARG_INSTALL_DIR}")
        if(_library_modtype STREQUAL "hidd")
            _aros_hidd_output_directory(_install_dir "${ARG_DIRECTORY}" "${ARG_MMAKE_ID}")
        endif()
        if(_has_genmodule OR _scaffold_GENMODFILES_TARGET)
            set(_module_base_name "${ARG_TARGET}")
        else()
            set(_module_base_name "${ARG_MMAKE_ID}")
        endif()
        _aros_module_output_name(_output_name "${_module_base_name}"
            "${_default_modsuffix}" "${ARG_MODSUFFIX}")

        add_executable(${ARG_MMAKE_ID} ${RESOLVED_SOURCES})
        aros_attach_module_scaffolding("${ARG_MMAKE_ID}" _scaffold
            "${ARG_DIRECTORY}" "${ARG_TARGET}")
        target_compile_definitions(${ARG_MMAKE_ID} PRIVATE
            LC_LIBDEFS_FILE="${ARG_TARGET}_libdefs.h"
            ${_module_name_define}=${ARG_TARGET}
            __AROS_MODNAME__=${ARG_TARGET}
            ${_gm_RUNTIME_DEFINES}
        )
        set_target_properties(${ARG_MMAKE_ID} PROPERTIES
            OUTPUT_NAME "${_output_name}"
            RUNTIME_OUTPUT_DIRECTORY "${_install_dir}")
        aros_register_runtime_module_output("${ARG_MMAKE_ID}"
            "${_install_dir}" "${_output_name}")
        _aros_set_module_linker_language("${ARG_MMAKE_ID}"
            "${ARG_ALWAYS_CXX_LINK}"
            CXX_SOURCES ${ARG_CXX_SOURCES})
        if(_has_genmodule)
            target_include_directories(${ARG_MMAKE_ID} BEFORE PRIVATE
                "${_gm_INCLUDE_DIR}" "${_gm_GEN_DIR}"
                ${AROS_CLIENT_HEADER_PATHS})
            _aros_add_genmodule_quote_dirs(${ARG_MMAKE_ID}
                "${_gm_INCLUDE_DIR}" "${_gm_GEN_DIR}")
            _aros_add_genmodule_config_header_dependencies(
                "${ARG_MMAKE_ID}"
                "${ARG_DIRECTORY}/${ARG_TARGET}.conf")
            add_dependencies(${ARG_MMAKE_ID}
                "${ARG_MMAKE_ID}-includes")
            if(TARGET "${ARG_MMAKE_ID}-linklib")
                add_dependencies(${ARG_MMAKE_ID}
                    "${ARG_MMAKE_ID}-linklib")
            endif()
            if(_gm_FD_TARGET)
                add_dependencies(${ARG_MMAKE_ID}
                    "${ARG_MMAKE_ID}-fd")
            endif()
            if(TARGET "${ARG_MMAKE_ID}-linklib-rel")
                add_dependencies(${ARG_MMAKE_ID}
                    "${ARG_MMAKE_ID}-linklib-rel")
            endif()
        endif()
        aros_gate_arch(${ARG_MMAKE_ID} "${ARG_DIRECTORY}")
        aros_apply_includes(${ARG_MMAKE_ID}
            MODULE_DIR "${ARG_DIRECTORY}"
            INCLUDES ${ARG_INCLUDES}
            ARCH_INCLUDES ${ARG_ARCH_INCLUDES}
        )
        aros_apply_flags(${ARG_MMAKE_ID}
            DEFINES ${ARG_DEFINES}
            UNDEFINES ${ARG_UNDEFINES}
            COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
            ARCH_DEFINES ${ARG_ARCH_DEFINES}
            ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS}
        )
        aros_apply_link_options(${ARG_MMAKE_ID} ${ARG_LINK_OPTIONS})
        if(ARG_LIBS)
            aros_link_libraries(${ARG_MMAKE_ID} ${ARG_LIBS})
        endif()
        # A kickstart member needs a second link with a different library set,
        # so make this compilation reusable. cmake/KickstartObjects.cmake.
        aros_module_is_kickstart_member(_is_kickstart ${ARG_KICKSTART_MEMBER})
        if(_is_kickstart)
            aros_mirror_module_objects("${ARG_MMAKE_ID}")
            set_property(GLOBAL PROPERTY
                "AROS_KICKSTART_USELIBS_${ARG_MMAKE_ID}" "${ARG_USELIBS}")
            # config/make.tmpl:2758 passes $(USER_LDFLAGS) to the kobj link as
            # well, which is how arch/all-pc/kernel/make.opts' -lbootconsole
            # and -lacpica reach a kickstart member.
            set_property(GLOBAL PROPERTY
                "AROS_KICKSTART_LDOPTS_${ARG_MMAKE_ID}" "${ARG_LINK_OPTIONS}")
        endif()

        if(_has_genmodule)
            _aros_publish_library_client_aliases("${ARG_MMAKE_ID}" "${ARG_TARGET}"
                "${ARG_LINKLIB_NAME}" "${_gm_INCLUDES_TARGET}")
        endif()
    endif()
endfunction()

# Macro: aros_add_device
function(aros_add_device)
    if("GENMODULE_LINKLIBS" IN_LIST ARGN)
        aros_add_library(${ARGN} DEFAULT_MODTYPE device
            DEFAULT_INSTALL_DIR "${AROS_DEVS_DIR}" DEFAULT_MODSUFFIX device)
        return()
    endif()
    set(options ALWAYS_CXX_LINK)
    set(oneValueArgs TARGET MMAKE_ID DIRECTORY INSTALL_DIR MODSUFFIX)
    set(multiValueArgs SOURCES CXX_SOURCES OBJC_SOURCES ASM_SOURCES
        LIBS USELIBS INCLUDES ARCH_INCLUDES
        DEFINES UNDEFINES COMPILE_OPTIONS ARCH_SOURCES
        ARCH_DEFINES ARCH_COMPILE_OPTIONS LINK_OPTIONS)
    cmake_parse_arguments(ARG "${options}" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if((NOT ARG_SOURCES AND NOT ARG_CXX_SOURCES AND
        NOT ARG_OBJC_SOURCES AND NOT ARG_ASM_SOURCES AND
        NOT ARG_ARCH_SOURCES) OR
       NOT ARG_MMAKE_ID)
        return()
    endif()

    aros_resolve_source_lanes(RESOLVED_SOURCES "${ARG_DIRECTORY}"
        MMAKE_ID "${ARG_MMAKE_ID}"
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES})
    if(ARG_ARCH_SOURCES)
        aros_resolve_arch_sources(_ARCH_RESOLVED _ARCH_DROPPED "${ARG_DIRECTORY}"
            SOURCES ${RESOLVED_SOURCES}
            ARCH_SOURCES ${ARG_ARCH_SOURCES}
        )
        if(_ARCH_RESOLVED)
            set(RESOLVED_SOURCES "${_ARCH_RESOLVED}")
            list(REMOVE_ITEM RESOLVED_SOURCES "")
        endif()
    endif()
    aros_report_empty_concrete_target(
        MMAKE_ID "${ARG_MMAKE_ID}"
        DIRECTORY "${ARG_DIRECTORY}"
        RESOLVED_SOURCES ${RESOLVED_SOURCES}
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES}
        ARCH_SOURCES ${ARG_ARCH_SOURCES})
    aros_mark_preprocessed_asm(${RESOLVED_SOURCES})

    if(RESOLVED_SOURCES)
        aros_module_scaffolding(_scaffold_sources _scaffold
            MODTYPE device
            TARGET "${ARG_TARGET}"
            MMAKE_ID "${ARG_MMAKE_ID}"
            DIRECTORY "${ARG_DIRECTORY}"
            MODSUFFIX "${ARG_MODSUFFIX}")
        aros_place_module_scaffolding(RESOLVED_SOURCES "${_scaffold_sources}")
        _aros_module_install_dir(_install_dir
            "${AROS_DEVS_DIR}" "${ARG_INSTALL_DIR}")
        _aros_module_output_name(_output_name "${ARG_TARGET}"
            "device" "${ARG_MODSUFFIX}")
        add_executable(${ARG_MMAKE_ID} ${RESOLVED_SOURCES})
        aros_attach_module_scaffolding("${ARG_MMAKE_ID}" _scaffold
            "${ARG_DIRECTORY}" "${ARG_TARGET}")
        target_compile_definitions(${ARG_MMAKE_ID} PRIVATE
            LC_LIBDEFS_FILE="${ARG_TARGET}_libdefs.h"
            __AROS_DEVNAME__=${ARG_TARGET}
            __AROS_MODNAME__=${ARG_TARGET}
        )
        set_target_properties(${ARG_MMAKE_ID} PROPERTIES
            OUTPUT_NAME "${_output_name}"
            RUNTIME_OUTPUT_DIRECTORY "${_install_dir}")
        aros_register_runtime_module_output("${ARG_MMAKE_ID}"
            "${_install_dir}" "${_output_name}")
        _aros_set_module_linker_language("${ARG_MMAKE_ID}"
            "${ARG_ALWAYS_CXX_LINK}"
            CXX_SOURCES ${ARG_CXX_SOURCES})
        aros_gate_arch(${ARG_MMAKE_ID} "${ARG_DIRECTORY}")
        aros_apply_includes(${ARG_MMAKE_ID}
            MODULE_DIR "${ARG_DIRECTORY}"
            INCLUDES ${ARG_INCLUDES}
            ARCH_INCLUDES ${ARG_ARCH_INCLUDES}
        )
        aros_apply_flags(${ARG_MMAKE_ID}
            DEFINES ${ARG_DEFINES}
            UNDEFINES ${ARG_UNDEFINES}
            COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
            ARCH_DEFINES ${ARG_ARCH_DEFINES}
            ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS}
        )
        aros_apply_link_options(${ARG_MMAKE_ID} ${ARG_LINK_OPTIONS})
        if(ARG_LIBS)
            aros_link_libraries(${ARG_MMAKE_ID} ${ARG_LIBS})
        endif()
    endif()
endfunction()

# Macro: aros_add_resource
function(aros_add_resource)
    if("GENMODULE_LINKLIBS" IN_LIST ARGN)
        aros_add_library(${ARGN} DEFAULT_MODTYPE resource
            DEFAULT_INSTALL_DIR "${AROS_RESOURCES_DIR}" DEFAULT_MODSUFFIX resource)
        return()
    endif()
    set(options ALWAYS_CXX_LINK)
    set(oneValueArgs TARGET MMAKE_ID DIRECTORY INSTALL_DIR MODSUFFIX)
    set(multiValueArgs SOURCES CXX_SOURCES OBJC_SOURCES ASM_SOURCES
        LIBS USELIBS INCLUDES ARCH_INCLUDES
        DEFINES UNDEFINES COMPILE_OPTIONS ARCH_SOURCES
        ARCH_DEFINES ARCH_COMPILE_OPTIONS LINK_OPTIONS KICKSTART_MEMBER)
    cmake_parse_arguments(ARG "${options}" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if((NOT ARG_SOURCES AND NOT ARG_CXX_SOURCES AND
        NOT ARG_OBJC_SOURCES AND NOT ARG_ASM_SOURCES AND
        NOT ARG_ARCH_SOURCES) OR
       NOT ARG_MMAKE_ID)
        return()
    endif()

    aros_resolve_source_lanes(RESOLVED_SOURCES "${ARG_DIRECTORY}"
        MMAKE_ID "${ARG_MMAKE_ID}"
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES})
    if(ARG_ARCH_SOURCES)
        aros_resolve_arch_sources(_ARCH_RESOLVED _ARCH_DROPPED "${ARG_DIRECTORY}"
            SOURCES ${RESOLVED_SOURCES}
            ARCH_SOURCES ${ARG_ARCH_SOURCES}
        )
        if(_ARCH_RESOLVED)
            set(RESOLVED_SOURCES "${_ARCH_RESOLVED}")
            list(REMOVE_ITEM RESOLVED_SOURCES "")
        endif()
    endif()
    aros_report_empty_concrete_target(
        MMAKE_ID "${ARG_MMAKE_ID}"
        DIRECTORY "${ARG_DIRECTORY}"
        RESOLVED_SOURCES ${RESOLVED_SOURCES}
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES}
        ARCH_SOURCES ${ARG_ARCH_SOURCES})
    aros_mark_preprocessed_asm(${RESOLVED_SOURCES})

    if(RESOLVED_SOURCES)
        aros_module_scaffolding(_scaffold_sources _scaffold
            MODTYPE resource
            TARGET "${ARG_TARGET}"
            MMAKE_ID "${ARG_MMAKE_ID}"
            DIRECTORY "${ARG_DIRECTORY}"
            MODSUFFIX "${ARG_MODSUFFIX}")
        aros_place_module_scaffolding(RESOLVED_SOURCES "${_scaffold_sources}")
        _aros_module_install_dir(_install_dir
            "${AROS_RESOURCES_DIR}" "${ARG_INSTALL_DIR}")
        _aros_module_output_name(_output_name "${ARG_TARGET}"
            "resource" "${ARG_MODSUFFIX}")
        add_executable(${ARG_MMAKE_ID} ${RESOLVED_SOURCES})
        aros_attach_module_scaffolding("${ARG_MMAKE_ID}" _scaffold
            "${ARG_DIRECTORY}" "${ARG_TARGET}")
        target_compile_definitions(${ARG_MMAKE_ID} PRIVATE
            LC_LIBDEFS_FILE="${ARG_TARGET}_libdefs.h"
            __AROS_RESNAME__=${ARG_TARGET}
            __AROS_MODNAME__=${ARG_TARGET}
        )
        set_target_properties(${ARG_MMAKE_ID} PROPERTIES
            OUTPUT_NAME "${_output_name}"
            RUNTIME_OUTPUT_DIRECTORY "${_install_dir}")
        aros_register_runtime_module_output("${ARG_MMAKE_ID}"
            "${_install_dir}" "${_output_name}")
        _aros_set_module_linker_language("${ARG_MMAKE_ID}"
            "${ARG_ALWAYS_CXX_LINK}"
            CXX_SOURCES ${ARG_CXX_SOURCES})
        aros_gate_arch(${ARG_MMAKE_ID} "${ARG_DIRECTORY}")
        aros_apply_includes(${ARG_MMAKE_ID}
            MODULE_DIR "${ARG_DIRECTORY}"
            INCLUDES ${ARG_INCLUDES}
            ARCH_INCLUDES ${ARG_ARCH_INCLUDES}
        )
        aros_apply_flags(${ARG_MMAKE_ID}
            DEFINES ${ARG_DEFINES}
            UNDEFINES ${ARG_UNDEFINES}
            COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
            ARCH_DEFINES ${ARG_ARCH_DEFINES}
            ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS}
        )
        aros_apply_link_options(${ARG_MMAKE_ID} ${ARG_LINK_OPTIONS})
        if(ARG_LIBS)
            aros_link_libraries(${ARG_MMAKE_ID} ${ARG_LIBS})
        endif()
        # A kickstart member needs a second link with a different library set,
        # so make this compilation reusable. cmake/KickstartObjects.cmake.
        aros_module_is_kickstart_member(_is_kickstart ${ARG_KICKSTART_MEMBER})
        if(_is_kickstart)
            aros_mirror_module_objects("${ARG_MMAKE_ID}")
            set_property(GLOBAL PROPERTY
                "AROS_KICKSTART_USELIBS_${ARG_MMAKE_ID}" "${ARG_USELIBS}")
            # config/make.tmpl:2758 passes $(USER_LDFLAGS) to the kobj link as
            # well, which is how arch/all-pc/kernel/make.opts' -lbootconsole
            # and -lacpica reach a kickstart member.
            set_property(GLOBAL PROPERTY
                "AROS_KICKSTART_LDOPTS_${ARG_MMAKE_ID}" "${ARG_LINK_OPTIONS}")
        endif()
    endif()
endfunction()

# Macro: aros_add_hidd
function(aros_add_hidd)
    if("GENMODULE_LINKLIBS" IN_LIST ARGN)
        aros_add_library(${ARGN} DEFAULT_MODTYPE hidd
            DEFAULT_INSTALL_DIR "${AROS_DRIVERS_DIR}" DEFAULT_MODSUFFIX hidd)
        return()
    endif()
    set(options ALWAYS_CXX_LINK)
    set(oneValueArgs TARGET MMAKE_ID DIRECTORY INSTALL_DIR MODSUFFIX)
    set(multiValueArgs SOURCES CXX_SOURCES OBJC_SOURCES ASM_SOURCES
        LIBS USELIBS INCLUDES ARCH_INCLUDES
        DEFINES UNDEFINES COMPILE_OPTIONS ARCH_SOURCES
        ARCH_DEFINES ARCH_COMPILE_OPTIONS LINK_OPTIONS)
    cmake_parse_arguments(ARG "${options}" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if((NOT ARG_SOURCES AND NOT ARG_CXX_SOURCES AND
        NOT ARG_OBJC_SOURCES AND NOT ARG_ASM_SOURCES AND
        NOT ARG_ARCH_SOURCES) OR
       NOT ARG_MMAKE_ID)
        return()
    endif()

    aros_resolve_source_lanes(RESOLVED_SOURCES "${ARG_DIRECTORY}"
        MMAKE_ID "${ARG_MMAKE_ID}"
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES})
    if(ARG_ARCH_SOURCES)
        aros_resolve_arch_sources(_ARCH_RESOLVED _ARCH_DROPPED "${ARG_DIRECTORY}"
            SOURCES ${RESOLVED_SOURCES}
            ARCH_SOURCES ${ARG_ARCH_SOURCES}
        )
        if(_ARCH_RESOLVED)
            set(RESOLVED_SOURCES "${_ARCH_RESOLVED}")
            list(REMOVE_ITEM RESOLVED_SOURCES "")
        endif()
    endif()
    aros_report_empty_concrete_target(
        MMAKE_ID "${ARG_MMAKE_ID}"
        DIRECTORY "${ARG_DIRECTORY}"
        RESOLVED_SOURCES ${RESOLVED_SOURCES}
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES}
        ARCH_SOURCES ${ARG_ARCH_SOURCES})
    aros_mark_preprocessed_asm(${RESOLVED_SOURCES})

    if(RESOLVED_SOURCES)
        aros_module_scaffolding(_scaffold_sources _scaffold
            MODTYPE hidd
            TARGET "${ARG_TARGET}"
            MMAKE_ID "${ARG_MMAKE_ID}"
            DIRECTORY "${ARG_DIRECTORY}"
            MODSUFFIX "${ARG_MODSUFFIX}")
        aros_place_module_scaffolding(RESOLVED_SOURCES "${_scaffold_sources}")
        _aros_module_install_dir(_install_dir
            "${AROS_DRIVERS_DIR}" "${ARG_INSTALL_DIR}")
        # The build-rule id is not the loader-visible module name. Gallium
        # opens `<fallback>.hidd`, using the source declaration's TARGET.
        _aros_module_output_name(_output_name "${ARG_TARGET}"
            "hidd" "${ARG_MODSUFFIX}")
        _aros_hidd_output_directory(_install_dir "${ARG_DIRECTORY}" "${ARG_MMAKE_ID}")
        add_executable(${ARG_MMAKE_ID} ${RESOLVED_SOURCES})
        aros_attach_module_scaffolding("${ARG_MMAKE_ID}" _scaffold
            "${ARG_DIRECTORY}" "${ARG_TARGET}")
        target_compile_definitions(${ARG_MMAKE_ID} PRIVATE
            LC_LIBDEFS_FILE="${ARG_TARGET}_libdefs.h"
            __AROS_HIDDNAME__=${ARG_TARGET}
            __AROS_MODNAME__=${ARG_TARGET}
        )
        set_target_properties(${ARG_MMAKE_ID} PROPERTIES
            OUTPUT_NAME "${_output_name}"
            RUNTIME_OUTPUT_DIRECTORY "${_install_dir}")
        aros_register_runtime_module_output("${ARG_MMAKE_ID}" "${_install_dir}" "${_output_name}")
        _aros_set_module_linker_language("${ARG_MMAKE_ID}"
            "${ARG_ALWAYS_CXX_LINK}"
            CXX_SOURCES ${ARG_CXX_SOURCES})
        aros_gate_arch(${ARG_MMAKE_ID} "${ARG_DIRECTORY}")
        aros_apply_includes(${ARG_MMAKE_ID}
            MODULE_DIR "${ARG_DIRECTORY}"
            INCLUDES ${ARG_INCLUDES}
            ARCH_INCLUDES ${ARG_ARCH_INCLUDES}
        )
        aros_apply_flags(${ARG_MMAKE_ID}
            DEFINES ${ARG_DEFINES}
            UNDEFINES ${ARG_UNDEFINES}
            COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
            ARCH_DEFINES ${ARG_ARCH_DEFINES}
            ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS}
        )
        aros_apply_link_options(${ARG_MMAKE_ID} ${ARG_LINK_OPTIONS})
        if(ARG_LIBS)
            aros_link_libraries(${ARG_MMAKE_ID} ${ARG_LIBS})
        endif()
    endif()
endfunction()

# Macro: aros_add_datatype
function(aros_add_datatype)
    aros_add_library(${ARGN}
        DEFAULT_MODTYPE datatype
        DEFAULT_INSTALL_DIR "${AROS_DATATYPES_DIR}"
        DEFAULT_MODSUFFIX "datatype")
endfunction()

# Macro: aros_add_gadget
function(aros_add_gadget)
    aros_add_library(${ARGN}
        DEFAULT_MODTYPE gadget
        DEFAULT_INSTALL_DIR "${AROS_GADGETS_DIR}"
        DEFAULT_MODSUFFIX "gadget")
endfunction()

# Macro: aros_add_mcc
function(aros_add_mcc)
    aros_add_library(${ARGN}
        DEFAULT_MODTYPE mcc
        DEFAULT_INSTALL_DIR "${AROS_ZUNE_CLASSES_DIR}"
        DEFAULT_MODSUFFIX "mcc")
endfunction()

# A generated-source marker emitted by the transpiler has this form:
#
#   @AROS_GENMODULE|<normal|rel>|<components>|<module>|<modtype>|<config>
#
# Components is a comma-separated subset of
# stackstubs,regcallstubs,autoinit,getlibbase.  The marker stays in
# TargetDefinition's ordinary C source lane, avoiding a target-name allowlist
# or a second, parallel target model.  It is replaced here with the explicit
# output manifest before add_library() sees it.
function(_aros_genmodule_linklib_sources
        out_sources out_target out_include_dir out_config directory marker)
    string(REPLACE "|" ";" _fields "${marker}")
    list(LENGTH _fields _field_count)
    if(NOT _field_count EQUAL 6)
        message(FATAL_ERROR
            "invalid genmodule linklib source marker '${marker}'")
    endif()
    list(GET _fields 0 _tag)
    list(GET _fields 1 _variant)
    list(GET _fields 2 _component_string)
    list(GET _fields 3 _module)
    list(GET _fields 4 _modtype)
    list(GET _fields 5 _config_arg)
    if(NOT "${_tag}" STREQUAL "@AROS_GENMODULE")
        message(FATAL_ERROR "invalid genmodule linklib tag '${_tag}'")
    endif()
    if(NOT "${_variant}" STREQUAL "normal" AND
       NOT "${_variant}" STREQUAL "rel" AND
       NOT "${_variant}" STREQUAL "all")
        message(FATAL_ERROR
            "invalid genmodule linklib variant '${_variant}' in '${marker}'")
    endif()
    if(IS_ABSOLUTE "${_config_arg}")
        set(_config "${_config_arg}")
    else()
        set(_config "${directory}/${_config_arg}")
    endif()
    cmake_path(NORMAL_PATH _config)

    string(SHA256 _signature "${_config}|${_module}|${_modtype}")
    string(SUBSTRING "${_signature}" 0 16 _short_hash)
    set(_root "${CMAKE_BINARY_DIR}/genmodule/linklibs/${_short_hash}")
    set(_gen_dir "${_root}/gen")
    set(_stub_dir "${_root}/stubs")
    set(_include_dir "${_root}/include")
    set(_write_target "aros-genmodule-linklib-${_short_hash}")

    set(_include_rel
        "clib/${_module}_protos.h"
        "inline/${_module}.h"
        "defines/${_module}.h"
        "defines/${_module}_LVO.h"
        "proto/${_module}.h")
    set(_private_headers "")
    foreach(_rel IN LISTS _include_rel)
        list(APPEND _private_headers "${_include_dir}/${_rel}")
    endforeach()
    set(_private_include_dirs
        "${_include_dir}/clib" "${_include_dir}/inline"
        "${_include_dir}/defines" "${_include_dir}/proto"
        "${_include_dir}/interface")

    aros_genmodule_writefiles_manifest(_gm_linklib
        CONFIG "${_config}"
        MODULE "${_module}"
        MODTYPE "${_modtype}"
        GEN_DIR "${_gen_dir}"
        STUB_DIR "${_stub_dir}")

    if(NOT TARGET "${_write_target}")
        if(NOT AROS_HOST_GENMODULE)
            message(FATAL_ERROR
                "${marker}: legacy genmodule host tool was not registered")
        endif()
        add_custom_command(
            OUTPUT ${_private_headers} ${_gm_linklib_ALL_OUTPUTS}
            COMMAND "${CMAKE_COMMAND}" -E make_directory
                "${_gen_dir}" "${_stub_dir}" "${_include_dir}"
                ${_private_include_dirs}
            # A same-named public header can describe a different declaration
            # (posixc_lfa.conf versus posixc.conf is the concrete case).  Keep
            # the exact declaration private, just as module ABI targets do.
            COMMAND "${AROS_HOST_GENMODULE}" -c "${_config}"
                -d "${_include_dir}"
                writeincludes "${_module}" "${_modtype}"
            COMMAND "${AROS_HOST_GENMODULE}" -c "${_config}"
                -d "${_gen_dir}" -l "${_stub_dir}"
                writefiles "${_module}" "${_modtype}"
            DEPENDS "${AROS_HOST_GENMODULE}" "${_config}"
            COMMENT "Generating ${_module}.${_modtype} client-link sources"
            VERBATIM)
        add_custom_target("${_write_target}"
            DEPENDS ${_private_headers} ${_gm_linklib_ALL_OUTPUTS})
    endif()

    if("${_variant}" STREQUAL "normal")
        set(_prefix _gm_linklib_NORMAL)
    else()
        set(_prefix _gm_linklib_REL)
    endif()
    string(REPLACE "," ";" _components "${_component_string}")
    set(_selected "")
    foreach(_component IN LISTS _components)
        if("${_component}" STREQUAL "stackstubs")
            list(APPEND _selected ${${_prefix}_STACK_STUBS})
        elseif("${_component}" STREQUAL "regcallstubs")
            list(APPEND _selected ${${_prefix}_REGCALL_STUBS})
        elseif("${_component}" STREQUAL "autoinit")
            list(APPEND _selected ${${_prefix}_AUTOINIT})
        elseif("${_component}" STREQUAL "getlibbase")
            list(APPEND _selected ${${_prefix}_GETLIBBASE})
        else()
            message(FATAL_ERROR
                "unknown genmodule linklib component '${_component}' in '${marker}'")
        endif()
    endforeach()
    list(REMOVE_DUPLICATES _selected)
    # A source-owned standalone writefiles endpoint owns the entire manifest,
    # rather than one client archive's subset. It shares the same writer with
    # normal and relative consumers, so Ninja never gets duplicate producers.
    if("${_variant}" STREQUAL "all")
        set(_selected "${_gm_linklib_ALL_OUTPUTS}")
    endif()
    if(NOT _selected AND NOT "${_variant}" STREQUAL "all")
        message(FATAL_ERROR
            "genmodule linklib marker '${marker}' selected no generated sources")
    endif()

    if(_selected)
        set_source_files_properties(${_selected} PROPERTIES GENERATED TRUE)
    endif()
    set(${out_sources} "${_selected}" PARENT_SCOPE)
    set(${out_target} "${_write_target}" PARENT_SCOPE)
    set(${out_include_dir} "${_include_dir}" PARENT_SCOPE)
    set(${out_config} "${_config}" PARENT_SCOPE)
endfunction()

# Resolve one explicit `%build_linklib libdir=` output. Private archives must
# stay under this configuration's build tree; an absolute host path or parent
# traversal is never a valid generated-build destination.
function(_aros_validate_linklib_output_directory out_var owner requested)
    string(FIND "${requested}" ";" _has_semicolon)
    string(FIND "${requested}" "$" _has_dollar)
    string(FIND "${requested}" "\\" _has_backslash)
    if(NOT _has_semicolon EQUAL -1 OR
       NOT _has_dollar EQUAL -1 OR
       NOT _has_backslash EQUAL -1)
        message(FATAL_ERROR
            "${owner}: private linklib output contains unsafe syntax: ${requested}")
    endif()
    cmake_path(ABSOLUTE_PATH CMAKE_BINARY_DIR
        NORMALIZE OUTPUT_VARIABLE _binary_root)
    set(_requested "${requested}")
    cmake_path(ABSOLUTE_PATH _requested
        BASE_DIRECTORY "${_binary_root}" NORMALIZE OUTPUT_VARIABLE _output)
    cmake_path(IS_PREFIX _binary_root "${_output}" NORMALIZE _inside_build)
    if(NOT _inside_build OR _output STREQUAL _binary_root)
        message(FATAL_ERROR
            "${owner}: private linklib output escapes the build tree: ${_output}")
    endif()
    set(${out_var} "${_output}" PARENT_SCOPE)
endfunction()

# Reserve the complete archive path before creating its target. CMake normally
# notices duplicate outputs only when the backend is generated, and the error
# can depend on declaration order. A stable ownership check reports both
# MetaMake declarations at configure time instead.
function(_aros_claim_linklib_archive owner output_dir output_name)
    set(_archive
        "${output_dir}/${CMAKE_STATIC_LIBRARY_PREFIX}${output_name}${CMAKE_STATIC_LIBRARY_SUFFIX}")
    cmake_path(NORMAL_PATH _archive)
    string(TOLOWER "${_archive}" _archive_identity)
    string(SHA256 _archive_key "${_archive_identity}")
    get_property(_previous_owner GLOBAL PROPERTY
        "AROS_LINKLIB_ARCHIVE_OWNER_${_archive_key}")
    if(_previous_owner AND NOT _previous_owner STREQUAL owner)
        message(FATAL_ERROR
            "${owner}: ${_archive} is already owned by ${_previous_owner}")
    endif()
    get_property(_previous_file_owner GLOBAL PROPERTY
        "AROS_SDK_FILE_COPY_OUTPUT_${_archive_key}")
    if(_previous_file_owner AND NOT _previous_file_owner STREQUAL owner)
        message(FATAL_ERROR
            "${owner}: ${_archive} is already owned by ${_previous_file_owner}")
    endif()
    set_property(GLOBAL PROPERTY
        "AROS_LINKLIB_ARCHIVE_OWNER_${_archive_key}" "${owner}")
    set_property(GLOBAL PROPERTY
        "AROS_SDK_FILE_COPY_OUTPUT_${_archive_key}" "${owner}")
endfunction()

# Macro: aros_add_linklib
function(aros_add_linklib)
    set(options CANONICAL_OUTPUT EMPTY_ARCHIVE VARIANT_32BIT HOST_COMPILER)
    set(oneValueArgs TARGET MMAKE_ID DIRECTORY OUTPUT_DIR)
    set(multiValueArgs SOURCES CXX_SOURCES OBJC_SOURCES ASM_SOURCES
        LIBS USELIBS INCLUDES ARCH_INCLUDES
        DEFINES UNDEFINES COMPILE_OPTIONS ARCH_SOURCES
        ARCH_DEFINES ARCH_COMPILE_OPTIONS LINK_OPTIONS)
    # PARSE_ARGV preserves semicolons inside quoted values so the private
    # output validator can reject them instead of silently seeing only the
    # first list element.
    cmake_parse_arguments(PARSE_ARGV 0 ARG
        "${options}" "${oneValueArgs}" "${multiValueArgs}")

    if(ARG_UNPARSED_ARGUMENTS)
        message(FATAL_ERROR
            "${ARG_MMAKE_ID}: aros_add_linklib contains unsafe syntax or unknown arguments: ${ARG_UNPARSED_ARGUMENTS}")
    endif()
    if(ARG_KEYWORDS_MISSING_VALUES)
        message(FATAL_ERROR
            "${ARG_MMAKE_ID}: aros_add_linklib has missing values: ${ARG_KEYWORDS_MISSING_VALUES}")
    endif()

    if(ARG_HOST_COMPILER)
        if(ARG_OUTPUT_DIR OR ARG_CANONICAL_OUTPUT OR ARG_EMPTY_ARCHIVE OR ARG_VARIANT_32BIT)
            message(FATAL_ERROR "${ARG_MMAKE_ID}: target archive options on a native library")
        endif()
        _aros_add_host_target(HOST_ARCHIVE ${ARGN})
        return()
    endif()

    if(ARG_CANONICAL_OUTPUT AND ARG_OUTPUT_DIR)
        message(FATAL_ERROR
            "${ARG_MMAKE_ID}: CANONICAL_OUTPUT and OUTPUT_DIR are mutually exclusive")
    endif()
    if(ARG_EMPTY_ARCHIVE AND
       (ARG_SOURCES OR ARG_CXX_SOURCES OR ARG_OBJC_SOURCES OR
        ARG_ASM_SOURCES OR ARG_ARCH_SOURCES))
        message(FATAL_ERROR
            "${ARG_MMAKE_ID}: EMPTY_ARCHIVE cannot carry source inputs")
    endif()
    if(ARG_EMPTY_ARCHIVE AND NOT ARG_OUTPUT_DIR)
        message(FATAL_ERROR
            "${ARG_MMAKE_ID}: EMPTY_ARCHIVE requires an explicit private OUTPUT_DIR")
    endif()
    set(_private_output_dir "")
    if(ARG_OUTPUT_DIR)
        if(NOT ARG_TARGET OR NOT ARG_TARGET MATCHES "^[A-Za-z0-9_.+-]+$")
            message(FATAL_ERROR
                "${ARG_MMAKE_ID}: private linklib output requires a literal archive name")
        endif()
        _aros_validate_linklib_output_directory(
            _private_output_dir "${ARG_MMAKE_ID}" "${ARG_OUTPUT_DIR}")
    endif()

    set(_ordinary_c_sources "")
    set(_genmodule_sources "")
    set(_genmodule_targets "")
    set(_genmodule_include_dirs "")
    set(_genmodule_configs "")
    foreach(_source IN LISTS ARG_SOURCES)
        if(_source MATCHES "^@AROS_GENMODULE\\|")
            _aros_genmodule_linklib_sources(
                _marker_sources _marker_target _marker_include_dir _marker_config
                "${ARG_DIRECTORY}" "${_source}")
            list(APPEND _genmodule_sources ${_marker_sources})
            list(APPEND _genmodule_targets "${_marker_target}")
            list(APPEND _genmodule_include_dirs "${_marker_include_dir}")
            list(APPEND _genmodule_configs "${_marker_config}")
        else()
            list(APPEND _ordinary_c_sources "${_source}")
        endif()
    endforeach()
    list(REMOVE_DUPLICATES _genmodule_sources)
    list(REMOVE_DUPLICATES _genmodule_targets)
    list(REMOVE_DUPLICATES _genmodule_include_dirs)
    list(REMOVE_DUPLICATES _genmodule_configs)

    if((NOT ARG_EMPTY_ARCHIVE AND
        NOT _ordinary_c_sources AND NOT _genmodule_sources AND
        NOT ARG_CXX_SOURCES AND
        NOT ARG_OBJC_SOURCES AND NOT ARG_ASM_SOURCES AND
        NOT ARG_ARCH_SOURCES) OR
       NOT ARG_MMAKE_ID)
        return()
    endif()

    if(ARG_EMPTY_ARCHIVE)
        # A HEADER_FILE_ONLY source makes this a normal, linkable CMake static
        # library while contributing no object to its archiver invocation.
        # file(GENERATE) keeps the anchor stable across reconfiguration and the
        # hashed name cannot collide with another MetaMake owner.
        string(SHA256 _empty_anchor_key "${ARG_MMAKE_ID}")
        set(_empty_anchor_dir
            "${CMAKE_CURRENT_BINARY_DIR}/CMakeFiles/aros-empty-linklibs")
        file(MAKE_DIRECTORY "${_empty_anchor_dir}")
        set(_empty_anchor "${_empty_anchor_dir}/${_empty_anchor_key}.h")
        file(GENERATE OUTPUT "${_empty_anchor}"
            CONTENT "/* Intentionally empty archive: ${ARG_MMAKE_ID}. */\n")
        set_source_files_properties("${_empty_anchor}" PROPERTIES
            GENERATED TRUE
            HEADER_FILE_ONLY TRUE)
        set(RESOLVED_SOURCES "${_empty_anchor}")
    else()
        aros_resolve_source_lanes(RESOLVED_SOURCES "${ARG_DIRECTORY}"
            MMAKE_ID "${ARG_MMAKE_ID}"
            SOURCES ${_ordinary_c_sources}
            CXX_SOURCES ${ARG_CXX_SOURCES}
            OBJC_SOURCES ${ARG_OBJC_SOURCES}
            ASM_SOURCES ${ARG_ASM_SOURCES})
        list(APPEND RESOLVED_SOURCES ${_genmodule_sources})
        if(ARG_ARCH_SOURCES)
            aros_resolve_arch_sources(_ARCH_RESOLVED _ARCH_DROPPED "${ARG_DIRECTORY}"
                SOURCES ${RESOLVED_SOURCES}
                ARCH_SOURCES ${ARG_ARCH_SOURCES}
            )
            if(_ARCH_RESOLVED)
                set(RESOLVED_SOURCES "${_ARCH_RESOLVED}")
                list(REMOVE_ITEM RESOLVED_SOURCES "")
            endif()
        endif()
    endif()
    aros_report_empty_concrete_target(
        MMAKE_ID "${ARG_MMAKE_ID}"
        DIRECTORY "${ARG_DIRECTORY}"
        RESOLVED_SOURCES ${RESOLVED_SOURCES}
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES}
        ARCH_SOURCES ${ARG_ARCH_SOURCES})
    aros_mark_preprocessed_asm(${RESOLVED_SOURCES})

    if(RESOLVED_SOURCES)
        if(ARG_CANONICAL_OUTPUT)
            _aros_claim_linklib_archive(
                "${ARG_MMAKE_ID}" "${AROS_DEVELOPER_LIB_DIR}" "${ARG_TARGET}")
        elseif(_private_output_dir)
            _aros_claim_linklib_archive(
                "${ARG_MMAKE_ID}" "${_private_output_dir}" "${ARG_TARGET}")
        endif()
        add_library(${ARG_MMAKE_ID} STATIC ${RESOLVED_SOURCES})
        # Native inventories identify required units, but only a registered
        # producer can supply one. Neither a partial archive nor a stale file
        # from a previous build satisfies this contract. Gate only the consumer.
        set(_generated_root "${AROS_BUILD_DIR}/gen")
        foreach(_stem IN LISTS _ordinary_c_sources)
            cmake_path(IS_PREFIX _generated_root "${_stem}" NORMALIZE _in_gen)
            if(NOT _in_gen)
                continue()
            endif()
            if(NOT _stem MATCHES "[.]c$")
                string(APPEND _stem ".c")
            endif()
            get_source_file_property(_generated "${_stem}" GENERATED)
            if(NOT _generated OR NOT _stem IN_LIST RESOLVED_SOURCES)
                set(_guard "${ARG_MMAKE_ID}-missing-generator")
                add_custom_target("${_guard}"
                    COMMAND "${CMAKE_COMMAND}" -E echo
                        "${ARG_MMAKE_ID}: missing CMake producer for ${_stem}"
                    COMMAND "${CMAKE_COMMAND}" -E false VERBATIM)
                add_dependencies("${ARG_MMAKE_ID}" "${_guard}")
                break()
            endif()
        endforeach()
        # Both default and explicitly canonical implementations can own
        # the SDK archive shared with a renamed client. Private and lib32
        # implementations must never be redirected to it.
        if(NOT ARG_VARIANT_32BIT AND NOT _private_output_dir)
            set_property(TARGET "${ARG_MMAKE_ID}" PROPERTY AROS_DEFAULT_ARCHIVE "${ARG_TARGET}")
        endif()
        set_target_properties(${ARG_MMAKE_ID} PROPERTIES LINKER_LANGUAGE C)
        if(ARG_VARIANT_32BIT)
            aros_apply_32bit_isa("${ARG_MMAKE_ID}")
        endif()

        # Existing linklibs may target a host cross-tools directory, a private
        # bootstrap directory or lib32, and several deliberately share one
        # libname.  Move an archive to the public target SDK only when the
        # transpiler proved this declaration uses the default target compiler,
        # default libdir and selected native SDK ownership, or a canonical
        # consumer/fetch-owned archive contract.  The shared output registry
        # rejects two declarations claiming the same public archive path.
        if(ARG_CANONICAL_OUTPUT)
            set_target_properties(${ARG_MMAKE_ID} PROPERTIES
                OUTPUT_NAME "${ARG_TARGET}"
                ARCHIVE_OUTPUT_DIRECTORY "${AROS_DEVELOPER_LIB_DIR}")
        elseif(_private_output_dir)
            set_target_properties(${ARG_MMAKE_ID} PROPERTIES
                OUTPUT_NAME "${ARG_TARGET}"
                ARCHIVE_OUTPUT_DIRECTORY "${_private_output_dir}")
        endif()
        if(_genmodule_sources)
            # The target compiler's specs search the POSIX and standard-C
            # namespaces in this order before the common SDK root.  Clang's
            # bare-metal driver has no installed AROS specs, so reproduce that
            # ordering for these generated client sources explicitly.
            target_include_directories(${ARG_MMAKE_ID} BEFORE PRIVATE
                ${_genmodule_include_dirs}
                ${AROS_CLIENT_HEADER_PATHS})
            _aros_add_genmodule_quote_dirs(${ARG_MMAKE_ID}
                ${_genmodule_include_dirs})
            add_dependencies(${ARG_MMAKE_ID} ${_genmodule_targets})
            foreach(_config IN LISTS _genmodule_configs)
                _aros_add_genmodule_config_header_dependencies(
                    "${ARG_MMAKE_ID}" "${_config}")
            endforeach()
        endif()
        aros_gate_arch(${ARG_MMAKE_ID} "${ARG_DIRECTORY}")
        aros_apply_includes(${ARG_MMAKE_ID}
            MODULE_DIR "${ARG_DIRECTORY}"
            INCLUDES ${ARG_INCLUDES}
            ARCH_INCLUDES ${ARG_ARCH_INCLUDES}
        )
        aros_apply_flags(${ARG_MMAKE_ID}
            DEFINES ${ARG_DEFINES}
            UNDEFINES ${ARG_UNDEFINES}
            COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
            ARCH_DEFINES ${ARG_ARCH_DEFINES}
            ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS}
        )
    endif()
endfunction()

# Host libraries are separate from target library providers, even when both
# publish the same basename. Consumers use the declared archive path directly.
function(_aros_register_host_library provider owner name products headers includes group)
    set_target_properties("${provider}" PROPERTIES
        AROS_HOST_LIBRARY_PROVIDER TRUE
        AROS_HOST_LIBRARY_BUILD_TARGET "${owner}"
        AROS_HOST_LIBRARY_NAME "${name}"
        AROS_HOST_LIBRARY_PRODUCTS "${products}"
        AROS_HOST_LIBRARY_HEADERS "${headers}"
        AROS_HOST_LIBRARY_INCLUDE_DIRS "${includes}"
        AROS_HOST_LIBRARY_GROUP "${group}")
endfunction()

function(_aros_archive_host_objects target name)
    if(NOT name MATCHES "^[A-Za-z0-9_][A-Za-z0-9_.+-]*$")
        message(FATAL_ERROR "${target}: invalid native library basename '${name}'")
    endif()
    find_program(AROS_HOST_AR NAMES ar llvm-ar REQUIRED NO_CMAKE_FIND_ROOT_PATH)
    set(_dir "${AROS_HOST_TOOL_DIR}/lib")
    set(_archive "${_dir}/lib${name}.a")
    # Start from an empty archive so a source removed between runs cannot
    # leave a stale member. Publish only after the archiver has succeeded.
    add_custom_command(
        OUTPUT "${_archive}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${_dir}"
        COMMAND "${CMAKE_COMMAND}" -E rm -f "${_archive}.tmp"
        COMMAND "${AROS_HOST_AR}" rcs "${_archive}.tmp" ${ARGN}
        COMMAND "${CMAKE_COMMAND}" -E rename "${_archive}.tmp" "${_archive}"
        DEPENDS ${ARGN} "${AROS_HOST_AR}"
        COMMENT "Archiving native host library ${target}"
        VERBATIM)
    add_custom_target("${target}" DEPENDS "${_archive}")
    _aros_register_host_library("${target}" "${target}" "${name}" "${_archive}" "" "" "")
endfunction()

# Both native products share host-only compiler, flag and dependency handling.
# CMake's built-in executable and archive rules inherit the cross toolchain.
function(_aros_add_host_target)
    set(options ALWAYS_CXX_LINK NO_STARTUP DETACH HOST_COMPILER HOST_ARCHIVE)
    set(oneValueArgs TARGET MMAKE_ID DIRECTORY INSTALL_DIR)
    set(multiValueArgs SOURCES CXX_SOURCES OBJC_SOURCES ASM_SOURCES
        LIBS USELIBS EXTERNAL_USELIBS HOST_LIBS INCLUDES ARCH_INCLUDES
        DEFINES UNDEFINES COMPILE_OPTIONS ARCH_SOURCES
        ARCH_DEFINES ARCH_COMPILE_OPTIONS LINK_OPTIONS
        DRIVER_LINK_OPTIONS ISA_LINK_OPTIONS HOST_LINK_OPTIONS)
    cmake_parse_arguments(HP "${options}" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if(HP_UNPARSED_ARGUMENTS OR HP_KEYWORDS_MISSING_VALUES)
        message(FATAL_ERROR
            "_aros_add_host_target: malformed arguments: "
            "${HP_UNPARSED_ARGUMENTS}${HP_KEYWORDS_MISSING_VALUES}")
    endif()
    if(NOT HP_MMAKE_ID OR NOT HP_TARGET)
        message(FATAL_ERROR "_aros_add_host_target: TARGET and MMAKE_ID are required")
    endif()
    if(TARGET "${HP_MMAKE_ID}")
        message(FATAL_ERROR "_aros_add_host_target: duplicate target ${HP_MMAKE_ID}")
    endif()
    if(HP_DETACH)
        message(FATAL_ERROR
            "${HP_MMAKE_ID}: detach=yes is not supported for native host programs")
    endif()
    if(HP_EXTERNAL_USELIBS)
        message(FATAL_ERROR
            "${HP_MMAKE_ID}: unresolved use libraries cannot be linked by a native host program")
    endif()
    if(NOT AROS_HOST_CC OR NOT EXISTS "${AROS_HOST_CC}")
        message(FATAL_ERROR "${HP_MMAKE_ID}: native host C compiler is unavailable")
    endif()

    set(_host_library_products "")
    set(_host_library_headers "")
    set(_host_library_include_dirs "")
    set(_host_library_build_targets "")
    set(_host_library_names "")
    foreach(_provider IN LISTS HP_LIBS)
        if(NOT TARGET "${_provider}")
            message(FATAL_ERROR
                "${HP_MMAKE_ID}: host library provider target is missing: ${_provider}")
        endif()
        get_target_property(_is_host_provider "${_provider}"
            AROS_HOST_LIBRARY_PROVIDER)
        if(NOT _is_host_provider)
            message(FATAL_ERROR
                "${HP_MMAKE_ID}: ${_provider} is not a native host-library provider")
        endif()
        get_target_property(_provider_group "${_provider}" AROS_HOST_LIBRARY_GROUP)
        if(_provider_group)
            message(FATAL_ERROR
                "${HP_MMAKE_ID}: native host library groups are unsupported: ${_provider}")
        endif()
        get_target_property(_provider_products "${_provider}"
            AROS_HOST_LIBRARY_PRODUCTS)
        get_target_property(_provider_headers "${_provider}"
            AROS_HOST_LIBRARY_HEADERS)
        get_target_property(_provider_includes "${_provider}"
            AROS_HOST_LIBRARY_INCLUDE_DIRS)
        get_target_property(_provider_name "${_provider}"
            AROS_HOST_LIBRARY_NAME)
        get_target_property(_provider_build_target "${_provider}"
            AROS_HOST_LIBRARY_BUILD_TARGET)
        if(NOT _provider_products OR NOT _provider_name OR
           NOT _provider_build_target OR NOT TARGET "${_provider_build_target}")
            message(FATAL_ERROR
                "${HP_MMAKE_ID}: ${_provider} has an incomplete native host-library contract")
        endif()
        list(APPEND _host_library_products ${_provider_products})
        list(APPEND _host_library_headers ${_provider_headers})
        list(APPEND _host_library_include_dirs ${_provider_includes})
        list(APPEND _host_library_names "${_provider_name}")
        list(APPEND _host_library_build_targets "${_provider_build_target}")
    endforeach()
    foreach(_name IN LISTS HP_USELIBS)
        if(NOT _name IN_LIST _host_library_names)
            message(FATAL_ERROR
                "${HP_MMAKE_ID}: use library ${_name} has no native host-library provider")
        endif()
    endforeach()
    list(REMOVE_DUPLICATES _host_library_products)
    list(REMOVE_DUPLICATES _host_library_headers)
    list(REMOVE_DUPLICATES _host_library_include_dirs)
    list(REMOVE_DUPLICATES _host_library_build_targets)

    aros_resolve_source_lanes(_resolved_sources "${HP_DIRECTORY}"
        MMAKE_ID "${HP_MMAKE_ID}"
        OUT_C _host_c_sources
        OUT_CXX _host_cxx_sources
        OUT_OBJC _host_objc_sources
        OUT_ASM _host_asm_sources
        SOURCES ${HP_SOURCES}
        CXX_SOURCES ${HP_CXX_SOURCES}
        OBJC_SOURCES ${HP_OBJC_SOURCES}
        ASM_SOURCES ${HP_ASM_SOURCES})
    if(HP_ARCH_SOURCES)
        aros_resolve_arch_sources(_resolved_sources _dropped_sources
            "${HP_DIRECTORY}"
            SOURCES ${_resolved_sources}
            ARCH_SOURCES ${HP_ARCH_SOURCES})
    endif()
    aros_report_empty_concrete_target(
        MMAKE_ID "${HP_MMAKE_ID}"
        DIRECTORY "${HP_DIRECTORY}"
        RESOLVED_SOURCES ${_resolved_sources}
        SOURCES ${HP_SOURCES}
        CXX_SOURCES ${HP_CXX_SOURCES}
        OBJC_SOURCES ${HP_OBJC_SOURCES}
        ASM_SOURCES ${HP_ASM_SOURCES}
        ARCH_SOURCES ${HP_ARCH_SOURCES})
    if(NOT _resolved_sources)
        return()
    endif()

    # Architecture replacements use the same object basename as the generic
    # source they replace. Retain that source's language lane even when the
    # architecture file has a different extension.
    foreach(_lane IN ITEMS C CXX OBJC ASM)
        string(TOLOWER "${_lane}" _lower_lane)
        set(_lane_sources_var "_host_${_lower_lane}_sources")
        foreach(_source IN LISTS ${_lane_sources_var})
            get_filename_component(_source_stem "${_source}" NAME_WE)
            if(NOT _source_stem IN_LIST _dropped_sources)
                continue()
            endif()
            string(SHA256 _lane_key "${_source_stem}")
            set(_lane_var "_aros_host_arch_override_lane_${_lane_key}")
            if(DEFINED ${_lane_var})
                set(_existing_lane "${${_lane_var}}")
                if(NOT "${_existing_lane}" STREQUAL "${_lane}")
                    message(FATAL_ERROR
                        "${HP_MMAKE_ID}: architecture source ${_source_stem} "
                        "replaces sources from multiple language lanes")
                endif()
            else()
                set(${_lane_var} "${_lane}")
            endif()
        endforeach()
    endforeach()

    # Rebuild the language lanes from the final source list, retaining explicit
    # source properties and the generic lane for architecture replacements.
    set(_host_cxx_extensions ".cpp" ".cxx" ".cc" ".c++" ".C")
    set(_host_objc_extensions ".m" ".mm" ".M")
    set(_host_asm_extensions ".s" ".S" ".asm")
    set(_host_c_sources "")
    set(_host_cxx_sources "")
    set(_host_objc_sources "")
    set(_host_asm_sources "")
    foreach(_source IN LISTS _resolved_sources)
        get_filename_component(_source_stem "${_source}" NAME_WE)
        string(SHA256 _lane_key "${_source_stem}")
        set(_lane_var "_aros_host_arch_override_lane_${_lane_key}")
        if(DEFINED ${_lane_var})
            set(_language "${${_lane_var}}")
        else()
            get_source_file_property(_language "${_source}" LANGUAGE)
            if(NOT _language OR _language STREQUAL "NOTFOUND")
                get_filename_component(_extension "${_source}" EXT)
                if(_extension IN_LIST _host_cxx_extensions)
                    set(_language CXX)
                elseif(_extension IN_LIST _host_objc_extensions)
                    set(_language OBJC)
                elseif(_extension IN_LIST _host_asm_extensions)
                    set(_language ASM)
                else()
                    set(_language C)
                endif()
            endif()
        endif()
        if(_language STREQUAL "CXX")
            list(APPEND _host_cxx_sources "${_source}")
        elseif(_language STREQUAL "OBJC")
            list(APPEND _host_objc_sources "${_source}")
        elseif(_language STREQUAL "ASM")
            list(APPEND _host_asm_sources "${_source}")
        else()
            list(APPEND _host_c_sources "${_source}")
        endif()
    endforeach()

    set(_host_cxx_compiler "")
    if(HP_ALWAYS_CXX_LINK OR _host_cxx_sources)
        aros_resolve_host_cxx(_host_cxx_compiler)
        if(NOT _host_cxx_compiler OR NOT EXISTS "${_host_cxx_compiler}")
            message(FATAL_ERROR
                "${HP_MMAKE_ID}: native host C++ compiler is unavailable")
        endif()
    endif()

    set(_host_include_flags "")
    set(_host_quote_flags "")
    set(_host_includes "")
    foreach(_pair IN LISTS HP_ARCH_INCLUDES)
        string(FIND "${_pair}" "|" _separator)
        if(_separator LESS 0)
            continue()
        endif()
        string(SUBSTRING "${_pair}" 0 ${_separator} _tag)
        math(EXPR _path_start "${_separator} + 1")
        string(SUBSTRING "${_pair}" ${_path_start} -1 _path)
        if(_tag IN_LIST AROS_ARCH_INCLUDE_TAGS)
            list(APPEND _host_includes "${_path}")
        endif()
    endforeach()
    foreach(_include IN LISTS _host_includes HP_INCLUDES _host_library_include_dirs)
        # AROS headers supplement the host libc. The generated namespace also
        # relies on architecture headers that only exist in the SDK root.
        if(_include STREQUAL AROS_GENINC_DIR OR _include STREQUAL AROS_SDK_INCLUDE_DIR)
            list(APPEND _host_include_flags "-idirafter${AROS_SDK_INCLUDE_DIR}")
            if(_include STREQUAL AROS_GENINC_DIR)
                list(APPEND _host_include_flags "-idirafter${AROS_GENINC_DIR}")
            endif()
        else()
            list(APPEND _host_include_flags "-I${_include}")
            list(APPEND _host_quote_flags "-iquote${_include}")
        endif()
    endforeach()
    if(IS_DIRECTORY "${HP_DIRECTORY}")
        list(APPEND _host_quote_flags "-iquote${HP_DIRECTORY}")
    endif()
    file(RELATIVE_PATH _module_rel "${AROS_SOURCE_DIR}" "${HP_DIRECTORY}")
    if(_module_rel AND NOT _module_rel MATCHES "^[.][.]")
        list(APPEND _host_quote_flags "-iquote${CMAKE_BINARY_DIR}/gen/${_module_rel}")
    endif()
    list(REMOVE_DUPLICATES _host_include_flags)
    list(REMOVE_DUPLICATES _host_quote_flags)

    set(_host_common_flags ${AROS_HOST_CPPFLAGS})
    foreach(_define IN LISTS HP_DEFINES)
        list(APPEND _host_common_flags "-D${_define}")
    endforeach()
    foreach(_undefine IN LISTS HP_UNDEFINES)
        list(APPEND _host_common_flags "-U${_undefine}")
    endforeach()
    list(APPEND _host_common_flags ${_host_include_flags} ${_host_quote_flags}
        ${HP_COMPILE_OPTIONS})
    foreach(_pair IN LISTS HP_ARCH_DEFINES)
        string(REPLACE "|" ";" _fields "${_pair}")
        list(LENGTH _fields _field_count)
        if(_field_count EQUAL 2)
            list(GET _fields 0 _tag)
            list(GET _fields 1 _define)
            if(_tag IN_LIST AROS_ARCH_INCLUDE_TAGS)
                list(APPEND _host_common_flags "-D${_define}")
            endif()
        endif()
    endforeach()
    foreach(_pair IN LISTS HP_ARCH_COMPILE_OPTIONS)
        string(REPLACE "|" ";" _fields "${_pair}")
        list(LENGTH _fields _field_count)
        if(_field_count EQUAL 2)
            list(GET _fields 0 _tag)
            list(GET _fields 1 _option)
            if(_tag IN_LIST AROS_ARCH_INCLUDE_TAGS)
                list(APPEND _host_common_flags "${_option}")
            endif()
        endif()
    endforeach()

    set(_host_warning_flags "")
    if(CMAKE_COMPILE_WARNING_AS_ERROR)
        # AROS_HOST_*FLAGS may be customized. Remove a blanket warning
        # suppressor when the standard CMake setting requests warnings as
        # errors, then apply the host compiler equivalent explicitly.
        list(REMOVE_ITEM _host_common_flags "-w")
        set(_host_warning_flags -Werror)
    endif()

    set(_object_dir "${CMAKE_BINARY_DIR}/CMakeFiles/aros-host-programs/${HP_MMAKE_ID}")
    set(_objects "")
    set(_source_index 0)
    foreach(_lane IN ITEMS C CXX OBJC ASM)
        if(_lane STREQUAL "C")
            set(_lane_sources ${_host_c_sources})
            set(_compiler "${AROS_HOST_CC}")
            set(_host_lane_flags ${AROS_HOST_CFLAGS})
            set(_host_language_flags -x c)
        elseif(_lane STREQUAL "CXX")
            set(_lane_sources ${_host_cxx_sources})
            set(_compiler "${_host_cxx_compiler}")
            set(_host_lane_flags ${AROS_HOST_CXXFLAGS})
            set(_host_language_flags -x c++)
        elseif(_lane STREQUAL "OBJC")
            set(_lane_sources ${_host_objc_sources})
            if(AROS_HOST_OBJC)
                set(_compiler "${AROS_HOST_OBJC}")
            else()
                set(_compiler "${AROS_HOST_CC}")
            endif()
            set(_host_lane_flags ${AROS_HOST_CFLAGS})
            set(_host_language_flags "")
        else()
            set(_lane_sources ${_host_asm_sources})
            set(_compiler "${AROS_HOST_CC}")
            set(_host_lane_flags ${AROS_HOST_ASMFLAGS})
            set(_host_language_flags "")
        endif()
        foreach(_source IN LISTS _lane_sources)
            math(EXPR _source_index "${_source_index} + 1")
            set(_object "${_object_dir}/${_source_index}.o")
            get_source_file_property(_source_options "${_source}" COMPILE_OPTIONS)
            if(NOT _source_options OR _source_options STREQUAL "NOTFOUND")
                set(_source_options "")
            endif()
            if(CMAKE_COMPILE_WARNING_AS_ERROR)
                list(REMOVE_ITEM _host_lane_flags "-w")
                list(REMOVE_ITEM _source_options "-w")
            endif()
            _aros_host_compile_options(_resolved_options "${_lane}" "${_compiler}"
                ${_host_common_flags} ${_source_options})
            get_source_file_property(_source_quote "${_source}" AROS_ARCH_QUOTE_INCLUDE)
            set(_source_quote_flags "")
            if(_source_quote AND NOT _source_quote STREQUAL "NOTFOUND")
                list(APPEND _source_quote_flags "-iquote${_source_quote}")
            endif()
            # -idirafter makes SDK inputs system headers. -MD keeps them in
            # the depfile so a changed SDK header rebuilds its host consumers.
            add_custom_command(
                OUTPUT "${_object}"
                COMMAND "${CMAKE_COMMAND}" -E make_directory "${_object_dir}"
                COMMAND "${_compiler}" ${_host_lane_flags} ${_source_quote_flags}
                    ${_resolved_options}
                    -MD -MF "${_object}.d" -MQ "${_object}"
                    ${_host_language_flags} ${_host_warning_flags}
                    -c "${_source}" -o "${_object}"
                DEPENDS "${_source}" "${_compiler}" ${_host_library_headers}
                DEPFILE "${_object}.d"
                COMMENT "Compiling native host source for ${HP_MMAKE_ID}"
                VERBATIM)
            list(APPEND _objects "${_object}")
        endforeach()
    endforeach()

    if(NOT _objects)
        return()
    endif()
    if(HP_HOST_ARCHIVE)
        _aros_archive_host_objects("${HP_MMAKE_ID}" "${HP_TARGET}" ${_objects})
    else()
        aros_program_output_dir(_program_output_dir "${HP_DIRECTORY}"
            "${HP_INSTALL_DIR}")
        if(CMAKE_HOST_WIN32)
            set(_program_output "${_program_output_dir}/${HP_TARGET}.exe")
        else()
            set(_program_output "${_program_output_dir}/${HP_TARGET}")
        endif()
        if(HP_ALWAYS_CXX_LINK OR _host_cxx_sources)
            set(_linker "${_host_cxx_compiler}")
        else()
            set(_linker "${AROS_HOST_CC}")
        endif()
        set(_host_link_flags ${AROS_HOST_LDFLAGS} ${HP_HOST_LINK_OPTIONS})
        list(APPEND _host_link_flags ${HP_ISA_LINK_OPTIONS} ${HP_LINK_OPTIONS}
            ${HP_DRIVER_LINK_OPTIONS})
        foreach(_library IN LISTS HP_HOST_LIBS)
            list(APPEND _host_link_flags "-l${_library}")
        endforeach()
        # Upstream leaves it to the makefile to know which build machines have
        # iconv outside the C library. HostTools.cmake has asked the compiler.
        if(_host_iconv_ldflags)
            foreach(_source IN LISTS _resolved_sources)
                file(STRINGS "${_source}" _iconv LIMIT_COUNT 1
                    REGEX "^[ \t]*#[ \t]*include[ \t]*<iconv\\.h>")
                if(_iconv)
                    list(APPEND _host_link_flags ${_host_iconv_ldflags})
                    break()
                endif()
            endforeach()
        endif()
        add_custom_command(
            OUTPUT "${_program_output}"
            COMMAND "${CMAKE_COMMAND}" -E make_directory "${_program_output_dir}"
            COMMAND "${_linker}" ${_objects} ${_host_library_products}
                ${_host_link_flags} -o "${_program_output}"
            DEPENDS ${_objects} ${_host_library_products} ${_host_library_build_targets}
                "${_linker}"
            COMMENT "Linking native host program ${HP_MMAKE_ID}"
            VERBATIM)
        add_custom_target("${HP_MMAKE_ID}" DEPENDS "${_program_output}")
    endif()
    if(_host_library_build_targets)
        add_dependencies("${HP_MMAKE_ID}" ${_host_library_build_targets})
    endif()
    set_property(TARGET "${HP_MMAKE_ID}" PROPERTY
        AROS_HOST_TARGET_SOURCES "${_resolved_sources}")

    # Source-owned staged headers must finish before the independent compiler
    # commands. The later graph-wide pass adds owners declared after this target.
    _aros_collect_transitive_header_bindings(
        _header_owners _deferred_headers ${_resolved_sources})
    _aros_attach_bound_header_dependencies(
        "${HP_MMAKE_ID}" "${_header_owners}" "${_deferred_headers}")
endfunction()

# Macro: aros_add_program
function(aros_add_program)
    set(options ALWAYS_CXX_LINK NO_STARTUP DETACH HOST_COMPILER VARIANT_32BIT)
    set(oneValueArgs TARGET MMAKE_ID DIRECTORY INSTALL_DIR)
    set(multiValueArgs SOURCES CXX_SOURCES OBJC_SOURCES ASM_SOURCES
        LIBS USELIBS EXTERNAL_USELIBS HOST_LIBS INCLUDES ARCH_INCLUDES
        DEFINES UNDEFINES COMPILE_OPTIONS ARCH_SOURCES
        ARCH_DEFINES ARCH_COMPILE_OPTIONS LINK_OPTIONS
        DRIVER_LINK_OPTIONS ISA_LINK_OPTIONS HOST_LINK_OPTIONS)
    cmake_parse_arguments(ARG "${options}" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if(ARG_HOST_COMPILER)
        _aros_add_host_target(${ARGN})
        return()
    endif()

    if((NOT ARG_SOURCES AND NOT ARG_CXX_SOURCES AND
        NOT ARG_OBJC_SOURCES AND NOT ARG_ASM_SOURCES AND
        NOT ARG_ARCH_SOURCES) OR
       NOT ARG_MMAKE_ID)
        return()
    endif()

    aros_resolve_source_lanes(RESOLVED_SOURCES "${ARG_DIRECTORY}"
        MMAKE_ID "${ARG_MMAKE_ID}"
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES})
    if(ARG_ARCH_SOURCES)
        aros_resolve_arch_sources(_ARCH_RESOLVED _ARCH_DROPPED "${ARG_DIRECTORY}"
            SOURCES ${RESOLVED_SOURCES}
            ARCH_SOURCES ${ARG_ARCH_SOURCES}
        )
        if(_ARCH_RESOLVED)
            set(RESOLVED_SOURCES "${_ARCH_RESOLVED}")
            list(REMOVE_ITEM RESOLVED_SOURCES "")
        endif()
    endif()
    aros_report_empty_concrete_target(
        MMAKE_ID "${ARG_MMAKE_ID}"
        DIRECTORY "${ARG_DIRECTORY}"
        RESOLVED_SOURCES ${RESOLVED_SOURCES}
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES}
        ARCH_SOURCES ${ARG_ARCH_SOURCES})
    aros_mark_preprocessed_asm(${RESOLVED_SOURCES})

    # A declaration carrying a linker script is not an AROS module but a
    # standalone executable, and cannot go through the ordinary ld.lld -r rule.
    # cmake/StandaloneLink.cmake.
    aros_standalone_link_wanted(_standalone ${ARG_DRIVER_LINK_OPTIONS})
    if(RESOLVED_SOURCES AND _standalone)
        if(ARG_DETACH AND NOT ARG_NO_STARTUP)
            message(FATAL_ERROR
                "${ARG_MMAKE_ID}: detached startup is not supported for standalone links")
        endif()
        aros_program_output_dir(_prog_outdir "${ARG_DIRECTORY}"
            "${ARG_INSTALL_DIR}")
        set(_objects "${ARG_MMAKE_ID}-objs")
        add_library("${_objects}" OBJECT ${RESOLVED_SOURCES})
        set_target_properties("${_objects}" PROPERTIES LINKER_LANGUAGE C)
        target_compile_definitions("${_objects}" PRIVATE
            LC_LIBDEFS_FILE="${ARG_TARGET}_libdefs.h"
            __AROS_PROGNAME__=${ARG_TARGET}
            __AROS_MODNAME__=${ARG_TARGET})
        # The ISA options belong to the compilation as well: this declaration
        # builds for a different architecture than the rest of the tree. A
        # recipe that names none inherits those of the CPU it selects.
        if(ARG_VARIANT_32BIT AND AROS_TARGET_CPU32 AND NOT ARG_ISA_LINK_OPTIONS)
            aros_target_32bit_isa_flags(ARG_ISA_LINK_OPTIONS)
        endif()
        if(ARG_ISA_LINK_OPTIONS)
            target_compile_options("${_objects}" PRIVATE
                ${ARG_ISA_LINK_OPTIONS})
            # A %rule_link_binary attached to this program has to compile for
            # the same architecture; its own declaration does not say which.
            set_property(GLOBAL PROPERTY
                "AROS_ISA_OPTIONS_${ARG_MMAKE_ID}" "${ARG_ISA_LINK_OPTIONS}")
        endif()
        aros_gate_arch("${_objects}" "${ARG_DIRECTORY}")
        aros_apply_includes("${_objects}"
            MODULE_DIR "${ARG_DIRECTORY}"
            INCLUDES ${ARG_INCLUDES}
            ARCH_INCLUDES ${ARG_ARCH_INCLUDES})
        aros_apply_flags("${_objects}"
            DEFINES ${ARG_DEFINES}
            UNDEFINES ${ARG_UNDEFINES}
            COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
            ARCH_DEFINES ${ARG_ARCH_DEFINES}
            ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS})
        aros_declare_standalone_link(
            NAME "${ARG_MMAKE_ID}"
            OBJECTS "${_objects}"
            OUTPUT "${_prog_outdir}/${ARG_TARGET}"
            USELIBS ${ARG_USELIBS}
            LINK_OPTIONS ${ARG_LINK_OPTIONS}
            DRIVER_LINK_OPTIONS ${ARG_DRIVER_LINK_OPTIONS}
            ISA_LINK_OPTIONS ${ARG_ISA_LINK_OPTIONS})
        return()
    endif()

    if(RESOLVED_SOURCES)
        add_executable(${ARG_MMAKE_ID} ${RESOLVED_SOURCES})
        target_compile_definitions(${ARG_MMAKE_ID} PRIVATE
            LC_LIBDEFS_FILE="${ARG_TARGET}_libdefs.h"
            __AROS_PROGNAME__=${ARG_TARGET}
            __AROS_MODNAME__=${ARG_TARGET}
        )
        aros_program_output_dir(_prog_outdir "${ARG_DIRECTORY}"
            "${ARG_INSTALL_DIR}")
        set_target_properties(${ARG_MMAKE_ID} PROPERTIES
            # progname, not the mmake id: the reference installs
            # aros-tcpip-apps-syslog as SysLog. The per-directory output
            # location mirrors targetdir="$(AROSDIR)/$(CURDIR)"; a flat one
            # collides, since two mmakefiles both build `testboot`.
            OUTPUT_NAME "${ARG_TARGET}"
            RUNTIME_OUTPUT_DIRECTORY "${_prog_outdir}")
        _aros_set_module_linker_language("${ARG_MMAKE_ID}"
            "${ARG_ALWAYS_CXX_LINK}"
            CXX_SOURCES ${ARG_CXX_SOURCES})
        aros_attach_program_startup("${ARG_MMAKE_ID}" "${ARG_NO_STARTUP}" "${ARG_DETACH}")
        aros_gate_arch(${ARG_MMAKE_ID} "${ARG_DIRECTORY}")
        aros_apply_includes(${ARG_MMAKE_ID}
            MODULE_DIR "${ARG_DIRECTORY}"
            INCLUDES ${ARG_INCLUDES}
            ARCH_INCLUDES ${ARG_ARCH_INCLUDES}
        )
        aros_apply_flags(${ARG_MMAKE_ID}
            DEFINES ${ARG_DEFINES}
            UNDEFINES ${ARG_UNDEFINES}
            COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
            ARCH_DEFINES ${ARG_ARCH_DEFINES}
            ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS}
        )
        aros_apply_link_options(${ARG_MMAKE_ID} ${ARG_LINK_OPTIONS})
        # A standalone host can supply explicitly imported target archives.
        # Never search the host or substitute for an ambiguous native owner.
        if(NOT AROS_NATIVE_BUILD_CONTRACT AND NOT AROS_NATIVE_CONSUMER_CONTRACT)
            foreach(_name IN LISTS ARG_EXTERNAL_USELIBS)
                set(_provider "AROS::${_name}")
                if(TARGET "${_provider}")
                    get_target_property(_imported "${_provider}" IMPORTED)
                    get_target_property(_kind "${_provider}" TYPE)
                    if(NOT _imported OR NOT _kind STREQUAL "STATIC_LIBRARY")
                        message(FATAL_ERROR "${_provider} must be an imported static archive")
                    endif()
                    list(APPEND ARG_LIBS "${_provider}")
                endif()
            endforeach()
        endif()
        if(ARG_LIBS)
            aros_link_libraries(${ARG_MMAKE_ID} ${ARG_LIBS})
        endif()
    endif()
endfunction()

# aros_add_custom_target(TARGET <name> MMAKE_ID <id> MODTYPE <type> ...)
#
# A module whose modtype the transpiler has no dedicated variant for. This was
# an empty stub, and 97 declarations with 313 source files routed into it:
# every filesystem handler, 30 USB classes, 40 Zune/MUI classes, 9 Reaction
# classes. No output and no report, which is why kernel-package-base could not
# find kernel-fs-con or kernel-fs-ram and kernel-package-fs was missing four of
# its five members.
#
# In the reference, modtype supplies the default file suffix and install
# directory (config/make.tmpl:2048-2095), while modsuffix can replace that
# suffix; the compilation is identical to modtype=library. So this builds like
# aros_add_library and differs only in its runtime output properties.
function(aros_add_custom_target)
    set(options ALWAYS_CXX_LINK)
    set(oneValueArgs TARGET MMAKE_ID DIRECTORY MODTYPE INSTALL_DIR MODSUFFIX)
    set(multiValueArgs SOURCES CXX_SOURCES OBJC_SOURCES ASM_SOURCES
        LIBS USELIBS INCLUDES ARCH_INCLUDES
        DEFINES UNDEFINES COMPILE_OPTIONS ARCH_SOURCES
        ARCH_DEFINES ARCH_COMPILE_OPTIONS LINK_OPTIONS)
    cmake_parse_arguments(ARG "${options}" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if((NOT ARG_SOURCES AND NOT ARG_CXX_SOURCES AND
        NOT ARG_OBJC_SOURCES AND NOT ARG_ASM_SOURCES AND
        NOT ARG_ARCH_SOURCES) OR
       NOT ARG_MMAKE_ID)
        return()
    endif()

    # Install location per modtype, from make.tmpl:2048-2095.  `class` is the
    # Reaction class spelling supplied by genmodule and shares AROS_CLASSES.
    set(_moddir "${AROS_LIBS_DIR}")
    if(ARG_MODTYPE STREQUAL "handler")
        set(_moddir "${AROS_FS_DIR}")
    elseif(ARG_MODTYPE STREQUAL "device")
        set(_moddir "${AROS_DEVS_DIR}")
    elseif(ARG_MODTYPE STREQUAL "resource" OR ARG_MODTYPE STREQUAL "hook")
        set(_moddir "${AROS_RESOURCES_DIR}")
    elseif(ARG_MODTYPE STREQUAL "hidd")
        set(_moddir "${AROS_DRIVERS_DIR}")
    elseif(ARG_MODTYPE STREQUAL "datatype")
        set(_moddir "${AROS_DATATYPES_DIR}")
    elseif(ARG_MODTYPE STREQUAL "gadget")
        set(_moddir "${AROS_GADGETS_DIR}")
    elseif(ARG_MODTYPE STREQUAL "image")
        set(_moddir "${AROS_CLASSIMAGES_DIR}")
    elseif(ARG_MODTYPE STREQUAL "mui" OR ARG_MODTYPE STREQUAL "mcc"
           OR ARG_MODTYPE STREQUAL "mcp")
        set(_moddir "${AROS_ZUNE_CLASSES_DIR}")
    elseif(ARG_MODTYPE STREQUAL "usbclass")
        set(_moddir "${AROS_USB_CLASSES_DIR}")
    elseif(ARG_MODTYPE STREQUAL "btclass")
        set(_moddir "${AROS_BLUETOOTH_CLASSES_DIR}")
    elseif(ARG_MODTYPE STREQUAL "class")
        set(_moddir "${AROS_CLASSES_DIR}")
    elseif(ARG_MODTYPE STREQUAL "printer")
        set(_moddir "${AROS_PRINTERS_DIR}")
    endif()
    _aros_module_install_dir(_moddir "${_moddir}" "${ARG_INSTALL_DIR}")

    # genmodule maps usbclass and btclass to the runtime suffix `.class` even
    # when no explicit modsuffix was supplied. Other full modules default to
    # their modtype. MMAKE_ID identifies the build rule, not the public module:
    # loaders such as MUI resolve the declared module name at runtime.
    if(ARG_MODTYPE STREQUAL "usbclass" OR ARG_MODTYPE STREQUAL "btclass")
        set(_default_modsuffix "class")
    elseif(ARG_MODTYPE STREQUAL "printer")
        set(_default_modsuffix "")
    else()
        set(_default_modsuffix "${ARG_MODTYPE}")
    endif()
    _aros_module_output_name(_outname "${ARG_TARGET}"
        "${_default_modsuffix}" "${ARG_MODSUFFIX}")

    aros_resolve_source_lanes(RESOLVED_SOURCES "${ARG_DIRECTORY}"
        MMAKE_ID "${ARG_MMAKE_ID}"
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES})
    if(ARG_ARCH_SOURCES)
        aros_resolve_arch_sources(_ARCH_RESOLVED _ARCH_DROPPED "${ARG_DIRECTORY}"
            SOURCES ${RESOLVED_SOURCES}
            ARCH_SOURCES ${ARG_ARCH_SOURCES}
        )
        if(_ARCH_RESOLVED)
            set(RESOLVED_SOURCES "${_ARCH_RESOLVED}")
            list(REMOVE_ITEM RESOLVED_SOURCES "")
        endif()
    endif()
    aros_report_empty_concrete_target(
        MMAKE_ID "${ARG_MMAKE_ID}"
        DIRECTORY "${ARG_DIRECTORY}"
        RESOLVED_SOURCES ${RESOLVED_SOURCES}
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES}
        ARCH_SOURCES ${ARG_ARCH_SOURCES})
    if(NOT RESOLVED_SOURCES)
        return()
    endif()
    # Do not hide ambiguous declarations behind build-id filenames. AROS's
    # runtime namespace is case-insensitive, even on a case-sensitive host.
    # Distinct install directories or suffixes are valid disambiguators.
    aros_module_scaffolding(_scaffold_sources _scaffold
        MODTYPE "${ARG_MODTYPE}"
        TARGET "${ARG_TARGET}"
        MMAKE_ID "${ARG_MMAKE_ID}"
        DIRECTORY "${ARG_DIRECTORY}"
        MODSUFFIX "${ARG_MODSUFFIX}")
    aros_place_module_scaffolding(RESOLVED_SOURCES "${_scaffold_sources}")
    aros_mark_preprocessed_asm(${RESOLVED_SOURCES})

    add_executable(${ARG_MMAKE_ID} ${RESOLVED_SOURCES})
    target_compile_definitions(${ARG_MMAKE_ID} PRIVATE
        LC_LIBDEFS_FILE="${ARG_TARGET}_libdefs.h"
        __AROS_MODNAME__=${ARG_TARGET}
    )
    aros_attach_module_scaffolding("${ARG_MMAKE_ID}" _scaffold
        "${ARG_DIRECTORY}" "${ARG_TARGET}")
    set_target_properties(${ARG_MMAKE_ID} PROPERTIES
        OUTPUT_NAME "${_outname}"
        RUNTIME_OUTPUT_DIRECTORY "${_moddir}")
    aros_register_runtime_module_output("${ARG_MMAKE_ID}" "${_moddir}" "${_outname}")
    _aros_set_module_linker_language("${ARG_MMAKE_ID}"
        "${ARG_ALWAYS_CXX_LINK}"
        CXX_SOURCES ${ARG_CXX_SOURCES})
    aros_gate_arch(${ARG_MMAKE_ID} "${ARG_DIRECTORY}")
    aros_apply_includes(${ARG_MMAKE_ID}
        MODULE_DIR "${ARG_DIRECTORY}"
        INCLUDES ${ARG_INCLUDES}
        ARCH_INCLUDES ${ARG_ARCH_INCLUDES}
    )
    aros_apply_flags(${ARG_MMAKE_ID}
        DEFINES ${ARG_DEFINES}
        UNDEFINES ${ARG_UNDEFINES}
        COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
        ARCH_DEFINES ${ARG_ARCH_DEFINES}
        ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS}
    )
    aros_apply_link_options(${ARG_MMAKE_ID} ${ARG_LINK_OPTIONS})
    if(ARG_LIBS)
        aros_link_libraries(${ARG_MMAKE_ID} ${ARG_LIBS})
    endif()
endfunction()

# =============================================================================
# Bootable Image & Distribution Targets
# =============================================================================
set(AROS_BOOT_ISO "${CMAKE_BINARY_DIR}/aros-${AROS_TARGET_CPU}-${AROS_TARGET_PLATFORM}.iso")
# The PC boot-iso target is declared after generated targets and the audited
# GRUB ISO assets exist. A plain ISO of SYS is only a data disc, not boot media.

# =============================================================================
# Kickstart Packages (PKG containers)
# =============================================================================
#
# The 32-bit bootstrap (arch/all-pc/bootstrap/bootstrap.c, AddModule) accepts a
# Multiboot module in one of three shapes: a bare relocatable ELF, an ar(1)
# archive, or a PKG container. PKG is what the boot configuration in
# arch/x86_64-pc/boot/modules.default lists, and aros-romtool builds it.
#
# Note on naming: upstream's /boot/pc/kernel is NOT a PKG. config/make.tmpl
# builds it with %link_kickstart, which links kernel_resource.o + exec + task
# into a single relocatable ELF. That first module supplies the kickstart entry
# point, because elfloader.c takes the first executable section of the first
# module it sees (see `need_entry` in bootstrap/elfloader.c). Only the driver
# and library collections (aros-bsp, aros-acpi, aros-base, aros-fs, poseidon)
# are PKG containers. Load order therefore matters: the kernel ELF must come
# first, packages after it.

if(NOT AROS_ROMTOOL_BIN)
    find_program(AROS_ROMTOOL_BIN NAMES aros-romtool)
endif()

# aros_make_package(NAME <target> OUTPUT <file>
#                   MODULES <targets...> MEMBER_NAMES <runtime names...>)
#
# Packs the build products of the given CMake targets into a PKG container, in
# the order given. MEMBER_NAMES is positionally aligned with MODULES and gives
# each member's canonical runtime basename; target output names are deliberately
# not used because CMake target ids still disambiguate some duplicate modules.
# Targets that do not exist in this configuration are skipped together with
# their aligned name and reported, so a partial module tree still produces a
# usable package rather than a configure-time error.

# aros_package_arch_matches(<arch-dir>)
#
# Whether a package declared under arch/<arch-dir> belongs to this
# configuration. Same rule as AROS_ARCH_SOURCE_DIRS: three architectures
# declare $(AROSARCHDIR)/aros-bsp.pkg, and all three render to the same path,
# so only one of them may build it.
function(aros_package_arch_matches out_var arch_dir)
    if(NOT arch_dir)
        set(${out_var} TRUE PARENT_SCOPE)
        return()
    endif()
    if(arch_dir IN_LIST AROS_ARCH_PACKAGE_DIRS)
        set(${out_var} TRUE PARENT_SCOPE)
    else()
        set(${out_var} FALSE PARENT_SCOPE)
    endif()
endfunction()

function(aros_make_package)
    set(oneValueArgs NAME OUTPUT ARCH RECIPE_DIRECTORY)
    set(multiValueArgs MODULES MEMBER_NAMES)
    cmake_parse_arguments(ARG "" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    aros_package_arch_matches(_arch_ok "${ARG_ARCH}")
    if(NOT _arch_ok)
        return()
    endif()

    if(NOT ARG_NAME OR NOT ARG_OUTPUT)
        message(FATAL_ERROR "aros_make_package: NAME and OUTPUT are required")
    endif()

    set(_native_package FALSE)
    set(_package_maximum_bytes "")
    if(AROS_NATIVE_BUILD_CONTRACT_VALIDATED AND
       NOT "${AROS_NATIVE_BUILD_PACKAGE_TARGET}" STREQUAL "" AND
       "${ARG_NAME}" STREQUAL "${AROS_NATIVE_BUILD_PACKAGE_TARGET}")
        set(_native_package TRUE)
        if(NOT DEFINED AROS_NATIVE_BUILD_PACKAGE_LIMIT_BYTES)
            message(FATAL_ERROR
                "aros_make_package(${ARG_NAME}): validated native contract has no measured package capacity")
        endif()
        set(_package_maximum_bytes "${AROS_NATIVE_BUILD_PACKAGE_LIMIT_BYTES}")
        string(LENGTH "${_package_maximum_bytes}" _package_maximum_length)
        if(NOT "${_package_maximum_bytes}" MATCHES "^[1-9][0-9]*$" OR
           _package_maximum_length GREATER 19 OR
           (_package_maximum_length EQUAL 19 AND
            "${_package_maximum_bytes}" STRGREATER "9223372036854775807"))
            message(FATAL_ERROR
                "aros_make_package(${ARG_NAME}): native package capacity must be a positive safe unsigned integer")
        endif()
    endif()

    list(LENGTH ARG_MODULES _module_count)
    list(LENGTH ARG_MEMBER_NAMES _member_name_count)
    if(NOT _module_count EQUAL _member_name_count)
        message(FATAL_ERROR
            "aros_make_package(${ARG_NAME}): MODULES has ${_module_count} item(s), "
            "but MEMBER_NAMES has ${_member_name_count}; the lists must be positionally aligned")
    endif()

    if(NOT AROS_ROMTOOL_BIN AND NOT _native_package)
        message(STATUS "📦 ${ARG_NAME}: skipped, aros-romtool not built yet")
        return()
    endif()

    # Only targets that actually produce a file can be packaged. Meta-targets
    # created by the transpiler for #MM rules are UTILITY targets and have no
    # TARGET_FILE, so they are reported as not configured rather than breaking
    # the generate step.
    set(PRESENT "")
    set(PRESENT_NAMES "")
    set(PRESENT_INDICES "")
    set(MISSING "")
    if(_module_count GREATER 0)
        math(EXPR _module_last "${_module_count} - 1")
        foreach(_index RANGE 0 ${_module_last})
            list(GET ARG_MODULES ${_index} mod)
            list(GET ARG_MEMBER_NAMES ${_index} member_name)

            # A member name becomes a path below the private staging root. It
            # must remain one basename; per-index subdirectories allow repeated
            # canonical names without two producers writing the same file.
            if(NOT member_name MATCHES "^[-A-Za-z0-9_.+]+$"
               OR member_name STREQUAL "." OR member_name STREQUAL "..")
                message(FATAL_ERROR
                    "aros_make_package(${ARG_NAME}): unsafe MEMBER_NAMES item "
                    "at index ${_index}: '${member_name}'")
            endif()

            set(has_file FALSE)
            if(TARGET "${mod}")
                get_target_property(mod_type "${mod}" TYPE)
                if(mod_type STREQUAL "EXECUTABLE"
                   OR mod_type STREQUAL "STATIC_LIBRARY"
                   OR mod_type STREQUAL "SHARED_LIBRARY"
                   OR mod_type STREQUAL "MODULE_LIBRARY")
                    set(has_file TRUE)
                endif()
            endif()
            if(has_file)
                list(APPEND PRESENT "${mod}")
                list(APPEND PRESENT_NAMES "${member_name}")
                list(APPEND PRESENT_INDICES "${_index}")
            else()
                list(APPEND MISSING "${mod}")
            endif()
        endforeach()
    endif()

    if(_native_package)
        if(MISSING)
            message(FATAL_ERROR
                "aros_make_package(${ARG_NAME}): native package is incomplete; missing required members: ${MISSING}")
        endif()
        if(NOT PRESENT)
            message(FATAL_ERROR
                "aros_make_package(${ARG_NAME}): native package has no configured members")
        endif()
        if(NOT AROS_ROMTOOL_BIN)
            message(FATAL_ERROR
                "aros_make_package(${ARG_NAME}): native package requires aros-romtool")
        endif()
    endif()
    aros_record_load_set(NAME "${ARG_NAME}" KIND package MEMBERS ${PRESENT})

    if(NOT PRESENT)
        message(STATUS "📦 ${ARG_NAME}: skipped, none of its modules are configured")
        return()
    endif()

    # Report what is not in the package, so an incomplete kickstart is visible
    # at configure time instead of failing mysteriously at boot.
    if(MISSING)
        list(LENGTH MISSING n_missing)
        list(LENGTH PRESENT n_present)
        message(STATUS
            "📦 ${ARG_NAME}: ${n_present} module(s) packaged, ${n_missing} not configured: ${MISSING}")
    endif()

    get_filename_component(OUT_DIR "${ARG_OUTPUT}" DIRECTORY)

    # Stage each target under the runtime name the package declaration uses.
    # The hashed, package-private root cannot be redirected by NAME or OUTPUT;
    # an index directory keeps duplicate canonical names distinct while
    # --basename records only MEMBER_NAMES in the container.
    string(SHA256 _stage_key "${ARG_NAME}|${ARG_OUTPUT}")
    set(_stage_root
        "${CMAKE_CURRENT_BINARY_DIR}/CMakeFiles/aros-package-stage/${_stage_key}")
    set(STAGED_FILES "")
    # MetaMake's target link applies TARGET_DEF_STRIP before make_package.
    # Run the target tool on private release copies only. Never strip the
    # diagnostic ELF, intermediate archives or the linked core.
    set(_stage_tool "")
    if(_native_package AND AROS_TOOLCHAIN STREQUAL "gnu")
        aros_path_is_executable("${CMAKE_STRIP}" _strip_executable)
        if(NOT IS_ABSOLUTE "${CMAKE_STRIP}" OR NOT _strip_executable OR
           NOT IS_ABSOLUTE "${AROS_CROSS_TOOLCHAIN_ROOT}")
            message(FATAL_ERROR "Native GNU package requires the validated target strip tool")
        endif()
        file(REAL_PATH "${AROS_CROSS_TOOLCHAIN_ROOT}" _prefix)
        file(REAL_PATH "${CMAKE_STRIP}" _stage_tool)
        cmake_path(IS_PREFIX _prefix "${_stage_tool}" NORMALIZE _owned)
        if(NOT _owned)
            message(FATAL_ERROR "Native GNU package strip tool escapes the validated prefix")
        endif()
    endif()
    set(STAGE_COMMANDS "")
    list(LENGTH PRESENT _present_count)
    math(EXPR _present_last "${_present_count} - 1")
    foreach(_present_index RANGE 0 ${_present_last})
        list(GET PRESENT ${_present_index} mod)
        list(GET PRESENT_NAMES ${_present_index} member_name)
        list(GET PRESENT_INDICES ${_present_index} original_index)
        set(_member_stage_dir "${_stage_root}/${original_index}")
        set(_staged_file "${_member_stage_dir}/${member_name}")
        list(APPEND STAGED_FILES "${_staged_file}")
        list(APPEND STAGE_COMMANDS
            COMMAND ${CMAKE_COMMAND} -E make_directory "${_member_stage_dir}")
        if(_stage_tool)
            set(_release "$<CONFIG:Release,MinSizeRel>")
            list(APPEND STAGE_COMMANDS
                COMMAND "$<IF:${_release},${_stage_tool},${CMAKE_COMMAND}>"
                        "$<IF:${_release},--strip-unneeded,-E>"
                        "$<IF:${_release},-R.comment,copy_if_different>"
                        "$<TARGET_FILE:${mod}>" "$<${_release}:-o>" "${_staged_file}")
        else()
            list(APPEND STAGE_COMMANDS
                COMMAND ${CMAKE_COMMAND} -E copy_if_different
                        "$<TARGET_FILE:${mod}>" "${_staged_file}")
        endif()
    endforeach()

    set(_package_limit_arguments "")
    if(_native_package)
        list(APPEND _package_limit_arguments
            "-DPACKAGE_MAXIMUM_BYTES=${_package_maximum_bytes}")
    endif()

    add_custom_command(
        OUTPUT "${ARG_OUTPUT}"
        BYPRODUCTS ${STAGED_FILES}
        COMMAND ${CMAKE_COMMAND} -E make_directory "${OUT_DIR}"
        ${STAGE_COMMANDS}
        COMMAND "${CMAKE_COMMAND}"
                "-DPACKAGE_OUTPUT=${ARG_OUTPUT}"
                "-DPACKAGE_ROMTOOL=${AROS_ROMTOOL_BIN}"
                ${_package_limit_arguments}
                -P "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/BuildPackage.cmake"
                -- ${STAGED_FILES}
        DEPENDS ${PRESENT} ${_stage_tool}
            "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/BuildPackage.cmake"
        COMMENT "📦 Packing kickstart package ${ARG_NAME}"
        VERBATIM
        COMMAND_EXPAND_LISTS
    )

    # The mmake name is usually also a metatarget from the #MM rules, so a
    # target under that name may already exist. Attach to it rather than
    # declaring a second one.
    if(TARGET ${ARG_NAME})
        add_custom_target(${ARG_NAME}-file DEPENDS "${ARG_OUTPUT}")
        add_dependencies(${ARG_NAME} ${ARG_NAME}-file)
    else()
        add_custom_target(${ARG_NAME} DEPENDS "${ARG_OUTPUT}")
    endif()

    set_property(TARGET "${ARG_NAME}" PROPERTY AROS_PACKAGE_OUTPUT "${ARG_OUTPUT}")
    get_property(_pkgs GLOBAL PROPERTY AROS_PACKAGE_TARGETS)
    list(APPEND _pkgs ${ARG_NAME})
    set_property(GLOBAL PROPERTY AROS_PACKAGE_TARGETS "${_pkgs}")
    aros_record_origin(TARGET "${ARG_NAME}"
        RECIPE_DIRECTORY "${ARG_RECIPE_DIRECTORY}"
        FILES "${ARG_OUTPUT}" MEMBERS ${PRESENT_NAMES})
    set_property(TARGET "${ARG_NAME}" APPEND PROPERTY AROS_ORIGIN_MEMBERS ${PRESENT})
endfunction()

# The kickstart aggregate lives in cmake/Kickstart.cmake, which is
# included from CMakeLists.txt AFTER generated_targets.cmake, because
# aros_make_package() needs the module targets to already exist.

# aros_program_output_dir(<out-var> <source-directory> [requested-directory])
#
# Programs go into a directory mirroring their source location, which is what
# targetdir="$(AROSDIR)/$(CURDIR)" does in the reference. A single flat
# directory does not work: two %build_progs groups both build a program called
# `version`, and ninja refuses two rules writing the same output.
function(aros_program_output_dir out_var directory requested_directory)
    if(requested_directory)
        if(IS_ABSOLUTE "${requested_directory}")
            # DirVars already rendered Make's absolute output locations to the
            # corresponding CMake build paths. Preserve those verbatim; in
            # particular, host tools live outside the target system tree.
            set(${out_var} "${requested_directory}" PARENT_SCOPE)
        else()
            # A literal relative targetdir is relative to AROSDIR in the
            # program macros, whose counterpart in this build is SYS.
            set(_requested "${AROS_SYS_DIR}/${requested_directory}")
            cmake_path(NORMAL_PATH _requested)
            set(${out_var} "${_requested}" PARENT_SCOPE)
        endif()
        return()
    endif()

    file(RELATIVE_PATH _rel "${AROS_SOURCE_DIR}" "${directory}")
    if(NOT _rel OR _rel MATCHES "^\\.\\.")
        set(${out_var} "${AROS_C_DIR}" PARENT_SCOPE)
    else()
        set(${out_var} "${AROS_C_DIR}/${_rel}" PARENT_SCOPE)
    endif()
endfunction()

# =============================================================================
# The remaining link kinds
# =============================================================================

# aros_add_programs(MMAKE_ID <id> DIRECTORY <dir> SOURCES <file>... ...)
#
# %build_progs: one executable per source file, all under a single mmake name
# (make.tmpl:1850). %build_prog, by contrast, links one executable from all its
# sources. Both were previously treated as the second case, which produced one
# binary where the tree wants several.
#
# Each file gets its own CMake target, named "<mmake-id>-<stem>" so the ids stay
# unique, with the plain stem as the output name. A phony target under the mmake
# id ties them together, which is what the historic build's metatarget does.
function(aros_add_programs)
    set(options NO_STARTUP DETACH)
    set(oneValueArgs TARGET MMAKE_ID DIRECTORY INSTALL_DIR)
    set(multiValueArgs SOURCES CXX_SOURCES OBJC_SOURCES ASM_SOURCES
        LIBS USELIBS INCLUDES ARCH_INCLUDES
        DEFINES UNDEFINES COMPILE_OPTIONS ARCH_SOURCES
        ARCH_DEFINES ARCH_COMPILE_OPTIONS LINK_OPTIONS)
    cmake_parse_arguments(ARG "${options}" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if((NOT ARG_SOURCES AND NOT ARG_CXX_SOURCES AND
        NOT ARG_OBJC_SOURCES AND NOT ARG_ASM_SOURCES AND
        NOT ARG_ARCH_SOURCES) OR
       NOT ARG_MMAKE_ID)
        return()
    endif()

    set(_source_entries "")
    foreach(src IN LISTS ARG_SOURCES)
        list(APPEND _source_entries "C|${src}")
    endforeach()
    foreach(src IN LISTS ARG_CXX_SOURCES)
        list(APPEND _source_entries "CXX|${src}")
    endforeach()
    foreach(src IN LISTS ARG_OBJC_SOURCES)
        list(APPEND _source_entries "OBJC|${src}")
    endforeach()
    foreach(src IN LISTS ARG_ASM_SOURCES)
        list(APPEND _source_entries "ASM|${src}")
    endforeach()

    set(_members "")
    foreach(_entry IN LISTS _source_entries)
        string(FIND "${_entry}" "|" _separator)
        string(SUBSTRING "${_entry}" 0 ${_separator} _language)
        math(EXPR _source_start "${_separator} + 1")
        string(SUBSTRING "${_entry}" ${_source_start} -1 src)
        aros_resolve_sources(_resolved "${ARG_DIRECTORY}"
            LANGUAGE "${_language}" MMAKE_ID "${ARG_MMAKE_ID}"
            SOURCES "${src}")
        if(NOT _resolved)
            continue()
        endif()
        get_filename_component(_stem "${src}" NAME_WE)
        set(_tgt "${ARG_MMAKE_ID}-${_stem}")
        if(TARGET ${_tgt})
            continue()
        endif()

        aros_mark_preprocessed_asm(${_resolved})
        add_executable(${_tgt} ${_resolved})
        aros_program_output_dir(_outdir "${ARG_DIRECTORY}"
            "${ARG_INSTALL_DIR}")
        set_target_properties(${_tgt} PROPERTIES
            OUTPUT_NAME "${_stem}"
            RUNTIME_OUTPUT_DIRECTORY "${_outdir}"
            AROS_LINK_DECLARATION_ID "${ARG_MMAKE_ID}")
        if(_language STREQUAL "CXX")
            set(_member_cxx_sources "${src}")
        else()
            set(_member_cxx_sources "")
        endif()
        _aros_set_module_linker_language("${_tgt}" ""
            CXX_SOURCES ${_member_cxx_sources})
        aros_attach_program_startup("${_tgt}" "${ARG_NO_STARTUP}" "${ARG_DETACH}")
        aros_gate_arch(${_tgt} "${ARG_DIRECTORY}")
        aros_apply_includes(${_tgt}
            MODULE_DIR "${ARG_DIRECTORY}"
            INCLUDES ${ARG_INCLUDES}
            ARCH_INCLUDES ${ARG_ARCH_INCLUDES}
        )
        aros_apply_flags(${_tgt}
            DEFINES ${ARG_DEFINES}
            UNDEFINES ${ARG_UNDEFINES}
            COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
            ARCH_DEFINES ${ARG_ARCH_DEFINES}
            ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS}
        )
        aros_apply_link_options(${_tgt} ${ARG_LINK_OPTIONS})
        if(ARG_LIBS)
            aros_link_libraries(${_tgt} ${ARG_LIBS})
        endif()
        list(APPEND _members ${_tgt})
    endforeach()

    # %build_progs bypasses the combined lane resolver because every source is
    # a separate executable. The aggregate declaration still needs the same
    # visibility guarantee when every member source is discarded.
    aros_report_empty_concrete_target(
        MMAKE_ID "${ARG_MMAKE_ID}"
        DIRECTORY "${ARG_DIRECTORY}"
        RESOLVED_SOURCES ${_members}
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES}
        ARCH_SOURCES ${ARG_ARCH_SOURCES})
    if(_members)
        if(NOT TARGET ${ARG_MMAKE_ID})
            add_custom_target(${ARG_MMAKE_ID} DEPENDS ${_members})
        endif()
        set_property(TARGET ${ARG_MMAKE_ID} PROPERTY
            AROS_PROGRAM_GROUP_MEMBERS "${_members}")
    endif()
endfunction()

# aros_add_module_simple(TARGET <name> MODTYPE <type> ...)
#
# %build_module_simple links a module without the genmodule chain: no .conf, so
# no generated libdefs header and no LC_LIBDEFS_FILE. Defining it anyway would
# point the module at a header that is never generated.
#
# The extension follows modtype, which is a required argument there, except
# that printer modules are suffixless. The 28 declarations in the tree use
# mcc, resource, library, mcp, hook and printer.
function(aros_add_module_simple)
    set(options ALWAYS_CXX_LINK)
    set(oneValueArgs TARGET MMAKE_ID DIRECTORY MODTYPE INSTALL_DIR MODSUFFIX)
    set(multiValueArgs SOURCES CXX_SOURCES OBJC_SOURCES ASM_SOURCES
        LIBS USELIBS INCLUDES ARCH_INCLUDES
        DEFINES UNDEFINES COMPILE_OPTIONS ARCH_SOURCES
        ARCH_DEFINES ARCH_COMPILE_OPTIONS LINK_OPTIONS)
    cmake_parse_arguments(ARG "${options}" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    if((NOT ARG_SOURCES AND NOT ARG_CXX_SOURCES AND
        NOT ARG_OBJC_SOURCES AND NOT ARG_ASM_SOURCES AND
        NOT ARG_ARCH_SOURCES) OR
       NOT ARG_MMAKE_ID)
        return()
    endif()

    aros_resolve_source_lanes(RESOLVED_SOURCES "${ARG_DIRECTORY}"
        MMAKE_ID "${ARG_MMAKE_ID}"
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES})
    if(ARG_ARCH_SOURCES)
        aros_resolve_arch_sources(_ARCH_RESOLVED _ARCH_DROPPED "${ARG_DIRECTORY}"
            SOURCES ${RESOLVED_SOURCES}
            ARCH_SOURCES ${ARG_ARCH_SOURCES}
        )
        if(_ARCH_RESOLVED)
            set(RESOLVED_SOURCES "${_ARCH_RESOLVED}")
            list(REMOVE_ITEM RESOLVED_SOURCES "")
        endif()
    endif()
    aros_report_empty_concrete_target(
        MMAKE_ID "${ARG_MMAKE_ID}"
        DIRECTORY "${ARG_DIRECTORY}"
        RESOLVED_SOURCES ${RESOLVED_SOURCES}
        SOURCES ${ARG_SOURCES}
        CXX_SOURCES ${ARG_CXX_SOURCES}
        OBJC_SOURCES ${ARG_OBJC_SOURCES}
        ASM_SOURCES ${ARG_ASM_SOURCES}
        ARCH_SOURCES ${ARG_ARCH_SOURCES})
    if(NOT RESOLVED_SOURCES)
        return()
    endif()
    aros_mark_preprocessed_asm(${RESOLVED_SOURCES})

    set(_default_modsuffix "${ARG_MODTYPE}")
    if(NOT _default_modsuffix)
        set(_default_modsuffix "library")
    elseif(_default_modsuffix STREQUAL "printer")
        # Unlike full genmodule modules, simple printer modules have no suffix.
        set(_default_modsuffix "")
    endif()

    # build_module_simple uses the same default moduledir table as the full
    # module builder (make.tmpl:2048-2092).
    set(_default_install_dir "${AROS_LIBS_DIR}")
    if(ARG_MODTYPE STREQUAL "handler")
        set(_default_install_dir "${AROS_FS_DIR}")
    elseif(ARG_MODTYPE STREQUAL "device")
        set(_default_install_dir "${AROS_DEVS_DIR}")
    elseif(ARG_MODTYPE STREQUAL "resource" OR ARG_MODTYPE STREQUAL "hook")
        set(_default_install_dir "${AROS_RESOURCES_DIR}")
    elseif(ARG_MODTYPE STREQUAL "hidd")
        set(_default_install_dir "${AROS_DRIVERS_DIR}")
    elseif(ARG_MODTYPE STREQUAL "datatype")
        set(_default_install_dir "${AROS_DATATYPES_DIR}")
    elseif(ARG_MODTYPE STREQUAL "gadget")
        set(_default_install_dir "${AROS_GADGETS_DIR}")
    elseif(ARG_MODTYPE STREQUAL "image")
        set(_default_install_dir "${AROS_CLASSIMAGES_DIR}")
    elseif(ARG_MODTYPE STREQUAL "mui" OR ARG_MODTYPE STREQUAL "mcc"
           OR ARG_MODTYPE STREQUAL "mcp")
        set(_default_install_dir "${AROS_ZUNE_CLASSES_DIR}")
    elseif(ARG_MODTYPE STREQUAL "usbclass")
        set(_default_install_dir "${AROS_USB_CLASSES_DIR}")
    elseif(ARG_MODTYPE STREQUAL "btclass")
        set(_default_install_dir "${AROS_BLUETOOTH_CLASSES_DIR}")
    elseif(ARG_MODTYPE STREQUAL "class")
        set(_default_install_dir "${AROS_CLASSES_DIR}")
    elseif(ARG_MODTYPE STREQUAL "printer")
        set(_default_install_dir "${AROS_PRINTERS_DIR}")
    endif()
    # No scaffolding here. config/make.tmpl:1974 defines %build_module_simple
    # with no genmodule step at all: it links its own objects and nothing else.
    # Generating a start file for workbench/libs/gl added its whole 463-entry
    # function table as undefined references, because this declaration is an ABI
    # shell whose implementation lives in the Mesa port.
    _aros_module_install_dir(_install_dir
        "${_default_install_dir}" "${ARG_INSTALL_DIR}")
    # %build_module_simple publishes the declared module name. The graph id
    # is private: callers of OpenLibrary("gl.library") cannot open an artifact
    # named after workbench-libs-gl.
    _aros_module_output_name(_output_name "${ARG_TARGET}"
        "${_default_modsuffix}" "${ARG_MODSUFFIX}")
    aros_arch_path_matches(_simple_native_arch "${ARG_DIRECTORY}")
    if(NOT _simple_native_arch)
        string(SHA256 _foreign_owner "${ARG_MMAKE_ID}")
        set(_install_dir "${CMAKE_BINARY_DIR}/gen/foreign-modules/${_foreign_owner}")
    endif()
    add_executable(${ARG_MMAKE_ID} ${RESOLVED_SOURCES})
    target_compile_definitions(${ARG_MMAKE_ID} PRIVATE
        __AROS_MODNAME__=${ARG_TARGET}
    )
    set_target_properties(${ARG_MMAKE_ID} PROPERTIES
        OUTPUT_NAME "${_output_name}"
        RUNTIME_OUTPUT_DIRECTORY "${_install_dir}")
    aros_register_runtime_module_output("${ARG_MMAKE_ID}" "${_install_dir}" "${_output_name}")
    _aros_set_module_linker_language("${ARG_MMAKE_ID}"
        "${ARG_ALWAYS_CXX_LINK}"
        CXX_SOURCES ${ARG_CXX_SOURCES})
    aros_gate_arch(${ARG_MMAKE_ID} "${ARG_DIRECTORY}")
    aros_apply_includes(${ARG_MMAKE_ID}
        MODULE_DIR "${ARG_DIRECTORY}"
        INCLUDES ${ARG_INCLUDES}
        ARCH_INCLUDES ${ARG_ARCH_INCLUDES}
    )
    aros_apply_flags(${ARG_MMAKE_ID}
        DEFINES ${ARG_DEFINES}
        UNDEFINES ${ARG_UNDEFINES}
        COMPILE_OPTIONS ${ARG_COMPILE_OPTIONS}
        ARCH_DEFINES ${ARG_ARCH_DEFINES}
        ARCH_COMPILE_OPTIONS ${ARG_ARCH_COMPILE_OPTIONS}
    )
    aros_apply_link_options(${ARG_MMAKE_ID} ${ARG_LINK_OPTIONS})
    if(ARG_LIBS)
        aros_link_libraries(${ARG_MMAKE_ID} ${ARG_LIBS})
    endif()
endfunction()

# aros_link_kickstart(NAME <id> OUTPUT <file> MODULES <target>... [USELIBS <l>...])
#
# %link_kickstart, from config/make.tmpl:3850. A few modules cannot be loaded
# from a package: the bootstrap takes its entry point from the first executable
# section of the first module it sees (arch/all-pc/bootstrap/elfloader.c:662),
# so kernel, exec and task are linked into one relocatable ELF that the
# bootstrap loads directly.
#
# MODULES arrives in declaration order with the startup module first, which is
# the order the reference links them in and the reason the entry point lands
# where the bootstrap expects it.
function(aros_link_kickstart)
    set(oneValueArgs NAME OUTPUT ARCH RECIPE_DIRECTORY)
    set(multiValueArgs MODULES USELIBS)
    cmake_parse_arguments(ARG "" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})

    aros_package_arch_matches(_arch_ok "${ARG_ARCH}")
    if(NOT _arch_ok)
        return()
    endif()

    if(NOT ARG_NAME OR NOT ARG_OUTPUT OR NOT ARG_MODULES)
        return()
    endif()

    set(PRESENT "")
    set(MISSING "")
    foreach(mod IN LISTS ARG_MODULES)
        set(has_file FALSE)
        if(TARGET ${mod})
            get_target_property(mod_type ${mod} TYPE)
            if(mod_type STREQUAL "EXECUTABLE" OR mod_type STREQUAL "STATIC_LIBRARY")
                set(has_file TRUE)
            endif()
        endif()
        if(has_file)
            list(APPEND PRESENT ${mod})
        else()
            list(APPEND MISSING ${mod})
        endif()
    endforeach()

    if(MISSING)
        # A kickstart missing a module links but does not boot, so say so now.
        message(WARNING
            "🧩 ${ARG_NAME}: cannot link, module(s) not configured: ${MISSING}")
        return()
    endif()

    aros_record_load_set(NAME "${ARG_NAME}" KIND kickstart MEMBERS ${PRESENT})

    # Each member contributes its kickstart object, not its loadable module:
    # the module carries the compiler spec's default link set and keeps its
    # library bases global, so linking three of those together fails on
    # duplicate LibNextTagItem and set_call_libfuncs. See
    # cmake/KickstartObjects.cmake.
    set(_objs "")
    set(_member_deps "")
    foreach(mod IN LISTS PRESENT)
        aros_kickstart_member_object(_member_object "${mod}")
        list(APPEND _objs "${_member_object}")
        # The object path, not the custom target: a DEPENDS on a generated file
        # is a real input edge, where a target is only ordering and left the
        # files absent at link time.
        if(TARGET "${mod}-kickstart-object")
            list(APPEND _member_deps "${_member_object}")
        else()
            list(APPEND _member_deps "${mod}")
        endif()
    endforeach()

    set(_libs "")
    foreach(l IN LISTS ARG_USELIBS)
        list(APPEND _libs "-l${l}")
    endforeach()

    # The reference links a kickstart with $(TARGET_CC) (config/make.tmpl:3904),
    # so the compiler spec's default set applies here, and its LDFLAGS carry
    # -nosysbase. That is where a member gets libamiga, libautoinit, liblibinit
    # and the C runtime, all of which are deliberately excluded from the
    # member's own object (config/make.tmpl:2752).
    # nostdc as well as nosysbase, which is a reading of the reference rather
    # than a transcription of it: config/make.tmpl:3899 passes only
    # `-static -nosysbase`.
    #
    # The reasoning is the same one that justifies -nosysbase. A kickstart runs
    # before any library exists, so it cannot call one. Without nostdc the spec
    # contributes -lstdc, whose strstr is a stub that loads StdCBase and jumps
    # through its LVO table (compiler/crt/stdc's generated
    # __strstr_StdCBase_wrapper). StdCBase is necessarily NULL in
    # kernel_cstart, which is the first code to run, so
    # arch/x86_64-pc/kernel/kernel_startup.c:358's strstr(cmdline, "vesahack")
    # faulted:
    #
    #   movabsq $0x138efa0, %r11 ; movq (%r11), %r11 ; jmpq *-0xb70(%r11)
    #   v=0e CR2=fffffffffffff490
    #
    # With nostdc the spec gives -lstdc.static instead, whose strstr is the
    # real implementation. That rom/exec states `uselibs="stdc.static"` for its
    # own object is the same choice, made one level down.
    aros_default_link_set_files(_default_files _default_deps nosysbase nostdc)
    list(APPEND _member_deps ${_default_deps})

    get_filename_component(_dir "${ARG_OUTPUT}" DIRECTORY)
    aros_target_link_command(_link ignore
        "${CMAKE_BINARY_DIR}/generated_targets.kickstart-sets.txt")

    # Linked through aros-collect rather than the compiler driver, as every
    # module target here is: config/make.tmpl:3899 passes -Wl,-Ur, and driving
    # clang would hand the job to the host linker, which rejects that option.
    #
    # The two halves of -Ur are supplied separately. `-r` keeps the output
    # relocatable so the bootstrap can load it, which is all lld needs to be
    # told; the other half of what -Ur means to collect-aros is the second pass
    # that builds the symbol sets (collect-aros.c:188), and that is what
    # aros-collect does here.
    add_custom_command(
        OUTPUT "${ARG_OUTPUT}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${_dir}"
        COMMAND ${_link} -o "${ARG_OUTPUT}" ${_objs} ${_libs} ${_default_files}
        DEPENDS ${_member_deps}
        COMMENT "Kickstart ${ARG_NAME} -> ${ARG_OUTPUT}"
        VERBATIM
        COMMAND_EXPAND_LISTS)

    # The mmake name is usually also a metatarget from the #MM rules, so a
    # target under that name may already exist. Attach to it rather than
    # declaring a second one.
    if(TARGET ${ARG_NAME})
        add_custom_target(${ARG_NAME}-file DEPENDS "${ARG_OUTPUT}")
        add_dependencies(${ARG_NAME} ${ARG_NAME}-file)
    else()
        add_custom_target(${ARG_NAME} DEPENDS "${ARG_OUTPUT}")
    endif()

    get_property(_ks GLOBAL PROPERTY AROS_KICKSTART_TARGETS)
    list(APPEND _ks ${ARG_NAME})
    set_property(GLOBAL PROPERTY AROS_KICKSTART_TARGETS "${_ks}")
    # The member names are those of the modules, as in a package.
    set(_member_names "")
    foreach(mod IN LISTS PRESENT)
        get_target_property(_member_name "${mod}" AROS_CANONICAL_RUNTIME_NAME)
        if(_member_name)
            list(APPEND _member_names "${_member_name}")
        endif()
    endforeach()
    aros_record_origin(TARGET "${ARG_NAME}"
        RECIPE_DIRECTORY "${ARG_RECIPE_DIRECTORY}"
        FILES "${ARG_OUTPUT}" MEMBERS ${_member_names})
    set_property(TARGET "${ARG_NAME}" APPEND PROPERTY AROS_ORIGIN_MEMBERS ${PRESENT})
endfunction()
