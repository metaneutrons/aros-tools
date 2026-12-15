include_guard(GLOBAL)
include("${CMAKE_CURRENT_LIST_DIR}/LiteralCompilerRole.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/SdkCompanionRole.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/LiteralCompilerPath.cmake")

# Compile a source whose Make recipe is an audited, finite compiler argv. This
# deliberately bypasses CMake target compile options: ARGUMENTS are sent to
# the selected compiler in their declared order, followed only by the validated
# compiler-role options and private dependency/output arguments owned here.
# OBJECT mode may bind a registered source-declared .d sibling with
# SOURCE_DEPENDENCY_OUTPUT; its dependency edges are merged into the private
# compiler depfile while retaining both compilation contexts.
function(aros_compile_literal_object)
    cmake_parse_arguments(PARSE_ARGV 0 L ""
        "NAME;SOURCE;OUTPUT;LANGUAGE;OUTPUT_MODE;DEPENDENCY_TARGET_OUTPUT;SOURCE_DEPENDENCY_OUTPUT;COMPANION_CPU"
        "ARGUMENTS")
    if(L_UNPARSED_ARGUMENTS OR L_KEYWORDS_MISSING_VALUES)
        message(FATAL_ERROR "Literal object: invalid or incomplete arguments")
    endif()
    foreach(key NAME SOURCE OUTPUT LANGUAGE)
        if(NOT DEFINED L_${key} OR "${L_${key}}" STREQUAL "")
            message(FATAL_ERROR "Literal object: missing ${key}")
        endif()
    endforeach()
    if(NOT L_NAME MATCHES "^[A-Za-z0-9][A-Za-z0-9_-]*$" OR
       TARGET "${L_NAME}" OR TARGET "${L_NAME}-compile" OR TARGET "${L_NAME}-check")
        message(FATAL_ERROR "Literal object: unsafe or duplicate owner")
    endif()
    if(NOT L_LANGUAGE STREQUAL "C" AND NOT L_LANGUAGE STREQUAL "CXX")
        message(FATAL_ERROR "Literal object: language must be C or CXX")
    endif()
    if(NOT DEFINED L_OUTPUT_MODE OR "${L_OUTPUT_MODE}" STREQUAL "")
        set(L_OUTPUT_MODE OBJECT)
    endif()
    if(L_OUTPUT_MODE STREQUAL "OBJECT")
        set(output_extension "o")
    elseif(L_OUTPUT_MODE STREQUAL "ASSEMBLY" AND L_LANGUAGE STREQUAL "C")
        set(output_extension "s")
    elseif(L_OUTPUT_MODE STREQUAL "DEPENDENCIES")
        set(output_extension "d")
        if(NOT DEFINED L_DEPENDENCY_TARGET_OUTPUT OR
           "${L_DEPENDENCY_TARGET_OUTPUT}" STREQUAL "")
            message(FATAL_ERROR
                "Literal object: DEPENDENCIES requires DEPENDENCY_TARGET_OUTPUT")
        endif()
    else()
        message(FATAL_ERROR
            "Literal object: output mode must be OBJECT, C ASSEMBLY, or DEPENDENCIES")
    endif()
    if(NOT L_OUTPUT_MODE STREQUAL "DEPENDENCIES" AND
       DEFINED L_DEPENDENCY_TARGET_OUTPUT AND
       NOT "${L_DEPENDENCY_TARGET_OUTPUT}" STREQUAL "")
        message(FATAL_ERROR
            "Literal object: DEPENDENCY_TARGET_OUTPUT is only valid for DEPENDENCIES")
    endif()
    if(DEFINED L_SOURCE_DEPENDENCY_OUTPUT AND
       "${L_SOURCE_DEPENDENCY_OUTPUT}" STREQUAL "")
        message(FATAL_ERROR
            "Literal object: SOURCE_DEPENDENCY_OUTPUT requires one absolute path")
    endif()
    if(NOT L_OUTPUT_MODE STREQUAL "OBJECT" AND
       DEFINED L_SOURCE_DEPENDENCY_OUTPUT)
        message(FATAL_ERROR
            "Literal object: SOURCE_DEPENDENCY_OUTPUT is only valid for OBJECT")
    endif()
    if(NOT DEFINED AROS_SOURCE_DIR OR NOT DEFINED AROS_BUILD_DIR OR
       "${AROS_SOURCE_DIR}" STREQUAL "" OR "${AROS_BUILD_DIR}" STREQUAL "")
        message(FATAL_ERROR "Literal object: configured source and build roots are required")
    endif()

    foreach(value IN ITEMS "${L_NAME}" "${L_SOURCE}" "${L_OUTPUT}"
            "${L_DEPENDENCY_TARGET_OUTPUT}"
            "${L_SOURCE_DEPENDENCY_OUTPUT}"
            "${AROS_SOURCE_DIR}" "${AROS_BUILD_DIR}")
        _aros_literal_reject_control_text("${value}" "path or owner")
    endforeach()

    if(L_LANGUAGE STREQUAL "C")
        set(driver "${CMAKE_C_COMPILER}")
        set(compiler_id "${CMAKE_C_COMPILER_ID}")
        set(compiler_arg1 "${CMAKE_C_COMPILER_ARG1}")
        set(compiler_launcher "${CMAKE_C_COMPILER_LAUNCHER}")
    else()
        set(driver "${CMAKE_CXX_COMPILER}")
        set(compiler_id "${CMAKE_CXX_COMPILER_ID}")
        set(compiler_arg1 "${CMAKE_CXX_COMPILER_ARG1}")
        set(compiler_launcher "${CMAKE_CXX_COMPILER_LAUNCHER}")
    endif()
    if(NOT compiler_id MATCHES "^(GNU|Clang|AppleClang)$")
        message(FATAL_ERROR "Literal object: ${L_LANGUAGE} requires an audited GNU or Clang driver")
    endif()
    # Only the engine's validated clock may precede the sealed runner.
    # An additional compiler launcher still changes the compiler contract.
    get_property(clock_launcher GLOBAL PROPERTY AROS_CLOCK_LAUNCHER)
    if(NOT "${compiler_arg1}" STREQUAL "" OR
       NOT "${compiler_launcher}" STREQUAL "${clock_launcher}")
        message(FATAL_ERROR
            "Literal object: compiler arguments and launchers are not supported")
    endif()
    _aros_literal_reject_control_text("${driver}" "compiler path")
    if(NOT IS_ABSOLUTE "${driver}")
        message(FATAL_ERROR "Literal object: compiler driver must be an absolute regular file")
    endif()
    cmake_path(ABSOLUTE_PATH driver NORMALIZE OUTPUT_VARIABLE driver)
    _aros_literal_resolve_compiler(driver driver_sha256 "${driver}")

    cmake_path(ABSOLUTE_PATH AROS_SOURCE_DIR NORMALIZE OUTPUT_VARIABLE source_root)
    cmake_path(ABSOLUTE_PATH AROS_BUILD_DIR NORMALIZE OUTPUT_VARIABLE build_root)
    _aros_literal_check_root("${source_root}" "source root")
    _aros_literal_check_root("${build_root}" "build root")

    if(NOT IS_ABSOLUTE "${L_SOURCE}")
        message(FATAL_ERROR "Literal object: source must be an absolute path")
    endif()
    cmake_path(ABSOLUTE_PATH L_SOURCE NORMALIZE OUTPUT_VARIABLE source)
    cmake_path(IS_PREFIX source_root "${source}" NORMALIZE source_inside)
    cmake_path(GET source FILENAME source_name)
    if(NOT source_inside OR source STREQUAL source_root OR
       (L_LANGUAGE STREQUAL "C" AND NOT source_name MATCHES "\.c$") OR
       (L_LANGUAGE STREQUAL "CXX" AND NOT source_name MATCHES "\.cpp$"))
        message(FATAL_ERROR "Literal object: source must be a rooted .c or .cpp file for its language")
    endif()
    _aros_literal_check_path_chain("${source}" "${source_root}" "source")
    _aros_literal_assert_regular("${source}" "source" FALSE)
    cmake_path(GET source PARENT_PATH source_directory)

    if(NOT IS_ABSOLUTE "${L_OUTPUT}")
        message(FATAL_ERROR "Literal object: output must be an absolute path")
    endif()
    cmake_path(ABSOLUTE_PATH L_OUTPUT NORMALIZE OUTPUT_VARIABLE output)
    set(gen_root "${build_root}/gen")
    cmake_path(IS_PREFIX gen_root "${output}" NORMALIZE output_inside)
    cmake_path(GET output FILENAME output_name)
    if(NOT output_inside OR output STREQUAL gen_root OR
       NOT output_name MATCHES "^[A-Za-z0-9][A-Za-z0-9_.+-]*\.${output_extension}$")
        message(FATAL_ERROR "Literal object: output must be one .${output_extension} below AROS_BUILD_DIR/gen")
    endif()
    _aros_literal_check_path_chain("${output}" "${build_root}" "output")
    _aros_literal_check_optional_regular("${output}" "object output")

    if(L_OUTPUT_MODE STREQUAL "DEPENDENCIES")
        if(NOT IS_ABSOLUTE "${L_DEPENDENCY_TARGET_OUTPUT}")
            message(FATAL_ERROR
                "Literal object: dependency target output must be an absolute path")
        endif()
        cmake_path(ABSOLUTE_PATH L_DEPENDENCY_TARGET_OUTPUT NORMALIZE
            OUTPUT_VARIABLE dependency_target_output)
        cmake_path(IS_PREFIX gen_root "${dependency_target_output}" NORMALIZE
            dependency_target_inside)
        cmake_path(GET output PARENT_PATH dependency_output_parent)
        cmake_path(GET dependency_target_output PARENT_PATH dependency_target_parent)
        cmake_path(GET output FILENAME dependency_output_name)
        cmake_path(GET dependency_target_output FILENAME dependency_target_name)
        string(REGEX REPLACE "[.]d$" ".o" expected_dependency_target_name
            "${dependency_output_name}")
        if(NOT dependency_target_inside OR dependency_target_output STREQUAL gen_root OR
           NOT dependency_target_name MATCHES "^[A-Za-z0-9][A-Za-z0-9_.+-]*[.]o$" OR
           NOT dependency_output_parent STREQUAL dependency_target_parent OR
           NOT dependency_target_name STREQUAL expected_dependency_target_name)
            message(FATAL_ERROR
                "Literal object: dependency output must be a .d sibling of its matching gen/*.o target")
        endif()
        _aros_literal_check_path_chain(
            "${dependency_target_output}" "${build_root}" "dependency target output")
        _aros_literal_check_optional_regular(
            "${dependency_target_output}" "dependency target output")
        set(depfile "")
    else()
        set(depfile "${output}.d")
        _aros_literal_check_path_chain("${depfile}" "${build_root}" "dependency output")
        _aros_literal_check_optional_regular("${depfile}" "dependency output")
    endif()

    set(source_dependency_output "")
    set(source_dependency_owner "")
    if(L_OUTPUT_MODE STREQUAL "OBJECT" AND
       DEFINED L_SOURCE_DEPENDENCY_OUTPUT AND
       NOT "${L_SOURCE_DEPENDENCY_OUTPUT}" STREQUAL "")
        if(NOT IS_ABSOLUTE "${L_SOURCE_DEPENDENCY_OUTPUT}")
            message(FATAL_ERROR
                "Literal object: source dependency output must be an absolute path")
        endif()
        cmake_path(ABSOLUTE_PATH L_SOURCE_DEPENDENCY_OUTPUT NORMALIZE
            OUTPUT_VARIABLE source_dependency_output)
        string(REGEX REPLACE "[.]o$" ".d" expected_source_dependency_output
            "${output}")
        if(NOT source_dependency_output STREQUAL expected_source_dependency_output)
            message(FATAL_ERROR
                "Literal object: source dependency output must be the .d sibling of its matching gen/*.o target")
        endif()
        _aros_literal_check_path_chain(
            "${source_dependency_output}" "${build_root}" "source dependency output")
        _aros_literal_check_optional_regular(
            "${source_dependency_output}" "source dependency output")

        string(TOLOWER "${source_dependency_output}" folded_source_dependency_output)
        string(SHA256 source_dependency_key "${folded_source_dependency_output}")
        get_property(source_dependency_owner GLOBAL PROPERTY
            "AROS_LITERAL_DEPENDENCY_FILE_${source_dependency_key}")
        if(NOT source_dependency_owner OR NOT TARGET "${source_dependency_owner}")
            message(FATAL_ERROR
                "Literal object: source dependency output has no registered literal dependency producer: ${source_dependency_output}")
        endif()

        get_target_property(source_dependency_type "${source_dependency_owner}" TYPE)
        get_target_property(registered_dependency_output "${source_dependency_owner}"
            AROS_LITERAL_DEPENDENCY_OUTPUT)
        get_target_property(registered_dependency_source "${source_dependency_owner}"
            AROS_LITERAL_DEPENDENCY_SOURCE)
        get_target_property(registered_dependency_language "${source_dependency_owner}"
            AROS_LITERAL_DEPENDENCY_LANGUAGE)
        get_target_property(registered_dependency_target_output "${source_dependency_owner}"
            AROS_LITERAL_DEPENDENCY_TARGET_OUTPUT)
        get_target_property(source_dependency_generate_targets "${source_dependency_owner}"
            AROS_LITERAL_DEPENDENCY_GENERATE_TARGETS)
        if(NOT source_dependency_type STREQUAL "UTILITY" OR
           NOT registered_dependency_output STREQUAL source_dependency_output OR
           NOT registered_dependency_source STREQUAL source OR
           NOT registered_dependency_language STREQUAL L_LANGUAGE OR
           NOT registered_dependency_target_output STREQUAL output OR
           NOT source_dependency_generate_targets)
            message(FATAL_ERROR
                "Literal object: registered source dependency producer does not match this object's source, language, or output")
        endif()

        set(source_dependency_generator_valid FALSE)
        foreach(source_dependency_generator IN LISTS source_dependency_generate_targets)
            if(NOT TARGET "${source_dependency_generator}")
                continue()
            endif()
            get_target_property(generator_dependency_output "${source_dependency_generator}"
                AROS_LITERAL_DEPENDENCY_OUTPUT)
            get_target_property(generator_dependency_source "${source_dependency_generator}"
                AROS_LITERAL_DEPENDENCY_SOURCE)
            get_target_property(generator_dependency_language "${source_dependency_generator}"
                AROS_LITERAL_DEPENDENCY_LANGUAGE)
            get_target_property(generator_dependency_target_output "${source_dependency_generator}"
                AROS_LITERAL_DEPENDENCY_TARGET_OUTPUT)
            if(generator_dependency_output STREQUAL source_dependency_output AND
               generator_dependency_source STREQUAL source AND
               generator_dependency_language STREQUAL L_LANGUAGE AND
               generator_dependency_target_output STREQUAL output)
                set(source_dependency_generator_valid TRUE)
            endif()
        endforeach()
        if(NOT source_dependency_generator_valid)
            message(FATAL_ERROR
                "Literal object: source dependency output is not owned by its registered dependency generator")
        endif()
    endif()

    set(_aros_literal_optimization_flags
        -O0 -O1 -O2 -O3 -O4 -O5 -O6 -O7 -Os -Og -Oz -Ofast)
    set(_aros_literal_standard_flags
        -std=c89 -std=c90 -std=c99 -std=c11 -std=c17 -std=c23
        -std=gnu89 -std=gnu90 -std=gnu99 -std=gnu11 -std=gnu17 -std=gnu23
        -std=c++98 -std=c++11 -std=c++14 -std=c++17 -std=c++20 -std=c++23
        -std=gnu++98 -std=gnu++11 -std=gnu++14 -std=gnu++17 -std=gnu++20 -std=gnu++23)
    set(_aros_literal_safe_flags
        -ansi -pedantic -pedantic-errors -w -g -g0 -g1 -g2 -g3 -pipe -pthread
        -fexceptions -fno-exceptions -frtti -fno-rtti -fstrict-aliasing
        -fno-strict-aliasing -fwrapv -fno-common -fcommon -fshort-wchar
        -fvisibility=hidden -fvisibility=default -fno-omit-frame-pointer
        -fomit-frame-pointer -fno-builtin -ffreestanding -fno-stack-protector
        -fstack-protector -fstack-protector-strong -fstack-protector-all
        -ffunction-sections -fdata-sections -fno-function-sections
        -fno-data-sections -fno-use-cxa-atexit -fno-threadsafe-statics
        -fno-asynchronous-unwind-tables -fno-unwind-tables -fno-ident
        -fPIC -fpic -fPIE -fpie -fno-PIC -fno-pic -fno-PIE -fno-pie
        -mavx
        -nostdinc -nostdinc++)

    set(expect_path_for "")
    set(expect_macro_for "")
    foreach(argument IN LISTS L_ARGUMENTS)
        _aros_literal_reject_control_text("${argument}" "compiler argument")
        if(NOT expect_macro_for STREQUAL "")
            if(NOT argument MATCHES "^[A-Za-z_][A-Za-z0-9_]*(=.*)?$" OR
               (expect_macro_for STREQUAL "-U" AND argument MATCHES "="))
                message(FATAL_ERROR "Literal object: ${expect_macro_for} requires one safe macro name")
            endif()
            set(expect_macro_for "")
            continue()
        endif()
        if(NOT expect_path_for STREQUAL "")
            _aros_literal_check_declared_path(
                "${argument}" "${source_root}" "${build_root}"
                "${source_directory}" "${expect_path_for}")
            set(expect_path_for "")
            continue()
        endif()

        if(argument STREQUAL "-I" OR argument STREQUAL "-isystem" OR
           argument STREQUAL "-iquote" OR argument STREQUAL "--sysroot" OR
           argument STREQUAL "-isysroot")
            set(expect_path_for "${argument}")
            continue()
        elseif(argument STREQUAL "-D" OR argument STREQUAL "-U")
            set(expect_macro_for "${argument}")
            continue()
        elseif(argument MATCHES "^-I(.+)$")
            _aros_literal_check_declared_path(
                "${CMAKE_MATCH_1}" "${source_root}" "${build_root}"
                "${source_directory}" "-I")
            continue()
        elseif(argument MATCHES "^--sysroot=(.+)$")
            _aros_literal_check_declared_path(
                "${CMAKE_MATCH_1}" "${source_root}" "${build_root}"
                "${source_directory}" "--sysroot")
            continue()
        endif()

        if(argument STREQUAL "-c" OR argument MATCHES "^-o.+$" OR
           argument STREQUAL "-o" OR argument MATCHES "^@" OR
           argument MATCHES "^--?(specs|sysroot)(=|$)" OR
           argument MATCHES "^-fplugin|^-X(clang|assembler|preprocessor)$|^-W[alp]," OR
           argument MATCHES "^-M(M|D|MD|F|T|Q|P)?$" OR
           argument STREQUAL "-E" OR argument STREQUAL "-S" OR
           argument STREQUAL "-fsyntax-only" OR argument STREQUAL "--")
            message(FATAL_ERROR "Literal object: unsafe compiler role argument '${argument}'")
        endif()
        if(argument MATCHES "^-D[A-Za-z_][A-Za-z0-9_]*(=.*)?$")
            continue()
        elseif(argument MATCHES "^-U[A-Za-z_][A-Za-z0-9_]*$")
            continue()
        elseif(argument IN_LIST _aros_literal_standard_flags)
            continue()
        elseif(argument IN_LIST _aros_literal_optimization_flags)
            continue()
        elseif(argument IN_LIST _aros_literal_safe_flags)
            continue()
        elseif(argument MATCHES "^-W[A-Za-z0-9_][A-Za-z0-9_.=+-]*$")
            continue()
        elseif(argument MATCHES "^-m(32|64|arm|thumb|thumb-interwork|soft-float|hard-float|strict-align|no-strict-align|no-red-zone|red-zone|big-endian|little-endian|no-unaligned-access|unaligned-access|68000|68010|68020|68030|68040|68060|cpu32)$" OR
               argument MATCHES "^-m(float-abi=(soft|softfp|hard)|abi=[A-Za-z0-9_.+-]+|arch=[A-Za-z0-9_.+-]+|cpu=[A-Za-z0-9_.+-]+|tune=[A-Za-z0-9_.+-]+|fpu=[A-Za-z0-9_.+-]+|cmodel=(medany|medlow|small|medium|large|kernel|tiny))$")
            continue()
        endif()
        message(FATAL_ERROR "Literal object: unsafe or unsupported compiler argument '${argument}'")
    endforeach()
    if(NOT expect_path_for STREQUAL "")
        message(FATAL_ERROR "Literal object: ${expect_path_for} requires a declared in-root path")
    endif()
    if(NOT expect_macro_for STREQUAL "")
        message(FATAL_ERROR "Literal object: ${expect_macro_for} requires one safe macro name")
    endif()

    # Share the SDK ownership namespace so a literal output cannot claim an
    # SDK object's generated intermediate, regardless of declaration order.
    string(TOLOWER "${output}" folded_output)
    string(SHA256 output_key "${folded_output}")
    get_property(prior_owner GLOBAL PROPERTY "AROS_SDK_OBJECT_${output_key}")
    if(prior_owner)
        message(FATAL_ERROR "Literal object: output already owned by ${prior_owner}")
    endif()
    if(NOT L_OUTPUT_MODE STREQUAL "DEPENDENCIES")
        string(TOLOWER "${depfile}" folded_private_depfile)
        string(SHA256 private_depfile_key "${folded_private_depfile}")
        get_property(prior_private_depfile_owner GLOBAL PROPERTY
            "AROS_SDK_OBJECT_${private_depfile_key}")
        if(prior_private_depfile_owner)
            message(FATAL_ERROR
                "Literal object: private dependency output already owned by ${prior_private_depfile_owner}")
        endif()
    endif()
    set_property(GLOBAL PROPERTY "AROS_SDK_OBJECT_${output_key}" "${L_NAME}")
    if(NOT L_OUTPUT_MODE STREQUAL "DEPENDENCIES")
        set_property(GLOBAL PROPERTY "AROS_SDK_OBJECT_${private_depfile_key}"
            "${L_NAME} private dependency output")
    endif()
    if(L_OUTPUT_MODE STREQUAL "OBJECT")
        set_property(GLOBAL PROPERTY "AROS_LITERAL_OBJECT_${output_key}" "${L_NAME}")
    elseif(L_OUTPUT_MODE STREQUAL "DEPENDENCIES")
        set_property(GLOBAL PROPERTY
            "AROS_LITERAL_DEPENDENCY_FILE_${output_key}" "${L_NAME}")
    endif()

    string(SHA256 command_key "${output}")
    set(command_root "${CMAKE_CURRENT_BINARY_DIR}")
    _aros_literal_reject_control_text("${command_root}" "CMake binary root")
    _aros_literal_check_root("${command_root}" "CMake binary root")
    set(command_file "${command_root}/CMakeFiles/aros-literal-object-${command_key}.cmake")
    _aros_literal_check_path_chain("${command_file}" "${command_root}" "command file")
    _aros_literal_check_optional_regular("${command_file}" "command file")
    if(L_OUTPUT_MODE STREQUAL "DEPENDENCIES")
        set(dependency_tracker_file
            "${command_root}/CMakeFiles/aros-literal-dependency-tracker-${command_key}.d")
        _aros_literal_check_path_chain(
            "${dependency_tracker_file}" "${command_root}" "dependency tracker")
        _aros_literal_check_optional_regular(
            "${dependency_tracker_file}" "dependency tracker")
    endif()
    cmake_path(GET source PARENT_PATH source_directory)
    set(command_contents "# Generated literal compiler invocation.\n")
    _aros_literal_append_set(command_contents SOURCE "${source}")
    _aros_literal_append_set(command_contents SOURCE_ROOT "${source_root}")
    _aros_literal_append_set(command_contents BUILD_ROOT "${build_root}")
    _aros_literal_append_set(command_contents SOURCE_DIRECTORY "${source_directory}")
    _aros_literal_append_set(command_contents OUTPUT "${output}")
    if(NOT L_OUTPUT_MODE STREQUAL "DEPENDENCIES")
        _aros_literal_append_set(command_contents DEPFILE "${depfile}")
    endif()
    if(L_OUTPUT_MODE STREQUAL "DEPENDENCIES")
        _aros_literal_append_set(command_contents DEPENDENCY_TARGET_OUTPUT
            "${dependency_target_output}")
        _aros_literal_append_set(command_contents DEPENDENCY_TRACKER_FILE
            "${dependency_tracker_file}")
    endif()
    if(NOT source_dependency_output STREQUAL "")
        _aros_literal_append_set(command_contents SOURCE_DEPENDENCY_OUTPUT
            "${source_dependency_output}")
    endif()
    _aros_literal_append_set(command_contents COMPILER "${driver}")
    _aros_literal_append_set(command_contents COMPILER_SHA256 "${driver_sha256}")
    _aros_literal_append_set(command_contents LANGUAGE "${L_LANGUAGE}")
    _aros_literal_append_set(command_contents OUTPUT_MODE "${L_OUTPUT_MODE}")
    # Use the same resolved header roots as ordinary target compilation. A
    # consumer selection exports headers in its source-declared Developer
    # sysroot; never add a stale legacy SDK/include directory beside it.
    set(command_arguments ${L_ARGUMENTS})
    set(_native_source_selected FALSE)
    if(COMMAND _aros_native_source_selection_validated)
        _aros_native_source_selection_validated(_native_source_selected)
    elseif(AROS_NATIVE_BUILD_CONTRACT OR AROS_NATIVE_BUILD_CONTRACT_VALIDATED OR
           AROS_NATIVE_CONSUMER_CONTRACT OR AROS_NATIVE_CONSUMER_CONTRACT_VALIDATED)
        message(FATAL_ERROR
            "Literal object: native source selection validator is required")
    endif()
    if(DEFINED L_COMPANION_CPU)
        if(NOT _native_source_selected OR NOT L_OUTPUT_MODE STREQUAL "OBJECT")
            message(FATAL_ERROR "Literal object: companion role requires a native SDK object")
        endif()
        _aros_sdk_companion_role(_compiler_role_arguments _companion_library _elf_class _elf_machine
            "${L_COMPANION_CPU}" "${L_LANGUAGE}" "${L_ARGUMENTS}")
        _aros_literal_append_set(command_contents EXPECTED_ELF_CLASS "${_elf_class}")
        _aros_literal_append_set(command_contents EXPECTED_ELF_MACHINE "${_elf_machine}")
    else()
        _aros_literal_compiler_role_arguments(_compiler_role_arguments
            "${L_LANGUAGE}" "${L_ARGUMENTS}" "${_native_source_selected}")
    endif()
    list(APPEND command_arguments ${_compiler_role_arguments})
    if(_native_source_selected)
        foreach(_include IN ITEMS AROS_GENINC_DIR AROS_SDK_INCLUDE_DIR)
            if(NOT DEFINED ${_include} OR "${${_include}}" STREQUAL "" OR
               NOT IS_ABSOLUTE "${${_include}}")
                message(FATAL_ERROR "Literal object: resolved native header roots are required")
            endif()
            cmake_path(IS_PREFIX build_root "${${_include}}" NORMALIZE _include_owned)
            if(NOT _include_owned)
                message(FATAL_ERROR "Literal object: native header root escaped the build")
            endif()
            _aros_literal_check_declared_path("${${_include}}"
                "${source_root}" "${build_root}" "${source_directory}" "-I")
        endforeach()
        list(APPEND command_arguments "-I${AROS_GENINC_DIR}")
        # Match the ordinary target's default header namespace. Startup and
        # source-owned literal rules need POSIX declarations unless their
        # compile contract explicitly disables this namespace.
        if(NOT "-noposixc" IN_LIST L_ARGUMENTS)
            list(APPEND command_arguments "-I${AROS_SDK_INCLUDE_DIR}/aros/posixc")
        endif()
        list(APPEND command_arguments
            "-I${AROS_SDK_INCLUDE_DIR}/aros/stdc"
            "-I${AROS_SDK_INCLUDE_DIR}")
    endif()
    string(APPEND command_contents "set(ARGUMENTS\n")
    foreach(argument IN LISTS command_arguments)
        string(APPEND command_contents "    [==[${argument}]==]\n")
    endforeach()
    string(APPEND command_contents ")\n")
    file(MAKE_DIRECTORY "${command_root}/CMakeFiles")
    if(EXISTS "${command_file}")
        file(READ "${command_file}" current_command_contents)
    else()
        set(current_command_contents "")
    endif()
    if(NOT "${current_command_contents}" STREQUAL "${command_contents}")
        file(WRITE "${command_file}" "${command_contents}")
    endif()
    _aros_literal_check_path_chain("${command_file}" "${command_root}" "command file")
    _aros_literal_assert_regular("${command_file}" "command file" FALSE)
    file(SHA256 "${command_file}" command_sha256)

    set(check_target "${L_NAME}-check")
    set(compile_target "${L_NAME}-compile")
    set(runner "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/RunLiteralObject.cmake")
    add_custom_target("${check_target}"
        COMMAND "${CMAKE_COMMAND}"
            "-DCOMMAND_FILE=${command_file}"
            "-DCOMMAND_ROOT=${command_root}"
            "-DCOMMAND_SHA256=${command_sha256}"
            -DVERIFY_ONLY=ON
            -P "${runner}"
        COMMENT "Checking literal object paths for ${output_name}"
        VERBATIM)
    if(L_OUTPUT_MODE STREQUAL "DEPENDENCIES")
        add_custom_command(OUTPUT "${output}"
            COMMAND ${clock_launcher} "${CMAKE_COMMAND}"
                "-DCOMMAND_FILE=${command_file}"
                "-DCOMMAND_ROOT=${command_root}"
                "-DCOMMAND_SHA256=${command_sha256}"
                -DVERIFY_ONLY=OFF
                -P "${runner}"
            DEPENDS "${source}" "${driver}" "${runner}" "${command_file}"
            DEPFILE "${dependency_tracker_file}"
            COMMENT "Generating literal dependencies ${output_name}"
            VERBATIM)
    else()
        set(object_dependencies "${source}" "${driver}" "${runner}" "${command_file}")
        if(NOT source_dependency_output STREQUAL "")
            list(APPEND object_dependencies "${source_dependency_output}")
        endif()
        add_custom_command(OUTPUT "${output}"
            COMMAND ${clock_launcher} "${CMAKE_COMMAND}"
                "-DCOMMAND_FILE=${command_file}"
                "-DCOMMAND_ROOT=${command_root}"
                "-DCOMMAND_SHA256=${command_sha256}"
                -DVERIFY_ONLY=OFF
                -P "${runner}"
            DEPENDS ${object_dependencies}
            DEPFILE "${depfile}"
            COMMENT "Compiling literal object ${output_name}"
            VERBATIM)
    endif()
    add_custom_target("${compile_target}" DEPENDS "${output}")
    add_dependencies("${compile_target}" "${check_target}")
    if(NOT source_dependency_owner STREQUAL "")
        add_dependencies("${compile_target}" "${source_dependency_owner}")
        set_property(TARGET "${compile_target}" PROPERTY
            AROS_LITERAL_DEPENDENCY_GENERATE_TARGETS "${source_dependency_generate_targets}")
    endif()
    add_custom_target("${L_NAME}")
    add_dependencies("${L_NAME}" "${compile_target}")
    if(L_OUTPUT_MODE STREQUAL "DEPENDENCIES")
        set_property(TARGET "${compile_target}" PROPERTY
            AROS_LITERAL_DEPENDENCY_SOURCE "${source}")
        set_property(TARGET "${compile_target}" PROPERTY
            AROS_LITERAL_DEPENDENCY_LANGUAGE "${L_LANGUAGE}")
        set_property(TARGET "${compile_target}" PROPERTY
            AROS_LITERAL_DEPENDENCY_OUTPUT "${output}")
        set_property(TARGET "${compile_target}" PROPERTY
            AROS_LITERAL_DEPENDENCY_TARGET_OUTPUT "${dependency_target_output}")
        set_property(TARGET "${L_NAME}" PROPERTY
            AROS_LITERAL_DEPENDENCY_SOURCE "${source}")
        set_property(TARGET "${L_NAME}" PROPERTY
            AROS_LITERAL_DEPENDENCY_LANGUAGE "${L_LANGUAGE}")
        set_property(TARGET "${L_NAME}" PROPERTY
            AROS_LITERAL_DEPENDENCY_OUTPUT "${output}")
        set_property(TARGET "${L_NAME}" PROPERTY
            AROS_LITERAL_DEPENDENCY_TARGET_OUTPUT "${dependency_target_output}")
        set_property(TARGET "${L_NAME}" PROPERTY
            AROS_LITERAL_DEPENDENCY_GENERATE_TARGETS "${compile_target}")
    else()
        set_property(TARGET "${compile_target}" PROPERTY AROS_LITERAL_OBJECT_OUTPUT "${output}")
        set_property(TARGET "${L_NAME}" PROPERTY AROS_LITERAL_OBJECT_COMPILE_TARGETS
            "${compile_target}")
    endif()
