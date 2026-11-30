{ mataRust }:
# The `mata` command-line interface: the same Cargo workspace and C++ library as the Rust bindings, built for the
#  `mata-cli` crate. Its documentation is in `mata.doc` (`docs/src/cli.md`); the `man` output has the manual pages
#  generated from the same clap definition as `--help`.
mataRust.overrideAttrs (prev: {
  pname = "mata-cli";

  outputs = [
    "out"
    "man"
  ];

  cargoBuildFlags = [
    "--package"
    "mata-cli"
  ];
  postBuild = "";
  postInstall = ''
    $out/bin/mata generate-manpages $man/share/man/man1
    mkdir -p $out/share/bash-completion/completions
    $out/bin/mata completions bash > $out/share/bash-completion/completions/mata
  '';

  meta = prev.meta // {
    description = "Mata Script interpreter and Mata automata command-line interface";
    mainProgram = "mata";
  };
})
