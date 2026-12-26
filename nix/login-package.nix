{ lib, rustPlatform, patchelf, linux-pam, vulkan-loader, libGL, wayland, libxkbcommon, libx11, libxcursor, libxi }:

# The programs of the login manager. They find each other in their own folder, so the five are
# built together and installed side by side.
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
      (lib.fileset.difference ../crates (lib.fileset.maybeMissing ../crates/sysdeck-wm))
      ../vendor
    ];
  };
  cargoLock = import ./cargo-lock.nix;
  cargoBuildFlags = lib.concatMap (name: [ "--package" name ])
    [ "sysdeck-entryd" "sysdeck-entry-worker" "sysdeck-session-exec" "sysdeck-keyring-login" "sysdeck-greeter" "sysdeck-window" ];
  buildInputs = [ linux-pam ];
  doCheck = false;

  # The worker runs systemctl with no PATH: the one of the running system.
  env.SYSDECK_SYSTEMCTL = "/run/current-system/sw/bin/systemctl";

  postInstall = (import ./notices.nix).install "sysdeck-login" + ''
    mkdir -p $out/libexec/sysdeck-login
    mv $out/bin/* $out/libexec/sysdeck-login/
    rmdir $out/bin
  '';

  postFixup = ''
    ${patchelf}/bin/patchelf --add-rpath ${lib.makeLibraryPath [ vulkan-loader libGL wayland libxkbcommon libx11 libxcursor libxi ]} $out/libexec/sysdeck-login/sysdeck-window
  '';

  meta = {
    description = "sysdeck login manager and its login screen";
    license = lib.licenses.gpl3Plus;
    platforms = lib.platforms.linux;
  };
}
