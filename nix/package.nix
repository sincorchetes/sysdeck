{ lib, rustPlatform }:

rustPlatform.buildRustPackage {
  pname = "sysdeckd";
  version = "0.1.0";

  # Only what the build needs, so target/ and mutants.out/ never enter the store.
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../crates
    ];
  };
  cargoLock.lockFile = ../Cargo.lock;

  cargoBuildFlags = [ "--package" "sysdeckd" ];

  # The integration tests start their own dbus-daemon; CI and `t-int` run them.
  doCheck = false;

  meta = {
    description = "sysdeck system service: management, information and debugging";
    mainProgram = "sysdeckd";
    platforms = lib.platforms.linux;
  };
}
