cmake_minimum_required(VERSION 3.22)
project(ConfigurePackageFixture NONE)

# Stand-ins for the compiler and the collector write their arguments into the
# file they are asked to produce.
set(_tools "${CMAKE_BINARY_DIR}/fixture-tools")
file(WRITE "${_tools}/tool.sh" [==[#!/bin/sh
output=
previous=
for argument; do
    [ "$previous" = -o ] && output=$argument
    previous=$argument
done
[ -n "$output" ] || { echo "$0 $*"; exit 0; }
printf '%s\n' "$@" >"$output"
]==])
foreach(_tool IN ITEMS clang aros-collect)
    file(COPY_FILE "${_tools}/tool.sh" "${_tools}/${_tool}")
    file(CHMOD "${_tools}/${_tool}" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE)
endforeach()
set(CMAKE_C_COMPILER "${_tools}/clang")
set(CMAKE_AR "${_tools}/clang")
set(AROS_COLLECT_BIN "${_tools}/aros-collect")
if(FIXTURE_CASE STREQUAL "gnu")
    set(AROS_TOOLCHAIN gnu)
    set(AROS_LINKER_BIN "${_tools}/x86_64-aros-ld")
    set(AROS_GNU_TARGET_COMPILE_OPTIONS -m64 -mcmodel=large)
else()
    set(AROS_LLD_BIN "${_tools}/ld.lld")
endif()
set(AROS_TARGET_CPU x86_64)
set(AROS_TARGET_TRIPLE x86_64-unknown-aros)
set(AROS_TARGET_SYSROOT "${CMAKE_BINARY_DIR}/SYS/Developer")
set(AROS_SDK_INCLUDE_DIR "${CMAKE_BINARY_DIR}/SDK/include")
set(AROS_DEVELOPER_LIB_DIR "${CMAKE_BINARY_DIR}/SYS/Developer/lib")
set(AROS_CROSS_TOOLCHAIN_BUILTINS_ARCHIVE "${_tools}/builtins.a")
include("${AROS_TEST_ENGINE_DIR}/ConfigurePackage.cmake")

set(_source "${CMAKE_BINARY_DIR}/package source")
file(WRITE "${_source}/hello.c" "int main(void) { return 0; }\n")
file(WRITE "${_source}/configure" [==[
echo "option $1"
test -z "$MAKEFLAGS" || exit 1
command -v x86_64-aros-ar || { echo "no archiver for the target"; exit 1; }
test "$1" != --broken || { echo "a needed tool is missing"; exit 1; }
$CC --version || exit 1
cat >Makefile <<EOF
all: hello boot.o boot.img list32 list64
hello: ; $CC $CFLAGS -o hello "$(dirname "$0")/hello.c" -lextra
boot.o: ; $CC --target=i386-pc-linux-gnu -Wa,--32 -c boot.c -o boot.o
boot.img: ; $CC --target=i386-pc-linux-gnu -m32 boot.o -o boot.img
list32: ; $CC -m32 -E list.h -o list32
list64: ; $CC -E list.h -o list64
install:
	mkdir -p "\$(DESTDIR)\$(bindir)"
	cp hello boot.o boot.img list32 list64 "\$(DESTDIR)\$(bindir)"
	echo "\$(PROGDIR)" >"\$(DESTDIR)\$(bindir)/progdir"
EOF
]==])

set(_bindir "${CMAKE_BINARY_DIR}/SYS/Tools")
if(FIXTURE_CASE STREQUAL "outside")
    set(_bindir "/opt/elsewhere")
elseif(FIXTURE_CASE STREQUAL "broken")
    set(_option --broken)
endif()
aros_configure_package(MMAKE_ID package TOUCH
    SOURCE_DIR "${_source}" BINARY_DIR "${CMAKE_BINARY_DIR}/gen/package"
    INSTALL_PROGDIR "/GNU/" INSTALL_TARGET install
    CONFIGURE_OPTIONS ${_option} "--prefix=/a b"
    ENVIRONMENT "CC=${AROS_CONFIGURE_CC}" "CFLAGS=-O2 -DNAME=1"
    INSTALL_OPTIONS "bindir=${_bindir}")
