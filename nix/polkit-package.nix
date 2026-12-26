{ lib, rustPlatform, pkg-config, libxkbcommon }:

# `sysdeck-polkit`, the password window of `sysdeck-wm`.
rustPlatform.buildRustPackage {
  pname = "sysdeck-polkit";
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
  cargoBuildFlags = [ "--package" "sysdeck-polkit" ];
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ libxkbcommon ];
  doCheck = false;

  postInstall = (import ./notices.nix).install "sysdeck-polkit";

  meta = {
    description = "The password window of sysdeck-wm";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeck-polkit";
    platforms = lib.platforms.linux;
  };
}
