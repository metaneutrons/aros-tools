# Where this engine's modules are. Set by the engine's CMakeLists.txt in a
# normal configure; derived here so a module included on its own -- which the
# focused CMake fixtures do -- still resolves its siblings.
if(NOT DEFINED AROS_CMAKE_ENGINE_DIR OR "${AROS_CMAKE_ENGINE_DIR}" STREQUAL "")
    set(AROS_CMAKE_ENGINE_DIR "${CMAKE_CURRENT_LIST_DIR}")
endif()
# =============================================================================
# Raspberry Pi model-specific boot payload
# =============================================================================
#
# The Pi recipes have two hand-written links:
#
#   kernel/resource + exec + task -> core.elf
#   Pi bootstrap + core.bin.o     -> aros-<cpu>-raspi.img
#
# The transpiler reads the first one (CoreLink.cmake), the package of the other
# modules and the firmware configuration. This module makes the image and stages a
# deterministic *AROS payload* bundle under boot/<model>. Raspberry Pi firmware
# itself is not part of this target: provisioning it is a separate, pinned
# operation and a normal AROS build must never download it implicitly.

include("${AROS_CMAKE_ENGINE_DIR}/CoreLink.cmake")

if(NOT AROS_TARGET_PLATFORM STREQUAL "raspi")
    return()
endif()

set(AROS_RPI_MODEL "" CACHE STRING "Reviewed Raspberry Pi model: rpi3, rpi4, or rpi5")
set_property(CACHE AROS_RPI_MODEL PROPERTY STRINGS rpi3 rpi4 rpi5)

# The generic architecture presets build all AROS products but intentionally
# do not claim a physical board. Board presets select one exact model.
if(NOT AROS_RPI_MODEL)
    message(STATUS "🍓 Raspberry Pi board artifacts are disabled: AROS_RPI_MODEL is not selected")
    return()
endif()

if(AROS_RPI_MODEL STREQUAL "rpi3" AND AROS_TARGET_CPU STREQUAL "arm")
    set(_rpi_cpu arm)
    set(_rpi_cpu_label ARM32)
    set(_rpi_boot_source_dir "${AROS_SOURCE_DIR}/arch/arm-raspi/boot")
    set(_rpi_boot_linker_script "${AROS_SOURCE_DIR}/arch/arm-raspi/boot/ldscript-le.lds")
    set(_rpi_boot_image_name "aros-arm-raspi.img")
    set(_rpi_boot_elf_name "aros-arm-raspi.debug.elf")
    set(_rpi_boot_map_name "aros-arm-raspi.map")
    set(_rpi_bsp_name "aros-arm-bsp.rom")
    set(_rpi_package_target kernel-package-raspi-arm)
    set(_rpi_dtb_name "bcm2710-rpi-3-b-plus.dtb")
    set(_rpi_objcopy_format elf32-littlearm)
    set(_rpi_objcopy_arch arm)
    set(_rpi_kernel_address 0x10000)
    set(_rpi_boot_compile_options -fno-builtin)
    set(_rpi_arm_64bit 0)
    set(_rpi_extra_link_targets linklibs-aeabi)
    set(_rpi_extra_link_files "$<TARGET_FILE:linklibs-aeabi>")
