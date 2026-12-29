{ lib, rustPlatform, patchelf, pkg-config, linux-pam, vulkan-loader, libGL, wayland, libxkbcommon, libx11, libxcursor, libxi }:

# The programs of the login manager. They find each other in their own folder, so the five are
# built together and installed side by side. `sysdeck-softwindow` draws the greeter with the CPU, and needs
# none of the graphics libraries that `sysdeck-window` is given at the end.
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
    [ "sysdeck-entryd" "sysdeck-entry-worker" "sysdeck-session-exec" "sysdeck-keyring-login" "sysdeck-greeter" "sysdeck-window" "sysdeck-softwindow" ];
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

  # The programs are built together, so the features of their libraries are one set: winit asks that
  # `libwayland-client` be loaded when the program runs, and with it the library of `sysdeck-softwindow`
  # (found only by its first try, "the wayland library could not be loaded", in the virtual machine)
  # does the same, though it asks for nothing of the kind. Both are told where it is.
  postFixup = ''
    ${patchelf}/bin/patchelf --add-rpath ${lib.makeLibraryPath [ vulkan-loader libGL wayland libxkbcommon libx11 libxcursor libxi ]} $out/libexec/sysdeck-login/sysdeck-window
    ${patchelf}/bin/patchelf --add-rpath ${lib.makeLibraryPath [ wayland ]} $out/libexec/sysdeck-login/sysdeck-softwindow
  '';

  meta = {
    description = "sysdeck login manager and its login screen";
    license = lib.licenses.gpl3Plus;
    platforms = lib.platforms.linux;
  };
}
