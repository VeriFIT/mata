import errno
import os
import platform
import re
import shlex
import shutil
import subprocess

from Cython.Build import cythonize
from setuptools import Extension, setup
from setuptools.command.build_ext import build_ext as _build_ext
from setuptools.command.sdist import sdist as _sdist

if "microsoft" in platform.uname().release.lower():
    # Patch for calling the python from WSL. The copystat fails on copied directories
    orig_copyxattr = shutil._copyxattr

    def patched_copyxattr(src, dst, *, follow_symlinks=True):
        try:
            orig_copyxattr(src, dst, follow_symlinks=follow_symlinks)
        except OSError as ex:
            if ex.errno != errno.EACCES:
                raise

    shutil._copyxattr = patched_copyxattr

root_dir = os.path.abspath(os.path.dirname(__file__))
project_dir = os.path.abspath(os.path.join(os.path.join(root_dir, "..", "..")))
sdist_dir = os.path.join(os.path.join(root_dir, "mata"))
src_dir = sdist_dir if os.path.exists(sdist_dir) else project_dir
mata_build_dir = "build"

# Build stuff
project_library_dirs = [
    os.path.join(src_dir, mata_build_dir, "src"),
    os.path.join(src_dir, mata_build_dir, "3rdparty", "cudd"),
    os.path.join(src_dir, mata_build_dir, "3rdparty", "simlib"),
    os.path.join(src_dir, mata_build_dir, "3rdparty", "re2"),
]

with open(os.path.join(src_dir, "README.md")) as readme_handle:
    README_MD = readme_handle.read()

project_includes = [
    os.path.join(src_dir, "include"),
    # The generated `mata/config.hh`.
    os.path.join(src_dir, mata_build_dir, "include"),
    os.path.join(src_dir, "3rdparty"),
    os.path.join(src_dir, "3rdparty", "re2"),
    os.path.join(src_dir, "3rdparty", "simlib", "include"),
    os.path.join(src_dir, "3rdparty", "cudd", "include"),
]

extra_compile_args = ["-std=c++23"]
if platform.system() == "Darwin":
    extra_compile_args.append("-mmacosx-version-min=13.3")


def _runtime_path_args(module: str) -> list[str]:
    """Linker arguments that find the shared libmata in the `libmata` package directory from the module's directory.

    All modules share one libmata, so they share its state too (e.g. the selected allocator of `Delta`), and an
    automaton made by one module is safe to change and free in another.

    Assumes the library lives in the `libmata` package root (where `_copy_libmata` stages it), and every named
    module sits at `libmata.<...>`: one rpath `..` hop for `libmata.<pkg>` (depth 0), two for `libmata.<sub>.<pkg>`
    (depth 1), and so on. A module added at a different depth stays correct as long as the library stays at the
    `libmata` package root counted by this helper.
    """
    depth = module.count(".") - 1
    origin = "@loader_path" if platform.system() == "Darwin" else "$ORIGIN"
    return [f"-Wl,-rpath,{origin}{'/..' * depth}"]


extensions = [
    Extension(
        f"libmata.{pkg}",
        sources=[f"libmata{os.sep}{pkg.replace('.', os.sep)}.pyx"],
        include_dirs=project_includes,
        libraries=["mata"],
        library_dirs=project_library_dirs,
        language="c++",
        extra_compile_args=extra_compile_args,
        extra_link_args=_runtime_path_args(f"libmata.{pkg}"),
    )
    for pkg in (
        "nfa.nfa",
        "nft.nft",
        "alphabets",
        "utils",
        "parser",
        "nfa.strings",
        "plotting",
    )
]


def _clean_up():
    """Removes old files."""
    shutil.rmtree(sdist_dir, ignore_errors=True)


def _copy_sources():
    """Copies sources to specified `mata` folder.

    This is used in `dist` command, to copy sources that will be included in the
    tar.gz and that it will be able to compile on other systems using pip.

    Inspired by z3 setup.py
    """
    _clean_up()
    os.mkdir(sdist_dir)

    version_file = os.path.join(project_dir, "VERSION")
    version_file_was_created = False
    if not os.path.exists(version_file):
        version = get_version()
        with open(version_file, "w") as version_handle:
            version_handle.write(version)
            version_file_was_created = True
    shutil.copy(version_file, sdist_dir)
    shutil.copy(os.path.join(project_dir, "LICENSE"), sdist_dir)
    shutil.copy(os.path.join(project_dir, "README.md"), sdist_dir)
    shutil.copy(os.path.join(project_dir, "Makefile"), sdist_dir)
    shutil.copy(os.path.join(project_dir, "CMakeLists.txt"), sdist_dir)
    shutil.copy(os.path.join(project_dir, "Doxyfile.in"), sdist_dir)
    shutil.copy(os.path.join(project_dir, "cmake_uninstall.cmake.in"), sdist_dir)
    for mata_dir in ("src", "include", "3rdparty", "cmake"):
        shutil.copytree(
            os.path.join(project_dir, mata_dir),
            os.path.join(sdist_dir, mata_dir),
        )
    if version_file_was_created:
        os.remove(version_file)