elseif((AROS_RPI_MODEL STREQUAL "rpi4" OR AROS_RPI_MODEL STREQUAL "rpi5") AND
       AROS_TARGET_CPU STREQUAL "aarch64")
    set(_rpi_cpu aarch64)
    set(_rpi_cpu_label AArch64)
    set(_rpi_boot_source_dir "${AROS_SOURCE_DIR}/arch/aarch64-raspi/boot")
    set(_rpi_boot_linker_script "${AROS_SOURCE_DIR}/arch/aarch64-raspi/boot/ldscript.lds")
    set(_rpi_boot_image_name "aros-aarch64-raspi.img")
    set(_rpi_boot_elf_name "aros-aarch64-raspi.debug.elf")
    set(_rpi_boot_map_name "aros-aarch64-raspi.map")
    set(_rpi_bsp_name "aros-aarch64-bsp.rom")
    set(_rpi_package_target kernel-package-raspi-aarch64)
    if(AROS_RPI_MODEL STREQUAL "rpi4")
        set(_rpi_dtb_name "bcm2711-rpi-4-b.dtb")
    else()
        set(_rpi_dtb_name "bcm2712-rpi-5-b.dtb")
    endif()
    set(_rpi_objcopy_format elf64-littleaarch64)
    set(_rpi_objcopy_arch aarch64)
    set(_rpi_kernel_address 0x80000)
    # The bootstrap runs with the MMU off, where an unaligned access faults.
    # CFLAGS_NO_VECTORIZE is the first of the two switches the compiler knows.
    if(AROS_TOOLCHAIN STREQUAL "gnu")
        set(_rpi_boot_compile_options -fno-builtin -fno-tree-vectorize -mstrict-align)
    else()
        set(_rpi_boot_compile_options -fno-builtin -fno-vectorize -mstrict-align)
    endif()
    set(_rpi_arm_64bit 1)
    set(_rpi_extra_link_targets "")
    set(_rpi_extra_link_files "")
else()
    message(FATAL_ERROR
        "Unsupported Raspberry Pi model/CPU combination: model='${AROS_RPI_MODEL}', "
        "AROS_TARGET_CPU='${AROS_TARGET_CPU}'. Use rpi3 with arm, or rpi4/rpi5 with aarch64.")
endif()

set(AROS_RPI_ARTIFACT_DIR "${CMAKE_BINARY_DIR}/boot/${AROS_RPI_MODEL}"
    CACHE PATH "Directory for the Raspberry Pi AROS debug payload bundle")
set(AROS_RPI_DTB ""
    CACHE FILEPATH
    "Pinned ${_rpi_dtb_name} to stage in the Pi payload bundle (not downloaded by CMake)")
set(_rpi_firmware_dir "")
if(AROS_RPI_DTB)
    get_filename_component(_rpi_firmware_dir "${AROS_RPI_DTB}" DIRECTORY)
endif()
set(AROS_RPI_FIRMWARE_DIR "${_rpi_firmware_dir}"
    CACHE PATH
    "Firmware of the SD card at its place on the card, by default next to AROS_RPI_DTB")
set(AROS_RPI_CORE_KOBJ_DIR ""
    CACHE PATH
    "Optional KOBJSDIR of another raspi-${_rpi_cpu} build of the same source, to link its kernel objects instead of our own")

set(_rpi_bootstrap_dir "${CMAKE_BINARY_DIR}/rpi-bootstrap")
set(_rpi_bundle_dir "${AROS_RPI_ARTIFACT_DIR}")
file(MAKE_DIRECTORY "${_rpi_bootstrap_dir}")
set(_rpi_core_bin "${_rpi_bootstrap_dir}/core.bin")
set(_rpi_core_obj "${_rpi_bootstrap_dir}/core.bin.o")
set(_rpi_boot_elf "${_rpi_bootstrap_dir}/${_rpi_boot_elf_name}")
set(_rpi_boot_map "${_rpi_bootstrap_dir}/${_rpi_boot_map_name}")
set(_rpi_boot_img "${_rpi_bootstrap_dir}/${_rpi_boot_image_name}")
set(_rpi_bsp_rom "${AROS_SYS_DIR}/${_rpi_bsp_name}")
set(_rpi_config "${_rpi_bootstrap_dir}/config.txt")
set(_rpi_bundle_stamp "${_rpi_bundle_dir}/.rpi-artifacts.stamp")
set(_rpi_verify_script "${AROS_CMAKE_ENGINE_DIR}/scripts/VerifyRpiBundle.cmake")

# A host tool is the last resort: only the toolchain's own objcopy is certain to
# know the target ELF format.
aros_target_linker(_rpi_linker)
aros_find_target_tool(AROS_RPI_OBJCOPY objcopy objcopy)

