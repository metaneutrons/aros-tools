#!/bin/zsh
# 2026-12-16. Standalone AROS CUE archive qualification.
# Arguments: prepared source root, empty output directory, cross toolchain.
set -eu
if (( $# != 3 )); then
    print -u2 "Usage: $0 SOURCE_ROOT OUTPUT_DIR TOOLCHAIN"
    exit 2
fi
typeset -r recipe_dir=${0:A:h}
typeset -r sources=${1:A} output=${2:A} toolchain=${3:A}
mkdir -p "$output"
cd "$output"
if [[ -e sources || -e usr || -e AudioProviders.cmake ]]; then
    print -u2 "Expected a new audio build directory at $output"
    exit 1
fi

# Both configure and compilation must be warning-free. Keep full diagnostics
# for types such as unused-cli that CMake cannot promote to errors.
run_checked() {
    local logfile=$1
    shift
    if ! "$@" >&! "$logfile"; then
        cat "$logfile" >&2
        return 1
    fi
    if grep -Ei 'CMake Warning|(^|[[:space:]])warning( [^:]*)?:' "$logfile" >&2; then
        return 1
    else
        [[ $? -eq 1 ]]
    fi
}

build_archive() {
    local src=$1 target=$2
    shift 2
    local build="b-${src%%/*}"
    if [[ -e "$build" ]]; then
        print -u2 "Use a fresh build directory for $build"
        return 1
    fi
    local input="$output/sources/$src"
    run_checked "$build.prepare.log" cmake -DSOURCE="$sources/${src%%/*}" \
        -DSTAGE="$output/sources/${src%%/*}" -DPROJECT_ROOT="$input" \
        -DINSTALL_TARGET="$target" -P "$recipe_dir/prepare-audio-install.cmake"
    run_checked "$build.configure.log" cmake -S "$input" -B "$build" -G Ninja \
        -Werror=author -Werror=install-absolute-destination -Werror=deprecated \
        -DCMAKE_TOOLCHAIN_FILE="$toolchain" -DCMAKE_POLICY_VERSION_MINIMUM=3.10 \
        -DCMAKE_INSTALL_PREFIX="$output/usr" -DBUILD_SHARED_LIBS=OFF \
        -DCMAKE_COMPILE_WARNING_AS_ERROR=ON -DCMAKE_EXPORT_COMPILE_COMMANDS=ON "$@"
    # Older CMake releases may silently ignore unknown -Werror categories.
    local policy
    for policy in AUTHOR DEPRECATED INSTALL_ABSOLUTE_DESTINATION NON_TARGET_DIRECTIVE; do
        if ! grep -Eq "^CMAKE_DIAGNOSTIC_INIT:INTERNAL=.*CMD_${policy}=SEND_ERROR(;|$)" "$build/CMakeCache.txt"; then
            print -u2 "Missing mandatory CMake error policy $policy for $src"
            return 1
        fi
    done
    run_checked "$build.build.log" cmake --build "$build" -j6 --target "$target" -- -k 0
}

# Keep optional cache entries with the declarations that consume them.
unset CFLAGS CXXFLAGS
build_archive libogg-1.3.6 install -DBUILD_TESTING=OFF
build_archive libvorbis-1.3.7 install
build_archive wavpack-5.8.1 install -DBUILD_TESTING=OFF -DWAVPACK_ENABLE_THREADS=OFF
typeset -r flac=flac-1.5.0 mpg=mpg123-1.33.3
build_archive "$flac" FLAC -DBUILD_TESTING=OFF -DCMAKE_BUILD_TYPE=Release \
    -DBUILD_CXXLIBS=OFF -DBUILD_PROGRAMS=OFF -DBUILD_EXAMPLES=OFF -DBUILD_DOCS=OFF \
    -DWITH_STACK_PROTECTOR=OFF -DHAVE_STACK_PROTECTOR_FLAG=OFF -DHAVE_LIBSSP=OFF
CFLAGS=-D_GNU_SOURCE build_archive "$mpg/ports/cmake" libmpg123 -DHAVE_STRERROR_L=OFF

# Export build-only providers after all five checks have succeeded.
print -r -- "set(_audio_flac $flac)
set(_audio_mpg $mpg)" > AudioProviders.cmake
