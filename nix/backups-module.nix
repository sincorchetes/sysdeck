{ config, lib, pkgs, ... }:

# The system backups of sysdeck (`docs/design/backups.md`, "The service and the unit of the run"):
# `sysdeck-backupd` on the system bus, the sockets (the runs, the two classes that hold
# `CAP_SYS_ADMIN`, and the class that copies) and the units behind them. The units, the activation
# file and the policy are the ones of `packaging/`, with the folder of the programs, the folder of
# the tools of LVM and the folder of the repository filled in, so the hardening is written once.
# With no `repository` a run is a trial: it makes, mounts, checks and removes the snapshot, and
# copies nothing; with one, the class that copies is installed and a run goes through it.
let
  tui = config.programs.sysdeck;
  cfg = config.services.sysdeckd.backups;
  bin = "${tui.package}/bin";
  # The user of the runs and of the calendar. The service on the bus has one of its own, which is in
  # the group of this one (it asks on the socket of the runs and reads what they keep) and not in the
  # group of the sockets of the classes, which only the user of the runs is in.
  user = "sysdeck-backup";
  serviceUser = "sysdeck-backupd";
  classGroup = "sysdeck-backup-class";
  captureUser = "sysdeck-backup-capture";
  captureSocket = "/run/sysdeck-backup-capture.sock";
  copying = cfg.repository != null;
  zfsOn = cfg.zfs.enable;
  btrfsOn = cfg.btrfs.enable;
  # Whether the system has a file system in `boot.supportedFilesystems`, as a list or as a set.
  supports = name:
    let s = config.boot.supportedFilesystems; in
    if builtins.isAttrs s then (s.${name} or false) else builtins.elem name s;
  inherit (import ./service-lib.nix { inherit pkgs; }) serviceOf;

  # The same rules as `LvmName` in `sysdeck-backup-snap`: a name of LVM is letters, digits and
  # `+ _ . -`, up to 128, never starting with `-`, and never `.` or `..`.
  validName = n:
    builtins.match "[A-Za-z0-9+_.][A-Za-z0-9+_.-]*" n != null
    && lib.stringLength n <= 128 && n != "." && n != "..";
  validVolume = v: let p = lib.splitString "/" v; in lib.length p == 2 && lib.all validName p;
  # An absolute path with plain characters and no empty, `.` or `..` part: what the list of root's
  # takes as the path a volume is recorded under, and a little less (no spaces).
  validPath = p:
    builtins.match "/([A-Za-z0-9+_.-]+(/[A-Za-z0-9+_.-]+)*)?" p != null
    && !(lib.any (c: c == "." || c == "..") (lib.splitString "/" p))
    && lib.stringLength p <= 4096;
  volumeNames = lib.attrNames cfg.volumes;

  # The same rules as `ZfsName` in `sysdeck-backup-snap`: 1 to 255 characters, at most 32 levels
  # split by `/`, each level starting with a letter or a digit and made of letters, digits and
  # `_ . : -`. A snapshot (`@`) or a bookmark (`#`) is not a dataset.
  validDataset = d:
    lib.stringLength d <= 255
    && (let p = lib.splitString "/" d; in
      lib.length p <= 32 && lib.all (l: builtins.match "[A-Za-z0-9][A-Za-z0-9_.:-]*" l != null) p);
  datasetNames = lib.attrNames cfg.zfs.datasets;
  # The same rules as `FsUuid` and `SubvolumePath` in `sysdeck-backup-snap`, written `<uuid>/<path>`:
  # the UUID of the file system in lower case (8-4-4-4-12), and a path of 1 to 200 characters in at
  # most 16 levels, each beginning with a letter, a digit, `@` or `_` and made of letters, digits and
  # `_ . @ + -` (so no `.` or `..`, no hidden folder, no `~` or `=`, and never the top level).
  validSubvolume = s:
    let
      m = builtins.match "([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})/(.*)" s;
      path = lib.elemAt m 1;
      levels = lib.splitString "/" path;
    in
    m != null && path != "" && lib.stringLength path <= 200 && lib.length levels <= 16
    && lib.all (l: builtins.match "[A-Za-z0-9@_][A-Za-z0-9_.@+-]*" l != null) levels;
  subvolumeNames = lib.attrNames cfg.btrfs.subvolumes;

  # The same rules as `parse_profile` in `sysdeck-backup-guest`: the uuid of the machine as libvirt
  # writes it (lower case, never the nil one) and the pin of its disks (64 digits in lower case).
  validGuestUuid = u:
    builtins.match "[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}" u != null
    && u != "00000000-0000-0000-0000-000000000000";
  validPin = p: builtins.match "[0-9a-f]{64}" p != null;
  guestNames = lib.attrNames cfg.quiesce.domains;
  # The unit that freezes them, its socket, its user and its rule of polkit exist only with a
  # machine to freeze: nothing is exposed that nobody asked for.
  guestsOn = guestNames != [ ];
  guestUser = "sysdeck-backup-guest";
  # The rule of polkit of the unit, as `packaging/polkit-rules.js` has it, **narrowed to the machines
  # of the profile**: libvirt gives polkit the uuid of the machine as `domain_uuid`, and what is not
  # in the list (or has no uuid) is not allowed. The uuids are checked above to be 36 plain characters.
  guestRule = ''
    // The unit that freezes the libvirt guests of the system backups: to connect for writing, and to
    // freeze and thaw the machines of its profile (one action for both), and nothing else.
    polkit.addRule(function (action, subject) {
        if (subject.user != "${guestUser}") {
            return;
        }
        if (action.id == "org.libvirt.unix.manage") {
            return polkit.Result.YES;
        }
        if (action.id == "org.libvirt.api.domain.fs-freeze" &&
            ${builtins.toJSON guestNames}.indexOf(action.lookup("domain_uuid")) >= 0) {
            return polkit.Result.YES;
        }
    });
  '';
  # Everything that is backed up, as the list of root's and the exclusions write it.
  sourceNames = volumeNames ++ map (d: "zfs:${d}") datasetNames ++ map (s: "btrfs:${s}") subvolumeNames;

  # The profile of the calendar as the program reads it (`sysdeck-backup-state`): what is not given
  # is the default of the program, which is computed here only to check the three fit together.
  sched = cfg.schedule;
  interval = if sched.intervalHours == null then 24 else sched.intervalHours;
  maxAge = if sched.maxAgeHours == null then lib.max (2 * interval) 48 else sched.maxAgeHours;
  retry = if sched.retryHours == null then lib.min 6 interval else sched.retryHours;
  scheduleGiven = sched.intervalHours != null || sched.maxAgeHours != null || sched.retryHours != null;
  timers = [ "sysdeck-backup-scheduled" "sysdeck-backup-maintain" ];

  # What a copy leaves out besides the fixed list (`crates/sysdeck-backup-capture/src/exclude.rs`,
  # which reads the file strictly and stops the copy if it is wrong): the same rules are checked here
  # so that a wrong list is found when the system is built and not at the first copy.
  excludeLines =
    map (p: { scope = "*"; pattern = p; }) cfg.exclude
    ++ lib.concatLists (lib.mapAttrsToList
      (v: ps: map (p: { scope = v; pattern = p; }) ps) cfg.excludeFor);
  excludeGiven = excludeLines != [ ];
  validPattern = p:
    builtins.stringLength p >= 1 && builtins.stringLength p <= 512
    && builtins.match "[^[:cntrl:]]*" p != null           # no control character
    && builtins.match "( .*|.* )" p == null               # no space at its ends
    && !(lib.hasPrefix "!" p)                             # it would turn an exclusion into an inclusion
    && builtins.match "[*/]+" p == null;                  # `*`, `/`, `/**`...: it leaves out everything
  lineText = l: "${l.scope}: ${l.pattern}\n";
  excludeUnique = lib.length (lib.unique (map lineText excludeLines)) == lib.length excludeLines;

  # The classes look for their programs in one folder and nowhere else, not in `PATH`: exactly
  # the programs they run, as links.
  tools = pkgs.runCommand "sysdeck-backup-tools" { } ''
    mkdir -p $out/bin
    for p in lvs vgs lvcreate lvchange lvremove; do ln -s ${lib.getBin pkgs.lvm2}/bin/$p $out/bin/$p; done
    for p in blkid mount umount; do ln -s ${lib.getBin pkgs.util-linux}/bin/$p $out/bin/$p; done
    ${lib.optionalString zfsOn ''
      # The two classes of ZFS run exactly these, and `mount -t zfs` hands over to its helper.
      for p in zfs mount.zfs; do ln -s ${lib.getBin config.boot.zfs.package}/bin/$p $out/bin/$p; done
    ''}
    ${lib.optionalString btrfsOn ''
      # The two classes of Btrfs run exactly this: the tool, besides `mount` and `umount`.
      ln -s ${lib.getBin pkgs.btrfs-progs}/bin/btrfs $out/bin/btrfs
    ''}
  '';

  # The units of the run and of the classes, from their templates; the service of the bus comes
  # from `serviceOf`, as the other services do. The class that copies is there only when there is
  # a repository to copy to.
  # The two classes of ZFS are the only units with `/dev/zfs`, and they are there only if asked for.
  zfsClasses = [ "sysdeck-backup-run-zfs-snapshot" "sysdeck-backup-run-zfs-mount" ];
  # The two of Btrfs have no `/dev/btrfs-control` (measured: they do not need it), and are there only if asked for too.
  btrfsClasses = [ "sysdeck-backup-run-btrfs-snapshot" "sysdeck-backup-run-btrfs-mount" ];
  units = [ "sysdeck-backup-cycle@" "sysdeck-backup-run-snapshot@" "sysdeck-backup-run-mount@" ]
    ++ lib.optionals copying [ "sysdeck-backup-run-capture@" "sysdeck-backup-run-restore@" "sysdeck-backup-maintain" "sysdeck-backup-scheduled" ]
    ++ lib.optionals guestsOn [ "sysdeck-backup-guest-run@" ]
    ++ lib.optionals zfsOn (map (c: "${c}@") zfsClasses)
    ++ lib.optionals btrfsOn (map (c: "${c}@") btrfsClasses);
  sockets = [ "sysdeck-backup-cycle" "sysdeck-backup-run-snapshot" "sysdeck-backup-run-mount" ]
    ++ lib.optionals copying [ "sysdeck-backup-run-capture" "sysdeck-backup-run-restore" ]
    ++ lib.optionals guestsOn [ "sysdeck-backup-guest-run" ]
    ++ lib.optionals zfsOn zfsClasses
    ++ lib.optionals btrfsOn btrfsClasses;
  captureFlag = lib.optionalString copying "--capture ${captureSocket}";
  files = pkgs.runCommand "sysdeck-backups-files" { } ''
    mkdir -p $out/lib/systemd/system
    for u in ${lib.concatStringsSep " " units}; do
      sed -e 's|@LIBEXECDIR@|${bin}|g' -e 's|@TOOLDIR@|${cfg.toolsPackage}/bin|g' \
        -e 's|@REPOSITORY@|${toString cfg.repository}|g' -e 's|@CAPTURE@|${captureFlag}|g' \
        -e 's|@LIBVIRT@|libvirt-asks-polkit|g' \
        ${../packaging/systemd}/$u.service.in > $out/lib/systemd/system/$u.service
    done
    ${lib.optionalString copying "for t in ${lib.concatStringsSep " " timers}; do cp ${../packaging/systemd}/$t.timer $out/lib/systemd/system/$t.timer; done"}
    for s in ${lib.concatStringsSep " " sockets}; do
      cp ${../packaging/systemd}/$s.socket $out/lib/systemd/system/$s.socket
    done
  '';
  # The user service that follows the backups for the person of the session: the unit of
  # `packaging/user/` with the folder of the programs filled in.
  # A template has an `@` in its name, which a name in the store cannot have.
  watchProbeTemplate = builtins.path {
    path = ../packaging/user + "/sysdeck-owners-backup-watch@.service.in";
    name = "sysdeck-owners-backup-watch-template.service.in";
  };
  watchUnit = pkgs.runCommand "sysdeck-backup-watch-unit" { } ''
    mkdir -p $out/lib/systemd/user
    sed 's|@BINDIR@|${bin}|g' ${../packaging/user/sysdeck-backup-watch.service.in} \
      > $out/lib/systemd/user/sysdeck-backup-watch.service
    # The probe that tells which program calls it, as a unit of the user manager (`sysdeck-owners`).
    sed 's|@BINDIR@|${bin}|g' ${watchProbeTemplate} \
      > $out/lib/systemd/user/sysdeck-owners-backup-watch@.service
    cp ${../packaging/user/sysdeck-owners-backup-watch.socket} $out/lib/systemd/user/sysdeck-owners-backup-watch.socket
  '';
