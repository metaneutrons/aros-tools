cmake_minimum_required(VERSION 3.22)

# Writes an object file as a C byte array, at build time.
#
# The reference recipe is
#
#   ( echo "<prefix line>"; ...; od -An -v -tx1 $< | sed -e 's/ *\([0-9a-f][0-9a-f]\)/0x\1,/g';
#     echo "<suffix line>"; ... ) > $@
#
# `od` prints sixteen bytes per line and the `sed` expression turns each byte
# into `0xNN,`, so every line of the array is up to sixteen of those with no
# separator. This reproduces that text byte for byte.
#
# -DINPUT=<object> -DPREFIX_FILE=<file> -DSUFFIX_FILE=<file> -DOUTPUT=<file>
#
# The prefix and suffix files hold the literal echo lines, each ending in a
# newline; they are written at configure time so no line has to survive a
# command line.

foreach(_required INPUT PREFIX_FILE SUFFIX_FILE OUTPUT)
    if(NOT DEFINED ${_required} OR "${${_required}}" STREQUAL "")
        message(FATAL_ERROR "WriteObjectArray: ${_required} is required")
    endif()
endforeach()

file(READ "${PREFIX_FILE}" _prefix)
file(READ "${SUFFIX_FILE}" _suffix)
file(READ "${INPUT}" _hex HEX)

string(LENGTH "${_hex}" _length)
set(_body "")
set(_offset 0)
# 32 hex digits are sixteen bytes, one `od` line.
while(_offset LESS _length)
    math(EXPR _remaining "${_length} - ${_offset}")
    if(_remaining GREATER 32)
        set(_remaining 32)
    endif()
    string(SUBSTRING "${_hex}" ${_offset} ${_remaining} _line)
    string(REGEX REPLACE "([0-9a-f][0-9a-f])" "0x\\1," _line "${_line}")
    string(APPEND _body "${_line}\n")
    math(EXPR _offset "${_offset} + 32")
endwhile()

set(_text "${_prefix}${_body}${_suffix}")
if(EXISTS "${OUTPUT}")
    file(READ "${OUTPUT}" _current)
    if(_current STREQUAL _text)
        return()
    endif()
endif()
file(WRITE "${OUTPUT}" "${_text}")
