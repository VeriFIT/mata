{ inputs, ... }:
{
  perSystem =
    { pkgs, ... }:
    let
      version = inputs.self.shortRev or inputs.self.dirtyShortRev or "dev";

      mataGcc = pkgs.callPackage ./mata-cpp.nix {
        inherit version;
        stdenv = pkgs.gccStdenv;
      };
      mataClang = pkgs.callPackage ./mata-cpp.nix {
        inherit version;
        stdenv = pkgs.clangStdenv;
      };
      mata = mataGcc;

      # Both linkages are published: the static archive for C++ executables (the basis of the tests, examples, the
      # Rust bindings, and `find_package(mata)`), and the shared library for the Python modules, which must share
      # one libmata between them so that its process-wide state (e.g. MATA_DELTA_ALLOCATOR) really is process-wide.
      # Pick the one you consume: `mataStatic` and `mataShared` diverge only in BUILD_SHARED_LIBS.
      mataStatic = pkgs.callPackage ./mata-cpp.nix {
        inherit version;
        stdenv = pkgs.gccStdenv;
      };
      mataShared = mataGcc.override { shared = true; };
      mataClangShared = mataClang.override { shared = true; };

      # The Python modules share one libmata (`setup.py` ships it in the package), so they link a shared build.
      mataPyGcc = pkgs.callPackage ./mata-py.nix {
        inherit version;
        mata = mataShared;
      };
      mataPyClang = pkgs.callPackage ./mata-py.nix {
        inherit version;
        mata = mataClangShared;
        stdenv = pkgs.clangStdenv;
      };
      mataPy = mataPyGcc;

      mataRust = pkgs.callPackage ./mata-rust.nix {
        inherit version mata;
      };
      mataCli = pkgs.callPackage ./mata-cli.nix { inherit mataRust; };

      mataConsumer = pkgs.callPackage ./mata-consumer.nix { inherit mata; };
    in
    {
      packages = {
        inherit
          mata
          mataGcc
          mataClang
          mataStatic
          mataShared
          mataClangShared

          mataPy
          mataPyGcc
          mataPyClang

          mataRust
          mataCli
          ;
        default = mata;
      };

      checks = {
        inherit
          mataGcc
          mataClang
          mataShared

          mataPyGcc
          mataPyClang

          mataRust
          mataCli
          mataConsumer
          ;
      };
    };
}
