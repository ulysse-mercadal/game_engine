# Libraries that come from the system. Looking for them now gives a clear message, instead
# of a failure in the middle of the build.

if(CMAKE_HOST_SYSTEM_NAME STREQUAL "Linux")
    find_program(PKG_CONFIG_EXECUTABLE NAMES pkg-config pkgconf REQUIRED)
    execute_process(COMMAND "${PKG_CONFIG_EXECUTABLE}" --exists libudev
        RESULT_VARIABLE UDEV_RESULT)
    if(NOT UDEV_RESULT EQUAL 0)
        message(FATAL_ERROR "The development files of libudev are missing. Install the package "
            "`systemd-devel` on Fedora, or `libudev-dev` on Debian and Ubuntu.")
    endif()
endif()
