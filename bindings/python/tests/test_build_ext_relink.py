"""`build_ext` always relinks the extensions and never leaves a cached module pointed at a stale libmata soname."""

import os
import platform
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import pytest


# `_copy_libmata` and the new `build_ext.run` are defined in setup.py, which we don't import directly: the file
# calls `setup(...)` at module level. Stub the `setuptools.setup` call to capture the configuration instead of
# running it so tests can exercise the custom `build_ext` without actually compiling the bindings.
def _load_setup_class():
    import importlib.util

    setup_py = Path(__file__).resolve().parent.parent / "setup.py"
    captured = {}

    def _fake_setup(**kwargs):
        captured.update(kwargs)

    spec = importlib.util.spec_from_file_location("_under_test_setup", setup_py)
    module = importlib.util.module_from_spec(spec)
    cwd = Path.cwd()
    # Cython resolves the extension sources relative to bindings/python, not the pytest caller's directory.
    os.chdir(setup_py.parent)
    try:
        with patch("setuptools.setup", side_effect=_fake_setup):
            spec.loader.exec_module(module)
    finally:
        os.chdir(cwd)
    return captured["cmdclass"]["build_ext"], module


@pytest.fixture
def staged_libmata(tmp_path, monkeypatch):
    """A `libmata/` directory laid out as `_build_mata` would leave it (only the soname file is needed)."""
    staging = tmp_path / "build" / "src"
    staging.mkdir(parents=True)
    (staging / _libmata_soname("1.32")).write_bytes(b"ELF placeholder")
    return staging


def test_build_ext_force_relinks_each_invocation(staged_libmata, monkeypatch):
    """distutils must not skip the relink step when a cached extension has a fresh timestamp against older inputs.

    Verifies the `_build_mata`-then-relink sequence by stubbing `_build_ext.run` and asserting:
      - `self.force` is True so distutils bypasses the timestamp short-circuit,
      - all extensions list every staged `libmata.so.X.Y` in their `depends`.
    The persisted library is not read from disk by the assertions, so no real link happens here.
    """
    module_dir = Path(__file__).resolve().parent.parent
    monkeypatch.chdir(module_dir)
    # Nix exports MATA_BUILD_DIR for the wheel; do not let it override this test's staging directory.
    monkeypatch.setenv("MATA_BUILD_DIR", "not-the-staging-directory")

    captured_run = {}

    def _fake_once(self):
        captured_run["force"] = self.force
        captured_run["depends"] = {ext.name: list(ext.depends) for ext in self.extensions}

    cmd, setup_module = _load_setup_class()
    setup_module.src_dir = str(staged_libmata.parent.parent)
    setup_module.mata_build_dir = "build"
    # The C++ build is an external process boundary; execute build_ext's relink decision itself.
    monkeypatch.setattr(setup_module, "_build_mata", lambda: None)

    from setuptools.dist import Distribution

    dist = Distribution(
        {
            "name": "libmata",
            "version": "0.0.0",
            "ext_modules": [
                SimpleNamespace(
                    name="libmata.utils",
                    depends=["setup.py"],
                    sources=["libmata/utils.pyx"],
                ),
                SimpleNamespace(
                    name="libmata.alphabets",
                    depends=["setup.py"],
                    sources=["libmata/alphabets.pyx"],
                ),
            ],
        }
    )

    # Each fixture extension needs a real object exposing .name / .depends / .sources.
    # Replace them with real Extensions so the accessor that build_ext uses doesn't fail.
    from setuptools.extension import Extension

    dist.ext_modules = [
        Extension(
            name="libmata.utils",
            sources=["libmata/utils.pyx"],
            include_dirs=[],
            libraries=[],
            library_dirs=[],
            language="c++",
        ),
        Extension(
            name="libmata.alphabets",
            sources=["libmata/alphabets.pyx"],
            include_dirs=[],
            libraries=[],
            library_dirs=[],
            language="c++",
        ),
    ]

    # Lazy path: have `_build_mata` be a no-op via MATA_SKIP_BUILD. `execute` is a no-op with our stub.
    # Patch `_copy_libmata` to avoid the actual filesystem move.
    cmd._copy_libmata = lambda self: None  # type: ignore[assignment]

    with patch("setuptools.command.build_ext.build_ext.run", _fake_once):
        b = cmd(dist)
        b.initialize_options()
        b.finalize_options()
        # `b.build_lib` etc normally come from the dist; supply reasonable values.
        b.build_lib = str(staged_libmata.parent / "pylib")
        b.build_temp = str(staged_libmata.parent / "pybuild")
        b.inplace = True
        b.package = "libmata"
        b.run()

    # `self.force` must be True; without it a cached .so with a timestamp later than every input would skip
    # relinking, leaving the cached module pointing at the previous soname.
    assert captured_run.get("force") is True, "build_ext did not force relink"
    # Staged soname must be in every extension's `depends`.
    for name, deps in captured_run["depends"].items():
        assert any(Path(d).name == _libmata_soname("1.32") for d in deps), f"{name} missing libmata in depends"


def _libmata_soname(version):
    return f"libmata.{version}.dylib" if platform.system() == "Darwin" else f"libmata.so.{version}"


def test_copy_libmata_uses_the_supplied_build_version(tmp_path, monkeypatch):
    """The Nix wheel build needs no Git repository or executable to select and stage libmata's soname."""
    build_ext, setup_module = _load_setup_class()
    setup_module.src_dir = str(tmp_path)
    setup_module.mata_build_dir = "build"
    monkeypatch.setenv("MATA_VERSION", "1.32.0+test")

    def no_git_available():
        raise AssertionError("get_version() attempted a Git lookup despite MATA_VERSION")

    monkeypatch.setattr(setup_module, "get_version", no_git_available)
    library_dir = tmp_path / "build" / "src"
    library_dir.mkdir(parents=True)
    (library_dir / _libmata_soname("1.32")).write_bytes(b"current library")
    package_dir = tmp_path / "package" / "libmata"
    package_dir.mkdir(parents=True)
    (package_dir / _libmata_soname("1.31")).write_bytes(b"stale library")
    command = SimpleNamespace(get_ext_fullpath=lambda _: str(package_dir / "utils.so"))

    build_ext._copy_libmata(command)

    assert (package_dir / _libmata_soname("1.32")).read_bytes() == b"current library"
    assert not (package_dir / _libmata_soname("1.31")).exists()
