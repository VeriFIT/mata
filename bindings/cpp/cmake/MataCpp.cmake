# The Rust part of libmata: the crate `mata-cpp`, which Cargo builds. Its code goes into libmata itself,
#  so libmata stays the only library to install and to link.

# Finds Cargo, checks its version, and stores the target triple of the building machine in `HOST`.
function (mata_find_cargo HOST)
	file (STRINGS "${MATA_REPOSITORY_DIR}/Cargo.toml" required REGEX "^rust-version")
	string (REGEX MATCH "[0-9.]+" required "${required}")
	set (hint "Install Rust from https://rustup.rs, or set MATA_CARGO_EXECUTABLE to the cargo of a newer Rust.")

	find_program (
		MATA_CARGO_EXECUTABLE cargo
		PATHS "$ENV{CARGO_HOME}/bin" "$ENV{HOME}/.cargo/bin" "$ENV{USERPROFILE}/.cargo/bin"
		NO_CMAKE_FIND_ROOT_PATH
	)
	if (NOT MATA_CARGO_EXECUTABLE)
		message (FATAL_ERROR "Mata requires Rust >= ${required}, but cargo was not found. ${hint}")
	endif ()

	execute_process (
		COMMAND "${MATA_CARGO_EXECUTABLE}" --version --verbose
		WORKING_DIRECTORY "${MATA_REPOSITORY_DIR}"
		OUTPUT_VARIABLE version
		ERROR_VARIABLE error
	)
	if (NOT version MATCHES "release: ([0-9.]+)")
		message (FATAL_ERROR "'${MATA_CARGO_EXECUTABLE} --version --verbose' failed. ${error}")
	endif ()
	if (CMAKE_MATCH_1 VERSION_LESS required)
		message (FATAL_ERROR "Mata requires Rust >= ${required} (found ${CMAKE_MATCH_1}). ${hint}")
	endif ()

	string (REGEX MATCH "host: ([^\r\n]+)" host "${version}")
	set (
		${HOST}
		"${CMAKE_MATCH_1}"
		PARENT_SCOPE
	)
endfunction ()

# Stores the target triple to build for in `TARGET`. `HOST` is the triple of the building machine.
function (mata_rust_target TARGET HOST)
	set (
		MATA_RUST_TARGET
		""
		CACHE STRING "Rust target triple to build for; empty to follow the C++ toolchain"
	)
	list (LENGTH CMAKE_OSX_ARCHITECTURES architectures)
	if (MATA_RUST_TARGET)
		set (triple "${MATA_RUST_TARGET}")
	elseif (EMSCRIPTEN)
		set (triple wasm32-unknown-emscripten)
	elseif (APPLE AND architectures EQUAL 1)
		string (REPLACE "arm64" "aarch64" triple "${CMAKE_OSX_ARCHITECTURES}-apple-darwin")
	elseif (APPLE AND architectures GREATER 1)
		message (FATAL_ERROR "The Rust part of libmata is built for one architecture at a time, but "
							 "CMAKE_OSX_ARCHITECTURES is '${CMAKE_OSX_ARCHITECTURES}'."
		)
	elseif (CMAKE_CROSSCOMPILING)
		message (FATAL_ERROR "Set MATA_RUST_TARGET to the Rust target triple of ${CMAKE_SYSTEM_NAME} on "
							 "${CMAKE_SYSTEM_PROCESSOR}, e.g. aarch64-unknown-linux-gnu."
		)
	elseif (MINGW)
		# Rust for Windows usually comes for MSVC.
		string (REPLACE "-msvc" "-gnu" triple "${HOST}")
	else ()
		set (triple "${HOST}")
	endif ()
	set (
		${TARGET}
		"${triple}"
		PARENT_SCOPE
	)
endfunction ()

