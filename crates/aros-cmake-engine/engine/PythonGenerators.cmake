include(CMakeParseArguments)
include("${CMAKE_CURRENT_LIST_DIR}/Origins.cmake")

# aros_bind_python_output_consumers(
#     OWNER <python-generator-owner>
#     CONSUMERS <compile-targets...>)
#
# Binds an already declared Python-output owner to compile targets. This is a
# separate operation because generated sources must be registered before a
# concrete target is declared, while that target can only be named as a
# dependency afterwards.
function(aros_bind_python_output_consumers)
    set(oneValueArgs OWNER)
    set(multiValueArgs CONSUMERS)
    cmake_parse_arguments(PB "" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})
    if(PB_UNPARSED_ARGUMENTS OR PB_KEYWORDS_MISSING_VALUES OR
       NOT PB_OWNER OR NOT PB_CONSUMERS)
        message(FATAL_ERROR
            "aros_bind_python_output_consumers requires OWNER and CONSUMERS")
    endif()
    if(NOT PB_OWNER MATCHES "^[A-Za-z0-9_.+-]+$" OR
       NOT TARGET "${PB_OWNER}")
        message(FATAL_ERROR
            "${PB_OWNER}: missing Python-generator owner target")
    endif()
    get_target_property(_is_python_owner "${PB_OWNER}"
        AROS_PYTHON_OUTPUT_OWNER)
    if(NOT _is_python_owner)
        message(FATAL_ERROR
            "${PB_OWNER}: target is not a Python-generator owner")
    endif()

    list(REMOVE_DUPLICATES PB_CONSUMERS)
    foreach(_consumer IN LISTS PB_CONSUMERS)
        if(NOT TARGET "${_consumer}")
            message(FATAL_ERROR
                "${PB_OWNER}: missing Python-generator consumer ${_consumer}")
        endif()
        get_target_property(_consumer_type "${_consumer}" TYPE)
        if(NOT _consumer_type MATCHES
           "^(EXECUTABLE|STATIC_LIBRARY|SHARED_LIBRARY|MODULE_LIBRARY|OBJECT_LIBRARY)$")
            message(FATAL_ERROR
                "${PB_OWNER}: Python-generator consumer ${_consumer} does not compile")
        endif()
        add_dependencies("${_consumer}" "${PB_OWNER}")
    endforeach()
endfunction()

