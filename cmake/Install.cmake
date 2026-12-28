# Copies what an installed engine needs in one folder: `cmake --install build/release --prefix out`.
#
# Programs look for the plugins, and for the libraries they share with them, beside themselves.

# Installs the programs, the plugins that a project lists, and the project itself, which the
# editor opens when no other one is given. See core/project/src/installed.rs for its name.
function(install_engine project)
    set(programs editor player engine-mcp)
    list(TRANSFORM programs PREPEND "${CARGO_OUTPUT_DIR}/")
    list(TRANSFORM programs APPEND "${CMAKE_HOST_EXECUTABLE_SUFFIX}")

    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${project}/project.json")
    file(READ "${project}/project.json" settings)
    set(libraries engine_api render_api editor_api)
    foreach(list plugins editor_logic editor_plugins)
        string(JSON count LENGTH "${settings}" ${list})
        math(EXPR last "${count} - 1")
        foreach(index RANGE ${last})
            string(JSON name GET "${settings}" ${list} ${index})
            list(APPEND libraries ${name})
        endforeach()
    endforeach()
    # Windows separates folders with a backslash, which `install` does not take.
    file(TO_CMAKE_PATH "${RUST_LIBRARY_DIR}" library_dir)
    if(CMAKE_HOST_WIN32)
        list(TRANSFORM libraries REPLACE "(.+)" "${CARGO_OUTPUT_DIR}/\\1.dll")
        file(GLOB shared_std "${library_dir}/std-*.dll")
    elseif(CMAKE_HOST_APPLE)
        list(TRANSFORM libraries REPLACE "(.+)" "${CARGO_OUTPUT_DIR}/lib\\1.dylib")
        file(GLOB shared_std "${library_dir}/libstd-*.dylib")
    else()
        list(TRANSFORM libraries REPLACE "(.+)" "${CARGO_OUTPUT_DIR}/lib\\1.so")
        file(GLOB shared_std "${library_dir}/libstd-*.so")
    endif()

    install(PROGRAMS ${programs} ${libraries} ${shared_std} DESTINATION .)
    install(DIRECTORY "${project}/" DESTINATION first_game)
endfunction()
