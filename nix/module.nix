{ config, lib, pkgs, ... }:

let
  cfg = config.services.sysdeckd;
  busName = "org.sysdeck.Daemon1";
  user = "sysdeckd";

  # D-Bus policy and activation file, installed under the paths that
  # `services.dbus.packages` reads (share/dbus-1/{system.d,system-services}).
  dbusFiles = pkgs.symlinkJoin {
    name = "sysdeckd-dbus";
    paths = [
      (pkgs.writeTextDir "share/dbus-1/system.d/${busName}.conf" ''
        <!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
         "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
        <busconfig>
          <policy user="root">
            <allow own="${busName}"/>
          </policy>
          <policy user="${user}">
            <allow own="${busName}"/>
          </policy>
          <policy context="default">
            <allow send_destination="${busName}"/>
          </policy>
        </busconfig>
      '')
      (pkgs.writeTextDir "share/dbus-1/system-services/${busName}.service" ''
        [D-BUS Service]
        Name=${busName}
        Exec=${lib.getExe cfg.package}
        User=${user}
        SystemdService=sysdeckd.service
      '')
    ];
  };
in
{
  options.services.sysdeckd = {
    enable = lib.mkEnableOption "the sysdeck system service (sysdeckd)";

    package = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./package.nix { };
      defaultText = lib.literalExpression "pkgs.callPackage ./package.nix { }";
      description = "The sysdeckd package to run.";
    };
  };

  config = lib.mkIf cfg.enable {
    users.users.${user} = {
      isSystemUser = true;
      group = user;
      description = "sysdeck system service";
    };
    users.groups.${user} = { };

    services.dbus.packages = [ dbusFiles ];

    # Started on demand by D-Bus activation (SystemdService= above), so there is
    # no wantedBy: a bus-activated unit must not carry an [Install] section.
    systemd.services.sysdeckd = {
      description = "sysdeck system service";
      serviceConfig = {
        Type = "dbus";
        BusName = busName;
        ExecStart = lib.getExe cfg.package;
        Restart = "on-failure";
        User = user;

        # Least privilege. No capabilities yet: CAP_NET_ADMIN is added together
        # with the nftables netlink reader, which is the first thing that needs it.
        CapabilityBoundingSet = "";
        AmbientCapabilities = "";
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        RestrictAddressFamilies = [ "AF_UNIX" ];
        RestrictNamespaces = true;
        RestrictRealtime = true;
        LockPersonality = true;
        MemoryDenyWriteExecute = true;
        SystemCallArchitectures = "native";
      };
    };
  };
}