# aros_generate_python_outputs(
#     OWNER <target>
#     SOURCE_ROOT <fetched-source-root>
#     BUILD_ROOT <private-generated-root>
#     FETCH_TARGET <fetch-owner>
#     [DRIVER_SCRIPT <repository-owned-adapter>]
#     [REQUIRE_FLEX_BISON]
#     [PACKAGE_FETCH_TARGETS <fetch-owners...>
#      PACKAGE_SOURCE_ROOTS <unpacked-roots...>
#      PACKAGE_PYTHON_PATHS <root-relative-import-paths...>]
#     [SOURCE_INPUTS <source-relative-files...>]
#     [LOCAL_INPUTS <repository-owned-regular-files...>]
#     [CONSUMERS <compile-targets...>]
#     JOB
#       SCRIPT <source-relative-python-file-or-local-script>
#       [LOCAL_SCRIPT]
#       OUTPUT <build-relative-product>
#       [SIBLINGS <further-build-relative-products-of-the-same-command...>]
#       [DEPENDS_ON_OUTPUTS <earlier-build-relative-products...>]
#       [ARGUMENTS <generator-arguments...>]
#     [JOB ...])
#
# Declares one output-tracked command per Python/stdout generator and groups all
# products under OWNER.  The source scripts and shared inputs are side effects
# of FETCH_TARGET, so the fetch completion stamp is the only file dependency:
# naming not-yet-unpacked files directly would make a fresh Ninja graph fail
# before the fetch rule can create them.  The runner verifies those inputs once
# the stamp is current and replaces each product only after Python succeeds.
function(aros_generate_python_outputs)
    set(_raw_arguments ${ARGN})
    list(FIND _raw_arguments "JOB" _first_job)
    if(_first_job LESS 0)
        message(FATAL_ERROR
            "aros_generate_python_outputs requires at least one JOB")
    endif()

    list(SUBLIST _raw_arguments 0 ${_first_job} _common_arguments)
    set(oneValueArgs OWNER SOURCE_ROOT BUILD_ROOT FETCH_TARGET DRIVER_SCRIPT)
    set(multiValueArgs SOURCE_INPUTS LOCAL_INPUTS CONSUMERS PACKAGE_FETCH_TARGETS
        PACKAGE_SOURCE_ROOTS PACKAGE_PYTHON_PATHS)
    cmake_parse_arguments(PG "REQUIRE_FLEX_BISON" "${oneValueArgs}" "${multiValueArgs}"
        ${_common_arguments})
    if(PG_UNPARSED_ARGUMENTS OR PG_KEYWORDS_MISSING_VALUES)
        message(FATAL_ERROR
            "aros_generate_python_outputs received malformed common arguments")
    endif()
    foreach(_required IN ITEMS OWNER SOURCE_ROOT BUILD_ROOT FETCH_TARGET)
        if(NOT PG_${_required})
            message(FATAL_ERROR
                "aros_generate_python_outputs requires ${_required}")
        endif()
    endforeach()
    foreach(_name IN ITEMS PG_OWNER PG_FETCH_TARGET)
        if(NOT "${${_name}}" MATCHES "^[A-Za-z0-9_.+-]+$")
            message(FATAL_ERROR
                "${PG_OWNER}: invalid Python-generator target name '${${_name}}'")
        endif()
    endforeach()
    if(TARGET "${PG_OWNER}")
        message(FATAL_ERROR
            "${PG_OWNER}: Python-generator owner target was already declared")
    endif()
    if(NOT TARGET "${PG_FETCH_TARGET}")
        message(FATAL_ERROR
            "${PG_OWNER}: missing Python-generator fetch target ${PG_FETCH_TARGET}")
    endif()

    cmake_path(ABSOLUTE_PATH AROS_SOURCE_DIR NORMALIZE
        OUTPUT_VARIABLE _repository_root)
    file(REAL_PATH "${_repository_root}" _repository_real_root)
    if(PG_DRIVER_SCRIPT)
        if("${PG_DRIVER_SCRIPT}" MATCHES "[;\"$\\\r\n]")
            message(FATAL_ERROR
                "${PG_OWNER}: unsafe Python-generator driver path '${PG_DRIVER_SCRIPT}'")
        endif()
        cmake_path(ABSOLUTE_PATH PG_DRIVER_SCRIPT
            BASE_DIRECTORY "${_repository_root}" NORMALIZE
            OUTPUT_VARIABLE _driver)
        cmake_path(IS_PREFIX _repository_root "${_driver}" NORMALIZE
            _driver_is_owned)
        # Bundled adapters are part of the engine identity. Only these
        # exact files may live outside the selected source checkout.
        file(REAL_PATH "${_driver}" _driver_real)
        cmake_path(IS_PREFIX _repository_real_root "${_driver_real}" NORMALIZE _driver_source_owned)
        set(_engine_drivers
            "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/generators/recipe.py")
        if(_driver IN_LIST _engine_drivers AND NOT IS_SYMLINK "${_driver}")
            file(REAL_PATH "${CMAKE_CURRENT_FUNCTION_LIST_DIR}" _engine_root)
            cmake_path(IS_PREFIX _engine_root "${_driver_real}" NORMALIZE _driver_is_owned)
        elseif(NOT _driver_source_owned)
            set(_driver_is_owned FALSE)
        endif()
        if(NOT _driver_is_owned OR _driver STREQUAL _repository_root OR
           NOT EXISTS "${_driver}" OR IS_DIRECTORY "${_driver}")
            message(FATAL_ERROR
                "${PG_OWNER}: driver is missing or outside the source tree: ${_driver}")
        endif()
    else()
        set(_driver "")
    endif()

    get_property(_fetch_destination TARGET "${PG_FETCH_TARGET}"
        PROPERTY AROS_FETCH_DESTINATION)
    get_property(_fetch_stamp TARGET "${PG_FETCH_TARGET}"
        PROPERTY AROS_FETCH_COMPLETION_STAMP)
    if(NOT _fetch_destination OR NOT _fetch_stamp)
        message(FATAL_ERROR
            "${PG_OWNER}: ${PG_FETCH_TARGET} is not a complete fetch owner")
    endif()

    # Python is a host tool even in a cross build. Resolve and execute it while
    # configuring, so a missing or unusable interpreter never becomes a late,
    # opaque custom-command failure.
    find_package(Python3 COMPONENTS Interpreter QUIET)
    if(NOT Python3_Interpreter_FOUND OR NOT Python3_EXECUTABLE)
        message(FATAL_ERROR
            "${PG_OWNER}: a working Python 3 interpreter is required; install python3 or set Python3_EXECUTABLE")
    endif()
    execute_process(
        COMMAND "${Python3_EXECUTABLE}" -c
            "import sys; raise SystemExit(0 if sys.version_info.major == 3 else 1)"
        RESULT_VARIABLE _python_probe_result
        OUTPUT_QUIET
        ERROR_QUIET
        TIMEOUT 10)
    if(NOT "${_python_probe_result}" STREQUAL "0")
        message(FATAL_ERROR
            "${PG_OWNER}: Python3_EXECUTABLE is not a usable Python 3 interpreter: ${Python3_EXECUTABLE}")
    endif()

    foreach(_path_var IN ITEMS PG_SOURCE_ROOT PG_BUILD_ROOT
            _fetch_destination _fetch_stamp)
        if("${${_path_var}}" MATCHES "[;\"$\\\r\n]")
            message(FATAL_ERROR
                "${PG_OWNER}: unsafe Python-generator path '${${_path_var}}'")
        endif()
    endforeach()
    cmake_path(ABSOLUTE_PATH _fetch_destination
        BASE_DIRECTORY "${CMAKE_BINARY_DIR}" NORMALIZE
        OUTPUT_VARIABLE _fetch_destination)
    cmake_path(ABSOLUTE_PATH PG_SOURCE_ROOT
        BASE_DIRECTORY "${_fetch_destination}" NORMALIZE
        OUTPUT_VARIABLE _source_root)
    cmake_path(IS_PREFIX _fetch_destination "${_source_root}" NORMALIZE
        _source_is_fetched)
    if(NOT _source_is_fetched)
        message(FATAL_ERROR
            "${PG_OWNER}: SOURCE_ROOT must lie in the fetch destination: ${_source_root}")
    endif()

    cmake_path(ABSOLUTE_PATH CMAKE_BINARY_DIR NORMALIZE
        OUTPUT_VARIABLE _binary_root)
    set(_generated_root "${_binary_root}/gen")
    cmake_path(NORMAL_PATH _generated_root)
    cmake_path(ABSOLUTE_PATH PG_BUILD_ROOT
        BASE_DIRECTORY "${_generated_root}" NORMALIZE
        OUTPUT_VARIABLE _build_root)
    cmake_path(IS_PREFIX _generated_root "${_build_root}" NORMALIZE
        _build_is_generated)
    if(NOT _build_is_generated OR _build_root STREQUAL _generated_root)
        message(FATAL_ERROR
            "${PG_OWNER}: BUILD_ROOT must be a private child of ${_generated_root}: ${_build_root}")
    endif()
    cmake_path(IS_PREFIX _source_root "${_build_root}" NORMALIZE
        _source_contains_build)
    cmake_path(IS_PREFIX _build_root "${_source_root}" NORMALIZE
        _build_contains_source)
    if(_source_contains_build OR _build_contains_source)
        message(FATAL_ERROR
            "${PG_OWNER}: SOURCE_ROOT and BUILD_ROOT must not overlap")
    endif()

    # Optional pure-Python dependencies remain fetched private inputs. They are
    # never installed into or resolved from the host Python.
    list(LENGTH PG_PACKAGE_FETCH_TARGETS _package_count)
    foreach(_package_list IN ITEMS PG_PACKAGE_SOURCE_ROOTS PG_PACKAGE_PYTHON_PATHS)
        list(LENGTH ${_package_list} _package_list_length)
        if(NOT _package_list_length EQUAL _package_count)
            message(FATAL_ERROR
                "${PG_OWNER}: Python package declaration lists differ in length")
        endif()
        set(_package_count ${_package_list_length})
    endforeach()

    set(_package_fetch_targets "")
    set(_package_fetch_stamps "")
    set(_package_source_roots "")
    set(_package_python_paths "")
    if(_package_count GREATER 0)
        math(EXPR _last_package "${_package_count} - 1")
        foreach(_index RANGE 0 ${_last_package})
            list(GET PG_PACKAGE_FETCH_TARGETS ${_index} _package_fetch_target)
            list(GET PG_PACKAGE_SOURCE_ROOTS ${_index} _raw_package_root)
            list(GET PG_PACKAGE_PYTHON_PATHS ${_index} _raw_python_path)
            if(NOT _package_fetch_target MATCHES "^[A-Za-z0-9_.+-]+$" OR
               NOT TARGET "${_package_fetch_target}")
                message(FATAL_ERROR
                    "${PG_OWNER}: missing Python package fetch target ${_package_fetch_target}")
            endif()
            get_property(_package_destination TARGET "${_package_fetch_target}"
                PROPERTY AROS_FETCH_DESTINATION)
            get_property(_package_stamp TARGET "${_package_fetch_target}"
                PROPERTY AROS_FETCH_COMPLETION_STAMP)
            if(NOT _package_destination OR NOT _package_stamp)
                message(FATAL_ERROR
                    "${PG_OWNER}: ${_package_fetch_target} is not a complete fetch owner")
            endif()
            foreach(_package_path IN ITEMS _raw_package_root
                    _raw_python_path _package_destination
                    _package_stamp)
                if("${${_package_path}}" MATCHES "[;\"$\\\r\n]")
                    message(FATAL_ERROR
                        "${PG_OWNER}: unsafe Python package path '${${_package_path}}'")
                endif()
            endforeach()
            cmake_path(ABSOLUTE_PATH _package_destination
                BASE_DIRECTORY "${CMAKE_BINARY_DIR}" NORMALIZE
                OUTPUT_VARIABLE _package_destination)
            cmake_path(ABSOLUTE_PATH _raw_package_root
                BASE_DIRECTORY "${_package_destination}" NORMALIZE
                OUTPUT_VARIABLE _package_root)
            cmake_path(IS_PREFIX _package_destination "${_package_root}" NORMALIZE
                _package_root_is_fetched)
            if(NOT _package_root_is_fetched OR
               _package_root STREQUAL _package_destination)
                message(FATAL_ERROR
                    "${PG_OWNER}: Python package root escapes its fetch destination: ${_package_root}")
            endif()
            cmake_path(ABSOLUTE_PATH _raw_python_path
                BASE_DIRECTORY "${_package_root}" NORMALIZE
                OUTPUT_VARIABLE _python_path)
            cmake_path(IS_PREFIX _package_root "${_python_path}" NORMALIZE
                _python_path_is_owned)
            if(NOT _python_path_is_owned)
                message(FATAL_ERROR
                    "${PG_OWNER}: Python import path escapes its package root: ${_python_path}")
            endif()

            list(APPEND _package_fetch_targets "${_package_fetch_target}")
            list(APPEND _package_fetch_stamps "${_package_stamp}")
            list(APPEND _package_source_roots "${_package_root}")
            list(APPEND _package_python_paths "${_python_path}")
        endforeach()
    endif()

    # Only adapters that actually invoke these parser tools require them.
    # Their versions are not pinned here; the reviewed recipe does not set a
    # version constraint.
    if(PG_REQUIRE_FLEX_BISON)
        if(NOT _driver)
            message(FATAL_ERROR
                "${PG_OWNER}: REQUIRE_FLEX_BISON needs DRIVER_SCRIPT")
        endif()
        find_program(_python_generator_flex NAMES flex
            PATHS /opt/homebrew/opt/flex/bin /usr/local/opt/flex/bin
            NO_DEFAULT_PATH)
        if(NOT _python_generator_flex)
            find_program(_python_generator_flex NAMES flex)
        endif()
        find_program(_python_generator_bison NAMES bison
            PATHS /opt/homebrew/opt/bison/bin /usr/local/opt/bison/bin
            NO_DEFAULT_PATH)
        if(NOT _python_generator_bison)
            find_program(_python_generator_bison NAMES bison)
        endif()
        if(NOT _python_generator_flex OR NOT _python_generator_bison)
            message(FATAL_ERROR
                "${PG_OWNER}: working Flex and Bison host tools are required")
        endif()
        execute_process(COMMAND "${_python_generator_flex}" --version
            OUTPUT_VARIABLE _flex_version ERROR_VARIABLE _flex_version_error
            RESULT_VARIABLE _flex_version_result OUTPUT_STRIP_TRAILING_WHITESPACE
            TIMEOUT 10)
        execute_process(COMMAND "${_python_generator_bison}" --version
            OUTPUT_VARIABLE _bison_version ERROR_VARIABLE _bison_version_error
            RESULT_VARIABLE _bison_version_result OUTPUT_STRIP_TRAILING_WHITESPACE
            TIMEOUT 10)
        if(NOT "${_flex_version_result}" STREQUAL "0" OR
           NOT "${_bison_version_result}" STREQUAL "0")
            message(FATAL_ERROR
                "${PG_OWNER}: Flex or Bison is not executable (got '${_flex_version}' / '${_flex_version_error}' and '${_bison_version}' / '${_bison_version_error}')")
        endif()
    endif()

    # Keep fetched compile sources stable across cold and warm configures. On a
    # cold configure they need proxy translation units because the archive is
    # still absent; after fetch, resolving the same stems directly would change
    # object identities and archive members merely because CMake was rerun.
    get_property(_stable_source_roots GLOBAL PROPERTY
        AROS_STABLE_PORT_SOURCE_ROOTS)
    list(APPEND _stable_source_roots "${_source_root}")
    list(REMOVE_DUPLICATES _stable_source_roots)
    set_property(GLOBAL PROPERTY AROS_STABLE_PORT_SOURCE_ROOTS
        "${_stable_source_roots}")

    set(_source_inputs "")
    foreach(_raw_input IN LISTS PG_SOURCE_INPUTS)
        if("${_raw_input}" MATCHES "[;\"$\\\r\n]")
            message(FATAL_ERROR
                "${PG_OWNER}: unsafe Python-generator source input '${_raw_input}'")
        endif()
        set(_source_input "${_raw_input}")
        cmake_path(ABSOLUTE_PATH _source_input
            BASE_DIRECTORY "${_source_root}" NORMALIZE
            OUTPUT_VARIABLE _source_input)
        cmake_path(IS_PREFIX _source_root "${_source_input}" NORMALIZE
            _input_is_owned)
        if(NOT _input_is_owned OR _source_input STREQUAL _source_root)
            message(FATAL_ERROR
                "${PG_OWNER}: SOURCE_INPUT escapes SOURCE_ROOT: ${_source_input}")
        endif()
        list(APPEND _source_inputs "${_source_input}")
    endforeach()
    list(REMOVE_DUPLICATES _source_inputs)

    set(_local_inputs "")
    foreach(_raw_input IN LISTS PG_LOCAL_INPUTS)
        if("${_raw_input}" MATCHES "[;\"$\\\r\n]")
            message(FATAL_ERROR
                "${PG_OWNER}: unsafe Python-generator local input '${_raw_input}'")
        endif()
        cmake_path(ABSOLUTE_PATH _raw_input
            BASE_DIRECTORY "${_repository_root}" NORMALIZE
            OUTPUT_VARIABLE _local_input)
        cmake_path(IS_PREFIX _repository_root "${_local_input}" NORMALIZE
            _input_is_owned)
        if(NOT _input_is_owned OR _local_input STREQUAL _repository_root OR
           NOT EXISTS "${_local_input}" OR IS_DIRECTORY "${_local_input}" OR
           IS_SYMLINK "${_local_input}")
            message(FATAL_ERROR
                "${PG_OWNER}: LOCAL_INPUT is missing, unsafe or outside the source tree: ${_local_input}")
        endif()
        file(REAL_PATH "${_local_input}" _local_input_real)
        cmake_path(IS_PREFIX _repository_real_root "${_local_input_real}" NORMALIZE
            _input_is_really_owned)
        if(NOT _input_is_really_owned)
            message(FATAL_ERROR
                "${PG_OWNER}: LOCAL_INPUT resolves outside the source tree: ${_local_input}")
        endif()
        list(APPEND _local_inputs "${_local_input}")
    endforeach()
    list(REMOVE_DUPLICATES _local_inputs)

    set(_runner "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/RunPythonGenerator.cmake")
    list(LENGTH _source_inputs _source_input_count)
    set(_source_input_definitions
        "-DSOURCE_INPUT_COUNT=${_source_input_count}")
    if(_source_input_count GREATER 0)
        math(EXPR _last_source_input "${_source_input_count} - 1")
        foreach(_index RANGE 0 ${_last_source_input})
            list(GET _source_inputs ${_index} _source_input)
            list(APPEND _source_input_definitions
                "-DSOURCE_INPUT_${_index}=${_source_input}")
        endforeach()
    endif()
    list(LENGTH _local_inputs _local_input_count)
    set(_local_input_definitions "-DLOCAL_INPUT_COUNT=${_local_input_count}")
    if(_local_input_count GREATER 0)
        math(EXPR _last_local_input "${_local_input_count} - 1")
        foreach(_index RANGE 0 ${_last_local_input})
            list(GET _local_inputs ${_index} _local_input)
            list(APPEND _local_input_definitions
                "-DLOCAL_INPUT_${_index}=${_local_input}")
        endforeach()
    endif()
    set(_package_definitions "-DPACKAGE_COUNT=${_package_count}")
    if(_package_count GREATER 0)
        math(EXPR _last_package "${_package_count} - 1")
        foreach(_index RANGE 0 ${_last_package})
            list(GET _package_source_roots ${_index} _package_root)
            list(GET _package_python_paths ${_index} _python_path)
            list(APPEND _package_definitions
                "-DPACKAGE_SOURCE_ROOT_${_index}=${_package_root}"
                "-DPACKAGE_PYTHON_PATH_${_index}=${_python_path}")
        endforeach()
    endif()

    set(_outputs "")
    list(LENGTH _raw_arguments _argument_count)
    set(_job_marker ${_first_job})
    while(_job_marker LESS _argument_count)
        math(EXPR _job_start "${_job_marker} + 1")
        if(_job_start GREATER_EQUAL _argument_count)
            message(FATAL_ERROR
                "${PG_OWNER}: empty Python-generator JOB")
        endif()
        list(SUBLIST _raw_arguments ${_job_start} -1 _job_tail)
        list(FIND _job_tail "JOB" _relative_next_job)
        if(_relative_next_job LESS 0)
            math(EXPR _job_length "${_argument_count} - ${_job_start}")
            set(_next_job ${_argument_count})
        else()
            set(_job_length ${_relative_next_job})
            math(EXPR _next_job "${_job_start} + ${_relative_next_job}")
        endif()
        if(_job_length EQUAL 0)
            message(FATAL_ERROR
                "${PG_OWNER}: empty Python-generator JOB")
        endif()
        list(SUBLIST _raw_arguments ${_job_start} ${_job_length}
            _job_arguments)
        cmake_parse_arguments(PJ "LOCAL_SCRIPT" "SCRIPT;OUTPUT"
            "ARGUMENTS;DEPENDS_ON_OUTPUTS;SIBLINGS"
            ${_job_arguments})
        if(PJ_UNPARSED_ARGUMENTS OR PJ_KEYWORDS_MISSING_VALUES OR
           NOT PJ_SCRIPT OR NOT PJ_OUTPUT)
            message(FATAL_ERROR
                "${PG_OWNER}: malformed Python-generator JOB; SCRIPT and OUTPUT are required")
        endif()

        foreach(_path_var IN ITEMS PJ_SCRIPT PJ_OUTPUT)
            if("${${_path_var}}" MATCHES "[;\"$\\\r\n]")
                message(FATAL_ERROR
                    "${PG_OWNER}: unsafe Python-generator job path '${${_path_var}}'")
            endif()
        endforeach()
        set(_script "${PJ_SCRIPT}")
        if(PJ_LOCAL_SCRIPT)
            if(NOT _driver)
                message(FATAL_ERROR
                    "${PG_OWNER}: LOCAL_SCRIPT requires DRIVER_SCRIPT")
            endif()
            cmake_path(ABSOLUTE_PATH _script
                BASE_DIRECTORY "${_repository_root}" NORMALIZE
                OUTPUT_VARIABLE _script)
            cmake_path(IS_PREFIX _repository_root "${_script}" NORMALIZE
                _script_is_owned)
            if(NOT _script_is_owned OR _script STREQUAL _repository_root OR
               NOT EXISTS "${_script}" OR IS_DIRECTORY "${_script}" OR
               IS_SYMLINK "${_script}")
                message(FATAL_ERROR
                    "${PG_OWNER}: LOCAL_SCRIPT is missing, unsafe or outside the source tree: ${_script}")
            endif()
            file(REAL_PATH "${_script}" _script_real)
            cmake_path(IS_PREFIX _repository_real_root "${_script_real}" NORMALIZE
                _script_is_really_owned)
            if(NOT _script_is_really_owned)
                message(FATAL_ERROR
                    "${PG_OWNER}: LOCAL_SCRIPT resolves outside the source tree: ${_script}")
            endif()
            set(_job_local_script_dependency "${_script}")
        else()
            set(_job_local_script_dependency "")
            cmake_path(ABSOLUTE_PATH _script
                BASE_DIRECTORY "${_source_root}" NORMALIZE
                OUTPUT_VARIABLE _script)
            cmake_path(IS_PREFIX _source_root "${_script}" NORMALIZE
                _script_is_owned)
            if(NOT _script_is_owned OR _script STREQUAL _source_root)
                message(FATAL_ERROR
                    "${PG_OWNER}: generator SCRIPT escapes SOURCE_ROOT: ${_script}")
            endif()
        endif()

        # A command with siblings publishes all its products in one run, which
        # only the recipe driver implements.
        if(PJ_SIBLINGS)
            cmake_path(GET _driver FILENAME _driver_name)
            if(NOT _driver_name STREQUAL "recipe.py")
                message(FATAL_ERROR
                    "${PG_OWNER}: SIBLINGS requires the recipe driver")
            endif()
        endif()
        set(_job_outputs "")
        foreach(_raw_output IN LISTS PJ_OUTPUT PJ_SIBLINGS)
            if("${_raw_output}" MATCHES "[:;\"$\\\r\n]")
                message(FATAL_ERROR
                    "${PG_OWNER}: unsafe Python-generator output '${_raw_output}'")
            endif()
            cmake_path(ABSOLUTE_PATH _raw_output
                BASE_DIRECTORY "${_build_root}" NORMALIZE
                OUTPUT_VARIABLE _job_output)
            cmake_path(IS_PREFIX _build_root "${_job_output}" NORMALIZE
                _output_is_owned)
            if(NOT _output_is_owned OR _job_output STREQUAL _build_root)
                message(FATAL_ERROR
                    "${PG_OWNER}: generator OUTPUT escapes BUILD_ROOT: ${_job_output}")
            endif()
            if(_job_output IN_LIST _outputs OR _job_output IN_LIST _job_outputs)
                message(FATAL_ERROR
                    "${PG_OWNER}: duplicate Python-generator OUTPUT: ${_job_output}")
            endif()
            string(SHA256 _output_key "${_job_output}")
            get_property(_previous_owner GLOBAL PROPERTY
                "AROS_PYTHON_OUTPUT_OWNER_${_output_key}")
            if(_previous_owner)
                message(FATAL_ERROR
                    "${PG_OWNER}: ${_job_output} is already owned by ${_previous_owner}")
            endif()
            list(APPEND _job_outputs "${_job_output}")
        endforeach()
        list(GET _job_outputs 0 _output)
        list(JOIN PJ_SIBLINGS ":" _siblings)
        set(_job_dependencies "")
        foreach(_raw_dependency IN LISTS PJ_DEPENDS_ON_OUTPUTS)
            if("${_raw_dependency}" MATCHES "[;\"$\\\r\n]")
                message(FATAL_ERROR
                    "${PG_OWNER}: unsafe Python-generator output dependency '${_raw_dependency}'")
            endif()
            if(IS_ABSOLUTE "${_raw_dependency}")
                message(FATAL_ERROR
                    "${PG_OWNER}: DEPENDS_ON_OUTPUTS must be build-root relative: ${_raw_dependency}")
            endif()
            set(_dependency "${_raw_dependency}")
            cmake_path(ABSOLUTE_PATH _dependency
                BASE_DIRECTORY "${_build_root}" NORMALIZE
                OUTPUT_VARIABLE _dependency)
            cmake_path(IS_PREFIX _build_root "${_dependency}" NORMALIZE
                _dependency_is_owned)
            if(NOT _dependency_is_owned OR
               _dependency STREQUAL _build_root)
                message(FATAL_ERROR
                    "${PG_OWNER}: DEPENDS_ON_OUTPUTS escapes BUILD_ROOT: ${_dependency}")
            endif()
            if(NOT _dependency IN_LIST _outputs)
                message(FATAL_ERROR
                    "${PG_OWNER}: DEPENDS_ON_OUTPUTS must name an earlier output of this owner: ${_dependency}")
            endif()
            list(APPEND _job_dependencies "${_dependency}")
        endforeach()
        list(REMOVE_DUPLICATES _job_dependencies)
        # SOURCE_ROOT is a private child of the fetch destination, so every
        # output is generated from fetched Port code and follows the Port
        # warning policy (_aros_relax_port_warning_policy). In-tree generators
        # use aros_generate_intree_script_outputs and stay strict.
        set_property(GLOBAL APPEND PROPERTY AROS_PORT_GENERATED_SOURCES ${_job_outputs})
        foreach(_job_output IN LISTS _job_outputs)
            aros_record_source_origin("${_job_output}" "${_source_root}/")
        endforeach()

        foreach(_argument IN LISTS PJ_ARGUMENTS)
            if("${_argument}" MATCHES "[;$\\\r\n]")
                message(FATAL_ERROR
                    "${PG_OWNER}: unsafe Python-generator argument '${_argument}'")
            endif()
        endforeach()

        list(LENGTH PJ_ARGUMENTS _generator_argument_count)
        set(_generator_argument_definitions
            "-DGENERATOR_ARGUMENT_COUNT=${_generator_argument_count}")
        if(_generator_argument_count GREATER 0)
            math(EXPR _last_generator_argument
                "${_generator_argument_count} - 1")
            foreach(_index RANGE 0 ${_last_generator_argument})
                list(GET PJ_ARGUMENTS ${_index} _argument)
                list(APPEND _generator_argument_definitions
                    "-DGENERATOR_ARGUMENT_${_index}=${_argument}")
            endforeach()
        endif()

        set(_host_generator "")
        if(PJ_ARGUMENTS MATCHES "(^|;)cbindgen;")
            find_program(AROS_CBINDGEN_EXECUTABLE NAMES cbindgen)
            if(AROS_CBINDGEN_EXECUTABLE)
                set(_host_generator "${AROS_CBINDGEN_EXECUTABLE}")
                list(APPEND _job_dependencies "${_host_generator}")
            endif()
        endif()
        add_custom_command(
            OUTPUT ${_job_outputs}
            COMMAND "${CMAKE_COMMAND}"
                "-DOWNER=${PG_OWNER}"
                "-DPYTHON_EXECUTABLE=${Python3_EXECUTABLE}"
                "-DSOURCE_ROOT=${_source_root}"
                "-DBUILD_ROOT=${_build_root}"
                "-DDRIVER_SCRIPT=${_driver}"
                "-DREQUIRE_FLEX_BISON=${PG_REQUIRE_FLEX_BISON}"
                "-DFLEX_EXECUTABLE=${_python_generator_flex}"
                "-DBISON_EXECUTABLE=${_python_generator_bison}"
                "-DCBINDGEN_EXECUTABLE=${_host_generator}"
                "-DGENERATOR_SCRIPT=${_script}"
                "-DLOCAL_SCRIPT=${PJ_LOCAL_SCRIPT}"
                "-DREPOSITORY_ROOT=${_repository_root}"
                "-DOUTPUT=${_output}"
                "-DSIBLINGS=${_siblings}"
                ${_source_input_definitions}
                ${_local_input_definitions}
                ${_package_definitions}
                ${_generator_argument_definitions}
                -P "${_runner}"
            DEPENDS "${_fetch_stamp}" ${_package_fetch_stamps}
                ${_local_inputs}
                ${_job_dependencies}
                "${_runner}" ${_driver} ${_job_local_script_dependency}
            COMMENT "Generating ${_output} with a capability-checked host generator"
            VERBATIM)

        list(APPEND _outputs ${_job_outputs})
        foreach(_job_output IN LISTS _job_outputs)
            string(SHA256 _output_key "${_job_output}")
            set_property(GLOBAL PROPERTY
                "AROS_PYTHON_OUTPUT_OWNER_${_output_key}" "${PG_OWNER}")
        endforeach()
        set(_job_marker ${_next_job})
    endwhile()

    add_custom_target("${PG_OWNER}" DEPENDS ${_outputs})
    add_dependencies("${PG_OWNER}" "${PG_FETCH_TARGET}")
    if(_package_fetch_targets)
        add_dependencies("${PG_OWNER}" ${_package_fetch_targets})
    endif()
    set_property(TARGET "${PG_OWNER}" PROPERTY
        AROS_PYTHON_OUTPUT_OWNER TRUE)
    set_property(TARGET "${PG_OWNER}" PROPERTY
        AROS_PYTHON_OUTPUTS "${_outputs}")

    if(PG_CONSUMERS)
        aros_bind_python_output_consumers(
            OWNER "${PG_OWNER}"
            CONSUMERS ${PG_CONSUMERS})
    endif()
