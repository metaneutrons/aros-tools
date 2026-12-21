# Nested projects choose their languages in project() or enable_language().
# Seed optional cross compilers and flags before either operation, including
# on reconfiguration when the parent toolchain flags have changed.
foreach(_lang IN ITEMS CXX ASM)
    if(DEFINED AROS_EXTERNAL_${_lang}_COMPILER)
        set(CMAKE_${_lang}_COMPILER "${AROS_EXTERNAL_${_lang}_COMPILER}" CACHE FILEPATH
            "${_lang} compiler selected by the AROS cross toolchain" FORCE)
    endif()
    if(DEFINED AROS_EXTERNAL_${_lang}_FLAGS)
        set(CMAKE_${_lang}_FLAGS "${AROS_EXTERNAL_${_lang}_FLAGS}" CACHE STRING
            "${_lang} flags selected by the AROS cross toolchain" FORCE)
    endif()
endforeach()
if(DEFINED AROS_COMPILER_CACHE_MODE)
    # project() otherwise reimports host launchers after the cache is cleared.
    foreach(_lang C CXX ASM)
        unset(ENV{CMAKE_${_lang}_COMPILER_LAUNCHER})
    endforeach()
    include("${CMAKE_CURRENT_LIST_DIR}/CompilerCache.cmake")
endif()
