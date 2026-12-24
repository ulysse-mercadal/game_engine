# Drives the Cargo workspace from CMake.
#
# The whole workspace is always built by a single cargo invocation. Building
# crates one by one lets Cargo pick different features for shared dependencies,
# and the resulting plugins no longer load in the host.

find_program(CARGO_EXECUTABLE cargo HINTS "$ENV{CARGO_HOME}/bin" "$ENV{HOME}/.cargo/bin" REQUIRED)

if(NOT CMAKE_BUILD_TYPE)
    set(CMAKE_BUILD_TYPE Debug CACHE STRING "Debug or Release" FORCE)
endif()

if(CMAKE_BUILD_TYPE STREQUAL "Debug")
    set(CARGO_PROFILE dev)
    set(CARGO_PROFILE_DIR debug)
elseif(CMAKE_BUILD_TYPE STREQUAL "Release")
    set(CARGO_PROFILE release)
    set(CARGO_PROFILE_DIR release)
else()
    message(FATAL_ERROR "Unsupported CMAKE_BUILD_TYPE '${CMAKE_BUILD_TYPE}', use Debug or Release")
endif()

set(CARGO_TARGET_DIR "${CMAKE_BINARY_DIR}/cargo")
set(CARGO_OUTPUT_DIR "${CARGO_TARGET_DIR}/${CARGO_PROFILE_DIR}")
set(CARGO_COMMON_ARGS --workspace --locked --profile ${CARGO_PROFILE} --target-dir "${CARGO_TARGET_DIR}")

function(cargo_workspace target)
    add_custom_target(${target} ALL
        COMMAND "${CARGO_EXECUTABLE}" build ${CARGO_COMMON_ARGS}
        WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
        COMMENT "Building the Cargo workspace (${CARGO_PROFILE})"
        USES_TERMINAL
        VERBATIM)
endfunction()

function(cargo_workspace_tests name)
    add_test(NAME ${name}.unit
        COMMAND "${CARGO_EXECUTABLE}" test ${CARGO_COMMON_ARGS}
        WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}")
endfunction()

function(cargo_workspace_lint target)
    add_custom_target(${target}
        COMMAND "${CARGO_EXECUTABLE}" fmt --all --check
        COMMAND "${CARGO_EXECUTABLE}" clippy ${CARGO_COMMON_ARGS} --all-targets -- -D warnings
        WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
        COMMENT "Checking format and lints"
        USES_TERMINAL
        VERBATIM)
endfunction()
