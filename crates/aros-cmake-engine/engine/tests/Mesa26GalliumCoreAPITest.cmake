set(_tmp "$ENV{TMPDIR}")
if(NOT _tmp)
    set(_tmp "/tmp")
endif()
string(RANDOM LENGTH 12 ALPHABET 0123456789abcdef _suffix)
set(_root "${_tmp}/mesa26-gca-contract-${_suffix}")
file(MAKE_DIRECTORY "${_root}")
set(_verify "${CMAKE_CURRENT_LIST_DIR}/../VerifyMesa26GalliumCoreAPI.cmake")
set(_product "${_root}/product")
set(_map "${_root}/map")
set(_nm "${_root}/nm")
file(WRITE "${_product}" "fixture\n")
file(WRITE "${_map}" "alpha __gca_alpha\nbeta __gca_beta\n")
file(WRITE "${_nm}" "#!/bin/sh\n"
    "if [ \"$1\" = \"-u\" ]; then exit 0; fi\n"
    "printf '00000000 T __gca_alpha\\n00000000 T __gca_beta\\n00000000 T gca_bind\\n00000000 T vc4_screen_create\\n'\n")
file(CHMOD "${_nm}" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE)
file(SHA256 "${_map}" _map_sha)
file(SHA256 "${_nm}" _nm_sha)

function(_gca_probe expected pattern map_sha nm_sha)
    execute_process(COMMAND "${CMAKE_COMMAND}"
        "-DGCA_PRODUCT=${_product}" "-DGCA_KIND=vc4"
        "-DGCA_NM=${_nm}" "-DGCA_NM_SHA256=${nm_sha}"
        "-DGCA_MAP=${_map}" "-DGCA_MAP_SHA256=${map_sha}"
        -P "${_verify}"
        RESULT_VARIABLE _status OUTPUT_VARIABLE _stdout ERROR_VARIABLE _stderr)
    if(expected STREQUAL "success")
        if(NOT "${_status}" STREQUAL "0" OR
           NOT _stdout MATCHES "2 slots, linked symbols closed")
            message(FATAL_ERROR "Mesa 26 GCA positive probe failed: ${_stdout}${_stderr}")
        endif()
    elseif("${_status}" STREQUAL "0" OR
           NOT "${_stdout}${_stderr}" MATCHES "${pattern}")
        message(FATAL_ERROR "Mesa 26 GCA counterprobe failed: ${_stdout}${_stderr}")
    endif()
endfunction()

_gca_probe(success "" "${_map_sha}" "${_nm_sha}")
_gca_probe(failure "import map changed" "0000000000000000000000000000000000000000000000000000000000000000" "${_nm_sha}")
file(WRITE "${_nm}" "#!/bin/sh\n"
    "if [ \"$1\" = \"-u\" ]; then exit 0; fi\n"
    "printf '00000000 T __gca_alpha\\n00000000 T gca_bind\\n00000000 T vc4_screen_create\\n'\n")
file(SHA256 "${_nm}" _missing_nm_sha)
_gca_probe(failure "trampoline is missing: beta" "${_map_sha}" "${_missing_nm_sha}")
_gca_probe(failure "verifier tool or import map changed" "${_map_sha}" "${_nm_sha}")
execute_process(COMMAND "${CMAKE_COMMAND}"
    "-DGCA_AR=${_nm}" "-DGCA_OBJCOPY=${_nm}" "-DGCA_NM=${_nm}"
    "-DGCA_GENERATED=${_root}" "-DGCA_RAW_VC4=${_product}"
    "-DGCA_VC4_OUTPUT=${_root}/archive" "-DGCA_BIND_OBJECTS=${_product}"
    "-DGCA_VC4_DRM_OBJECTS=${_product}"
    -P "${CMAKE_CURRENT_LIST_DIR}/../RunMesa26GalliumCoreAPI.cmake"
    RESULT_VARIABLE _missing_map_status ERROR_VARIABLE _missing_map_error)
if("${_missing_map_status}" STREQUAL "0" OR
   NOT _missing_map_error MATCHES "lacks GCA_EXPECTED_MAP_SHA256")
    message(FATAL_ERROR "Mesa 26 GCA archive rewrite accepted an unpinned import map")
endif()

# The ABI hash input is the consumer's own target, ISA flags and defines, in
# declared order. It has to be stable for equal input and move with any of it.
include("${CMAKE_CURRENT_LIST_DIR}/../Mesa26GalliumCoreAPI.cmake")
file(READ "${CMAKE_CURRENT_LIST_DIR}/../Mesa26GalliumCoreAPI.cmake" _gca_module)
foreach(_required IN ITEMS
    "mesa-26.3.0-aros.diff"
    "Mesa26Patches.sha256"
    "_patch_sha IN_LIST _reviewed_patches"
    "3dfe0d28d5b60437e84dd93643d73444f39f8fe23af895d04c3e58d5f0197f98"
    "14e53322da6dcd184474a1b7377a8c1f6a5aecd1bcce3386594c2c2c1558fc05"
    "gen/workbench/libs/mesa/26.3.0/galliumcoreapi"
    "gen/lib/mesa26.3.0"
    "--mesa-version 26.3.0")
    if(NOT _gca_module MATCHES "${_required}")
        message(FATAL_ERROR "Mesa 26 GCA module lacks current 26.3.0 contract: ${_required}")
    endif()
