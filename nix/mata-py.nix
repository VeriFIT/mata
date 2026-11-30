{
  lib,
  stdenv,
  python3Packages,
  mata,
  graphviz,
  version ? "dev",
}:

let
  pep440Version =
    if builtins.match "[0-9]+\\.[0-9]+\\.[0-9]+.*" version != null then
      version
    else
      "0.0.0+${lib.strings.sanitizeDerivationName version}";
in
(python3Packages.buildPythonPackage.override { inherit stdenv; }) (finalAttrs: {
  # Both must match the wheel's .dist-info metadata, which pythonMetadataCheckHook verifies.
  pname = "libmata";
  version = pep440Version;
  pyproject = true;
  # The Python distribution `cmake` supplies the cmake Nix binary too; do not let its hook override the wheel build.
  dontUseCmakeConfigure = true;

  # `buildPythonPackage` appends `dist`, the wheel; `doc` is the Sphinx reference.
  outputs = [
    "out"
    "doc"
  ];

  pythonImportsCheck = [
    "libmata"
    "libmata.nfa.nfa"
    "libmata.nft.nft"
    "libmata.alphabets"
    "libmata.parser"
  ];

  src = mata.src;
  sourceRoot = "source/bindings/python";

  # `python -m build --no-isolation` checks build-system.requires in the current python env; the Nix package
  #  that backs cmake mirrors what pip would install in an isolated build env.
  nativeBuildInputs = with python3Packages; [
    cython
    cmake
    setuptools
    ruff
    sphinx
    furo
  ];

  propagatedBuildInputs = [
    mata
    graphviz
    python3Packages.graphviz
  ]
  ++ (with python3Packages; [
    graphviz
  ]);

  nativeCheckInputs = [
    graphviz
  ]
  ++ (with python3Packages; [
    pytestCheckHook
    pytest-cov-stub
    coverage
    pytest-cov
    papermill
    ipykernel
    ipython
    tabulate
    pandas
    seaborn
    scipy
    networkx
    numpy
  ]);

  postPatch = ''
    substituteInPlace setup.py \
      --replace-fail 'mata_build_dir = "build"' 'mata_build_dir = os.environ.get("MATA_BUILD_DIR", "build")' \
      --replace-fail 'version=get_version(),' 'version=(os.environ["MATA_VERSION"] if "MATA_VERSION" in os.environ else get_version()),' \
      --replace-fail 'self.execute(_build_mata, (), msg="Building libmata library")' 'if os.environ.get("MATA_SKIP_BUILD", "0") != "1": self.execute(_build_mata, (), msg="Building libmata library")'
  '';

  preBuild = ''
    mkdir -p "$TMPDIR/mata-build/src"
    ${lib.optionalString stdenv.hostPlatform.isDarwin ''
      ln -sf ${mata}/lib/libmata.*.dylib "$TMPDIR/mata-build/src/"
    ''}
    ${lib.optionalString stdenv.hostPlatform.isLinux ''
      ln -sf ${mata}/lib/libmata.so* "$TMPDIR/mata-build/src/"
    ''}
    export MATA_SKIP_BUILD=1
    export MATA_VERSION="${pep440Version}"
    export MATA_BUILD_DIR="$TMPDIR/mata-build"
  '';

  preCheck = ''
    make -C ../../bindings/python build-ext
  '';

  postCheck = ''
    bash ../../examples/notebooks/run_papermill_examples.sh
  '';

  # Autodoc imports the installed `libmata`. `conf.py` puts the directory above it first on `sys.path`, so build from
  #  a copy, where that directory has no uncompiled `libmata` sources.
  postInstall = ''
    cp -r docs "$TMPDIR/python-docs"
    PYTHONPATH="$out/${python3Packages.python.sitePackages}:$PYTHONPATH" \
      sphinx-build -b html "$TMPDIR/python-docs" "$doc/share/doc/libmata/html"
  '';

  meta = mata.meta // {
    description = "Python bindings for the Mata ${mata.meta.description}";
  };
})
