# Closed host profiles for the GRUB builder and its runner. Both sides read the
# same table, so the runner still verifies every tool independently of the
# generated contract, and a new host is described in one place only.
include_guard(GLOBAL)

# _aros_grub_host_profile(<system> <machine>)
#
# Sets _AROS_GRUB_HOST_SUPPORTED and, for a supported host:
#   _AROS_GRUB_HOST_ID              manifest suffix ("" for the Darwin lane)
#   _AROS_GRUB_HOST_TOOLS           "<contract variable>|<absolute path>" items
#   _AROS_GRUB_HOST_PATH_ENTRIES    closed PATH handed to configure and make
#   _AROS_GRUB_HOST_XZ_PREFIX       prefix of the liblzma development files
#   _AROS_GRUB_HOST_XZ_FILES        files that must exist below that prefix
#   _AROS_GRUB_HOST_XZ_PKGCONFIG    directory holding liblzma.pc
#   _AROS_GRUB_HOST_CPPFLAGS/_LDFLAGS
#   _AROS_GRUB_HOST_TRIPLE          configure --build/--host value
#   _AROS_GRUB_HOST_CONFIGURE_ARGS  switches that pin host-only autodetection
#   _AROS_GRUB_HOST_EXTRA_FILES     installed files beyond the Darwin lane's
#   _AROS_GRUB_HOST_BINARY_FORMAT   file(1) patterns of a native program
#   _AROS_GRUB_HOST_LINKAGE_ARGS    arguments of GB_OTOOL that list libraries
#   _AROS_GRUB_HOST_LINKAGE_PATTERN pattern proving the liblzma dependency
function(_aros_grub_host_profile system machine)
    set(_supported TRUE)
    set(_id "")
    set(_configure_args "")
    set(_extra_files 0)
    if(system STREQUAL "Darwin" AND machine MATCHES "^(arm64|aarch64)$")
        set(_brew "/opt/homebrew/opt")
        set(_tools
            "GB_HOST_CC|/usr/bin/cc"
            "GB_HOST_CXX|/usr/bin/c++"
            "GB_PATCH_TOOL|/usr/bin/patch"
            "GB_MAKE|/usr/bin/make"
            "GB_FILE|/usr/bin/file"
            "GB_OTOOL|/usr/bin/otool"
            "GB_INSTALL_TOOL|${_brew}/coreutils/bin/ginstall"
            "GB_MKDIR_TOOL|${_brew}/coreutils/bin/gmkdir"
            "GB_AWK|${_brew}/gawk/bin/gawk"
            "GB_PKG_CONFIG|${_brew}/pkgconf/bin/pkg-config"
            "GB_YACC|/usr/bin/bison"
            "GB_LEX|/usr/bin/flex"
            "GB_MAKEINFO|${_brew}/texinfo/bin/makeinfo"
            "GB_SED|${_brew}/gnu-sed/bin/gsed"
            "GB_MSGFMT|${_brew}/gettext/bin/msgfmt"
            "GB_MSGMERGE|${_brew}/gettext/bin/msgmerge"
            "GB_XGETTEXT|${_brew}/gettext/bin/xgettext"
            "GB_AR|/usr/bin/ar"
            "GB_RANLIB|/usr/bin/ranlib"
            "GB_NM|/usr/bin/nm"
            "GB_CMP|/usr/bin/cmp"
            "GB_GREP|/usr/bin/grep"
            "GB_TARGET_CLANG|${_brew}/llvm/bin/clang"
            "GB_TARGET_LD|${_brew}/lld/bin/ld.lld"
            "GB_TARGET_OBJCOPY|${_brew}/llvm/bin/llvm-objcopy"
            "GB_TARGET_RANLIB|${_brew}/llvm/bin/llvm-ranlib"
            "GB_TARGET_NM|${_brew}/llvm/bin/llvm-nm"
            "GB_TARGET_STRIP|${_brew}/llvm/bin/llvm-strip")
        set(_path
            "${_brew}/gettext/bin" "${_brew}/texinfo/bin" "${_brew}/gawk/bin"
            "${_brew}/pkgconf/bin" "${_brew}/gnu-sed/bin"
            "${_brew}/coreutils/bin" "${_brew}/llvm/bin" "${_brew}/lld/bin"
            "/usr/bin" "/bin" "/usr/sbin" "/sbin")
        set(_xz_prefix "${_brew}/xz")
        set(_xz_files include/lzma.h lib/liblzma.dylib lib/pkgconfig/liblzma.pc)
        set(_xz_pkgconfig "${_xz_prefix}/lib/pkgconfig")
        set(_cppflags "-I${_xz_prefix}/include")
        set(_ldflags "-L${_xz_prefix}/lib")
        set(_triple "arm64-apple-darwin")
        set(_format "Mach-O" "arm64")
        set(_linkage_args "-L")
        set(_linkage_pattern "/opt/homebrew/opt/xz/lib/liblzma")
    elseif(system STREQUAL "Linux" AND machine MATCHES "^(x86_64|aarch64)$")
        # Distribution packages install below /usr. GRUB's host programs link
        # the system liblzma, so no private include or library path is needed.
        set(_id "linux")
        set(_tools
            "GB_HOST_CC|/usr/bin/cc"
            "GB_HOST_CXX|/usr/bin/c++"
            "GB_PATCH_TOOL|/usr/bin/patch"
            "GB_MAKE|/usr/bin/make"
            "GB_FILE|/usr/bin/file"
            "GB_OTOOL|/usr/bin/readelf"
            "GB_INSTALL_TOOL|/usr/bin/install"
            "GB_MKDIR_TOOL|/usr/bin/mkdir"
            "GB_AWK|/usr/bin/gawk"
            "GB_PKG_CONFIG|/usr/bin/pkg-config"
            "GB_YACC|/usr/bin/bison"
            "GB_LEX|/usr/bin/flex"
            "GB_MAKEINFO|/usr/bin/makeinfo"
            "GB_SED|/usr/bin/sed"
            "GB_MSGFMT|/usr/bin/msgfmt"
            "GB_MSGMERGE|/usr/bin/msgmerge"
            "GB_XGETTEXT|/usr/bin/xgettext"
            "GB_AR|/usr/bin/ar"
            "GB_RANLIB|/usr/bin/ranlib"
            "GB_NM|/usr/bin/nm"
            "GB_CMP|/usr/bin/cmp"
            "GB_GREP|/usr/bin/grep"
            "GB_TARGET_CLANG|/usr/bin/clang"
            "GB_TARGET_LD|/usr/bin/ld.lld"
            "GB_TARGET_OBJCOPY|/usr/bin/llvm-objcopy"
            "GB_TARGET_RANLIB|/usr/bin/llvm-ranlib"
            "GB_TARGET_NM|/usr/bin/llvm-nm"
            "GB_TARGET_STRIP|/usr/bin/llvm-strip")
        set(_path "/usr/bin" "/bin" "/usr/sbin" "/sbin")
        set(_xz_prefix "/usr")
        set(_xz_library "lib")
        if(EXISTS "/usr/lib/${machine}-linux-gnu/liblzma.so")
            set(_xz_library "lib/${machine}-linux-gnu")
        elseif(EXISTS "/usr/lib64/liblzma.so" AND NOT EXISTS "/usr/lib/liblzma.so")
            set(_xz_library "lib64")
        endif()
        set(_xz_files include/lzma.h "${_xz_library}/liblzma.so"
            "${_xz_library}/pkgconfig/liblzma.pc")
        set(_xz_pkgconfig "/usr/${_xz_library}/pkgconfig")
        set(_cppflags "")
        set(_ldflags "")
        if(machine STREQUAL "x86_64")
            set(_triple "x86_64-pc-linux-gnu")
            set(_format "ELF 64-bit" "x86-64")
        else()
            set(_triple "aarch64-unknown-linux-gnu")
            set(_format "ELF 64-bit" "aarch64")
        endif()
        # These programs and the message catalogs appear only when their
        # libraries and tools happen to be installed. Without the switches the
        # product set would depend on the build machine.
        set(_configure_args --disable-nls --disable-grub-protect
            --disable-grub-mount --disable-device-mapper
            --disable-libzfs --disable-grub-emu-sdl2 --disable-grub-emu-sdl)
        # 10_linux and 20_linux_xen take the place of 10_xnu.
        set(_extra_files 1)
        set(_linkage_args "-d")
        set(_linkage_pattern "\\[liblzma\\.so")
    else()
        set(_supported FALSE)
    endif()
    set(_AROS_GRUB_HOST_SUPPORTED "${_supported}" PARENT_SCOPE)
    foreach(_pair IN ITEMS ID/_id TOOLS/_tools PATH_ENTRIES/_path
            XZ_PREFIX/_xz_prefix XZ_FILES/_xz_files XZ_PKGCONFIG/_xz_pkgconfig
            CPPFLAGS/_cppflags LDFLAGS/_ldflags TRIPLE/_triple
            CONFIGURE_ARGS/_configure_args EXTRA_FILES/_extra_files
            BINARY_FORMAT/_format
            LINKAGE_ARGS/_linkage_args LINKAGE_PATTERN/_linkage_pattern)
        string(REPLACE "/" ";" _parts "${_pair}")
        list(GET _parts 0 _name)
        list(GET _parts 1 _variable)
        if(_supported)
            set(_AROS_GRUB_HOST_${_name} "${${_variable}}" PARENT_SCOPE)
        else()
            set(_AROS_GRUB_HOST_${_name} "" PARENT_SCOPE)
        endif()
    endforeach()
endfunction()

# Every tool and development file of the current profile that is not installed.
function(_aros_grub_host_missing output)
    set(_missing "")
    foreach(_item IN LISTS _AROS_GRUB_HOST_TOOLS)
        string(REGEX REPLACE "^[^|]*\\|" "" _path "${_item}")
        if(NOT EXISTS "${_path}" OR IS_DIRECTORY "${_path}")
            list(APPEND _missing "${_path}")
        endif()
    endforeach()
    foreach(_file IN LISTS _AROS_GRUB_HOST_XZ_FILES)
        if(NOT EXISTS "${_AROS_GRUB_HOST_XZ_PREFIX}/${_file}")
            list(APPEND _missing "${_AROS_GRUB_HOST_XZ_PREFIX}/${_file}")
        endif()
    endforeach()
    set(${output} "${_missing}" PARENT_SCOPE)
endfunction()
