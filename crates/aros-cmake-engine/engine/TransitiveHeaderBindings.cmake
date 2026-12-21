# Bounded traversal of literal includes through staged-header ownership.
#
# A genmodule config can include a checked-in public header which in turn
# includes a header supplied by a fetched port.  The compiler sees that chain
# only after the port header should already exist, so derive the complete owner
# set at configure time from the source provenance recorded by
# aros_copy_includes().  Traversal follows only declared staging bindings, is
# cycle-safe, and has both depth and file-count bounds.

include_guard(GLOBAL)

function(_aros_parse_staged_header_binding
        binding out_header out_owner out_hash out_source)
    string(REPLACE "|" ";" _fields "${binding}")
    list(LENGTH _fields _length)
    if(_length LESS 2 OR _length GREATER 4)
        set(${out_header} "" PARENT_SCOPE)
        set(${out_owner} "" PARENT_SCOPE)
        set(${out_hash} "" PARENT_SCOPE)
        set(${out_source} "" PARENT_SCOPE)
        return()
    endif()
    list(GET _fields 0 _header)
    list(GET _fields 1 _owner)
    set(_hash "")
    set(_source "")
    if(_length GREATER 2)
        list(GET _fields 2 _hash)
    endif()
    if(_length GREATER 3)
        list(GET _fields 3 _source)
    endif()
    set(${out_header} "${_header}" PARENT_SCOPE)
    set(${out_owner} "${_owner}" PARENT_SCOPE)
    set(${out_hash} "${_hash}" PARENT_SCOPE)
    set(${out_source} "${_source}" PARENT_SCOPE)
endfunction()

# Build a constant-time lookup table for the current staged-header bindings.
# Early genmodule consumers can run while the graph is still growing, so cache
# the index by the complete binding list and rebuild it when that list changes.
function(_aros_prepare_staged_header_binding_index)
    get_property(_bindings GLOBAL PROPERTY AROS_STAGED_HEADER_BINDINGS)
    string(SHA256 _bindings_fingerprint "${_bindings}")
    get_property(_indexed_fingerprint GLOBAL PROPERTY
        AROS_STAGED_HEADER_BINDING_INDEX_FINGERPRINT)
    if(_indexed_fingerprint STREQUAL _bindings_fingerprint)
        return()
    endif()

    # Clear buckets from the previous binding list before rebuilding. In
    # particular, replaced declarations must not leave stale owners in a
    # bucket, and repeated preparation must not append duplicate entries.
    get_property(_old_bucket_keys GLOBAL PROPERTY
        AROS_STAGED_HEADER_BINDING_INDEX_BUCKET_KEYS)
    foreach(_bucket_key IN LISTS _old_bucket_keys)
        set_property(GLOBAL PROPERTY
            "AROS_STAGED_HEADER_BINDING_INDEX_${_bucket_key}" "")
    endforeach()

    set(_bucket_keys "")
    foreach(_binding IN LISTS _bindings)
        _aros_parse_staged_header_binding("${_binding}"
            _header _owner _hash _source)
        if(NOT _header)
            continue()
        endif()
        string(SHA256 _header_key "${_header}")
        if(NOT _header_key IN_LIST _bucket_keys)
            list(APPEND _bucket_keys "${_header_key}")
        endif()
        set_property(GLOBAL APPEND PROPERTY
            "AROS_STAGED_HEADER_BINDING_INDEX_${_header_key}" "${_binding}")
    endforeach()
    set_property(GLOBAL PROPERTY AROS_STAGED_HEADER_BINDING_INDEX_BUCKET_KEYS
        "${_bucket_keys}")
    set_property(GLOBAL PROPERTY AROS_STAGED_HEADER_BINDING_INDEX_FINGERPRINT
        "${_bindings_fingerprint}")
    set_property(GLOBAL PROPERTY AROS_STAGED_HEADER_BINDING_INDEX_READY TRUE)
endfunction()

