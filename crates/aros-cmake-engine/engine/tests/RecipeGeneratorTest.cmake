cmake_minimum_required(VERSION 3.22)
include("${CMAKE_CURRENT_LIST_DIR}/EngineTestTree.cmake")

# One recipe command may publish several products. It runs once, all products
# appear together, and a failing command keeps the previous files.
if(DEFINED ENV{TMPDIR} AND NOT "$ENV{TMPDIR}" STREQUAL "")
    set(_temp_root "$ENV{TMPDIR}")
else()
    set(_temp_root "/tmp")
endif()
string(RANDOM LENGTH 16 ALPHABET 0123456789abcdef _suffix)
set(_root "${_temp_root}/aros recipe generator ${_suffix}")
set(_source "${_root}/source")
get_filename_component(_engine "${CMAKE_CURRENT_LIST_DIR}/.." ABSOLUTE)

file(WRITE "${_source}/package/lib/helper.py" "NAME = 'helper'\n")
file(WRITE "${_source}/package/input.txt" "one\n")
file(WRITE "${_source}/package/pair.py" [=[
import pathlib
import sys
import helper

header, source, value = sys.argv[1:]
text = pathlib.Path(value).read_text().strip()
pathlib.Path(header).write_text(f"{helper.NAME} {text} header\n")
if text == "FAIL":
    raise SystemExit(3)
if text != "SHORT":
    pathlib.Path(source).write_text(f"{helper.NAME} {text} source\n")
]=])
file(WRITE "${_source}/package/print.py" "import sys\nprint(sys.argv[1])\n")
file(WRITE "${_source}/package/env.py"
    "import os, pathlib, sys\npathlib.Path(sys.argv[1]).write_text(os.environ['LEVEL'] + chr(10))\n")
file(WRITE "${_source}/package/scan.l" "%option noyywrap\n%%\n. return 1;\n%%\n")
file(WRITE "${_source}/package/parse.y" [=[
%{
int yylex(void);
void yyerror(const char *text);
%}
%token WORD
%%
input: WORD;
]=])
file(WRITE "${_source}/make.sh" [=[
set -e
echo run >>"$3/runs"
for name in a b; do
    "$2" -c "print('$name')" >"$1/$name.txt"
done
if [ -n "$4" ]; then mkdir "$1/$4"; echo extra >"$1/$4/c.txt"; fi
]=])
file(WRITE "${_source}/CMakeLists.txt" [=[
cmake_minimum_required(VERSION 3.22)
project(RecipeGeneratorFixture NONE)
include("${ENGINE}/PythonGenerators.cmake")
set(_stamp "${CMAKE_BINARY_DIR}/ready.stamp")
file(TOUCH "${_stamp}")
add_custom_target(fetch DEPENDS "${_stamp}")
set_property(TARGET fetch PROPERTY AROS_FETCH_DESTINATION
    "${CMAKE_SOURCE_DIR}/package")
set_property(TARGET fetch PROPERTY AROS_FETCH_COMPLETION_STAMP "${_stamp}")
set(_port "${CMAKE_SOURCE_DIR}/package")
aros_generate_python_outputs(
    OWNER recipe
    SOURCE_ROOT "${_port}"
    BUILD_ROOT "${CMAKE_BINARY_DIR}/gen/recipe"
    FETCH_TARGET fetch
    REQUIRE_FLEX_BISON
    DRIVER_SCRIPT "${DRIVER}"
    LOCAL_INPUTS "${CMAKE_SOURCE_DIR}/package/input.txt"
    JOB
        SCRIPT pair.py
        OUTPUT pair.h
        SIBLINGS sub/pair.c
        ARGUMENTS "--python-path=${_port}/lib" python "@PRODUCT@/pair.h"
            "@PRODUCT@/sub/pair.c" "${_port}/input.txt"
    JOB
        SCRIPT print.py
        OUTPUT out.txt
        DEPENDS_ON_OUTPUTS sub/pair.c
        ARGUMENTS --stdout python "two words"
    JOB
        LOCAL_SCRIPT
        SCRIPT "${CMAKE_SOURCE_DIR}/make.sh"
        OUTPUT many/a.txt
        SIBLINGS many/b.txt
        ARGUMENTS --tree=many/more sh "@PRODUCT@/many" "@PYTHON@"
            "${CMAKE_BINARY_DIR}" more
    JOB
        LOCAL_SCRIPT
        SCRIPT "${CMAKE_SOURCE_DIR}/make.sh"
        OUTPUT rev.h
        ARGUMENTS --stdout text "#define REV \"\""
    JOB
        SCRIPT env.py
        OUTPUT level.txt
        ARGUMENTS --env=LEVEL=7 python "@PRODUCT@/level.txt"
    JOB
        SCRIPT input.txt
        OUTPUT copy.txt
        ARGUMENTS --stdout copy "${_port}/input.txt"
    JOB
        SCRIPT input.txt
        OUTPUT insert.h
        ARGUMENTS "--insert=^enum%n#undef G%n#endif" --stdout printf "int enum%nenum A%n"
    JOB
        SCRIPT input.txt
        OUTPUT version.c
        ARGUMENTS --stdout printf "#define V %s%n#define P %%%n" 42
    JOB
        SCRIPT scan.l
        OUTPUT sub/scan.c
        ARGUMENTS flex -o "@PRODUCT@/sub/scan.c" "${_port}/scan.l"
    JOB
        SCRIPT parse.y
        OUTPUT sub/parse.c
        SIBLINGS sub/parse.h
        ARGUMENTS bison -o "@PRODUCT@/sub/parse.c"
            "--defines=@PRODUCT@/sub/parse.h" "${_port}/parse.y")
]=])

