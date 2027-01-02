cmake_minimum_required(VERSION 3.22)
project(ArchQuoteIncludesFixture LANGUAGES C ASM)
list(INSERT CMAKE_MODULE_PATH 0 "${CMAKE_CURRENT_LIST_DIR}/cmake")
set(AROS_TARGET_CPU x86_64)
set(AROS_TARGET_PLATFORM pc)
set(AROS_SOURCE_DIR "${CMAKE_BINARY_DIR}/source inputs")
set(_arch "${AROS_SOURCE_DIR}/arch/all-pc/probe")
set(_extra "${AROS_SOURCE_DIR}/extra quotes")
set(_angle "${AROS_SOURCE_DIR}/angle")
set(_ordinary "${AROS_SOURCE_DIR}/ordinary")
file(MAKE_DIRECTORY "${_arch}" "${_extra}" "${_angle}" "${_ordinary}")
file(MAKE_DIRECTORY "${AROS_SOURCE_DIR}/compiler/startup")
# The engine registers these excluded startup targets even though the fixture
# builds only objects. They are never compiled or used as search-path evidence.
file(WRITE "${AROS_SOURCE_DIR}/compiler/startup/startup.c" "int unused_startup;\n")
file(WRITE "${AROS_SOURCE_DIR}/compiler/startup/detach.c" "int unused_detach;\n")
file(WRITE "${_extra}/selected.h" "#define SELECTED 11\n")
file(WRITE "${_ordinary}/selected.h" "#define SELECTED 22\n")
file(WRITE "${_angle}/selected.h" "#define SELECTED 33\n")
file(WRITE "${_arch}/special.c" [=[
#include "selected.h"
#if SELECTED != 11
#error wrong explicit quote include
#endif
#undef SELECTED
#include <selected.h>
#if SELECTED != 33
#error extra quote path polluted angle lookup
#endif
#ifndef EXPECT_CODEGEN
#error source codegen flags were lost
#endif
int special;
]=])
file(WRITE "${_arch}/special-asm.S" [=[
#include "selected.h"
#if SELECTED != 11
#error wrong explicit quote include
#endif
.text
]=])
set(_regular "${AROS_SOURCE_DIR}/regular.c")
file(WRITE "${_regular}" [=[
#include "selected.h"
#if SELECTED != 22
#error explicit quote path leaked to an ordinary source
#endif
int regular;
]=])
set(_shared "${AROS_SOURCE_DIR}/shared.c")
file(WRITE "${_shared}" [=[
#include "shared.h"
#if SHARED != EXPECT_SHARED
#error shared source inherited another target's fallback
#endif
int shared;
]=])
include("${CMAKE_CURRENT_LIST_DIR}/../../AROS.cmake")
aros_set_arch_source_options(
    "pc|arch/all-pc/probe|special|-iquote${_extra}"
    "pc|arch/all-pc/probe|special|-DEXPECT_CODEGEN=1"
    "pc|arch/all-pc/probe|special-asm|-iquote${_extra}")
if(QUOTE_TEST_CASE STREQUAL conflict)
    aros_set_arch_source_options(
        "pc|arch/all-pc/probe|special|-iquote${_extra}"
        "pc|arch/all-pc/probe|special|-iquote${_ordinary}")
endif()
aros_resolve_arch_sources(_resolved _dropped "${AROS_SOURCE_DIR}"
    ARCH_SOURCES "pc|arch/all-pc/probe|special,special-asm")
