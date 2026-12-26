{ lib, rustPlatform, pkg-config, libxkbcommon }:

# `sysdeck-clipboard`, which keeps what was copied.
rustPlatform.buildRustPackage {
  pname = "sysdeck-clipboard";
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
  cargoBuildFlags = [ "--package" "sysdeck-clipboard" ];
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ libxkbcommon ];
  doCheck = false;

  postInstall = (import ./notices.nix).install "sysdeck-clipboard";

  meta = {
    description = "The clipboard of sysdeck-wm";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeck-clipboard";
    platforms = lib.platforms.linux;
  };
}
