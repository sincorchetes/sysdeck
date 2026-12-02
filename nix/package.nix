{ lib, rustPlatform }:

rustPlatform.buildRustPackage {
  # One package, seven programs: `sysdeck` (the terminal dashboard), `sysdeckd`, `sysdeck-signalsd`, `sysdeck-priorityd`, `sysdeck-powerd`, `sysdeck-fand` and `sysdeck-gpud` (the services).
  pname = "sysdeck";
  version = "0.1.0";

  # Only what the build needs, so target/ and mutants.out/ never enter the store.
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../crates
      ../vendor
    ];
  };
  cargoLock.lockFile = ../Cargo.lock;

  cargoBuildFlags = [ "--package" "sysdeck" "--package" "sysdeckd" "--package" "sysdeck-signalsd" "--package" "sysdeck-priorityd" "--package" "sysdeck-powerd" "--package" "sysdeck-fand" "--package" "sysdeck-gpud" ];

  # rustables generates its netlink bindings with bindgen at build time.
  nativeBuildInputs = [ rustPlatform.bindgenHook ];

  # The integration tests start their own dbus-daemon; CI and `t-int` run them.
  doCheck = false;

  meta = {
    description = "sysdeck terminal dashboard and its system service (sysdeckd)";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeck";
    platforms = lib.platforms.linux;
  };
}
