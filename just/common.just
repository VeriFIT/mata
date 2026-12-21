# Shared configuration for all Mata just modules.
#
# Imported by the root justfile and by every module justfile. Note that `justfile()` and
# `justfile_directory()` always refer to the *root* justfile, even when this file is imported from a
# submodule. Recipes of a submodule are, on the other hand, run with the working directory set to
# the directory of the submodule.
#
# CXX, BUILD_MODE and JOBS can be set through the environment ('JOBS=2 just test') or on the command
# line ('just JOBS=2 test'). A command-line override sets only the root justfile's copy, so they are
# exported and read through a backtick: unlike env(), a backtick in a module sees the exports of the
# root justfile, and the exports reach nested '{{ JUST }}' calls. '--dry-run' prints the backticks
# unevaluated.

# Repository root.
ROOT := justfile_directory()

# Directory with out-of-source CMake builds. Each build lives in 'build/<BUILD_MODE>/<CXX>'.
BUILD_ROOT := justfile_directory() / "build"

# Compiler to use. Options: "g++", "clang++", ...
export CXX := `printf '%s' "${CXX:-g++}"`

# Build mode used by recipes which do not take one explicitly.
# Options: "debug", "release", "release-debuginfo", "coverage", ...
export BUILD_MODE := `printf '%s' "${BUILD_MODE:-debug}"`

# Number of cores for parallel compilation.
export JOBS := `printf '%s' "${JOBS:-6}"`

# Invocation of the root justfile. A module sees only its own submodules, so recipes of sibling
# modules (such as 'src::build') have to be called through the root justfile.
JUST := "just --justfile '" + justfile() + "'"
