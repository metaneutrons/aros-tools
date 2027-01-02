include_guard(GLOBAL)

# A caller may not know the directory of its recipe and pass an empty one.
if(POLICY CMP0174)
    cmake_policy(SET CMP0174 NEW)
endif()

# Where the files of the system tree come from.
#
# The functions that declare an output below SYS name the metatarget and the
# directory of its recipe here. `aros package origins` joins the record with the
# finished tree. Each line of aros-origins.jsonl is one JSON object.
#
# aros_record_origin(TARGET <metatarget> [RECIPE_DIRECTORY <directory>]
#                    FILES <absolute path>... [SOURCES <absolute path>...]
#                    [ARCHIVE <name>] [MEMBERS <file name>...])
#
# SOURCES are the files an output is copied from or made of. ARCHIVE is for a
# caller that knows the fetched archive but not where it is unpacked. MEMBERS
# are the modules a package or a kickstart contains.
#
# aros_record_tree_origin(TARGET <metatarget> [RECIPE_DIRECTORY <directory>]
#                         SOURCE <directory> DESTINATION <directory>
#                         [ONLY <basename>...] [EXCEPT <suffix>...])
#
# The files of a copied directory may be unknown before the build, because an
# archive is not unpacked yet. The record therefore names the directory.
#
# aros_record_generated_tree_origin(<metatarget> <recipe directory> <directory>)
#
# A program fills the directory with files only it knows. Another record of a
# file in there comes first.
#
# aros_record_installed_origin(TARGET <metatarget> [RECIPE_DIRECTORY <directory>]
#                              MANIFEST <file> SOURCE <directory>)
#
# Only the build learns which files it installs from SOURCE. It writes their
# absolute paths into MANIFEST, one on each line.
#
# aros_record_engine_origin(<file> <source>)
#
# The engine makes the file itself while it configures, and no metatarget is
# known to do the same. The record names the directory of the recipe that
# SOURCE belongs to. Another record of the file comes first.
#
# aros_record_source_origin(<file> <source>)
#
# The build compiles the file in place of SOURCE, which a fetched archive holds.

set(AROS_ORIGINS_FILE "aros-origins.jsonl")

function(_aros_origin_string out value)
    string(REPLACE "\\" "\\\\" value "${value}")
    string(REPLACE "\"" "\\\"" value "${value}")
    if(value MATCHES "[\n\r\t]")
        message(FATAL_ERROR "A recorded origin has a control character: ${value}")
    endif()
    set(${out} "\"${value}\"" PARENT_SCOPE)
endfunction()

function(_aros_origin_list out)
    set(_items "")
    foreach(_value IN LISTS ARGN)
        _aros_origin_string(_item "${_value}")
        list(APPEND _items "${_item}")
    endforeach()
    list(JOIN _items "," _items)
    set(${out} "[${_items}]" PARENT_SCOPE)
endfunction()

# The directory of a recipe relative to the source tree. Anything else has no
# such directory and becomes null.
function(_aros_origin_directory out directory)
    set(_result "null")
    if(directory)
        if(IS_ABSOLUTE "${directory}")
            cmake_path(NORMAL_PATH directory)
            set(_root "${AROS_SOURCE_DIR}")
            cmake_path(NORMAL_PATH _root)
            cmake_path(IS_PREFIX _root "${directory}" _inside)
            if(_inside)
                cmake_path(RELATIVE_PATH directory BASE_DIRECTORY "${_root}")
            else()
                set(directory "")
            endif()
        endif()
        if(directory AND NOT directory STREQUAL "." AND NOT directory MATCHES "^\\.\\.")
            string(REGEX REPLACE "/+$" "" directory "${directory}")
            _aros_origin_string(_result "${directory}")
        endif()
    endif()
    set(${out} "${_result}" PARENT_SCOPE)
endfunction()

function(_aros_origin_append line)
    set_property(GLOBAL APPEND_STRING PROPERTY AROS_ORIGIN_RECORDS "${line}\n")
    get_property(_scheduled GLOBAL PROPERTY AROS_ORIGINS_SCHEDULED)
    if(NOT _scheduled)
        set_property(GLOBAL PROPERTY AROS_ORIGINS_SCHEDULED TRUE)
        cmake_language(DEFER DIRECTORY "${CMAKE_SOURCE_DIR}" CALL _aros_defer_origins)
    endif()
endfunction()

