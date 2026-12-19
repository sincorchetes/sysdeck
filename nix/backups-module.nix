{ config, lib, pkgs, ... }:

# The system backups of sysdeck (`docs/design/backups.md`, "The service and the unit of the run"):
# `sysdeck-backupd` on the system bus, the three sockets (the runs, and the two classes that hold
# `CAP_SYS_ADMIN`) and the units behind them. The units, the activation file and the policy are the
# ones of `packaging/`, with the folder of the programs and the folder of the tools of LVM filled in,
# so the hardening is written once. Until the class that reads a snapshot exists, a run is a trial:
# it makes, mounts, checks and removes the snapshot, and copies nothing.
let
  tui = config.programs.sysdeck;
  cfg = config.services.sysdeckd.backups;
  bin = "${tui.package}/bin";
  user = "sysdeck-backup";
  inherit (import ./service-lib.nix { inherit pkgs; }) serviceOf;

  # The same rules as `LvmName` in `sysdeck-backup-snap`: a name of LVM is letters, digits and
  # `+ _ . -`, up to 128, never starting with `-`, and never `.` or `..`.
  validName = n:
    builtins.match "[A-Za-z0-9+_.][A-Za-z0-9+_.-]*" n != null
    && lib.stringLength n <= 128 && n != "." && n != "..";
  validVolume = v: let p = lib.splitString "/" v; in lib.length p == 2 && lib.all validName p;

  # The classes look for their programs in one folder and nowhere else, not in `PATH`: exactly
  # the programs they run, as links.
  tools = pkgs.runCommand "sysdeck-backup-tools" { } ''
    mkdir -p $out/bin
    for p in lvs vgs lvcreate lvchange lvremove; do ln -s ${lib.getBin pkgs.lvm2}/bin/$p $out/bin/$p; done
    for p in blkid mount umount; do ln -s ${lib.getBin pkgs.util-linux}/bin/$p $out/bin/$p; done
  '';

  # The units of the run and of the two classes, from their templates; the service of the bus
  # comes from `serviceOf`, as the other services do.
  units = [ "sysdeck-backup-cycle@" "sysdeck-backup-run-snapshot@" "sysdeck-backup-run-mount@" ];
  sockets = [ "sysdeck-backup-cycle" "sysdeck-backup-run-snapshot" "sysdeck-backup-run-mount" ];
  files = pkgs.runCommand "sysdeck-backups-files" { } ''
    mkdir -p $out/lib/systemd/system
    for u in ${lib.concatStringsSep " " units}; do
      sed -e 's|@LIBEXECDIR@|${bin}|g' -e 's|@TOOLDIR@|${cfg.toolsPackage}/bin|g' \
        ${../packaging/systemd}/$u.service.in > $out/lib/systemd/system/$u.service
    done
    for s in ${lib.concatStringsSep " " sockets}; do
      cp ${../packaging/systemd}/$s.socket $out/lib/systemd/system/$s.socket
    done
  '';
in
{
  options.services.sysdeckd.backups = {
    enable = lib.mkEnableOption ''
      the system backups: a service that starts a run on a volume, and the units that make the
      snapshot, mount it, check it and remove it. Until the class that reads a snapshot exists, a run
      is a trial and copies nothing. It needs LVM in the system (`services.lvm.enable`)
    '';

    volumes = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      example = [ "vg0/data" "vg0/home" ];
      description = ''
        The logical volumes that may be backed up, as `vg/lv`. They are written to
        `/etc/sysdeck/backup-volumes`, a file of root's that the class that makes snapshots reads and
        enforces: a volume that is not in it is refused before any command is run, whoever asks.
        The file is a copy and not a link, because the class does not follow a link.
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
      inherit user bin;
      description = "sysdeck service that starts the system backups, and their runs";
    })
    {
      assertions = [
        {
          assertion = lib.all validVolume cfg.volumes;
          message = "services.sysdeckd.backups.volumes: each volume is written vg/lv, with names of LVM (letters, digits and + _ . -, not starting with -). Wrong: ${toString (lib.filter (v: !validVolume v) cfg.volumes)}";
        }
        {
          assertion = lib.length cfg.volumes == lib.length (lib.unique cfg.volumes);
          message = "services.sysdeckd.backups.volumes: a volume is listed once";
        }
        {
          assertion = lib.length cfg.volumes <= 256;
          message = "services.sysdeckd.backups.volumes: at most 256 volumes";
        }
        {
          assertion = config.services.lvm.enable;
          message = "services.sysdeckd.backups needs LVM in the system: set services.lvm.enable = true";
        }
      ];
      warnings = lib.optional (cfg.volumes == [ ])
        "services.sysdeckd.backups is on and services.sysdeckd.backups.volumes is empty: no run can be started";

      systemd.packages = [ files ];
      # A unit of a package is not enabled by itself on NixOS; the service is started by the bus
      # and the runs by their socket.
      systemd.sockets = lib.genAttrs sockets (_: { wantedBy = [ "sockets.target" ]; });

      # What `packaging/tmpfiles.conf` has for the backups: the journals and the locks are a folder of
      # the user of the backups, and where the snapshots are mounted is root's alone, not under it.
      systemd.tmpfiles.rules = [
        "d /run/sysdeck-backup 0700 ${user} ${user} -"
        "d /run/sysdeck-backup-mnt 0700 root root -"
      ];

      environment.etc."sysdeck/backup-volumes" = {
        text = lib.concatMapStrings (v: "${v}\n") cfg.volumes;
        # A mode other than `symlink` makes NixOS copy the file: the class opens it without
        # following a link.
        mode = "0644";
        user = "root";
        group = "root";
      };
    }
  ]);
}
