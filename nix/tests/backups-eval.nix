{ pkgs ? import <nixpkgs> { } }:

# Not a virtual machine: what NixOS installs for the system backups is what `packaging/` says.
#   - each unit and socket is the template with the folder of the programs and the folder of the
#     tools of LVM filled in, line for line, so the hardening is written once (and the unit that
#     mounts keeps the lack of a mount namespace that `crates/sysdeck-backupd/tests/units.rs` pins);
#   - the bus name, the user and the folders are the ones of the code (`sysdeck-core`) and of
#     `packaging/tmpfiles.conf`;
#   - no unit of the backups is written again in Nix, and the file of the volumes is a copy.
#   nix-build nix/tests/backups-eval.nix
let
  inherit (pkgs) lib;
  notBuilt = pkgs.runCommand "sysdeck-not-built" { } "mkdir -p $out/bin";
  tools = pkgs.runCommand "sysdeck-not-built-tools" { } "mkdir -p $out/bin";

  # The machine as the test reads it, and the same machine with more said about the backups.
  evaluateWith = module: extra: (import (pkgs.path + "/nixos") {
    configuration = { ... }: {
      imports = [ ../module.nix module ];
      boot.loader.grub.enable = false;
      fileSystems."/" = { device = "x"; fsType = "ext4"; };
      system.stateVersion = "25.11";
      # Not built: the test reads only where the units point.
      programs.sysdeck.package = notBuilt;
      services.sysdeckd.package = notBuilt;
      services.lvm.enable = true;
      boot.supportedFilesystems = [ "zfs" "btrfs" ];
      networking.hostId = "8425e349";
      services.sysdeckd.backups = {
        enable = true;
        volumes = { "vg0/data" = "/data"; "vg0/home" = "/home"; };
        repository = "/var/lib/sysdeck-backup-repository";
        retention = { last = 3; weekly = 4; checkPercent = 5; };
        schedule = { intervalHours = 12; retryHours = 3; };
        exclude = [ "*.swp" ];
        excludeFor."vg0/home" = [ "/downloads" ];
        excludeFor."zfs:tank/home" = [ "/cache" ];
        excludeFor."btrfs:d850e6f5-459f-44da-b3be-9a0168fd2c10/@home" = [ "/.cache" ];
        toolsPackage = tools;
        zfs = { enable = true; datasets."tank/home" = "/home"; };
        btrfs = { enable = true; subvolumes."d850e6f5-459f-44da-b3be-9a0168fd2c10/@home" = "/srv/home"; };
      } // extra;
    };
  }).config;
  evaluate = evaluateWith { };
  config = evaluate { };

  # What the assertions of the module say about a list of exclusions that the program would refuse.
  refused = extra: lib.any (a: !a.assertion) (evaluate extra).assertions;

  # The same machine with libvirt judged by polkit (the system connection of the Machines panel, which
  # the unit that freezes the guests needs) and two machines to freeze.
  systemConnection = { programs.sysdeck.machines = { enable = true; systemConnection.enable = true; }; };
  uuidA = "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11";
  uuidB = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";
  pin = "9fcfb10087aa59c0444eec59996379dd1c010fbbc866343e08ed2a78e02f1f83";
  guests = { quiesce.domains = { ${uuidA} = { inherit pin; onAgentFailure = "abort"; }; ${uuidB} = { inherit pin; }; }; };
  guestConfig = evaluateWith systemConnection guests;
  guestRefused = module: extra: lib.any (a: !a.assertion) (evaluateWith module extra).assertions;
  # The libvirtd module of NixOS writes rules of its own in the same text (one for its group): only
  # the block of this unit is looked at.
  ourRule = builtins.head (lib.splitString "});" (lib.last (lib.splitString "// The unit that freezes the libvirt guests" guestConfig.security.polkit.extraConfig)));
  guestUser = "sysdeck-backup-guest";
  guestFolder = "d /run/sysdeck-backup-guest 0700 ${guestUser} ${guestUser} -";

  # A constant of `crates/sysdeck-core/src/backups.rs`, read from the source.
  rustConstant = name:
    let
      line = lib.findFirst (l: lib.hasPrefix "pub const ${name}:" l) null
        (lib.splitString "\n" (builtins.readFile ../../crates/sysdeck-core/src/backups.rs));
      value = builtins.match ".*= \"([^\"]*)\";.*" line;
    in
    if value == null then throw "${name} is not in sysdeck-core" else builtins.head value;
  busName = rustConstant "BACKUPS_NAME";
  userName = rustConstant "BACKUPS_USER";
  runsUser = rustConstant "BACKUPS_RUNS_USER";
  classGroup = rustConstant "BACKUPS_CLASS_GROUP";

  # The lines of `packaging/tmpfiles.conf` about the backups, with the spaces made one.
  squash = l: lib.concatStringsSep " " (lib.filter (w: w != "") (lib.splitString " " l));
  packagedTmpfiles = map squash (lib.filter (l: lib.hasPrefix "d /run/sysdeck-backup" l)
    (lib.splitString "\n" (builtins.readFile ../../packaging/tmpfiles.conf)));

  bin = "${config.programs.sysdeck.package}/bin";
  packages = map toString config.systemd.packages;
  guestPackages = map toString guestConfig.systemd.packages;
  dbusPackages = map toString config.services.dbus.packages;
  written = lib.filter (n: lib.hasPrefix "sysdeck-backup" n) (lib.attrNames config.systemd.services);
  etc = config.environment.etc."sysdeck/backup-volumes";
