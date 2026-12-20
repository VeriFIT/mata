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
		"${CMAKE_COMMAND}" "-DGIT_EXECUTABLE=${GIT_EXECUTABLE}" "-DSOURCE_DIR=${PROJECT_SOURCE_DIR}"
		"-DCONFIG_IN=${CMAKE_CURRENT_SOURCE_DIR}/config.cc.in" "-DCONFIG_OUT=${MATA_CONFIG_CC}" -P
		"${PROJECT_SOURCE_DIR}/cmake/GetGitSha.cmake"
	COMMENT "Checking the git revision embedded in libmata"
	VERBATIM
)
set_source_files_properties ("${MATA_CONFIG_CC}" PROPERTIES GENERATED TRUE)

# create glob all source files with .cc and .hh extensions
file (GLOB_RECURSE MATA_SOURCES CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/*.cc")
file (GLOB_RECURSE MATA_HEADERS CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/include/*.hh"
	  "${PROJECT_SOURCE_DIR}/include/*.tpp"
)

# Static unless `BUILD_SHARED_LIBS` is on. The third-party objects go into libmata in both cases, so libmata is the only
#  library to install and export.
add_library (libmata ${MATA_SOURCES} "${MATA_CONFIG_CC}" $<TARGET_OBJECTS:simlib> $<TARGET_OBJECTS:re2>)

# Same spelling for `add_subdirectory()`/`FetchContent` consumers and for `find_package(mata)` ones.
add_library (mata::libmata ALIAS libmata)

# The build step above has to run before any object of `libmata` is compiled: `config.cc` is one of
#  its sources.
add_dependencies (libmata mata-config-cc)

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
	# Simlib types are part of Mata's public headers; RE2 is not. Keep the bundled RE2 out of the dynamic
	#  symbol table so that it cannot interpose on (or be interposed by) another RE2 in the same process.
	if (APPLE)
		set (MATA_SYMBOL_FILE "${CMAKE_CURRENT_SOURCE_DIR}/libmata.exp")
		target_link_options (libmata PRIVATE "LINKER:-unexported_symbols_list,${MATA_SYMBOL_FILE}")
	else ()
		set (MATA_SYMBOL_FILE "${CMAKE_CURRENT_SOURCE_DIR}/libmata.map")
		target_link_options (libmata PRIVATE "LINKER:--version-script=${MATA_SYMBOL_FILE}")
	endif ()
	set_property (
		TARGET libmata
		APPEND
		PROPERTY LINK_DEPENDS "${MATA_SYMBOL_FILE}"
	)
endif ()

# Just to be safe, RE2 might need it, for WASM it is also needed
find_package (Threads REQUIRED)
target_link_libraries (libmata PRIVATE Threads::Threads)

target_link_libraries (libmata PUBLIC simlib_headers)

if (MATA_USE_MIMALLOC AND EMSCRIPTEN)
	# The allocator is a property of the whole module, so every link that consumes libmata selects it.
	target_link_options (libmata INTERFACE "-sMALLOC=mimalloc")
elseif (MATA_USE_MIMALLOC)
	target_link_libraries (libmata PRIVATE ${MATA_MIMALLOC_TARGET})
endif ()

if (MATA_DELTA_ALLOCATOR STREQUAL "pool")
	set_source_files_properties (
		"${CMAKE_CURRENT_SOURCE_DIR}/delta-allocator.cc" PROPERTIES COMPILE_DEFINITIONS
																	MATA_DELTA_ALLOCATOR_DEFAULT_POOL
	)
endif ()

target_include_directories (
	libmata
	# The installed include directory comes from the header file set's install destination, which may be an absolute
	#  path outside the install prefix (e.g. a separate Nix `dev` output).
	PUBLIC $<BUILD_INTERFACE:${PROJECT_SOURCE_DIR}/include> $<BUILD_INTERFACE:${PROJECT_BINARY_DIR}/include>
	# we need to add include files from the libraries
	PRIVATE $<TARGET_PROPERTY:simlib,INTERFACE_INCLUDE_DIRECTORIES>
			$<TARGET_PROPERTY:re2,INTERFACE_INCLUDE_DIRECTORIES>
)

# The installed headers: the sources, and the generated `mata/config.hh`.
target_sources (
	libmata
	PUBLIC FILE_SET
		   HEADERS
		   BASE_DIRS
		   ${PROJECT_SOURCE_DIR}/include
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
