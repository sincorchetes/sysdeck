{ pkgs ? import <nixpkgs> { } }:

# Not a virtual machine: the exposure of every unit that `packaging` ships, as `systemd-analyze security`
# scores it offline, must not be over the threshold written here for it. A unit that is hardened lowers
# its threshold in the same change; a unit that is new has to have one (a template with no threshold, or
# a threshold with no template, fails), so nothing goes unwatched and nothing is opened by accident.
#   nix-build nix/tests/units-security.nix
#
# `systemd-analyze security --offline` starts a manager of its own that needs `/run`, which the sandbox of
# `nix build` does not have, so it runs inside `bwrap` with a `/run` in memory. That needs user namespaces
# in the sandbox: where there are none the test FAILS with a message, it is never skipped.
#
# Thresholds are whole numbers in tenths, as `--threshold` takes them (`37` is 3.7), and are the score
# measured on 2026-12-23 plus 0.2, so that a small change of the scale of systemd with a new nixpkgs does
# not break the build; each change that hardens a unit lowers its own to the new score plus 0.2.
let
  inherit (pkgs) lib;

  system = {
    "sysdeck-backup-cycle@" = 8;
    "sysdeck-backup-guest-run@" = 9;
    "sysdeck-backup-maintain" = 6;
    "sysdeck-backup-run-btrfs-mount@" = 43;
    "sysdeck-backup-run-btrfs-snapshot@" = 16;
    "sysdeck-backup-run-capture@" = 8;
    "sysdeck-backup-run-mount@" = 43;
    "sysdeck-backup-run-restore@" = 10;
    "sysdeck-backup-run-snapshot@" = 26;
    "sysdeck-backup-run-zfs-mount@" = 44;
    "sysdeck-backup-run-zfs-snapshot@" = 21;
    "sysdeck-backup-scheduled" = 6;
    "sysdeck-backupd" = 8;
    "sysdeck-fand" = 10;
    "sysdeck-gpud" = 10;
    "sysdeck-groupd" = 8;
    "sysdeck-logindd" = 8;
    "sysdeck-netd" = 8;
    "sysdeck-powerd" = 10;
    "sysdeck-priorityd" = 10;
    "sysdeck-repod" = 8;
    "sysdeck-selinuxd" = 10;
    "sysdeck-signalsd" = 10;
    "sysdeck-sysctld" = 8;
    "sysdeck-ufw-run@" = 22;
    "sysdeck-ufwd" = 8;
    "sysdeck-zfs-run-create@" = 21;
    "sysdeck-zfs-run-dataset@" = 21;
    "sysdeck-zfs-run-destroy@" = 21;
    "sysdeck-zfs-run-key@" = 21;
    "sysdeck-zfs-run-pool@" = 21;
    "sysdeck-zfs-run-read@" = 14;
    "sysdeck-zfsd" = 8;
    "sysdeckd" = 16;
  };

  user = {
    "sysdeck-backup-watch" = 33;
    "sysdeck-owners-backup-watch@" = 58;
    "sysdeck-clipboardd" = 33;
    "sysdeck-finder-scan" = 29;
    "sysdeck-keyringd" = 33;
    "sysdeck-owners-clipboardd@" = 58;
    "sysdeck-owners-keyringd-programs@" = 58;
    "sysdeck-owners-keyringd@" = 58;
    "sysdeck-owners-printingd@" = 58;
    "sysdeck-printingd" = 33;
    "sysdeck-wm-sessiond" = 33;
  };

  # Documented exceptions (`docs/design/login.md`, "Why entryd is not sandboxed"): the session of the
  # user descends from the unit of the supervisor, so it stays open on purpose.
  login = {
    "sysdeck-entryd" = 96;
    "sysdeck-greeter" = 16;
  };

  # The greeter exists twice: the template of `packaging/login/units` and the unit of the module for
  # NixOS (`login-module.nix`). The unit that runs on NixOS is the second, so it is scored too, and the
  # lines of its sandbox have to say the same as the template's. Each step of the hardening of the
  # greeter adds its keys here.
  greeterSandbox = [
    "NoNewPrivileges"
    "InaccessiblePaths"
    "CapabilityBoundingSet"
    "MemoryDenyWriteExecute"
    "RestrictNamespaces"
    "RestrictSUIDSGID"
    "RestrictRealtime"
    "LockPersonality"
    "SystemCallArchitectures"
    "UMask"
    "RemoveIPC"
    "ProtectClock"
    "ProtectHostname"
    "ProtectKernelLogs"
    "ProtectKernelModules"
    "RestrictAddressFamilies"
    "IPAddressDeny"
    "ProtectSystem"
    "ReadWritePaths"
    "PrivateTmp"
    "ProtectProc"
    "ProtectKernelTunables"
    "ProtectControlGroups"
    "SystemCallFilter"
    "SystemCallErrorNumber"
    # What a client may make the kiosk hold (docs/design/kiosk-audit.md, F2 and F3).
    "LimitNOFILE"
    "MemoryMax"
    "TasksMax"
  ];

  # Not built: only the text of the unit is read, and the programs it points to do not exist here.
  notBuilt = pkgs.runCommand "sysdeck-not-built" { } "mkdir -p $out/bin $out/libexec/sysdeck-login";
  nixos = (import (pkgs.path + "/nixos") {
    configuration = { ... }: {
      imports = [ ../module.nix ];
      boot.loader.grub.enable = false;
      fileSystems."/" = { device = "x"; fsType = "ext4"; };
      system.stateVersion = "25.11";
      programs.sysdeck.login.enable = true;
      programs.sysdeck.login.package = notBuilt;
    };
  }).config;
  greeterOnNixos = pkgs.writeText "sysdeck-greeter-nixos.service"
    (builtins.unsafeDiscardStringContext nixos.systemd.units."sysdeck-greeter.service".text);

  # Files of D-Bus activation that are named like a unit and are not one.
  notUnits = [ "org.sysdeck.Keyring1" "org.sysdeck.KeyringPrompt1" ];

  names = dir: suffix: lib.sort (a: b: a < b) (lib.filter (name: !(lib.elem name notUnits))
    (map (lib.removeSuffix suffix)
      (lib.filter (lib.hasSuffix suffix) (builtins.attrNames (builtins.readDir dir)))));
  covered = what: dir: suffix: table:
    let
      shipped = names dir suffix;
      watched = lib.sort (a: b: a < b) (builtins.attrNames table);
      without = lib.subtractLists watched shipped;
      stale = lib.subtractLists shipped watched;
    in
    assert lib.assertMsg (without == [ ])
      "${what}: no threshold for ${toString without}; add it to nix/tests/units-security.nix";
    assert lib.assertMsg (stale == [ ])
      "${what}: a threshold for what is not shipped: ${toString stale}";
    true;

  packaging = ../../packaging;
  checks = scope: dir: suffix: table: lib.concatStringsSep "\n" (lib.mapAttrsToList
    (name: threshold: "check ${scope} ${name} ${dir}/${name}${suffix} ${toString threshold}")
    table);
