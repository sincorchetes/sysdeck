{ lib, rustPlatform, pkg-config, libxkbcommon }:

# `sysdeck-keyring-prompt`, the window in which the keyring asks for its password, and
# `sysdeck-keyring-search`, the box that finds a password and copies it, and
# `sysdeck-clipboard-search`, the one that finds an entry of the clipboard history, and
# `sysdeck-printing-jobs`, the one that lists the print jobs of the user.
rustPlatform.buildRustPackage {
  pname = "sysdeck-keyring-prompt";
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
  cargoBuildFlags = [ "--package" "sysdeck-keyring-prompt" "--package" "sysdeck-keyring-search" "--package" "sysdeck-clipboard-search" "--package" "sysdeck-printing-jobs" ];
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ libxkbcommon ];
  doCheck = false;

  postInstall = (import ./notices.nix).install "sysdeck-keyring-prompt";

  meta = {
    description = "The window in which the keyring of sysdeck asks for its password";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeck-keyring-prompt";
    platforms = lib.platforms.linux;
  };
}