in
assert lib.assertMsg (written == [ ]) "units written again in Nix: ${toString written}";
assert lib.assertMsg (busName == "org.sysdeck.Backups1") "the bus name of the code is ${busName}";
assert lib.assertMsg (config.users.users.${userName}.isSystemUser) "no system user ${userName}";
# The service on the bus is not the user of the runs (M12 of `security-audit.md`): it is in their group,
# and only the user of the runs is in the group of the sockets of the classes.
assert lib.assertMsg (userName != runsUser
  && config.users.users.${runsUser}.isSystemUser
  && config.users.users.${runsUser}.group == runsUser
  && config.users.users.${runsUser}.extraGroups == [ classGroup ]
  && config.users.users.${userName}.group == userName
  && config.users.users.${userName}.extraGroups == [ runsUser ]
  && config.users.groups.${classGroup}.members == [ runsUser ])
  "the users of the backups are not ${userName} in the group of ${runsUser}, and ${runsUser} alone in ${classGroup}";
assert lib.assertMsg (builtins.sort builtins.lessThan (lib.filter (lib.hasPrefix "d /run/sysdeck-backup") (map squash config.systemd.tmpfiles.rules))
  == builtins.sort builtins.lessThan (lib.filter (l: l != guestFolder) packagedTmpfiles))
  "the tmpfiles rules of the module are not those of packaging/tmpfiles.conf (the folder of the unit that freezes the guests apart): ${toString packagedTmpfiles}";
assert lib.assertMsg (builtins.sort builtins.lessThan (lib.filter (lib.hasPrefix "d /run/sysdeck-backup") (map squash guestConfig.systemd.tmpfiles.rules))
  == builtins.sort builtins.lessThan packagedTmpfiles)
  "with machines to freeze, the tmpfiles rules of the module are not those of packaging/tmpfiles.conf: ${toString packagedTmpfiles}";

# The unit that freezes the guests: nothing of it without a machine, and with machines exactly what
# `packaging/` says (its own user with no group, the folder, the rule of polkit for those machines).
assert lib.assertMsg (!(config.users.users ? ${guestUser}) && !(lib.hasInfix guestUser config.security.polkit.extraConfig)
  && !(config.systemd.sockets ? sysdeck-backup-guest-run)
  && !(lib.elem "sysdeck-backup-guest-run" (import ../components.nix { inherit lib config; }).crates))
  "something of the unit that freezes the guests is there with no machine to freeze";
assert lib.assertMsg (guestConfig.users.users.${guestUser}.isSystemUser
  && guestConfig.users.users.${guestUser}.group == guestUser
  && guestConfig.users.users.${guestUser}.extraGroups == [ ]
  && !(guestConfig.users.users.${guestUser}.isNormalUser))
  "the user of the unit that freezes the guests is a system user of its own with no group of libvirt";
