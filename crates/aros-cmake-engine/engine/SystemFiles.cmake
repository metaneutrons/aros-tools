cmake_minimum_required(VERSION 3.22)
include_guard(GLOBAL)

# Files that hand-written Make rules copy into the system image.
#
# aros_copy_system_files(NAME <metatarget>
#                        [PRODUCERS <target>...]
#                        [DIRECTORIES <directory>...]
#                        [COPIES <source> <destination>...])
#
# PRODUCERS fetch or link a source file. Two metatargets may copy the same
# file. They then share one command.
function(aros_copy_system_files)
    cmake_parse_arguments(PARSE_ARGV 0 SF "" "NAME" "PRODUCERS;DIRECTORIES;COPIES")
    if(SF_UNPARSED_ARGUMENTS OR SF_KEYWORDS_MISSING_VALUES OR NOT SF_NAME)
        message(FATAL_ERROR "aros_copy_system_files: NAME is required")
    endif()
    list(LENGTH SF_COPIES _count)
    math(EXPR _odd "${_count} % 2")
    if(_odd)
        message(FATAL_ERROR "${SF_NAME}: COPIES needs pairs of source and destination")
    endif()

    set(_system "${AROS_BUILD_DIR}/SYS")
    foreach(_directory IN LISTS SF_DIRECTORIES)
        cmake_path(IS_PREFIX _system "${_directory}" NORMALIZE _inside)
        if(NOT _inside)
            message(FATAL_ERROR
                "${SF_NAME}: directory is outside the system image: ${_directory}")
        endif()
    endforeach()

    # A fetched file has no rule of its own. The stamp of its archive orders
    # the copy.
    set(_stamps "")
    set(_targets "")
    foreach(_producer IN LISTS SF_PRODUCERS)
        if(NOT TARGET "${_producer}")
            message(FATAL_ERROR "${SF_NAME}: producer target is missing: ${_producer}")
        endif()
        get_property(_stamp TARGET "${_producer}" PROPERTY AROS_FETCH_COMPLETION_STAMP)
        if(_stamp)
            list(APPEND _stamps "${_stamp}")
        elseif(NOT _producer STREQUAL SF_NAME)
            # The copies attach to a target of their own name, which orders
            # its file by itself.
            list(APPEND _targets "${_producer}")
        endif()
    endforeach()

    set(_outputs "")
    while(SF_COPIES)
        list(POP_FRONT SF_COPIES _source _destination)
        cmake_path(IS_PREFIX _system "${_destination}" NORMALIZE _inside)
        if(NOT _inside OR _destination STREQUAL _system)
            message(FATAL_ERROR
                "${SF_NAME}: file is outside the system image: ${_destination}")
        endif()
        list(APPEND _outputs "${_destination}")

        string(SHA256 _key "${_destination}")
        get_property(_known GLOBAL PROPERTY "AROS_SYSTEM_FILE_${_key}")
        if(_known STREQUAL _source)
            continue()
        elseif(_known)
            message(FATAL_ERROR
                "${SF_NAME}: ${_destination} is copied from ${_known} and from ${_source}")
        endif()
        set_property(GLOBAL PROPERTY "AROS_SYSTEM_FILE_${_key}" "${_source}")

        set(_fetched FALSE)
        foreach(_root IN ITEMS "${AROS_PORTS_DIR}" "${AROS_PORTS_SOURCE_DIR}")
            if(_root)
                cmake_path(IS_PREFIX _root "${_source}" NORMALIZE _below)
                if(_below)
                    set(_fetched TRUE)
                endif()
            endif()
        endforeach()
        if(_fetched)
            set(_depends ${_stamps})
        else()
            set(_depends "${_source}")
        endif()
        cmake_path(GET _destination PARENT_PATH _parent)
        add_custom_command(
            OUTPUT "${_destination}"
            COMMAND "${CMAKE_COMMAND}" -E make_directory "${_parent}"
            COMMAND "${CMAKE_COMMAND}" -E copy "${_source}" "${_destination}"
            DEPENDS ${_depends} ${_targets}
            COMMENT "Copying ${_destination}"
            VERBATIM)
    endwhile()

    set(_commands "")
    if(SF_DIRECTORIES)
        set(_commands COMMAND "${CMAKE_COMMAND}" -E make_directory ${SF_DIRECTORIES})
    endif()
    # Another recipe may build something under the same metatarget. Make runs
    # both, so the copies attach to it.
    set(_target "${SF_NAME}")
    if(TARGET "${SF_NAME}")
        set(_target "${SF_NAME}-system-files")
    endif()
    add_custom_target("${_target}" ${_commands} DEPENDS ${_outputs} VERBATIM)
    if(NOT _target STREQUAL SF_NAME)
        add_dependencies("${SF_NAME}" "${_target}")
    endif()
endfunction()