# Builds the crate and puts its code into `LIBRARY`, a library of the calling directory.
function (mata_add_crate LIBRARY)
	mata_find_cargo (host)
	mata_rust_target (target "${host}")
	message (STATUS "Building the Rust part of libmata for ${target} with ${MATA_CARGO_EXECUTABLE}")

	set (dir "${CMAKE_CURRENT_BINARY_DIR}/mata-cpp")
	set (dirs "${dir}")
	get_property (multi_config GLOBAL PROPERTY GENERATOR_IS_MULTI_CONFIG)
	# Xcode has no sources that differ between configurations. It builds one configuration at a time, so one directory
	#  is enough there.
	if (multi_config AND NOT XCODE)
		list (TRANSFORM CMAKE_CONFIGURATION_TYPES PREPEND "${dir}/" OUTPUT_VARIABLE dirs)
		string (APPEND dir "/$<CONFIG>")
	endif ()

	# The package that Cargo builds. It takes the versions of its dependencies from the lock file of the workspace.
	set (package "${CMAKE_CURRENT_BINARY_DIR}/mata-cpp/package")
	set (MATA_CPP_TEMPLATE_DIR "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/mata-cpp")
	configure_file ("${MATA_CPP_TEMPLATE_DIR}/Cargo.toml.in" "${package}/Cargo.toml" @ONLY)
	configure_file ("${MATA_REPOSITORY_DIR}/Cargo.lock" "${package}/Cargo.lock" COPYONLY)

	set (options)
	if (FETCHCONTENT_FULLY_DISCONNECTED)
		list (APPEND options --offline)
	endif ()
	if (MATA_STATE_BITS EQUAL 64)
		list (APPEND options --features mata-cpp/state64)
	endif ()
	if (MATA_ARCH_NATIVE)
		list (APPEND options --config "target.${target}.rustflags=['-Ctarget-cpu=native']")
	endif ()
	# Cargo shares the jobs of a parallel make. Under other generators, it takes the limit of `cmake --build`.
	if (DEFINED ENV{CMAKE_BUILD_PARALLEL_LEVEL})
		list (APPEND options --jobs "$ENV{CMAKE_BUILD_PARALLEL_LEVEL}")
	endif ()
	set (job_server)
	if (CMAKE_VERSION VERSION_GREATER_EQUAL 3.28)
		set (job_server JOB_SERVER_AWARE TRUE)
	endif ()

	# Runs in every build, because only Cargo knows whether the crates changed. The archive is replaced only by a
	#  different one, so an unchanged crate rebuilds nothing.
	set (profile "$<IF:$<CONFIG:Debug>,cpp-debug,cpp>")
	set (archive_name "${CMAKE_STATIC_LIBRARY_PREFIX}mata_cpp_bundle${CMAKE_STATIC_LIBRARY_SUFFIX}")
	add_custom_target (
		mata-cpp
		COMMAND
			"${MATA_CARGO_EXECUTABLE}" build --quiet --manifest-path "${package}/Cargo.toml" --profile "${profile}"
			--target "${target}" --target-dir "${dir}/target" ${options}
			"$<$<CONFIG:RelWithDebInfo>:--config=profile.cpp.debug=true>"
			"$<$<CONFIG:MinSizeRel>:--config=profile.cpp.opt-level='s'>"
		COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${dir}/target/${target}/${profile}/${archive_name}"
				"${dir}/${archive_name}"
		BYPRODUCTS "${dir}/${archive_name}"
		WORKING_DIRECTORY "${MATA_REPOSITORY_DIR}"
		COMMENT "Building the Rust part of libmata"
		COMMAND_EXPAND_LISTS VERBATIM
		${job_server}
	)
	add_dependencies ("${LIBRARY}" mata-cpp)

	# On Windows, only GNU ld links object files into one.
	set (linker_version)
	if (MINGW)
		execute_process (COMMAND "${CMAKE_LINKER}" --version OUTPUT_VARIABLE linker_version)
	endif ()

	if (EMSCRIPTEN OR (WIN32 AND NOT linker_version MATCHES "GNU ld"))
		# libmata takes in the members of the archive: lib.exe does so by itself, llvm-ar with the modifier L.
		set (object "${archive_name}")
		foreach (rule CMAKE_CXX_ARCHIVE_CREATE CMAKE_CXX_ARCHIVE_APPEND CMAKE_CXX_ARCHIVE_CREATE_IPO
					  CMAKE_CXX_ARCHIVE_APPEND_IPO
		)
			if (DEFINED ${rule})
				string (REGEX REPLACE " (rc|qc|r|q) <TARGET>" " qcL <TARGET>" command "${${rule}}")
				set (
					${rule}
					"${command}"
					PARENT_SCOPE
				)
			endif ()
		endforeach ()
	else ()
		# One object file with all that the interface needs of the Rust standard library, where only the interface itself is
		#  visible. A program can then link libmata together with other Rust code, which brings its own standard library.
		set (object mata_cpp.o)
		mata_prelink_crate ("${dir}/${archive_name}" "${dir}/${object}")
	endif ()
	list (TRANSFORM dirs APPEND "/${object}" OUTPUT_VARIABLE objects)
	set_source_files_properties (${objects} PROPERTIES EXTERNAL_OBJECT TRUE GENERATED TRUE)
	target_sources ("${LIBRARY}" PRIVATE "${dir}/${object}")

	# What the Rust standard library calls, beyond the libraries that a C++ program links anyway.
	if (WIN32)
		target_link_libraries ("${LIBRARY}" PRIVATE ntdll userenv ws2_32 dbghelp synchronization)
	else ()
		target_link_libraries ("${LIBRARY}" PRIVATE ${CMAKE_DL_LIBS})
	endif ()