function(_run label expected)
    execute_process(COMMAND ${ARGN}
        RESULT_VARIABLE _result OUTPUT_VARIABLE _out ERROR_VARIABLE _err)
    if((expected STREQUAL "" AND NOT _result EQUAL 0) OR
       (NOT expected STREQUAL "" AND
        (_result EQUAL 0 OR NOT "${_out}${_err}" MATCHES "${expected}")))
        message(FATAL_ERROR "${label}: unexpected result ${_result}\n${_out}\n${_err}")
    endif()
endfunction()
function(_expect file text)
    file(READ "${_root}/build/gen/recipe/${file}" _actual)
    if(NOT _actual STREQUAL "${text}\n")
        message(FATAL_ERROR "${file} contains '${_actual}', expected '${text}'")
    endif()
endfunction()

set(_configure "${CMAKE_COMMAND}" -S "${_source}" -G Ninja "-DENGINE=${_engine}"
    "-DAROS_SOURCE_DIR=${_source}" "-DAROS_RUST_TOOLS_DIR=${AROS_TEST_TOOLS_DIR}"
    ${AROS_TEST_TOOL_ARGS})
set(_build "${CMAKE_COMMAND}" --build "${_root}/build" --target recipe)
_run(configure "" ${_configure} -B "${_root}/build" "-DDRIVER=${_engine}/generators/recipe.py")
_run(build "" ${_build})
_expect(pair.h "helper one header")
_expect(sub/pair.c "helper one source")
_expect(out.txt "two words")
_expect(insert.h "int enum\n#undef G\n#endif\nenum A")
_expect(many/a.txt "a")
_expect(many/b.txt "b")
_expect(many/more/c.txt "extra")
_expect(rev.h "#define REV \"\"")
_expect(level.txt "7")
_expect(copy.txt "one")
_expect(version.c "#define V 42\n#define P %")
# Flex and Bison products name their relative path, never the staging one.
foreach(_product IN ITEMS sub/scan.c sub/parse.c sub/parse.h)
    file(READ "${_root}/build/gen/recipe/${_product}" _text)
    if(_text STREQUAL "" OR _text MATCHES "generator-work")
        message(FATAL_ERROR "${_product} is empty or names the staging directory")
    endif()
endforeach()
file(READ "${_root}/build/runs" _runs)
if(NOT _runs STREQUAL "run\n")
    message(FATAL_ERROR "a command with two products ran more than once: ${_runs}")
endif()

# A lost sibling is made again, and a failed or incomplete run changes nothing.
file(REMOVE "${_root}/build/gen/recipe/many/b.txt")
_run(restore "" ${_build})
_expect(many/b.txt "b")
foreach(_bad IN ITEMS "FAIL|exited with status 3" "SHORT|did not create sub/pair.c")
    string(REPLACE "|" ";" _bad "${_bad}")
    list(GET _bad 0 _value)
    list(GET _bad 1 _message)
    execute_process(COMMAND "${CMAKE_COMMAND}" -E sleep 1)
    file(WRITE "${_source}/package/input.txt" "${_value}\n")
    _run("${_value}" "${_message}" ${_build})
    _expect(pair.h "helper one header")
    _expect(sub/pair.c "helper one source")
endforeach()

_run(driver "SIBLINGS requires the recipe driver"
    ${_configure} -B "${_root}/other" "-DDRIVER=${_source}/make.sh")

file(REMOVE_RECURSE "${_root}")
message(STATUS "recipe generator test passed")
