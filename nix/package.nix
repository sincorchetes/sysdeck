{ lib, rustPlatform, sqlite }:

rustPlatform.buildRustPackage {
  # One package: `sysdeck` (the terminal dashboard), `sysdeckd`, `sysdeck-signalsd`, `sysdeck-priorityd`, `sysdeck-powerd`, `sysdeck-fand` and `sysdeck-gpud` (the services), `sysdeck-sessiond` (the session service) and `sysdeck-keyringd` (the keyring).
  pname = "sysdeck";
  version = "0.1.0";

  # Only what the build needs, so target/ and mutants.out/ never enter the store.
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      # Not the compositor: a workspace of its own, with a large `target/` where it was built.
      (lib.fileset.difference ../crates (lib.fileset.maybeMissing ../crates/sysdeck-wm))
      ../vendor
    ];
  };
  cargoLock.lockFile = ../Cargo.lock;

  cargoBuildFlags = [ "--package" "sysdeck" "--package" "sysdeckd" "--package" "sysdeck-signalsd" "--package" "sysdeck-priorityd" "--package" "sysdeck-powerd" "--package" "sysdeck-fand" "--package" "sysdeck-gpud" "--package" "sysdeck-sessiond" "--package" "sysdeck-keyringd" "--package" "sysdeck-zfsd" "--package" "sysdeck-clipboardd" ];

  # rustables generates its netlink bindings with bindgen at build time.
  nativeBuildInputs = [ rustPlatform.bindgenHook ];

  # The Sysinfo panel counts packages by reading the databases of rpm and Nix with SQLite, and
  # the linker asks for it (`-lsqlite3`): without it the build fails with "cannot find -lsqlite3".
  buildInputs = [ sqlite ];

  # The integration tests start their own dbus-daemon; CI and `t-int` run them.
  doCheck = false;

  meta = {
    description = "sysdeck terminal dashboard and its system service (sysdeckd)";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeck";
    platforms = lib.platforms.linux;
  };
}
