{ lib, rustPlatform, pkg-config, libxkbcommon, seatd, libinput
# The commit it is built from (`sysdeck-kiosk --version`): the store has no `.git` to ask.
, revision ? null
}:

# `sysdeck-kiosk`, a workspace of its own with its own lock file (docs/design/kiosk.md). So far only
# the prototype of its scanout: dumb buffers through `drm`, no GL, no system library.
rustPlatform.buildRustPackage {
  pname = "sysdeck-kiosk";
  env = lib.optionalAttrs (revision != null) { SYSDECK_COMMIT = revision; };
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      # The command line takes its version and license from the workspace.
      ../Cargo.toml
      ../crates/sysdeck-cli
      # Its Wayland server, a crate of the main workspace (its dependencies are in the lock file of the kiosk).
      ../crates/sysdeck-kiosk-wayland
      # The two dependencies that the kiosk's workspace patches (vendor/README.md).
      ../vendor/wayland-backend
      ../vendor/libseat
      (lib.fileset.difference ../crates/sysdeck-kiosk (lib.fileset.unions [
        (lib.fileset.maybeMissing ../crates/sysdeck-kiosk/target)
        (lib.fileset.maybeMissing ../crates/sysdeck-kiosk/mutants.out)
        (lib.fileset.maybeMissing ../crates/sysdeck-kiosk/mutants.out.old)
      ]))
    ];
  };
  # Its own lock file, from its own folder.
  cargoRoot = "crates/sysdeck-kiosk";
  buildAndTestSubdir = "crates/sysdeck-kiosk";
  cargoLock.lockFile = ../crates/sysdeck-kiosk/Cargo.lock;
  # `xkbcommon` links libxkbcommon, which the server of the kiosk uses to follow the keys.
  nativeBuildInputs = [ pkg-config ];
  # And `libseat` (the library of the package `seatd`), which opens the card and the input devices through
  # logind or seatd. `libinput` gives the keys; the crate `input` links it, with no udev.
  buildInputs = [ libxkbcommon seatd libinput ];
  doCheck = false;
  # The license of sysdeck and the notices of the crates of its own lock file (docs/design/third-party.md).
  postInstall = (import ./notices.nix).installFrom "sysdeck-kiosk" ../crates/sysdeck-kiosk/THIRD-PARTY;

  meta = {
    description = "The compositor of the login screen of sysdeck (the prototype of its scanout)";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeck-kiosk";
    platforms = lib.platforms.linux;
  };
}
