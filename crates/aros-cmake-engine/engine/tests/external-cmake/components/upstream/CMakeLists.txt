cmake_minimum_required(VERSION 3.22)
project(ExternalComponentFixture C)

set(CMAKE_ARCHIVE_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/lib")

add_library(unlisted STATIC unlisted.c)
add_library(not_selected STATIC not_selected.c)
add_library(left STATIC left.c left_extra.c)
add_library(right STATIC right.c)
target_link_libraries(left PRIVATE unlisted)
if(FIXTURE_HOST_VALUE)
    add_executable(make-right make-right.c)
    target_compile_definitions(make-right PRIVATE HOST_VALUE=${FIXTURE_HOST_VALUE})
elseif(FIXTURE_TOOL)
    add_custom_command(OUTPUT generated.c
        COMMAND "${FIXTURE_TOOL}" generated.c
        DEPENDS "${FIXTURE_TOOL}")
    target_sources(right PRIVATE "${CMAKE_CURRENT_BINARY_DIR}/generated.c")
endif()

install(FILES left.h DESTINATION include COMPONENT left-headers)
install(FILES right.h DESTINATION include COMPONENT right-headers)
install(FILES unselected.h DESTINATION include COMPONENT unused-headers)
