{ inputs, ... }:
{
  perSystem =
    { pkgs, lib, ... }:
    {
      devShells =
        let
          pythonEnv = pkgs.callPackage ./python-env.nix { inherit inputs; };
          rustToolchain = inputs.fenix.packages.${pkgs.stdenv.hostPlatform.system}.stable.withComponents [
            "cargo"
            "clippy"
            "rustc"
            "rustfmt"
          ];
          # Identifies the compiler for ccache. The compiler wrappers of Nix take flags from the environment, including
          #  the include paths of dependencies. ccache does not hash these on its own, and would return objects built
          #  against another version of a dependency.
          ccacheCompilerCheck = pkgs.writeShellScript "ccache-compiler-check" ''
            realpath -- "$1"
            printf '%s\n' "$NIX_CFLAGS_COMPILE_BEFORE" "$NIX_CFLAGS_COMPILE" "$NIX_CXXSTDLIB_COMPILE" \
              "$NIX_HARDENING_ENABLE" "$NIX_ENFORCE_NO_NATIVE"
          '';
          # Limits how many compilers run at once over all builds of the user, e.g. in several worktrees.
          compileSlot = pkgs.writeScript "compile-slot" ''
            #!${lib.getExe pkgs.perl}
            ${builtins.readFile ./compile-slot.pl}
          '';
          devShellEnv =
            {
              compiler ? "gcc",
            }:
            pkgs.mkShell.override
              {
                # Override stdenv in order to change compiler.
                stdenv =
                  if compiler == "clang" then
                    pkgs.clangStdenv
                  else if compiler == "gcc" then
                    pkgs.gccStdenv
                  else
                    throw "Invalid compiler value";
              }
              {
                name = "mata-${compiler}-dev";

                LD_LIBRARY_PATH = lib.makeLibraryPath [ pkgs.stdenv.cc.cc ];

                env = {
                  # `uv run` uses the Nix-built `pythonEnv` as the project environment. It is read-only, so uv must not
                  #  sync it; re-entering the shell installs a changed uv.lock.
                  UV_PROJECT_ENVIRONMENT = "${pythonEnv}";
                  UV_NO_SYNC = "1";
                  UV_PYTHON = pkgs.python3.interpreter;
                  UV_PYTHON_DOWNLOADS = "never";
                  MIMALLOC_LIB_DIR = "${pkgs.mimalloc}/lib";
                  CMAKE_PREFIX_PATH = "${pkgs.mimalloc.dev}";
                  # Used for new build directories; the existing ones keep their generator.
                  CMAKE_GENERATOR = "Ninja";

                  CCACHE_COMPILERCHECK = "${ccacheCompilerCheck} %compiler%";
                  # Runs only the compilations that miss the cache, so cache hits never wait for a slot.
                  CCACHE_PREFIX = "${compileSlot}";
                  # Share debug builds between worktrees, too. Their debug information may then name the sources of
                  #  the worktree that compiled the object first.
                  CCACHE_NOHASHDIR = "1";
                }
                // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
                  # Link with mold, which does not support Mach-O.
                  NIX_CFLAGS_LINK = "-fuse-ld=mold";
                };

                # The Python packages of the Nix build inputs would shadow the locked ones in `pythonEnv`.
                shellHook = ''
                  unset PYTHONPATH
                  REPO_ROOT="$(git rev-parse --show-toplevel 2>/dev/null || jj root)"
                  export REPO_ROOT

                  # Paths below the main checkout are hashed as relative, so that worktrees inside of it share the cache.
                  CCACHE_BASEDIR="$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null)"
                  case "$CCACHE_BASEDIR" in
                    */.git) CCACHE_BASEDIR="''${CCACHE_BASEDIR%/.git}" ;;
                    *) CCACHE_BASEDIR="$REPO_ROOT" ;;
                  esac
                  export CCACHE_BASEDIR

                  # As the slots are shared, every build may ask for all of them. Without the limit,
                  # 'JOBS' keeps its default, as Cargo rejects 0 jobs.
                  default_jobs=$((($(nproc) * 7 + 7) / 8))
                  export COMPILE_SLOTS="''${COMPILE_SLOTS:-$default_jobs}"
                  if [ "$COMPILE_SLOTS" != 0 ]; then default_jobs="$COMPILE_SLOTS"; fi
                  export JOBS="''${JOBS:-$default_jobs}"
                  unset default_jobs

                  # Prepend a clangd allowed to query the dev shells' Nix cc-wrappers for system include
                  # paths. Stock clangd refuses to execute the wrapper named in 'compile_commands.json',
                  # so diagnostics in editors cannot resolve the compiler's bundled headers
                  # (#include <memory>, etc.). Both wrappers are allowed, so a build directory configured
                  # in either shell works; nothing else is, since clangd executes whatever allowed driver
                  # any opened 'compile_commands.json' names. Both 'clang' (in the stdenv of the 'clang'
                  # dev shell, ahead of buildInputs) and 'clang-tools' ship their own 'clangd', so an
                  # entry in buildInputs cannot win; prepending in shellHook does.
                  export PATH=${
                    lib.makeBinPath [
                      (pkgs.writeShellScriptBin "clangd" ''
                        exec ${lib.getExe' pkgs.clang-tools "clangd"} --query-driver=${
                          lib.escapeShellArg (
                            lib.concatMapStringsSep "," (cc: "${cc}/bin/*") [
                              pkgs.gccStdenv.cc
                              pkgs.clangStdenv.cc
                            ]
                          )
                        } "$@"
                      '')
                    ]
                  }:$PATH
                '';

                inputsFrom = with inputs.self.packages.${pkgs.stdenv.hostPlatform.system}; [
                  mata
                ];

                # Ahead of `buildInputs` on PATH, whose tools bring their own bare `python3`.
                packages = with inputs.self.packages.${pkgs.stdenv.hostPlatform.system}; [
                  pythonEnv
                  # mata
                  # mataPy
                ];

                buildInputs =
                  with pkgs;
                  [
                    lldb
                    gcovr
                    ccache
                    ninja
                    just
                    valgrind
                    mimalloc
                    (lib.getDev mimalloc)
                    pkg-config

                    # git
                    # coreutils
                    # gnumake
                    pkgs.gcc
                    pkgs.clang

                    # Rust bindings.
                    rustToolchain

                    # TODO: Enable building documentation through Nix.
                    sphinxygen
                    # lcov
                    # libgcc

                    # Formatting and linting.
                    clang-tools
                    cppcheck
                    nixd
                    nixfmt
                    yamlfmt
                    taplo
                    prettier
                    prettierd

                    uv
                  ]
                  ++ lib.optionals pkgs.stdenv.hostPlatform.isLinux [ mold ]
                  ++ (
                    if
                      pkgs.stdenv.hostPlatform.system != inputs.omniflake.unified.flake-utils.lib.system.aarch64-darwin
                    then
                      [
                        gdb
                      ]
                    else
                      [ ]
                  );
              };
          clang = devShellEnv { compiler = "clang"; };
          gcc = devShellEnv { compiler = "gcc"; };
        in
        {
          inherit gcc clang;
          default = gcc;
        };
    };
}
