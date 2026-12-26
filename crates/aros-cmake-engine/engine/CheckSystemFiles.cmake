# Fails when a program did not make what its recipe promises.
# PATHS holds the files and directories, separated by `|`.
string(REPLACE "|" ";" _paths "${PATHS}")
foreach(_path IN LISTS _paths)
    if(NOT EXISTS "${_path}")
        message(FATAL_ERROR "the recipe did not make ${_path}")
    endif()
endforeach()
