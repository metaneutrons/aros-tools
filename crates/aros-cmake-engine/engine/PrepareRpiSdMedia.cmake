cmake_minimum_required(VERSION 3.22)

# Stage the complete medium of a Raspberry Pi: the SYS tree with the files the
# recipe of the boot image puts next to it. BOOT_FILES holds them.
foreach(_input IN ITEMS SYS_DIR STAGE_DIR STARTUP_SOURCE CPU_SIGNATURE BOOT_FILES)
    if(NOT DEFINED ${_input} OR "${${_input}}" STREQUAL "")
        message(FATAL_ERROR "boot-sd requires ${_input}")
    endif()
endforeach()
if(NOT IS_DIRECTORY "${SYS_DIR}" OR IS_SYMLINK "${SYS_DIR}")
    message(FATAL_ERROR "boot-sd requires an existing regular SYS directory; build AROS first")
endif()
get_filename_component(_build_dir "${SYS_DIR}" DIRECTORY)
if(NOT STAGE_DIR STREQUAL "${_build_dir}/gen/boot-sd/stage" OR
   IS_SYMLINK "${STAGE_DIR}" OR IS_SYMLINK "${_build_dir}/gen" OR
   IS_SYMLINK "${_build_dir}/gen/boot-sd")
    message(FATAL_ERROR "boot-sd refuses an unsafe staging directory")
endif()
foreach(_file IN LISTS BOOT_FILES STARTUP_SOURCE)
    if(NOT EXISTS "${_file}" OR IS_DIRECTORY "${_file}" OR IS_SYMLINK "${_file}")
        message(FATAL_ERROR "boot-sd is missing a regular input: ${_file}")
    endif()
endforeach()
include("${CMAKE_CURRENT_LIST_DIR}/StageSystemTree.cmake")
aros_stage_system_tree(
    NAME boot-sd
    SYS_DIR "${SYS_DIR}"
    STAGE_DIR "${STAGE_DIR}"
    CPU_SIGNATURE "${CPU_SIGNATURE}"
    STARTUP_SOURCE "${STARTUP_SOURCE}")
foreach(_file IN LISTS BOOT_FILES)
    get_filename_component(_name "${_file}" NAME)
    file(COPY_FILE "${_file}" "${STAGE_DIR}/${_name}")
endforeach()