aros_mark_preprocessed_asm(${_resolved})
foreach(_lane IN ITEMS a b)
    set(_fallback "${AROS_SOURCE_DIR}/fallback-${_lane}")
    file(MAKE_DIRECTORY "${_fallback}")
    if(_lane STREQUAL a)
        set(_expected 41)
    else()
        set(_expected 42)
    endif()
    file(WRITE "${_fallback}/shared.h" "#define SHARED ${_expected}\n")
    add_library("probe-${_lane}" OBJECT ${_resolved} "${_regular}" "${_shared}")
    target_compile_definitions("probe-${_lane}" PRIVATE "EXPECT_SHARED=${_expected}")
    _aros_add_genmodule_quote_dirs("probe-${_lane}" "${_ordinary}")
    aros_apply_includes("probe-${_lane}" INCLUDES "${_angle}")
    # A late dependency path must remain in this target's deferred list.
    _aros_add_genmodule_quote_dirs("probe-${_lane}" "${_fallback}")
    set(_late "${AROS_SOURCE_DIR}/catalog-${_lane}")
    file(MAKE_DIRECTORY "${_late}")
    file(WRITE "${_late}/shared.h" "#error stale bootstrap header\n")
    aros_add_quote_options("probe-${_lane}" BEFORE "-iquote${_late}")
    if(QUOTE_TEST_CASE STREQUAL target-first)
        target_compile_options("probe-${_lane}" BEFORE PRIVATE "-iquote${_ordinary}")
    endif()
endforeach()

# A port wraps a system header and reaches the real one with #include_next,
# from a quoted and from an angled include.
set(AROS_PORTS_DIR "${CMAKE_BINARY_DIR}/Ports")
set(_port "${AROS_PORTS_DIR}/port/include")
set(_port_other "${AROS_PORTS_DIR}/port/src")
set(_system "${AROS_SOURCE_DIR}/system")
file(MAKE_DIRECTORY "${_port}" "${_port_other}" "${_system}")
file(WRITE "${_port}/wrapped.h"
    "#ifndef WRAPPER\n#define WRAPPER\n#include_next <wrapped.h>\n#endif\n")
