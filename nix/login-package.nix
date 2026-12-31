{ lib, rustPlatform, patchelf, pkg-config, linux-pam, wayland, libxkbcommon }:

# The programs of the login manager. They find each other in their own folder, so they are built
# together and installed side by side. `sysdeck-softwindow` draws the greeter with the CPU, inside the
# kiosk (a package of its own), and needs no graphics library of a GPU.
rustPlatform.buildRustPackage {
  pname = "sysdeck-login";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../LICENSE
      ../THIRD-PARTY
      # Not the compositor: a workspace of its own, with a large `target/` where it was built.
      (lib.fileset.difference ../crates (import ./own-workspaces.nix lib))
      ../vendor
    ];
  };
  cargoLock = import ./cargo-lock.nix;
  cargoBuildFlags = lib.concatMap (name: [ "--package" name ])
    [ "sysdeck-entryd" "sysdeck-entry-worker" "sysdeck-session-exec" "sysdeck-keyring-login" "sysdeck-greeter" "sysdeck-softwindow" ];
  # `libxkbcommon` is linked by `sysdeck-softwindow`, which compiles the keymap of the compositor.
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ linux-pam libxkbcommon ];
  doCheck = false;

  # The worker runs systemctl with no PATH: the one of the running system.
  env.SYSDECK_SYSTEMCTL = "/run/current-system/sw/bin/systemctl";

  postInstall = (import ./notices.nix).install "sysdeck-login" + ''
    mkdir -p $out/libexec/sysdeck-login
    mv $out/bin/* $out/libexec/sysdeck-login/
    rmdir $out/bin
  '';

  # Until 2026-12-31 the window of the GPU was built here too, and its winit made the library of
  # `sysdeck-softwindow` load `libwayland-client` when it runs ("the wayland library could not be loaded",
  # in the virtual machine). Without it that may no longer be so; the path is kept, which costs nothing.
  postFixup = ''
    ${patchelf}/bin/patchelf --add-rpath ${lib.makeLibraryPath [ wayland ]} $out/libexec/sysdeck-login/sysdeck-softwindow
  '';

  meta = {
    description = "sysdeck login manager and its login screen";
    license = lib.licenses.gpl3Plus;
    platforms = lib.platforms.linux;
  };
}
