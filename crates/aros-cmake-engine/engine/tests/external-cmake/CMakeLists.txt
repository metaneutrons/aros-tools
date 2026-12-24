cmake_minimum_required(VERSION 3.22)
# This fixture builds an ELF target, not a host Darwin binary. Declare that
# before project() so CMake cannot inject a host -arch into target compiles.
set(CMAKE_SYSTEM_NAME Generic)
set(CMAKE_TRY_COMPILE_TARGET_TYPE STATIC_LIBRARY)
project(ExternalCMakeFixture C)
# This fixture stubs BootstrapSDK; its directory has to come first.
list(INSERT CMAKE_MODULE_PATH 0 "${CMAKE_CURRENT_LIST_DIR}/cmake")

set(AROS_TARGET_CPU x86_64)
set(AROS_TARGET_PLATFORM pc)
set(AROS_PORTS_SOURCE_DIR "${CMAKE_CURRENT_LIST_DIR}/archive"
    CACHE PATH "fixture archive root")
include("${CMAKE_CURRENT_LIST_DIR}/../../AROS.cmake")

file(MAKE_DIRECTORY "${AROS_SDK_INCLUDE_DIR}")
if(NOT EXISTS "${AROS_SDK_INCLUDE_DIR}/fixture-abi.h")
    file(WRITE "${AROS_SDK_INCLUDE_DIR}/fixture-abi.h"
        "#define FIXTURE_ABI_SIZE 104\n")
endif()

set(_archive "${CMAKE_CURRENT_LIST_DIR}/archive/source.txt")
if(EXTERNAL_CMAKE_CASE MATCHES "^component-")
    set(_upstream "${CMAKE_CURRENT_LIST_DIR}/components/upstream")
else()
    set(_upstream "${CMAKE_CURRENT_LIST_DIR}/upstream")
endif()

add_custom_target(fixture-fetch)
set_property(TARGET fixture-fetch PROPERTY
    AROS_FETCH_DESTINATION "${_upstream}")
set_property(TARGET fixture-fetch PROPERTY
    AROS_FETCH_COMPLETION_STAMP "${_archive}")

if(EXTERNAL_CMAKE_CASE STREQUAL "missing-fetch")
    set(_fetch_target absent-fetch)
else()
    set(_fetch_target fixture-fetch)
endif()
if(EXTERNAL_CMAKE_CASE STREQUAL "escape-binary")
    set(_binary "${CMAKE_BINARY_DIR}/../escape")
elseif(EXTERNAL_CMAKE_CASE MATCHES "^component-")
    set(_binary
        "${CMAKE_BINARY_DIR}/gen/external-cmake/fixture-components")
else()
    set(_binary
        "${CMAKE_BINARY_DIR}/gen/external-cmake/fixture-external")
endif()
if(EXTERNAL_CMAKE_CASE STREQUAL "overlap-prefix")
    set(_prefix "${_binary}/install")
else()
    set(_prefix "${CMAKE_BINARY_DIR}/install")
endif()
set(_library "${_prefix}/lib/libtiny.a")
set(_header "${_prefix}/include/tiny.h")
set(_metadata "${_prefix}/share/tiny/metadata.txt")
if(EXTERNAL_CMAKE_CASE STREQUAL "escape-product")
    set(_library "${CMAKE_BINARY_DIR}/outside/libtiny.a")
elseif(EXTERNAL_CMAKE_CASE STREQUAL "missing-output")
    set(_header "${_prefix}/include/not-installed.h")
endif()
if(EXTERNAL_CMAKE_CASE STREQUAL "unsafe-option")
    set(_options "-Pbad.cmake")
elseif(EXTERNAL_CMAKE_CASE STREQUAL "toolchain-override")
    set(_options "-DCMAKE_C_COMPILER=/tmp/not-allowed")
else()
    set(_options "-DMINI_FEATURE=yes")
endif()