endfunction()

# aros_generate_intree_script_outputs(
#     OWNER <target> SCRIPT <path> OUTPUTS <paths...>
#     [STDOUT] [WORKING_DIRECTORY <path>]
#     [ARGUMENTS <words...>] [DEPENDS <paths...>]
#     [DEPENDENCY_TARGETS <targets...>] [CONSUMERS <targets...>])
#
# An exact Make rule whose recipe runs Python to produce files under $(GENDIR).
# The script can live in-tree or below a capability-checked `%fetch`
# destination. arch/all-pc/udis86/mmakefile.src:26 is the in-tree case:
#
#     $(GENDIR)/$(CURDIR)/libudis86/itab.c: $(OPTABLE) \
#                $(SRCDIR)/$(CURDIR)/scripts/ud_itab.py \
#                $(SRCDIR)/$(CURDIR)/scripts/ud_opcode.py | $(GENDIR)/...
#         $(PYTHON) $(SRCDIR)/$(CURDIR)/scripts/ud_itab.py $(OPTABLE) $(GENDIR)/...
#
# This is deliberately not aros_generate_python_outputs. That function models
# complete package-defined output groups. This one preserves an individual,
# already-declared GNU Make recipe and depends on its existing fetch target when
# the files are external; it neither downloads nor privately pins anything.
#
# What it shares with that function is the part that matters to consumers: each
# output is registered under AROS_PYTHON_OUTPUT_OWNER_<hash>, which is what
# aros_resolve_sources consults before it probes the filesystem, so a declared
# source that does not exist at configure time still resolves.
function(aros_generate_intree_script_outputs)
    set(options STDOUT)
    set(oneValueArgs OWNER SCRIPT WORKING_DIRECTORY PYTHON_PATH)
    set(multiValueArgs ARGUMENTS OUTPUTS DEPENDS DEPENDENCY_TARGETS CONSUMERS PACKAGE_TARGETS)
    cmake_parse_arguments(IG "${options}" "${oneValueArgs}" "${multiValueArgs}" ${ARGN})
    if(IG_UNPARSED_ARGUMENTS OR IG_KEYWORDS_MISSING_VALUES)
        message(FATAL_ERROR
            "aros_generate_intree_script_outputs: unknown or valueless "
            "arguments: ${IG_UNPARSED_ARGUMENTS}${IG_KEYWORDS_MISSING_VALUES}")
    endif()
    foreach(_required OWNER SCRIPT OUTPUTS)
        if(NOT IG_${_required})
            message(FATAL_ERROR
                "aros_generate_intree_script_outputs: ${_required} is required")
        endif()
    endforeach()
    if(NOT IG_OWNER MATCHES "^[A-Za-z0-9_.+-]+$")
        message(FATAL_ERROR "${IG_OWNER}: not a usable target name")
    endif()
    if(TARGET "${IG_OWNER}")
        message(FATAL_ERROR "${IG_OWNER}: owner target already exists")
    endif()
    foreach(_dependency_target IN LISTS IG_DEPENDENCY_TARGETS)
        if(NOT TARGET "${_dependency_target}")
            message(FATAL_ERROR
                "${IG_OWNER}: dependency target ${_dependency_target} does not exist")
        endif()
    endforeach()
    if(NOT EXISTS "${IG_SCRIPT}" AND NOT IG_DEPENDENCY_TARGETS)
        message(FATAL_ERROR "${IG_OWNER}: no generator script ${IG_SCRIPT}")
    endif()
    if(IG_STDOUT)
        list(LENGTH IG_OUTPUTS _output_count)
        if(NOT _output_count EQUAL 1)
            message(FATAL_ERROR
                "${IG_OWNER}: STDOUT recipes require exactly one output")
        endif()
    endif()

    find_package(Python3 COMPONENTS Interpreter QUIET)
    if(NOT Python3_Interpreter_FOUND OR NOT Python3_EXECUTABLE)
        message(FATAL_ERROR
            "${IG_OWNER}: a working Python 3 interpreter is required; install "
            "python3 or set Python3_EXECUTABLE")
    endif()

    foreach(_word IN LISTS IG_ARGUMENTS)
        if("${_word}" MATCHES "[;$\\\r\n]")
            message(FATAL_ERROR "${IG_OWNER}: unsafe argument '${_word}'")
        endif()
    endforeach()
    set(_file_dependencies "")
    if(EXISTS "${IG_SCRIPT}")
        list(APPEND _file_dependencies "${IG_SCRIPT}")
    endif()
    foreach(_dependency IN LISTS IG_DEPENDS)
        if(EXISTS "${_dependency}")
            list(APPEND _file_dependencies "${_dependency}")
        elseif(NOT IG_DEPENDENCY_TARGETS)
            message(FATAL_ERROR
                "${IG_OWNER}: prerequisite ${_dependency} does not exist")
        endif()
    endforeach()
    if(IG_WORKING_DIRECTORY
            AND NOT IS_DIRECTORY "${IG_WORKING_DIRECTORY}"
            AND NOT IG_DEPENDENCY_TARGETS)
        message(FATAL_ERROR
            "${IG_OWNER}: working directory ${IG_WORKING_DIRECTORY} does not exist")
    endif()

    # Every output must land in the build tree, and no two generators may claim
    # the same file.
    set(_directories "")
    foreach(_output IN LISTS IG_OUTPUTS)
        cmake_path(IS_PREFIX CMAKE_BINARY_DIR "${_output}" NORMALIZE _owned)
        if(NOT _owned)
            message(FATAL_ERROR
                "${IG_OWNER}: output ${_output} is outside the build tree")
        endif()
        string(SHA256 _output_key "${_output}")
        get_property(_previous GLOBAL PROPERTY
            "AROS_PYTHON_OUTPUT_OWNER_${_output_key}")
        if(_previous)
            message(FATAL_ERROR
                "${IG_OWNER}: ${_output} is already owned by ${_previous}")
        endif()
        set_property(GLOBAL PROPERTY "AROS_PYTHON_OUTPUT_OWNER_${_output_key}" "${IG_OWNER}")
        get_filename_component(_directory "${_output}" DIRECTORY)
        if(NOT _directory IN_LIST _directories)
            list(APPEND _directories "${_directory}")
        endif()
    endforeach()

    set(_runner_arguments
        "-DRUN_OWNER=${IG_OWNER}"
        "-DRUN_PYTHON=${Python3_EXECUTABLE}"
        "-DRUN_SCRIPT=${IG_SCRIPT}"
        "-DRUN_STDOUT=${IG_STDOUT}"
        "-DRUN_BUILD_ROOT=${CMAKE_BINARY_DIR}")
    if(IG_WORKING_DIRECTORY)
        list(APPEND _runner_arguments "-DRUN_WORKING_DIRECTORY=${IG_WORKING_DIRECTORY}")
    elseif(NOT IG_STDOUT)
        list(APPEND _runner_arguments "-DRUN_WORKING_DIRECTORY=${CMAKE_CURRENT_BINARY_DIR}")
    endif()
    foreach(_kind OUTPUT ARGUMENT)
        list(LENGTH IG_${_kind}S _count)
        list(APPEND _runner_arguments "-DRUN_${_kind}_COUNT=${_count}")
        set(_index 0)
        foreach(_value IN LISTS IG_${_kind}S)
            list(APPEND _runner_arguments "-DRUN_${_kind}_${_index}=${_value}")
            math(EXPR _index "${_index} + 1")
        endforeach()
    endforeach()
    if(IG_PYTHON_PATH)
        list(APPEND _runner_arguments "-DRUN_PYTHON_PATH=${IG_PYTHON_PATH}")
        foreach(_target IN LISTS IG_PACKAGE_TARGETS)
            aros_fetch_completion_stamp(_stamp "${_target}")
            list(APPEND _file_dependencies "${_stamp}")
        endforeach()
    endif()
    set(_runner "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/RunPythonRecipe.cmake")
    add_custom_command(
        OUTPUT ${IG_OUTPUTS}
        COMMAND "${CMAKE_COMMAND}" -E make_directory ${_directories}
        COMMAND "${CMAKE_COMMAND}" ${_runner_arguments} -P "${_runner}"
        DEPENDS ${_file_dependencies} ${IG_DEPENDENCY_TARGETS} "${_runner}"
        COMMENT "Generating ${IG_OWNER} with ${IG_SCRIPT}"
        VERBATIM)
    add_custom_target("${IG_OWNER}" DEPENDS ${IG_OUTPUTS})
    set_property(TARGET "${IG_OWNER}" PROPERTY AROS_PYTHON_OUTPUT_OWNER TRUE)
    set_property(TARGET "${IG_OWNER}" PROPERTY AROS_PYTHON_OUTPUTS "${IG_OUTPUTS}")

    if(IG_CONSUMERS)
        aros_bind_python_output_consumers(
            OWNER "${IG_OWNER}" CONSUMERS ${IG_CONSUMERS})
    endif()
endfunction()
