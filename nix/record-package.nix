{ lib, rustPlatform, pkg-config, patchelf, makeWrapper, libgbm, libGL, ffmpeg, libxkbcommon }:

# `sysdeck-record`, which records the screen of `sysdeck-wm` to a video
# (docs/design/screencast.md). It takes the `ffmpeg` that encodes with it, with the encoder
# for H.264 and the input from the sound server, so it does not depend on what the machine has.
rustPlatform.buildRustPackage {
  pname = "sysdeck-record";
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
  cargoBuildFlags = [ "--package" "sysdeck-record" ];
  nativeBuildInputs = [ pkg-config makeWrapper ];
  # `libxkbcommon`: the toolkit that gives `sysdeck-capture` its Wayland crates links it.
  buildInputs = [ libgbm libxkbcommon ];
  doCheck = false;

  # The driver of the card is the one of the running system, which `libgbm` looks for.
  postFixup = ''
    ${patchelf}/bin/patchelf --add-rpath /run/opengl-driver/lib:${lib.makeLibraryPath [ libgbm libGL ]} \
      $out/bin/sysdeck-record
    wrapProgram $out/bin/sysdeck-record \
      --set-default SYSDECK_RECORD_FFMPEG ${lib.getExe ffmpeg}
  '';

  postInstall = (import ./notices.nix).install "sysdeck-record";

  meta = {
    description = "Records the screen of sysdeck-wm to a video";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeck-record";
    platforms = lib.platforms.linux;
  };
}
