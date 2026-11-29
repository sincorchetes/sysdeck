{ config, lib, pkgs, ... }:

let
  cfg = config.services.sysdeckd;
  tui = config.programs.sysdeck;
  # One package holds both programs, so the service and the dashboard are built once.
  defaultPackage = pkgs.callPackage ./package.nix { };
  daemon = lib.getExe' cfg.package "sysdeckd";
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
          <!-- Until the polkit authorization check lands, only administrators may call
               the service: it holds CAP_NET_ADMIN and returns the firewall rules. -->
          <policy group="wheel">
            <allow send_destination="${busName}"/>
          </policy>
        </busconfig>
      '')
      (pkgs.writeTextDir "share/dbus-1/system-services/${busName}.service" ''
        [D-BUS Service]
        Name=${busName}
        Exec=${daemon}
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
      default = defaultPackage;
      defaultText = lib.literalExpression "pkgs.callPackage ./package.nix { }";
      description = "The sysdeck package whose `sysdeckd` program the service runs.";
    };
  };

  options.programs.sysdeck = {
    enable = lib.mkEnableOption "the sysdeck terminal dashboard (the `sysdeck` command)";

    package = lib.mkOption {
      type = lib.types.package;
      default = defaultPackage;
      defaultText = lib.literalExpression "pkgs.callPackage ./package.nix { }";
      description = "The sysdeck package that provides the `sysdeck` command.";
    };
  };

  config = lib.mkMerge [
    (lib.mkIf tui.enable {
      environment.systemPackages = [ tui.package ];
    })

    (lib.mkIf cfg.enable {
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
        ExecStart = daemon;
        Restart = "on-failure";
        User = user;

        # Least privilege. CAP_NET_ADMIN is the only capability: the kernel serves
        # nftables dumps (read-only here) just to processes that hold it.
        CapabilityBoundingSet = [ "CAP_NET_ADMIN" ];
        AmbientCapabilities = [ "CAP_NET_ADMIN" ];
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        RestrictAddressFamilies = [ "AF_UNIX" "AF_NETLINK" ];
        RestrictNamespaces = true;
        RestrictRealtime = true;
        LockPersonality = true;
        MemoryDenyWriteExecute = true;
        SystemCallArchitectures = "native";
      };
    };
    })
  ];
}
