# A configure feature is optional only when the actual target compiler rejects
# the requested spelling. Probe compile-only, without linking a host executable.
include(CheckCompilerFlag)

function(_aros_feature_choices spec out_lang out_choices)
    if(NOT spec MATCHES "^AROS_PROBE:(C|CXX):(-[fmW][A-Za-z0-9_+=.-]+(,-[fmW][A-Za-z0-9_+=.-]+)*)$")
        message(FATAL_ERROR "Invalid compiler feature request: ${spec}")
    endif()
    set(lang "${CMAKE_MATCH_1}")
    string(REPLACE "," ";" choices "${CMAKE_MATCH_2}")
    set(${out_lang} "${lang}" PARENT_SCOPE)
    set(${out_choices} "${choices}" PARENT_SCOPE)
endfunction()

# check_compiler_flag uses the cross compiler in this project. A host program
# must negotiate optional spellings with the driver that builds its objects.
function(_aros_host_compile_options out lane compiler)
    set(_options "")
    foreach(_option IN LISTS ARGN)
        if(NOT _option MATCHES "^AROS_PROBE:")
            list(APPEND _options "${_option}")
            continue()
        endif()
        _aros_feature_choices("${_option}" lang choices)
        if(NOT lang STREQUAL lane)
            continue()
        endif()
        if(lang STREQUAL "CXX")
            set(_language c++)
        else()
            set(_language c)
        endif()
        set(_flags ${AROS_HOST_${lang}FLAGS})
        list(REMOVE_ITEM _flags "-w")
        string(SHA256 _identity "${compiler}|${lang}|${_flags}")
        set(_root "${CMAKE_BINARY_DIR}/CMakeFiles/aros-host-features/${_identity}")
        file(MAKE_DIRECTORY "${_root}")
        if(NOT EXISTS "${_root}/probe.c")
            file(WRITE "${_root}/probe.c" "int main(void) { return 0; }\n")
        endif()
        foreach(_flag IN ITEMS BASE ${choices})
            string(REGEX REPLACE "^-Wno-(error=)?" "-W" _probe "${_flag}")
            if(_flag STREQUAL "BASE")
                set(_probe "")
            endif()
            string(SHA256 _key "${_identity}|${_probe}")
            get_property(_status GLOBAL PROPERTY "AROS_HOST_FEATURE_${_key}")
            if(NOT DEFINED _status)
                execute_process(
                    COMMAND "${compiler}" ${_flags} -Werror
                        ${_probe} -x "${_language}" -c "${_root}/probe.c" -o "${_root}/probe.o"
                    RESULT_VARIABLE _status ERROR_VARIABLE _diagnostic)
                set_property(GLOBAL PROPERTY "AROS_HOST_FEATURE_${_key}" "${_status}")
            endif()
            if(_flag STREQUAL "BASE")
                if(NOT _status STREQUAL "0")
                    message(FATAL_ERROR "Host ${lang} baseline failed: ${_diagnostic}")
                endif()
            elseif(_status STREQUAL "0")
                list(APPEND _options "${_flag}")
                break()
            endif()
        endforeach()
    endforeach()
    set(${out} "${_options}" PARENT_SCOPE)
endfunction()

function(_aros_compiler_feature out spec)
    _aros_feature_choices("${spec}" lang choices)
    if(NOT CMAKE_${lang}_COMPILER_LOADED)
        message(FATAL_ERROR "Cannot check ${spec} without the ${lang} compiler")
    endif()
    set(CMAKE_TRY_COMPILE_TARGET_TYPE STATIC_LIBRARY)
    set(CMAKE_REQUIRED_QUIET TRUE)
    set(CMAKE_REQUIRED_FLAGS "-Werror")
    string(SHA256 identity "${CMAKE_${lang}_COMPILER}|${CMAKE_${lang}_COMPILER_VERSION}|${CMAKE_${lang}_COMPILER_TARGET}|${CMAKE_${lang}_FLAGS}|${AROS_TARGET_CPU}|${AROS_TARGET_PLATFORM}")
    set(prefix "AROS_FEATURE_${lang}_${identity}")
    check_compiler_flag("${lang}" "" "${prefix}_BASE")
    if(NOT ${prefix}_BASE)
        message(FATAL_ERROR "Target ${lang} compiler baseline failed while testing ${spec}")
    endif()
    foreach(flag IN LISTS choices)
        # GCC can accept unknown negative warning switches without a diagnostic.
        string(REGEX REPLACE "^-Wno-(error=)?" "-W" probe "${flag}")
        string(SHA256 key "${flag}")
        set(result "${prefix}_${key}")
        if(NOT DEFINED ${result})
            check_compiler_flag("${lang}" "${probe}" "${result}")
            message(STATUS "AROS ${lang} feature ${flag} [${${result}}]")
        endif()
        if(${result})
            set(${out} "$<$<COMPILE_LANGUAGE:${lang}>:${flag}>" PARENT_SCOPE)
            return()
        endif()
    endforeach()
    set(${out} "" PARENT_SCOPE)
