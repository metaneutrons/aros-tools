cmake_minimum_required(VERSION 3.22)
include("${CMAKE_CURRENT_LIST_DIR}/EngineTestTree.cmake")

find_program(MESA_CXX_COMPAT_COMPILER NAMES clang++ REQUIRED)

if(DEFINED MESA_CXX_COMPAT_SDK OR DEFINED MESA_CXX_COMPAT_HEADERS)
    if(NOT IS_DIRECTORY "${MESA_CXX_COMPAT_SDK}" OR NOT EXISTS "${MESA_CXX_COMPAT_HEADERS}/new")
        message(FATAL_ERROR "Cross compilation requires both the target SDK and C++ headers")
    endif()
    set(_target_flags --target=x86_64-unknown-aros "--sysroot=${MESA_CXX_COMPAT_SDK}"
        -nostdinc++ "-I${MESA_CXX_COMPAT_HEADERS}")
endif()
file(STRINGS "${AROS_TEST_TREE}/workbench/libs/mesa/mesa.cfg" _dialect
    REGEX "^USER_CXXFLAGS.*CXXFLAGS_CXX17")
if(NOT _dialect)
    message(FATAL_ERROR "The source Mesa C++ language contract changed")
endif()
if(DEFINED ENV{TMPDIR} AND IS_DIRECTORY "$ENV{TMPDIR}")
    set(_test_parent "$ENV{TMPDIR}")
else()
    set(_test_parent "/tmp")
endif()
file(REAL_PATH "${_test_parent}" _test_parent)
string(RANDOM LENGTH 24 ALPHABET 0123456789abcdef _test_nonce)
set(_test_root "${_test_parent}/aros-mesa-cxx-compat-${_test_nonce}")
if(EXISTS "${_test_root}")
    message(FATAL_ERROR "Mesa C++ compatibility test root already exists")
endif()
file(MAKE_DIRECTORY "${_test_root}")
set(_test_source "${_test_root}/placement-new.cpp")
file(WRITE "${_test_source}" [=[
#include <new>
#include <type_traits>
static_assert(std::is_same_v<decltype(nullptr), decltype(nullptr)>, "C++17 type traits required");
struct value { explicit value(int input) : number(input) {} int number; };
alignas(value) unsigned char storage[sizeof(value)];
int exercise_placement_new()
{
    value *placed = new (storage) value(42);
    int result = std::launder(placed)->number;
    placed->~value();
    return result;
}
]=])

execute_process(
    COMMAND "${MESA_CXX_COMPAT_COMPILER}" ${_target_flags}
            -std=gnu++17 -ffreestanding -fsyntax-only
            "${_test_source}"
    RESULT_VARIABLE _positive_result
    ERROR_VARIABLE _positive_error)

execute_process(
    COMMAND "${MESA_CXX_COMPAT_COMPILER}" ${_target_flags}
            -std=gnu++11 -ffreestanding -fsyntax-only
            "${_test_source}"
    RESULT_VARIABLE _negative_result
    ERROR_VARIABLE _negative_error)
file(REMOVE_RECURSE "${_test_root}")
if(NOT _positive_result EQUAL 0)
    message(FATAL_ERROR
        "Mesa placement-new positive compile failed: ${_positive_error}")
endif()
if(_negative_result EQUAL 0)
    message(FATAL_ERROR
        "Mesa placement-new probe accepted the unaudited C++11 dialect")
endif()
if(NOT _negative_error MATCHES "no member named 'launder'")
    message(FATAL_ERROR
        "Mesa placement-new negative compile failed for the wrong reason: ${_negative_error}")
endif()

message(STATUS "Mesa C++17 placement-new compatibility test passed")
