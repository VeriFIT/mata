{
  stdenv,
  cmake,
  mata,
}:
# Builds an example against the installed package with `find_package(mata)`, the way a downstream
#  CMake project does. Catches a CMake package that points at the wrong output after the split.
stdenv.mkDerivation {
  pname = "mata-consumer";
  inherit (mata) version;

  src = ./../bindings/cpp/examples/example01-simple.cc;
  dontUnpack = true;

  nativeBuildInputs = [ cmake ];
  buildInputs = [ mata ];

  postPatch = ''
    cp $src example.cc
    cat > CMakeLists.txt <<'EOF'
    cmake_minimum_required(VERSION 3.23)
    project(consumer LANGUAGES CXX)
    find_package(mata REQUIRED)
    add_executable(example example.cc)
    target_link_libraries(example PRIVATE mata::libmata)
    EOF
  '';

  doInstallCheck = true;
  installPhase = ''
    install -Dm555 -t $out/bin example
  '';
  installCheckPhase = ''
    $out/bin/example > /dev/null
  '';
}