function(_aros_rpi_unavailable target reason)
    add_custom_target(${target}
        COMMAND "${CMAKE_COMMAND}" -E echo
                "${target} is unavailable for this configuration: ${reason}"
        COMMAND "${CMAKE_COMMAND}" -E echo
                "AROS_RPI_DTB names the local ${_rpi_dtb_name}."
        COMMAND "${CMAKE_COMMAND}" -E false
        VERBATIM)
endfunction()

# Configure must remain useful while bootstrap host tools are absent.  Define
# the public targets anyway, but make an attempt to build them fail with the
# exact missing prerequisite instead of a confusing Ninja rule error.
set(_rpi_problems "")
if(NOT _rpi_linker)
    list(APPEND _rpi_problems "the target linker was not found")
endif()
if(NOT AROS_RPI_OBJCOPY)
    list(APPEND _rpi_problems "objcopy was not found")
endif()
if(NOT AROS_RPI_DTB OR NOT EXISTS "${AROS_RPI_DTB}")
    list(APPEND _rpi_problems
        "AROS_RPI_DTB does not name a local, pinned ${_rpi_dtb_name}")
elseif(NOT AROS_RPI_DTB MATCHES "(^|/)${_rpi_dtb_name}$")
    list(APPEND _rpi_problems
        "AROS_RPI_DTB must name ${_rpi_dtb_name}, not ${AROS_RPI_DTB}")
endif()

aros_get_core_link(_rpi_core)
if(_rpi_core_PROBLEM)
    list(APPEND _rpi_problems "${_rpi_core_PROBLEM}")
endif()
aros_get_recipe_text(_rpi_firmware_config "${AROS_SYS_DIR}/config.txt")
if(NOT _rpi_firmware_config)
    list(APPEND _rpi_problems "the recipe of this Pi has no readable config.txt")
endif()

set(_rpi_required_targets
    ${_rpi_package_target}
    linklibs-stdc-static
    ${_rpi_extra_link_targets})
foreach(_rpi_target IN LISTS _rpi_required_targets)
    if(NOT TARGET ${_rpi_target})
        list(APPEND _rpi_problems "CMake target '${_rpi_target}' is absent")
    endif()
endforeach()

if(_rpi_problems)
    list(JOIN _rpi_problems "; " _rpi_problem_text)
    message(STATUS "🍓 Raspberry Pi debug payload is deferred: ${_rpi_problem_text}")

    _aros_rpi_unavailable(rpi-core-elf "${_rpi_problem_text}")
    _aros_rpi_unavailable(rpi-bootstrap-elf "${_rpi_problem_text}")
    _aros_rpi_unavailable(rpi-boot-image "${_rpi_problem_text}")
    _aros_rpi_unavailable(rpi-bsp-package "${_rpi_problem_text}")
    _aros_rpi_unavailable(rpi-artifacts "${_rpi_problem_text}")
    _aros_rpi_unavailable(rpi-boot-verify "${_rpi_problem_text}")
    _aros_rpi_unavailable(boot-sd "${_rpi_problem_text}")
    return()
endif()

# The legacy image uses these sources verbatim.  It is an OBJECT library so
# the final link retains the bootstrap's special order and linker script.
set(_rpi_bootstrap_sources
    "${_rpi_boot_source_dir}/boot.c"
    "${_rpi_boot_source_dir}/mmu.c"
    "${_rpi_boot_source_dir}/kprintf.c"
    "${_rpi_boot_source_dir}/support.c"
    "${_rpi_boot_source_dir}/vc_mb.c"
    "${_rpi_boot_source_dir}/serialdebug.c"
    "${_rpi_boot_source_dir}/elf.c"
    "${_rpi_boot_source_dir}/devicetree.c"
    "${_rpi_boot_source_dir}/vc_fb.c"
    "${_rpi_boot_source_dir}/bc/vars.c"
    "${_rpi_boot_source_dir}/bc/font8x14.c"
    "${_rpi_boot_source_dir}/bc/screen_fb.c")
