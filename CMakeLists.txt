cmake_minimum_required(VERSION 3.25)
project(game_engine VERSION 0.1.0 LANGUAGES NONE)

list(APPEND CMAKE_MODULE_PATH "${CMAKE_CURRENT_SOURCE_DIR}/cmake")

enable_testing()
include(Cargo)
include(SystemLibraries)
include(Install)

cargo_workspace(engine)
cargo_workspace_build_tests(engine_tests)
cargo_workspace_tests(engine.workspace)
cargo_workspace_program_test(engine.plugin_reload plugin_reload
    "${CARGO_OUTPUT_DIR}" "${CMAKE_COMMAND}" --build "${CMAKE_BINARY_DIR}" --target engine)
cargo_workspace_program_test(engine.editor editor --check)
cargo_workspace_program_test(engine.player player --check)
# It has nothing to read, so it ends at once.
cargo_workspace_program_test(engine.ai_link engine-mcp)
cargo_workspace_lint(lint)
install_engine("${CMAKE_SOURCE_DIR}/assets")
