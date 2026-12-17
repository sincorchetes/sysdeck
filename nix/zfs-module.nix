{ config, lib, pkgs, ... }:

# The ZFS service of sysdeck (`docs/design/volumes.md`, "ZFS"): `sysdeck-zfsd` on the system bus
# and the six small units that run `zpool` and `zfs`, one for each class of request. The units,
# the activation file and the policy are the ones of `packaging/`, with the folder of the programs
# filled in. NixOS declares its pools and mounts, so what the tab does to them by hand can be
# undone by the next rebuild: it is for looking, and for what the user does on purpose.
let
  tui = config.programs.sysdeck;
  cfg = config.services.sysdeckd.zfs;
  bin = "${tui.package}/bin";
  user = "sysdeck-zfs";
  busName = "org.sysdeck.Zfs1";
  classes = [ "read" "dataset" "pool" "create" "destroy" "key" ];

  files = pkgs.runCommand "sysdeck-zfs-files" { } ''
    mkdir -p $out/lib/systemd/system $out/share/dbus-1/system.d $out/share/dbus-1/system-services
    sed 's|@LIBEXECDIR@|${bin}|g' ${../packaging/systemd/sysdeck-zfsd.service.in} \
      > $out/lib/systemd/system/sysdeck-zfsd.service
    for c in ${lib.concatStringsSep " " classes}; do
      cp ${../packaging/systemd}/sysdeck-zfs-run-$c.socket $out/lib/systemd/system/
      sed 's|@LIBEXECDIR@|${bin}|g' ${../packaging/systemd}/sysdeck-zfs-run-$c@.service.in \
        > $out/lib/systemd/system/sysdeck-zfs-run-$c@.service
    done
    sed -e 's|@BUS@|${busName}|g' -e 's|@USER@|${user}|g' ${../packaging/dbus/bus.conf.in} \
      > $out/share/dbus-1/system.d/${busName}.conf
    sed -e 's|@BUS@|${busName}|g' -e 's|@USER@|${user}|g' \
        -e 's|@LIBEXECDIR@|${bin}|g' -e 's|@UNIT@|sysdeck-zfsd|g' ${../packaging/dbus/bus.service.in} \
      > $out/share/dbus-1/system-services/${busName}.service
  '';
in
{
  options.services.sysdeckd.zfs.enable = lib.mkEnableOption ''
    the service that lists and changes ZFS pools, datasets and snapshots, for the ZFS tab of the
    Volumes panel. It needs ZFS in the system (`boot.supportedFilesystems = [ "zfs" ]`)
  '';

  config = lib.mkIf cfg.enable {
    users.users.${user} = {
      isSystemUser = true;
      group = user;
      description = "sysdeck service that manages ZFS pools, datasets and snapshots";
    };
    users.groups.${user} = { };

    systemd.packages = [ files ];
    services.dbus.packages = [ files ];
    # Sockets are started by their own `WantedBy`; the service is started by the bus. A unit of a
    # package is not enabled by itself on NixOS.
    systemd.sockets = lib.genAttrs (map (c: "sysdeck-zfs-run-${c}") classes) (_: {
      wantedBy = [ "sockets.target" ];
    });
  };
}
