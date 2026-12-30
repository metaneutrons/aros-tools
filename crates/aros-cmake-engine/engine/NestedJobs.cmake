# Job limits of builds that run inside the AROS build. `aros build` describes
# its budget in the environment, see crates/aros-cli/src/build/jobs.rs.

# Sets <out_flags> to the MAKEFLAGS value and <out_arguments> to the arguments
# with which <make> respects the budget. <default> applies without a budget.
function(aros_nested_make_jobs make default out_flags out_arguments)
    set(_flags "")
    set(_jobs "${default}")
    if("$ENV{AROS_BUILD_JOBS}" MATCHES "^[1-9][0-9]*$")
        set(_jobs "$ENV{AROS_BUILD_JOBS}")
        if(NOT "$ENV{AROS_BUILD_JOBSERVER}" STREQUAL "")
            execute_process(COMMAND "${make}" --version
                OUTPUT_VARIABLE _version ERROR_QUIET)
            if(_version MATCHES "GNU Make ([0-9]+\\.[0-9]+)" AND
               NOT CMAKE_MATCH_1 VERSION_LESS 4.4)
                set(_flags " -j${_jobs} --jobserver-auth=fifo:$ENV{AROS_BUILD_JOBSERVER}")
                set(_jobs "")
            else()
                # This make cannot take tokens. It only has the job it runs in.
                set(_jobs 1)
            endif()
        endif()
    endif()
    if(_jobs)
        set(_jobs "-j${_jobs}")
    endif()
    set(${out_flags} "${_flags}" PARENT_SCOPE)
    set(${out_arguments} "${_jobs}" PARENT_SCOPE)
endfunction()

# Sets <out> to the job pool arguments of a rule that starts another build. An
# old Ninja cannot share its jobs, so only one nested build runs at a time.
function(aros_nested_build_pool out)
    set(${out} "" PARENT_SCOPE)
    if(NOT CMAKE_GENERATOR MATCHES "Ninja")
        return()
    endif()
    get_property(_known GLOBAL PROPERTY AROS_NESTED_BUILD_POOL SET)
    if(NOT _known)
        execute_process(COMMAND "${CMAKE_MAKE_PROGRAM}" --version
            OUTPUT_VARIABLE _version OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
        set(_pool "")
        if(NOT _version MATCHES "^[0-9]+\\.[0-9]+" OR _version VERSION_LESS 1.13)
            set(_pool JOB_POOL aros_nested_builds)
            set_property(GLOBAL APPEND PROPERTY JOB_POOLS aros_nested_builds=1)
        endif()
        set_property(GLOBAL PROPERTY AROS_NESTED_BUILD_POOL "${_pool}")
    endif()
    get_property(_pool GLOBAL PROPERTY AROS_NESTED_BUILD_POOL)
    set(${out} "${_pool}" PARENT_SCOPE)
endfunction()
