{ lib, rustPlatform, pkg-config, libxkbcommon, linux-pam }:

# `sysdeck-lock`, the lock screen of `sysdeck-wm`.
rustPlatform.buildRustPackage {
  pname = "sysdeck-lock";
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
  cargoBuildFlags = [ "--package" "sysdeck-lock" ];
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ libxkbcommon linux-pam ];
  doCheck = false;

  postInstall = (import ./notices.nix).install "sysdeck-lock";

  meta = {
    description = "The lock screen of sysdeck-wm";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeck-lock";
    platforms = lib.platforms.linux;
  };
}