endfunction()

# Generate a source-declared make dependency file using the compiler's -M
# mode. This is independent of an object's private -MD dependency file.
function(aros_generate_literal_dependencies)
    cmake_parse_arguments(PARSE_ARGV 0 D ""
        "NAME;SOURCE;OUTPUT;OBJECT_OUTPUT;LANGUAGE" "ARGUMENTS")
    if(D_UNPARSED_ARGUMENTS OR D_KEYWORDS_MISSING_VALUES)
        message(FATAL_ERROR "Literal dependencies: invalid or incomplete arguments")
    endif()
    foreach(key NAME SOURCE OUTPUT OBJECT_OUTPUT LANGUAGE)
        if(NOT DEFINED D_${key} OR "${D_${key}}" STREQUAL "")
            message(FATAL_ERROR "Literal dependencies: missing ${key}")
        endif()
    endforeach()
    set(dependency_arguments)
    if(D_ARGUMENTS)
        list(APPEND dependency_arguments ARGUMENTS ${D_ARGUMENTS})
    endif()
    aros_compile_literal_object(
        NAME "${D_NAME}"
        SOURCE "${D_SOURCE}"
        OUTPUT "${D_OUTPUT}"
        LANGUAGE "${D_LANGUAGE}"
        OUTPUT_MODE DEPENDENCIES
        DEPENDENCY_TARGET_OUTPUT "${D_OBJECT_OUTPUT}"
        ${dependency_arguments})
