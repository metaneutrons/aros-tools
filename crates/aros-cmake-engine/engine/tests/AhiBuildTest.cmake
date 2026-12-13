cmake_minimum_required(VERSION 3.22)
include("${CMAKE_CURRENT_LIST_DIR}/EngineTestTree.cmake")

set(_repo "${AROS_TEST_TREE}")
include("${AROS_TEST_ENGINE_DIR}/Executable.cmake")
set(_fixture "${CMAKE_CURRENT_LIST_DIR}/ahi-build")
set(_perl "/usr/bin/perl")
if(NOT EXISTS "${_perl}")
    message(FATAL_ERROR "AHI runner test requires /usr/bin/perl")
endif()
if(DEFINED ENV{AROS_AHI_RUNNER_BIN} AND
   NOT "$ENV{AROS_AHI_RUNNER_BIN}" STREQUAL "")
    set(_ahi_runner "$ENV{AROS_AHI_RUNNER_BIN}")
else()
    set(_ahi_runner "${AROS_TEST_TOOLS_DIR}/aros-ahi-runner")
    if(NOT EXISTS "${_ahi_runner}")
        find_program(_ahi_runner NAMES aros-ahi-runner)
    endif()
endif()
aros_path_is_executable("${_ahi_runner}" _ahi_runner_executable)
if(NOT _ahi_runner_executable)
    message(FATAL_ERROR "AHI runner test requires executable ${_ahi_runner}")
endif()
string(RANDOM LENGTH 10 ALPHABET 0123456789abcdef _suffix)
set(_root "/tmp/aros-ahi-build-${_suffix}")
file(REMOVE_RECURSE "${_root}")
file(MAKE_DIRECTORY "${_root}")
set(_repo "${_root}/source")
aros_test_copy_source("${_repo}" "workbench/devs/AHI" "tools/sfdc")

function(_ahi_configure mode case expect_success expected)
    set(_build "${_root}/${mode}-${case}")
    set(_selected_engine "${AROS_TEST_ENGINE_DIR}")
    if(case MATCHES "^engine-(missing|symlink|symlink-parent)-manifest$")
        set(_defect "${CMAKE_MATCH_1}")
        set(_selected_engine "${_root}/${case}-engine")
        aros_test_copy_engine_defect("${_selected_engine}"
            "manifests/ahi-${mode}.install" "${_defect}")
    endif()
    if(case STREQUAL "whitespace-build")
        set(_build "${_root}/${mode} build")
    endif()
    execute_process(
        COMMAND "${CMAKE_COMMAND}" -S "${_fixture}" -B "${_build}"
        # Only the engine location. This fixture deliberately runs on mock
        # tools -- a mock compiler, archiver and make -- so handing it the real
        # executable paths would have it build for real, which is what it exists
        # to avoid.
        "-DAROS_TEST_ENGINE_DIR=${_selected_engine}" -G Ninja
            "-DAROS_REPO_ROOT=${_repo}" "-DHOST_PERL=${_perl}"
            "-DAROS_AHI_RUNNER_BIN=${_ahi_runner}"
            "-DAHI_FIXTURE_MODE=${mode}" "-DAHI_FIXTURE_CASE=${case}"
        TIMEOUT ${AROS_TEST_CHILD_TIMEOUT}
        RESULT_VARIABLE _result OUTPUT_VARIABLE _stdout ERROR_VARIABLE _stderr)
    set(_log "${_stdout}${_stderr}")
    if(expect_success AND NOT _result EQUAL 0)
        message(FATAL_ERROR "AHI ${mode} fixture configure failed\n${_log}")
    elseif(NOT expect_success AND _result EQUAL 0)
        message(FATAL_ERROR "AHI ${mode}/${case} unexpectedly configured")
    endif()
    if(NOT "${expected}" STREQUAL "")
        string(FIND "${_log}" "${expected}" _at)
        if(_at LESS 0)
            message(FATAL_ERROR "AHI ${mode}/${case} missed '${expected}'\n${_log}")
        endif()
    endif()
    set(AHI_BUILD "${_build}" PARENT_SCOPE)
endfunction()

