{ config, lib, pkgs, ... }:

# The system services that write one small file: `sysdeck-sysctld` (kernel settings) and
# `sysdeck-logindd` (the drop-in of logind). Their units, D-Bus files and policy are those of
# `packaging/`, with the folder of the programs filled in, so the hardening is the one of the
# templates. The file each writes is made by tmpfiles, as in `packaging/tmpfiles.conf`, since the
# service cannot create files in those folders.
let
  tui = config.programs.sysdeck;
  cfg = config.services.sysdeckd;
  bin = "${tui.package}/bin";

  services = {
    sysctl = {
      unit = "sysdeck-sysctld";
      bus = "org.sysdeck.Sysctl1";
      user = "sysdeck-sysctl";
      what = "the service that writes kernel settings (one file of `sysctl.d`), for the Sysctl panel";
      tmpfiles = [ "f /etc/sysctl.d/90-sysdeck.conf 0664 root sysdeck-sysctl -" ];
    };
    logind = {
      unit = "sysdeck-logindd";
      bus = "org.sysdeck.Logind1";
      user = "sysdeck-logind";
      what = "the service that writes the drop-in of logind (lid, idle, power button), for the Session panel";
      tmpfiles = [
        "d /etc/systemd/logind.conf.d 0755 root root -"
        "f /etc/systemd/logind.conf.d/90-sysdeck.conf 0664 root sysdeck-logind -"
      ];
    };
  };

  filesOf = s: pkgs.runCommand "${s.unit}-files" { } ''
    mkdir -p $out/lib/systemd/system $out/share/dbus-1/system.d $out/share/dbus-1/system-services
    sed 's|@LIBEXECDIR@|${bin}|g' ${../packaging/systemd}/${s.unit}.service.in \
      > $out/lib/systemd/system/${s.unit}.service
    sed -e 's|@BUS@|${s.bus}|g' -e 's|@USER@|${s.user}|g' ${../packaging/dbus/bus.conf.in} \
      > $out/share/dbus-1/system.d/${s.bus}.conf
    sed -e 's|@BUS@|${s.bus}|g' -e 's|@USER@|${s.user}|g' -e 's|@LIBEXECDIR@|${bin}|g' \
        -e 's|@UNIT@|${s.unit}|g' ${../packaging/dbus/bus.service.in} \
      > $out/share/dbus-1/system-services/${s.bus}.service
  '';
in
{
  options.services.sysdeckd = lib.mapAttrs (_: s: {
    enable = lib.mkEnableOption s.what;
  }) services;

  config = lib.mkMerge (lib.mapAttrsToList (name: s: lib.mkIf cfg.${name}.enable {
    users.users.${s.user} = {
      isSystemUser = true;
      group = s.user;
      description = "sysdeck service: ${s.unit}";
    };
    users.groups.${s.user} = { };
    systemd.packages = [ (filesOf s) ];
    services.dbus.packages = [ (filesOf s) ];
    systemd.tmpfiles.rules = s.tmpfiles;
  }) services);
}
