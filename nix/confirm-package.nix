{ lib, rustPlatform, pkg-config, libxkbcommon }:

# `sysdeck-confirm`, the box in which `sysdeck-wm` asks before it records what a file asked for.
rustPlatform.buildRustPackage {
  pname = "sysdeck-confirm";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../LICENSE
      ../THIRD-PARTY
      # Not the compositor: a workspace of its own, with a large `target/` where it was built.
      (lib.fileset.difference ../crates (lib.fileset.maybeMissing ../crates/sysdeck-wm))
      ../vendor
    ];
  };
  cargoLock = import ./cargo-lock.nix;
  cargoBuildFlags = [ "--package" "sysdeck-confirm" ];
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ libxkbcommon ];
  doCheck = false;

  postInstall = (import ./notices.nix).install "sysdeck-confirm";

  meta = {
    description = "The box in which sysdeck-wm asks before it records what a file asked for";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeck-confirm";
    platforms = lib.platforms.linux;
  };
}
