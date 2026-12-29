{ pkgs }:

# Runs the tests of the greeter that draws with the CPU in the sandbox of a build, which has no fonts:
# `sysdeck-softgrid` has tests that look at the ink of a letter and that, with no font, return having
# checked nothing. Here one is given (DejaVu Sans Mono, in the folder of the user, where the library
# that finds fonts looks) and `SYSDECK_TESTS_NEED_FONT` makes not finding it a failure. Run it with:
#   nix-build --impure --expr 'import ./nix/tests/softwindow.nix { pkgs = import <nixpkgs> { }; }'
pkgs.rustPlatform.buildRustPackage {
  pname = "sysdeck-softwindow-tests";
  version = "0.1.0";

  src = pkgs.lib.fileset.toSource {
    root = ../../.;
    fileset = pkgs.lib.fileset.unions [
      ../../Cargo.toml
      ../../Cargo.lock
      ../../LICENSE
      ../../THIRD-PARTY
      (pkgs.lib.fileset.difference ../../crates (import ../own-workspaces.nix pkgs.lib))
      ../../vendor
    ];
  };
  cargoLock = import ../cargo-lock.nix;
  cargoBuildFlags = [ "--package" "sysdeck-softwindow" ];
  cargoTestFlags = [
    "--package" "sysdeck-grid"
    "--package" "sysdeck-softgrid"
    "--package" "sysdeck-softwindow"
  ];
  nativeBuildInputs = [ pkgs.pkg-config ];
  buildInputs = [ pkgs.libxkbcommon ];
  doCheck = true;

  env.SYSDECK_TESTS_NEED_FONT = "1";
  preCheck = ''
    export HOME=$TMPDIR/home
    mkdir -p $HOME/.local/share/fonts
    cp ${pkgs.dejavu_fonts}/share/fonts/truetype/DejaVuSansMono.ttf $HOME/.local/share/fonts/
  '';

  # Nothing is installed: the point is that the tests ran.
  installPhase = "mkdir -p $out && touch $out/tests-passed";
}
