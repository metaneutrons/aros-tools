# Freeze the release timestamp at configure time. Ninja may run later with a
# different environment. Keep existing compiler launchers in the command chain.
include_guard(GLOBAL)
set(AROS_SOURCE_DATE_EPOCH "$ENV{SOURCE_DATE_EPOCH}" CACHE STRING
    "Optional reproducible build timestamp in Unix seconds (UTC)")
if("${AROS_SOURCE_DATE_EPOCH}" STREQUAL "")
    string(TIMESTAMP AROS_BUILD_DATE_DMY "%d.%m.%Y")
    string(TIMESTAMP AROS_BUILD_DATE_ISO "%Y-%m-%d")
    return()
endif()
if(NOT AROS_SOURCE_DATE_EPOCH MATCHES "^(0|[1-9][0-9]*)$" OR
   AROS_SOURCE_DATE_EPOCH GREATER 253402300799)
    message(FATAL_ERROR "Invalid AROS_SOURCE_DATE_EPOCH: expected Unix seconds through year 9999")
endif()
set(_previous_epoch "$ENV{SOURCE_DATE_EPOCH}")
set(ENV{SOURCE_DATE_EPOCH} "${AROS_SOURCE_DATE_EPOCH}")
string(TIMESTAMP AROS_BUILD_DATE_DMY "%d.%m.%Y" UTC)
string(TIMESTAMP AROS_BUILD_DATE_ISO "%Y-%m-%d" UTC)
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