if(_rpi_cpu STREQUAL "aarch64")
    list(PREPEND _rpi_bootstrap_sources "${_rpi_boot_source_dir}/startup64.S")
endif()

add_library(rpi-bootstrap-objects OBJECT ${_rpi_bootstrap_sources})
target_include_directories(rpi-bootstrap-objects PRIVATE
    "${_rpi_boot_source_dir}/include"
    "${AROS_SOURCE_DIR}/rom/openfirmware")
target_compile_definitions(rpi-bootstrap-objects PRIVATE
    "TARGET_SECTION_COMMENT=\"\""
    USE_UBOOT)
target_compile_options(rpi-bootstrap-objects PRIVATE
    -O2
    -fno-stack-protector
    -fno-pic
    ${_rpi_boot_compile_options})

add_custom_target(rpi-core-elf DEPENDS ${_rpi_core_TARGET})

# The linker script selects the embedded kernel by the object name core.bin.o.
# objcopy makes the symbols boot.c refers to, _binary_core_bin_start and
# _binary_core_bin_end, from the file name as given, so it gets no directory.
add_custom_command(
    OUTPUT "${_rpi_core_bin}" "${_rpi_core_obj}"
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${_rpi_core_ELF}" "${_rpi_core_bin}"
    COMMAND "${AROS_RPI_OBJCOPY}"
            -I binary -O ${_rpi_objcopy_format} -B ${_rpi_objcopy_arch}
            core.bin core.bin.o
    WORKING_DIRECTORY "${_rpi_bootstrap_dir}"
    DEPENDS "${_rpi_core_ELF}"
    COMMENT "🍓 Wrapping Raspberry Pi core ELF for the bootstrap"
    VERBATIM)

add_custom_command(
    OUTPUT "${_rpi_boot_elf}" "${_rpi_boot_map}" "${_rpi_boot_img}"
    COMMAND "${CMAKE_COMMAND}" -E make_directory "${_rpi_bootstrap_dir}"
    COMMAND "${_rpi_linker}" --emit-relocs
            -Map "${_rpi_boot_map}"
            --entry=bootstrap
            "--script=${_rpi_boot_linker_script}"
            $<TARGET_OBJECTS:rpi-bootstrap-objects>
            "${_rpi_core_obj}"
            "$<TARGET_FILE:linklibs-stdc-static>"
            ${_rpi_extra_link_files}
            -o "${_rpi_boot_elf}"
    COMMAND "${AROS_RPI_OBJCOPY}" -O binary
            "${_rpi_boot_elf}" "${_rpi_boot_img}"
    DEPENDS
            rpi-bootstrap-objects
            "${_rpi_core_obj}"
            linklibs-stdc-static
            ${_rpi_extra_link_targets}
            "${_rpi_boot_linker_script}"
    COMMENT "🍓 Linking Raspberry Pi AROS bootstrap image"
    VERBATIM
    COMMAND_EXPAND_LISTS)
add_custom_target(rpi-bootstrap-elf
    DEPENDS "${_rpi_boot_elf}" "${_rpi_boot_map}")
add_custom_target(rpi-boot-image DEPENDS "${_rpi_boot_img}")
add_custom_target(rpi-bsp-package DEPENDS ${_rpi_package_target})

# The text of the recipe. It names only files of AROS. start4.elf and fixup4.dat
# are provisioned separately and never fetched during an ordinary build.
file(GENERATE OUTPUT "${_rpi_config}" CONTENT
"${_rpi_firmware_config}")

