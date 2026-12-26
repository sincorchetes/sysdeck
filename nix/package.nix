{ lib, rustPlatform, sqlite, pkg-config, libxkbcommon, zstd
# The crates to build, and the panels of the dashboard (`null`: all of them). The module fills them
# in from the options that are on (`components.nix`), so nothing that is off is compiled.
, crates ? [ "sysdeck" "sysdeckd" "sysdeck-signalsd" "sysdeck-priorityd" "sysdeck-powerd" "sysdeck-fand" "sysdeck-gpud" "sysdeck-sessiond" "sysdeck-keyringd" "sysdeck-owners" "sysdeck-zfsd" "sysdeck-clipboardd" "sysdeck-finder-scan" "sysdeck-sysctld" "sysdeck-logindd" ]
, panels ? null
# The commit it is built from (`sysdeck --version`): the store has no `.git` to ask.
, revision ? null
}:

rustPlatform.buildRustPackage {
  # One package: `sysdeck` (the terminal dashboard), `sysdeckd`, `sysdeck-signalsd`, `sysdeck-priorityd`, `sysdeck-powerd`, `sysdeck-fand` and `sysdeck-gpud` (the services), `sysdeck-sessiond` (the session service) and `sysdeck-keyringd` (the keyring).
  pname = "sysdeck";
  env = lib.optionalAttrs (revision != null) { SYSDECK_COMMIT = revision; };
  version = "0.1.0";

  # Only what the build needs, so target/ and mutants.out/ never enter the store.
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
    ];
  };
  cargoLock = import ./cargo-lock.nix;

  cargoBuildFlags = lib.concatMap (name: [ "--package" name ]) crates;

  # Only the panels asked for: `sysdeck` has one cargo feature for each (docs/design/panels.md).
  buildNoDefaultFeatures = panels != null && builtins.elem "sysdeck" crates;
  buildFeatures = lib.optionals (panels != null) (map (name: "sysdeck/${name}") panels);

  # rustables generates its netlink bindings with bindgen at build time; `sysdeck-wayland` (the keyboard of its clients)
  # asks pkg-config for xkbcommon, found by building the clipboard for real.
  nativeBuildInputs = [ rustPlatform.bindgenHook pkg-config ];

  # The Sysinfo panel counts packages by reading the databases of rpm and Nix with SQLite, and
  # the linker asks for it (`-lsqlite3`): without it the build fails with "cannot find -lsqlite3".
  # `zstd` is for `rustic_core` (the backups): `zstd-sys` asks pkg-config for `libzstd` and the build fails
  # with "The system library `libzstd` required by crate `zstd-sys` was not found" (found by the VM battery
  # of the capture class).
  buildInputs = [ sqlite libxkbcommon zstd ];

  # The integration tests start their own dbus-daemon; CI and `t-int` run them.
  doCheck = false;

  postInstall = (import ./notices.nix).install "sysdeck";

  meta = {
    description = "sysdeck terminal dashboard and its system service (sysdeckd)";
    license = lib.licenses.gpl3Plus;
    mainProgram = "sysdeck";
    platforms = lib.platforms.linux;
  };
}
