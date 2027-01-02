include_guard(GLOBAL)

include(CMakeParseArguments)
include("${CMAKE_CURRENT_LIST_DIR}/NestedJobs.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/SourceInventory.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/DefaultLinkSet.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/TargetTools.cmake")

set(_AROS_CONFIGURE_PACKAGE_DIR "${CMAKE_CURRENT_LIST_DIR}")

include("${CMAKE_CURRENT_LIST_DIR}/Origins.cmake")

# The tools a configure package sees. The transpiler puts these names into the
# options and the environment that the recipe computes.
set(_AROS_CONFIGURE_TOOLS "${CMAKE_BINARY_DIR}/hosttools/configure-package")
set(AROS_CONFIGURE_CC "${_AROS_CONFIGURE_TOOLS}/${AROS_TARGET_CPU}-aros-cc")
aros_target_linker(AROS_CONFIGURE_LD)
if(NOT AROS_CONFIGURE_LD)
    set(AROS_CONFIGURE_LD ld.lld)
endif()
set(AROS_CONFIGURE_HOST_CC cc)
set(AROS_CONFIGURE_HOST_CXX c++)

function(_aros_configure_package_quote out)
    set(_words "")
    foreach(_word IN LISTS ARGN)
        string(REPLACE "'" "'\"'\"'" _word "${_word}")
        string(APPEND _words " '${_word}'")
    endforeach()
    string(STRIP "${_words}" _words)
    set(${out} "${_words}" PARENT_SCOPE)
endfunction()

# Writes the compiler and the tool names a cross configure script looks for.
# All packages share them.
function(_aros_configure_package_tools out_dependencies)
    get_property(_dependencies GLOBAL PROPERTY AROS_CONFIGURE_PACKAGE_DEPENDENCIES)
    if(NOT _dependencies)
        find_program(_AROS_CONFIGURE_BASH NAMES bash REQUIRED)
        aros_default_link_set_files(_libraries _targets)
        list(APPEND _libraries ${AROS_CROSS_TOOLCHAIN_BUILTINS_ARCHIVE})
        list(JOIN _libraries "\n" _libraries)
        file(GENERATE OUTPUT "${_AROS_CONFIGURE_TOOLS}/libraries" CONTENT "${_libraries}\n")
        aros_target_isa_flags(_isa)
        # A probe for a missing function has to fail, whatever the build
        # profile says.
        aros_target_link_command(_link error)
        set(_flags ${_isa} "--sysroot=${AROS_TARGET_SYSROOT}"
            -D__AROS__=1 -DAMIGA=1 -D_AMIGA=1
            -isystem "${AROS_SDK_INCLUDE_DIR}/aros/posixc"
            -isystem "${AROS_SDK_INCLUDE_DIR}/aros/stdc"
            -isystem "${AROS_SDK_INCLUDE_DIR}"
            -fno-strict-aliasing -fno-common -fno-stack-protector)
        _aros_configure_package_quote(_AROS_CONFIGURE_QUOTED_FLAGS ${_flags})
        _aros_configure_package_quote(_AROS_CONFIGURE_QUOTED_COMPILER "${CMAKE_C_COMPILER}")
        _aros_configure_package_quote(_AROS_CONFIGURE_QUOTED_LINKER "${AROS_CONFIGURE_LD}")
        _aros_configure_package_quote(_AROS_CONFIGURE_QUOTED_LINK ${_link})
        _aros_configure_package_quote(_AROS_CONFIGURE_QUOTED_LIBRARIES
            "${_AROS_CONFIGURE_TOOLS}/libraries")
        _aros_configure_package_quote(_AROS_CONFIGURE_QUOTED_LIBRARY_DIR
            "${AROS_DEVELOPER_LIB_DIR}")
        if(AROS_TOOLCHAIN STREQUAL "gnu")
            set(_AROS_CONFIGURE_FAMILY gnu)
        else()
            set(_AROS_CONFIGURE_FAMILY llvm)
        endif()
        configure_file("${_AROS_CONFIGURE_PACKAGE_DIR}/configure-package-cc.sh.in"
            "${AROS_CONFIGURE_CC}" @ONLY)
        file(CHMOD "${AROS_CONFIGURE_CC}" PERMISSIONS
            OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE
            WORLD_READ WORLD_EXECUTE)
        foreach(_tool IN ITEMS AR NM RANLIB OBJCOPY STRIP)
            if(CMAKE_${_tool})
                string(TOLOWER "${_tool}" _name)
                file(CREATE_LINK "${CMAKE_${_tool}}"
                    "${_AROS_CONFIGURE_TOOLS}/${AROS_TARGET_CPU}-aros-${_name}" SYMBOLIC)
            endif()
        endforeach()
        set(_dependencies "${AROS_CONFIGURE_CC}" "${AROS_COLLECT_BIN}"
            ${_targets} ${AROS_C_STARTUP_TARGET})
        if(AROS_C_STARTUP_TARGET)
            list(APPEND _dependencies "${AROS_DEVELOPER_LIB_DIR}/startup.o")
        endif()
        set_property(GLOBAL PROPERTY AROS_CONFIGURE_PACKAGE_DEPENDENCIES "${_dependencies}")
    endif()
    set(${out_dependencies} "${_dependencies}" PARENT_SCOPE)
