# Supply the cross assembler before project() enables languages. Projects
# without ASM still receive the same prefix without having to read ASM flags.
if(DEFINED AROS_EXTERNAL_ASM_COMPILER)
    set(CMAKE_ASM_COMPILER "${AROS_EXTERNAL_ASM_COMPILER}" CACHE FILEPATH
        "Assembler selected by the AROS cross toolchain" FORCE)
endif()
if(DEFINED AROS_COMPILER_CACHE_MODE)
    # project() otherwise reimports host launchers after the cache is cleared.
    foreach(_lang C CXX ASM)
        unset(ENV{CMAKE_${_lang}_COMPILER_LAUNCHER})
    endforeach()
    include("${CMAKE_CURRENT_LIST_DIR}/CompilerCache.cmake")
endif()