endforeach()
file(STRINGS "${CMAKE_CURRENT_LIST_DIR}/../Mesa26Patches.sha256" _patches)
set(_expected_patches
    "abbbc696df305deb548abe5a781dacf0e39e3c9f488684341dced729c146d575"
    "63a9e1f0fa1493650b74fcca772e13fa17cf48e958d7ad255b7fcc7311a05134"
    "4b7944694bba640d0a006213e2825268d90a1b111dc8545d2bc9e3887ecc4571"
    "b0f79ee22a6caeac6ddbc5d660003cc1101ec6fed6c8b6ce9a11731333605fca"
    "a143408dbc01430003ab9674a4a64c5a9f9e4caac7961a7bdffe7ef75fe6dc37"
    "302376e3b68d009c6a93d2831da4d81f685083dd8bd7eea5fdf3a9720703c143"
    "cf15c996ab4b61ad8887aef1e42d2ad4364648daf390864a1611506ec7989bbf"
    "b8b01f4ee330f31da2d9a466115a921fa579b7d5f70795c2edf15e789d15ba1a"
    "4b52b13d9f8b9f3ff8fd05a698867f7f253cdb0e02a12a1d4b8e81446262e89e"
    "ead33132c0d0cf17642ca7d30626b192aa33c979eb50c1d935d9d7c31b5386c3"
    "f6e78d147e4acb7b24ea38f8cc5c04f06bec594c469536e32519eae78b75ea67"
    "f7b3155bb5913f615f92fd41db3e3873a745a35ea86d5a47af22e098ae564606"
    "92c4afbbb253162ee4cf1a28977e52d22ca7f8c76850840ac85eced4eb28429b"
    "9354a6b8ee3272c006eda1daab5078afee4dea068f48f823ef0b06db63118923"
)
if(NOT "${_patches}" STREQUAL "${_expected_patches}")
    message(FATAL_ERROR "Unexpected Mesa patch approval set")
endif()
foreach(_retired IN ITEMS
    "3fdbd183fd103162bba084ff5d17c7a7931016f485d6285dc742d085593db16e"
    "02ff4dcc8c3395fa3e7ab3a2f005ef0b2e6c3b777b316bb7d0a8bff5a0a26e19")
    if(_gca_module MATCHES "${_retired}")
        message(FATAL_ERROR "Mesa 26 GCA module still admits an AROS-NX input: ${_retired}")
    endif()
endforeach()
if(_gca_module MATCHES "mesa-26\\.0\\.0-aros\\.diff")
    message(FATAL_ERROR "Mesa 26 GCA module still names the retired 26.3.0 patch")
endif()
if(_gca_module MATCHES "67734c63c3f9ddcfade036eb14dbf981c0db0f158855f6f0b3b1ab3332c705c8")
    message(FATAL_ERROR "Mesa 26 GCA module still accepts the pre-LLVM-header import map")
endif()
set(_defines GALLIUM_VC4 HAVE_STRUCT_TIMESPEC GCA_CONSUMER_MODULE AROS_MESA_MAJOR=26)
_aros_mesa26_gca_abi_flags(_aarch64 "aarch64-unknown-aros" "" "${_defines}")
if(NOT _aarch64 STREQUAL "--target=aarch64-unknown-aros -DGALLIUM_VC4 -DHAVE_STRUCT_TIMESPEC -DGCA_CONSUMER_MODULE -DAROS_MESA_MAJOR=26")
    message(FATAL_ERROR "Mesa 26 GCA aarch64 ABI flags are wrong: ${_aarch64}")
endif()
_aros_mesa26_gca_abi_flags(_again "aarch64-unknown-aros" "" "${_defines}")
if(NOT _again STREQUAL _aarch64)
    message(FATAL_ERROR "Mesa 26 GCA ABI flags are not deterministic")
endif()
_aros_mesa26_gca_abi_flags(_arm "arm-unknown-aros"
    " -mcpu=cortex-a7  -mfpu=neon-vfpv4 -mfloat-abi=hard" "${_defines}")
if(NOT _arm STREQUAL "--target=arm-unknown-aros -mcpu=cortex-a7 -mfpu=neon-vfpv4 -mfloat-abi=hard -DGALLIUM_VC4 -DHAVE_STRUCT_TIMESPEC -DGCA_CONSUMER_MODULE -DAROS_MESA_MAJOR=26")
    message(FATAL_ERROR "Mesa 26 GCA arm ABI flags are wrong: ${_arm}")
endif()
_aros_mesa26_gca_abi_flags(_changed "aarch64-unknown-aros" ""
    "GALLIUM_VC4;HAVE_STRUCT_TIMESPEC;GCA_CONSUMER_MODULE;AROS_MESA_MAJOR=27")
if(_changed STREQUAL _aarch64)
    message(FATAL_ERROR "Mesa 26 GCA ABI flags ignore a changed define")
endif()
file(WRITE "${_root}/empty-defines.cmake"
    "include(\"\${GCA_MODULE}\")\n"
    "_aros_mesa26_gca_abi_flags(_flags \"aarch64-unknown-aros\" \"\" \"\")\n")
execute_process(COMMAND "${CMAKE_COMMAND}"
    "-DGCA_MODULE=${CMAKE_CURRENT_LIST_DIR}/../Mesa26GalliumCoreAPI.cmake"
    -P "${_root}/empty-defines.cmake"
    RESULT_VARIABLE _empty_status ERROR_VARIABLE _empty_error)
if("${_empty_status}" STREQUAL "0" OR
   NOT _empty_error MATCHES "ABI flags need[ \n]+the consumer defines")
    message(FATAL_ERROR "Mesa 26 GCA ABI flags accepted a consumer without defines")
endif()
message(STATUS "Mesa 26 GalliumCoreAPI positive and mutated-input probes passed")