endfunction()

# Bind a finite Make aggregate only to object declarations registered above.
function(aros_literal_object_group)
    cmake_parse_arguments(PARSE_ARGV 0 G "" "NAME" "OBJECTS")
    if(G_UNPARSED_ARGUMENTS OR G_KEYWORDS_MISSING_VALUES OR
       NOT G_NAME MATCHES "^[A-Za-z0-9][A-Za-z0-9_-]*$" OR NOT G_OBJECTS)
        message(FATAL_ERROR "Literal object group: invalid finite aggregate")
    endif()
    if(TARGET "${G_NAME}")
        message(FATAL_ERROR "Literal object group: duplicate owner")
    endif()

    set(owners)
    set(compile_targets)
    foreach(path IN LISTS G_OBJECTS)
        _aros_literal_reject_control_text("${path}" "group object path")
        if(NOT IS_ABSOLUTE "${path}")
            message(FATAL_ERROR "Literal object group: objects must be exact absolute output paths")
        endif()
        cmake_path(ABSOLUTE_PATH path NORMALIZE OUTPUT_VARIABLE object)
        string(TOLOWER "${object}" folded_object)
        string(SHA256 key "${folded_object}")
        get_property(owner GLOBAL PROPERTY "AROS_LITERAL_OBJECT_${key}")
        if(NOT owner OR NOT TARGET "${owner}")
            message(FATAL_ERROR "Literal object group: object has no registered literal producer: ${object}")
        endif()
        get_target_property(_targets "${owner}" AROS_LITERAL_OBJECT_COMPILE_TARGETS)
        if(NOT _targets OR _targets STREQUAL "_targets-NOTFOUND")
            message(FATAL_ERROR "Literal object group: producer has no compile target: ${object}")
        endif()
        set(exact_owner_found FALSE)
        foreach(compile_target IN LISTS _targets)
            get_target_property(owned_object "${compile_target}" AROS_LITERAL_OBJECT_OUTPUT)
            if("${owned_object}" STREQUAL "${object}")
                set(exact_owner_found TRUE)
            endif()
        endforeach()
        if(NOT exact_owner_found)
            message(FATAL_ERROR
                "Literal object group: path is not the exact registered output: ${object}")
        endif()
        list(APPEND owners "${owner}")
        list(APPEND compile_targets ${_targets})
    endforeach()
    list(REMOVE_DUPLICATES owners)
    list(REMOVE_DUPLICATES compile_targets)
    add_custom_target("${G_NAME}")
    add_dependencies("${G_NAME}" ${owners})
    set_property(TARGET "${G_NAME}" PROPERTY AROS_LITERAL_OBJECT_COMPILE_TARGETS
        "${compile_targets}")
