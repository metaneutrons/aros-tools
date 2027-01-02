# A package with its own configure script is built for the target system.
cmake_minimum_required(VERSION 3.22)

if(NOT ENGINE_DIR OR NOT TEST_BINARY_DIR)
    message(FATAL_ERROR "ENGINE_DIR and TEST_BINARY_DIR are required")
endif()

function(_build case expected_result out_log)
    set(_directory "${TEST_BINARY_DIR}/${case}")
    execute_process(COMMAND "${CMAKE_COMMAND}" -G Ninja
        -S "${CMAKE_CURRENT_LIST_DIR}/configure-package" -B "${_directory}"
        "-DAROS_TEST_ENGINE_DIR=${ENGINE_DIR}" "-DFIXTURE_CASE=${case}"
        RESULT_VARIABLE _result OUTPUT_VARIABLE _log ERROR_VARIABLE _log)
    if(NOT _result EQUAL 0)
        message(FATAL_ERROR "${case}: the fixture does not configure\n${_log}")
    endif()
    # The caller's own make settings must not reach the package.
    execute_process(COMMAND "${CMAKE_COMMAND}" -E env MAKEFLAGS=-n
        "${CMAKE_COMMAND}" --build "${_directory}" --target package
        RESULT_VARIABLE _result OUTPUT_VARIABLE _log ERROR_VARIABLE _log)
    if(expected_result EQUAL 0 AND NOT _result EQUAL 0)
        message(FATAL_ERROR "${case}: the package does not build\n${_log}")
    elseif(NOT expected_result EQUAL 0 AND _result EQUAL 0)
        message(FATAL_ERROR "${case}: the package builds, which it must not")
    endif()
    set(${out_log} "${_log}" PARENT_SCOPE)
endfunction()

function(_contains what text)
    foreach(_part IN LISTS ARGN)
        string(FIND "${text}" "${_part}" _at)
        if(_at EQUAL -1)
            message(FATAL_ERROR "${what} lacks '${_part}':\n${text}")
        endif()
    endforeach()
endfunction()

_build(good 0 _log)
set(_root "${TEST_BINARY_DIR}/good")
file(READ "${_root}/SYS/Tools/hello" _link)
# The link goes through the collector, between the startup object and the
# default libraries.
_contains("the link" "${_link}" "--undefined-symbols\nerror\n--\n-r\n"
    "/SYS/Developer/lib/startup.o\n" "/1.o\n-lextra\n--start-group\n"
    "/builtins.a\n--end-group\n-o\nhello\n")
string(FIND "${_link}" "-O2" _at)
if(NOT _at EQUAL -1)
    message(FATAL_ERROR "compiler options reach the linker:\n${_link}")
endif()
# A part for another system does not get the AROS headers. Clang has no --32.
file(READ "${_root}/SYS/Tools/boot.o" _boot)
if(NOT _boot STREQUAL "--target=i386-pc-linux-gnu\n-m32\n-c\nboot.c\n-o\nboot.o\n")
    message(FATAL_ERROR "the foreign compile was changed:\n${_boot}")
endif()
file(READ "${_root}/SYS/Tools/boot.img" _boot)
if(NOT _boot MATCHES "^--ld-path=[^\n]*/ld.lld\n--target=i386-pc-linux-gnu\n-m32\nboot.o\n")
    message(FATAL_ERROR "the foreign link does not name the ELF linker:\n${_boot}")
endif()
file(READ "${_root}/SYS/Tools/progdir" _progdir)
if(NOT _progdir STREQUAL "/GNU/\n")
    message(FATAL_ERROR "the installation got PROGDIR=${_progdir}")
endif()

# Origins.cmake records this list, because only the installation knows its files.
file(STRINGS "${_root}/CMakeFiles/aros-configure-package/package/installed.txt" _installed)
file(GLOB _expected "${_root}/SYS/Tools/*")
list(SORT _expected)
file(READ "${_root}/aros-origins.jsonl" _record)
if(NOT _installed STREQUAL _expected OR NOT _record MATCHES "\"kind\":\"installed\",\"target\":\"package\"")
    message(FATAL_ERROR "the installed files are not recorded:\n${_installed}\n${_record}")
endif()

# The collector of a GNU toolchain knows its linker, and only a final link
# reports a missing function.
_build(gnu 0 _log)
file(READ "${TEST_BINARY_DIR}/gnu/SYS/Tools/hello" _link)
if(NOT _link MATCHES "^-L[^\n]*/SYS/Developer/lib\n" OR _link MATCHES "--ld|\n-r\n|--undefined")
    message(FATAL_ERROR "the GNU link uses the wrong switches:\n${_link}")
endif()

# A 32-bit compile does without the code model of the 64-bit target.
file(READ "${TEST_BINARY_DIR}/gnu/SYS/Tools/list32" _list32)
file(READ "${TEST_BINARY_DIR}/gnu/SYS/Tools/list64" _list64)
if(_list32 MATCHES "-mcmodel" OR NOT _list64 MATCHES "\n-mcmodel=large\n")
    message(FATAL_ERROR "wrong code model:\n${_list32}\n${_list64}")
endif()
file(READ "${TEST_BINARY_DIR}/gnu/SYS/Tools/boot.o" _boot)
if(NOT _boot MATCHES "\n-Wa,--32\n")
    message(FATAL_ERROR "the GNU compiler lost its assembler option:\n${_boot}")
endif()

_build(outside 1 _log)
_contains("the diagnosis" "${_log}" "outside the build tree")
if(EXISTS "/opt/elsewhere/hello")
    message(FATAL_ERROR "the package was installed outside the build tree")
endif()

_build(broken 1 _log)
_contains("the diagnosis" "${_log}" "configure failed" "a needed tool is missing")
