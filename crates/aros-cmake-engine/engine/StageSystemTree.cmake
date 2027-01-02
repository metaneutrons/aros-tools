include_guard(GLOBAL)

# Copy a finished SYS tree to the place a medium is made from.
#
# aros_stage_system_tree(NAME <target> SYS_DIR <directory> STAGE_DIR <directory>
#                        CPU_SIGNATURE <cpu> STARTUP_SOURCE <file>)
#
# The copy gets what every medium needs and a SYS tree may lack: the signature
# AROS.boot and the Startup-Sequence. The SYS tree itself stays as it is. NAME
# is the target for messages. The caller checks that STAGE_DIR is its own.
function(aros_stage_system_tree)
    cmake_parse_arguments(_arg "" "NAME;SYS_DIR;STAGE_DIR;CPU_SIGNATURE;STARTUP_SOURCE" "" ${ARGN})
    foreach(_required IN ITEMS NAME SYS_DIR STAGE_DIR CPU_SIGNATURE STARTUP_SOURCE)
        if("${_arg_${_required}}" STREQUAL "")
            message(FATAL_ERROR "aros_stage_system_tree requires ${_required}")
        endif()
    endforeach()
    file(REMOVE_RECURSE "${_arg_STAGE_DIR}")
    execute_process(
        COMMAND "${CMAKE_COMMAND}" -E copy_directory "${_arg_SYS_DIR}" "${_arg_STAGE_DIR}"
        RESULT_VARIABLE _result)
    if(NOT _result EQUAL 0)
        message(FATAL_ERROR "${_arg_NAME} could not isolate the SYS tree")
    endif()
    # Publishing a package leaves its lock file next to it. The name is that of
    # is_publication_journal_lock_name() in aros-common.
    file(GLOB_RECURSE _locks LIST_DIRECTORIES false "${_arg_STAGE_DIR}/.aros-lock-*")
    foreach(_lock IN LISTS _locks)
        if(_lock MATCHES "/\\.aros-lock-[0-9a-f]+-0000000000000000$")
            file(REMOVE "${_lock}")
        endif()
    endforeach()
    # MetaMake's `boot` target writes `$(CPU)\n` as AROS.boot. Without this
    # signature, DOS correctly rejects even a present, mountable volume as
    # unbootable.
    set(_signature "${_arg_STAGE_DIR}/AROS.boot")
    if(IS_SYMLINK "${_signature}" OR
       (EXISTS "${_signature}" AND IS_DIRECTORY "${_signature}"))
        message(FATAL_ERROR "${_arg_NAME} refuses an unsafe AROS.boot")
    endif()
    if(EXISTS "${_signature}")
        file(SIZE "${_signature}" _size)
        string(LENGTH "${_arg_CPU_SIGNATURE}\n" _expected_size)
        if(NOT _size EQUAL _expected_size)
            message(FATAL_ERROR "${_arg_NAME} has a mismatched AROS.boot")
        endif()
        file(READ "${_signature}" _existing)
        if(NOT _existing STREQUAL "${_arg_CPU_SIGNATURE}\n")
            message(FATAL_ERROR "${_arg_NAME} has a mismatched AROS.boot")
        endif()
    else()
        file(WRITE "${_signature}" "${_arg_CPU_SIGNATURE}\n")
    endif()
    file(MAKE_DIRECTORY "${_arg_STAGE_DIR}/S")
    execute_process(
        COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${_arg_STARTUP_SOURCE}" "${_arg_STAGE_DIR}/S/Startup-Sequence"
        RESULT_VARIABLE _result)
    if(NOT _result EQUAL 0)
        message(FATAL_ERROR "${_arg_NAME} could not stage Startup-Sequence")
    endif()
endfunction()
