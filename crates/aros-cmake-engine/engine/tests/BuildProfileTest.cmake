cmake_minimum_required(VERSION 3.22)
# The build profile decides CMAKE_COMPILE_WARNING_AS_ERROR. Each case runs in
# its own script process so a FATAL_ERROR can be observed.

if(DEFINED ENV{TMPDIR} AND NOT "$ENV{TMPDIR}" STREQUAL "")
    set(_temp_root "$ENV{TMPDIR}")
else()
    set(_temp_root "/tmp")
endif()
string(RANDOM LENGTH 16 ALPHABET 0123456789abcdef _suffix)
set(_root "${_temp_root}/aros-build-profile-${_suffix}")
file(MAKE_DIRECTORY "${_root}")
get_filename_component(_engine "${CMAKE_CURRENT_LIST_DIR}/.." ABSOLUTE)

# name, preset lines, expected result (strict, relaxed or an error fragment)
function(_profile_case name setup expected)
    set(_script "${_root}/${name}.cmake")
    file(WRITE "${_script}" "${setup}\n"
        "include(\"${_engine}/BuildProfile.cmake\")\n"
        "aros_apply_build_profile()\n"
        "message(\"RESULT=\${AROS_EFFECTIVE_BUILD_PROFILE}:\${CMAKE_COMPILE_WARNING_AS_ERROR}\")\n")
    execute_process(COMMAND "${CMAKE_COMMAND}" -P "${_script}"
        RESULT_VARIABLE _result OUTPUT_VARIABLE _out ERROR_VARIABLE _err)
    set(_log "${_out}${_err}")
    if(expected STREQUAL "strict")
        set(_want "RESULT=strict:ON")
    elseif(expected STREQUAL "relaxed")
        set(_want "RESULT=relaxed:OFF")
    else()
        if(_result EQUAL 0 OR NOT _log MATCHES "${expected}")
            message(FATAL_ERROR "build profile ${name}: expected failure '${expected}'\n${_log}")
        endif()
        return()
    endif()
    if(NOT _result EQUAL 0 OR NOT _log MATCHES "${_want}")
        message(FATAL_ERROR "build profile ${name}: expected ${_want}\n${_log}")
    endif()
endfunction()

_profile_case(default "" relaxed)
_profile_case(strict "set(AROS_BUILD_PROFILE strict)" strict)
_profile_case(relaxed "set(AROS_BUILD_PROFILE relaxed)" relaxed)
# A direct CMake configure keeps working without a profile.
_profile_case(legacy_on "set(CMAKE_COMPILE_WARNING_AS_ERROR ON)" strict)
_profile_case(legacy_off "set(CMAKE_COMPILE_WARNING_AS_ERROR OFF)" relaxed)
# A consistent explicit setting is accepted, a contradicting one is not.
_profile_case(strict_on
    "set(AROS_BUILD_PROFILE strict)\nset(CMAKE_COMPILE_WARNING_AS_ERROR ON)" strict)
_profile_case(strict_off
    "set(AROS_BUILD_PROFILE strict)\nset(CMAKE_COMPILE_WARNING_AS_ERROR OFF)"
    "contradicts")
_profile_case(relaxed_on
    "set(AROS_BUILD_PROFILE relaxed)\nset(CMAKE_COMPILE_WARNING_AS_ERROR ON)"
    "contradicts")
_profile_case(unknown "set(AROS_BUILD_PROFILE pedantic)" "must be strict or relaxed")

file(REMOVE_RECURSE "${_root}")
message(STATUS "Build profile test passed")
