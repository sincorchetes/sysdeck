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

  # rustables generates its netlink bindings with bindgen at build time.
  nativeBuildInputs = [ rustPlatform.bindgenHook ];

  # The integration tests start their own dbus-daemon; CI and `t-int` run them.
  doCheck = false;

  meta = {
    description = "sysdeck system service: management, information and debugging";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeckd";
    platforms = lib.platforms.linux;
  };
}