endfunction ()

# Links `ARCHIVE` into the object file `OBJECT`, whose only global symbols are the functions of the interface.
function (mata_prelink_crate ARCHIVE OBJECT)
	# Cargo optimizes the crates as one unit, so the archive member with one function of the interface has them all. The
	#  names that cxx gives to these functions contain its patch version.
	file (STRINGS "${MATA_CPP_DIR}/mata-cpp/Cargo.toml" cxx REGEX "^cxx = ")
	string (REGEX MATCH "([0-9]+)\"$" cxx "${cxx}")
	set (root "mata$ffi$cxxbridge1$${CMAKE_MATCH_1}$crate_version")
	# The functions of the bridges, to which cxx gives such names.
	set (interface "mata?ffi?*")
	# The functions that end the boxes of the bridges.
	set (boxes "cxxbridge1?box?mata?ffi?*")
	set (keep_debug_info "$<CONFIG:Debug,RelWithDebInfo>")
	if (APPLE)
		set (options)
		if (CMAKE_OSX_ARCHITECTURES)
			list (APPEND options -arch "${CMAKE_OSX_ARCHITECTURES}")
		endif ()
		if (CMAKE_OSX_DEPLOYMENT_TARGET)
			list (APPEND options "-mmacosx-version-min=${CMAKE_OSX_DEPLOYMENT_TARGET}")
		endif ()
		add_custom_command (
			OUTPUT "${OBJECT}"
			COMMAND
				"${CMAKE_CXX_COMPILER}" ${options} -nostdlib -r "-Wl,-u,_${root}" "-Wl,-exported_symbol,_${interface}"
				"-Wl,-exported_symbol,_${boxes}" "$<$<NOT:${keep_debug_info}>:-Wl,-S>" -o "${OBJECT}" "${ARCHIVE}"
			DEPENDS "${ARCHIVE}"
			COMMAND_EXPAND_LISTS VERBATIM
		)
	else ()
		if (NOT CMAKE_LINKER OR NOT CMAKE_OBJCOPY)
			message (FATAL_ERROR "Mata needs the tools ld and objcopy, e.g. from binutils.")
		endif ()
		# `DW.ref.rust_eh_personality` is in a section group, of which a linker keeps one per name in the program. Under
		#  a name of its own, the group is not mistaken for the one of other Rust code.
		add_custom_command (
			OUTPUT "${OBJECT}"
			COMMAND "${CMAKE_LINKER}" -r -u "${root}" -o "${OBJECT}.partial" "${ARCHIVE}"
			COMMAND
				"${CMAKE_OBJCOPY}" --wildcard "--keep-global-symbol=${interface}" "--keep-global-symbol=${boxes}"
				--redefine-sym DW.ref.rust_eh_personality=DW.ref.mata_eh_personality "--remove-section=.llvm*"
				"$<$<NOT:${keep_debug_info}>:--strip-debug>" "${OBJECT}.partial" "${OBJECT}"
			DEPENDS "${ARCHIVE}"
			COMMAND_EXPAND_LISTS VERBATIM
		)
	endif ()
endfunction ()