# Fallbacks are never SDK publications. A generated family has an owner
# and include root. A checked-in file is copied only on explicit demand.
function(_aros_private_header header owner path)
    string(SHA256 key "${header}")
    set_property(GLOBAL APPEND PROPERTY "AROS_PRIVATE_HEADER_${key}" "${owner}|${path}")
endfunction()

# Expose only the declared headers of an installation, never the entire
# install prefix. Keep siblings together for inline and prototype includes.
function(_aros_private_installed_headers owner prefix)
    string(SHA256 id "${owner}|${prefix}|${ARGN}")
    set(root "${CMAKE_CURRENT_BINARY_DIR}/CMakeFiles/aros-private/${id}")
    set(outputs "")
    foreach(product IN LISTS ARGN)
        file(RELATIVE_PATH rel "${prefix}" "${product}")
        if(rel MATCHES "^[A-Za-z0-9_+-][A-Za-z0-9_.+/-]*[.]h$")
            _aros_private_header("${rel}" "${owner}-private-headers" "${root}")
            get_filename_component(dir "${root}/${rel}" DIRECTORY)
            add_custom_command(OUTPUT "${root}/${rel}"
                COMMAND "${CMAKE_COMMAND}" -E make_directory "${dir}"
                COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${product}" "${root}/${rel}"
                DEPENDS "${owner}" "${product}" VERBATIM)
            list(APPEND outputs "${root}/${rel}")
        endif()
    endforeach()
    if(outputs)
        add_custom_target("${owner}-private-headers" DEPENDS ${outputs})
    endif()
endfunction()

function(_aros_bind_private_header target header key)
    get_property(candidates GLOBAL PROPERTY "AROS_PRIVATE_HEADER_${key}")
    list(REMOVE_DUPLICATES candidates)
    list(LENGTH candidates count)
    if(NOT count EQUAL 1 OR EXISTS "${AROS_SDK_INCLUDE_DIR}/${header}"
       OR EXISTS "${AROS_GENINC_DIR}/${header}")
        return()
    endif()
    string(REPLACE "|" ";" fields "${candidates}")
    list(GET fields 0 owner)
    list(GET fields 1 path)
    if(owner)
        add_dependencies("${target}" "${owner}")
        set(root "${path}")
    else()
        string(SHA256 id "${path}|${header}")
        set(root "${CMAKE_CURRENT_BINARY_DIR}/CMakeFiles/aros-private/${id}")
        configure_file("${path}" "${root}/${header}" COPYONLY)
    endif()
    target_include_directories("${target}" AFTER PRIVATE "${root}")
endfunction()

