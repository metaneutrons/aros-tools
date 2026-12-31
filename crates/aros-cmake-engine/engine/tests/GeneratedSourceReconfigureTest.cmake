cmake_minimum_required(VERSION 3.22)
# A source that the build writes is no input of the configuration, also when
# an earlier build left it behind. Otherwise a build that writes it again
# configures again and never gets past that point.
find_program(_clang NAMES clang REQUIRED)
string(RANDOM LENGTH 16 ALPHABET 0123456789abcdef _suffix)
set(_root "$ENV{TMPDIR}")
if(NOT _root)
    set(_root /tmp)
endif()
set(_root "${_root}/aros-generated-source-${_suffix}")
file(WRITE "${_root}/input.c" "int generated;\n")
file(WRITE "${_root}/ordinary.c" "int ordinary;\n")
file(REAL_PATH "${_root}" _root)
set(_build "${_root}/build")
foreach(_round IN ITEMS clean "with the generated source present")
    execute_process(COMMAND "${CMAKE_COMMAND}"
        -S "${CMAKE_CURRENT_LIST_DIR}/generated-source-reconfigure" -B "${_build}"
        -G Ninja "-DINPUT=${_root}/input.c" "-DORDINARY=${_root}/ordinary.c"
        -DCMAKE_SYSTEM_NAME=Generic
        "-DCMAKE_C_COMPILER=${_clang}" "-DCMAKE_ASM_COMPILER=${_clang}"
        RESULT_VARIABLE _result OUTPUT_VARIABLE _output ERROR_VARIABLE _output
        TIMEOUT 60)
    if(NOT _result EQUAL 0)
        message(FATAL_ERROR "${_round}: configure failed: ${_output}")
    endif()
    file(READ "${_build}/inputs" _inputs)
    if(NOT "${_root}/ordinary.c" IN_LIST _inputs)
        message(FATAL_ERROR "${_round}: an ordinary source is no configure input: ${_inputs}")
    endif()
    if("${_build}/gen/generated.c" IN_LIST _inputs)
        message(FATAL_ERROR "${_round}: a generated source is a configure input")
    endif()
    file(MAKE_DIRECTORY "${_build}/gen")
    file(COPY_FILE "${_root}/input.c" "${_build}/gen/generated.c")
endforeach()
file(REMOVE_RECURSE "${_root}")
message(STATUS "generated sources are no configure inputs")