add_custom_command(
    OUTPUT "${_rpi_bundle_stamp}"
    COMMAND "${CMAKE_COMMAND}" -E make_directory "${_rpi_bundle_dir}"
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${_rpi_boot_img}"
            "${_rpi_bundle_dir}/${_rpi_boot_image_name}"
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${_rpi_boot_elf}"
            "${_rpi_bundle_dir}/${_rpi_boot_elf_name}"
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${_rpi_boot_map}"
            "${_rpi_bundle_dir}/${_rpi_boot_map_name}"
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${_rpi_core_DEBUG_ELF}"
            "${_rpi_bundle_dir}/core.debug.elf"
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${_rpi_core_MAP}"
            "${_rpi_bundle_dir}/core.map"
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${_rpi_bsp_rom}"
            "${_rpi_bundle_dir}/${_rpi_bsp_name}"
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${_rpi_config}"
            "${_rpi_bundle_dir}/config.txt"
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${AROS_RPI_DTB}"
            "${_rpi_bundle_dir}/${_rpi_dtb_name}"
    COMMAND "${CMAKE_COMMAND}"
            "-DBUNDLE_DIR=${_rpi_bundle_dir}"
            "-DMODEL=${AROS_RPI_MODEL}"
            "-DCPU=${_rpi_cpu}"
            "-DDTB_NAME=${_rpi_dtb_name}"
            "-DBOOT_IMAGE_NAME=${_rpi_boot_image_name}"
            "-DBOOT_ELF_NAME=${_rpi_boot_elf_name}"
            "-DBOOT_MAP_NAME=${_rpi_boot_map_name}"
            "-DBSP_NAME=${_rpi_bsp_name}"
            "-DKERNEL_ADDRESS=${_rpi_kernel_address}"
            "-DARM_64BIT=${_rpi_arm_64bit}"
            -DWRITE_MANIFEST=ON
            -P "${_rpi_verify_script}"
    COMMAND "${CMAKE_COMMAND}" -E touch "${_rpi_bundle_stamp}"
    DEPENDS
            "${_rpi_boot_img}"
            "${_rpi_boot_elf}"
            "${_rpi_boot_map}"
            "${_rpi_core_DEBUG_ELF}"
            "${_rpi_core_ELF}"
            "${_rpi_core_MAP}"
            "${_rpi_bsp_rom}"
            "${_rpi_config}"
            "${AROS_RPI_DTB}"
            "${_rpi_verify_script}"
    COMMENT "🍓 Staging reproducible Raspberry Pi debug payload"
    VERBATIM)
add_custom_target(rpi-artifacts DEPENDS "${_rpi_bundle_stamp}")
add_custom_target(rpi-boot-verify
    COMMAND "${CMAKE_COMMAND}"
            "-DBUNDLE_DIR=${_rpi_bundle_dir}"
            "-DMODEL=${AROS_RPI_MODEL}"
            "-DCPU=${_rpi_cpu}"
            "-DDTB_NAME=${_rpi_dtb_name}"
            "-DBOOT_IMAGE_NAME=${_rpi_boot_image_name}"
            "-DBOOT_ELF_NAME=${_rpi_boot_elf_name}"
            "-DBOOT_MAP_NAME=${_rpi_boot_map_name}"
            "-DBSP_NAME=${_rpi_bsp_name}"
            "-DKERNEL_ADDRESS=${_rpi_kernel_address}"
            "-DARM_64BIT=${_rpi_arm_64bit}"
            -DWRITE_MANIFEST=OFF
            -P "${_rpi_verify_script}"
    DEPENDS rpi-artifacts
    COMMENT "🍓 Verifying Raspberry Pi debug payload"
    VERBATIM)

message(STATUS "🍓 Raspberry Pi ${AROS_RPI_MODEL} debug payload: rpi-artifacts -> ${_rpi_bundle_dir}")

# =============================================================================
# SD card with the complete system
# =============================================================================
#
# The recipe copies its boot files into the system directory, fetches the
# firmware into the same place and calls that the medium. boot-sd does the same
# with firmware that is already there and has the bytes the profile pins.
set(_rpi_media_profile "${AROS_RPI_MODEL}-native-sd")
set(AROS_BOOT_SD "${CMAKE_BINARY_DIR}/aros-${AROS_RPI_MODEL}-sd.img")
if(AROS_RPI_MODEL STREQUAL "rpi3")
    # The ARM32 kernel does not reach the desktop yet.
    _aros_rpi_unavailable(boot-sd "there is no reviewed SD card profile for the Pi 3")
    return()
