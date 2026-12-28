{ pkgs ? import <nixpkgs> { } }:

# Not a virtual machine: it evaluates the options of the module and checks what each one turns on
# (and that what is off turns on nothing), without building any program.
#   nix-build nix/tests/options-eval.nix
let
  inherit (pkgs) lib;
  eval = extra: (import (pkgs.path + "/nixos") {
    configuration = { ... }: {
      imports = [ ../module.nix extra ];
      boot.loader.grub.enable = false;
      fileSystems."/" = { device = "x"; fsType = "ext4"; };
      system.stateVersion = "25.11";
    };
  }).config;

  panels = (builtins.fromTOML (builtins.readFile ../../crates/sysdeck/Cargo.toml)).features.default;
  dbusNames = c: map (p: p.name) c.services.dbus.packages;
  crates = c: lib.filter (f: f != "--package") c.programs.sysdeck.package.cargoBuildFlags;

  # Only the dashboard: nothing else may be on, built or started.
  minimal = eval { programs.sysdeck.enable = true; };
  # Everything the module can turn on, off by default.
  everything = eval {
    programs.sysdeck = {
      enable = true;
      printing.enable = true;
      machines = { enable = true; tpm.enable = true; };
      clipboard.enable = true;
      keyring.secretService.enable = true;
    };
    services.sysdeckd = { enable = true; sysctl.enable = true; logind.enable = true; };
  };
  # One panel only.
  one = eval {
    programs.sysdeck = {
      enable = true;
      modules = lib.genAttrs (lib.filter (n: n != "firewall") panels) (_: false);
    };
  };
  # The only panel is turned off.
  none = eval { programs.sysdeck = { enable = true; modules = lib.genAttrs panels (_: false); }; };

  # The system connection of the Machines panel, with the option that also needs polkit's access
  # driver: the line must be there once. And on its own, without the machines.
  system = eval {
    programs.sysdeck = {
      enable = true;
      machines = { enable = true; systemConnection.enable = true; anyUserMayCall = true; };
    };
  };
  orphan = eval { programs.sysdeck = { enable = true; machines.systemConnection.enable = true; }; };
  count = needle: text: lib.length (lib.filter (l: lib.hasInfix needle l) (lib.splitString "\n" text));

  failed = c: lib.any (a: !a.assertion) c.assertions;
  # The system backups: on with two volumes, on with no volumes, and with names that are not.
  # `vols` are names; each gets a path of its own. `extra` is merged over the options.
  pathOf = v: "/v/${lib.replaceStrings [ "/" ] [ "-" ] v}";
  backupsOn = vols: extra: eval (lib.recursiveUpdate { services.lvm.enable = true; services.sysdeckd.backups = { enable = true; volumes = lib.listToAttrs (map (v: { name = v; value = pathOf v; }) vols); }; } extra);
  backups = backupsOn [ "vg0/data" "vg0/home" ] { };
  backupsNone = backupsOn [ ] { };
  # ZFS in the system, as the module that asks for it needs.
  backupsZfs = { boot.supportedFilesystems = [ "zfs" ]; networking.hostId = "8425e349"; services.sysdeckd.backups.zfs.enable = true; };
  backupsBtrfs = { boot.supportedFilesystems = [ "btrfs" ]; services.sysdeckd.backups.btrfs.enable = true; };
  backupsNoLvm = backupsOn [ "vg0/data" ] { services.lvm.enable = lib.mkForce false; };

  checks = {
    "minimal: no printing" = !minimal.services.printing.enable;
    "minimal: no libvirt" = !minimal.virtualisation.libvirtd.enable;
    "minimal: no avahi" = !minimal.services.avahi.enable;
    "minimal: no service user" = !(minimal.users.users ? sysdeck-sysctl) && !(minimal.users.users ? sysdeckd);
    "minimal: builds the dashboard and the keyring only" = crates minimal == [ "sysdeck" "sysdeck-keyringd" "sysdeck-owners" ];
    "minimal: every panel" = minimal.programs.sysdeck.package.buildFeatures == [ ];

    "everything: printing" = everything.services.printing.enable && everything.services.avahi.enable;
    "everything: printingd is built and started by a graphical session" =
      lib.elem "sysdeck-printingd" (crates everything)
      && everything.systemd.user.services.sysdeck-printingd.wantedBy == [ "graphical-session.target" ];
    "minimal: no printingd" = !(lib.elem "sysdeck-printingd" (crates minimal))
      && !(minimal.systemd.user.services ? sysdeck-printingd);
    "everything: cups-pk-helper on the bus" = lib.any (n: lib.hasPrefix "cups-pk-helper" n) (dbusNames everything);
    "everything: libvirt and libvirt-dbus" =
      everything.virtualisation.libvirtd.enable && everything.virtualisation.libvirtd.qemu.swtpm.enable
      && lib.any (n: lib.hasPrefix "libvirt-dbus" n) (dbusNames everything);
    "everything: sysctl and logind users" =
      everything.users.users.sysdeck-sysctl.isSystemUser && everything.users.users.sysdeck-logind.isSystemUser;
    "everything: tmpfiles of the written files" =
      lib.any (lib.hasPrefix "f /etc/sysctl.d/90-sysdeck.conf") everything.systemd.tmpfiles.rules;
    "everything: secret service switch" =
      everything.systemd.user.services.sysdeck-keyringd.environment.SYSDECK_KEYRING_SECRET_SERVICE == "1";
    "everything: clipboardd is built" = lib.elem "sysdeck-clipboardd" (crates everything);
    "everything: the services are built" =
      lib.all (c: lib.elem c (crates everything)) [ "sysdeckd" "sysdeck-sysctld" "sysdeck-logindd" ];
    "everything: nothing asserts" = !failed everything;

    "system connection: the socket is open and polkit decides, with the line written once" =
      system.systemd.sockets.libvirtd.socketConfig.SocketMode == "0666"
      && count "access_drivers" system.virtualisation.libvirtd.extraConfig == 1
      && !failed system;
    "system connection: off by default, nothing changes" =
      !(everything.systemd.sockets.libvirtd.socketConfig ? SocketMode)
      && count "access_drivers" everything.virtualisation.libvirtd.extraConfig == 0;
    "system connection: refused without the machines" = failed orphan;

    "backups: off by default, nothing is built, made or started" =
      !(lib.elem "sysdeck-backupd" (crates minimal)) && !(lib.elem "sysdeck-backup-lvm" (crates everything))
      && !(minimal.users.users ? sysdeck-backup) && !(minimal.environment.etc ? "sysdeck/backup-volumes")
      && !(minimal.systemd.sockets ? sysdeck-backup-cycle)
      && !(lib.any (lib.hasPrefix "d /run/sysdeck-backup") minimal.systemd.tmpfiles.rules);
    "backups: the three programs are built" =
      lib.all (c: lib.elem c (crates backups)) [ "sysdeck-backupd" "sysdeck-backup-cycle" "sysdeck-backup-lvm" ];
    "backups: a user of their own and the three sockets, started with the others" =
      backups.users.users.sysdeck-backup.isSystemUser && backups.users.users.sysdeck-backupd.isSystemUser
      && lib.all (s: backups.systemd.sockets.${s}.wantedBy == [ "sockets.target" ])
        [ "sysdeck-backup-cycle" "sysdeck-backup-run-snapshot" "sysdeck-backup-run-mount" ];
    "backups: the list of volumes is a copy that root owns, with one volume a line" =
      backups.environment.etc."sysdeck/backup-volumes".text == "vg0/data /v/vg0-data\nvg0/home /v/vg0-home\n"
      && backups.environment.etc."sysdeck/backup-volumes".mode == "0644"
      && backups.environment.etc."sysdeck/backup-volumes".user == "root";
    "backups: the folders are the state of the user and the mounts of root" =
      lib.elem "d /run/sysdeck-backup 0750 sysdeck-backup sysdeck-backup -" backups.systemd.tmpfiles.rules
      && lib.elem "d /run/sysdeck-backup-mnt 0700 root root -" backups.systemd.tmpfiles.rules;
    "backups: the folders of LVM that the class that makes snapshots may write are made, and only with the backups on" =
      lib.all (d: lib.elem "d ${d} 0700 root root -" backups.systemd.tmpfiles.rules
        && !(lib.any (lib.hasInfix d) minimal.systemd.tmpfiles.rules))
        [ "/run/lock/lvm" "/etc/lvm/archive" "/etc/lvm/backup" ];
    "backups: polkit is on and its actions are installed, with nothing else of sysdeck on" =
      backups.security.polkit.enable
      && lib.any (p: (p.name or "") == "org.sysdeck.policy") backups.environment.systemPackages
      && !(lib.any (p: (p.name or "") == "org.sysdeck.policy") minimal.environment.systemPackages);
    "backups watch: on with the backups, a user service of the session and the programs it needs"
      = lib.all (c: lib.elem c (crates backups)) [ "sysdeck-backup-watch" "sysdeck-owners" ]
        && backups.systemd.user.services.sysdeck-backup-watch.wantedBy == [ "graphical-session.target" ]
        && lib.any (p: lib.hasInfix "sysdeck-backup-watch-unit" (toString p)) backups.systemd.packages;
    "backups watch: off by its option, nothing of it is built or started"
      = let off = backupsOn [ "vg0/data" ] { services.sysdeckd.backups.watch.enable = false; }; in
        !failed off
        && !(lib.elem "sysdeck-backup-watch" (crates off))
        && !(lib.elem "sysdeck-owners" (crates off))
        && !(off.systemd.user.services.sysdeck-backup-watch.wantedBy != [ ])
        && !(lib.any (p: lib.hasInfix "sysdeck-backup-watch-unit" (toString p)) off.systemd.packages);
    "backups watch: with no backups there is no watch"
      = !(lib.elem "sysdeck-backup-watch" (crates minimal))
        && !(minimal.systemd.user.services ? sysdeck-backup-watch);
    "backups: nothing asserts" = !failed backups;
    "backups: no volumes is allowed, and said" = !failed backupsNone && backupsNone.warnings != [ ];
    "backups: no LVM is refused" = failed backupsNoLvm;
    "backups: names that are not volumes of LVM are refused" = lib.all (v: failed (backupsOn [ v ] { })) [
      "vg0" "/data" "vg0/" "vg0//data" "vg0/a/b" "vg0/-data" "-vg0/data" "vg0/.." "./data" "vg0/da ta" "vg0/data;rm" "vg0/dé"
      "vg0/${lib.concatStrings (lib.genList (_: "a") 129)}"
    ];
    "backups: names of LVM are accepted, and too many are not" =
      !failed (backupsOn [ "vg-1/a.b_c+d" "vg0/.hidden" ] { })
      && !failed (backupsOn (lib.genList (i: "vg0/v${toString i}") 256) { })
      && failed (backupsOn (lib.genList (i: "vg0/v${toString i}") 257) { });

    "backups: with no repository a run is a trial: no class that copies, no user for it, no flag"
      = !(backups.systemd.sockets ? sysdeck-backup-run-capture)
      && !(backups.users.users ? sysdeck-backup-capture)
      && !(backups.environment.etc ? "sysdeck/backup-repository");
    "backups: with a repository the class that copies has its socket, its user and the folder written"
      = let c = backupsOn [ "vg0/data" ] { services.sysdeckd.backups.repository = "/var/lib/sysdeck-backup-repository"; }; in
        !failed c && c.systemd.sockets.sysdeck-backup-run-capture.wantedBy == [ "sockets.target" ]
        && c.users.users.sysdeck-backup-capture.isSystemUser
        && c.environment.etc."sysdeck/backup-repository".text == "/var/lib/sysdeck-backup-repository\n"
        && c.environment.etc."sysdeck/backup-repository".user == "root";
    "backups: the round of maintenance is there with a repository, and its policy only says what is not zero"
      = let c = backupsOn [ "vg0/data" ] { services.sysdeckd.backups = { repository = "/var/lib/r"; retention = { daily = 7; yearly = 1; }; }; }; in
        !failed c && c.environment.etc."sysdeck/backup-retention".text == "daily=7\nyearly=1\nrestore_files=3\n"
        && !(backups.environment.etc ? "sysdeck/backup-retention");
    "backups: the restore test is on by default with three files, is off with 0 and is at most ten" =
      let
        text = n: (backupsOn [ "vg0/data" ] { services.sysdeckd.backups = { repository = "/var/lib/r"; retention = { last = 1; restoreFiles = n; }; }; }).environment.etc."sysdeck/backup-retention".text;
        # A value out of its range is a type error, which shows when the text is asked for.
        refused = n: !(builtins.tryEval (text n)).success;
      in
      text 0 == "last=1\n" && text 10 == "last=1\nrestore_files=10\n" && refused 11 && refused (-1);
    "backups: a policy with no repository is refused, and all zeros is a file that forgets nothing" =
      failed (backupsOn [ "vg0/data" ] { services.sysdeckd.backups.retention = { last = 1; }; })
      && (backupsOn [ "vg0/data" ] { services.sysdeckd.backups = { repository = "/var/lib/r"; retention = { restoreFiles = 0; }; }; }).environment.etc."sysdeck/backup-retention".text == "";
    "backups: a repository or a recorded path that is not plain is refused" =
      lib.all (r: failed (backupsOn [ "vg0/data" ] { services.sysdeckd.backups.repository = r; })) [
        "relative" "/" "/a//b" "/a/../b" "/a/./b" "/a b" "/etc/repo" "/run/sysdeck-backup-mnt/x" "/a;b"
      ]
      && lib.all (p: failed (eval { services.lvm.enable = true; services.sysdeckd.backups = { enable = true; volumes."vg0/data" = p; }; })) [
        "data" "/a/" "/a//b" "/a/../b" "/a b" "/a\nb" ""
      ];

    "backups zfs: off by default, no unit, no socket and no program of ZFS" =
      !(backups.systemd.sockets ? sysdeck-backup-run-zfs-snapshot)
      && !(backups.systemd.sockets ? sysdeck-backup-run-zfs-mount)
      && !(lib.elem "sysdeck-backup-zfs-run" (crates backups))
      && !(lib.any (p: lib.hasInfix "zfs" (p.name or "")) backups.systemd.packages);
    "backups zfs: on, the two classes have their sockets, started with the others, and the program is built"
      = let c = backupsOn [ "vg0/data" ] backupsZfs; in
        !failed c
        && lib.all (s: c.systemd.sockets.${s}.wantedBy == [ "sockets.target" ])
          [ "sysdeck-backup-run-zfs-snapshot" "sysdeck-backup-run-zfs-mount" ]
        && lib.elem "sysdeck-backup-zfs-run" (crates c);
    "backups zfs: a machine with only datasets does not need LVM, and one with a volume or with nothing still does"
      = let noLvm = extra: backupsOn [ ] (lib.recursiveUpdate { services.lvm.enable = lib.mkForce false; } extra); in
        !failed (noLvm (lib.recursiveUpdate backupsZfs { services.sysdeckd.backups.zfs.datasets."tank/data" = "/data"; }))
        && failed (noLvm { })
        && failed (backupsOn [ "vg0/data" ] (lib.recursiveUpdate backupsZfs { services.lvm.enable = lib.mkForce false; services.sysdeckd.backups.zfs.datasets."tank/data" = "/data"; }));
    "backups btrfs: off by default, no unit, no socket and no program of Btrfs" =
      !(backups.systemd.sockets ? sysdeck-backup-run-btrfs-snapshot)
      && !(backups.systemd.sockets ? sysdeck-backup-run-btrfs-mount)
      && !(lib.elem "sysdeck-backup-btrfs-run" (crates backups));
    "backups btrfs: on, the two classes have their sockets, started with the others, and the program is built"
      = let c = backupsOn [ "vg0/data" ] { boot.supportedFilesystems = [ "btrfs" ]; services.sysdeckd.backups.btrfs.enable = true; }; in
        !failed c
        && lib.all (s: c.systemd.sockets.${s}.wantedBy == [ "sockets.target" ])
          [ "sysdeck-backup-run-btrfs-snapshot" "sysdeck-backup-run-btrfs-mount" ]
        && lib.elem "sysdeck-backup-btrfs-run" (crates c)
        && !(c.systemd.sockets ? sysdeck-backup-run-zfs-snapshot);
    "backups btrfs: a machine with only Btrfs does not need LVM, and one with a volume or with nothing still does"
      = let noLvm = extra: backupsOn [ ] (lib.recursiveUpdate { services.lvm.enable = lib.mkForce false; boot.supportedFilesystems = [ "btrfs" ]; } extra); in
        !failed (noLvm { services.sysdeckd.backups.btrfs.enable = true; })
        && failed (noLvm { })
        && failed (backupsOn [ "vg0/data" ] { services.lvm.enable = lib.mkForce false; boot.supportedFilesystems = [ "btrfs" ]; services.sysdeckd.backups.btrfs.enable = true; });
    "backups btrfs: without Btrfs in the system it is refused"
      = failed (backupsOn [ "vg0/data" ] { boot.supportedFilesystems = lib.mkForce [ ]; services.sysdeckd.backups.btrfs.enable = true; });
    "backups btrfs: the subvolumes are written to the list of root's after the datasets, as btrfs: lines"
      = let
          fs = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
          c = backupsOn [ "vg0/data" ] (lib.recursiveUpdate backupsZfs (lib.recursiveUpdate backupsBtrfs {
            services.sysdeckd.backups.zfs = { enable = true; datasets."tank/home" = "/h"; };
            boot.supportedFilesystems = [ "zfs" "btrfs" ];
            services.sysdeckd.backups.btrfs.subvolumes = { "${fs}/@home" = "/home"; "${fs}/@/var/lib" = "/var/lib"; };
          }));
        in
        !failed c && c.environment.etc."sysdeck/backup-volumes".text
          == "vg0/data /v/vg0-data\nzfs:tank/home /h\nbtrfs:${fs}/@/var/lib /var/lib\nbtrfs:${fs}/@home /home\n";
    "backups btrfs: subvolumes that are not subvolumes, or whose path is not plain, are refused"
      = let
          fs = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
          one = s: p: backupsOn [ "vg0/data" ] (lib.recursiveUpdate backupsBtrfs { services.sysdeckd.backups.btrfs.subvolumes.${s} = p; });
          level = lib.concatStrings (lib.genList (_: "a") 11);
        in
        !failed (one "${fs}/@home" "/x")
        && !failed (one "${fs}/a_b.c@d+e-f/_x" "/x")
        && !failed (one "${fs}/${lib.concatStringsSep "/" (lib.genList (_: "a") 16)}" "/x")
        && !failed (one "${fs}/${lib.concatStrings (lib.genList (_: "a") 200)}" "/x")
        && lib.all (s: failed (one s "/x")) [
          fs                                     # no subvolume
          "${fs}/"                               # the top level
          "${fs}/../x" "${fs}/./x" "${fs}/a/../b" "${fs}//x" "${fs}/a/" "${fs}/.sysdeck-backup" "${fs}/a/.b"
          "${fs}/-x" "${fs}/+x" "${fs}/a~b" "${fs}/a=b" "${fs}/a:b" "${fs}/a b" "${fs}/a;rm" "${fs}/dé"
          "${fs}/a\nb"
          (lib.toUpper "${fs}/@home")
          "D850E6F5-459F-44DA-B3BE-9A0168FD2C10/@home"
          "d850e6f5-459f-44da-b3be-9a0168fd2c1/@home" "d850e6f5-459f-44da-b3be-9a0168fd2c100/@home"
          "d850e6f5459f44dab3be9a0168fd2c10/@home" "nope/@home" "/@home" "@home"
          "${fs}/${lib.concatStringsSep "/" (lib.genList (_: "a") 17)}"
          "${fs}/${lib.concatStrings (lib.genList (_: "a") 201)}"
        ]
        && lib.all (p: failed (one "${fs}/@home" p)) [ "x" "/a/" "/a//b" "/a/../b" "/a b" "" ];
    "backups btrfs: subvolumes without the classes of Btrfs are refused, and so is a list over 256"
      = let fs = "d850e6f5-459f-44da-b3be-9a0168fd2c10"; in
        failed (backupsOn [ "vg0/data" ] { services.sysdeckd.backups.btrfs.subvolumes."${fs}/@home" = "/x"; })
        && !failed (backupsOn (lib.genList (i: "vg0/v${toString i}") 255) (lib.recursiveUpdate backupsBtrfs { services.sysdeckd.backups.btrfs.subvolumes."${fs}/@home" = "/x"; }))
        && failed (backupsOn (lib.genList (i: "vg0/v${toString i}") 256) (lib.recursiveUpdate backupsBtrfs { services.sysdeckd.backups.btrfs.subvolumes."${fs}/@home" = "/x"; }));
    "backups btrfs: exclusions can name a subvolume, and only one that is listed"
      = let
          fs = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
          ok = backupsOn [ "vg0/data" ] (lib.recursiveUpdate backupsBtrfs { services.sysdeckd.backups = { repository = "/var/lib/r"; btrfs.subvolumes."${fs}/@home" = "/home"; excludeFor."btrfs:${fs}/@home" = [ "/cache" ]; }; });
        in
        !failed ok && ok.environment.etc."sysdeck/backup-exclude".text == "btrfs:${fs}/@home: /cache\n"
        && failed (backupsOn [ "vg0/data" ] (lib.recursiveUpdate backupsBtrfs { services.sysdeckd.backups = { repository = "/var/lib/r"; excludeFor."btrfs:${fs}/@other" = [ "/cache" ]; }; }));
    "backups zfs: without ZFS in the system it is refused" =
      failed (backupsOn [ "vg0/data" ] { services.sysdeckd.backups.zfs.enable = true; });
    "backups zfs: the datasets are written to the list of root's after the volumes, as zfs: lines"
      = let c = backupsOn [ "vg0/data" ] (lib.recursiveUpdate backupsZfs { services.sysdeckd.backups.zfs.datasets = { "tank/home" = "/home"; "tank/a/b" = "/srv/b"; }; }); in
        !failed c && c.environment.etc."sysdeck/backup-volumes".text == "vg0/data /v/vg0-data\nzfs:tank/a/b /srv/b\nzfs:tank/home /home\n";
    "backups zfs: datasets that are not datasets, or whose path is not plain, are refused"
      = lib.all (d: failed (backupsOn [ "vg0/data" ] (lib.recursiveUpdate backupsZfs { services.sysdeckd.backups.zfs.datasets.${d} = "/x"; }))) [
        "tank/../x" "-tank/x" "tank//x" "tank/" "/tank" "tank/a@snap" "tank/a#mark" "tank/a b" "tank/a;rm" "tank/dé"
        (lib.concatStringsSep "/" (lib.genList (_: "a") 33))
        (lib.concatStrings (lib.genList (_: "a") 256))
      ] && lib.all (p: failed (backupsOn [ "vg0/data" ] (lib.recursiveUpdate backupsZfs { services.sysdeckd.backups.zfs.datasets."tank/x" = p; }))) [
        "x" "/a/" "/a//b" "/a/../b" "/a b" ""
      ];
    "backups zfs: names with : . _ - are datasets, and datasets without the classes of ZFS are refused"
      = !failed (backupsOn [ "vg0/data" ] (lib.recursiveUpdate backupsZfs { services.sysdeckd.backups.zfs.datasets."tank/a:b_c.d-e" = "/x"; }))
      && failed (backupsOn [ "vg0/data" ] { services.sysdeckd.backups.zfs.datasets."tank/x" = "/x"; });
    "backups zfs: volumes and datasets are at most 256 in all"
      = !failed (backupsOn (lib.genList (i: "vg0/v${toString i}") 255) (lib.recursiveUpdate backupsZfs { services.sysdeckd.backups.zfs.datasets."tank/x" = "/x"; }))
      && failed (backupsOn (lib.genList (i: "vg0/v${toString i}") 256) (lib.recursiveUpdate backupsZfs { services.sysdeckd.backups.zfs.datasets."tank/x" = "/x"; }));
    "backups zfs: exclusions can name a dataset, and only one that is listed"
      = let ok = backupsOn [ "vg0/data" ] (lib.recursiveUpdate backupsZfs { services.sysdeckd.backups = { repository = "/var/lib/r"; zfs.datasets."tank/home" = "/home"; excludeFor."zfs:tank/home" = [ "/cache" ]; }; }); in
        !failed ok && ok.environment.etc."sysdeck/backup-exclude".text == "zfs:tank/home: /cache\n"
        && failed (backupsOn [ "vg0/data" ] (lib.recursiveUpdate backupsZfs { services.sysdeckd.backups = { repository = "/var/lib/r"; excludeFor."zfs:tank/other" = [ "/cache" ]; }; }));

    "keyring: secret service off by default" =
      !(minimal.systemd.user.services.sysdeck-keyringd.environment ? SYSDECK_KEYRING_SECRET_SERVICE);

    "one panel: only that feature" = one.programs.sysdeck.package.buildFeatures == [ "sysdeck/firewall" ]
      && one.programs.sysdeck.package.buildNoDefaultFeatures;
    "no panel: refused" = failed none;
  };
  broken = lib.attrNames (lib.filterAttrs (_: ok: !ok) checks);
in
assert lib.assertMsg (broken == [ ]) "failed: ${builtins.toJSON broken}";
pkgs.runCommand "sysdeck-options-eval" { } "touch $out"