endfunction()

function(_aros_literal_header_consumers target_name result)
    set(_consumers)
    get_target_property(_literal_objects "${target_name}" AROS_LITERAL_OBJECT_COMPILE_TARGETS)
    if(_literal_objects AND NOT _literal_objects STREQUAL "_literal_objects-NOTFOUND")
        list(APPEND _consumers ${_literal_objects})
        # The independent -M command reads headers before the object exists.
        # Order it after the same generated inputs even for group owners.
        foreach(_object IN LISTS _literal_objects)
            get_property(_generators TARGET "${_object}"
                PROPERTY AROS_LITERAL_DEPENDENCY_GENERATE_TARGETS)
            list(APPEND _consumers ${_generators})
        endforeach()
    endif()
    set("${result}" "${_consumers}" PARENT_SCOPE)
endfunction()

function(_aros_literal_reject_control_text value label)
    foreach(character ";" "\n" "\r" "$" "@" "|" "&" "<" ">" "`")
        string(FIND "${value}" "${character}" position)
        if(NOT position EQUAL -1)
            message(FATAL_ERROR "Literal object: unsafe ${label} contains a control character")
        endif()
    endforeach()
    string(FIND "${value}" "]==]" bracket_delimiter)
    string(FIND "${value}" "]===]" extended_bracket_delimiter)
    if(NOT bracket_delimiter EQUAL -1 OR NOT extended_bracket_delimiter EQUAL -1)
        message(FATAL_ERROR "Literal object: unsafe ${label} contains a CMake serialization delimiter")
    endif()
