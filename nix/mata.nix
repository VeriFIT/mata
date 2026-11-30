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

      mataPyGcc = pkgs.callPackage ./mata-py.nix {
        inherit version;
        mata = mataGcc;
      };
      mataPyClang = pkgs.callPackage ./mata-py.nix {
        inherit version;
        mata = mataClang;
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

          mataPyGcc
          mataPyClang

          mataRust
          mataCli
          mataConsumer
          ;
      };
    };
}
