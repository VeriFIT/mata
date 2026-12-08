cmake_minimum_required (VERSION 3.23.0)

# `find_program()` trusts a cached path even after the executable is gone (e.g. a Nix store path
#  removed by garbage collection), so a reconfigure would silently lose the tool. Look it up anew.
foreach (tool_var MATA_GIT_EXECUTABLE CCACHE_PROGRAM DOXYGEN_EXECUTABLE DOXYGEN_DOT_EXECUTABLE MEMORYCHECK_COMMAND)
	if (DEFINED CACHE{${tool_var}} AND NOT EXISTS "${${tool_var}}")
		unset (${tool_var} CACHE)
	endif ()
endforeach ()

# The source of truth for the version is the `VERSION` file that CI (and the Python sdist) writes.
#  Outside a release checkout, fall back to the latest git tag, and to 0.0.0 when there is neither.
#  Tags look like `v1.32.45-dev.25`, while `project(VERSION)` accepts numeric components only, so
#  keep just `<major>.<minor>.<patch>`.
set (MATA_VERSION_RAW "")
if (EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/VERSION")
	file (READ "${CMAKE_CURRENT_SOURCE_DIR}/VERSION" MATA_VERSION_RAW)
else ()
	find_program (MATA_GIT_EXECUTABLE git)
	if (MATA_GIT_EXECUTABLE)
		execute_process (
			COMMAND "${MATA_GIT_EXECUTABLE}" describe --tags --abbrev=0
			WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
			OUTPUT_VARIABLE MATA_VERSION_RAW
			OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET
		)
	endif ()
endif ()
if (MATA_VERSION_RAW MATCHES "([0-9]+)\\.([0-9]+)\\.([0-9]+)")
	set (MATA_VERSION "${CMAKE_MATCH_1}.${CMAKE_MATCH_2}.${CMAKE_MATCH_3}")
else ()
	set (MATA_VERSION "0.0.0")
endif ()

project (
	libMATA
	VERSION ${MATA_VERSION}
	DESCRIPTION "A fast and simple automata library"
	LANGUAGES CXX
)

if (EXISTS "${PROJECT_SOURCE_DIR}/VERSION")
	set_property (
		DIRECTORY
		APPEND
		PROPERTY CMAKE_CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/VERSION"
	)
endif ()

# Without this, a plain `cmake -B build && cmake --build build` compiles libmata with no
#  optimisation and with asserts enabled. The Makefile always passes a type, so this only affects
#  generic CMake workflows; `add_subdirectory()` consumers keep their own type.
if (CMAKE_PROJECT_NAME STREQUAL PROJECT_NAME
	AND NOT CMAKE_CONFIGURATION_TYPES
	AND NOT CMAKE_BUILD_TYPE
)
	message (STATUS "No build type selected, defaulting to Release")
	set (
		CMAKE_BUILD_TYPE
		Release
		CACHE STRING "Build type" FORCE
	)
endif ()

# Mata uses C++23. Setting CMAKE_CXX_STANDARD to 23 is not enough. The compiler has to actually
# implement the feature. Fail here with a readable message instead of letting it surface during compilation.
if (CMAKE_CXX_COMPILER_ID STREQUAL "GNU" AND CMAKE_CXX_COMPILER_VERSION VERSION_LESS 14)
	message (FATAL_ERROR "Mata requires GCC >= 14 (found ${CMAKE_CXX_COMPILER_VERSION}). "
						 "Install a newer compiler and select it, e.g. `CXX=g++-14 cmake ...`."
	)
elseif (CMAKE_CXX_COMPILER_ID MATCHES "Clang" AND CMAKE_CXX_COMPILER_VERSION VERSION_LESS 18)
	message (
		FATAL_ERROR
			"Mata requires Clang >= 18 (found ${CMAKE_CXX_COMPILER_ID} ${CMAKE_CXX_COMPILER_VERSION}) for C++23. "
			"Note AppleClang version numbers differ from upstream LLVM."
	)
elseif (CMAKE_CXX_COMPILER_ID STREQUAL "MSVC" AND CMAKE_CXX_COMPILER_VERSION VERSION_LESS 19.44)
	message (FATAL_ERROR "Mata requires MSVC >= 19.44, Visual Studio 2022 17.14 (found ${CMAKE_CXX_COMPILER_VERSION}).")
endif ()

# Standard conformance (two-phase lookup, a truthful `__cplusplus`, the conforming preprocessor), UTF-8 sources, and
#  object files beyond the default limit of 2^16 sections.
add_compile_options ("$<$<CXX_COMPILER_ID:MSVC>:/permissive-;/Zc:__cplusplus;/Zc:preprocessor;/utf-8;/bigobj>")
# <windows.h>, which RE2 includes, otherwise defines `min` and `max` macros that break `std::numeric_limits<T>::max()`.
add_compile_definitions ("$<$<PLATFORM_ID:Windows>:NOMINMAX>")

# Whether the standard library implements std::generator. Written into the installed `mata/config.hh`: the layout of
#  the exported `mata::utils::LazyGenerator` depends on it, so a consumer must see the value the library was built
#  with, not whatever its own standard library reports.
include (CheckCXXSourceCompiles)
# check_cxx_source_compiles() honours CMAKE_CXX_STANDARD (policy CMP0067); libmata itself requests cxx_std_23.
set (MATA_SAVED_CXX_STANDARD "${CMAKE_CXX_STANDARD}")
set (CMAKE_CXX_STANDARD 23)
check_cxx_source_compiles (
	"#include <version>
	#ifndef __cpp_lib_generator
	#error no std::generator
	#endif
	int main() { return 0; }"
	MATA_STD_GENERATOR_FOUND
)
if (MATA_SAVED_CXX_STANDARD)
	set (CMAKE_CXX_STANDARD "${MATA_SAVED_CXX_STANDARD}")
else ()
	unset (CMAKE_CXX_STANDARD)
endif ()
if (MATA_STD_GENERATOR_FOUND)
	set (MATA_HAS_GENERATOR_SUPPORT 1)
else ()
	set (MATA_HAS_GENERATOR_SUPPORT 0)
endif ()

# 3rd party modules
set (CMAKE_MODULE_PATH "${PROJECT_SOURCE_DIR}/cmake" ${CMAKE_MODULE_PATH})

option (MATA_WERROR "Warnings should be handled as errors" OFF)
option (MATA_ENABLE_COVERAGE "Build with coverage compiler flags" OFF)
# Whole-container assertions (`MATA_EXPENSIVE_ASSERT`), e.g. `OrdVector::is_sorted()` on every lookup.
#  Off even in Debug builds: with them on, a container lookup is O(n) in Debug and O(log n) in Release,
#  so a Debug run no longer has the complexity the code is written for. It is a PUBLIC definition: the
#  checks sit in inline header code shared with every consumer, so both sides must agree on it.
option (MATA_EXPENSIVE_ASSERTS "Enable the whole-container assertions of the Debug builds" OFF)

# Interprocedural (link-time) optimization. Off by default: an IPO build of the static `libmata.a`
#  holds compiler bytecode, so every consumer has to link with the matching compiler's LTO plugin.
#  `-ffat-lto-objects` below keeps an installed IPO build linkable by plain, non-LTO consumers.
option (MATA_ENABLE_IPO "Build Mata with interprocedural (link-time) optimization" OFF)
# Developer-only switch for local benchmarking. It is attached PRIVATE, so no `-march` flag ever
#  reaches `mataTargets.cmake` and therefore no consumer of an installed Mata inherits it.
option (MATA_ARCH_NATIVE "Optimize for the architecture of the building machine (local use only)" OFF)

# Off on Windows: mimalloc cannot replace the allocator of a static library there.
if (WIN32)
	set (MATA_USE_MIMALLOC_DEFAULT OFF)
else ()
	set (MATA_USE_MIMALLOC_DEFAULT ON)
endif ()
option (MATA_USE_MIMALLOC "Link mimalloc as the memory allocator" ${MATA_USE_MIMALLOC_DEFAULT})
if (MATA_USE_MIMALLOC
	AND EMSCRIPTEN
	AND MATA_SANITIZE MATCHES "(^|,)address(,|$)"
)
	# Emscripten rejects this allocator together with -fsanitize=address at the final link.
	message (STATUS "Not using mimalloc (incompatible with Emscripten address sanitizer)")
	set (MATA_USE_MIMALLOC OFF)
endif ()
if (MATA_USE_MIMALLOC AND EMSCRIPTEN)
	# Emscripten ships mimalloc as a system allocator, chosen when the final module is linked (src/CMakeLists.txt).
	message (STATUS "Using mimalloc (Emscripten -sMALLOC=mimalloc)")
elseif (MATA_USE_MIMALLOC)
	# Reuse an allocator target supplied by a parent project before looking for an installed package.
	if (NOT TARGET mimalloc-static AND NOT TARGET mimalloc)
		find_package (mimalloc QUIET)
	endif ()
	# Static mimalloc uses initial-exec TLS, which fails when Python dlopens a shared libmata.
	# macOS is the exception: its dynamic mimalloc overrides the host process's default malloc zone.
	if (BUILD_SHARED_LIBS
		AND NOT APPLE
		AND TARGET mimalloc
	)
		set (MATA_MIMALLOC_TARGET mimalloc)
	elseif (TARGET mimalloc-static)
		set (MATA_MIMALLOC_TARGET mimalloc-static)
	elseif (TARGET mimalloc)
		if (BUILD_SHARED_LIBS AND APPLE)
			# The installed `mimalloc` target overrides `malloc`/`free`. On macOS that flips the default zone
			# when the dylib loads, which would take over the host Python process's allocator. Only a
			# non-overriding target is safe: prefer `mimalloc-static`, refuse the override-only layout.
			if (TARGET mimalloc-static)
				set (MATA_MIMALLOC_TARGET mimalloc-static)
			else ()
				message (
					FATAL_ERROR
						"mimalloc on macOS: only the override-allocating `mimalloc` target is exported. Loading a "
						"shared libmata would then replace the host process's malloc zone. Install a mimalloc that "
						"also exports `mimalloc-static`, or configure with -DMATA_USE_MIMALLOC=OFF to use the "
						"system allocator."
				)
			endif ()
		else ()
			set (MATA_MIMALLOC_TARGET mimalloc)
		endif ()
	endif ()
	if (NOT MATA_MIMALLOC_TARGET)
		include (FetchContent)
		# Fully disconnected mode reuses an existing population, not just an explicit source override.
		if (FETCHCONTENT_FULLY_DISCONNECTED
			AND NOT FETCHCONTENT_SOURCE_DIR_MIMALLOC
			AND NOT EXISTS "${FETCHCONTENT_BASE_DIR}/mimalloc-src/CMakeLists.txt"
		)
			message (
				FATAL_ERROR "mimalloc was not found and downloads are disabled. Install mimalloc, set "
							"FETCHCONTENT_SOURCE_DIR_MIMALLOC to a local source tree, or use MATA_USE_MIMALLOC=OFF."
			)
		endif ()
		# A shared libmata is loaded into a running process (the Python modules), whose allocator it cannot
		#  replace; on macOS an override would still switch the default malloc zone when the library loads.
		if (BUILD_SHARED_LIBS)
			set (MI_OVERRIDE OFF)
		endif ()
		set (MI_BUILD_TESTS OFF)
		# CMake 3.23 rejects libmata's export when mimalloc repeats its export declaration for shared and static
		# targets. Normal variables also override parent settings under CMP0126=NEW.
		set (MI_BUILD_SHARED OFF)
		set (MI_BUILD_STATIC ON)
		set (MI_BUILD_OBJECT OFF)
		# DOWNLOAD_EXTRACT_TIMESTAMP first appeared in CMake 3.24; older versions treat it as URL_HASH text.
		set (mimalloc_timestamp_arg)
		if (NOT CMAKE_VERSION VERSION_LESS "3.24")
			set (mimalloc_timestamp_arg DOWNLOAD_EXTRACT_TIMESTAMP TRUE)
		endif ()
		FetchContent_Declare (
			mimalloc
			URL https://github.com/microsoft/mimalloc/archive/refs/tags/v2.5.4.tar.gz
			URL_HASH SHA256=f0052ed540560228e343ed4972c481482bcd8b4e1c5e81393b04d9ef9333f498
			${mimalloc_timestamp_arg}
		)
		unset (mimalloc_timestamp_arg)
		FetchContent_MakeAvailable (mimalloc)
		add_library (mimalloc ALIAS mimalloc-static)
		set (MATA_MIMALLOC_TARGET mimalloc-static)
	endif ()
	message (STATUS "Using mimalloc (${MATA_MIMALLOC_TARGET})")
else ()
	message (STATUS "Not using mimalloc")
endif ()

# Default backend of the heap blocks of `Delta` (see `mata/utils/delta-allocator.hh`): `std` (global operator new) or
#  `pool` (thread-local bump region with size-class free lists). The environment variable of the same name overrides
#  it per process, without rebuilding.
set (
	MATA_DELTA_ALLOCATOR
	"std"
	CACHE STRING "Default allocator of the Delta blocks: std or pool"
)
set_property (CACHE MATA_DELTA_ALLOCATOR PROPERTY STRINGS std pool)
if (NOT MATA_DELTA_ALLOCATOR MATCHES "^(std|pool)$")
	message (FATAL_ERROR "MATA_DELTA_ALLOCATOR must be std or pool; got '${MATA_DELTA_ALLOCATOR}'")
endif ()
message (STATUS "Default Delta allocator: ${MATA_DELTA_ALLOCATOR}")

# Profile-guided optimization, driven in two stages: a `generate` build writes a profile while it
#  runs the training workload, a `use` build reads it back. A profile belongs to one exact compiler
#  and source tree, so it is never installed and never committed. `just cpp::pgo` runs both stages.
set (
	MATA_PGO
	"off"
	CACHE STRING "Profile-guided optimization stage: off, generate, or use"
)
# Sanitizers: AddressSanitizer, UndefinedBehaviorSanitizer, and libstdc++ assertions. A comma-separated
#  list of sanitizer names (e.g. "address,undefined"); empty disables all sanitizers. The flags apply to
#  every build type, and force `-O1 -g`, so a sanitized build is a debugging build whatever
#  CMAKE_BUILD_TYPE says. UBSAN and ASAN are supported on GCC and Clang; _GLIBCXX_ASSERTIONS
#  is GCC/libstdc++ only but is safe to pass to Clang (which ignores unknown -D flags for compatibility).
set (
	MATA_SANITIZE
	""
	CACHE STRING "Comma-separated list of sanitizers to enable (e.g. address,undefined)"
)
set_property (CACHE MATA_PGO PROPERTY STRINGS off generate use)
set (
	MATA_PGO_DIR
	"${CMAKE_BINARY_DIR}/pgo"
	CACHE PATH "Directory holding the profile data of MATA_PGO"
)
if (NOT MATA_PGO MATCHES "^(off|generate|use)$")
	message (FATAL_ERROR "MATA_PGO must be one of off, generate, use; got '${MATA_PGO}'")
endif ()

# Width of `mata::nfa::State`. It is written into the generated, installed `mata/config.hh`, so a
#  consumer always compiles against the width the library was built with. 64 is the escape hatch for
#  automata with more than 2^32 - 1 states (the largest value is reserved as the "no state" sentinel).
set (
	MATA_STATE_BITS
	"32"
	CACHE STRING "Width of mata::nfa::State in bits: 32 or 64"
)
set_property (CACHE MATA_STATE_BITS PROPERTY STRINGS 32 64)
if (NOT MATA_STATE_BITS MATCHES "^(32|64)$")
	message (FATAL_ERROR "MATA_STATE_BITS must be 32 or 64; got '${MATA_STATE_BITS}'")
endif ()
configure_file ("${PROJECT_SOURCE_DIR}/cmake/config.hh.in" "${PROJECT_BINARY_DIR}/include/mata/config.hh" @ONLY)

if (NOT MATA_SANITIZE STREQUAL "")
	if (NOT CMAKE_CXX_COMPILER_ID MATCHES "GNU|Clang|AppleClang")
		message (FATAL_ERROR "MATA_SANITIZE is not supported for compiler '${CMAKE_CXX_COMPILER_ID}'")
	endif ()
	# Build the sanitizer flag: -fsanitize=address,undefined etc.
	set (MATA_SANITIZE_FLAGS -fsanitize=${MATA_SANITIZE} -fno-omit-frame-pointer -g -O1 -fno-sanitize-recover=undefined)
	message ("-- Building Mata with sanitizers: ${MATA_SANITIZE}")
endif ()

if (MATA_ENABLE_IPO)
	include (CheckIPOSupported)
	check_ipo_supported (RESULT MATA_IPO_SUPPORTED OUTPUT MATA_IPO_ERROR)
	if (NOT MATA_IPO_SUPPORTED)
		message (FATAL_ERROR "MATA_ENABLE_IPO is on, but this toolchain does not support IPO: ${MATA_IPO_ERROR}")
	endif ()
	message ("-- Building Mata with interprocedural optimization")
endif ()

if (NOT MATA_PGO STREQUAL "off")
	if (CMAKE_CXX_COMPILER_ID STREQUAL "GNU")
		if (MATA_PGO STREQUAL "generate")
			set (MATA_PGO_FLAGS -fprofile-generate=${MATA_PGO_DIR})
			set (MATA_PGO_LINK_FLAGS -fprofile-generate)
		else ()
			# Without `-fprofile-partial-training`, GCC optimizes code the training run never
			#  reached for size, which penalises paths the corpus simply does not cover.
			set (MATA_PGO_FLAGS -fprofile-use=${MATA_PGO_DIR} -fprofile-partial-training -Wno-missing-profile)
		endif ()
	elseif (CMAKE_CXX_COMPILER_ID MATCHES "Clang")
		if (MATA_PGO STREQUAL "generate")
			set (MATA_PGO_FLAGS -fprofile-instr-generate=${MATA_PGO_DIR}/%m.profraw)
			set (MATA_PGO_LINK_FLAGS -fprofile-instr-generate)
		else ()
			# Produced by `llvm-profdata merge` over the raw profiles of the generate stage.
			set (MATA_PGO_FLAGS -fprofile-instr-use=${MATA_PGO_DIR}/mata.profdata)
		endif ()
	else ()
		message (FATAL_ERROR "MATA_PGO is not supported for compiler '${CMAKE_CXX_COMPILER_ID}'")
	endif ()
	message ("-- Building Mata with PGO stage '${MATA_PGO}', profile data in '${MATA_PGO_DIR}'")
	if (MATA_PGO STREQUAL "generate")
		message (WARNING "MATA_PGO=generate produces an instrumented libmata that writes profile data while it "
						 "runs. It is a measurement artefact, not a deliverable: do not package it, and install "
						 "a MATA_PGO=use or MATA_PGO=off build instead."
		)
	endif ()
endif ()

# Attach the optional optimization settings to a target built from Mata's own sources.
function (mata_add_optimizations TARGET)
	if (MATA_ENABLE_IPO)
		set_property (TARGET ${TARGET} PROPERTY INTERPROCEDURAL_OPTIMIZATION TRUE)
		# CMake passes `-fno-fat-lto-objects` to GCC, which leaves the archive without machine code.
		#  An installed library has to stay linkable without LTO, so put the object code back.
		if (CMAKE_CXX_COMPILER_ID STREQUAL "GNU")
			target_compile_options (${TARGET} PRIVATE -ffat-lto-objects)
		endif ()
	endif ()
	if (MATA_ARCH_NATIVE)
		target_compile_options (${TARGET} PRIVATE "$<$<CXX_COMPILER_ID:GNU,Clang,AppleClang>:-march=native>")
	endif ()
	if (NOT MATA_PGO STREQUAL "off")
		target_compile_options (${TARGET} PRIVATE ${MATA_PGO_FLAGS})
		# The instrumentation of the `generate` stage pulls in the profiling runtime, so everything
		#  that links this target needs the flag as well; without it the unit tests, the benchmarks
		#  and the examples fail to link against an instrumented `libmata.a` — and so would a
		#  consumer of an installed one, which is why the flag is exported too. The exported form
		#  carries no `=<dir>`: the output location is baked into the objects at compile time and a
		#  build-local path means nothing in `mataTargets.cmake`. The `use` stage links plainly.
		if (MATA_PGO STREQUAL "generate")
			target_link_options (
				${TARGET} PUBLIC "$<BUILD_INTERFACE:${MATA_PGO_FLAGS}>" "$<INSTALL_INTERFACE:${MATA_PGO_LINK_FLAGS}>"
			)
		endif ()
	endif ()
	if (NOT MATA_SANITIZE STREQUAL "")
		target_compile_options (${TARGET} PRIVATE ${MATA_SANITIZE_FLAGS})
		# Instrumented objects reference the sanitizer runtime, so everything linking this target
		#  needs `-fsanitize` too; without it the unit tests, the benchmarks and the examples fail
		#  with undefined `__asan_*`/`__ubsan_*` references. Only the `-fsanitize` part is exported:
		#  `-O1`, `-g` and `-fno-omit-frame-pointer` shape this build, not a consumer's.
		target_link_options (
			${TARGET} PUBLIC "$<BUILD_INTERFACE:${MATA_SANITIZE_FLAGS}>"
			"$<INSTALL_INTERFACE:-fsanitize=${MATA_SANITIZE}>"
		)
		# -D_GLIBCXX_ASSERTIONS enables libstdc++ debug assertions; Clang ignores unknown -D flags
		target_compile_options (${TARGET} PRIVATE -D_GLIBCXX_ASSERTIONS)
	endif ()

endfunction ()

# Registering the install rules unconditionally means a `FetchContent`/`add_subdirectory()` consumer
#  installs libmata and the Mata and simlib headers along with its own artefacts.
if (CMAKE_PROJECT_NAME STREQUAL PROJECT_NAME)
	set (MATA_INSTALL_DEFAULT ON)
else ()
	set (MATA_INSTALL_DEFAULT OFF)
endif ()
option (MATA_INSTALL "Generate install rules for Mata" ${MATA_INSTALL_DEFAULT})

# Only do these if this is the main project, and not if it is included through add_subdirectory
if (CMAKE_PROJECT_NAME STREQUAL PROJECT_NAME)
	# Store compile commands into 'build/compile_commands.json', which are needed, beside others, for linters.
	set (CMAKE_EXPORT_COMPILE_COMMANDS ON)

	option (MATA_BUILD_EXAMPLES "Build Mata examples" ON)

	message ("-- Default C++ compiler: ${CMAKE_CXX_COMPILER}")

	include (FetchContent)

	### CCACHE ###
	# ccache caches the preprocessed translation units, which makes repeated builds of the same
	#  sources (switching branches, reconfiguring) much cheaper. It is used when it is installed; set
	#  `MATA_USE_CCACHE=OFF` to measure cold compile times.
	# Setting `CMAKE_CXX_COMPILER_LAUNCHER` rather than `RULE_LAUNCH_COMPILE` keeps it working with
	#  every generator: https://stackoverflow.com/questions/64592095
	option (MATA_USE_CCACHE "Use ccache as the compiler launcher when it is installed" ON)
	if (MATA_USE_CCACHE)
		find_program (CCACHE_PROGRAM ccache)
		if (CCACHE_PROGRAM)
			set (CMAKE_CXX_COMPILER_LAUNCHER "${CCACHE_PROGRAM}")
		endif ()
	endif ()

	### Doxygen - voluntary ###
	find_package (Doxygen)
	if (DOXYGEN_FOUND)
		configure_file (${CMAKE_CURRENT_SOURCE_DIR}/Doxyfile.in ${CMAKE_CURRENT_BINARY_DIR}/Doxyfile @ONLY)
		add_custom_target (
			docs
			${DOXYGEN_EXECUTABLE} ${CMAKE_CURRENT_BINARY_DIR}/Doxyfile
			WORKING_DIRECTORY ${CMAKE_CURRENT_BINARY_DIR}
			COMMENT "Generating API documentation with Doxygen"
			VERBATIM
		)
	else ()
		message (WARNING "Doxygen not found. Documentation will not be built")
	endif ()

	### Testing ###
	include (CTest) # also enables testing, if it was not disabled from command line

	if (BUILD_TESTING)
		# Catch2 library for writing tests
		if (FETCHCONTENT_FULLY_DISCONNECTED)
			find_package (Catch2 REQUIRED)
		else ()
			FetchContent_Declare (
				Catch2
				GIT_REPOSITORY https://github.com/catchorg/Catch2.git
				GIT_TAG v3.16.0
			)
			FetchContent_MakeAvailable (Catch2)
			list (APPEND CMAKE_MODULE_PATH ${Catch2_SOURCE_DIR}/contrib)
			get_target_property (catch2_includes Catch2 INTERFACE_INCLUDE_DIRECTORIES)
			target_include_directories (Catch2 SYSTEM INTERFACE ${catch2_includes})
			# The standard of the tests: a compiler defaulting to an older one (MSVC: C++14) would otherwise build
			#  Catch2 without the std::string_view support its headers declare to the tests.
			target_compile_features (Catch2 PUBLIC cxx_std_23)
		endif ()
		include (Catch) # Adds Catch2::Catch2WithMain and Catch2::Catch2
	endif ()

endif ()

# -fPIC, needed for python binding
set (CMAKE_POSITION_INDEPENDENT_CODE ON)

if (MSVC)
	# MSVC and clang-cl. C4068: the vendored headers carry `#pragma GCC diagnostic`.
	set (MATA_COMMON_WARNINGS /W4 /wd4068)
	set (MATA_CLANG_WARNINGS)
	if (MATA_WERROR)
		message ("-- Treating warnings in mata as errors")
		list (APPEND MATA_COMMON_WARNINGS /WX)
	endif ()
else ()
	# Common warnings compiler flags.
	set (
		MATA_COMMON_WARNINGS
		-Wextra
		-Wall
		-Wfloat-equal
		-Wctor-dtor-privacy
		-Weffc++
		-Woverloaded-virtual
		-Wold-style-cast
		-Wunused-parameter
		-Wsign-compare
		-Wpedantic
		-Wconversion
		-Wsign-conversion
		-Wreturn-type
	)
	# Clang-specific warnings compiler flags.
	set (MATA_CLANG_WARNINGS -Winconsistent-missing-override -Wgnu-anonymous-struct -Wnested-anon-types
							 -Wno-system-headers
	)

	# Set whether to treat warnings as errors.
	if (MATA_WERROR)
		message ("-- Treating warnings in mata as errors")
		list (APPEND MATA_COMMON_WARNINGS -Werror)
	endif ()
endif ()

# Attach Mata's warning flags to a target in every build configuration.
# Do not guard these with `$<CONFIG:DEBUG>`/`$<CONFIG:RELEASE>`: that silently drops the warnings
#  (and `-Werror`) from `RelWithDebInfo`, `MinSizeRel` and from builds with no configuration set.
function (mata_add_warnings TARGET)
	target_compile_options (
		${TARGET} PRIVATE ${MATA_COMMON_WARNINGS} "$<$<CXX_COMPILER_ID:Clang,AppleClang>:${MATA_CLANG_WARNINGS}>"
	)
endfunction ()

# if DEBUG, also test coverage
if (MATA_ENABLE_COVERAGE)
	if (NOT (CMAKE_BUILD_TYPE STREQUAL "Debug"))
		message (WARNING "Code coverage results with an optimised (non-Debug) build may be misleading")
	endif ()
	set (CMAKE_CXX_FLAGS "${CMAKE_CXX_FLAGS} -g --coverage")
endif ()

# Git hash embedded into `mata::g_GIT_SHA1`. It is read by a build step of `libmata` (see
#  `cmake/GetGitSha.cmake` and `src/CMakeLists.txt`), so no build directory depends on
#  `${GIT_DIR}/HEAD` at configure time; only the path of the git binary is resolved here.
find_package (Git QUIET)

##### SUBDIRECTORIES #####
add_subdirectory (src)
add_subdirectory (3rdparty/re2 EXCLUDE_FROM_ALL)
add_subdirectory (3rdparty/simlib EXCLUDE_FROM_ALL)

# The bundled sources end up inside `libmata.a` as plain objects, so they stay invisible to the
#  sanitizers unless they are instrumented here too; mata exercises them through its own API, and an
#  uninstrumented object is a hole in exactly the coverage the sanitizers job exists to provide. Only
#  the sanitizer flags are shared: warnings and the other optimization toggles remain upstream's call.
if (NOT MATA_SANITIZE STREQUAL "")
	foreach (MATA_BUNDLED re2 simlib)
		target_compile_options (${MATA_BUNDLED} PRIVATE ${MATA_SANITIZE_FLAGS})
	endforeach ()
endif ()

if ((CMAKE_PROJECT_NAME STREQUAL PROJECT_NAME) AND MATA_BUILD_EXAMPLES)
	message ("-- Building examples")
	add_subdirectory (examples)
endif ()

# Build tests only if Mata is the main project and we enabled testing
if ((CMAKE_PROJECT_NAME STREQUAL PROJECT_NAME) AND BUILD_TESTING)
	message ("-- Building tests")
	add_subdirectory (tests)
	add_subdirectory (tests-integration)
endif ()

##### INSTALLING AND UNINSTALLING #####
if (MATA_INSTALL)
	include (GNUInstallDirs)
	include (CMakePackageConfigHelpers)

	install (
		TARGETS libmata simlib_headers
		EXPORT mataTargets
		ARCHIVE DESTINATION ${CMAKE_INSTALL_LIBDIR}
		LIBRARY DESTINATION ${CMAKE_INSTALL_LIBDIR}
		RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR}
				FILE_SET HEADERS
				DESTINATION ${CMAKE_INSTALL_INCLUDEDIR}
	)
	install (
		EXPORT mataTargets
		NAMESPACE mata::
		DESTINATION ${CMAKE_INSTALL_LIBDIR}/cmake/mata
	)

	configure_package_config_file (
		cmake/mataConfig.cmake.in "${CMAKE_CURRENT_BINARY_DIR}/mataConfig.cmake"
		INSTALL_DESTINATION ${CMAKE_INSTALL_LIBDIR}/cmake/mata
	)
	# Without this file `find_package(mata 1 REQUIRED)` reports the installed package as
	#  "version: unknown" and rejects it.
	write_basic_package_version_file (
		"${CMAKE_CURRENT_BINARY_DIR}/mataConfigVersion.cmake" COMPATIBILITY SameMajorVersion
	)
	install (FILES "${CMAKE_CURRENT_BINARY_DIR}/mataConfig.cmake" "${CMAKE_CURRENT_BINARY_DIR}/mataConfigVersion.cmake"
			 DESTINATION ${CMAKE_INSTALL_LIBDIR}/cmake/mata
	)
endif ()

# Uninstall target from https://gitlab.kitware.com/cmake/community/-/wikis/FAQ#can-i-do-make-uninstall-with-cmake
# Add it only if we are building mata as the main project
if (CMAKE_PROJECT_NAME STREQUAL PROJECT_NAME AND NOT TARGET uninstall)
	configure_file (
		"${CMAKE_CURRENT_SOURCE_DIR}/cmake_uninstall.cmake.in" "${CMAKE_CURRENT_BINARY_DIR}/cmake_uninstall.cmake"
		IMMEDIATE @ONLY
	)

	add_custom_target (uninstall COMMAND ${CMAKE_COMMAND} -P ${CMAKE_CURRENT_BINARY_DIR}/cmake_uninstall.cmake)
endif ()
