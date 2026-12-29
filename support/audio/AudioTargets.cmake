# Optional CMAKE_PROJECT_INCLUDE for the engine. Keep external providers
# outside source discovery and never fall back to host libraries.
if(NOT PROJECT_NAME STREQUAL "AROS-Engine")
    return()
endif()
include_guard(GLOBAL)
if(NOT IS_ABSOLUTE "${AROS_AUDIO_BUILD_DIR}")
    message(FATAL_ERROR "Set AROS_AUDIO_BUILD_DIR to the archive build directory")
endif()
include("${AROS_AUDIO_BUILD_DIR}/AudioProviders.cmake")
if(NOT DEFINED AROS_AUDIO_PREFIX)
    set(AROS_AUDIO_PREFIX "${AROS_AUDIO_BUILD_DIR}/usr")
endif()

function(aros_import_audio name archive headers)
    if(NOT EXISTS "${archive}" OR NOT IS_DIRECTORY "${headers}")
        message(FATAL_ERROR "Missing target audio provider ${name}: ${archive}, ${headers}")
    endif()
    add_library(AROS::${name} STATIC IMPORTED GLOBAL)
    set_target_properties(AROS::${name} PROPERTIES
        IMPORTED_LOCATION "${archive}"
        INTERFACE_INCLUDE_DIRECTORIES "${headers}"
        IMPORTED_NO_SYSTEM TRUE)
endfunction()

aros_import_audio(mpg123 "${AROS_AUDIO_BUILD_DIR}/b-${_audio_mpg}/src/libmpg123/libmpg123.a"
    "${AROS_AUDIO_PREFIX}/include")
aros_import_audio(FLAC "${AROS_AUDIO_BUILD_DIR}/b-${_audio_flac}/src/libFLAC/libFLAC.a"
    "${AROS_AUDIO_BUILD_DIR}/sources/${_audio_flac}/include")
aros_import_audio(wavpack "${AROS_AUDIO_PREFIX}/lib/libwavpack.a"
    "${AROS_AUDIO_PREFIX}/include/wavpack")
foreach(name IN ITEMS vorbisfile vorbis ogg)
    aros_import_audio(${name} "${AROS_AUDIO_PREFIX}/lib/lib${name}.a" "${AROS_AUDIO_PREFIX}/include")
endforeach()
set_property(TARGET AROS::mpg123 PROPERTY INTERFACE_LINK_LIBRARIES
    "linklibs-libm;compiler-posixc-lfa-linklib;compiler-posixc-linklib;compiler-stdcio-linklib;compiler-stdc-linklib")
