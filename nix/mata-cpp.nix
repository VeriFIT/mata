{
  pkgs,
  lib,
  stdenv,
  version ? "dev",
  # A shared libmata, for the Python binding. It has no `doc` output: the static build has the same docs.
  shared ? false,
}:
stdenv.mkDerivation {
  pname = "mata";
  inherit version;

  # `out`: the library; `dev`: the headers and the CMake package; `doc`: the Doxygen API reference.
  outputs = [
    "out"
    "dev"
  ]
  ++ lib.optional (!shared) "doc";

  doCheck = true;

  src =
    let
      root = ./..;
    in
    with lib.fileset;
    toSource {
      inherit root;
      fileset = difference (gitTracked root) (
        lib.fileset.unions [
          (maybeMissing ./../tests-integration/nfa-bench)
        ]
      );
    };

  nativeBuildInputs = with pkgs; [
    cmake
    doxygen

    # The Rust part of the library.
    cargo
    rustc
    rustPlatform.cargoSetupHook
  ];

  # Its dependencies, as Cargo cannot download them here.
  cargoDeps = pkgs.rustPlatform.importCargoLock {
    lockFile = ./../Cargo.lock;
  };

  cmakeFlags = [
    "-DFETCHCONTENT_FULLY_DISCONNECTED=ON"
    "-DMATA_USE_MIMALLOC=ON"
    (lib.cmakeBool "BUILD_SHARED_LIBS" shared)
  ];

  buildInputs = with pkgs; [
    catch2_3
    graphviz
  ];

  postBuild = lib.optionalString (!shared) ''
    make docs
  '';

  postInstall = lib.optionalString (!shared) ''
    mkdir -p $doc/share/doc/mata/html
    cp -r "$NIX_BUILD_TOP/$sourceRoot/docs/api"/* $doc/share/doc/mata/html/
  '';

  # The installed CMake target links mimalloc into the final executable.
  propagatedBuildInputs = [ pkgs.mimalloc ];

  meta = {
    description = "A fast and simple automata library";
    homepage = "https://github.com/VeriFIT/mata";
    license = lib.licenses.mit;
    maintainers = with lib.maintainers; [ adda ];
    platforms = lib.platforms.unix;
  };
}
