# The early boot files that a recipe makes with a hand-written rule.
#
# `%link_kickstart` has a counterpart without a macro: a board whose firmware
# starts one flat image links the same kernel objects into a final ELF with its
# own linker script, for example `$(OSGENDIR)/boot/core.elf` in
# arch/aarch64-native/kernel/mmakefile.src. The transpiler reads these rules
# and the board modules take the result from aros_get_core_link().

include_guard(GLOBAL)
include(CMakeParseArguments)
include("${CMAKE_CURRENT_LIST_DIR}/TargetTools.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/KickstartObjects.cmake")

# _aros_core_external_object(<out-path> <out-problem> <directory> <runtime-name>)
#
# A kernel object from another build of the same source, `kernel_resource.o` for
# kernel.resource. It must be a relocatable ELF object of the target CPU.
function(_aros_core_external_object out_path out_problem directory runtime_name)
    get_filename_component(_directory "${directory}" ABSOLUTE BASE_DIR "${CMAKE_BINARY_DIR}")
    string(REPLACE "." "_" _name "${runtime_name}")
    set(_path "${_directory}/${_name}.o")
    set(${out_path} "${_path}" PARENT_SCOPE)
    set(${out_problem} "" PARENT_SCOPE)
    if(NOT EXISTS "${_path}")
        set(${out_problem} "missing kernel object ${_path}" PARENT_SCOPE)
        return()
    endif()
    # Class, byte order, type and machine of an ELF header.
    if(AROS_TARGET_CPU STREQUAL "aarch64")
        set(_expected "0201 0100b700")
    elseif(AROS_TARGET_CPU STREQUAL "riscv64")
        set(_expected "0201 0100f300")
    elseif(AROS_TARGET_CPU STREQUAL "arm")
        set(_expected "0101 01002800")
    elseif(AROS_TARGET_CPU STREQUAL "riscv")
        set(_expected "0101 0100f300")
    else()
        set(${out_problem} "external kernel objects are not supported for ${AROS_TARGET_CPU}"
            PARENT_SCOPE)
        return()
    endif()
    file(READ "${_path}" _header LIMIT 20 HEX)
    string(LENGTH "${_header}" _length)
    if(_length EQUAL 40)
        string(SUBSTRING "${_header}" 0 8 _magic)
        string(SUBSTRING "${_header}" 8 4 _ident)
        string(SUBSTRING "${_header}" 32 8 _kind)
    endif()
    if(NOT _length EQUAL 40 OR NOT _magic STREQUAL "7f454c46" OR
       NOT "${_ident} ${_kind}" STREQUAL "${_expected}")
        set(${out_problem} "not a relocatable ${AROS_TARGET_CPU} object: ${_path}" PARENT_SCOPE)
    endif()
endfunction()

