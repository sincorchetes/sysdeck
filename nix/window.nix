{ lib, rustPlatform, patchelf, vulkan-loader, libGL, wayland, libxkbcommon, libx11, libxcursor, libxi }:

# `sysdeck-window`, apart from the rest so that a server does not carry graphics libraries.
rustPlatform.buildRustPackage {
  pname = "sysdeck-window";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../LICENSE
      ../THIRD-PARTY
      # Not the compositor: a workspace of its own, with a large `target/` where it was built.
      # Nor the fuzz targets of the client of libvirtd: outside the workspace, with a `target/` of
      # their own where they were run.
      (lib.fileset.difference ../crates (lib.fileset.unions [
        (lib.fileset.maybeMissing ../crates/sysdeck-wm)
        (lib.fileset.maybeMissing ../crates/sysdeck-libvirt-rpc/fuzz)
      ]))
      ../vendor
      ../data/desktop
    ];
  };
  cargoLock = import ./cargo-lock.nix;
  cargoBuildFlags = [ "--package" "sysdeck-window" ];
  doCheck = false;

  postInstall = (import ./notices.nix).install "sysdeck-window" + ''
    install -Dm0644 -t $out/share/applications data/desktop/*.desktop
  '';

  # The libraries are loaded when it runs. A run path, not LD_LIBRARY_PATH: that would be
  # inherited by the shells opened inside the window.
  postFixup = ''
    ${patchelf}/bin/patchelf --add-rpath ${lib.makeLibraryPath [ vulkan-loader libGL wayland libxkbcommon libx11 libxcursor libxi ]} $out/bin/sysdeck-window
  '';

  meta = {
    description = "sysdeck in a window of its own";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeck-window";
    platforms = lib.platforms.linux;
  };
}
