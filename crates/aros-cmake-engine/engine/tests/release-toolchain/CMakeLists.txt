cmake_minimum_required(VERSION 3.22)
project(release_toolchain_fixture NONE)

if(NOT DEFINED EXPECTED_LLVM_VERSION)
    set(EXPECTED_LLVM_VERSION "11.0.0")
endif()

include("${CMAKE_CURRENT_LIST_DIR}/../../ToolchainIdentity.cmake")
aros_lock_build_tree_toolchain()

foreach(_required IN ITEMS
        AROS_CROSS_TOOLCHAIN_ROOT AROS_TARGET_PROFILE AROS_TARGET_TRIPLE
        AROS_CROSS_TOOLCHAIN_RELEASE_ID AROS_CROSS_TOOLCHAIN_TREE_SHA256
        AROS_CROSS_TOOLCHAIN_CXX_RUNTIME_LIBRARIES
        AROS_CROSS_TOOLCHAIN_BUILTINS_ARCHIVE
        CMAKE_C_COMPILER CMAKE_CXX_COMPILER CMAKE_AR CMAKE_RANLIB AROS_LLD_BIN)
    if(NOT DEFINED ${_required} OR "${${_required}}" STREQUAL "")
        message(FATAL_ERROR "release toolchain did not define ${_required}")
    endif()
endforeach()
foreach(_platform_variable IN ITEMS
        AROS_CROSS_TOOLCHAIN_ROOT AROS_TARGET_CPU AROS_TARGET_PLATFORM)
    if(NOT _platform_variable IN_LIST CMAKE_TRY_COMPILE_PLATFORM_VARIABLES)
        message(FATAL_ERROR
            "release toolchain does not propagate ${_platform_variable} into try_compile")
    endif()
endforeach()
if(NOT AROS_TARGET_PROFILE STREQUAL EXPECTED_PROFILE OR
   NOT AROS_TARGET_TRIPLE STREQUAL EXPECTED_TRIPLE)
    message(FATAL_ERROR
        "release toolchain selected ${AROS_TARGET_PROFILE}/${AROS_TARGET_TRIPLE}, "
        "expected ${EXPECTED_PROFILE}/${EXPECTED_TRIPLE}")
endif()
if(NOT CMAKE_C_COMPILER STREQUAL "${AROS_CROSS_TOOLCHAIN_ROOT}/bin/clang" OR
   NOT CMAKE_CXX_COMPILER STREQUAL "${AROS_CROSS_TOOLCHAIN_ROOT}/bin/clang++" OR
   NOT CMAKE_AR STREQUAL "${AROS_CROSS_TOOLCHAIN_ROOT}/bin/llvm-ar")
    message(FATAL_ERROR "release toolchain did not select prefix-owned tools")
endif()

set(_expected_cxx_runtime_libraries
    "${AROS_CROSS_TOOLCHAIN_ROOT}/lib/libc++.a"
    "${AROS_CROSS_TOOLCHAIN_ROOT}/lib/libc++abi.a"
    "${AROS_CROSS_TOOLCHAIN_ROOT}/lib/libunwind.a"
    "${AROS_CROSS_TOOLCHAIN_ROOT}/lib/clang/${EXPECTED_LLVM_VERSION}/lib/aros/libclang_rt.builtins-${EXPECTED_BUILTINS}.a")
if(NOT AROS_CROSS_TOOLCHAIN_CXX_RUNTIME_LIBRARIES STREQUAL
       _expected_cxx_runtime_libraries OR
   NOT AROS_CROSS_TOOLCHAIN_BUILTINS_ARCHIVE STREQUAL
       "${AROS_CROSS_TOOLCHAIN_ROOT}/lib/clang/${EXPECTED_LLVM_VERSION}/lib/aros/libclang_rt.builtins-${EXPECTED_BUILTINS}.a")
    message(FATAL_ERROR
        "release toolchain did not publish the exact prefix-owned C++ runtime")
endif()

# The code model and the red zone decide whether the loader can place a module
# and whether an interrupt may overwrite its data.
include("${CMAKE_CURRENT_LIST_DIR}/../../LlvmTargetOptions.cmake")
aros_llvm_target_flags(_expected_flags "${AROS_TARGET_CPU}")
if(_expected_flags STREQUAL "" AND NOT AROS_TARGET_CPU MATCHES "^riscv")
    message(FATAL_ERROR "no target flags for ${AROS_TARGET_CPU}")
endif()
foreach(_language IN ITEMS C CXX ASM)
    string(FIND "${CMAKE_${_language}_FLAGS_INIT}" "${_expected_flags}" _position)
    if(_position EQUAL -1 AND NOT _expected_flags STREQUAL "")
        message(FATAL_ERROR
            "${_language} is compiled without the target flags '${_expected_flags}': "
            "'${CMAKE_${_language}_FLAGS_INIT}'")
    endif()
    # Reading the toolchain file again must not repeat the flags.
    set(_first_${_language} "${CMAKE_${_language}_FLAGS_INIT}")
endforeach()
include("${CMAKE_TOOLCHAIN_FILE}")
foreach(_language IN ITEMS C CXX ASM)
    if(NOT "${CMAKE_${_language}_FLAGS_INIT}" STREQUAL "${_first_${_language}}")
        message(FATAL_ERROR
            "${_language} flags changed on the second read: '${CMAKE_${_language}_FLAGS_INIT}'")
    endif()
endforeach()
