# Loads one file that a recipe downloads itself, without a declared checksum.
#
# cmake -DURL=<https url> -DOUTPUT=<file> -DOFFLINE=<bool>
#       -DREQUIRE_CHECKSUMS=<bool> -P DownloadFile.cmake
cmake_minimum_required(VERSION 3.22)

# As in the recipe, a file that is already there is used.
if(EXISTS "${OUTPUT}")
    file(TOUCH_NOCREATE "${OUTPUT}")
    return()
endif()
if(OFFLINE)
    message(FATAL_ERROR
        "offline build: put ${URL} at ${OUTPUT}")
endif()
if(REQUIRE_CHECKSUMS)
    message(FATAL_ERROR
        "the recipe declares no checksum for ${URL}; put the file at ${OUTPUT}")
endif()
get_filename_component(_directory "${OUTPUT}" DIRECTORY)
file(MAKE_DIRECTORY "${_directory}")
set(_partial "${OUTPUT}.part")
file(DOWNLOAD "${URL}" "${_partial}" TLS_VERIFY ON INACTIVITY_TIMEOUT 60
    STATUS _status)
list(GET _status 0 _code)
if(_code EQUAL 0)
    file(SIZE "${_partial}" _size)
    if(_size EQUAL 0)
        set(_code 1)
        set(_status "1;empty file")
    endif()
endif()
if(NOT _code EQUAL 0)
    file(REMOVE "${_partial}")
    list(GET _status 1 _reason)
    message(FATAL_ERROR "cannot download ${URL}: ${_reason}")
endif()
file(RENAME "${_partial}" "${OUTPUT}")