endif()
if(NOT TARGET AROS)
    _aros_rpi_unavailable(boot-sd "the complete system needs the target AROS")
    return()
endif()
if(NOT AROS_MEDIA_CLI_BIN)
    set(AROS_MEDIA_CLI_BIN "${AROS_RUST_TOOLS_DIR}/aros" CACHE FILEPATH
        "aros executable used to record verified media inputs")
endif()
set(_rpi_stage_dir "${CMAKE_BINARY_DIR}/gen/boot-sd/stage")
set(_rpi_startup_source "${AROS_SOURCE_DIR}/workbench/s/Startup-Sequence")
set(_rpi_boot_files "${_rpi_boot_img}" "${_rpi_bsp_rom}" "${_rpi_config}")
add_custom_target(boot-sd
    COMMAND "${CMAKE_COMMAND}"
        "-DSYS_DIR=${AROS_SYS_DIR}"
        "-DSTAGE_DIR=${_rpi_stage_dir}"
        "-DSTARTUP_SOURCE=${_rpi_startup_source}"
        "-DCPU_SIGNATURE=${AROS_TARGET_CPU}"
        "-DBOOT_FILES=${_rpi_boot_files}"
        -P "${AROS_CMAKE_ENGINE_DIR}/PrepareRpiSdMedia.cmake"
    COMMAND "${AROS_MEDIA_CLI_BIN}" image receipt
        --profile "${_rpi_media_profile}"
        --build-root "${CMAKE_BINARY_DIR}"
        --source-root "${AROS_SOURCE_DIR}"
        --toolchain-root "${AROS_CROSS_TOOLCHAIN_ROOT}"
        --file "config=gen/boot-sd/stage/config.txt"
        --file "kernel-image=gen/boot-sd/stage/${_rpi_boot_image_name}"
        --file "bsp-package=gen/boot-sd/stage/${_rpi_bsp_name}"
        --tree "sys-tree=gen/boot-sd/stage"
    COMMAND "${CMAKE_COMMAND}"
        -DNAME=boot-sd
        "-DPROFILE=${_rpi_media_profile}"
        -DIMAGE_NAME=aros-media.img
        "-DMEDIA_CLI=${AROS_MEDIA_CLI_BIN}"
        "-DBUILD_ROOT=${CMAKE_BINARY_DIR}"
        "-DSOURCE_ROOT=${AROS_SOURCE_DIR}"
        "-DTOOLCHAIN_ROOT=${AROS_CROSS_TOOLCHAIN_ROOT}"
        "-DEXTERNAL_ROOTS=raspberry-pi-firmware=${AROS_RPI_FIRMWARE_DIR}"
        "-DIMAGE_PATH=${AROS_BOOT_SD}"
        -P "${AROS_CMAKE_ENGINE_DIR}/ComposeMediaImage.cmake"
    DEPENDS
        ${_rpi_boot_files}
        "${_rpi_startup_source}"
        "${AROS_CMAKE_ENGINE_DIR}/PrepareRpiSdMedia.cmake"
        "${AROS_CMAKE_ENGINE_DIR}/StageSystemTree.cmake"
        "${AROS_CMAKE_ENGINE_DIR}/ComposeMediaImage.cmake"
    COMMENT "🍓 Packaging the complete system for the SD card -> ${AROS_BOOT_SD}"
    VERBATIM)
add_dependencies(boot-sd AROS rpi-artifacts)
# The ROM package takes single modules. The recipe builds its whole target for
# the medium, which also has the USB classes and tools that stay on the card,
# and the driver of the Wi-Fi chip.
foreach(_target IN ITEMS "${_rpi_package_target}" workbench-devs-networks-bwfm)
    if(TARGET "${_target}")
        add_dependencies(boot-sd "${_target}")
    endif()
endforeach()
# The engine puts these two next to the files of the system.
aros_record_origin(TARGET boot-sd
    FILES "${AROS_SYS_DIR}/${_rpi_boot_image_name}" "${AROS_SYS_DIR}/config.txt")
