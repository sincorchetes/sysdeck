{ lib, rustPlatform, pkg-config, patchelf, libgbm, libGL }:

# A check to run by hand on a machine (docs/design/screencast.md). From the repository:
#   nix build --impure --expr 'with (builtins.getFlake "nixpkgs").legacyPackages.x86_64-linux;
#     callPackage ./nix/gpu-capture-check.nix { }'
#   ./result/bin/sysdeck-gpu-capture-check
rustPlatform.buildRustPackage {
  pname = "sysdeck-gpu-capture-check";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../tools/gpu-capture-check;
    fileset = lib.fileset.unions [
      ../tools/gpu-capture-check/Cargo.toml
      ../tools/gpu-capture-check/Cargo.lock
      ../tools/gpu-capture-check/src
    ];
  };
  cargoLock.lockFile = ../tools/gpu-capture-check/Cargo.lock;
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ libgbm ];

  # The driver of the card is the one of the running system.
  postFixup = ''
    ${patchelf}/bin/patchelf --add-rpath /run/opengl-driver/lib:${lib.makeLibraryPath [ libgbm libGL ]} \
      $out/bin/sysdeck-gpu-capture-check
  '';

  meta = {
    description = "Whether a graphics card can share the screen through its buffers";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeck-gpu-capture-check";
    platforms = lib.platforms.linux;
  };
}
