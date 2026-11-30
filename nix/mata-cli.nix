{ mataRust }:
# The `mata` command-line interface: the same Cargo workspace and C++ library as the Rust bindings, built for the
#  `mata-cli` crate. Its documentation is part of the Mata documentation (`docs/src/cli.md`), so it has no `doc` output.
mataRust.overrideAttrs (prev: {
  pname = "mata-cli";

  outputs = [ "out" ];

  cargoBuildFlags = [
    "--package"
    "mata-cli"
  ];
  # The Cargo install hook copies the crate's binaries.
  postBuild = "";
  postInstall = "";

  meta = prev.meta // {
    description = "Mata Script interpreter and Mata automata command-line interface";
    mainProgram = "mata";
  };
})