# aros_link_core(NAME <metatarget> OUTPUT <elf> SCRIPT <linker script>
#     MODULES <target>... MEMBER_NAMES <runtime name>... [USELIBS <name>...]
#     [OPTIONS <option>...] [STRIP <option>...] [COMPILER_LIBS] [INCOMPLETE]
#     [ARCH <directory>] [RECIPE_DIRECTORY <directory>])
#
# Writes <elf>, its unstripped twin <name>.debug.elf and <name>.map. A core that
# cannot be linked gets no rule, and aros_get_core_link() says why.
function(aros_link_core)
    cmake_parse_arguments(ARG "COMPILER_LIBS;INCOMPLETE"
        "NAME;OUTPUT;ARCH;SCRIPT;RECIPE_DIRECTORY"
        "MODULES;MEMBER_NAMES;USELIBS;OPTIONS;STRIP" ${ARGN})
    aros_package_arch_matches(_arch_ok "${ARG_ARCH}")
    # A native build contract links its core itself.
    if(NOT _arch_ok OR AROS_NATIVE_BUILD_CONTRACT_VALIDATED)
        return()
    endif()
    if(NOT ARG_NAME OR NOT ARG_OUTPUT OR NOT ARG_SCRIPT OR NOT ARG_MODULES)
        message(FATAL_ERROR "aros_link_core: NAME, OUTPUT, SCRIPT and MODULES are required")
    endif()

    set(_problems "")
    if(ARG_INCOMPLETE)
        list(APPEND _problems "the recipe names a kernel object without a target")
    endif()
    if(NOT EXISTS "${ARG_SCRIPT}")
        list(APPEND _problems "missing linker script ${ARG_SCRIPT}")
    endif()
    aros_target_linker(_linker)
    aros_find_target_tool(AROS_CORE_STRIP strip strip)
    if(NOT _linker)
        list(APPEND _problems "the target linker was not found")
    endif()
    if(ARG_STRIP AND NOT AROS_CORE_STRIP)
        list(APPEND _problems "strip was not found")
    endif()

    # The board modules name this directory. One build has one board.
    set(_external "${AROS_RPI_CORE_KOBJ_DIR}")
    set(_objects "")
    foreach(_module _runtime_name IN ZIP_LISTS ARG_MODULES ARG_MEMBER_NAMES)
        if(_external)
            _aros_core_external_object(_object _problem "${_external}" "${_runtime_name}")
            if(_problem)
                list(APPEND _problems "${_problem}")
            endif()
        else()
            # The loadable module is no substitute: it carries the default link
            # set and keeps its library bases global.
            get_property(_reusable GLOBAL PROPERTY "AROS_KICKSTART_OBJECTS_${_module}")
            if(NOT _reusable OR NOT TARGET "${_reusable}")
                list(APPEND _problems "${_module} has no reusable objects for ${_runtime_name}")
                continue()
            endif()
            aros_kickstart_member_object(_object "${_module}")
        endif()
        list(APPEND _objects "${_object}")
    endforeach()

    # The bootstrap moves the kernel and needs its relocations. The AROS patch of
    # the GNU linker for arm always writes them (elf_aros_final_link), so the
    # recipes of arm do not ask for them. lld has to be asked.
    if(AROS_TARGET_CPU STREQUAL "arm" AND NOT AROS_TOOLCHAIN STREQUAL "gnu")
        list(APPEND ARG_OPTIONS --emit-relocs)
        list(REMOVE_DUPLICATES ARG_OPTIONS)
    endif()

    _aros_kickstart_archive_map(_by_name)
    if(ARG_COMPILER_LIBS AND AROS_TARGET_CPU STREQUAL "arm")
        list(APPEND ARG_USELIBS aeabi)
    endif()
    set(_archives "")
    set(_archive_targets "")
    foreach(_library IN LISTS ARG_USELIBS)
        list(FIND _by_name "${_library}" _index)
        if(_index LESS 0)
            list(APPEND _problems "no archive for -l${_library}")
            continue()
        endif()
        math(EXPR _index "${_index} + 1")
        list(GET _by_name ${_index} _archive)
        list(APPEND _archives "$<TARGET_FILE:${_archive}>")
        list(APPEND _archive_targets "${_archive}")
    endforeach()
    if(ARG_COMPILER_LIBS)
        separate_arguments(_flags NATIVE_COMMAND "${CMAKE_C_FLAGS}")
        execute_process(
            COMMAND "${CMAKE_C_COMPILER}" ${_flags} -print-libgcc-file-name
            OUTPUT_VARIABLE _runtime OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
        if(EXISTS "${_runtime}")
            list(APPEND _archives "${_runtime}")
        endif()
    endif()

    if(_problems)
        list(JOIN _problems "; " _text)
        message(STATUS "🧩 ${ARG_NAME}: no kernel link: ${_text}")
        set_property(GLOBAL PROPERTY AROS_CORE_LINK_PROBLEM "${_text}")
        return()
    endif()

    get_filename_component(_directory "${ARG_OUTPUT}" DIRECTORY)
    get_filename_component(_name "${ARG_OUTPUT}" NAME_WLE)
    set(_debug "${_directory}/${_name}.debug.elf")
    set(_map "${_directory}/${_name}.map")
    set(_strip "")
    if(ARG_STRIP)
        set(_strip COMMAND "${AROS_CORE_STRIP}" ${ARG_STRIP} "${ARG_OUTPUT}")
    endif()
    add_custom_command(
        OUTPUT "${ARG_OUTPUT}" "${_debug}" "${_map}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${_directory}"
        COMMAND "${_linker}" ${ARG_OPTIONS} -Map "${_map}" -T "${ARG_SCRIPT}"
                -o "${_debug}" ${_objects} ${_archives}
        COMMAND "${CMAKE_COMMAND}" -E copy "${_debug}" "${ARG_OUTPUT}"
        ${_strip}
        DEPENDS ${_objects} ${_archive_targets} "${ARG_SCRIPT}"
        COMMENT "Kernel link ${ARG_NAME} -> ${ARG_OUTPUT}"
        VERBATIM
        COMMAND_EXPAND_LISTS)
    add_custom_target("${ARG_NAME}-core" DEPENDS "${ARG_OUTPUT}")
    if(TARGET "${ARG_NAME}")
        add_dependencies("${ARG_NAME}" "${ARG_NAME}-core")
    endif()
    set_property(GLOBAL PROPERTY AROS_CORE_LINK_TARGET "${ARG_NAME}-core")
    set_property(GLOBAL PROPERTY AROS_CORE_LINK_ELF "${ARG_OUTPUT}")
    set_property(GLOBAL PROPERTY AROS_CORE_LINK_DEBUG_ELF "${_debug}")
    set_property(GLOBAL PROPERTY AROS_CORE_LINK_MAP "${_map}")
endfunction()

# aros_get_core_link(<prefix>)
#
# Sets <prefix>_TARGET, _ELF, _DEBUG_ELF and _MAP, or <prefix>_PROBLEM when this
# configuration has no kernel link.
function(aros_get_core_link prefix)
    foreach(_key IN ITEMS TARGET ELF DEBUG_ELF MAP PROBLEM)
        get_property(_value GLOBAL PROPERTY "AROS_CORE_LINK_${_key}")
        set(_${_key} "${_value}")
    endforeach()
    if(NOT _TARGET AND NOT _PROBLEM)
        set(_PROBLEM "no recipe of this target links a kernel")
    endif()
    foreach(_key IN ITEMS TARGET ELF DEBUG_ELF MAP PROBLEM)
        set(${prefix}_${_key} "${_${_key}}" PARENT_SCOPE)
    endforeach()
endfunction()

# aros_recipe_text(OUTPUT <file> ARCH <directory> LINES <line>...)
#
# A text file that stands in full in its recipe. Recorded for the board module
# that stages it.
function(aros_recipe_text)
    cmake_parse_arguments(ARG "" "OUTPUT;ARCH" "LINES" ${ARGN})
    aros_package_arch_matches(_arch_ok "${ARG_ARCH}")
    if(_arch_ok)
        list(JOIN ARG_LINES "\n" _text)
        set_property(GLOBAL PROPERTY "AROS_RECIPE_TEXT_${ARG_OUTPUT}" "${_text}\n")
    endif()
endfunction()

# aros_get_recipe_text(<out-var> <file>)
function(aros_get_recipe_text out_var file)
    get_property(_text GLOBAL PROPERTY "AROS_RECIPE_TEXT_${file}")
    set(${out_var} "${_text}" PARENT_SCOPE)
endfunction()
