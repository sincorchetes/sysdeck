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
    "sysdeck-backup-run-snapshot@" = 42;
    "sysdeck-backup-run-zfs-mount@" = 44;
    "sysdeck-backup-run-zfs-snapshot@" = 21;
    "sysdeck-backup-scheduled" = 6;
    "sysdeck-backupd" = 8;
    "sysdeck-fand" = 36;
    "sysdeck-gpud" = 36;
    "sysdeck-groupd" = 8;
    "sysdeck-logindd" = 8;
    "sysdeck-netd" = 8;
    "sysdeck-powerd" = 36;
    "sysdeck-priorityd" = 36;
    "sysdeck-repod" = 8;
    "sysdeck-selinuxd" = 10;
    "sysdeck-signalsd" = 36;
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
    "sysdeckd" = 37;
  };

  user = {
    "sysdeck-backup-watch" = 58;
    "sysdeck-clipboardd" = 58;
    "sysdeck-finder-scan" = 58;
    "sysdeck-keyringd" = 58;
    "sysdeck-printingd" = 58;
    "sysdeck-wm-sessiond" = 58;
  };

  # Documented exceptions (`docs/design/login.md`, "Why entryd is not sandboxed"): the session of the
  # user descends from the unit of the supervisor, so it stays open on purpose.
  login = {
    "sysdeck-entryd" = 96;
    "sysdeck-greeter" = 90;
  };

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

  # The threshold bites: a unit scored 3.5 is over a threshold of 1.
  if inside systemd-analyze security --offline=true --no-pager --threshold=1 "$work/system/sysdeckd.service" >/dev/null 2>&1; then
    echo "a threshold of 1 did not fail for sysdeckd: the test would pass whatever the units say" >&2
    fail=1
  fi
  [ $fail = 0 ]
  touch $out
''
