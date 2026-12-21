# An object embedded as a C byte array into another module's arch objects.
#
# A module can carry a separately compiled object as data: btmidi.class and
# camdusbmidi.class write their CAMD driver to DEVS:Midi/, and camd.library
# LoadSeg()s it. The reference compiles the driver with %compile_q, turns the
# object into a C array with `od | sed`, compiles that array into the module's
# arch object directory, and build_module_core links everything in
# `$(wildcard $(<mmake>_OBJDIR)/arch/*.o)`.
#
# The transpiler admits exactly that rule shape (object_arrays.rs) and names the
# consuming module. Here the driver is compiled with this configuration's own
# flags and the mmakefile's include directories, the array is written by
# WriteObjectArray.cmake, compiled, and copied to the path the reference uses,
# then attached to the module like a wrapped binary.

include_guard(GLOBAL)

# aros_embed_object_array(NAME <n> OWNER <aggregate> CONSUMER <module mmake>
#                         DIRECTORY <dir> SOURCE <basename> [INCLUDES <dirs...>]
#                         ARRAY_SOURCE <path> OUTPUT <path>
#                         [PREFIX <lines...>] [SUFFIX <lines...>])
function(aros_embed_object_array)
    cmake_parse_arguments(PARSE_ARGV 0 EA ""
        "NAME;OWNER;CONSUMER;DIRECTORY;SOURCE;ARRAY_SOURCE;OUTPUT"
        "INCLUDES;PREFIX;SUFFIX")
    if(EA_UNPARSED_ARGUMENTS)
        message(FATAL_ERROR
            "aros_embed_object_array: unexpected arguments ${EA_UNPARSED_ARGUMENTS}")
    endif()
    foreach(_required NAME OWNER CONSUMER DIRECTORY SOURCE ARRAY_SOURCE OUTPUT)
        if(NOT EA_${_required})
            message(FATAL_ERROR "aros_embed_object_array: ${_required} is required")
        endif()
    endforeach()
    if(NOT EA_NAME MATCHES "^[A-Za-z0-9][A-Za-z0-9_.+-]*$")
        message(FATAL_ERROR "aros_embed_object_array: unsafe NAME ${EA_NAME}")
    endif()

    # A standalone-linked consumer has no target yet; its object library
    # carries the name.
    if(NOT TARGET "${EA_CONSUMER}" AND NOT TARGET "${EA_CONSUMER}-objs")
        set_property(GLOBAL APPEND PROPERTY AROS_OBJECT_ARRAY_GAPS
            "${EA_NAME}: consumer ${EA_CONSUMER} is not a target here")
        return()
    endif()
    aros_resolve_sources(_sources "${EA_DIRECTORY}"
        MMAKE_ID "${EA_OWNER}"
        SOURCES ${EA_SOURCE})
    if(NOT _sources)
        set_property(GLOBAL APPEND PROPERTY AROS_OBJECT_ARRAY_GAPS
            "${EA_NAME}: no source ${EA_SOURCE} in ${EA_DIRECTORY}")
        return()
    endif()

    set(_object_target "${EA_OWNER}-${EA_NAME}-object")
    set(_array_target "${EA_OWNER}-${EA_NAME}-array")
    if(TARGET "${_object_target}")
        return()
    endif()

    # The embedded object, compiled for the consumer's architecture.
    add_library("${_object_target}" OBJECT ${_sources})
    aros_gate_arch("${_object_target}" "${EA_DIRECTORY}")
    aros_apply_includes("${_object_target}"
        MODULE_DIR "${EA_DIRECTORY}"
        INCLUDES ${EA_INCLUDES})
    get_property(_consumer_isa GLOBAL PROPERTY "AROS_ISA_OPTIONS_${EA_CONSUMER}")
    if(_consumer_isa)
        target_compile_options("${_object_target}" PRIVATE ${_consumer_isa})
    endif()
    # The aggregate's #MM prerequisites come first: btmidi's driver includes
    # <proto/btmidi.h> from the class's private include directory, which
    # kernel-bluetooth-classes-btmidi-includes writes. They were attached to
    # the aggregate before this runs; later ones reach the members through
    # AROS_PROGRAM_GROUP_MEMBERS in aros_add_target_dependency.
    if(TARGET "${EA_OWNER}")
        get_target_property(_owner_deps "${EA_OWNER}" MANUALLY_ADDED_DEPENDENCIES)
        if(_owner_deps)
            add_dependencies("${_object_target}" ${_owner_deps})
        endif()
    endif()

    # The array text. The literal lines are written now, so none of them has
    # to survive a command line; WriteObjectArray only rewrites a changed file.
    get_filename_component(_array_dir "${EA_ARRAY_SOURCE}" DIRECTORY)
    set(_prefix_file "${EA_ARRAY_SOURCE}.prefix")
    set(_suffix_file "${EA_ARRAY_SOURCE}.suffix")
    foreach(_part PREFIX SUFFIX)
        set(_text "")
        foreach(_line IN LISTS EA_${_part})
            string(APPEND _text "${_line}\n")
        endforeach()
        string(TOLOWER "${_part}" _lower)
        set(_file "${EA_ARRAY_SOURCE}.${_lower}")
        set(_current "")
        if(EXISTS "${_file}")
            file(READ "${_file}" _current)
        endif()
        if(NOT _current STREQUAL _text)
            file(WRITE "${_file}" "${_text}")
        endif()
    endforeach()
    add_custom_command(
        OUTPUT "${EA_ARRAY_SOURCE}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${_array_dir}"
        COMMAND "${CMAKE_COMMAND}"
            "-DINPUT=$<TARGET_OBJECTS:${_object_target}>"
            "-DPREFIX_FILE=${_prefix_file}"
            "-DSUFFIX_FILE=${_suffix_file}"
            "-DOUTPUT=${EA_ARRAY_SOURCE}"
            -P "${AROS_CMAKE_ENGINE_DIR}/WriteObjectArray.cmake"
        DEPENDS "${_object_target}" "$<TARGET_OBJECTS:${_object_target}>"
            "${_prefix_file}" "${_suffix_file}"
            "${AROS_CMAKE_ENGINE_DIR}/WriteObjectArray.cmake"
        COMMENT "Embedding ${EA_SOURCE}"
        VERBATIM)

    # The array, compiled like any other source of the consumer's
    # architecture, then placed where the reference puts it.
    add_library("${_array_target}" OBJECT "${EA_ARRAY_SOURCE}")
    aros_gate_arch("${_array_target}" "${EA_DIRECTORY}")
    aros_apply_includes("${_array_target}" MODULE_DIR "${EA_DIRECTORY}")
    if(_consumer_isa)
        target_compile_options("${_array_target}" PRIVATE ${_consumer_isa})
    endif()
    get_filename_component(_output_dir "${EA_OUTPUT}" DIRECTORY)
    add_custom_command(
        OUTPUT "${EA_OUTPUT}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${_output_dir}"
        COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "$<TARGET_OBJECTS:${_array_target}>" "${EA_OUTPUT}"
        DEPENDS "${_array_target}" "$<TARGET_OBJECTS:${_array_target}>"
        COMMENT "Placing ${EA_NAME} in the arch objects of ${EA_CONSUMER}"
        VERBATIM)
    if(TARGET "${EA_OWNER}")
        add_custom_target("${EA_OWNER}-${EA_NAME}" DEPENDS "${EA_OUTPUT}")
        add_dependencies("${EA_OWNER}" "${EA_OWNER}-${EA_NAME}")
        set_property(TARGET "${EA_OWNER}" APPEND PROPERTY
            AROS_PROGRAM_GROUP_MEMBERS "${_object_target}")
    endif()

    aros_attach_external_object("${EA_CONSUMER}" "${EA_OUTPUT}")
endfunction()

# aros_report_object_array_gaps()
#
# Embedded objects this configuration could not build, written out rather than
# implied.
function(aros_report_object_array_gaps)
    get_property(_gaps GLOBAL PROPERTY AROS_OBJECT_ARRAY_GAPS)
    set(_report "${CMAKE_BINARY_DIR}/generated_targets.object-array-gaps.txt")
    if(NOT _gaps)
        file(REMOVE "${_report}")
        return()
    endif()
    list(REMOVE_DUPLICATES _gaps)
    list(SORT _gaps)
    string(REPLACE ";" "\n" _body "${_gaps}")
    file(WRITE "${_report}" "${_body}\n")
    list(LENGTH _gaps _count)
    message(STATUS
        "⚠️  ${_count} embedded object array(s) not built here -> ${_report}")
endfunction()