# Other deferred calls declare outputs too. Queueing once more runs after them.
function(_aros_defer_origins)
    cmake_language(DEFER DIRECTORY "${CMAKE_SOURCE_DIR}" CALL aros_write_origins)
endfunction()

function(aros_record_origin)
    cmake_parse_arguments(PARSE_ARGV 0 RO "" "TARGET;RECIPE_DIRECTORY;ARCHIVE" "FILES;SOURCES;MEMBERS")
    if(RO_UNPARSED_ARGUMENTS OR NOT RO_TARGET)
        message(FATAL_ERROR "aros_record_origin: TARGET is required: ${RO_UNPARSED_ARGUMENTS}")
    endif()
    set(_system "${CMAKE_BINARY_DIR}/SYS")
    set(_files "")
    foreach(_file IN LISTS RO_FILES)
        cmake_path(IS_PREFIX _system "${_file}" NORMALIZE _inside)
        if(_inside)
            cmake_path(NORMAL_PATH _file)
            list(APPEND _files "${_file}")
        endif()
    endforeach()
    if(NOT _files)
        return()
    endif()
    _aros_origin_string(_target "${RO_TARGET}")
    _aros_origin_directory(_directory "${RO_RECIPE_DIRECTORY}")
    _aros_origin_list(_files ${_files})
    _aros_origin_list(_sources ${RO_SOURCES})
    _aros_origin_list(_members ${RO_MEMBERS})
    set(_archive "null")
    if(RO_ARCHIVE)
        _aros_origin_string(_archive "${RO_ARCHIVE}")
    endif()
    _aros_origin_append("{\"kind\":\"files\",\"target\":${_target},\"directory\":${_directory},\"archive\":${_archive},\"files\":${_files},\"sources\":${_sources},\"members\":${_members}}")
endfunction()

function(aros_record_tree_origin)
    cmake_parse_arguments(PARSE_ARGV 0 RO "" "TARGET;RECIPE_DIRECTORY;SOURCE;DESTINATION" "ONLY;EXCEPT")
    if(RO_UNPARSED_ARGUMENTS OR NOT RO_TARGET OR NOT RO_SOURCE OR NOT RO_DESTINATION)
        message(FATAL_ERROR "aros_record_tree_origin: TARGET, SOURCE and DESTINATION are required")
    endif()
    set(_system "${CMAKE_BINARY_DIR}/SYS")
    cmake_path(IS_PREFIX _system "${RO_DESTINATION}" NORMALIZE _inside)
    if(NOT _inside)
        return()
    endif()
    _aros_origin_string(_target "${RO_TARGET}")
    _aros_origin_directory(_directory "${RO_RECIPE_DIRECTORY}")
    _aros_origin_string(_source "${RO_SOURCE}")
    _aros_origin_string(_destination "${RO_DESTINATION}")
    _aros_origin_list(_only ${RO_ONLY})
    _aros_origin_list(_except ${RO_EXCEPT})
    _aros_origin_append("{\"kind\":\"tree\",\"target\":${_target},\"directory\":${_directory},\"source\":${_source},\"destination\":${_destination},\"only\":${_only},\"except\":${_except}}")
endfunction()

function(aros_record_generated_tree_origin target recipe_directory path)
    _aros_origin_string(_target "${target}")
    _aros_origin_directory(_directory "${recipe_directory}")
    _aros_origin_string(_path "${path}")
    _aros_origin_append("{\"kind\":\"generated\",\"target\":${_target},\"directory\":${_directory},\"destination\":${_path}}")
endfunction()

function(aros_record_installed_origin)
    cmake_parse_arguments(PARSE_ARGV 0 RO "" "TARGET;RECIPE_DIRECTORY;MANIFEST;SOURCE" "")
    if(RO_UNPARSED_ARGUMENTS OR NOT RO_TARGET OR NOT RO_MANIFEST OR NOT RO_SOURCE)
        message(FATAL_ERROR "aros_record_installed_origin: TARGET, MANIFEST and SOURCE are required")
    endif()
    _aros_origin_string(_target "${RO_TARGET}")
    _aros_origin_directory(_directory "${RO_RECIPE_DIRECTORY}")
    _aros_origin_string(_manifest "${RO_MANIFEST}")
    _aros_origin_string(_source "${RO_SOURCE}")
    _aros_origin_append("{\"kind\":\"installed\",\"target\":${_target},\"directory\":${_directory},\"manifest\":${_manifest},\"source\":${_source}}")
endfunction()

