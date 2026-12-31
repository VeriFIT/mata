# `config.cc` embeds the hash of the git HEAD, which changes with every commit and every checkout.
#  Generating it with `configure_file()` here made `${GIT_DIR}/HEAD` a configure dependency of every
#  build directory, so the next build after any such change re-ran the whole configure step before
#  compiling anything. The script below runs as a build step and rewrites `config.cc` only when the
#  hash really changed, so a new HEAD recompiles one object instead.
set (MATA_CONFIG_CC "${CMAKE_CURRENT_BINARY_DIR}/config.cc")
add_custom_target (
	mata-config-cc
	BYPRODUCTS "${MATA_CONFIG_CC}"
	COMMAND
		"${CMAKE_COMMAND}" "-DGIT_EXECUTABLE=${GIT_EXECUTABLE}" "-DSOURCE_DIR=${MATA_REPOSITORY_DIR}"
		"-DCONFIG_IN=${CMAKE_CURRENT_SOURCE_DIR}/config.cc.in" "-DCONFIG_OUT=${MATA_CONFIG_CC}" -P
		"${MATA_CPP_DIR}/cmake/GetGitSha.cmake"
	COMMENT "Checking the git revision embedded in libmata"
	VERBATIM
)
set_source_files_properties ("${MATA_CONFIG_CC}" PROPERTIES GENERATED TRUE)

# create glob all source files with .cc and .hh extensions
file (GLOB_RECURSE MATA_SOURCES CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/*.cc")
file (GLOB_RECURSE MATA_HEADERS CONFIGURE_DEPENDS "${MATA_CPP_DIR}/include/*.hh" "${MATA_CPP_DIR}/include/*.tpp")

# Static unless `BUILD_SHARED_LIBS` is on.
add_library (libmata ${MATA_SOURCES} "${MATA_CONFIG_CC}")

# Same spelling for `add_subdirectory()`/`FetchContent` consumers and for `find_package(mata)` ones.
add_library (mata::libmata ALIAS libmata)

# The build step above has to run before any object of `libmata` is compiled: `config.cc` is one of
#  its sources.
add_dependencies (libmata mata-config-cc)

if (MATA_BUNDLE_RUST)
	include (MataCpp)
	mata_add_crate (libmata)
endif ()

target_compile_features (libmata PUBLIC cxx_std_23)
# Public assertion macros use __VA_OPT__, which MSVC's legacy preprocessor does not implement.
if (MSVC)
	target_compile_options (libmata INTERFACE "$<$<COMPILE_LANGUAGE:CXX>:/Zc:preprocessor>")
endif ()

set_target_properties (libmata PROPERTIES OUTPUT_NAME mata)

get_target_property (MATA_LIBRARY_TYPE libmata TYPE)
if (MATA_LIBRARY_TYPE STREQUAL "SHARED_LIBRARY")
	if (WIN32)
		message (FATAL_ERROR "A shared libmata is not supported on Windows: its API has no dllexport annotations.")
	endif ()
	# The ABI changes between minor releases, so the soname carries both components.
	set_target_properties (
		libmata PROPERTIES VERSION ${PROJECT_VERSION} SOVERSION ${PROJECT_VERSION_MAJOR}.${PROJECT_VERSION_MINOR}
	)
endif ()

# The Rust standard library uses threads, and with an older glibc they are in a library of their own.
find_package (Threads REQUIRED)
target_link_libraries (libmata PRIVATE Threads::Threads)

if (MATA_USE_MIMALLOC AND EMSCRIPTEN)
	# The allocator is a property of the whole module, so every link that consumes libmata selects it.
	target_link_options (libmata INTERFACE "-sMALLOC=mimalloc")
elseif (MATA_USE_MIMALLOC)
	target_link_libraries (libmata PRIVATE ${MATA_MIMALLOC_TARGET})
endif ()

target_include_directories (
	libmata
	# The installed include directory comes from the header file set's install destination, which may be an absolute
	#  path outside the install prefix (e.g. a separate Nix `dev` output).
	PUBLIC $<BUILD_INTERFACE:${MATA_CPP_DIR}/include> $<BUILD_INTERFACE:${PROJECT_BINARY_DIR}/include>
)

# The installed headers: the sources, and the generated `mata/config.hh`.
target_sources (
	libmata
	PUBLIC FILE_SET
		   HEADERS
		   BASE_DIRS
		   ${MATA_CPP_DIR}/include
		   ${PROJECT_BINARY_DIR}/include
		   FILES
		   ${MATA_HEADERS}
		   ${PROJECT_BINARY_DIR}/include/mata/config.hh
)

# Add Mata's compile warnings.
mata_add_warnings (libmata)

# Add the opt-in optimization settings (IPO, `-march=native`).
mata_add_optimizations (libmata)

if (MATA_EXPENSIVE_ASSERTS)
	target_compile_definitions (libmata PUBLIC MATA_EXPENSIVE_ASSERTS)
endif ()