if(EXTERNAL_CMAKE_CASE MATCHES "^component-")
    set(_left_library "${_prefix}/lib/libleft.a")
    set(_right_library "${_prefix}/lib/libright.a")
    if(EXTERNAL_CMAKE_CASE STREQUAL "component-missing-product")
        set(_right_library "${_prefix}/lib/libunbuilt.a")
    endif()
    set(_component_arguments
        LIBRARY_GROUP
        BUILD_TARGETS left right
        INSTALL_COMPONENTS left-headers right-headers
        COMPILE_DEFINES EXTERNAL_COMPONENT_FIXTURE=1)
    set(_host_tools "")
    if(EXTERNAL_CMAKE_CASE STREQUAL "component-invalid-target")
        set(_component_arguments
            LIBRARY_GROUP
            BUILD_TARGETS left/bad right
            INSTALL_COMPONENTS left-headers right-headers
            COMPILE_DEFINES EXTERNAL_COMPONENT_FIXTURE=1)
    elseif(EXTERNAL_CMAKE_CASE STREQUAL "component-invalid-install")
        set(_component_arguments
            LIBRARY_GROUP
            BUILD_TARGETS left right
            INSTALL_COMPONENTS left-headers bad/name
            COMPILE_DEFINES EXTERNAL_COMPONENT_FIXTURE=1)
    elseif(EXTERNAL_CMAKE_CASE STREQUAL "component-group-no-targets")
        set(_component_arguments
            LIBRARY_GROUP
            INSTALL_COMPONENTS left-headers right-headers)
    elseif(EXTERNAL_CMAKE_CASE STREQUAL "component-group-no-components")
        set(_component_arguments
            LIBRARY_GROUP
            BUILD_TARGETS left right)
    elseif(EXTERNAL_CMAKE_CASE STREQUAL "component-host-tool-missing")
        set(AROS_CROSS_TOOLCHAIN_ROOT "${CMAKE_BINARY_DIR}/missing-toolchain")
        set(_host_tools HOST_TOOLS FIXTURE_TOOL=missing-tool@11.0.0)
    elseif(EXTERNAL_CMAKE_CASE STREQUAL "component-host-tool-wrong-version")
        set(AROS_CROSS_TOOLCHAIN_ROOT "${CMAKE_BINARY_DIR}/wrong-version-toolchain")
        file(MAKE_DIRECTORY "${AROS_CROSS_TOOLCHAIN_ROOT}/bin")
        file(CREATE_LINK
            "${CMAKE_CURRENT_LIST_DIR}/host-tools/llvm-ar-version-12.0.0.sh"
            "${AROS_CROSS_TOOLCHAIN_ROOT}/bin/llvm-ar" SYMBOLIC)
        set(_host_tools HOST_TOOLS FIXTURE_TOOL=llvm-ar@11.0.0)
    elseif(EXTERNAL_CMAKE_CASE STREQUAL "component-host-tool-version-prefix")
        set(AROS_CROSS_TOOLCHAIN_ROOT "${CMAKE_BINARY_DIR}/prefix-version-toolchain")
        file(MAKE_DIRECTORY "${AROS_CROSS_TOOLCHAIN_ROOT}/bin")
        file(CREATE_LINK
            "${CMAKE_CURRENT_LIST_DIR}/host-tools/llvm-ar-version-11.0.01.sh"
            "${AROS_CROSS_TOOLCHAIN_ROOT}/bin/llvm-ar" SYMBOLIC)
        set(_host_tools HOST_TOOLS FIXTURE_TOOL=llvm-ar@11.0.0)
    elseif(EXTERNAL_CMAKE_CASE STREQUAL "component-host-tool-duplicate-key")
        set(AROS_CROSS_TOOLCHAIN_ROOT "${CMAKE_BINARY_DIR}/duplicate-key-toolchain")
        file(MAKE_DIRECTORY "${AROS_CROSS_TOOLCHAIN_ROOT}/bin")
        file(CREATE_LINK
            "${CMAKE_CURRENT_LIST_DIR}/host-tools/llvm-ar-version-11.0.0.sh"
            "${AROS_CROSS_TOOLCHAIN_ROOT}/bin/llvm-ar" SYMBOLIC)
        set(_host_tools HOST_TOOLS
            FIXTURE_TOOL=llvm-ar@11.0.0 FIXTURE_TOOL=missing-tool@11.0.0)
    endif()

    if(EXTERNAL_CMAKE_CASE MATCHES "^component-(success|driver|collector)$")
        set(_generated_public_header
            "${CMAKE_BINARY_DIR}/generated/fixture_public.h")
        add_custom_command(
            OUTPUT "${_generated_public_header}"
            COMMAND "${CMAKE_COMMAND}" -E make_directory
                "${CMAKE_BINARY_DIR}/generated"
            COMMAND "${CMAKE_COMMAND}" -E touch
                "${_generated_public_header}"
            COMMENT "Generating fixture public SDK header"
            VERBATIM)
        add_custom_target(fixture-public-headers
            DEPENDS "${_generated_public_header}")
        _aros_register_genmodule_public_includes(fixture-public-headers)
    endif()

    aros_build_external_cmake(
        MMAKE_ID fixture-components
        SOURCE_DIR "${_upstream}"
        BINARY_DIR "${_binary}"
        INSTALL_PREFIX "${_prefix}"
        FETCH_TARGET "${_fetch_target}"
        PROVIDED_LIBRARY components
        OPTIONS "${_options}"
        LIBRARY_PRODUCTS "${_left_library}" "${_right_library}"
        HEADER_PRODUCTS "${_prefix}/include/left.h" "${_prefix}/include/right.h"
        PUBLIC_INCLUDE_DIRS "${_prefix}/include"
        ${_component_arguments}
        ${_host_tools})

    if(EXTERNAL_CMAKE_CASE MATCHES "^component-(success|driver|collector)$")
        function(_check_fixture_external_component_barrier)
            get_target_property(_producer_dependencies fixture-components
                MANUALLY_ADDED_DEPENDENCIES)
            if(NOT "aros-genmodule-public-includes" IN_LIST
               _producer_dependencies)
                message(FATAL_ERROR
                    "external component producer lacks the public SDK header barrier")
            endif()
        endfunction()
        cmake_language(DEFER CALL _check_fixture_external_component_barrier)

        add_library(external-consumer STATIC components/consumer.c)
        target_link_libraries(external-consumer PRIVATE
            fixture-components-external-components)
        get_target_property(_consumer_libraries external-consumer LINK_LIBRARIES)
        if(NOT _consumer_libraries STREQUAL
           "fixture-components-external-components")
            message(FATAL_ERROR
                "component consumer must link the component interface as one target")
        endif()
        get_target_property(_component_libraries
            fixture-components-external-components INTERFACE_LINK_LIBRARIES)
        if(AROS_LLD_BIN)
            set(_group_start "--start-group")
            set(_group_end "--end-group")
        else()
            set(_group_start "-Wl,--start-group")
            set(_group_end "-Wl,--end-group")
        endif()
        # Derive the oracle from the actual selected link command, not from
        # either executable's mere presence. EngineTestTree deliberately
        # supplies a collector even on Linux hosts without LLD.
        string(FIND "${CMAKE_C_LINK_EXECUTABLE}"
            "\"${AROS_COLLECT_BIN}\" --ld" _collector_rule_index)
        if(_collector_rule_index EQUAL 0)
            set(_expected_group_flags "--start-group;--end-group")
        else()
            set(_expected_group_flags "-Wl,--start-group;-Wl,--end-group")
        endif()
        if(NOT "${CMAKE_LINK_GROUP_USING_aros_rescan}" STREQUAL
           "${_expected_group_flags}")
            message(FATAL_ERROR
                "external archive group flags do not match the selected C link rule")
        endif()
        set(_expected_component_libraries
            "$<LINK_GROUP:aros_rescan,${_left_library},${_right_library}>")
        if(NOT "${_component_libraries}" STREQUAL
           "${_expected_component_libraries}")
            message(FATAL_ERROR
                "component archives are not linked as one ordered group: ${_component_libraries}")
        endif()
        add_executable(ordered-group-probe EXCLUDE_FROM_ALL components/link-consumer.c)
        aros_apply_link_options(ordered-group-probe -lbefore fixture-components-external-components -lafter)
        get_target_property(_ordered ordered-group-probe LINK_LIBRARIES)
        if(NOT _ordered STREQUAL "-lbefore;${_expected_component_libraries};-lafter")
            message(FATAL_ERROR "explicit archive group moved: ${_ordered}")
        endif()
        # A recipe may open the group itself. Linkers reject a nested one.
        add_executable(recipe-group-probe EXCLUDE_FROM_ALL components/link-consumer.c)
        aros_apply_link_options(recipe-group-probe --start-group -lbefore
            fixture-components-external-components --end-group
            fixture-components-external-components)
        get_target_property(_ordered recipe-group-probe LINK_LIBRARIES)
        if(NOT _ordered STREQUAL "${_group_start};-lbefore;${_left_library};${_right_library};${_group_end};${_expected_component_libraries}")
            message(FATAL_ERROR "archives nest a group in the recipe's group: ${_ordered}")
        endif()
        # Keep this shared probe free of host-default link flags: its direct
        # collector mode invokes ELF LLD, not the host platform's linker.
        set(CMAKE_C_LINK_FLAGS "")
        add_executable(external-component-link-consumer EXCLUDE_FROM_ALL
            components/link-consumer.c)
        # Reproduce the native HIDD's ordinary library group followed by an
        # external LLVM group. Raw repeated markers used to lose the second
        # --end-group during transitive link-item de-duplication.
        add_library(component-pre-group STATIC components/consumer.c)
        target_include_directories(component-pre-group PRIVATE "${_prefix}/include")
        add_dependencies(component-pre-group fixture-components)
        target_link_libraries(external-component-link-consumer PRIVATE
            ${_group_start} component-pre-group ${_group_end}
            fixture-components-external-components)
    endif()
