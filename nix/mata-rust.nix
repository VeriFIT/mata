{
  pkgs,
  lib,
  symlinkJoin,
  mata,
  version ? "dev",
}:
# The Rust bindings (the `mata` crate and its `mata-sys` FFI layer), linked against the `mata` package instead of a
#  second build of the C++ library: `out` has the examples of the `mata` crate, `doc` the API reference of the crates.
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

  # `cargoRoot` is where the vendoring hook finds Cargo.lock; `buildAndTestSubdir` is where cargo runs.
  cargoRoot = "bindings/rust";
  buildAndTestSubdir = "bindings/rust";

  # A library workspace installs nothing by itself; the examples give the package its binaries, and
  # exercise the whole stack (cxx bridge, C++ library, safe layer) at build time.
  cargoBuildFlags = [ "--examples" ];

  cargoLock.lockFile = ./../bindings/rust/Cargo.lock;

  # The same command as `just bindings::rust::docs`; `DOCS_RS` builds no native code.
  postBuild = ''
    (cd bindings/rust && DOCS_RS=1 cargo doc --workspace --no-deps --all-features --offline)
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

  # `mata-sys/build.rs` consumes `MATA_DIR` directly (no cmake); the package exports mimic `libmata`'s deps.
  buildInputs = [ pkgs.mimalloc ];
  env = {
    # `mata-sys/build.rs` takes an installed Mata from one prefix; the package splits it into `out` and `dev`.
    MATA_DIR = symlinkJoin {
      name = "mata-prefix-${mata.version}";
      paths = [
        mata.out
        mata.dev
      ];
    };
    MATA_VERSION = version;
    # Upstream's `mata-sys` links the static mimalloc used by the installed static `libmata.a`.
    MIMALLOC_LIB_DIR = "${pkgs.mimalloc}/lib";
  };

  meta = {
    description = "Rust bindings for the Mata automata library";
    homepage = "https://github.com/VeriFIT/mata";
    license = lib.licenses.mit;
    platforms = lib.platforms.unix;
  };
}