# The nearest directory above a source file that has a recipe.
function(aros_origin_recipe_directory out source)
    set(_root "${AROS_SOURCE_DIR}")
    cmake_path(NORMAL_PATH _root)
    cmake_path(NORMAL_PATH source)
    set(_result "")
    while(TRUE)
        cmake_path(GET source PARENT_PATH source)
        cmake_path(IS_PREFIX _root "${source}" _inside)
        if(NOT _inside OR source STREQUAL _root)
            break()
        endif()
        if(EXISTS "${source}/mmakefile.src" OR EXISTS "${source}/mmakefile")
            set(_result "${source}")
            break()
        endif()
    endwhile()
    set(${out} "${_result}" PARENT_SCOPE)
endfunction()

function(aros_record_engine_origin file source)
    set(_system "${CMAKE_BINARY_DIR}/SYS")
    cmake_path(IS_PREFIX _system "${file}" NORMALIZE _inside)
    if(NOT _inside)
        return()
    endif()
    aros_origin_recipe_directory(_directory "${source}")
    _aros_origin_directory(_directory "${_directory}")
    if(_directory STREQUAL "null")
        return()
    endif()
    cmake_path(NORMAL_PATH file)
    _aros_origin_string(_path "${file}")
    _aros_origin_append("{\"kind\":\"generated\",\"target\":null,\"directory\":${_directory},\"destination\":${_path}}")
endfunction()

function(aros_record_source_origin file source)
    string(SHA256 _key "${file}")
    set_property(GLOBAL PROPERTY "AROS_ORIGIN_SOURCE_${_key}" "${source}")
endfunction()

# Targets the build makes: the default target of MetaMake, the image, and the
# packages with their members, as far as this architecture has them. The other
# closure of the engine ends before the packages are attached.
function(_aros_origin_built out)
    get_property(_queue GLOBAL PROPERTY AROS_METAMAKE_DEFAULT_ROOT)
    get_property(_packages GLOBAL PROPERTY AROS_PACKAGE_TARGETS)
    get_property(_kickstarts GLOBAL PROPERTY AROS_KICKSTART_TARGETS)
    list(APPEND _queue ${_packages} ${_kickstarts} boot-iso)
    set(_built "")
    while(_queue)
        set(_next "")
        foreach(_target IN LISTS _queue)
            if(NOT TARGET "${_target}" OR DEFINED "_seen_${_target}")
                continue()
            endif()
            set("_seen_${_target}" TRUE)
            list(APPEND _built "${_target}")
            foreach(_property IN ITEMS MANUALLY_ADDED_DEPENDENCIES AROS_ORIGIN_MEMBERS)
                get_property(_edges TARGET "${_target}" PROPERTY ${_property})
                list(APPEND _next ${_edges})
            endforeach()
        endforeach()
        set(_queue "${_next}")
    endwhile()
    list(SORT _built)
    set(${out} "${_built}" PARENT_SCOPE)
endfunction()

