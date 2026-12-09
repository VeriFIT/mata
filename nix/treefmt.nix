{ inputs, ... }:
{
  perSystem =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    let
      # Callers set root to the checkout (writer) or a temporary directory (check).
      writeTreefmtToml = ''
        {
          echo "# GENERATED FILE. DO NOT EDIT."
          echo "# Source of truth is the \`treefmt\` option in nix/treefmt.nix. Regenerate with: nix run .#write-treefmt-toml"
          echo
          # Strip the store path of every executable, both in 'command =' and inside inlined formatter scripts, so
          #  that the committed config resolves the tools from PATH.
          ${lib.getExe pkgs.gnused} -E 's|/nix/store/[^/"[:space:]]+/bin/||g' ${config.treefmt.build.configFile}
        } > "$root/.treefmt.toml"
        ${lib.getExe config.treefmt.build.wrapper} --no-cache --working-dir "$root" "$root/.treefmt.toml"
      '';
    in
    {
      checks.treefmtToml = pkgs.runCommand "treefmt-toml" { } ''
        root="$TMPDIR"
        ${writeTreefmtToml}
        ${lib.getExe' pkgs.diffutils "diff"} -u ${../.treefmt.toml} "$root/.treefmt.toml"
        touch "$out"
      '';

      treefmt = {
        # Not '.git/config': in a git worktree or a jj workspace '.git' is a file, so treefmt would walk up to and
        #  format the enclosing main checkout instead.
        projectRootFile = ".treefmt.toml";
        settings = {
          excludes = [
            "3rdparty/*"
            "tests-integration/pycobench/*"
          ];
          allow-missing-formatter = true;
          # Appended to the defaults of programs.clang-format, which setting its 'includes' would replace.
          formatter.clang-format.includes = [ "*.tpp" ];
        };
        programs = {
          prettier.enable = true;

          just = {
            enable = true;
            indentation = "\t";
          };

          clang-format.enable = true;
          rustfmt = {
            enable = true;
            package = inputs.fenix.packages.${pkgs.stdenv.hostPlatform.system}.stable.rustfmt;
          };
          cmake-format = {
            enable = true;
            # 'CMakeLists.txt' alone matches only the root one, and '**/' does not match the root.
            includes = [
              "*.cmake"
              "CMakeLists.txt"
              "**/CMakeLists.txt"
            ];
          };
          nixfmt.enable = true;
          yamlfmt.enable = true;
          taplo.enable = true;

          ruff-check.enable = true;
          ruff-format = {
            enable = true;
            lineLength = 120;
            priority = 1;
          };
        };
      };

      apps.write-treefmt-toml = {
        type = "app";
        program = toString (
          pkgs.writeShellScript "write-treefmt-toml" ''
            set -euo pipefail
            root="$(${lib.getExe pkgs.git} rev-parse --show-toplevel)"
            ${writeTreefmtToml}
            echo "Wrote $root/.treefmt.toml"
          ''
        );
      };
    };
}
