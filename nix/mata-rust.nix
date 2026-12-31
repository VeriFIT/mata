{
  pkgs,
  lib,
  version ? "dev",
}:
# The library in Rust: `out` has the examples of the crates, `doc` their API reference.
pkgs.rustPlatform.buildRustPackage {
  pname = "mata-rust";
  inherit version;

  outputs = [
    "out"
    "doc"
  ];

  src =
    let
      root = ./..;
    in
    with lib.fileset;
    toSource {
      inherit root;
      fileset = gitTracked root;
    };

  # A library workspace installs nothing by itself; the examples give the package its binaries.
  cargoBuildFlags = [ "--examples" ];

  cargoLock.lockFile = ./../Cargo.lock;

  # The same command as `just rust::docs`.
  postBuild = ''
    cargo doc --workspace --no-deps --offline \
      --features mata/serde,mata-cli/web,mata-lazy/regex,mata-lazy/rustfst
  '';

  postInstall = ''
    find target/${pkgs.stdenv.hostPlatform.config}/release/examples -maxdepth 1 -type f -executable \
      ! -name '*.d' ! -name '*.o' ! -name '*.so' ! -name '*.dylib' \
      ! -name '*.dSYM' \
      -exec install -Dm555 -t $out/bin {} +
    mkdir -p $doc/share/doc/mata-rust
    cp -r target/doc $doc/share/doc/mata-rust/html
  '';

  # The crate's own test suite runs in CI with the working tree it expects.
  doCheck = false;

  meta = {
    description = "The automata library Mata in Rust";
    homepage = "https://github.com/VeriFIT/mata";
    license = lib.licenses.mit;
    platforms = lib.platforms.unix;
  };
}