file(WRITE "${_system}/wrapped.h" "#define REAL_HEADER 1\n")
foreach(_form IN ITEMS "\"wrapped.h\"" "<wrapped.h>")
    string(MD5 _name "${_form}")
    set(_source "${AROS_SOURCE_DIR}/port-${_name}.c")
    file(WRITE "${_source}" "#include ${_form}
#if !defined(WRAPPER) || !defined(REAL_HEADER)
#error the wrapper did not reach the system header
#endif
int port;
")
    add_library("port-${_name}" OBJECT "${_source}")
    target_compile_options("port-${_name}" PRIVATE -isystem "${_system}")
    aros_apply_includes("port-${_name}" INCLUDES "${_port}" "${_port_other}")
endforeach()

# A missed candidate must neither erase a later match nor count as a
# missing input when a concrete generic provider is selected.
aros_resolve_arch_sources(_selected _unused "${AROS_SOURCE_DIR}"
    SOURCES "${_regular}"
    ARCH_SOURCES "pc|ordinary|special,regular" "pc|arch/all-pc/probe|special")
get_property(_missing GLOBAL PROPERTY AROS_MISSING_SOURCES)
get_property(_gaps GLOBAL PROPERTY AROS_ARCH_OVERRIDE_GAPS)
if(_missing OR _gaps OR NOT "${_arch}/special.c" IN_LIST _selected)
    message(FATAL_ERROR "Wrong effective provider: ${_selected}, ${_missing}, ${_gaps}")
endif()

# KOBJ requires a real architecture-specific source even with a generic
# candidate. A completely absent input must remain in the audit as well.
aros_resolve_arch_sources(_none _unused "${AROS_SOURCE_DIR}"
    SOURCES "${_regular}" ARCH_SOURCES "pc|ordinary|regular" OUT_GAPS _strict)
aros_resolve_arch_sources(_none _unused "${AROS_SOURCE_DIR}"
    ARCH_SOURCES "pc|ordinary|unavailable")
get_property(_missing GLOBAL PROPERTY AROS_MISSING_SOURCES)
if(NOT _strict STREQUAL "regular" OR
   NOT "|${AROS_SOURCE_DIR}|regular" IN_LIST _missing OR
   NOT "|${AROS_SOURCE_DIR}|unavailable" IN_LIST _missing)
    message(FATAL_ERROR "Missing providers escaped the audit: ${_strict}, ${_missing}")
endif()

# A port recipe that names the SDK root still gets the POSIX header, although
# the root has a plain C header of the same name.
file(MAKE_DIRECTORY "${AROS_SDK_INCLUDE_DIR}/aros/posixc")
file(WRITE "${AROS_SDK_INCLUDE_DIR}/both.h" "#define BOTH 1\n")
file(WRITE "${AROS_SDK_INCLUDE_DIR}/aros/posixc/both.h" "#define BOTH 2\n")
file(WRITE "${AROS_SOURCE_DIR}/port-sdk.c" [=[
#include <both.h>
#if BOTH != 2
#error the SDK root shadows the POSIX namespace
#endif
int port_sdk;
]=])
add_library(port-sdk OBJECT "${AROS_SOURCE_DIR}/port-sdk.c")
aros_apply_includes(port-sdk INCLUDES "${_port}" "${AROS_SDK_INCLUDE_DIR}")

# Architecture objects are linked in the order of their names, whatever the
# recipe says and whatever directory they come from.
file(MAKE_DIRECTORY "${AROS_SOURCE_DIR}/arch/order-a" "${AROS_SOURCE_DIR}/arch/order-b")
foreach(_file IN ITEMS order-a/zz order-a/mm order-b/aa)
    file(WRITE "${AROS_SOURCE_DIR}/arch/${_file}.c" "int order;\n")
endforeach()
aros_resolve_arch_sources(_ordered _unused "${AROS_SOURCE_DIR}"
    ARCH_SOURCES "pc|arch/order-a|zz,mm" "pc|arch/order-b|aa")
list(REMOVE_ITEM _ordered "")
set(_names "")
foreach(_file IN LISTS _ordered)
    get_filename_component(_name "${_file}" NAME_WE)
    list(APPEND _names "${_name}")
endforeach()
if(NOT "${_names}" STREQUAL "aa;mm;zz")
    message(FATAL_ERROR "architecture sources are not sorted by name: ${_names}")
endif()

# A directory that a recipe names with -iquote only serves "..." and not <...>.
set(_quoted "${AROS_PORTS_DIR}/port/quoted")
file(MAKE_DIRECTORY "${_quoted}")
file(WRITE "${_quoted}/both.h" "#define BOTH 3\n")
foreach(_case IN ITEMS port plain)
    file(WRITE "${AROS_SOURCE_DIR}/quoted-${_case}.c" [=[
#include <both.h>
#if BOTH != 2
#error a quote-only directory took part in the angle lookup
#endif
#undef BOTH
#include "both.h"
#if BOTH != 3
#error a quote-only directory is missing from the quote lookup
#endif
int quoted;
]=])
    add_library(quoted-${_case} OBJECT "${AROS_SOURCE_DIR}/quoted-${_case}.c")
    set(AROS_QUOTE_INCLUDES "${_quoted}")
    if(_case STREQUAL port)
        aros_apply_includes(quoted-${_case} INCLUDES "${_port}" "${_quoted}")
    else()
        aros_apply_includes(quoted-${_case} INCLUDES "${_quoted}")
    endif()
    unset(AROS_QUOTE_INCLUDES)
endforeach()

# A directory that a recipe names with -idirafter supplies what the SDK does
# not have, and never its own copy of an SDK header.
set(_late "${AROS_PORTS_DIR}/port/late")
file(MAKE_DIRECTORY "${_late}" "${AROS_SOURCE_DIR}/late")
foreach(_dir IN ITEMS "${_late}" "${AROS_SOURCE_DIR}/late")
    file(WRITE "${_dir}/both.h" "#error a late directory shadows the SDK\n")
    file(WRITE "${_dir}/own.h" "#define OWN 1\n")
    string(MD5 _name "${_dir}")
    file(WRITE "${AROS_SOURCE_DIR}/late-${_name}.c" [=[
#include <both.h>
#undef BOTH
#include "both.h"
#include "own.h"
#if !defined(BOTH) || OWN != 1
#error a late directory is missing from the lookup
#endif
int late;
]=])
    add_library(late-${_name} OBJECT "${AROS_SOURCE_DIR}/late-${_name}.c")
    set(AROS_LATE_INCLUDES "${_dir}")
    aros_apply_includes(late-${_name}
        INCLUDES "${_dir}" "${AROS_SDK_INCLUDE_DIR}")
    unset(AROS_LATE_INCLUDES)
endforeach()
