# Exact source invocation metadata. This does not infer a KOBJ contract from a
# runtime suffix, a config file or a board ID: those are different source facts.
include_guard(GLOBAL)
include(CMakeParseArguments)

function(aros_record_module_macro)
    cmake_parse_arguments(PARSE_ARGV 0 MM "" "OWNER;FORM;VERSION_EXTRA" "")
    if(MM_UNPARSED_ARGUMENTS OR MM_KEYWORDS_MISSING_VALUES OR
       NOT "${MM_OWNER}" MATCHES "^[A-Za-z0-9_.+-]+$" OR
       NOT "${MM_FORM}" MATCHES "^(full|runtime-only|abi-only|simple)$")
        message(FATAL_ERROR "Invalid source module macro contract: owner='${MM_OWNER}', form='${MM_FORM}'")
    endif()
    get_property(_recorded GLOBAL PROPERTY "AROS_MODULE_MACRO_${MM_OWNER}" SET)
    if(_recorded)
        message(FATAL_ERROR "Duplicate source module macro contract for ${MM_OWNER}")
    endif()
    if(DEFINED MM_VERSION_EXTRA)
        if(NOT MM_VERSION_EXTRA MATCHES "^[A-Za-z0-9_+. -]+$")
            message(FATAL_ERROR "Invalid source module version label for ${MM_OWNER}")
        endif()
        set_property(GLOBAL PROPERTY "AROS_MODULE_VERSION_${MM_OWNER}" "${MM_VERSION_EXTRA}")
    endif()
    set_property(GLOBAL PROPERTY "AROS_MODULE_MACRO_${MM_OWNER}" "${MM_FORM}")
endfunction()

# RESIDENT_BEGIN belongs first in the disk module. Keep it out of KOBJs,
# client archives and header-only projections, which have separate consumers.
function(aros_attach_resident_entry owner)
    if(NOT AROS_NATIVE_BUILD_CONTRACT_VALIDATED OR NOT TARGET "${owner}")
        return()
    endif()
    get_target_property(_kind "${owner}" TYPE)
    if(NOT _kind STREQUAL "EXECUTABLE")
        return()
    endif()
    get_property(_form GLOBAL PROPERTY "AROS_MODULE_MACRO_${owner}")
    if(NOT _form MATCHES "^(full|runtime-only)$")
        message(FATAL_ERROR "Invalid resident entry owner: ${owner}")
    endif()
    set(_entry "${AROS_SOURCE_DIR}/compiler/libinit/libentry.c")
    get_target_property(_sources "${owner}" SOURCES)
    list(REMOVE_ITEM _sources "${_entry}")
    set_property(TARGET "${owner}" PROPERTY SOURCES "${_entry}" ${_sources})
endfunction()
