# Building and installing the C++ side of Mata: the library itself and all binaries built from it
# (unit tests, integration benchmarks, examples).
#
# The recipes delegate to the root Makefile, which is a thin wrapper around CMake. Every build is
# configured out of source in 'build/<BUILD_MODE>/<CXX>'.

import '../../just/common.just'

# Publish the compilation database of the MODE build at 'build/compile_commands.json', which is where
# '.clangd' and a bare 'clang-tidy' run look for it. Developers who drive the root Makefile directly
# build into 'build/' and get that file from CMake; the 'just' recipes build into
# 'build/<MODE>/<CXX>', so the database has to be published explicitly. Last build wins, which is
# what an editor should follow.
compile-db MODE=BUILD_MODE:
	#!/usr/bin/env bash
	set -euo pipefail
	db='{{ BUILD_ROOT }}/{{ MODE }}/{{ CXX }}/compile_commands.json'
	# A copy, not a symlink: CMake replaces a symlinked 'compile_commands.json' with a regular file of
	# its own, so a later 'make debug' (BUILD_DIR=build) would leave a link-shaped stale database
	# behind. A plain file is simply overwritten by whichever build ran last.
	if [[ -f "$db" ]]; then cp -f "$db" '{{ BUILD_ROOT }}/compile_commands.json'; fi

# Build the whole project (library, unit tests, integration tests, examples). MODE is any build target of the root Makefile, e.g. 'release' or 'debug-werror'.
[default]
build MODE=BUILD_MODE: && (compile-db MODE)
	CXX='{{ CXX }}' make -C '{{ ROOT }}' '{{ MODE }}' BUILD_DIR='{{ BUILD_ROOT }}/{{ MODE }}/{{ CXX }}' JOBS='{{ JOBS }}'

# Build only the library, without tests and examples.
build-lib MODE=BUILD_MODE: && (compile-db MODE)
	CXX='{{ CXX }}' make -C '{{ ROOT }}' '{{ MODE }}-lib' BUILD_DIR='{{ BUILD_ROOT }}/{{ MODE }}/{{ CXX }}' JOBS='{{ JOBS }}'

# Build the whole project with compiler warnings treated as errors.
build-werror MODE=BUILD_MODE: && (compile-db MODE)
	CXX='{{ CXX }}' make -C '{{ ROOT }}' '{{ MODE }}-werror' BUILD_DIR='{{ BUILD_ROOT }}/{{ MODE }}/{{ CXX }}' JOBS='{{ JOBS }}'