else()
    aros_build_external_cmake(
        MMAKE_ID fixture-external
        SOURCE_DIR "${_upstream}"
        BINARY_DIR "${_binary}"
        INSTALL_PREFIX "${_prefix}"
        FETCH_TARGET "${_fetch_target}"
        PROVIDED_LIBRARY tiny
        OPTIONS "${_options}"
        LIBRARY_PRODUCTS "${_library}"
        HEADER_PRODUCTS "${_header}"
        AUXILIARY_PRODUCTS "${_metadata}"
        PUBLIC_INCLUDE_DIRS "${_prefix}/include")
endif()

if(EXTERNAL_CMAKE_CASE STREQUAL "collision" OR
   EXTERNAL_CMAKE_CASE STREQUAL "binary-collision")
    if(EXTERNAL_CMAKE_CASE STREQUAL "binary-collision")
        set(_second_binary "${_binary}")
    else()
        set(_second_binary
            "${CMAKE_BINARY_DIR}/gen/external-cmake/fixture-external-second")
    endif()
    aros_build_external_cmake(
        MMAKE_ID fixture-external-second
        SOURCE_DIR "${_upstream}"
        BINARY_DIR "${_second_binary}"
        INSTALL_PREFIX "${_prefix}"
        FETCH_TARGET fixture-fetch
        PROVIDED_LIBRARY tiny
        OPTIONS -DMINI_FEATURE=yes
        LIBRARY_PRODUCTS "${_prefix}/lib/libtiny.a"
        HEADER_PRODUCTS "${_prefix}/include/tiny.h"
        AUXILIARY_PRODUCTS "${_prefix}/share/tiny/metadata.txt"
        PUBLIC_INCLUDE_DIRS "${_prefix}/include")
