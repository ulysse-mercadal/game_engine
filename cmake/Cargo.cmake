# Drives the Cargo workspace from CMake.
#
# The whole workspace is always built by a single cargo invocation. Building
# crates one by one lets Cargo pick different features for shared dependencies,
# and the resulting plugins no longer load in the host.

option(ENGINE_LOCKED "Fail instead of updating Cargo.lock" OFF)

# The rustup proxy must win over a cargo installed by the system, which ignores
# rust-toolchain.toml.
set(CARGO_HINTS "$ENV{HOME}/.cargo/bin" "$ENV{USERPROFILE}/.cargo/bin")
if(DEFINED ENV{CARGO_HOME})
    list(PREPEND CARGO_HINTS "$ENV{CARGO_HOME}/bin")
endif()
find_program(CARGO_EXECUTABLE cargo HINTS ${CARGO_HINTS} REQUIRED)

if(NOT CMAKE_BUILD_TYPE)
    set(CMAKE_BUILD_TYPE Debug CACHE STRING "Debug or Release" FORCE)
endif()

if(CMAKE_BUILD_TYPE STREQUAL "Debug")
    set(CARGO_PROFILE dev)
elseif(CMAKE_BUILD_TYPE STREQUAL "Release")
    set(CARGO_PROFILE release)
else()
    message(FATAL_ERROR "Unsupported CMAKE_BUILD_TYPE '${CMAKE_BUILD_TYPE}', use Debug or Release")
endif()

set(CARGO_COMMON_ARGS --workspace --profile ${CARGO_PROFILE} --target-dir "${CMAKE_BINARY_DIR}/cargo")
if(ENGINE_LOCKED)
    list(APPEND CARGO_COMMON_ARGS --locked)
endif()

# Flags from the environment win over every Cargo configuration file, so a
# linker set in the user's own config cannot drop the ones plugins rely on.
# Keep them identical to .cargo/config.toml, which serves IDEs and bare cargo.
set(ENGINE_RUSTFLAGS "-C prefer-dynamic -C rpath")
set(CARGO_COMMAND
    "${CMAKE_COMMAND}" -E env
    "RUSTFLAGS=${ENGINE_RUSTFLAGS}"
    "RUSTDOCFLAGS=${ENGINE_RUSTFLAGS}"
    "${CARGO_EXECUTABLE}")

function(cargo_workspace target)
    add_custom_target(${target} ALL
        COMMAND ${CARGO_COMMAND} build ${CARGO_COMMON_ARGS}
        WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
        COMMENT "Building the Cargo workspace (${CARGO_PROFILE})"
        USES_TERMINAL
        VERBATIM)
endfunction()

function(cargo_workspace_tests name)
    add_test(NAME ${name}
        COMMAND ${CARGO_COMMAND} test ${CARGO_COMMON_ARGS}
        WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}")
endfunction()

function(cargo_workspace_lint target)
    add_custom_target(${target}
        COMMAND ${CARGO_COMMAND} fmt --all --check
        COMMAND ${CARGO_COMMAND} clippy ${CARGO_COMMON_ARGS} --all-targets -- -D warnings
        WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
        COMMENT "Checking format and lints"
        USES_TERMINAL
        VERBATIM)
endfunction()
