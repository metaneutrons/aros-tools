# Build profile: the warning policy of one build tree.
#
#   strict   warnings in AROS-owned code fail the build
#            (CMAKE_COMPILE_WARNING_AS_ERROR); fetched Port code keeps its
#            own policy and only reports warnings
#            (_aros_relax_port_warning_policy in AROS.cmake)
#   relaxed  warnings are reported and never fail the build
#
# `aros build --build-profile` passes AROS_BUILD_PROFILE. A tree configured
# directly with CMake may leave it empty and set
# CMAKE_COMPILE_WARNING_AS_ERROR itself, as before. A profile and a
# contradicting CMAKE_COMPILE_WARNING_AS_ERROR are rejected.

function(aros_apply_build_profile)
    set(_profile "${AROS_BUILD_PROFILE}")
    if(_profile STREQUAL "")
        if(CMAKE_COMPILE_WARNING_AS_ERROR)
            set(_profile strict)
        else()
            set(_profile relaxed)
        endif()
        set(_origin "CMAKE_COMPILE_WARNING_AS_ERROR")
    elseif(_profile STREQUAL "strict" OR _profile STREQUAL "relaxed")
        set(_origin "AROS_BUILD_PROFILE")
        if(DEFINED CMAKE_COMPILE_WARNING_AS_ERROR)
            if(CMAKE_COMPILE_WARNING_AS_ERROR AND _profile STREQUAL "relaxed")
                set(_conflict TRUE)
            elseif(NOT CMAKE_COMPILE_WARNING_AS_ERROR AND _profile STREQUAL "strict")
                set(_conflict TRUE)
            endif()
            if(_conflict)
                message(FATAL_ERROR
                    "AROS_BUILD_PROFILE=${_profile} contradicts "
                    "CMAKE_COMPILE_WARNING_AS_ERROR=${CMAKE_COMPILE_WARNING_AS_ERROR}; "
                    "set only the build profile")
            endif()
        endif()
    else()
        message(FATAL_ERROR
            "AROS_BUILD_PROFILE must be strict or relaxed, not '${_profile}'")
    endif()

    if(_profile STREQUAL "strict")
        set(CMAKE_COMPILE_WARNING_AS_ERROR ON PARENT_SCOPE)
    else()
        set(CMAKE_COMPILE_WARNING_AS_ERROR OFF PARENT_SCOPE)
    endif()
    set(AROS_EFFECTIVE_BUILD_PROFILE "${_profile}" PARENT_SCOPE)
    message(STATUS "AROS: build profile ${_profile} (from ${_origin})")
endfunction()
