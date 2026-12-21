# Shared configuration for all Mata just modules.
#
# Imported by the root justfile and by every module justfile. Note that `justfile()` and
# `justfile_directory()` always refer to the *root* justfile, even when this file is imported from a
# submodule. Recipes of a submodule are, on the other hand, run with the working directory set to
# the directory of the submodule.
#
# CXX, BUILD_MODE and JOBS can be set through the environment ('JOBS=2 just test') or on the command
# line ('just JOBS=2 test'). A command-line override sets only the root justfile's copy, so each
# value is exported as MATA_JUST_<NAME> and read through a backtick: unlike env(), a backtick in a
# module sees the exports of the root justfile, and the exports reach nested '{{ JUST }}' calls. The
# private names keep e.g. CXX=g++ out of builds that pick their own compiler (cc-rs for Emscripten).
# '--dry-run' prints the backticks unevaluated.

# Repository root.
ROOT := justfile_directory()

# Directory with out-of-source CMake builds. Each build lives in 'build/<BUILD_MODE>/<CXX>'.
BUILD_ROOT := justfile_directory() / "build"

# Compiler to use. Options: "g++", "clang++", ...
CXX := `printf '%s' "${MATA_JUST_CXX:-${CXX:-g++}}"`
export MATA_JUST_CXX := CXX

# Build mode used by recipes which do not take one explicitly.
# Options: "debug", "release", "release-debuginfo", "coverage", ...
BUILD_MODE := `printf '%s' "${MATA_JUST_BUILD_MODE:-${BUILD_MODE:-debug}}"`
export MATA_JUST_BUILD_MODE := BUILD_MODE

# Number of cores for parallel compilation.
JOBS := `printf '%s' "${MATA_JUST_JOBS:-${JOBS:-6}}"`
export MATA_JUST_JOBS := JOBS

# Invocation of the root justfile. A module sees only its own submodules, so recipes of sibling
# modules (such as 'src::build') have to be called through the root justfile.
JUST := "just --justfile '" + justfile() + "'"