# _aros_collect_transitive_header_bindings(<owners-var> <hashes-var> [TARGET name] <file>...)
#
# AROS_STAGED_HEADER_BINDINGS entries have this stable shape:
#   <public header>|<owner target>|<optional deferred hash>|<source file>
# Older two/three-field entries remain accepted for compatibility, but cannot
# be traversed without their source field.
function(_aros_collect_transitive_header_bindings
        out_owners out_deferred_hashes)
    get_property(_bindings GLOBAL PROPERTY AROS_STAGED_HEADER_BINDINGS)
    _aros_prepare_staged_header_binding_index()
    set(_files ${ARGN})
    set(_consumer "")
    if(ARGV2 STREQUAL "TARGET")
        list(POP_FRONT _files _keyword _name)
        get_target_property(_kind "${_name}" TYPE)
        if(_kind STREQUAL "EXECUTABLE")
            set(_consumer "${_name}")
        endif()
    endif()
    if(NOT _files OR (NOT _bindings AND NOT _consumer))
        set(${out_owners} "" PARENT_SCOPE)
        set(${out_deferred_hashes} "" PARENT_SCOPE)
        return()
    endif()

    set(_max_depth 16)
    set(_max_files 256)
    set(_queue "")
    foreach(_initial_file IN LISTS _files)
        if(EXISTS "${_initial_file}")
            list(APPEND _queue "0|${_initial_file}")
        endif()
    endforeach()
    set(_visited "")
    set(_owners "")
    set(_deferred_hashes "")
    set(_scanned 0)

    while(_queue AND _scanned LESS _max_files)
        list(POP_FRONT _queue _entry)
        string(FIND "${_entry}" "|" _separator)
        if(_separator LESS 1)
            continue()
        endif()
        string(SUBSTRING "${_entry}" 0 ${_separator} _depth)
        math(EXPR _path_start "${_separator} + 1")
        string(SUBSTRING "${_entry}" ${_path_start} -1 _path)
        if(_path IN_LIST _visited OR NOT EXISTS "${_path}")
            continue()
        endif()
        list(APPEND _visited "${_path}")
        math(EXPR _scanned "${_scanned} + 1")

        file(STRINGS "${_path}" _include_lines
            REGEX "^[ \t]*#[ \t]*(include[ \t]+[<\"]|if|endif)")
        set(_conditional 0)
        foreach(_line IN LISTS _include_lines)
            if(_line MATCHES "^[ \t]*#[ \t]*if")
                math(EXPR _conditional "${_conditional} + 1")
                continue()
            elseif(_line MATCHES "^[ \t]*#[ \t]*endif")
                math(EXPR _conditional "${_conditional} - 1")
                continue()
            endif()
            if(NOT _line MATCHES
               "^[ \t]*#[ \t]*include[ \t]+[<\"]([^>\"]+)[>\"]")
                continue()
            endif()
            set(_included_header "${CMAKE_MATCH_1}")
            string(SHA256 _included_header_key "${_included_header}")
            get_property(_matching_bindings GLOBAL PROPERTY
                "AROS_STAGED_HEADER_BINDING_INDEX_${_included_header_key}")
            if(_consumer AND NOT _matching_bindings AND _depth EQUAL 0
               AND _conditional EQUAL 0 AND _line MATCHES "include[ \t]+<")
                _aros_bind_private_header("${_consumer}" "${_included_header}" "${_included_header_key}")
            endif()
            foreach(_binding IN LISTS _matching_bindings)
                _aros_parse_staged_header_binding("${_binding}"
                    _header _owner _hash _source)
                if(NOT _header STREQUAL _included_header OR NOT _owner)
                    continue()
                endif()
                list(APPEND _owners "${_owner}")
                if(_hash)
                    list(APPEND _deferred_hashes "${_hash}")
                endif()
                if(_depth LESS _max_depth AND _source AND EXISTS "${_source}")
                    math(EXPR _next_depth "${_depth} + 1")
                    list(APPEND _queue "${_next_depth}|${_source}")
                endif()
            endforeach()

            # Port sources with an extensionless MetaMake spelling are reached
            # through the small wrapper produced by aros_resolve_sources().
            # Follow literal quoted local includes as well as staged public
            # headers, so that wrapper -> fetched source -> public header is
            # one dependency chain. Angle includes remain confined to declared
            # staged bindings; an arbitrary host/system include must never
            # become configure-time input.
            if(_depth LESS _max_depth AND _line MATCHES
               "^[ \t]*#[ \t]*include[ \t]+\"([^\"]+)\"")
                set(_local_include "${CMAKE_MATCH_1}")
                if(IS_ABSOLUTE "${_local_include}")
                    set(_local_path "${_local_include}")
                else()
                    get_filename_component(_current_dir "${_path}" DIRECTORY)
                    set(_local_path "${_current_dir}/${_local_include}")
                endif()
                cmake_path(NORMAL_PATH _local_path)
                if(EXISTS "${_local_path}")
                    math(EXPR _next_depth "${_depth} + 1")
                    list(APPEND _queue "${_next_depth}|${_local_path}")
                endif()
            endif()
        endforeach()
    endwhile()

    list(REMOVE_DUPLICATES _owners)
    list(REMOVE_DUPLICATES _deferred_hashes)
    set(${out_owners} "${_owners}" PARENT_SCOPE)
    set(${out_deferred_hashes} "${_deferred_hashes}" PARENT_SCOPE)
endfunction()