endif()

if(NOT EXTERNAL_CMAKE_CASE MATCHES "^component-")
    add_library(external-consumer STATIC consumer.c)
    target_link_libraries(external-consumer PRIVATE
        fixture-external-external-tiny)
endif()

if(EXTERNAL_CMAKE_CASE STREQUAL "success")
    # Reverse declaration order, a diamond and a non-library barrier.
    foreach(_name IN ITEMS leaf left right isolated aliased)
        add_library(${_name} STATIC EXCLUDE_FROM_ALL consumer.c)
    endforeach()
    add_custom_target(barrier)
    # An alias names only the provider; the barrier also orders something else.
    add_custom_target(unrelated)
    aros_add_target_dependency(barrier unrelated)
    add_custom_target(provider-alias)
    aros_add_target_dependency(aliased provider-alias)
    aros_add_target_dependency(provider-alias fixture-external)
    aros_add_target_dependency(leaf left)
    aros_add_target_dependency(leaf right)
    aros_add_target_dependency(isolated barrier)
    aros_add_target_dependency(barrier fixture-external)
    aros_add_target_dependency(left fixture-external)
    aros_add_target_dependency(right fixture-external)
    function(_check_header_edges)
        get_target_property(_paths leaf INCLUDE_DIRECTORIES)
        get_target_property(_links leaf LINK_LIBRARIES)
        get_target_property(_other isolated INCLUDE_DIRECTORIES)
        get_target_property(_aliased aliased INCLUDE_DIRECTORIES)
        get_target_property(_order leaf MANUALLY_ADDED_DEPENDENCIES)
        set(_public "${CMAKE_BINARY_DIR}/install/include")
        if(NOT _public IN_LIST _aliased OR _public IN_LIST _other OR NOT _paths STREQUAL "${_other};${_public}" OR
           _links OR NOT "fixture-external" IN_LIST _order)
            message(FATAL_ERROR "Unexpected header propagation: ${_paths}, ${_links}, ${_other}, ${_aliased}, ${_order}")
        endif()
    endfunction()
    cmake_language(DEFER CALL _check_header_edges)
endif()