class sdist(_sdist):
    def run(self):
        self.execute(_copy_sources, (), msg="Copying source files")
        _sdist.run(self)
        self.execute(_clean_up, (), msg="Cleaning up")


class build_ext(_build_ext):
    def run(self):
        self.execute(_build_mata, (), msg="Building libmata library")
        lib_dir = os.path.join(src_dir, mata_build_dir, "src")
        soname_pattern = re.compile(
            r"libmata\.\d+\.\d+\.dylib" if platform.system() == "Darwin" else r"libmata\.so\.\d+\.\d+"
        )
        staged = [os.path.join(lib_dir, n) for n in os.listdir(lib_dir) if soname_pattern.fullmatch(n)]
        # distutils relinks an extension only when its sources (or anything listed in `depends`) are newer than
        # the cached .so file. Stage every libmata soname here as extra inputs, so a new file (added by a minor
        # version bump) is strictly newer than a previously cached extension.
        for extension in self.extensions:
            extension.depends = list(extension.depends) + staged
        # Force relink: if a cached extension happens to be newer than every input, the timestamp-based decision
        # above alone can still skip it, leaving the cached .so with a stale DT_NEEDED entry while `_copy_libmata`
        # removes the matching library from the package. The extra link on each `build_ext -i` invocation is one
        # shared-library relink per extension, cheap next to the `make release-lib` I just ran.
        self.force = True
        _build_ext.run(self)
        self.execute(self._copy_libmata, (), msg="Copying libmata into the package")

    def _copy_libmata(self):
        """Copies the shared libmata, under its soname, next to the modules that load it through their rpath."""
        library_dir = os.path.join(src_dir, mata_build_dir, "src")
        # The soname carries `<major>.<minor>` from the project VERSION. Compute it, so a stale soname from a
        # previous minor version left in the build directory is never selected (mtime-based picks could land on
        # the stale copy when the build system considers the current soname up-to-date).
        version = os.environ["MATA_VERSION"] if "MATA_VERSION" in os.environ else get_version()
        major, minor, _, *_ = *version.split("."), "", ""
        soname = f"libmata.{major}.{minor}.dylib" if platform.system() == "Darwin" else f"libmata.so.{major}.{minor}"
        source = os.path.join(library_dir, soname)
        if not os.path.exists(source):
            candidates = sorted(
                n
                for n in os.listdir(library_dir)
                if re.fullmatch(
                    r"libmata\.\d+\.\d+\.dylib" if platform.system() == "Darwin" else r"libmata\.so\.\d+\.\d+",
                    n,
                )
            )
            raise RuntimeError(f"expected shared libmata {soname} in {library_dir}, found {candidates or 'none'}")
        package_dir = os.path.dirname(self.get_ext_fullpath("libmata.utils"))
        os.makedirs(package_dir, exist_ok=True)
        # Remove any previously staged libmata from the package so an incremental build cannot leave a stale
        # soname beside the fresh one and pick it up at import time.
        other_soname = re.compile(
            r"libmata\.\d+\.\d+\.dylib" if platform.system() == "Darwin" else r"libmata\.so\.\d+\.\d+"
        )
        for old in os.listdir(package_dir):
            if old != soname and other_soname.fullmatch(old):
                os.remove(os.path.join(package_dir, old))
        shutil.copyfile(source, os.path.join(package_dir, soname))