file(SHA256 "${_repo}/workbench/devs/AHI/configure" _configure_before)
file(TIMESTAMP "${_repo}/workbench/devs/AHI/configure" _configure_time_before UTC)
file(SHA256 "${AROS_TEST_ENGINE_DIR}/manifests/ahi-build.inputs" _manifest_before)
foreach(_mode IN ITEMS x86_64 arm aarch64)
    _ahi_configure("${_mode}" "" TRUE "")
    set(_build "${AHI_BUILD}")
    set(_contract "${_build}/.aros-workbench-devs-AHI-subsystem-ahi-contract.cmake")
    if(NOT EXISTS "${_contract}")
        message(FATAL_ERROR "AHI ${_mode} fixture did not generate its runner contract")
    endif()
    file(READ "${_contract}" _contract_content)
    if(NOT _contract_content MATCHES "set\\(AHI_COLLECT ")
        message(FATAL_ERROR "AHI ${_mode} contract omitted the collector")
    endif()
    file(READ "${_build}/gen/configure/workbench/devs/AHI/${_mode}/ahi-cc"
        _wrapper_content)
    if(NOT _wrapper_content MATCHES
            "\\\"\\$collector\\\" --ld \\\"\\$linker\\\" -- \\\"\\$@\\\"")
        message(FATAL_ERROR "AHI ${_mode} wrapper bypasses the collector")
    endif()
    string(REGEX MATCHALL "-mfloat-abi=hard" _hard_float_flags "${_contract_content}")
    list(LENGTH _hard_float_flags _hard_float_count)
    if(_mode STREQUAL "arm")
        if(NOT _hard_float_count EQUAL 4)
            message(FATAL_ERROR
                "AHI arm contract must carry hard-float in C/CPP/AS/LD flags")
        endif()
    elseif(NOT _hard_float_count EQUAL 0)
        message(FATAL_ERROR "AHI ${_mode} contract unexpectedly carries ARM hard-float")
    endif()
    set(_target workbench-devs-AHI-subsystem)
    set(_hostile "/tmp/aros-ahi-inherited-path-must-not-be-used")
    set(_closed_environment
        "CPATH=${_hostile}" "C_INCLUDE_PATH=${_hostile}"
        "CPLUS_INCLUDE_PATH=${_hostile}" "LIBRARY_PATH=${_hostile}"
        "SDKROOT=${_hostile}" "PKG_CONFIG_PATH=${_hostile}"
        "PKG_CONFIG_LIBDIR=${_hostile}" "PKG_CONFIG_SYSROOT_DIR=${_hostile}"
        "CDPATH=${_hostile}" "ENV=${_hostile}" "BASH_ENV=${_hostile}"
        "CPP=/usr/bin/false"
        "AHI_BUILDHANDLER=no" "CPU=host-injected"
        "ASCPPFLAGS=-DHOST_INJECTED" "ARFLAGS=host-injected"
        "CFLAG_RESIDENT=-host-injected" "LDFLAG_RESIDENT=-host-injected"
        "STRIPFLAGS=host-injected" "INSTALL_PROGRAM=/usr/bin/false"
        "INSTALL_DATA=/usr/bin/false" "INSTALL_SCRIPT=/usr/bin/false"
        "DISTDIR=${_hostile}")
    execute_process(
        COMMAND "${CMAKE_COMMAND}" -E env "PATH=${_hostile}" ${_closed_environment}
            "${CMAKE_COMMAND}" --build "${_build}" --target "${_target}"
        TIMEOUT ${AROS_TEST_CHILD_TIMEOUT}
        RESULT_VARIABLE _result OUTPUT_VARIABLE _stdout ERROR_VARIABLE _stderr)
    if(NOT _result EQUAL 0)
        message(FATAL_ERROR "AHI ${_mode} fixture build failed\n${_stdout}${_stderr}")
    endif()
    if(NOT EXISTS "${_build}/collector.log")
        message(FATAL_ERROR "AHI ${_mode} fixture did not execute the collector")
    endif()
    set(_autoinit "${_build}/gen/configure/workbench/devs/AHI/${_mode}/linklibs/libautoinit.a")
    if(NOT EXISTS "${_autoinit}")
        message(FATAL_ERROR "AHI ${_mode} did not stage its target autoinit archive")
    endif()
    file(REAL_PATH "${_autoinit}" _autoinit)
    set(_libinit "${_build}/gen/configure/workbench/devs/AHI/${_mode}/linklibs/liblibinit.a")
    if(NOT EXISTS "${_libinit}")
        message(FATAL_ERROR "AHI ${_mode} did not stage its target libinit archive")
    endif()
    file(REAL_PATH "${_libinit}" _libinit)
    file(REAL_PATH "${_build}/gen/configure/workbench/devs/AHI/${_mode}/linklibs/libamiga.a" _amiga)
    set(_runtime_group " --start-group ${_amiga}")
    foreach(_runtime IN ITEMS posixc stdcio stdc exec)
        set(_archive "${_build}/gen/configure/workbench/devs/AHI/${_mode}/linklibs/lib${_runtime}.a")
        if(NOT EXISTS "${_archive}")
            message(FATAL_ERROR "AHI ${_mode} omitted its target ${_runtime} archive")
        endif()
        file(REAL_PATH "${_archive}" _archive)
        string(APPEND _runtime_group " ${_archive}")
    endforeach()
    string(APPEND _runtime_group " ${_libinit} ${_autoinit} --end-group")
    file(READ "${_build}/collector.log" _collector_log)
    string(REPLACE "\n" ";" _collector_lines "${_collector_log}")
    foreach(_line IN LISTS _collector_lines)
        if(NOT _line STREQUAL "")
            string(FIND "${_line}" "${_runtime_group}" _autoinit_at REVERSE)
            string(LENGTH "${_line}" _line_length)
            string(LENGTH "${_runtime_group}" _autoinit_length)
            math(EXPR _expected_at "${_line_length} - ${_autoinit_length}")
            if(_autoinit_at LESS 0 OR NOT _autoinit_at EQUAL _expected_at)
                message(FATAL_ERROR "AHI ${_mode} link omitted trailing autoinit: ${_line}")
            endif()
        endif()
    endforeach()
    set(_repair "${_build}/SYS/Devs/AudioModes")
    if(_mode STREQUAL "x86_64")
        string(APPEND _repair "/ac97")
    else()
        string(APPEND _repair "/RPIPWM")
    endif()
    if(NOT EXISTS "${_repair}")
        message(FATAL_ERROR "AHI ${_mode} fixture did not install repair product")
    endif()
    execute_process(
        COMMAND "${CMAKE_COMMAND}" -E env "PATH=${_hostile}"
            "${CMAKE_COMMAND}" --build "${_build}" --target "${_target}"
        TIMEOUT ${AROS_TEST_CHILD_TIMEOUT}
        RESULT_VARIABLE _noop_result OUTPUT_VARIABLE _noop_stdout ERROR_VARIABLE _noop_stderr)
    set(_noop_log "${_noop_stdout}${_noop_stderr}")
    if(NOT _noop_result EQUAL 0 OR NOT _noop_log MATCHES "no work to do")
        message(FATAL_ERROR "AHI ${_mode} fixture no-op failed\n${_noop_log}")
    endif()
    file(REMOVE "${_repair}")
    execute_process(
        COMMAND "${CMAKE_COMMAND}" -E env "PATH=${_hostile}"
            "${CMAKE_COMMAND}" --build "${_build}" --target "${_target}"
        TIMEOUT ${AROS_TEST_CHILD_TIMEOUT}
        RESULT_VARIABLE _repair_result
        OUTPUT_VARIABLE _repair_stdout ERROR_VARIABLE _repair_stderr)
    if(NOT _repair_result EQUAL 0 OR NOT EXISTS "${_repair}")
        message(FATAL_ERROR "AHI ${_mode} fixture repair failed\n${_repair_stdout}${_repair_stderr}")
    endif()
    _ahi_configure("${_mode}" "" TRUE "")
    execute_process(
        COMMAND "${CMAKE_COMMAND}" -E env "PATH=${_hostile}"
            "${CMAKE_COMMAND}" --build "${AHI_BUILD}" --target "${_target}"
        TIMEOUT ${AROS_TEST_CHILD_TIMEOUT}
        RESULT_VARIABLE _reconfigure_result
        OUTPUT_VARIABLE _reconfigure_stdout ERROR_VARIABLE _reconfigure_stderr)
    set(_reconfigure_log "${_reconfigure_stdout}${_reconfigure_stderr}")
    if(NOT _reconfigure_result EQUAL 0 OR NOT _reconfigure_log MATCHES "no work to do")
        message(FATAL_ERROR "AHI ${_mode} fixture reconfigure no-op failed\n${_reconfigure_log}")
    endif()
    if(_mode STREQUAL "x86_64")
        set(_escaped "${_root}/escaped-install")
        file(REMOVE_RECURSE "${_build}/SYS/Devs/AHI")
        file(MAKE_DIRECTORY "${_escaped}")
        file(CREATE_LINK "${_escaped}" "${_build}/SYS/Devs/AHI" SYMBOLIC)
        execute_process(
            COMMAND "${CMAKE_COMMAND}" -E env "PATH=${_hostile}"
                "${CMAKE_COMMAND}" --build "${_build}" --target "${_target}"
            TIMEOUT ${AROS_TEST_CHILD_TIMEOUT}
        RESULT_VARIABLE _symlink_result
            OUTPUT_VARIABLE _symlink_stdout ERROR_VARIABLE _symlink_stderr)
        set(_symlink_log "${_symlink_stdout}${_symlink_stderr}")
        if(_symlink_result EQUAL 0 OR
           NOT _symlink_log MATCHES "install product escaped through a symlink")
            message(FATAL_ERROR "AHI fixture accepted an install-output symlink\n${_symlink_log}")
        endif()
        file(GLOB _escaped_products "${_escaped}/*")
        if(_escaped_products)
            message(FATAL_ERROR "AHI fixture wrote through an install-output symlink")
        endif()
    endif()