endfunction()

function(_aros_literal_assert_regular path label executable)
    find_program(_aros_literal_test_program NAMES test PATHS /usr/bin /bin NO_DEFAULT_PATH NO_CACHE REQUIRED)
    execute_process(COMMAND "${_aros_literal_test_program}" -f "${path}" RESULT_VARIABLE result)
    if(NOT result EQUAL 0)
        message(FATAL_ERROR "Literal object: ${label} is not a regular file: ${path}")
    endif()
    if(executable)
        execute_process(COMMAND "${_aros_literal_test_program}" -x "${path}" RESULT_VARIABLE result)
        if(NOT result EQUAL 0)
            message(FATAL_ERROR "Literal object: compiler driver is not executable: ${path}")
        endif()
    endif()
endfunction()

function(_aros_literal_check_absolute_chain path label)
    set(cursor "${path}")
    while(TRUE)
        if(IS_SYMLINK "${cursor}")
            message(FATAL_ERROR "Literal object: symlink ${label} path refused: ${cursor}")
        endif()
        cmake_path(GET cursor PARENT_PATH parent)
        if(parent STREQUAL cursor)
            break()
        endif()
        set(cursor "${parent}")
    endwhile()
endfunction()

function(_aros_literal_check_root root label)
    if(NOT IS_ABSOLUTE "${root}" OR NOT IS_DIRECTORY "${root}")
        message(FATAL_ERROR "Literal object: ${label} must be an existing directory")
    endif()
    if(IS_SYMLINK "${root}")
        message(FATAL_ERROR "Literal object: symlink ${label} refused: ${root}")
    endif()