# Check that FILES compile without generating code, which takes a fraction of a build. FILES are sources and headers;
# without any, the changed ones are checked. The flags come from the BUILD_MODE build, which is configured if needed.
[positional-arguments]
syntax *FILES:
	#!/usr/bin/env python3
	import json, os, shlex, subprocess, sys
	from concurrent.futures import ThreadPoolExecutor
	from pathlib import Path

	root = Path('{{ ROOT }}')
	cpp = root / 'bindings/cpp'
	build = Path('{{ BUILD_ROOT }}/{{ BUILD_MODE }}/{{ CXX }}')
	database = build / 'compile_commands.json'
	if not database.exists():
	    build_type = {'debug': 'Debug', 'release': 'Release', 'release-debuginfo': 'RelWithDebInfo'}.get('{{ BUILD_MODE }}')
	    if build_type is None:
	        sys.exit("error: build the mode '{{ BUILD_MODE }}' first")
	    subprocess.run(['cmake', '-S', root, '-B', build, '-DCMAKE_CXX_COMPILER={{ CXX }}',
	                    f'-DCMAKE_BUILD_TYPE={build_type}'], check=True, stdout=subprocess.DEVNULL)

	if sys.argv[1:]:
	    files = [Path('{{ invocation_directory() }}', name).resolve() for name in sys.argv[1:]]
	else:
	    git = lambda *args: subprocess.run(['git', '-C', root, *args], check=True, capture_output=True, text=True).stdout
	    changed = git('diff', '--name-only', '--relative', '--diff-filter=d', 'HEAD')
	    changed += git('ls-files', '--others', '--exclude-standard')
	    files = [root / name for name in changed.splitlines() if name.endswith(('.cc', '.hh'))
	             and name.startswith(('bindings/cpp/', 'tests-integration/src/'))]

	def read_commands():
	    return {Path(entry['file']): entry for entry in json.loads(database.read_text())}
	def directories(paths):
	    return {path.relative_to(cpp if path.is_relative_to(cpp) else root).parts[0] for path in paths
	            if path.is_relative_to(root)}
	commands = read_commands()
	if (directories(files) & {'tests', 'tests-integration', 'examples'}) - directories(commands):
	    # Configured by 'build-lib', without the include paths of the tests and examples.
	    subprocess.run(['cmake', '-S', root, '-B', build, '-DBUILD_TESTING=ON', '-DMATA_BUILD_EXAMPLES=ON'],
	                   check=True, stdout=subprocess.DEVNULL)
	    commands = read_commands()

	def flags_for(path):
	    # Headers and new sources are not in the database; the closest source has the flags they need. For the
	    # headers of the library, that is a source of the library.
	    near = cpp / 'src' / path.relative_to(cpp / 'include/mata') if path.is_relative_to(cpp / 'include/mata') else path
	    known = path if path in commands else max(commands, key=lambda c: len(os.path.commonpath([c, near])))
	    args = shlex.split(commands[known]['command'])
	    if Path(args[0]).name == 'ccache':
	        del args[0]
	    del args[args.index('-o'):args.index('-o') + 2]
	    return [arg for arg in args if arg != '-c' and arg != commands[known]['file']], commands[known]['directory']

	def check(path):
	    if not path.is_file():
	        return path, 1, f'error: no such file: {path}\n'
	    args, directory = flags_for(path)
	    # Included rather than compiled, as '#pragma once' warns in a main file.
	    code = f'#include "{path}"\n' if path.suffix != '.cc' else None
	    args += ['-fsyntax-only'] + (['-x', 'c++', '-'] if code else [str(path)])
	    if 'clang' in Path(args[0]).name:
	        # The Nix compiler wrapper adds linker flags.
	        args.append('-Wno-unused-command-line-argument')
	    done = subprocess.run(args, cwd=directory, input=code or '', stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
	    return path, done.returncode, done.stdout

	failed = False
	with ThreadPoolExecutor(int('{{ JOBS }}')) as pool:
	    for path, code, output in pool.map(check, files):
	        print(output, end='')
	        print('FAILED' if code else 'ok', os.path.relpath(path, root), flush=True)
	        failed |= code != 0
	if not files:
	    print('No changed sources or headers.')
	sys.exit(failed)

# Run cppcheck over the compilation database of the build.
check MODE=BUILD_MODE:
	CXX='{{ CXX }}' make -C '{{ ROOT }}' check BUILD_DIR='{{ BUILD_ROOT }}/{{ MODE }}/{{ CXX }}'

# Run clang-tidy over the compilation database of the build, which is rebuilt first so that the
# database matches the current sources. Extra ARGS go to run-clang-tidy, e.g. '-fix' to apply the fixes, '-checks=...' to override the '.clang-tidy' set, or regexes on source paths to lint only the matching files of 'src/'.
[positional-arguments]
lint MODE=BUILD_MODE *ARGS: (build MODE)
	#!/usr/bin/env bash
	# Which headers are analysed is decided by '.clang-tidy'; here we only pick the source files: those of 'src/',
	# narrowed by the file regexes in ARGS. run-clang-tidy unites its file regexes, so 'src/' is a '-source-filter'.
	set -euo pipefail
	# Drop MODE: "$@" is then ARGS, each kept one argument, so '|' or '*' in them reaches run-clang-tidy verbatim.
	shift
	db='{{ BUILD_ROOT }}/{{ MODE }}/{{ CXX }}'
	# clang-tidy does not inherit the system include paths of the compiler that produced the
	# database, so ask the compiler for them and forward them explicitly. Without this every '#include <...>' fails to resolve.
	extra_args=(-extra-arg=-Wno-unknown-warning-option)
	while read -r include_dir; do
		if [[ -d "$include_dir" ]]; then extra_args+=("-extra-arg=-isystem$include_dir"); fi
	done < <('{{ CXX }}' -E -x c++ -v /dev/null 2>&1 |
		sed -n '/^#include <\.\.\.>/,/^End of search/{ s/^ \([^ ]*\)$/\1/p }')
	# run-clang-tidy echoes the full clang-tidy command line for every translation unit; keep the
	# progress counter and drop the rest. 'pipefail' keeps the exit code of run-clang-tidy.
	run-clang-tidy -p "$db" -j '{{ JOBS }}' -quiet -use-color -source-filter='{{ ROOT }}/bindings/cpp/src/.*\.cc$' \
		"${extra_args[@]}" "$@" |
		sed -u -E 's#^(\[[0-9]+/[0-9]+\]\[[^]]*\]) .*#\1#'

# Run clang-tidy as a gate: any reported diagnostic fails the recipe.
# Through the root justfile, as a dependency would join ARGS into a single argument.
[positional-arguments]
lint-werror MODE=BUILD_MODE *ARGS:
	mode="$1"; shift; {{ JUST }} cpp lint "$mode" '-warnings-as-errors=*' "$@"

# Build Mata with profile-guided optimization. Runs the instrumented 'generate' stage, trains it
# with TRAIN (a command run from the build directory), and rebuilds with the recorded profile. The
# result is left in 'build/<MODE>/<CXX>-pgo'. Record the compiler, the flags and the corpus when
# reporting numbers from it; a profile belongs to exactly one compiler and source tree.
pgo MODE='release' TRAIN='./tests/tests':
	#!/usr/bin/env bash
	set -euo pipefail
	build='{{ BUILD_ROOT }}/{{ MODE }}/{{ CXX }}-pgo'
	profile="$build/pgo"
	rm -rf "$profile"
	mkdir -p "$profile"
	echo "=== PGO stage 1/3: instrumented build in $build"
	CXX='{{ CXX }}' make -C '{{ ROOT }}' '{{ MODE }}' BUILD_DIR="$build" JOBS='{{ JOBS }}' \
		MATA_PGO=generate
	echo "=== PGO stage 2/3: training with '{{ TRAIN }}'"
	( cd "$build" && {{ TRAIN }} )
	# Detect the compiler from the CMakeCXXCompiler.cmake file, not from the CXX variable;
	#  an absolute path like /opt/homebrew/bin/clang++ does not start with 'clang'.
	compiler_id=$(grep -h '^set(CMAKE_CXX_COMPILER_ID' "$build"/CMakeFiles/*/CMakeCXXCompiler.cmake 2>/dev/null | head -1 | sed -n 's/^set(CMAKE_CXX_COMPILER_ID "\([^"]*\)").*/\1/p')
	if [[ -z "$compiler_id" ]]; then
		echo "error: could not determine CMAKE_CXX_COMPILER_ID from the generate-stage build" >&2
		exit 1
	fi
	case "$compiler_id" in
		Clang|AppleClang)
			profraw_count=$(find "$profile" -name "*.profraw" 2>/dev/null | wc -l)
			if [[ $profraw_count -eq 0 ]]; then
				echo "error: no raw profiles (.profraw) found in $profile; the training command may not have run an instrumented binary" >&2
				exit 1
			fi
			llvm-profdata merge -output="$profile/mata.profdata" "$profile"/*.profraw
			;;
		GNU)
			gcda_count=$(find "$build" -name "*.gcda" 2>/dev/null | wc -l)
			if [[ $gcda_count -eq 0 ]]; then
				echo "error: no GCC profile data (.gcda) found under $build; the training command may not have run an instrumented binary" >&2
				exit 1
			fi
			;;
		*)
			echo "error: unsupported compiler '$compiler_id' (only GNU and Clang/AppleClang are supported)" >&2
			exit 1
			;;
	esac
	echo "=== PGO stage 3/3: rebuilding with the recorded profile"
	CXX='{{ CXX }}' make -C '{{ ROOT }}' '{{ MODE }}' BUILD_DIR="$build" JOBS='{{ JOBS }}' \
		MATA_PGO=use
	echo "=== PGO build ready in $build"

# Install the built library, headers, and CMake package files.
install MODE=BUILD_MODE:
	CXX='{{ CXX }}' make -C '{{ ROOT }}' install BUILD_DIR='{{ BUILD_ROOT }}/{{ MODE }}/{{ CXX }}'

# Uninstall a previously installed library.
uninstall MODE=BUILD_MODE:
	CXX='{{ CXX }}' make -C '{{ ROOT }}' uninstall BUILD_DIR='{{ BUILD_ROOT }}/{{ MODE }}/{{ CXX }}'

# Remove all build directories.
clean:
	rm -rf '{{ BUILD_ROOT }}'