# Linked files are found here, because the directory of a module is settled only
# after the closure of the default target is known.
function(aros_write_origins)
    set(_system "${CMAKE_BINARY_DIR}/SYS")
    set(_linked "")
    get_property(_targets DIRECTORY "${CMAKE_SOURCE_DIR}" PROPERTY BUILDSYSTEM_TARGETS)
    foreach(_target IN LISTS _targets)
        get_target_property(_type "${_target}" TYPE)
        if(_type STREQUAL "EXECUTABLE")
            get_target_property(_output "${_target}" RUNTIME_OUTPUT_DIRECTORY)
        elseif(_type STREQUAL "STATIC_LIBRARY")
            get_target_property(_output "${_target}" ARCHIVE_OUTPUT_DIRECTORY)
        else()
            continue()
        endif()
        if(NOT _output)
            continue()
        endif()
        # A module outside SYS may be a member of a package.
        cmake_path(IS_PREFIX _system "${_output}" NORMALIZE _inside)
        get_target_property(_name "${_target}" AROS_CANONICAL_RUNTIME_NAME)
        if(NOT _inside AND NOT _name)
            continue()
        endif()
        # %build_progs makes one target of each program.
        get_target_property(_owner "${_target}" AROS_LINK_DECLARATION_ID)
        if(NOT _owner)
            set(_owner "${_target}")
        endif()
        get_target_property(_recipe "${_target}" AROS_RECIPE_DIRECTORY)
        if(NOT _recipe)
            set(_recipe "")
        endif()
        get_target_property(_copies "${_target}" AROS_ORIGIN_COPIES)
        if(_copies)
            aros_record_origin(TARGET "${_owner}" RECIPE_DIRECTORY "${_recipe}" FILES ${_copies})
        endif()
        # Only the sources of fetched archives say more than the recipe does.
        get_target_property(_sources "${_target}" SOURCES)
        if(NOT _sources OR NOT AROS_PORTS_DIR)
            set(_sources "")
        endif()
        set(_fetched "")
        foreach(_source IN LISTS _sources)
            string(SHA256 _key "${_source}")
            get_property(_original GLOBAL PROPERTY "AROS_ORIGIN_SOURCE_${_key}")
            if(_original)
                set(_source "${_original}")
            endif()
            cmake_path(IS_PREFIX AROS_PORTS_DIR "${_source}" _inside)
            if(_inside)
                cmake_path(GET _source PARENT_PATH _source)
                list(APPEND _fetched "${_source}")
            endif()
        endforeach()
        list(REMOVE_DUPLICATES _fetched)

        set(_config "")
        set(_override "")
        set(_module "null")
        if(_name)
            _aros_origin_string(_module "${_name}")
        endif()
        if(_name AND _recipe)
            cmake_path(GET _name STEM LAST_ONLY _stem)
            _aros_module_config(_config "${_target}" "${_recipe}" "${_stem}")
            string(MAKE_C_IDENTIFIER "${_target}" _key)
            get_property(_override GLOBAL PROPERTY "AROS_MODULE_CONFIG_OVERRIDE_${_key}")
            if(NOT EXISTS "${_config}")
                set(_config "")
            endif()
        endif()

        _aros_origin_string(_owner "${_owner}")
        _aros_origin_directory(_recipe "${_recipe}")
        _aros_origin_list(_fetched ${_fetched})
        if(_config)
            _aros_origin_string(_config "${_config}")
        else()
            set(_config "null")
        endif()
        if(_override)
            _aros_origin_string(_override "${_override}")
        else()
            set(_override "null")
        endif()
        string(APPEND _linked "{\"kind\":\"linked\",\"target\":${_owner},\"directory\":${_recipe},\"file\":\"$<TARGET_FILE:${_target}>\",\"sources\":${_fetched},\"module\":${_module},\"config\":${_config},\"config_override\":${_override}}\n")
    endforeach()

    get_property(_fetches GLOBAL PROPERTY AROS_FETCH_TARGETS)
    foreach(_fetch IN LISTS _fetches)
        get_property(_archive TARGET "${_fetch}" PROPERTY AROS_FETCH_ARCHIVE)
        get_property(_destination TARGET "${_fetch}" PROPERTY AROS_FETCH_DESTINATION)
        set(_port "null")
        if(NOT IS_ABSOLUTE "${_destination}")
            # A single file stays where it is downloaded.
            get_property(_location TARGET "${_fetch}" PROPERTY AROS_FETCH_LOCATION)
            set(_destination "${_location}/${_archive}")
        elseif(AROS_PORTS_DIR)
            # The name of the directory tells what an archive such as v1.23.7 holds.
            cmake_path(IS_PREFIX AROS_PORTS_DIR "${_destination}" NORMALIZE _inside)
            if(_inside)
                cmake_path(RELATIVE_PATH _destination BASE_DIRECTORY "${AROS_PORTS_DIR}"
                    OUTPUT_VARIABLE _port)
                _aros_origin_string(_port "${_port}")
            endif()
        endif()
        _aros_origin_string(_archive "${_archive}")
        _aros_origin_string(_destination "${_destination}")
        string(APPEND _linked "{\"kind\":\"archive\",\"name\":${_archive},\"port\":${_port},\"destination\":${_destination}}\n")
    endforeach()

    # Several recipes may declare the same file. Those the build leaves out did
    # not make it.
    _aros_origin_built(_built)
    _aros_origin_list(_built ${_built})
    _aros_origin_string(_source_root "${AROS_SOURCE_DIR}")
    _aros_origin_string(_build_root "${CMAKE_BINARY_DIR}")
    set(_head "{\"kind\":\"build\",\"format_version\":1,\"source_root\":${_source_root},\"build_root\":${_build_root},\"built\":${_built}}\n")
    get_property(_records GLOBAL PROPERTY AROS_ORIGIN_RECORDS)
    file(GENERATE OUTPUT "${CMAKE_BINARY_DIR}/${AROS_ORIGINS_FILE}"
        CONTENT "${_head}${_records}${_linked}")
endfunction()
