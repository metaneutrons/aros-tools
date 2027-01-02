cmake_minimum_required(VERSION 3.22)
include_guard(GLOBAL)
include("${CMAKE_CURRENT_LIST_DIR}/Origins.cmake")

set(_AROS_SYSTEM_FILES_CHECK "${CMAKE_CURRENT_LIST_DIR}/CheckSystemFiles.cmake")

# The generated declarations name the interpreter at directory scope. Without
# one, only a recipe that uses Python is refused.
find_package(Python3 COMPONENTS Interpreter QUIET)

# Files that hand-written Make rules put into the system image.
#
# aros_generate_system_files(OWNER <metatarget>
#                            [OUTPUT <file>] [DIRECTORIES <directory>...]
#                            [CREATE <directory>...]
#                            [INPUTS <file or source directory>...]
#                            COMMANDS @<working directory> :<word>... ...)
#
# Runs the commands of one recipe. OUTPUT is the file they make. Without it
# they fill DIRECTORIES with files whose names only the program knows. CREATE
# names directories that must exist first; a program may insist on making the
# others itself. Call it before aros_copy_system_files for the same metatarget.
#
# aros_write_system_file(OWNER <metatarget> OUTPUT <file> TEXT <text>)
#
# Makes a file with a text that the recipe contains. Call it before
# aros_copy_system_files as well.
#
# aros_copy_system_files(NAME <metatarget>
#                        [PRODUCERS <target>...]
#                        [DIRECTORIES <directory>...]
#                        [COPIES <source> <destination>...])
#
# PRODUCERS fetch or link a source file. Two metatargets may copy the same
# file. They then share one command.
function(aros_generate_system_files)
    cmake_parse_arguments(PARSE_ARGV 0 SG "" "OWNER;OUTPUT;RECIPE_DIRECTORY" "DIRECTORIES;CREATE;INPUTS;COMMANDS")
    if(SG_UNPARSED_ARGUMENTS OR NOT SG_OWNER OR NOT SG_COMMANDS)
        message(FATAL_ERROR "aros_generate_system_files: OWNER and COMMANDS are required")
    endif()
    if(NOT SG_OUTPUT AND NOT SG_DIRECTORIES)
        message(FATAL_ERROR "${SG_OWNER}: a generator needs an output")
    endif()
    set(_system "${AROS_BUILD_DIR}/SYS")
    set(_parents ${SG_CREATE})
    foreach(_path IN LISTS SG_OUTPUT SG_DIRECTORIES SG_CREATE)
        cmake_path(IS_PREFIX _system "${_path}" NORMALIZE _inside)
        if(NOT _inside)
            message(FATAL_ERROR
                "${SG_OWNER}: generated file is outside the system image: ${_path}")
        endif()
        cmake_path(GET _path PARENT_PATH _parent)
        list(APPEND _parents "${_parent}")
    endforeach()

    # The files of a recipe without OUTPUT are unknown before the build. What its
    # directories contain then belongs to it.
    if(SG_OUTPUT)
        aros_record_origin(TARGET "${SG_OWNER}"
            RECIPE_DIRECTORY "${SG_RECIPE_DIRECTORY}"
            FILES "${SG_OUTPUT}" SOURCES ${SG_INPUTS})
    else()
        foreach(_path IN LISTS SG_DIRECTORIES)
            aros_record_generated_tree_origin("${SG_OWNER}"
                "${SG_RECIPE_DIRECTORY}" "${_path}")
        endforeach()
    endif()

    # The same recipe may serve two metatargets.
    string(SHA256 _recipe "${SG_OUTPUT}|${SG_DIRECTORIES}|${SG_COMMANDS}")
    if(SG_OUTPUT)
        set(_result "${SG_OUTPUT}")
        string(SHA256 _key "${SG_OUTPUT}")
        get_property(_known GLOBAL PROPERTY "AROS_SYSTEM_FILE_${_key}")
        if(_known AND NOT _known STREQUAL _recipe)
            message(FATAL_ERROR "${SG_OWNER}: ${SG_OUTPUT} already has another recipe")
        endif()
        set_property(GLOBAL PROPERTY "AROS_SYSTEM_FILE_${_key}" "${_recipe}")
    else()
        set(_result "${CMAKE_BINARY_DIR}/gen/system-files/${_recipe}.stamp")
        get_property(_known GLOBAL PROPERTY "AROS_SYSTEM_RECIPE_${_recipe}")
        set_property(GLOBAL PROPERTY "AROS_SYSTEM_RECIPE_${_recipe}" TRUE)
    endif()
    set_property(GLOBAL APPEND PROPERTY
        "AROS_SYSTEM_GENERATED_${SG_OWNER}" "${_result}")
    if(_known)
        return()
    endif()

    set(_depends "")
    foreach(_input IN LISTS SG_INPUTS)
        if(IS_DIRECTORY "${_input}")
            file(GLOB_RECURSE _files CONFIGURE_DEPENDS LIST_DIRECTORIES false
                "${_input}/*")
            list(APPEND _depends ${_files})
        else()
            list(APPEND _depends "${_input}")
        endif()
    endforeach()

    set(_commands "")
    foreach(_word IN LISTS SG_COMMANDS)
        string(SUBSTRING "${_word}" 0 1 _kind)
        string(SUBSTRING "${_word}" 1 -1 _word)
        if(_kind STREQUAL "@")
            cmake_path(IS_PREFIX _system "${_word}" NORMALIZE _inside)
            if(_inside)
                list(APPEND _parents "${_word}")
            endif()
            list(APPEND _commands COMMAND "${CMAKE_COMMAND}" -E chdir "${_word}")
        elseif(_word STREQUAL "")
            message(FATAL_ERROR
                "${SG_OWNER}: a command has an empty word; is Python 3 installed?")
        else()
            list(APPEND _commands "${_word}")
        endif()
    endforeach()

    set(_finish "")
    if(NOT SG_OUTPUT)
        cmake_path(GET _result PARENT_PATH _parent)
        list(APPEND _parents "${_parent}")
        set(_finish COMMAND "${CMAKE_COMMAND}" -E touch "${_result}")
    endif()
    list(REMOVE_DUPLICATES _parents)
    set(_expected ${SG_OUTPUT} ${SG_DIRECTORIES})
    list(JOIN _expected ", " _what)
    list(JOIN _expected "|" _expected)
    # A program that writes elsewhere would otherwise go unnoticed.
    add_custom_command(
        OUTPUT "${_result}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory ${_parents}
        ${_commands}
        COMMAND "${CMAKE_COMMAND}" "-DPATHS=${_expected}"
            -P "${_AROS_SYSTEM_FILES_CHECK}"
        ${_finish}
        DEPENDS ${_depends}
        COMMENT "Generating ${_what}"
        VERBATIM)
