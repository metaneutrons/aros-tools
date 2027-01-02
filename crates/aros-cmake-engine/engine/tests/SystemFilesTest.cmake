cmake_minimum_required(VERSION 3.22)

# Builds a project with aros_copy_system_files: local, fetched and linked
# sources, a file two metatargets share, a target name that is taken, programs
# that generate files, and the refusals.
set(_module "${CMAKE_CURRENT_LIST_DIR}/../SystemFiles.cmake")
find_program(_ninja NAMES ninja REQUIRED)
string(RANDOM LENGTH 16 ALPHABET 0123456789abcdef _suffix)
if(DEFINED TEST_BINARY_DIR)
    set(_root "${TEST_BINARY_DIR}/system files ${_suffix}")
elseif(DEFINED ENV{TMPDIR})
    set(_root "$ENV{TMPDIR}/system files ${_suffix}")
else()
    set(_root "/tmp/system files ${_suffix}")
endif()

function(_configure case body expected_error)
    set(_dir "${_root}/${case}")
    file(MAKE_DIRECTORY "${_dir}/src")
    file(WRITE "${_dir}/src/Open Sans.font" "font")
    file(WRITE "${_dir}/src/other" "other")
    file(WRITE "${_dir}/src/texts/a" "a")
    # Counts its first argument and the files below it. The second argument
    # names the result, relative to the working directory.
    file(WRITE "${_dir}/src/count.cmake" [=[
file(GLOB _files "${CMAKE_ARGV3}" "${CMAKE_ARGV3}/*")
list(LENGTH _files _count)
file(WRITE "${CMAKE_ARGV4}" "${_count}")
]=])
    file(WRITE "${_dir}/src/CMakeLists.txt"
        "cmake_minimum_required(VERSION 3.22)\nproject(fixture NONE)\n"
        "set(AROS_BUILD_DIR \"\${CMAKE_BINARY_DIR}\")\n"
        "set(AROS_PORTS_DIR \"\${CMAKE_BINARY_DIR}/Ports\")\n"
        "set(AROS_PORTS_SOURCE_DIR \"\${CMAKE_BINARY_DIR}/PortsSources\")\n"
        "set(S \"\${CMAKE_SOURCE_DIR}\")\nset(O \"\${CMAKE_BINARY_DIR}/SYS\")\n"
        "include(\"${_module}\")\n${body}")
    execute_process(
        COMMAND "${CMAKE_COMMAND}" -S "${_dir}/src" -B "${_dir}/build" -G Ninja
            "-DCMAKE_MAKE_PROGRAM=${_ninja}"
        RESULT_VARIABLE _result OUTPUT_VARIABLE _out ERROR_VARIABLE _err)
    string(REGEX REPLACE "[ \n]+" " " _err "${_err}")
    if(expected_error STREQUAL "")
        if(NOT _result EQUAL 0)
            message(FATAL_ERROR "${case}: configure failed\n${_out}\n${_err}")
        endif()
    elseif(_result EQUAL 0)
        message(FATAL_ERROR "${case}: configure must fail")
    else()
        string(FIND "${_err}" "${expected_error}" _at)
        if(_at EQUAL -1)
            message(FATAL_ERROR "${case}: unexpected error\n${_err}")
        endif()
    endif()
endfunction()

function(_build target)
    execute_process(
        COMMAND "${CMAKE_COMMAND}" --build "${_root}/good/build" --target "${target}"
        RESULT_VARIABLE _result OUTPUT_VARIABLE _out ERROR_VARIABLE _err)
    if(NOT _result EQUAL 0)
        message(FATAL_ERROR "build of ${target} failed\n${_out}\n${_err}")
    endif()
    set(_output "${_out}" PARENT_SCOPE)
endfunction()

function(_expect file content)
    if(NOT EXISTS "${_root}/good/build/SYS/${file}")
        message(FATAL_ERROR "${file} was not copied")
    endif()
    file(READ "${_root}/good/build/SYS/${file}" _actual)
    if(NOT _actual STREQUAL content)
        message(FATAL_ERROR "${file} holds `${_actual}` instead of `${content}`")
    endif()