endforeach()

_ahi_configure("aarch64" "built-dma" TRUE "")
_ahi_configure("aarch64" "missing-dma" FALSE "required staged feature header is unavailable")
_ahi_configure("x86_64" "symlink-binary" FALSE "audited paths escape their owning tree")
_ahi_configure("x86_64" "relative-perl" FALSE "PERL must be an absolute path")
_ahi_configure("x86_64" "missing-collector" FALSE
    "AROS_COLLECT_BIN is not an executable regular file")
_ahi_configure("x86_64" "missing-runner" FALSE
    "AROS_AHI_RUNNER_BIN is not an executable regular file")
foreach(_runtime IN ITEMS posixc stdcio stdc exec libinit autoinit)
    set(_target "linklibs-${_runtime}")
    if(_runtime MATCHES "^(posixc|stdcio|stdc)$")
        set(_target "compiler-${_runtime}-linklib")
    elseif(_runtime STREQUAL "exec")
        set(_target "kernel-exec-linklib")
    endif()
    _ahi_configure("x86_64" "missing-${_runtime}" FALSE
        "no such target ${_target}")
endforeach()
_ahi_configure("x86_64" "whitespace-build" FALSE
    "_build_root_raw cannot contain whitespace for configure/Make")
_ahi_configure("x86_64" "engine-missing-manifest" FALSE
    "audited engine product manifest is unavailable")
_ahi_configure("x86_64" "engine-symlink-manifest" FALSE
    "audited engine product manifest is unavailable")
_ahi_configure("x86_64" "engine-symlink-parent-manifest" FALSE
    "source, engine, build, install or host-SFDC identity differs")
file(SHA256 "${_repo}/workbench/devs/AHI/configure" _configure_after)
file(TIMESTAMP "${_repo}/workbench/devs/AHI/configure" _configure_time_after UTC)
file(SHA256 "${AROS_TEST_ENGINE_DIR}/manifests/ahi-build.inputs" _manifest_after)
if(NOT _configure_before STREQUAL _configure_after OR
   NOT _configure_time_before STREQUAL _configure_time_after OR
   NOT _manifest_before STREQUAL _manifest_after)
    message(FATAL_ERROR "AHI runner modified its checkout")
endif()
file(REMOVE_RECURSE "${_root}")
message(STATUS "AHI build test passed")
