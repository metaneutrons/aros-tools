# aros_build_host_cmake(MMAKE_ID <mmake> SOURCE_DIR <dir> BINARY_DIR <dir>
#                       INSTALL_PREFIX <dir> FETCH_TARGET <target>
#                       PROVIDER_TARGET <target> [OPTIONS <cmake-option>...])
#
# Builds a fetched CMake project for the build machine and installs it below
# the build tree. Recipes run its programs by their path below the prefix.
function(aros_build_host_cmake)
    set(_one MMAKE_ID SOURCE_DIR BINARY_DIR INSTALL_PREFIX FETCH_TARGET PROVIDER_TARGET)
    cmake_parse_arguments(PARSE_ARGV 0 HC "" "${_one}" "OPTIONS")
    if(HC_UNPARSED_ARGUMENTS OR HC_KEYWORDS_MISSING_VALUES)
        message(FATAL_ERROR "aros_build_host_cmake received malformed arguments")
    endif()
    foreach(_required IN LISTS _one)
        if(NOT HC_${_required})
            message(FATAL_ERROR "aros_build_host_cmake requires ${_required}")
        endif()
    endforeach()
    if(NOT TARGET "${HC_FETCH_TARGET}")
        message(FATAL_ERROR "${HC_MMAKE_ID}: missing fetch target ${HC_FETCH_TARGET}")
    endif()
    get_property(_fetched TARGET "${HC_FETCH_TARGET}" PROPERTY AROS_FETCH_DESTINATION)
    get_property(_fetch_stamp TARGET "${HC_FETCH_TARGET}" PROPERTY AROS_FETCH_COMPLETION_STAMP)
    if(NOT _fetched OR NOT _fetch_stamp)
        message(FATAL_ERROR
            "${HC_MMAKE_ID}: ${HC_FETCH_TARGET} is not a complete fetch owner")
    endif()

    cmake_path(ABSOLUTE_PATH CMAKE_BINARY_DIR NORMALIZE OUTPUT_VARIABLE _build_root)
    foreach(_kind IN ITEMS SOURCE_DIR BINARY_DIR INSTALL_PREFIX)
        cmake_path(ABSOLUTE_PATH HC_${_kind}
            BASE_DIRECTORY "${_build_root}" NORMALIZE OUTPUT_VARIABLE _${_kind})
    endforeach()
    cmake_path(IS_PREFIX _fetched "${_SOURCE_DIR}" NORMALIZE _inside)
    if(NOT _inside)
        message(FATAL_ERROR
            "${HC_MMAKE_ID}: source is outside fetch destination: ${_SOURCE_DIR}")
    endif()
    # The binary directory is removed before each build.
    set(_private "${_build_root}/gen/external-cmake")
    cmake_path(IS_PREFIX _private "${_BINARY_DIR}" NORMALIZE _inside)
    if(NOT _inside OR _BINARY_DIR STREQUAL _private)
        message(FATAL_ERROR
            "${HC_MMAKE_ID}: binary directory must be a private child of ${_private}: ${_BINARY_DIR}")
    endif()
    cmake_path(IS_PREFIX _build_root "${_INSTALL_PREFIX}" NORMALIZE _inside)
    if(NOT _inside OR _INSTALL_PREFIX STREQUAL _build_root)
        message(FATAL_ERROR
            "${HC_MMAKE_ID}: install prefix escapes the build tree: ${_INSTALL_PREFIX}")
    endif()

    set(_compilers "")
    foreach(_pair IN ITEMS "C|CC|cc" "CXX|CXX|c++")
        string(REPLACE "|" ";" _pair "${_pair}")
        list(GET _pair 0 _language)
        list(GET _pair 1 _variable)
        list(GET _pair 2 _compiler)
        if(AROS_HOST_${_variable})
            set(_compiler "${AROS_HOST_${_variable}}")
        endif()
        list(APPEND _compilers "-DCMAKE_${_language}_COMPILER=${_compiler}")
    endforeach()
    set(_cache "")
    if(AROS_COMPILER_CACHE_MODE)
        list(APPEND _cache "-DAROS_COMPILER_CACHE_MODE=${AROS_COMPILER_CACHE_MODE}")
        if(AROS_COMPILER_CACHE_EXECUTABLE)
            list(APPEND _cache
                "-DAROS_COMPILER_CACHE_EXECUTABLE=${AROS_COMPILER_CACHE_EXECUTABLE}")
        endif()
    endif()
    set(_defaults "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/ExternalCompilerDefaults.cmake")
    set(_stamp "${_BINARY_DIR}/.aros-${HC_MMAKE_ID}-installed")
    aros_nested_build_pool(_pool)
    add_custom_command(
        OUTPUT "${_stamp}"
        # A clean cache keeps no option of an earlier version.
        COMMAND "${CMAKE_COMMAND}" -E rm -rf "${_BINARY_DIR}"
        COMMAND "${CMAKE_COMMAND}" -S "${_SOURCE_DIR}" -B "${_BINARY_DIR}"
            -G "${CMAKE_GENERATOR}"
            "-DCMAKE_MAKE_PROGRAM=${CMAKE_MAKE_PROGRAM}"
            ${HC_OPTIONS}
            "-DCMAKE_INSTALL_PREFIX=${_INSTALL_PREFIX}"
            ${_compilers} ${_cache}
            -C "${_defaults}"
        COMMAND "${CMAKE_COMMAND}" --build "${_BINARY_DIR}"
        COMMAND "${CMAKE_COMMAND}" --install "${_BINARY_DIR}"
        COMMAND "${CMAKE_COMMAND}" -E touch "${_stamp}"
        DEPENDS "${_fetch_stamp}" "${_defaults}"
            "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/CompilerCache.cmake"
        COMMENT "Building ${HC_MMAKE_ID} for the build machine"
        ${_pool}
        VERBATIM
        COMMAND_EXPAND_LISTS)
    add_custom_target("${HC_MMAKE_ID}" DEPENDS "${_stamp}")
    add_library("${HC_PROVIDER_TARGET}" INTERFACE)
    add_dependencies("${HC_PROVIDER_TARGET}" "${HC_MMAKE_ID}")
endfunction()
