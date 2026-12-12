cmake_minimum_required(VERSION 3.22)

# Build-time implementation of MetaMake's %copy_dir_recursive primitive.
#
# The legacy cpy-dir-rec.py script overlays rather than cleans destinations,
# copies only changed files, and always filters build/control metadata.  Keep
# those semantics here so independent recursive-copy declarations can safely
# target nested destination trees in the same parallel build.
foreach(_aros_copy_dir_var IN ITEMS
        AROS_COPY_DIR_SOURCE
        AROS_COPY_DIR_DESTINATION
        AROS_COPY_DIR_STAMP)
    if(NOT DEFINED ${_aros_copy_dir_var} OR
       "${${_aros_copy_dir_var}}" STREQUAL "")
        message(FATAL_ERROR
            "CopyDirRecursive.cmake requires ${_aros_copy_dir_var}")
    endif()
endforeach()

if(NOT IS_DIRECTORY "${AROS_COPY_DIR_SOURCE}")
    message(FATAL_ERROR
        "%copy_dir_recursive source directory is unavailable: "
        "${AROS_COPY_DIR_SOURCE}")
endif()

file(MAKE_DIRECTORY "${AROS_COPY_DIR_DESTINATION}")
if(DEFINED AROS_COPY_DIR_FILES AND NOT "${AROS_COPY_DIR_FILES}" STREQUAL "")
    # %copy_files_q: exactly the named files, nothing else of the directory.
    # Check every name before the first copy, so a refusal stages nothing.
    foreach(_aros_copy_file IN LISTS AROS_COPY_DIR_FILES)
        if(_aros_copy_file MATCHES "[/\\\\]" OR _aros_copy_file MATCHES "^\\.\\.?$")
            message(FATAL_ERROR
                "%copy_files_q file is not a plain basename: '${_aros_copy_file}'")
        endif()
        set(_aros_copy_input "${AROS_COPY_DIR_SOURCE}/${_aros_copy_file}")
        if(NOT EXISTS "${_aros_copy_input}" OR IS_DIRECTORY "${_aros_copy_input}")
            message(FATAL_ERROR
                "%copy_files_q input is not a file: ${_aros_copy_input}")
        endif()
    endforeach()
    foreach(_aros_copy_file IN LISTS AROS_COPY_DIR_FILES)
        set(_aros_copy_input "${AROS_COPY_DIR_SOURCE}/${_aros_copy_file}")
        file(COPY "${_aros_copy_input}"
            DESTINATION "${AROS_COPY_DIR_DESTINATION}")
    endforeach()
else()
    file(COPY "${AROS_COPY_DIR_SOURCE}/"
        DESTINATION "${AROS_COPY_DIR_DESTINATION}"
        PATTERN ".cvsignore" EXCLUDE
        PATTERN "mmakefile.src" EXCLUDE
        PATTERN "mmakefile" EXCLUDE
        PATTERN "CVS" EXCLUDE
        PATTERN ".svn" EXCLUDE
        PATTERN ".git*" EXCLUDE)
endif()
file(TOUCH "${AROS_COPY_DIR_STAMP}")