endfunction()

function(_aros_literal_check_path_chain path boundary label)
    cmake_path(IS_PREFIX boundary "${path}" NORMALIZE inside)
    if(NOT inside OR path STREQUAL boundary)
        message(FATAL_ERROR "Literal object: ${label} escapes its declared root")
    endif()
    set(cursor "${path}")
    while(NOT cursor STREQUAL boundary)
        if(IS_SYMLINK "${cursor}")
            message(FATAL_ERROR "Literal object: symlink ${label} path refused: ${cursor}")
        endif()
        if(EXISTS "${cursor}" AND NOT cursor STREQUAL path AND NOT IS_DIRECTORY "${cursor}")
            message(FATAL_ERROR "Literal object: non-directory ${label} parent: ${cursor}")
        endif()
        cmake_path(GET cursor PARENT_PATH parent)
        if(parent STREQUAL cursor)
            message(FATAL_ERROR "Literal object: invalid ${label} root boundary")
        endif()
        set(cursor "${parent}")
    endwhile()
endfunction()

function(_aros_literal_check_optional_regular path label)
    if(IS_SYMLINK "${path}")
        message(FATAL_ERROR "Literal object: symlink ${label} refused: ${path}")
    endif()
    if(EXISTS "${path}")
        _aros_literal_assert_regular("${path}" "${label}" FALSE)
    endif()
