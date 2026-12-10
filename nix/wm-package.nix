{ lib, rustPlatform, patchelf, libxkbcommon, libGL, wayland }:

# `sysdeck-wm`, a workspace of its own with its own lock file (docs/design/compositor.md).
rustPlatform.buildRustPackage {
  pname = "sysdeck-wm";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      # The tree of windows takes its version and license from the workspace.
      ../Cargo.toml
      ../crates/sysdeck-wm-tree
      (lib.fileset.difference ../crates/sysdeck-wm (lib.fileset.maybeMissing ../crates/sysdeck-wm/target))
    ];
  };
  # Its own lock file, from its own folder.
  cargoRoot = "crates/sysdeck-wm";
  buildAndTestSubdir = "crates/sysdeck-wm";
  cargoLock = {
    lockFile = ../crates/sysdeck-wm/Cargo.lock;
    outputHashes."smithay-0.7.0" = "sha256-GdZLBlWz9Jcz3Wplj7/OExLrrHBbTpJwvR3XWWV+Ikg=";
  };
  buildInputs = [ libxkbcommon ];
  doCheck = false;

  # Loaded when it runs, to be a window of another compositor.
  postFixup = ''
    ${patchelf}/bin/patchelf --add-rpath ${lib.makeLibraryPath [ libxkbcommon libGL wayland ]} $out/bin/sysdeck-wm
  '';

  meta = {
    description = "The window manager of sysdeck, for now as a window inside another compositor";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeck-wm";
    platforms = lib.platforms.linux;
  };
}