assert lib.assertMsg (lib.elem "sysdeck-backup-guest-run" (import ../components.nix { inherit lib; config = guestConfig; }).crates)
  "the program of the unit that freezes the guests is not built when there is a machine to freeze";
assert lib.assertMsg (lib.all (s: lib.hasInfix s ourRule) [
  "subject.user != \"${guestUser}\""
  "org.libvirt.unix.manage"
  "org.libvirt.api.domain.fs-freeze"
  uuidA
  uuidB
  "domain_uuid"
] && !(lib.hasInfix "isInGroup" ourRule)
  && lib.length (lib.filter (lib.hasInfix "action.id") (lib.splitString "\n" ourRule)) == 2
  && lib.length (lib.splitString "polkit.Result.YES" ourRule) == 3)
  "the rule of polkit of the unit that freezes the guests is not the user, the connection and the freeze of those machines (and nothing else)";
assert lib.assertMsg (guestConfig.systemd.sockets.sysdeck-backup-guest-run.wantedBy == [ "sockets.target" ])
  "the socket of the unit that freezes the guests is not started with the others";
assert lib.assertMsg (guestRefused { } guests && guestRefused { programs.sysdeck.machines.enable = true; } guests
  && !(guestRefused systemConnection guests))
  "machines to freeze are accepted without the system connection of libvirt through polkit, or refused with it";
assert lib.assertMsg (etc.mode == "0644" && etc.user == "root" && etc.text == "vg0/data /data\nvg0/home /home\nzfs:tank/home /home\nbtrfs:d850e6f5-459f-44da-b3be-9a0168fd2c10/@home /srv/home\n")
  "the file of the volumes is a copy of root's (a link is not followed) with the volumes written";
assert lib.assertMsg (config.environment.etc."sysdeck/backup-retention".text == "last=3\nweekly=4\ncheck_percent=5\nrestore_files=3\n")
  "the file of the policy has what is not zero, a line each, in the order the program reads (the restore test is on by default, with three files)";
assert lib.assertMsg (config.environment.etc."sysdeck/backup-exclude".text == "*: *.swp\nbtrfs:d850e6f5-459f-44da-b3be-9a0168fd2c10/@home: /.cache\nvg0/home: /downloads\nzfs:tank/home: /cache\n")
  "the file of exclusions has the lines for every volume and for one, a line each";
assert lib.assertMsg (!(refused { }) && !(refused { exclude = [ "*.swp" "a b" "/a/b" "**/cache" "a: b" ]; }))
  "good patterns are refused";
assert lib.assertMsg (lib.all refused [
  { exclude = [ "!keep" ]; }
  { exclude = [ "*" ]; }
  { exclude = [ "/" ]; }
  { exclude = [ "/**" ]; }
  { exclude = [ "" ]; }
  { exclude = [ " a" ]; }
  { exclude = [ "a " ]; }
  { exclude = [ "a\nb" ]; }
  { exclude = [ "a\tb" ]; }
  { exclude = [ (lib.concatStrings (lib.genList (_: "x") 513)) ]; }
  { exclude = [ "*.swp" "*.swp" ]; }
  { exclude = lib.genList (n: "p${toString n}") 129; }
  { excludeFor."vg0/none" = [ "a" ]; }
])
  "a list that the program would refuse is accepted by the module";
assert lib.assertMsg (config.environment.etc."sysdeck/backup-schedule".text == "interval_hours=12\nretry_hours=3\n")
  "the file of the profile has what was given, a line each, and not the defaults";
assert lib.assertMsg (lib.all (t: config.systemd.timers.${t}.wantedBy == [ "timers.target" ])
  [ "sysdeck-backup-scheduled" "sysdeck-backup-maintain" ])
  "the timers of the calendar and of the maintenance are not started with the others";
assert lib.assertMsg (lib.all (s: config.systemd.sockets.${s}.wantedBy == [ "sockets.target" ])
  [ "sysdeck-backup-cycle" "sysdeck-backup-run-snapshot" "sysdeck-backup-run-mount" "sysdeck-backup-run-capture" "sysdeck-backup-run-restore" "sysdeck-backup-run-zfs-snapshot" "sysdeck-backup-run-zfs-mount" "sysdeck-backup-run-btrfs-snapshot" "sysdeck-backup-run-btrfs-mount" ])
  "a socket is not started with the others";
