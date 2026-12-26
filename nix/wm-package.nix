{ lib, rustPlatform, patchelf, pkg-config, libxkbcommon, libGL, wayland, libgbm, libinput, seatd, udev
# The commit it is built from (`sysdeck-wm --version`): the store has no `.git` to ask.
, revision ? null
}:

# `sysdeck-wm`, a workspace of its own with its own lock file (docs/design/compositor.md).
rustPlatform.buildRustPackage {
  pname = "sysdeck-wm";
  env = lib.optionalAttrs (revision != null) { SYSDECK_COMMIT = revision; };
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      # The tree of windows takes its version and license from the workspace.
      ../Cargo.toml
      ../crates/sysdeck-wm-tree
      ../crates/sysdeck-look
      # The night light and the profile of each monitor.
      ../crates/sysdeck-color
      ../crates/sysdeck-monitors
      # The turn lock that the monitors take their turns with (one crate, `toctou-audit.md`).
      ../crates/sysdeck-turn
      ../crates/sysdeck-pixels
      # The version and the commit that `--version` says, and the commit of the compositor.
      ../crates/sysdeck-cli
      (lib.fileset.difference ../crates/sysdeck-wm (lib.fileset.maybeMissing ../crates/sysdeck-wm/target))
    ];
  };
  # Its own lock file, from its own folder.
  cargoRoot = "crates/sysdeck-wm";
  buildAndTestSubdir = "crates/sysdeck-wm";
  cargoLock = {
    lockFile = ../crates/sysdeck-wm/Cargo.lock;
    outputHashes."sysdeck-compositor-0.2.0" = "sha256-woBRzNGCFb/FWiWTCzZSjRmmGovs+/iv13HHImk1Nrc=";
  };
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ libxkbcommon libgbm libinput seatd udev ];
  doCheck = false;

  postInstall = (import ./notices.nix).installFrom "sysdeck-wm" ../crates/sysdeck-wm/THIRD-PARTY;

  # Loaded when it runs.
  postFixup = ''
    ${patchelf}/bin/patchelf --add-rpath ${lib.makeLibraryPath [ libxkbcommon libGL wayland libgbm libinput seatd udev ]} $out/bin/sysdeck-wm
  '';

  meta = {
    description = "The window manager of sysdeck";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeck-wm";
    platforms = lib.platforms.linux;
  };
}
