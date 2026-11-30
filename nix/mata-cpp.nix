{
  pkgs,
  lib,
  stdenv,
  version ? "dev",
}:
stdenv.mkDerivation {
  pname = "mata";
  inherit version;

  # `out`: libmata.a; `dev`: the headers and the CMake package; `doc`: the Doxygen API reference.
  outputs = [
    "out"
    "dev"
    "doc"
  ];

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
  ];

  cmakeFlags = [
    "-DFETCHCONTENT_FULLY_DISCONNECTED=ON"
    "-DMATA_USE_MIMALLOC=ON"
  ];

  buildInputs = with pkgs; [
    catch2_3
    graphviz
  ];

  postBuild = ''
    make docs
  '';

  postInstall = ''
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