endfunction()

function(_aros_literal_check_declared_path raw source_root build_root source_directory role)
    _aros_literal_reject_control_text("${raw}" "${role} path")
    if(IS_ABSOLUTE "${raw}")
        set(path "${raw}")
    else()
        # The direct compiler invocation runs in the declaring source's
        # directory, so relative include/sysroot paths keep that Make role.
        cmake_path(ABSOLUTE_PATH raw BASE_DIRECTORY "${source_directory}"
            NORMALIZE OUTPUT_VARIABLE path)
    endif()
    cmake_path(ABSOLUTE_PATH path NORMALIZE OUTPUT_VARIABLE path)
    cmake_path(IS_PREFIX source_root "${path}" NORMALIZE in_source)
    cmake_path(IS_PREFIX build_root "${path}" NORMALIZE in_build)
    if(NOT in_source AND NOT in_build)
        message(FATAL_ERROR "Literal object: ${role} path is outside declared source/build roots: ${path}")
    endif()
    if(in_source)
        set(boundary "${source_root}")
    else()
        set(boundary "${build_root}")
    endif()
    if(path STREQUAL boundary)
        return()
    endif()
    _aros_literal_check_path_chain("${path}" "${boundary}" "${role}")
    if(EXISTS "${path}" AND NOT IS_DIRECTORY "${path}")
        message(FATAL_ERROR "Literal object: ${role} path is not a directory: ${path}")
    endif()
endfunction()

function(_aros_literal_append_set output_variable name value)
    set(text "${${output_variable}}set(${name} [==[${value}]==])\n")
    set(${output_variable} "${text}" PARENT_SCOPE)
endfunction()