in
assert covered "packaging/systemd" (packaging + "/systemd") ".service.in" system;
assert covered "packaging/user" (packaging + "/user") ".service.in" user;
assert covered "packaging/login/units" (packaging + "/login/units") ".service" login;
pkgs.runCommand "sysdeck-units-security"
{
  nativeBuildInputs = [ pkgs.systemd pkgs.bubblewrap ];
} ''
  work=$PWD/units
  mkdir -p "$work"
  # The same namespace for every call: a /run in memory, and the user's runtime directory.
  inside() {
    bwrap --ro-bind /nix /nix --bind "$PWD" "$PWD" --tmpfs /run --dir /run/user/1000 \
      --setenv XDG_RUNTIME_DIR /run/user/1000 --tmpfs /tmp --proc /proc --dev /dev \
      --unshare-user --unshare-pid "$@"
  }
  inside true || {
    echo "this sandbox does not allow user namespaces, which this test needs (bwrap); it is not skipped" >&2
    exit 1
  }

  fail=0
  # check <system|user|login> <unit> <source> <threshold>
  check() {
    scope=$1; name=$2; source=$3; limit=$4
    unit="$work/$scope/$name.service"
    mkdir -p "$work/$scope"
    sed -e 's|@REPOSITORY@|/var/backups/repository|g' -e 's|@[A-Z_]*@|/nix/store/x/bin|g' "$source" > "$unit"
    flag=; [ "$scope" = user ] && flag=--user
    if report=$(inside systemd-analyze $flag security --offline=true --no-pager --threshold="$limit" "$unit" 2>&1); then
      printf '%-44s %s\n' "$name" "$(echo "$report" | sed -n 's/.*level for [^:]*: //p') (threshold $limit)"
    else
      echo "$name: over its threshold of $limit tenths, or not readable:" >&2
      echo "$report" | grep -E '✗|Overall|rror|Failed' >&2
      fail=1
    fi
  }

  ${checks "system" "${packaging}/systemd" ".service.in" system}
  ${checks "user" "${packaging}/user" ".service.in" user}
  ${checks "login" "${packaging}/login/units" ".service" login}
  check nixos sysdeck-greeter ${greeterOnNixos} ${toString login."sysdeck-greeter"}

  # The sandbox of the greeter says the same in the template and on NixOS, key by key: what each
  # lists, as words, in any order and over any number of lines (`yes` and `true` are the same word).
  words() {
    grep "^$2=" "$1" | sed -e "s/^$2=//" -e 's/^yes$/true/' | tr ' ' '\n' | grep -v '^$' | sort | tr '\n' ' ' || true
  }
  for key in ${toString greeterSandbox}; do
    here=$(words ${packaging}/login/units/sysdeck-greeter.service "$key")
    there=$(words ${greeterOnNixos} "$key")
    if [ "$key" != CapabilityBoundingSet ] && [ -z "$here" ]; then
      echo "the template of the greeter has no $key=" >&2; fail=1
    fi
    if [ "$here" != "$there" ]; then
      echo "sysdeck-greeter: $key= is '$here' in packaging/login and '$there' in login-module.nix" >&2
      fail=1
    fi
  done
  # An empty list is a line too: CapabilityBoundingSet= is on both.
  grep -q '^CapabilityBoundingSet=$' ${packaging}/login/units/sysdeck-greeter.service || { echo "the template of the greeter has no empty CapabilityBoundingSet=" >&2; fail=1; }
  grep -q '^CapabilityBoundingSet=$' ${greeterOnNixos} || { echo "the unit of NixOS has no empty CapabilityBoundingSet=" >&2; fail=1; }

  # The threshold bites: a unit scored 3.5 is over a threshold of 1.
  if inside systemd-analyze security --offline=true --no-pager --threshold=1 "$work/system/sysdeckd.service" >/dev/null 2>&1; then
    echo "a threshold of 1 did not fail for sysdeckd: the test would pass whatever the units say" >&2
    fail=1
  fi
  [ $fail = 0 ]
  touch $out
''