def get_version():
    """Parses the version of the library from the VERSION file.
    Note: The VERSION file should be present ONLY in the following cases:
    1. the binding is installed from github action (one of the action automatically
    creates this file)
    2. the binding is installed from sdist
    """

    def normalize_version(version: str) -> str:
        """Normalizes version string to PEP 440 format.

        - Strips leading 'v' from git tags (e.g., v1.2.3 -> 1.2.3)
        - Translates prerelease tags to PEP 440 format (e.g., -dev.N -> .devN)

        :param str version: raw version string from git tag or VERSION file
        :return: PEP 440 compliant version string
        """
        version = version.strip()

        version = version.removeprefix("v")
        version = re.sub(r"-dev\.", ".dev", version)

        return version

    for candidate in [
        os.path.join(root_dir, "VERSION"),  # bindings/python/VERSION.
        os.path.join(src_dir, "VERSION"),  # Repo root or sdist mata/.
    ]:
        if os.path.exists(candidate):
            with open(candidate, "r") as f:
                content = f.read().split()
            if not content:
                raise RuntimeError(f"VERSION file '{candidate}' is empty.")
            return normalize_version(content[0])
    version, _ = run_safely_external_command("git describe --tags --abbrev=0 HEAD")
    if not re.match(r"v\d+\.\d+\.\d+(.*)", version):
        raise AssertionError("The library version is invalid")

    return normalize_version(version)


def _build_mata():
    """Builds mata library.

    Building from an sdist needs `make` and `cmake` on the machine: `cmake` is declared in
    `build-system.requires`, `make` cannot come from PyPI. Installing a wheel needs neither.
    """
    with subprocess.Popen(
        shlex.split(f"make release-lib BUILD_DIR={mata_build_dir} BUILD_SHARED_LIBS=ON"),
        cwd=src_dir,
        bufsize=1,
        universal_newlines=True,
        stdout=subprocess.PIPE,
        shell=False,
    ) as process:
        for line in process.stdout:
            print(line, end="")
        process.wait()
        if process.returncode != 0:
            raise RuntimeError(f"make release-lib failed with exit code {process.returncode}")


def run_safely_external_command(cmd: str, check_results=True, quiet=True, timeout=None, **kwargs):
    """Safely runs the piped command, without executing of the shell.

    Courtesy of: https://blog.avinetworks.com/tech/python-best-practices

    :param str cmd: string with command that we are executing
    :param bool check_results: check correct command exit code and raise exception in case of fail
    :param bool quiet: if set to False, then it will print the output of the command
    :param int timeout: timeout of the command
    :param dict kwargs: additional args to subprocess call
    :return: returned standard output and error
    :raises subprocess.CalledProcessError: when any of the piped commands fails
    """
    # Split
    unpiped_commands = list(map(str.strip, cmd.split(" | ")))
    cmd_no = len(unpiped_commands)

    # Run the command through pipes
    objects: list[subprocess.Popen] = []
    for i in range(cmd_no):
        executed_command = shlex.split(unpiped_commands[i])

        # set streams
        stdin = None if i == 0 else objects[i - 1].stdout
        stderr = subprocess.STDOUT if i < (cmd_no - 1) else subprocess.PIPE

        # run the piped command and close the previous one
        piped_command = subprocess.Popen(
            executed_command,
            shell=False,
            stdin=stdin,
            stdout=subprocess.PIPE,
            stderr=stderr,
            **kwargs,
        )
        if i != 0:
            objects[i - 1].stdout.close()  # type: ignore
        objects.append(piped_command)

    try:
        # communicate with the last piped object
        cmdout, cmderr = objects[-1].communicate(timeout=timeout)

        for i in range(len(objects) - 1):
            objects[i].wait(timeout=timeout)

    except subprocess.TimeoutExpired:
        for process in objects:
            process.terminate()
        raise

    # collect the return codes
    if check_results:
        for i in range(cmd_no):
            if objects[i].returncode:
                if not quiet and (cmdout or cmderr):
                    print(f"captured stdout: {cmdout.decode('utf-8')}", "red")
                    print(f"captured stderr: {cmderr.decode('utf-8')}", "red")
                raise subprocess.CalledProcessError(objects[i].returncode, unpiped_commands[i])

    return cmdout.decode("utf-8"), cmderr.decode("utf-8")


setup(
    version=get_version(),
    ext_modules=cythonize(
        extensions,
        # `allow_none_for_extension_args` defaults to True, which lets `def f(Nfa a)` dereference a
        #  `None` argument and segfault the interpreter. With it off, Cython raises TypeError instead.
        compiler_directives={
            "language_level": "3",
            "allow_none_for_extension_args": False,
            # Puts signatures into docstrings, where the API reference reads them.
            "embedsignature": True,
        },
    ),
    cmdclass={"sdist": sdist, "build_ext": build_ext},
)
