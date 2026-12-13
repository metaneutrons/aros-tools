cmake_minimum_required(VERSION 3.22)

# Run without a shell. Publish captured stdout atomically, or require the
# entire set of files named by a direct generator before accepting success.
foreach(_required RUN_OWNER RUN_PYTHON RUN_SCRIPT RUN_OUTPUT_COUNT RUN_BUILD_ROOT RUN_STDOUT)
    if(NOT DEFINED ${_required} OR "${${_required}}" STREQUAL "")
        message(FATAL_ERROR "RunPythonRecipe: ${_required} is required")
    endif()
endforeach()

if(NOT RUN_OUTPUT_COUNT MATCHES "^[1-9][0-9]*$" OR (RUN_STDOUT AND NOT RUN_OUTPUT_COUNT EQUAL 1))
    message(FATAL_ERROR "${RUN_OWNER}: invalid output count")
endif()
math(EXPR _last "${RUN_OUTPUT_COUNT} - 1")
set(_outputs "")
foreach(_index RANGE 0 ${_last})
    set(_path "${RUN_OUTPUT_${_index}}")
    cmake_path(IS_PREFIX RUN_BUILD_ROOT "${_path}" NORMALIZE _owned)
    if(NOT _owned OR IS_DIRECTORY "${_path}" OR IS_SYMLINK "${_path}")
        message(FATAL_ERROR "${RUN_OWNER}: invalid build output ${_path}")
    endif()
    list(APPEND _outputs "${_path}")
endforeach()
if(NOT EXISTS "${RUN_PYTHON}")
    message(FATAL_ERROR "${RUN_OWNER}: Python interpreter vanished: ${RUN_PYTHON}")
endif()
if(NOT EXISTS "${RUN_SCRIPT}")
    message(FATAL_ERROR "${RUN_OWNER}: generator script is missing: ${RUN_SCRIPT}")
endif()
if(DEFINED RUN_WORKING_DIRECTORY AND NOT RUN_WORKING_DIRECTORY STREQUAL "")
    set(_working_directory "${RUN_WORKING_DIRECTORY}")
else()
    get_filename_component(_working_directory "${RUN_SCRIPT}" DIRECTORY)
endif()
if(NOT IS_DIRECTORY "${_working_directory}")
    message(FATAL_ERROR
        "${RUN_OWNER}: generator working directory is missing: ${_working_directory}")
endif()

if(NOT DEFINED RUN_ARGUMENT_COUNT)
    set(RUN_ARGUMENT_COUNT 0)
endif()
if(NOT RUN_ARGUMENT_COUNT MATCHES "^[0-9]+$")
    message(FATAL_ERROR
        "${RUN_OWNER}: invalid Python argument count '${RUN_ARGUMENT_COUNT}'")
endif()

if(RUN_PYTHON_PATH)
    set(ENV{PYTHONPATH} "${RUN_PYTHON_PATH}")
    set(ENV{PYTHONNOUSERSITE} 1)
    set(ENV{PYTHONDONTWRITEBYTECODE} 1)
endif()
set(_command "${RUN_PYTHON}" "${RUN_SCRIPT}")
if(RUN_ARGUMENT_COUNT GREATER 0)
    math(EXPR _argument_last "${RUN_ARGUMENT_COUNT} - 1")
    foreach(_index RANGE 0 ${_argument_last})
        if(NOT DEFINED RUN_ARGUMENT_${_index})
            message(FATAL_ERROR
                "${RUN_OWNER}: missing Python argument ${_index}")
        endif()
        list(APPEND _command "${RUN_ARGUMENT_${_index}}")
    endforeach()
endif()

if(NOT RUN_STDOUT)
    # A previous invocation must not mask a missing member of a new set.
    file(REMOVE ${_outputs})
    execute_process(COMMAND ${_command} WORKING_DIRECTORY "${_working_directory}"
        ERROR_VARIABLE _stderr RESULT_VARIABLE _result)
    foreach(_path IN LISTS _outputs)
        if(NOT _result STREQUAL "0" OR NOT EXISTS "${_path}" OR IS_DIRECTORY "${_path}" OR IS_SYMLINK "${_path}")
            file(REMOVE ${_outputs})
            message(FATAL_ERROR
                "${RUN_OWNER}: generator failed or incomplete at ${_path} (status ${_result}): ${_stderr}")
        endif()
    endforeach()
    return()
endif()

set(RUN_OUTPUT "${RUN_OUTPUT_0}")
set(_temporary "${RUN_OUTPUT}.aros-python-tmp")
file(REMOVE "${_temporary}")

execute_process(
    COMMAND ${_command}
    WORKING_DIRECTORY "${_working_directory}"
    OUTPUT_FILE "${_temporary}"
    ERROR_VARIABLE _stderr
    RESULT_VARIABLE _result)
if(NOT _result STREQUAL "0")
    file(REMOVE "${_temporary}")
    string(STRIP "${_stderr}" _stderr)
    message(FATAL_ERROR
        "${RUN_OWNER}: Python generator failed with exit ${_result}\n"
        "script: ${RUN_SCRIPT}\n"
        "stderr: ${_stderr}")
endif()

file(RENAME "${_temporary}" "${RUN_OUTPUT}" RESULT _rename_error)
if(NOT _rename_error STREQUAL "0")
    file(REMOVE "${_temporary}")
    message(FATAL_ERROR
        "${RUN_OWNER}: cannot publish ${RUN_OUTPUT}: ${_rename_error}")
endif()
