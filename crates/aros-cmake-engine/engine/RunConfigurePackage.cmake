# Configures, builds and installs one package for ConfigurePackage.cmake.
cmake_minimum_required(VERSION 3.22)

include("${CMAKE_CURRENT_LIST_DIR}/NestedJobs.cmake")
include("${CONTRACT}")

function(_run step)
    set(_log "${CP_BINARY_DIR}/aros-${step}.log")
    execute_process(COMMAND ${ARGN}
        WORKING_DIRECTORY "${CP_BINARY_DIR}"
        RESULT_VARIABLE _result
        OUTPUT_FILE "${_log}" ERROR_FILE "${_log}")
    if(NOT _result STREQUAL "0")
        file(STRINGS "${_log}" _lines)
        list(LENGTH _lines _count)
        if(_count GREATER 40)
            math(EXPR _start "${_count} - 40")
            list(SUBLIST _lines ${_start} -1 _lines)
        endif()
        list(JOIN _lines "\n" _tail)
        message(FATAL_ERROR
            "${CP_MMAKE_ID}: ${step} failed (${_result}), see ${_log}\n${_tail}")
    endif()
endfunction()

if(NOT EXISTS "${CP_SOURCE_DIR}/configure")
    message(FATAL_ERROR "${CP_MMAKE_ID}: ${CP_SOURCE_DIR} has no configure script")
endif()
file(REMOVE_RECURSE "${CP_BINARY_DIR}")
file(MAKE_DIRECTORY "${CP_BINARY_DIR}")

# Only the recipe decides about flags. The callers' settings stay outside.
foreach(_name IN ITEMS CC CXX CPP CXXCPP LD AS AR NM RANLIB STRIP OBJCOPY LIBS
        CFLAGS CXXFLAGS CPPFLAGS LDFLAGS CONFIG_SITE DESTDIR MAKEFLAGS MFLAGS
        GNUMAKEFLAGS MAKELEVEL)
    unset(ENV{${_name}})
endforeach()
set(ENV{PATH} "${CP_TOOLS}:$ENV{PATH}")

if(CP_TOUCH)
    # Unpacking and patching order the files of autoconf and automake at
    # random. Equal time stamps keep make from regenerating them.
    _run(touch find "${CP_SOURCE_DIR}" -exec touch -c -r "${CP_SOURCE_DIR}/configure" {} +)
endif()

set(_environment "${CMAKE_COMMAND}" -E env ${CP_ENVIRONMENT})
_run(configure ${_environment} sh "${CP_SOURCE_DIR}/configure" ${CP_CONFIGURE_OPTIONS})

if(NOT CP_BUILD_ENVIRONMENT)
    set(_environment "")
endif()
# The surrounding build is running other work at the same time.
cmake_host_system_information(RESULT _jobs QUERY NUMBER_OF_LOGICAL_CORES)
math(EXPR _jobs "(${_jobs} + 1) / 2")
aros_nested_make_jobs("${CP_MAKE}" "${_jobs}" _make_flags _jobs)
set(ENV{MAKEFLAGS} "${_make_flags}")
_run(build ${_environment} "${CP_MAKE}" ${_jobs})
unset(ENV{MAKEFLAGS})
if(NOT CP_INSTALL_TARGET)
    return()
endif()

set(_stage "${CP_BINARY_DIR}/aros-stage")
_run(install ${_environment} "${CP_MAKE}" "PROGDIR=${CP_INSTALL_PROGDIR}"
    ${CP_INSTALL_OPTIONS} "DESTDIR=${_stage}" "${CP_INSTALL_TARGET}")
file(GLOB_RECURSE _files LIST_DIRECTORIES FALSE RELATIVE "${_stage}" "${_stage}/*")
if(NOT _files)
    message(FATAL_ERROR "${CP_MMAKE_ID}: the package installs no file")
endif()
foreach(_file IN LISTS _files)
    cmake_path(IS_PREFIX CP_BUILD_ROOT "/${_file}" NORMALIZE _owned)
    if(NOT _owned)
        message(FATAL_ERROR
            "${CP_MMAKE_ID}: /${_file} would be installed outside the build tree")
    endif()
endforeach()
list(SORT _files)
list(TRANSFORM _files PREPEND "/")
list(JOIN _files "\n" _manifest)
file(WRITE "${CP_MANIFEST}" "${_manifest}\n")
file(COPY "${_stage}${CP_BUILD_ROOT}/" DESTINATION "${CP_BUILD_ROOT}")
file(REMOVE_RECURSE "${_stage}")