endfunction()

# aros_apply_flags(<target> DEFINES <d...> UNDEFINES <u...> COMPILE_OPTIONS <o...>)
#
# Applies the preprocessor state the transpiler resolved from USER_CPPFLAGS and
# USER_CFLAGS. Modules depend on these for semantics: rom/devs/ahci declares the
# method-base fields of its library base only under
# `#if defined(__OOP_NOMETHODBASES__)`, so the define decides whether the module
# compiles at all.
#
# Only simple defines and an allowlisted set of codegen options arrive here;
# warning bundles and shell-built defines are reported by the transpiler and
# deliberately not passed on.
function(aros_apply_flags target_name)
    set(multiValueArgs DEFINES UNDEFINES COMPILE_OPTIONS
        ARCH_DEFINES ARCH_COMPILE_OPTIONS)
    cmake_parse_arguments(FL "" "" "${multiValueArgs}" ${ARGN})

    # Architecture-conditional flags come from an `arch/.../make.opts` pulled in
    # with `-include`. arch/all-pc/timer/make.opts sets -DUSE_VBLANK_EMU, which
    # is what makes rom/timer/timer_intern.h declare tb_vblank_timerequest.
    set(_arch_defines "")
    foreach(pair IN LISTS FL_ARCH_DEFINES)
        string(FIND "${pair}" "|" sep)
        if(sep LESS 0)
            continue()
        endif()
        string(SUBSTRING "${pair}" 0 ${sep} tag)
        math(EXPR rest "${sep} + 1")
        string(SUBSTRING "${pair}" ${rest} -1 value)
        if(tag IN_LIST AROS_ARCH_INCLUDE_TAGS)
            list(APPEND _arch_defines "${value}")
        endif()
    endforeach()
    if(_arch_defines)
        list(REMOVE_DUPLICATES _arch_defines)
        target_compile_definitions(${target_name} PRIVATE ${_arch_defines})
    endif()

    set(_arch_opts "")
    foreach(pair IN LISTS FL_ARCH_COMPILE_OPTIONS)
        string(FIND "${pair}" "|" sep)
        if(sep LESS 0)
            continue()
        endif()
        string(SUBSTRING "${pair}" 0 ${sep} tag)
        math(EXPR rest "${sep} + 1")
        string(SUBSTRING "${pair}" ${rest} -1 value)
        if(tag IN_LIST AROS_ARCH_INCLUDE_TAGS)
            list(APPEND _arch_opts "${value}")
        endif()
    endforeach()
    # Header namespace switches must not be inferred from link-only flags.
    # Resolve them per compile target; the automatic POSIX include expressions
    # evaluate after all target properties and dependencies are known. Explicit
    # source-declared include paths remain explicit, as in the native driver.
    list(REMOVE_DUPLICATES _arch_opts)
    set(_compiler_opts "")
    foreach(_option IN LISTS _arch_opts FL_COMPILE_OPTIONS)
        if(_option MATCHES "^AROS_PROBE:")
            _aros_compiler_feature(_selected "${_option}")
            if(_selected)
                list(APPEND _compiler_opts "${_selected}")
            endif()
        elseif(_option MATCHES "^-std=(c|gnu)[0-9]+[a-z]?$")
            # A C dialect applies only to C sources of a mixed target.
            list(APPEND _compiler_opts "$<$<COMPILE_LANGUAGE:C>:${_option}>")
        elseif(_option STREQUAL "-noposixc")
            set_property(TARGET "${target_name}" PROPERTY AROS_NO_POSIXC_HEADERS TRUE)
            if(AROS_TOOLCHAIN STREQUAL "gnu")
                # Removing the engine's implicit directory alone does not
                # disable the installed GNU driver's -idirafter namespace.
                # The source compile contract must also reach its specs.
                list(APPEND _compiler_opts "${_option}")
            endif()
        else()
            list(APPEND _compiler_opts "${_option}")
        endif()
    endforeach()
    if(_compiler_opts)
        target_compile_options(${target_name} PRIVATE ${_compiler_opts})
    endif()

    if(FL_DEFINES)
        target_compile_definitions(${target_name} PRIVATE ${FL_DEFINES})
    endif()
    foreach(u IN LISTS FL_UNDEFINES)
        target_compile_options(${target_name} PRIVATE "-U${u}")
    endforeach()
endfunction()