endfunction()

function(aros_write_system_file)
    cmake_parse_arguments(PARSE_ARGV 0 SW "" "OWNER;OUTPUT;TEXT;RECIPE_DIRECTORY" "")
    if(SW_UNPARSED_ARGUMENTS OR NOT SW_OWNER OR NOT SW_OUTPUT OR NOT DEFINED SW_TEXT)
        message(FATAL_ERROR "aros_write_system_file: OWNER, OUTPUT and TEXT are required")
    endif()
    set(_system "${AROS_BUILD_DIR}/SYS")
    cmake_path(IS_PREFIX _system "${SW_OUTPUT}" NORMALIZE _inside)
    if(NOT _inside OR SW_OUTPUT STREQUAL _system)
        message(FATAL_ERROR
            "${SW_OWNER}: file is outside the system image: ${SW_OUTPUT}")
    endif()
    set_property(GLOBAL APPEND PROPERTY
        "AROS_SYSTEM_GENERATED_${SW_OWNER}" "${SW_OUTPUT}")
    aros_record_origin(TARGET "${SW_OWNER}"
        RECIPE_DIRECTORY "${SW_RECIPE_DIRECTORY}" FILES "${SW_OUTPUT}")

    # The text is known now. The build copies it, so that a file missing from
    # the image comes back and an unchanged one stays as it is.
    string(SHA256 _key "${SW_OUTPUT}")
    set(_source "${CMAKE_BINARY_DIR}/gen/system-files/${_key}.txt")
    string(SHA256 _text "text|${SW_TEXT}")
    get_property(_known GLOBAL PROPERTY "AROS_SYSTEM_FILE_${_key}")
    if(_known STREQUAL _text)
        return()
    elseif(_known)
        message(FATAL_ERROR "${SW_OWNER}: ${SW_OUTPUT} already has another recipe")
    endif()
    set_property(GLOBAL PROPERTY "AROS_SYSTEM_FILE_${_key}" "${_text}")
    set(_old "")
    if(EXISTS "${_source}")
        file(SHA256 "${_source}" _old)
    endif()
    string(SHA256 _new "${SW_TEXT}")
    if(NOT _old STREQUAL _new)
        file(WRITE "${_source}" "${SW_TEXT}")
    endif()
    cmake_path(GET SW_OUTPUT PARENT_PATH _parent)
    add_custom_command(
        OUTPUT "${SW_OUTPUT}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${_parent}"
        COMMAND "${CMAKE_COMMAND}" -E copy "${_source}" "${SW_OUTPUT}"
        DEPENDS "${_source}"
        COMMENT "Writing ${SW_OUTPUT}"
        VERBATIM)
endfunction()

# Whether a file lies below the system image or the generated headers.
function(_aros_is_installed result file)
    set(_found FALSE)
    foreach(_root IN ITEMS "${AROS_BUILD_DIR}/SYS" "${CMAKE_BINARY_DIR}/GENINCDIR")
        cmake_path(IS_PREFIX _root "${file}" NORMALIZE _inside)
        if(_inside AND NOT file STREQUAL _root)
            set(_found TRUE)
        endif()
    endforeach()
    set("${result}" "${_found}" PARENT_SCOPE)
endfunction()

function(aros_copy_system_files)
    cmake_parse_arguments(PARSE_ARGV 0 SF "" "NAME;RECIPE_DIRECTORY" "PRODUCERS;DIRECTORIES;COPIES")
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
        _aros_is_installed(_inside "${_directory}")
        if(NOT _inside AND NOT _directory STREQUAL _system)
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

    get_property(_outputs GLOBAL PROPERTY "AROS_SYSTEM_GENERATED_${SF_NAME}")
    while(SF_COPIES)
        list(POP_FRONT SF_COPIES _source _destination)
        _aros_is_installed(_inside "${_destination}")
        if(NOT _inside)
            message(FATAL_ERROR
                "${SF_NAME}: file is outside the system image: ${_destination}")
        endif()
        list(APPEND _outputs "${_destination}")
        aros_record_origin(TARGET "${SF_NAME}"
            RECIPE_DIRECTORY "${SF_RECIPE_DIRECTORY}"
            FILES "${_destination}" SOURCES "${_source}")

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
    if(_targets)
        add_dependencies("${_target}" ${_targets})
    endif()
    if(NOT _target STREQUAL SF_NAME)
        add_dependencies("${SF_NAME}" "${_target}")
    endif()
endfunction()