endfunction()

_configure(python [=[
aros_generate_system_files(OWNER texts OUTPUT "${O}/version"
    COMMANDS "@${S}" ":${Python3_EXECUTABLE}" ":--version")
]=] "")

_configure(good [=[
add_custom_command(OUTPUT "${CMAKE_BINARY_DIR}/fetch.stamp"
    COMMAND "${CMAKE_COMMAND}" -E make_directory "${AROS_PORTS_DIR}"
    COMMAND "${CMAKE_COMMAND}" -E copy "${S}/other" "${AROS_PORTS_DIR}/LICENSE"
    COMMAND "${CMAKE_COMMAND}" -E touch "${CMAKE_BINARY_DIR}/fetch.stamp" VERBATIM)
add_custom_target(port-fetch DEPENDS "${CMAKE_BINARY_DIR}/fetch.stamp")
set_target_properties(port-fetch PROPERTIES
    AROS_FETCH_COMPLETION_STAMP "${CMAKE_BINARY_DIR}/fetch.stamp")
add_custom_command(OUTPUT "${O}/L/handler"
    COMMAND "${CMAKE_COMMAND}" -E make_directory "${O}/L"
    COMMAND "${CMAKE_COMMAND}" -E copy "${S}/other" "${O}/L/handler" VERBATIM)
add_custom_target(handler DEPENDS "${O}/L/handler")
aros_copy_system_files(NAME fonts DIRECTORIES "${O}/Fonts/Empty"
    COPIES "${S}/Open Sans.font" "${O}/Fonts/Open Sans.font")
aros_copy_system_files(NAME fonts-quick
    COPIES "${S}/Open Sans.font" "${O}/Fonts/Open Sans.font")
aros_copy_system_files(NAME licence PRODUCERS port-fetch
    COPIES "${AROS_PORTS_DIR}/LICENSE" "${O}/LICENSE.txt")
aros_copy_system_files(NAME handler PRODUCERS handler
    COPIES "${O}/L/handler" "${O}/L/Alias")
aros_copy_system_files(NAME setup DIRECTORIES "${O}/Storage")
aros_generate_system_files(OWNER types OUTPUT "${O}/Types/one"
    INPUTS "${S}/other" "${S}/count.cmake"
    COMMANDS "@${O}/Types" ":${CMAKE_COMMAND}" ":-P" ":${S}/count.cmake" ":${S}/other" ":one")
aros_generate_system_files(OWNER types-quick OUTPUT "${O}/Types/one"
    INPUTS "${S}/other" "${S}/count.cmake"
    COMMANDS "@${O}/Types" ":${CMAKE_COMMAND}" ":-P" ":${S}/count.cmake" ":${S}/other" ":one")
aros_copy_system_files(NAME types)
aros_copy_system_files(NAME types-quick)
aros_generate_system_files(OWNER guide DIRECTORIES "${O}/Help/English"
    CREATE "${O}/Help/Empty"
    INPUTS "${S}/texts" "${S}/count.cmake"
    COMMANDS "@${S}" ":${CMAKE_COMMAND}" ":-P" ":${S}/count.cmake" ":${S}/texts" ":${O}/Help/English/count")
aros_copy_system_files(NAME guide)
aros_generate_system_files(OWNER broken OUTPUT "${O}/Types/two"
    COMMANDS "@${O}" ":${CMAKE_COMMAND}" ":-E" ":true")
aros_copy_system_files(NAME broken)
foreach(_owner IN ITEMS note note-quick)
    aros_write_system_file(OWNER ${_owner} OUTPUT "${O}/Env/note"
        TEXT "a \"b\"; c  = \${d}

[e
")
    aros_copy_system_files(NAME ${_owner})
endforeach()
]=] "")
foreach(_target IN ITEMS fonts fonts-quick licence handler setup types types-quick guide note note-quick)
    _build(${_target})
endforeach()
_expect("Fonts/Open Sans.font" "font")
_expect("LICENSE.txt" "other")
_expect("L/Alias" "other")
foreach(_directory IN ITEMS Fonts/Empty Storage Help/Empty)
    if(NOT IS_DIRECTORY "${_root}/good/build/SYS/${_directory}")
        message(FATAL_ERROR "${_directory} was not created")
    endif()
endforeach()

_expect("Types/one" "1")
_expect("Env/note" "a \"b\"; c  = \${d}

[e
")
_expect("Help/English/count" "2")

# A program that does not make its file is an error.
execute_process(
    COMMAND "${CMAKE_COMMAND}" --build "${_root}/good/build" --target broken
    RESULT_VARIABLE _result OUTPUT_VARIABLE _out ERROR_VARIABLE _err)
if(_result EQUAL 0 OR NOT "${_out}${_err}" MATCHES "did not make")
    message(FATAL_ERROR "a missing output went unnoticed\n${_out}\n${_err}")
endif()

# A new file in a source directory runs its generator again.
file(WRITE "${_root}/good/src/texts/b" "b")
_build(guide)
_expect("Help/English/count" "3")

# A text missing from the image comes back.
file(REMOVE "${_root}/good/build/SYS/Env/note")
_build(note)
if(NOT EXISTS "${_root}/good/build/SYS/Env/note")
    message(FATAL_ERROR "the text was not written again")
endif()

# Nothing to do without a change, and a changed source is copied again.
_build(fonts-quick)
if(NOT _output MATCHES "no work to do")
    message(FATAL_ERROR "an unchanged file was copied again\n${_output}")
endif()
execute_process(COMMAND "${CMAKE_COMMAND}" -E sleep 1)
file(WRITE "${_root}/good/src/Open Sans.font" "changed")
_build(fonts-quick)
_expect("Fonts/Open Sans.font" "changed")

_configure(outside [=[
aros_copy_system_files(NAME x COPIES "${S}/other" "${O}/../escape")
]=] "outside the system image")
_configure(directory [=[
aros_copy_system_files(NAME x DIRECTORIES "${CMAKE_BINARY_DIR}/gen")
]=] "outside the system image")
_configure(headers [=[
aros_copy_system_files(NAME x COPIES "${S}/other" "${CMAKE_BINARY_DIR}/GENINCDIR/other.h")
]=] "")
_configure(generated [=[
aros_generate_system_files(OWNER x OUTPUT "${CMAKE_BINARY_DIR}/gen/x"
    COMMANDS "@${O}" ":${CMAKE_COMMAND}")
]=] "outside the system image")
_configure(recipes [=[
aros_generate_system_files(OWNER x OUTPUT "${O}/x" COMMANDS "@${O}" ":a")
aros_generate_system_files(OWNER y OUTPUT "${O}/x" COMMANDS "@${O}" ":b")
]=] "already has another recipe")
_configure(text [=[
aros_write_system_file(OWNER x OUTPUT "${O}/x" TEXT "a")
aros_write_system_file(OWNER y OUTPUT "${O}/x" TEXT "b")
]=] "already has another recipe")
_configure(word [=[
aros_generate_system_files(OWNER x OUTPUT "${O}/x" COMMANDS "@${O}" ":")
]=] "has an empty word")
_configure(conflict [=[
aros_copy_system_files(NAME x COPIES "${S}/other" "${O}/file")
aros_copy_system_files(NAME y COPIES "${S}/Open Sans.font" "${O}/file")
]=] "is copied from")
_configure(odd [=[
aros_copy_system_files(NAME x COPIES "${S}/other")
]=] "pairs of source and destination")
_configure(producer [=[
aros_copy_system_files(NAME x PRODUCERS absent COPIES "${S}/other" "${O}/file")
]=] "producer target is missing")

file(REMOVE_RECURSE "${_root}")
message(STATUS "System file copy probes passed")
