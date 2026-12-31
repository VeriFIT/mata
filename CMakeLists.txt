cmake_minimum_required (VERSION 3.23.0)

# The C++ library and its whole build are in `bindings/cpp`. This file is for those who build the repository, add it as
#  a subdirectory, or fetch it with FetchContent.
project (libMATA LANGUAGES NONE)

# Included and not added as a subdirectory, so that the build directory has `src`, `tests` and `examples` at its top.
include ("${CMAKE_CURRENT_SOURCE_DIR}/bindings/cpp/CMakeLists.txt")
