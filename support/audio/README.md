# External CUE audio libraries

This opt-in recipe supplies the six target archives named by the native
DiskImage CUE rule. The transpiler continues to use its normal imported
library resolution. No codecs are downloaded or enabled by default.

Use zsh, Ninja, a prepared AROS SDK and a CMake that implements author
diagnostics including non-target directives (qualified with 4.5.1).
Extract libogg 1.3.6, libvorbis 1.3.7, wavpack 5.8.1, flac 1.5.0 and
mpg123 1.33.3 under a trusted source directory. Use the original release
directory names. The supplied cross toolchain must search the build
directory's usr prefix for target headers and libraries, including Ogg.
Keep host libraries out of the CMake library and package search.

```sh
support/audio/build-audio-archives.zsh "$sources" "$output" "$toolchain"
```

Use a new absolute output path. The recipe stages the inputs before
changing any CMake files. It handles the simple directory directives in
these versions, inherited before target creation, including plain include
paths, compiler options and -D definitions. It is not a general CMake
parser. Check source lists, ordering and per-target flags again on any
version change. Nested projects keep the original paths to external
sources for reproducible compiler diagnostics.

Add these arguments to the AROS engine configuration for the same SDK.

```sh
-DCMAKE_PROJECT_INCLUDE="$checkout/support/audio/AudioTargets.cmake" \
-DAROS_AUDIO_BUILD_DIR="$output"
```

The optional AROS_AUDIO_PREFIX selects a moved installation of Ogg,
Vorbis and WavPack (default `$output/usr`). FLAC and mpg123 remain
build-tree dependencies. Keep the output directory including staged
headers and AudioProviders.cmake. Build workbench-devs-diskimage-cue.
Missing providers fail configuration. The AROS tree must independently
declare the correct CUE sources.

For qualification require clean author, deprecation, installation and
compiler diagnostics. Compare all compiler commands after normalizing
build and staged source roots. Check all six archive digests and CUE
against the same SDK reference. Reinstall under an alternate prefix,
move it with both old prefixes absent, and link CMake and static pkg-config
consumers with prefix guessing disabled. Verify the archive paths,
identical output and absence of undefined symbols. Test nested libdir and
includedir separately. A link check does not exercise audio playback.
