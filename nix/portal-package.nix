{ lib, rustPlatform, pkg-config, patchelf, libxkbcommon, pipewire, libgbm, libGL }:

# `xdg-desktop-portal-sysdeck`, the portal that asks the user before the screen is shared
# (docs/design/screencast.md). It also installs the files that tell `xdg-desktop-portal` to use
# it in a session of sysdeck (`XDG_CURRENT_DESKTOP=sysdeck`).
rustPlatform.buildRustPackage {
  pname = "sysdeck-portal";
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
      ../data/portal
      ../vendor
    ];
  };
  cargoLock = import ./cargo-lock.nix;
  cargoBuildFlags = [ "--package" "sysdeck-portal" ];
  # `pipewire` is found with pkg-config and its bindings are made with bindgen, which needs
  # libclang: the hook gives it.
  nativeBuildInputs = [ pkg-config rustPlatform.bindgenHook ];
  buildInputs = [ libxkbcommon pipewire libgbm ];
  doCheck = false;

  postInstall = (import ./notices.nix).install "sysdeck-portal" + ''
    install -Dm644 data/portal/sysdeck.portal \
      $out/share/xdg-desktop-portal/portals/sysdeck.portal
    install -Dm644 data/portal/sysdeck-portals.conf \
      $out/share/xdg-desktop-portal/sysdeck-portals.conf
  '';

  # The driver of the card is the one of the running system, which `libgbm` looks for.
  postFixup = ''
    ${patchelf}/bin/patchelf --add-rpath /run/opengl-driver/lib:${lib.makeLibraryPath [ libgbm libGL ]} \
      $out/bin/xdg-desktop-portal-sysdeck
  '';

  meta = {
    description = "The portal of sysdeck-wm: asks the user before the screen is shared";
    license = lib.licenses.gpl3Plus;
    mainProgram = "xdg-desktop-portal-sysdeck";
    platforms = lib.platforms.linux;
  };
}
