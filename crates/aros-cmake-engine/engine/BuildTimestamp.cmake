# Freeze the release timestamp at configure time. Ninja may run later with a
# different environment. Keep existing compiler launchers in the command chain.
include_guard(GLOBAL)
set(AROS_SOURCE_DATE_EPOCH "$ENV{SOURCE_DATE_EPOCH}" CACHE STRING
    "Optional reproducible build timestamp in Unix seconds (UTC)")
function(_aros_build_dates)
    string(TIMESTAMP dmy "%d.%m.%Y" ${ARGN})
    string(TIMESTAMP iso "%Y-%m-%d" ${ARGN})
    string(REGEX REPLACE "^0?([0-9]+)[.]0?([0-9]+)[.]([0-9]+)$" "\\1.\\2.\\3" short "${dmy}")
    set(AROS_BUILD_DATE_DMY "${dmy}" PARENT_SCOPE)
    set(AROS_BUILD_DATE_DMY_SHORT "${short}" PARENT_SCOPE)
    set(AROS_BUILD_DATE_ISO "${iso}" PARENT_SCOPE)
endfunction()
if("${AROS_SOURCE_DATE_EPOCH}" STREQUAL "")
    _aros_build_dates()
    return()
endif()
if(NOT AROS_SOURCE_DATE_EPOCH MATCHES "^(0|[1-9][0-9]*)$" OR
   AROS_SOURCE_DATE_EPOCH GREATER 253402300799)
    message(FATAL_ERROR "Invalid AROS_SOURCE_DATE_EPOCH: expected Unix seconds through year 9999")
endif()
set(_previous_epoch "$ENV{SOURCE_DATE_EPOCH}")
set(ENV{SOURCE_DATE_EPOCH} "${AROS_SOURCE_DATE_EPOCH}")
_aros_build_dates(UTC)
if(_previous_epoch STREQUAL "")
    unset(ENV{SOURCE_DATE_EPOCH})
else()
    set(ENV{SOURCE_DATE_EPOCH} "${_previous_epoch}")
endif()
set(_clock_launcher "${CMAKE_COMMAND}" -E env "SOURCE_DATE_EPOCH=${AROS_SOURCE_DATE_EPOCH}")
set_property(GLOBAL PROPERTY AROS_CLOCK_LAUNCHER "${_clock_launcher}")
foreach(_language IN ITEMS C CXX)
    list(PREPEND CMAKE_${_language}_COMPILER_LAUNCHER ${_clock_launcher})
endforeach()

# genmodule reads the wall clock directly, even when SOURCE_DATE_EPOCH is set.
set(AROS_GENMODULE_CLOCK_HEADER "${CMAKE_CURRENT_LIST_DIR}/BuildTimestamp.h")
set(AROS_GENMODULE_CLOCK_FLAGS "-DAROS_SOURCE_DATE_EPOCH=${AROS_SOURCE_DATE_EPOCH}LL"
    -include "${AROS_GENMODULE_CLOCK_HEADER}")