in
{
  options.services.sysdeckd.backups = {
    enable = lib.mkEnableOption ''
      the system backups: a service that starts a run on a volume, and the units that make the
      snapshot, mount it, check it and remove it. Without a `repository` a run is a trial and copies
      nothing. It needs LVM in the system (`services.lvm.enable`)
    '';

    volumes = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      example = { "vg0/data" = "/data"; "vg0/home" = "/home"; };
      description = ''
        The logical volumes that may be backed up, as `vg/lv`, each with the path it has on the
        machine, which is the path the snapshot is recorded under. They are written to
        `/etc/sysdeck/backup-volumes`, a file of root's that the class that makes snapshots and the
        class that copies read and enforce: a volume that is not in it is refused before any command
        is run, whoever asks. The file is a copy and not a link, because the classes do not follow a
        link.
      '';
    };

    repository = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "/var/lib/sysdeck-backup-repository";
      description = ''
        The folder of the repository that the backups are written to, an absolute path with plain
        characters. With it set, the class that copies is installed (its own user, one capability,
        writing only this folder) and a run goes through it. The module does not make the repository or
        hold its key. Root runs, once and at a terminal, `sysdeck-backup-custody setup --owner <uid>:<gid>`
        (the ids of the user `${captureUser}`): it makes the key, seals it to the TPM2 of the machine (or to
        the key of the host, with no TPM2) into `/etc/sysdeck/backup-repository-key.cred`, makes the
        repository with it, gives it to that user, pins its id in `/etc/sysdeck/backup-repository-pin`, and
        shows the **recovery key once**, asking for two of its groups back. Until that is confirmed the
        class and the round of maintenance do not start; the class writes to no other repository.
      '';
    };

    retention = lib.mkOption {
      type = lib.types.nullOr (lib.types.submodule {
        options = {
          last = lib.mkOption { type = lib.types.ints.between 0 1000; default = 0; description = "Keep the newest this many snapshots."; };
          daily = lib.mkOption { type = lib.types.ints.between 0 1000; default = 0; description = "Keep the newest of each of the last this many days."; };
          weekly = lib.mkOption { type = lib.types.ints.between 0 1000; default = 0; description = "Keep the newest of each of the last this many weeks."; };
          monthly = lib.mkOption { type = lib.types.ints.between 0 1000; default = 0; description = "Keep the newest of each of the last this many months."; };
          yearly = lib.mkOption { type = lib.types.ints.between 0 1000; default = 0; description = "Keep the newest of each of the last this many years."; };
          checkPercent = lib.mkOption {
            type = lib.types.ints.between 0 100;
            default = 0;
            description = "The share of the data that the check of a round reads and verifies; 0 checks the structure only.";
          };
          restoreFiles = lib.mkOption {
            type = lib.types.ints.between 0 10;
            default = 3;
            description = ''
              How many random files of the latest snapshot each round reads back whole and checks against
              what the snapshot says of them (the restore test: a backup that cannot be restored is not a
              backup). At most 64 MiB each and 256 MiB in all; 0 does not run it. A file that does not read
              back makes the round end in error, and the service of the backups says so.
            '';
          };
        };
      });
      default = null;
      example = { last = 3; daily = 7; weekly = 4; monthly = 6; checkPercent = 5; };
      description = ''
        What a round of maintenance (`systemctl start sysdeck-backup-maintain`, which is there when
        `repository` is set) keeps, written to `/etc/sysdeck/backup-retention`. Counts that are zero are
        not written; with all of them zero, and with `null` (which has no file), **nothing is ever
        forgotten**, which is the safe default. The round still settles the snapshots of copies that lost
        something, prunes what no snapshot uses and checks.
      '';
    };

    exclude = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      example = [ "*.swp" "node_modules" ];
      description = ''
        What a copy leaves out of **every** volume, besides what is always left out (`/nix/store`,
        `/var/cache`, `/tmp` and `/var/tmp` of the root of the volume, which nothing removes). A pattern
        that starts with `/` is the root of the volume (`/downloads` is the `downloads` of the root and
        not the one inside another folder); any other is matched against every name (`*.swp`). Written to
        `/etc/sysdeck/backup-exclude`, which the class that copies reads strictly: **a list that is wrong
        stops the copy**, and so does one that leaves out everything (`*`, `/`, `/**`). At most 128
        patterns in all, of 512 bytes, with no control character and no space at their ends, none that
        starts with `!`, and none twice.
      '';
    };

    excludeFor = lib.mkOption {
      type = lib.types.attrsOf (lib.types.listOf lib.types.str);
      default = { };
      example = { "vg0/home" = [ "/downloads" ]; };
      description = ''
        What a copy leaves out of one volume (`vg/lv`, which must be in `volumes`), in addition to `exclude`
        and to what is always left out. The same rules as `exclude`.
      '';
    };

    schedule = {
      enable = lib.mkOption {
        type = lib.types.bool;
        default = true;
        description = ''
          Start the backups by themselves, when `repository` is set: `sysdeck-backup-scheduled.timer`
          looks every hour for the volumes whose copy is due (on AC power only) and
          `sysdeck-backup-maintain.timer` makes a round of maintenance every week. With it off the units
          are installed and nothing starts them: a run is asked for by hand.
        '';
      };
      intervalHours = lib.mkOption {
        type = lib.types.nullOr (lib.types.ints.between 1 744);
        default = null;
        description = "How long after a good copy another is due. Default (null): 24.";
      };
      maxAgeHours = lib.mkOption {
        type = lib.types.nullOr (lib.types.ints.between 1 8760);
        default = null;
        description = "How old the last good copy may be before the volume is late: from the interval up to a year. Default (null): twice the interval, and not less than 48.";
      };
      retryHours = lib.mkOption {
        type = lib.types.nullOr (lib.types.ints.between 1 168);
        default = null;
        description = "How long after a failure the next try waits, not more than the interval. Default (null): 6, or the interval if that is shorter.";
      };
    };

    watch.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        The service of the session that follows the backups for the person who is logged in
        (`sysdeck-backup-watch`): it asks the service of the system how they stand as a whole
        (numbers, never a name), tells the bar and the panel, and tells the person, with a notice
        that `[backup_notices]` of `config.toml` turns off, when a backup fails or is late (once a day
        at most for each). It writes one small file in the state of the user and nothing else.
      '';
    };

    zfs.enable = lib.mkEnableOption ''
      the two classes of the backups that work on ZFS: one that makes, holds and destroys snapshots
      and one that mounts them read-only, each with `CAP_SYS_ADMIN` and `/dev/zfs` and no other
      unit of the backups has either. Off by default. It needs ZFS in the system
      (`boot.supportedFilesystems = [ "zfs" ]`). The datasets that are backed up are
      `zfs.datasets`
    '';

    btrfs.enable = lib.mkEnableOption ''
      the two classes of the backups that work on Btrfs: one that makes, lists and deletes
      snapshots of subvolumes (no device at all, and a network namespace with nothing in it) and one
      that mounts the top level of a file system and the snapshots read-only (the disks it opens and
      no other device), each with `CAP_SYS_ADMIN` and no other. Off by default. It needs Btrfs in the
      system (`boot.supportedFilesystems = [ "btrfs" ]`).

      The subvolumes that are backed up are `btrfs.subvolumes`
    '';

    btrfs.subvolumes = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      example = {
        "d850e6f5-459f-44da-b3be-9a0168fd2c10/@home" = "/home";
        "d850e6f5-459f-44da-b3be-9a0168fd2c10/@/var/lib" = "/var/lib";
      };
      description = ''
        The Btrfs subvolumes that may be backed up, as `<file system uuid>/<subvolume>`, each with
        the path it has on the machine, which is the path its snapshot is recorded under. The file
        system is named by its UUID (`blkid`, in lower case) and not by a device or a mount point,
        which change; the subvolume is its path from the top level of the file system (`@home`,
        `@/var/lib`), never the top level itself, and its levels begin with a letter, a digit, `@`
        or `_` and hold letters, digits and `_ . @ + -` only. They are written to
        `/etc/sysdeck/backup-volumes` as `btrfs:<uuid>/<subvolume> /path`, next to the logical
        volumes, and the class that makes snapshots refuses any subvolume that is not there,
        whoever asks. A subvolume that has others inside it, or another file system mounted inside
        it, is refused when a run begins, not here.
      '';
    };

    zfs.datasets = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      example = { "tank/home" = "/home"; "tank/srv/data" = "/srv/data"; };
      description = ''
        The ZFS datasets that may be backed up, as `pool/dataset`, each with the path it has on
        the machine, which is the path its snapshot is recorded under. They are written to
        `/etc/sysdeck/backup-volumes` as `zfs:pool/dataset /path`, next to the logical volumes, and
        the class that makes snapshots refuses any dataset that is not there, whoever asks. A
        dataset is a file system: a volume (`zvol`), a dataset with `canmount=off` and one that is
        encrypted with its key not loaded are refused when a run begins, not here.
      '';
    };

    quiesce.domains = lib.mkOption {
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          pin = lib.mkOption {
            type = lib.types.str;
            example = "9fcfb10087aa59c0444eec59996379dd1c010fbbc866343e08ed2a78e02f1f83";
            description = ''
              The pin of the disks of the machine: 64 digits in lower case, which the program that
              freezes prints for a machine (`sysdeck-backup-guest-run pin <uuid>`). It is the SHA-256
              of the sorted list of its disks (what each is, where it is and whether it is writable), so
              that editing memory, vCPUs or a network card does not change it, and a disk added, moved
              or made writable does.
            '';
          };
          onAgentFailure = lib.mkOption {
            type = lib.types.enum [ "continue" "abort" ];
            default = "continue";
            description = ''
              What to do when the machine cannot be frozen because its agent is missing or does not
              answer, or because it is no longer the machine that was pinned: `continue` makes the copy
              anyway and records the machine as crash-consistent; `abort` stops the run.
            '';
          };
          acceptPartial = lib.mkOption {
            type = lib.types.bool;
            default = false;
            description = ''
              A machine with disks on a volume that is not in the run is refused, and the run with
              it, unless this is true: then what is on the run is frozen and the record says that it
              is partial.
            '';
          };
        };
      });
      default = { };
      example = {
        "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11" = {
          pin = "9fcfb10087aa59c0444eec59996379dd1c010fbbc866343e08ed2a78e02f1f83";
          onAgentFailure = "abort";
        };
      };
      description = ''
        The virtual machines (by libvirt uuid, in lower case) whose file systems are frozen through
        their agent right before the snapshot of a volume that holds their disks, and thawed right
        after it. The list is closed: at most 64 machines, each with its pin. It is written to
        `/etc/sysdeck/backup-guests`, a file of root's that the unit that freezes reads strictly (a
        line that is not exactly four words makes the whole file an error, and nothing is frozen).
        Without an entry a machine is backed up as it is: crash-consistent, like a power cut.
      '';
    };

    toolsPackage = lib.mkOption {
      type = lib.types.package;
      default = tools;
      defaultText = lib.literalExpression "a folder of links to lvs, vgs, lvcreate, lvchange, lvremove, blkid, mount and umount";
      description = ''
        A package whose `bin` has exactly the programs the two classes run: `lvs`, `vgs`,
        `lvcreate`, `lvchange`, `lvremove`, `blkid`, `mount` and `umount`.
      '';
    };
  };

  config = lib.mkIf cfg.enable (lib.mkMerge [
    (serviceOf {
      unit = "sysdeck-backupd";
      bus = "org.sysdeck.Backups1";
      inherit bin;
      user = serviceUser;
      description = "sysdeck service that starts the system backups";
    })
    {
      users.users.${serviceUser}.extraGroups = [ user ];
      users.users.${user} = {
        isSystemUser = true;
        group = user;
        extraGroups = [ classGroup ];
        description = "sysdeck runs of the system backups, and their calendar";
      };
      users.groups.${user} = { };
      users.groups.${classGroup} = { };

      assertions = [
        {
          assertion = !guestsOn || config.programs.sysdeck.machines.systemConnection.enable;
          message = "services.sysdeckd.backups.quiesce.domains needs programs.sysdeck.machines.systemConnection.enable (and so programs.sysdeck.machines.enable): the unit that freezes the guests talks to libvirtd, which must judge each call by polkit (access_drivers = [ \"polkit\" ]) on a socket that polkit alone guards. It is not turned on from here: opening libvirtd to polkit is a decision of its own, and the group libvirtd is not a way round it.";
        }
        {
          # The unit that freezes is told that libvirt asks polkit, since the file libvirtd is
          # started with is in the store and not where the unit could read it. So it is checked
          # here, on the text that file is made of.
          assertion = !guestsOn || lib.hasInfix "access_drivers = [ \"polkit\" ]" config.virtualisation.libvirtd.extraConfig;
          message = "services.sysdeckd.backups.quiesce.domains: virtualisation.libvirtd.extraConfig must have the line access_drivers = [ \"polkit\" ] (programs.sysdeck.machines.systemConnection.enable writes it). Without it the unit that freezes the guests could do anything to any machine.";
        }
        {
          assertion = lib.all validVolume volumeNames;
          message = "services.sysdeckd.backups.volumes: each volume is written vg/lv, with names of LVM (letters, digits and + _ . -, not starting with -). Wrong: ${toString (lib.filter (v: !validVolume v) volumeNames)}";
        }
        {
          assertion = lib.all validPath (lib.attrValues cfg.volumes);
          message = "services.sysdeckd.backups.volumes: each path is absolute, with letters, digits and + _ . - only, and no empty, . or .. part. Wrong: ${toString (lib.filter (v: !validPath cfg.volumes.${v}) volumeNames)}";
        }
        {
          assertion = lib.length sourceNames <= 256;
          message = "services.sysdeckd.backups: at most 256 volumes, datasets and subvolumes in all";
        }
        {
          assertion = lib.all validGuestUuid guestNames && lib.length guestNames <= 64;
          message = "services.sysdeckd.backups.quiesce.domains: each machine is written with its libvirt uuid, 8-4-4-4-12 digits in lower case and not the nil one, and there are at most 64. Wrong: ${builtins.toJSON (lib.filter (u: !validGuestUuid u) guestNames)}";
        }
        {
          assertion = lib.all (u: validPin cfg.quiesce.domains.${u}.pin) guestNames;
          message = "services.sysdeckd.backups.quiesce.domains: each pin is 64 digits in lower case. Wrong for: ${builtins.toJSON (lib.filter (u: !validPin cfg.quiesce.domains.${u}.pin) guestNames)}";
        }
        {
          assertion = lib.all validDataset datasetNames;
          message = "services.sysdeckd.backups.zfs.datasets: each dataset is written pool/dataset, with levels that begin with a letter or digit and hold letters, digits and _ . : - only, at most 32 levels and 255 characters. Wrong: ${toString (lib.filter (d: !validDataset d) datasetNames)}";
        }
        {
          assertion = lib.all validPath (lib.attrValues cfg.zfs.datasets);
          message = "services.sysdeckd.backups.zfs.datasets: each path is absolute, with letters, digits and + _ . - only, and no empty, . or .. part. Wrong: ${toString (lib.filter (d: !validPath cfg.zfs.datasets.${d}) datasetNames)}";
        }
        {
          assertion = datasetNames == [ ] || zfsOn;
          message = "services.sysdeckd.backups.zfs.datasets needs services.sysdeckd.backups.zfs.enable: the classes that work on ZFS are not installed without it";
        }
        {
          assertion = lib.all validSubvolume subvolumeNames;
          message = "services.sysdeckd.backups.btrfs.subvolumes: each subvolume is written <file system uuid>/<subvolume>: the UUID in lower case (8-4-4-4-12), then a path of 1 to 200 characters in at most 16 levels that begin with a letter, a digit, @ or _ and hold letters, digits and _ . @ + - only (never the top level). Wrong: ${builtins.toJSON (lib.filter (s: !validSubvolume s) subvolumeNames)}";
        }
        {
          assertion = lib.all validPath (lib.attrValues cfg.btrfs.subvolumes);
          message = "services.sysdeckd.backups.btrfs.subvolumes: each path is absolute, with letters, digits and + _ . - only, and no empty, . or .. part. Wrong: ${builtins.toJSON (lib.filter (s: !validPath cfg.btrfs.subvolumes.${s}) subvolumeNames)}";
        }
        {
          assertion = subvolumeNames == [ ] || btrfsOn;
          message = "services.sysdeckd.backups.btrfs.subvolumes needs services.sysdeckd.backups.btrfs.enable: the classes that work on Btrfs are not installed without it";
        }
        {
          assertion = !copying || validPath cfg.repository;
          message = "services.sysdeckd.backups.repository: an absolute path with letters, digits and + _ . - only, and no empty, . or .. part";
        }
        {
          assertion = !copying || !(lib.hasPrefix "/run/sysdeck-backup" cfg.repository || cfg.repository == "/" || lib.hasPrefix "/etc" cfg.repository);
          message = "services.sysdeckd.backups.repository: not under /etc or /run/sysdeck-backup, which are the files of root's and the place of the runs";
        }
        {
          assertion = cfg.retention == null || copying;
          message = "services.sysdeckd.backups.retention needs services.sysdeckd.backups.repository: there is nothing to maintain without one";
        }
        {
          assertion = !excludeGiven || copying;
          message = "services.sysdeckd.backups.exclude needs services.sysdeckd.backups.repository: there is nothing to copy without one";
        }
        {
          assertion = lib.all (v: lib.elem v sourceNames) (lib.attrNames cfg.excludeFor);
          message = "services.sysdeckd.backups.excludeFor: each name is a volume of services.sysdeckd.backups.volumes, `zfs:pool/dataset` of services.sysdeckd.backups.zfs.datasets or `btrfs:<uuid>/<subvolume>` of services.sysdeckd.backups.btrfs.subvolumes. Wrong: ${toString (lib.filter (v: !(lib.elem v sourceNames)) (lib.attrNames cfg.excludeFor))}";
        }
        {
          assertion = lib.all (l: validPattern l.pattern) excludeLines;
          message = "services.sysdeckd.backups.exclude: a pattern is 1 to 512 bytes with no control character and no space at its ends, does not start with !, and is not made only of * and / (it would leave out everything). Wrong: ${builtins.toJSON (map (l: l.pattern) (lib.filter (l: !validPattern l.pattern) excludeLines))}";
        }
        {
          assertion = excludeUnique && lib.length excludeLines <= 128;
          message = "services.sysdeckd.backups.exclude: at most 128 patterns in all, and none twice for the same volumes";
        }
        {
          assertion = !scheduleGiven || copying;
          message = "services.sysdeckd.backups.schedule needs services.sysdeckd.backups.repository: there is nothing to schedule without one";
        }
        {
          assertion = interval <= maxAge && retry <= interval;
          message = "services.sysdeckd.backups.schedule: the age is not less than the interval (${toString interval} hours) and the retry is not more than it (given: age ${toString maxAge}, retry ${toString retry})";
        }
        {
          assertion = !zfsOn || config.boot.zfs.enabled;
          message = "services.sysdeckd.backups.zfs.enable needs ZFS in the system: add \"zfs\" to boot.supportedFilesystems";
        }
        {
          assertion = !btrfsOn || supports "btrfs";
          message = "services.sysdeckd.backups.btrfs.enable needs Btrfs in the system: add \"btrfs\" to boot.supportedFilesystems";
        }
        {
          assertion = config.services.lvm.enable || (volumeNames == [ ] && (zfsOn || btrfsOn));
          message = "services.sysdeckd.backups needs LVM in the system for its volumes: set services.lvm.enable = true (a machine with only ZFS datasets or Btrfs subvolumes and no volumes does not need it)";
        }
      ];
      warnings = lib.optional (sourceNames == [ ])
        "services.sysdeckd.backups is on and services.sysdeckd.backups.volumes, services.sysdeckd.backups.zfs.datasets and services.sysdeckd.backups.btrfs.subvolumes are empty: no run can be started";

      systemd.packages = [ files ] ++ lib.optional cfg.watch.enable watchUnit;
      # A unit of a package is not enabled by itself on NixOS; the service is started by the bus
      # and the runs by their socket.
      systemd.sockets = lib.genAttrs sockets (_: { wantedBy = [ "sockets.target" ]; });
      # `sysdeck-backup-watch`: how the backups stand, for the programs of sysdeck and for the notices
      # of the user. Any graphical session starts it, since it needs no compositor of sysdeck.
      systemd.user.services.sysdeck-backup-watch.wantedBy =
        lib.mkIf cfg.watch.enable [ "graphical-session.target" ];
      # A unit of a package is not enabled by itself on NixOS.
      systemd.user.sockets.sysdeck-owners-backup-watch.wantedBy =
        lib.mkIf cfg.watch.enable [ "sockets.target" ];

      # What `packaging/tmpfiles.conf` has for the backups: the journals and the locks are a folder of
      # the user of the runs, which its group reads (the service on the bus is in it), and where the
      # snapshots are mounted is root's alone, not under it. The records that a version before this
      # one left were for their owner alone. The last three are the folders of LVM that the class that
      # makes snapshots may write.
      systemd.tmpfiles.rules = [
        "d /run/sysdeck-backup 0750 ${user} ${user} -"
        "d /run/sysdeck-backup-mnt 0700 root root -"
        "z /var/lib/sysdeck-backup/* 0640 - - -"
        "d /run/lock/lvm 0700 root root -"
        "d /etc/lvm/archive 0700 root root -"
        "d /etc/lvm/backup 0700 root root -"
      ] ++ lib.optional guestsOn "d /run/sysdeck-backup-guest 0700 ${guestUser} ${guestUser} -";

      environment.etc."sysdeck/backup-volumes" = {
        text = lib.concatMapStrings (v: "${v} ${cfg.volumes.${v}}\n") volumeNames
          + lib.concatMapStrings (d: "zfs:${d} ${cfg.zfs.datasets.${d}}\n") datasetNames
          + lib.concatMapStrings (s: "btrfs:${s} ${cfg.btrfs.subvolumes.${s}}\n") subvolumeNames;
        # A mode other than `symlink` makes NixOS copy the file: the class opens it without
        # following a link.
        mode = "0644";
        user = "root";
        group = "root";
      };

      # What the unit that freezes guests reads, as `parse_profile` of `sysdeck-backup-guest` takes it:
      # `<uuid> <pin> <continue|abort> <refuse|accept>`, one line for each machine.
      environment.etc."sysdeck/backup-guests" = {
        text = lib.concatMapStrings (u:
          let d = cfg.quiesce.domains.${u}; in
          "${u} ${d.pin} ${d.onAgentFailure} ${if d.acceptPartial then "accept" else "refuse"}\n") guestNames;
        mode = "0644";
        user = "root";
        group = "root";
      };
    }
    (lib.mkIf guestsOn {
      # The user of the unit that freezes the guests: its own, with no group of libvirt (the group
      # `libvirtd` gives control of libvirt without polkit; polkit alone judges this user, and the
      # rule says what it may ask and for which machines).
      users.users.${guestUser} = {
        isSystemUser = true;
        group = guestUser;
        description = "sysdeck unit that freezes the libvirt guests around a snapshot of the system backups";
      };
      users.groups.${guestUser} = { };
      security.polkit.extraConfig = guestRule;
    })
    (lib.mkIf copying {
      # The user of the class that copies: its own, so that nothing else reads its memory.
      users.users.${captureUser} = {
        isSystemUser = true;
        group = captureUser;
        description = "sysdeck class that copies a snapshot of the system backups to the repository";
      };
      users.groups.${captureUser} = { };

      environment.etc."sysdeck/backup-repository" = {
        text = "${cfg.repository}\n";
        mode = "0644";
        user = "root";
        group = "root";
      };
    })
    (lib.mkIf (copying && cfg.retention != null) {
      # What `sysdeck-backup-maintain` reads: only what is not zero, a line each.
      environment.etc."sysdeck/backup-retention" = {
        text = lib.concatStrings (
          lib.concatMap
            (k: lib.optional (cfg.retention.${k} > 0) "${k}=${toString cfg.retention.${k}}\n")
            [ "last" "daily" "weekly" "monthly" "yearly" ]
          ++ lib.optional (cfg.retention.checkPercent > 0) "check_percent=${toString cfg.retention.checkPercent}\n"
          ++ lib.optional (cfg.retention.restoreFiles > 0) "restore_files=${toString cfg.retention.restoreFiles}\n"
        );
        mode = "0644";
        user = "root";
        group = "root";
      };
    })
    (lib.mkIf (copying && excludeGiven) {
      # What `sysdeck-backup-capture` reads, a line each: `*` is every volume.
      environment.etc."sysdeck/backup-exclude" = {
        text = lib.concatMapStrings lineText excludeLines;
        mode = "0644";
        user = "root";
        group = "root";
      };
    })
    (lib.mkIf (copying && cfg.schedule.enable) {
      # A unit of a package is not enabled by itself: the timers are, and they start the services.
      systemd.timers = lib.genAttrs timers (_: { wantedBy = [ "timers.target" ]; });
    })
    (lib.mkIf (copying && scheduleGiven) {
      # What `sysdeck-backup-schedule` reads: only what was given, a line each; the program
      # refuses a file that does not fit together, and then schedules nothing.
      environment.etc."sysdeck/backup-schedule" = {
        text = lib.concatStrings (
          lib.optional (sched.intervalHours != null) "interval_hours=${toString sched.intervalHours}\n"
          ++ lib.optional (sched.maxAgeHours != null) "max_age_hours=${toString sched.maxAgeHours}\n"
          ++ lib.optional (sched.retryHours != null) "retry_hours=${toString sched.retryHours}\n"
        );
        mode = "0644";
        user = "root";
        group = "root";
      };
    })
  ]);
}