endfunction()

# aros_configure_package(
#     MMAKE_ID <target>
#     [TOUCH] [BUILD_ENVIRONMENT]
#     SOURCE_DIR <directory> BINARY_DIR <directory>
#     INSTALL_PROGDIR <directory> [INSTALL_TARGET <make target>]
#     [CONFIGURE_OPTIONS <option>...] [ENVIRONMENT <NAME=value>...]
#     [INSTALL_OPTIONS <NAME=value>...]
#     [FETCH_TARGETS <target>...] [DEPENDENCY_TARGETS <target>...])
#
# Builds a package of the target system with its own configure script and
# makefiles, as `%build_with_configure` describes it. The runner installs into
# a private directory first and refuses files outside the build tree.
function(aros_configure_package)
    set(_options TOUCH BUILD_ENVIRONMENT)
    set(_single MMAKE_ID SOURCE_DIR BINARY_DIR INSTALL_PROGDIR INSTALL_TARGET
        RECIPE_DIRECTORY)
    set(_lists CONFIGURE_OPTIONS ENVIRONMENT INSTALL_OPTIONS)
    cmake_parse_arguments(PARSE_ARGV 0 CP "${_options}" "${_single}"
        "${_lists};FETCH_TARGETS;DEPENDENCY_TARGETS")
    if(CP_UNPARSED_ARGUMENTS)
        message(FATAL_ERROR
            "aros_configure_package received unknown arguments: ${CP_UNPARSED_ARGUMENTS}")
    endif()
    foreach(_required IN ITEMS MMAKE_ID SOURCE_DIR BINARY_DIR INSTALL_PROGDIR)
        if(NOT CP_${_required})
            message(FATAL_ERROR "aros_configure_package requires ${_required}")
        endif()
    endforeach()
    # The runner clears this directory.
    cmake_path(IS_PREFIX CMAKE_BINARY_DIR "${CP_BINARY_DIR}" NORMALIZE _owned)
    cmake_path(COMPARE "${CMAKE_BINARY_DIR}" EQUAL "${CP_BINARY_DIR}" _whole)
    if(NOT _owned OR _whole)
        message(FATAL_ERROR
            "${CP_MMAKE_ID}: ${CP_BINARY_DIR} is no directory inside the build tree")
    endif()
    find_program(AROS_CONFIGURE_MAKE NAMES gmake make REQUIRED)
    _aros_configure_package_tools(_dependencies)

    foreach(_fetch IN LISTS CP_FETCH_TARGETS)
        aros_fetch_completion_stamp(_stamp "${_fetch}")
        list(APPEND _dependencies "${_stamp}")
    endforeach()

    set(CP_BUILD_ROOT "${CMAKE_BINARY_DIR}")
    set(CP_TOOLS "${_AROS_CONFIGURE_TOOLS}")
    set(CP_MAKE "${AROS_CONFIGURE_MAKE}")
    set(_content "# Generated by aros_configure_package. Do not edit.\n")
    foreach(_name IN ITEMS MMAKE_ID BUILD_ROOT TOOLS MAKE SOURCE_DIR BINARY_DIR
            INSTALL_PROGDIR INSTALL_TARGET TOUCH BUILD_ENVIRONMENT ${_lists})
        string(APPEND _content "set(CP_${_name} [==[${CP_${_name}}]==])\n")
    endforeach()
    set(_directory "${CMAKE_BINARY_DIR}/CMakeFiles/aros-configure-package/${CP_MMAKE_ID}")
    string(APPEND _content "set(CP_MANIFEST [==[${_directory}/installed.txt]==])\n")
    file(GENERATE OUTPUT "${_directory}/contract.cmake" CONTENT "${_content}")
    set(_runner "${_AROS_CONFIGURE_PACKAGE_DIR}/RunConfigurePackage.cmake")
    aros_nested_build_pool(_pool)
    add_custom_command(OUTPUT "${_directory}/installed"
        COMMAND "${CMAKE_COMMAND}" "-DCONTRACT=${_directory}/contract.cmake" -P "${_runner}"
        COMMAND "${CMAKE_COMMAND}" -E touch "${_directory}/installed"
        DEPENDS "${_directory}/contract.cmake" "${_runner}" ${_dependencies}
        COMMENT "Building the configure package ${CP_MMAKE_ID}"
        ${_pool}
        VERBATIM)
    add_custom_target("${CP_MMAKE_ID}" DEPENDS "${_directory}/installed")
    if(CP_INSTALL_TARGET)
        aros_record_installed_origin(TARGET "${CP_MMAKE_ID}"
            RECIPE_DIRECTORY "${CP_RECIPE_DIRECTORY}"
            MANIFEST "${_directory}/installed.txt" SOURCE "${CP_SOURCE_DIR}")
    endif()
    foreach(_dependency IN LISTS CP_FETCH_TARGETS CP_DEPENDENCY_TARGETS)
        if(TARGET "${_dependency}")
            add_dependencies("${CP_MMAKE_ID}" "${_dependency}")
        endif()
    endforeach()
endfunction()
