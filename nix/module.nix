{ config, lib, pkgs, ... }:

let
  cfg = config.services.sysdeckd;
  signals = cfg.signals;
  tui = config.programs.sysdeck;
  # One package holds every program, so the services and the dashboard are built once.
  defaultPackage = pkgs.callPackage ./package.nix { };

  daemon = lib.getExe' cfg.package "sysdeckd";
  busName = "org.sysdeck.Daemon1";
  user = "sysdeckd";

  # The service that signals the processes of other users. It is a service of its own,
  # with a user of its own, so that CAP_KILL is held by nothing else.
  signalsDaemon = lib.getExe' cfg.package "sysdeck-signalsd";
  signalsBusName = "org.sysdeck.Signals1";
  signalsUser = "sysdeck-signals";

  # The service that changes the niceness of the processes of other users, or lowers it.
  # Also a service of its own, so that CAP_SYS_NICE is held by nothing else.
  priority = cfg.priority;
  priorityDaemon = lib.getExe' cfg.package "sysdeck-priorityd";
  priorityBusName = "org.sysdeck.Priority1";
  priorityUser = "sysdeck-priority";

  # The polkit actions the services ask about (`org.sysdeck.*`), installed where polkit
  # looks for them (share/polkit-1/actions of the system profile).
  polkitActions = pkgs.writeTextDir "share/polkit-1/actions/org.sysdeck.policy"
    (builtins.readFile ../data/polkit/org.sysdeck.policy);

  # D-Bus policy and activation file of one service, installed under the paths that
  # `services.dbus.packages` reads (share/dbus-1/{system.d,system-services}).
  dbusFilesOf = { name, bus, serviceUser, exec, unit }: pkgs.symlinkJoin {
    name = "${name}-dbus";
    paths = [
      (pkgs.writeTextDir "share/dbus-1/system.d/${bus}.conf" ''
        <!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
         "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
        <busconfig>
          <policy user="root">
            <allow own="${bus}"/>
          </policy>
          <policy user="${serviceUser}">
            <allow own="${bus}"/>
          </policy>
          <!-- Any local user may call the service. Who may do what is polkit's to decide:
               every method asks it first. -->
          <policy context="default">
            <allow send_destination="${bus}"/>
          </policy>
        </busconfig>
      '')
      (pkgs.writeTextDir "share/dbus-1/system-services/${bus}.service" ''
        [D-BUS Service]
        Name=${bus}
        Exec=${exec}
        User=${serviceUser}
        SystemdService=${unit}.service
      '')
    ];
  };

  # What every service of sysdeck gets: no new privileges, a read-only system, no devices.
  # The capabilities and the address families are each service's own.
  sandbox = {
    NoNewPrivileges = true;
    ProtectSystem = "strict";
    ProtectHome = true;
    PrivateTmp = true;
    PrivateDevices = true;
    ProtectKernelTunables = true;
    ProtectKernelModules = true;
    ProtectControlGroups = true;
    RestrictNamespaces = true;
    RestrictRealtime = true;
    LockPersonality = true;
    MemoryDenyWriteExecute = true;
    SystemCallArchitectures = "native";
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

    signals.enable = lib.mkEnableOption ''
      the sysdeck service that sends signals to the processes of other users
      (sysdeck-signalsd). It is a service of its own, with only CAP_KILL, and each
      signal asks an administrator for the password
    '';

    priority.enable = lib.mkEnableOption ''
      the sysdeck service that changes the niceness of processes of other users, or
      lowers it, which raises the priority (sysdeck-priorityd). It is a service of its
      own, with only CAP_SYS_NICE, and each change asks an administrator for the
      password
    '';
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

    (lib.mkIf (cfg.enable || signals.enable || priority.enable) {
      security.polkit.enable = true;
      environment.systemPackages = [ polkitActions ];
    })

    (lib.mkIf cfg.enable {
      users.users.${user} = {
        isSystemUser = true;
        group = user;
        description = "sysdeck system service";
      };
      users.groups.${user} = { };

      services.dbus.packages = [
        (dbusFilesOf {
          name = "sysdeckd";
          bus = busName;
          serviceUser = user;
          exec = daemon;
          unit = "sysdeckd";
        })
      ];

      # Started on demand by D-Bus activation (SystemdService= above), so there is
      # no wantedBy: a bus-activated unit must not carry an [Install] section.
      systemd.services.sysdeckd = {
        description = "sysdeck system service";
        serviceConfig = sandbox // {
          Type = "dbus";
          BusName = busName;
          ExecStart = daemon;
          Restart = "on-failure";
          User = user;

          # Least privilege. CAP_NET_ADMIN is the only capability: the kernel serves
          # nftables dumps (read-only here) just to processes that hold it.
          CapabilityBoundingSet = [ "CAP_NET_ADMIN" ];
          AmbientCapabilities = [ "CAP_NET_ADMIN" ];
          RestrictAddressFamilies = [ "AF_UNIX" "AF_NETLINK" ];
        };
      };
    })

    (lib.mkIf signals.enable {
      users.users.${signalsUser} = {
        isSystemUser = true;
        group = signalsUser;
        description = "sysdeck service that signals processes";
      };
      users.groups.${signalsUser} = { };

      services.dbus.packages = [
        (dbusFilesOf {
          name = "sysdeck-signalsd";
          bus = signalsBusName;
          serviceUser = signalsUser;
          exec = signalsDaemon;
          unit = "sysdeck-signalsd";
        })
      ];

      systemd.services.sysdeck-signalsd = {
        description = "sysdeck service that signals processes";
        serviceConfig = sandbox // {
          Type = "dbus";
          BusName = signalsBusName;
          ExecStart = signalsDaemon;
          Restart = "on-failure";
          User = signalsUser;

          # CAP_KILL is the only capability, and this is the only service that has it:
          # it lets the service signal processes of other users. It needs no network.
          CapabilityBoundingSet = [ "CAP_KILL" ];
          AmbientCapabilities = [ "CAP_KILL" ];
          RestrictAddressFamilies = [ "AF_UNIX" ];
        };
      };
    })

    (lib.mkIf priority.enable {
      users.users.${priorityUser} = {
        isSystemUser = true;
        group = priorityUser;
        description = "sysdeck service that changes process priorities";
      };
      users.groups.${priorityUser} = { };

      services.dbus.packages = [
        (dbusFilesOf {
          name = "sysdeck-priorityd";
          bus = priorityBusName;
          serviceUser = priorityUser;
          exec = priorityDaemon;
          unit = "sysdeck-priorityd";
        })
      ];

      systemd.services.sysdeck-priorityd = {
        description = "sysdeck service that changes process priorities";
        serviceConfig = sandbox // {
          Type = "dbus";
          BusName = priorityBusName;
          ExecStart = priorityDaemon;
          Restart = "on-failure";
          User = priorityUser;

          # CAP_SYS_NICE is the only capability, and this is the only service that has
          # it: it lets the service set the niceness of any process. It needs no network.
          # The sandbox's RestrictRealtime stays on: the service only calls setpriority.
          CapabilityBoundingSet = [ "CAP_SYS_NICE" ];
          AmbientCapabilities = [ "CAP_SYS_NICE" ];
          RestrictAddressFamilies = [ "AF_UNIX" ];
        };
      };
    })
  ];
}
