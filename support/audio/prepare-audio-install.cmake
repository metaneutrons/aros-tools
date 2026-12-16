# 2026-12-16. Adapt the prepared CMake sources, never the installed binaries.
cmake_minimum_required(VERSION 3.20)
if(NOT IS_DIRECTORY "${SOURCE}" OR EXISTS "${STAGE}")
    message(FATAL_ERROR "Expected a prepared source tree and a new staging path")
endif()
file(COPY "${SOURCE}/" DESTINATION "${STAGE}")

include("${CMAKE_CURRENT_LIST_DIR}/prepare-target-options.cmake")
if(NOT INSTALL_TARGET STREQUAL "install")
    return()
endif()

# Only change install destinations. FULL paths for configure-time probes
# and package_config_file PATH_VARS have different semantics.
file(GLOB_RECURSE lists "${STAGE}/CMakeLists.txt")
foreach(path IN LISTS lists)
    file(READ "${path}" original)
    string(REPLACE [=[DESTINATION ${CMAKE_INSTALL_FULL_INCLUDEDIR}]=]
                   [=[DESTINATION ${CMAKE_INSTALL_INCLUDEDIR}]=] text "${original}")
    if(NOT text STREQUAL original)
        file(WRITE "${path}" "${text}")
    endif()
endforeach()

# These projects install their .pc files below GNUInstallDirs' libdir.
# Calculate the depth at configure time, including multi-component libdirs.
set(root "${STAGE}/CMakeLists.txt")
file(READ "${root}" text)
if(NOT text MATCHES "include\\(GNUInstallDirs\\)")
    message(FATAL_ERROR "Missing GNUInstallDirs in ${root}")
endif()
string(REPLACE "include(GNUInstallDirs)" [=[include(GNUInstallDirs)
foreach(dir IN ITEMS CMAKE_INSTALL_LIBDIR CMAKE_INSTALL_INCLUDEDIR)
    if(IS_ABSOLUTE "${${dir}}" OR "${${dir}}" MATCHES "(^|/)[.][.](/|$)")
        message(FATAL_ERROR "Expected a prefix-relative ${dir}")
    endif()
endforeach()
file(RELATIVE_PATH _pc_up "/${CMAKE_INSTALL_LIBDIR}/pkgconfig" "/")
string(REGEX REPLACE "/$" "" _pc_up "${_pc_up}")]=] text "${text}")
file(WRITE "${root}" "${text}")

set(layout [=[prefix=@prefix@
exec_prefix=@exec_prefix@
libdir=@libdir@
includedir=@includedir@]=])
set(relative [=[prefix=${pcfiledir}/@_pc_up@
exec_prefix=${prefix}
libdir=${prefix}/@CMAKE_INSTALL_LIBDIR@
includedir=${prefix}/@CMAKE_INSTALL_INCLUDEDIR@]=])
file(GLOB templates "${STAGE}/*.pc.in")
list(FILTER templates EXCLUDE REGEX "-uninstalled[.]pc[.]in$")
if(NOT templates)
    message(FATAL_ERROR "Missing installed pkg-config templates in ${STAGE}")
endif()
foreach(path IN LISTS templates)
    file(READ "${path}" text)
    string(FIND "${text}" "${layout}" position)
    if(position LESS 0)
        message(FATAL_ERROR "Unknown pkg-config layout in ${path}")
    endif()
    string(REPLACE "${layout}" "${relative}" text "${text}")
    file(WRITE "${path}" "${text}")
endforeach()
