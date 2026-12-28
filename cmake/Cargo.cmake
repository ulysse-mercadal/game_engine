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
    set(CARGO_PROFILE_DIR debug)
elseif(CMAKE_BUILD_TYPE STREQUAL "Release")
    set(CARGO_PROFILE release)
    set(CARGO_PROFILE_DIR release)
else()
    message(FATAL_ERROR "Unsupported CMAKE_BUILD_TYPE '${CMAKE_BUILD_TYPE}', use Debug or Release")
endif()

set(CARGO_TARGET_DIR "${CMAKE_BINARY_DIR}/cargo")
set(CARGO_OUTPUT_DIR "${CARGO_TARGET_DIR}/${CARGO_PROFILE_DIR}")
# The tests share this directory, so that the crates are only built once. This needs the same
# features for the crates with and without the tests, or running the tests would replace the
# libraries that built programs load. The CI checks it. The benchmarks need other features, so
# only the lint includes them.
set(CARGO_COMMON_ARGS --workspace --profile ${CARGO_PROFILE})
set(CARGO_BUILD_ARGS ${CARGO_COMMON_ARGS} --exclude ecs_benchmarks)
if(ENGINE_LOCKED)
    list(APPEND CARGO_COMMON_ARGS --locked)
    list(APPEND CARGO_BUILD_ARGS --locked)
endif()

# Directory of the shared std. Asking rustc also installs the pinned toolchain.
get_filename_component(CARGO_BIN_DIR "${CARGO_EXECUTABLE}" DIRECTORY)
find_program(RUSTC_EXECUTABLE rustc HINTS "${CARGO_BIN_DIR}" REQUIRED)
execute_process(
    COMMAND "${RUSTC_EXECUTABLE}" --print target-libdir
    WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
    OUTPUT_VARIABLE RUST_LIBRARY_DIR
    OUTPUT_STRIP_TRAILING_WHITESPACE
    COMMAND_ERROR_IS_FATAL ANY)

# Flags from the environment win over every Cargo configuration file, so a
# linker set in the user's own config cannot drop the ones plugins rely on.
# The first ones are the same as in .cargo/config.toml, which serves IDEs and bare
# cargo.
set(ENGINE_RUSTFLAGS -C prefer-dynamic -C rpath)
if(NOT CMAKE_HOST_WIN32)
    # Once installed, a program has every library beside itself.
    if(CMAKE_HOST_APPLE)
        list(APPEND ENGINE_RUSTFLAGS -C "link-arg=-Wl,-rpath,@loader_path")
    else()
        list(APPEND ENGINE_RUSTFLAGS -C "link-arg=-Wl,-rpath,$ORIGIN")
    endif()
    # The relative path that rustc writes is wrong once cargo has moved programs
    # out of `deps`, unless `cargo run` starts them.
    list(APPEND ENGINE_RUSTFLAGS -C "link-arg=-Wl,-rpath,${RUST_LIBRARY_DIR}")
endif()
# This separator lets paths contain spaces.
string(ASCII 31 SEPARATOR)
list(JOIN ENGINE_RUSTFLAGS "${SEPARATOR}" ENGINE_RUSTFLAGS)
# Windows cannot run the script, and takes longer.
if(UNIX)
    find_program(RUSTDOC_EXECUTABLE rustdoc HINTS "${CARGO_BIN_DIR}" REQUIRED)
    find_program(PYTHON_EXECUTABLE python3 REQUIRED)
    set(RUSTDOC_ALONE
        "RUSTDOC=${CMAKE_CURRENT_LIST_DIR}/rustdoc_alone.py"
        "ENGINE_RUSTDOC=${RUSTDOC_EXECUTABLE}")
endif()
# A link to something that does not exist is an error.
set(CARGO_DOC_COMMAND
    "${CMAKE_COMMAND}" -E env
    ${RUSTDOC_ALONE}
    "CARGO_ENCODED_RUSTFLAGS=${ENGINE_RUSTFLAGS}"
    "CARGO_ENCODED_RUSTDOCFLAGS=${ENGINE_RUSTFLAGS}${SEPARATOR}-D${SEPARATOR}warnings"
    "${CARGO_EXECUTABLE}")
set(CARGO_COMMAND
    "${CMAKE_COMMAND}" -E env
    "CARGO_ENCODED_RUSTFLAGS=${ENGINE_RUSTFLAGS}"
    "CARGO_ENCODED_RUSTDOCFLAGS=${ENGINE_RUSTFLAGS}"
    "${CARGO_EXECUTABLE}")

# Windows has no rpath: a program finds the shared std beside itself.
if(CMAKE_HOST_WIN32)
    file(GLOB RUST_SHARED_STD "${RUST_LIBRARY_DIR}/std-*.dll")
    file(COPY ${RUST_SHARED_STD} DESTINATION "${CARGO_OUTPUT_DIR}")
endif()

function(cargo_workspace target)
    add_custom_target(${target} ALL
        COMMAND ${CARGO_COMMAND} build ${CARGO_BUILD_ARGS} --target-dir "${CARGO_TARGET_DIR}"
        WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
        COMMENT "Building the Cargo workspace (${CARGO_PROFILE})"
        USES_TERMINAL
        VERBATIM)
endfunction()

function(cargo_workspace_tests name)
    add_test(NAME ${name}
        COMMAND ${CARGO_COMMAND} test ${CARGO_BUILD_ARGS} --target-dir "${CARGO_TARGET_DIR}"
        WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}")
endfunction()

# Builds what `cargo_workspace_tests` runs, without running it.
function(cargo_workspace_build_tests target)
    add_custom_target(${target}
        COMMAND ${CARGO_COMMAND} test ${CARGO_BUILD_ARGS} --no-run --target-dir "${CARGO_TARGET_DIR}"
        WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
        COMMENT "Building the tests of the Cargo workspace (${CARGO_PROFILE})"
        USES_TERMINAL
        VERBATIM)
endfunction()

# Runs a program of the workspace, already built, as a test.
function(cargo_workspace_program_test name program)
    add_test(NAME ${name}
        COMMAND "${CARGO_OUTPUT_DIR}/${program}${CMAKE_HOST_EXECUTABLE_SUFFIX}" ${ARGN}
        WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}")
    # Windows has no rpath, it finds the shared std and engine_api in the PATH.
    set_tests_properties(${name} PROPERTIES
        RUN_SERIAL TRUE
        ENVIRONMENT_MODIFICATION
            "PATH=path_list_prepend:${CARGO_OUTPUT_DIR};PATH=path_list_prepend:${RUST_LIBRARY_DIR}")
endfunction()

function(cargo_workspace_lint target)
    add_custom_target(${target}
        COMMAND ${CARGO_COMMAND} fmt --all --check
        COMMAND ${CARGO_COMMAND} clippy ${CARGO_COMMON_ARGS} --all-targets --target-dir "${CARGO_TARGET_DIR}" -- -D warnings
        COMMAND ${CARGO_DOC_COMMAND} doc ${CARGO_COMMON_ARGS} --no-deps --document-private-items --target-dir "${CARGO_TARGET_DIR}"
        WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
        COMMENT "Checking the format, the lints and the documentation"
        USES_TERMINAL
        VERBATIM)
endfunction()
