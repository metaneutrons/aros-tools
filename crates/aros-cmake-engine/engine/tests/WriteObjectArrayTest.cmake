cmake_minimum_required(VERSION 3.22)

# WriteObjectArray.cmake must write exactly what the reference recipe writes:
#   ( echo ...; od -An -v -tx1 $< | sed -e 's/ *\([0-9a-f][0-9a-f]\)/0x\1,/g'; echo ... ) > $@

if(DEFINED ENV{TMPDIR} AND NOT "$ENV{TMPDIR}" STREQUAL "")
    set(_temp_root "$ENV{TMPDIR}")
else()
    set(_temp_root "/tmp")
endif()
string(RANDOM LENGTH 16 ALPHABET 0123456789abcdef _suffix)
set(_fixture "${_temp_root}/aros-object-array-${_suffix}")
set(_writer "${CMAKE_CURRENT_LIST_DIR}/../WriteObjectArray.cmake")
file(MAKE_DIRECTORY "${_fixture}")
file(WRITE "${_fixture}/prefix" "/* bytes */\nconst UBYTE blob[] = {\n")
file(WRITE "${_fixture}/suffix" "};\nconst ULONG blob_size = sizeof(blob);\n")

function(write_array input output)
    execute_process(
        COMMAND "${CMAKE_COMMAND}"
            "-DINPUT=${input}"
            "-DPREFIX_FILE=${_fixture}/prefix"
            "-DSUFFIX_FILE=${_fixture}/suffix"
            "-DOUTPUT=${output}"
            -P "${_writer}"
        RESULT_VARIABLE _result
        ERROR_VARIABLE _stderr)
    if(NOT _result EQUAL 0)
        message(FATAL_ERROR "WriteObjectArray failed (${_result}): ${_stderr}")
    endif()
endfunction()

# Seventeen bytes: one full od line and one with a single byte.
file(WRITE "${_fixture}/seventeen" "ABCDEFGHIJKLMNOPQ")
write_array("${_fixture}/seventeen" "${_fixture}/seventeen.c")
file(READ "${_fixture}/seventeen.c" _actual)
set(_expected "/* bytes */\nconst UBYTE blob[] = {\n")
string(APPEND _expected
    "0x41,0x42,0x43,0x44,0x45,0x46,0x47,0x48,0x49,0x4a,0x4b,0x4c,0x4d,0x4e,0x4f,0x50,\n"
    "0x51,\n"
    "};\nconst ULONG blob_size = sizeof(blob);\n")
if(NOT _actual STREQUAL _expected)
    message(FATAL_ERROR "array text mismatch:\nexpected=${_expected}\nactual=${_actual}")
endif()

# An empty object gives no array lines, as od prints nothing.
file(WRITE "${_fixture}/empty" "")
write_array("${_fixture}/empty" "${_fixture}/empty.c")
file(READ "${_fixture}/empty.c" _actual)
file(READ "${_fixture}/prefix" _prefix)
file(READ "${_fixture}/suffix" _suffix)
if(NOT _actual STREQUAL "${_prefix}${_suffix}")
    message(FATAL_ERROR "empty array text mismatch: ${_actual}")
endif()

# An unchanged result is not rewritten, so the compile does not rerun.
file(TIMESTAMP "${_fixture}/seventeen.c" _before "%s")
execute_process(COMMAND "${CMAKE_COMMAND}" -E sleep 1.1)
write_array("${_fixture}/seventeen" "${_fixture}/seventeen.c")
file(TIMESTAMP "${_fixture}/seventeen.c" _after "%s")
if(NOT _before STREQUAL _after)
    message(FATAL_ERROR "unchanged array was rewritten")
endif()

# Where the reference tools exist, compare with them on arbitrary bytes.
find_program(_od od)
find_program(_sed sed)
find_program(_sh sh)
if(_od AND _sed AND _sh)
    write_array("${_writer}" "${_fixture}/writer.c")
    execute_process(
        COMMAND "${_sh}" -c
            "cat \"$1\"; od -An -v -tx1 \"$2\" | sed -e 's/ *\\([0-9a-f][0-9a-f]\\)/0x\\1,/g'; cat \"$3\""
            sh "${_fixture}/prefix" "${_writer}" "${_fixture}/suffix"
        OUTPUT_FILE "${_fixture}/writer.reference.c"
        RESULT_VARIABLE _result)
    if(NOT _result EQUAL 0)
        message(FATAL_ERROR "reference od | sed failed (${_result})")
    endif()
    file(READ "${_fixture}/writer.c" _actual)
    file(READ "${_fixture}/writer.reference.c" _reference)
    # BSD od pads its last line with blanks and ends with an empty line; GNU
    # od, the reference host's, does neither. Neither difference reaches C.
    string(REGEX REPLACE " +\n" "\n" _reference "${_reference}")
    string(REGEX REPLACE "\n\n+" "\n" _reference "${_reference}")
    if(NOT _actual STREQUAL _reference)
        message(FATAL_ERROR "array text differs from od | sed")
    endif()
endif()

file(REMOVE_RECURSE "${_fixture}")