pkgs.runCommand "sysdeck-backups-eval" { } ''
  fail=0
  check() { # name of the unit as installed, template
    found=
    for package in ${toString packages}; do
      [ -e "$package/lib/systemd/system/$1" ] && found="$package/lib/systemd/system/$1"
    done
    if [ -z "$found" ]; then echo "$1: no unit comes from a package" >&2; fail=1; return; fi
    sed -e 's|@LIBEXECDIR@|${bin}|g' -e 's|@TOOLDIR@|${tools}/bin|g' \
      -e 's|@REPOSITORY@|/var/lib/sysdeck-backup-repository|g' -e 's|@CAPTURE@|--capture /run/sysdeck-backup-capture.sock|g' -e 's|@LIBVIRT@|libvirt-asks-polkit|g' \
      ${../../packaging/systemd}/$2 > expected
    if ! diff -u expected "$found"; then echo "$1: differs from its template" >&2; fail=1; fi
  }
  check sysdeck-backupd.service sysdeck-backupd.service.in
  check sysdeck-backup-cycle@.service sysdeck-backup-cycle@.service.in
  check sysdeck-backup-run-snapshot@.service sysdeck-backup-run-snapshot@.service.in
  check sysdeck-backup-run-mount@.service sysdeck-backup-run-mount@.service.in
  check sysdeck-backup-run-capture@.service sysdeck-backup-run-capture@.service.in
  check sysdeck-backup-run-restore@.service sysdeck-backup-run-restore@.service.in
  check sysdeck-backup-maintain.service sysdeck-backup-maintain.service.in
  check sysdeck-backup-scheduled.service sysdeck-backup-scheduled.service.in
  check sysdeck-backup-scheduled.timer sysdeck-backup-scheduled.timer
  check sysdeck-backup-maintain.timer sysdeck-backup-maintain.timer
  check sysdeck-backup-cycle.socket sysdeck-backup-cycle.socket
  check sysdeck-backup-run-snapshot.socket sysdeck-backup-run-snapshot.socket
  check sysdeck-backup-run-mount.socket sysdeck-backup-run-mount.socket
  check sysdeck-backup-run-capture.socket sysdeck-backup-run-capture.socket
  check sysdeck-backup-run-restore.socket sysdeck-backup-run-restore.socket
  check sysdeck-backup-run-zfs-snapshot@.service sysdeck-backup-run-zfs-snapshot@.service.in
  check sysdeck-backup-run-zfs-mount@.service sysdeck-backup-run-zfs-mount@.service.in
  check sysdeck-backup-run-zfs-snapshot.socket sysdeck-backup-run-zfs-snapshot.socket
  check sysdeck-backup-run-zfs-mount.socket sysdeck-backup-run-zfs-mount.socket
  check sysdeck-backup-run-btrfs-snapshot@.service sysdeck-backup-run-btrfs-snapshot@.service.in
  check sysdeck-backup-run-btrfs-mount@.service sysdeck-backup-run-btrfs-mount@.service.in
  check sysdeck-backup-run-btrfs-snapshot.socket sysdeck-backup-run-btrfs-snapshot.socket
  check sysdeck-backup-run-btrfs-mount.socket sysdeck-backup-run-btrfs-mount.socket

  # The unit that freezes the guests: no unit of it comes from a package without a machine to freeze,
  # and with machines the two files are the templates, the folder of the programs filled in.
  for package in ${toString packages}; do
    [ ! -e "$package/lib/systemd/system/sysdeck-backup-guest-run@.service" ] \
      && [ ! -e "$package/lib/systemd/system/sysdeck-backup-guest-run.socket" ] \
      || { echo "the unit that freezes the guests is installed with no machine to freeze" >&2; fail=1; }
  done
  for pair in 'sysdeck-backup-guest-run@.service sysdeck-backup-guest-run@.service.in' 'sysdeck-backup-guest-run.socket sysdeck-backup-guest-run.socket'; do
    set -- $pair
    found=
    for package in ${toString guestPackages}; do
      [ -e "$package/lib/systemd/system/$1" ] && found="$package/lib/systemd/system/$1"
    done
    if [ -z "$found" ]; then echo "$1: no unit comes from a package (with machines to freeze)" >&2; fail=1; continue; fi
    sed -e 's|@LIBEXECDIR@|${guestConfig.programs.sysdeck.package}/bin|g' -e 's|@LIBVIRT@|libvirt-asks-polkit|g' \
      ${../../packaging/systemd}/$2 > expected
    if ! diff -u expected "$found"; then echo "$1: differs from its template" >&2; fail=1; fi
  done
  # On NixOS the unit is told that libvirt asks polkit: the module does not build a system that
  # freezes guests where it is not so, and the configuration of libvirt is not where the unit reads.
  grep -q "^ExecStart=${guestConfig.programs.sysdeck.package}/bin/sysdeck-backup-guest-run serve libvirt-asks-polkit$" \
    $(for p in ${toString guestPackages}; do echo $p/lib/systemd/system/sysdeck-backup-guest-run@.service; done) 2>/dev/null \
    || { echo "the unit that freezes the guests does not run the program of this package" >&2; fail=1; }

  # The programs the units run are in the folder they were told, and the tools in theirs.
  grep -q "ExecStart=${bin}/sysdeck-backup-run mount --bin-dir ${tools}/bin" \
    $(for p in ${toString packages}; do echo $p/lib/systemd/system/sysdeck-backup-run-mount@.service; done) 2>/dev/null \
    || { echo "the unit that mounts does not run the program of this package with these tools" >&2; fail=1; }

  for class in snapshot mount; do
    grep -q "ExecStart=${bin}/sysdeck-backup-run-zfs zfs-$class --bin-dir ${tools}/bin" \
      $(for p in ${toString packages}; do echo $p/lib/systemd/system/sysdeck-backup-run-zfs-$class@.service; done) 2>/dev/null \
      || { echo "the unit of ZFS $class does not run the program of this package with these tools" >&2; fail=1; }
  done
  for class in snapshot mount; do
    grep -q "ExecStart=${bin}/sysdeck-backup-run-btrfs btrfs-$class --bin-dir ${tools}/bin" \
      $(for p in ${toString packages}; do echo $p/lib/systemd/system/sysdeck-backup-run-btrfs-$class@.service; done) 2>/dev/null \
      || { echo "the unit of Btrfs $class does not run the program of this package with these tools" >&2; fail=1; }
  done
  # Only the two units of ZFS have the device of ZFS, and no unit has the control device of Btrfs.
  for p in ${toString packages}; do
    for f in $p/lib/systemd/system/sysdeck-backup-*@.service; do
      [ -e "$f" ] || continue
      case "$f" in
        *run-zfs-*) grep -q '^DeviceAllow=/dev/zfs rw$' "$f" && ! grep -q btrfs "$f" || { echo "$f has no /dev/zfs or has to do with Btrfs" >&2; fail=1; } ;;
        *run-btrfs-*) ! grep -q "^DeviceAllow=/dev/btrfs-control" "$f" && ! grep -q "^DeviceAllow=/dev/zfs" "$f" || { echo "$f has /dev/btrfs-control or /dev/zfs" >&2; fail=1; } ;;
        *) ! grep -qiE 'zfs|btrfs' "$f" || { echo "$f has to do with ZFS or Btrfs" >&2; fail=1; } ;;
      esac
    done
  done

  # The bus: its policy names the user of the code, and the activation file starts the service.
  conf=
  svc=
  for package in ${toString dbusPackages}; do
    [ -e "$package/share/dbus-1/system.d/${busName}.conf" ] && conf="$package/share/dbus-1/system.d/${busName}.conf"
    [ -e "$package/share/dbus-1/system-services/${busName}.service" ] && svc="$package/share/dbus-1/system-services/${busName}.service"
  done
  [ -n "$conf" ] && grep -q 'policy user="${userName}"' "$conf" || { echo "no bus policy for ${userName}" >&2; fail=1; }
  [ -n "$svc" ] && grep -q '^User=${userName}$' "$svc" && grep -q '^SystemdService=sysdeck-backupd.service$' "$svc" \
    || { echo "no activation file that starts sysdeck-backupd as ${userName}" >&2; fail=1; }
  [ $fail = 0 ]
  touch $out
''
