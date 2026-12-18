{ config, lib, pkgs, ... }:

let
  cfg = config.services.sysdeckd;
  signals = cfg.signals;
  tui = config.programs.sysdeck;
  # One package holds the programs of the options that are on, so they are built once and nothing
  # else is compiled (`components.nix`).
  components = import ./components.nix { inherit config lib; };
  defaultPackage = pkgs.callPackage ./package.nix { inherit (components) crates panels; };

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

  power = cfg.power;
  fans = cfg.fans;
  gpu = cfg.gpu;


  # The polkit actions the services ask about (`org.sysdeck.*`), installed where polkit
  # looks for them (share/polkit-1/actions of the system profile).
  polkitActions = pkgs.writeTextDir "share/polkit-1/actions/org.sysdeck.policy"
    (builtins.readFile ../data/polkit/org.sysdeck.policy);

  inherit (import ./service-lib.nix { inherit pkgs; }) dbusFilesOf sandbox;
in
{
  imports = [
    ./keyring-module.nix
    ./hardware-module.nix
    ./modules-module.nix
    ./settings
    ./small-services-module.nix
    ./clipboard-module.nix
    ./printing-module.nix
    ./machines-module.nix
    ./zfs-module.nix
    ./login-module.nix
    ./wm-module.nix
    (lib.mkRemovedOptionModule [ "programs" "sysdeck" "desktop" "enable" ] ''
      The niri session was removed on 2026-12-12. Use programs.sysdeck.wm.session.enable, the
      session of sysdeck-wm, our own window manager.
    '')
  ];

  options.services.sysdeckd = {
    enable = lib.mkEnableOption "the sysdeck system service (sysdeckd)";

    package = lib.mkOption {
      type = lib.types.package;
      default = defaultPackage;
      defaultText = lib.literalExpression "pkgs.callPackage ./package.nix { inherit (components) crates panels; }";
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

    power.enable = lib.mkEnableOption ''
      the sysdeck service that applies a power profile to the CPU and the platform
      (sysdeck-powerd). It has no capability: a udev rule lets its own user write the few
      files a profile sets, and each change asks an administrator for the password
    '';

    fans.enable = lib.mkEnableOption ''
      the sysdeck service that holds a fan at a speed, for a while at a time
      (sysdeck-fand). It has no capability: a udev rule lets its own user write the pwm files
      of the fans, a hold ends by itself after 90 seconds, nothing is held while the machine
      is hot, and each hold asks an administrator for the password
    '';

    gpu.enable = lib.mkEnableOption ''
      the sysdeck service that limits the power a graphics card may draw (sysdeck-gpud). It
      has no capability: a udev rule lets its own user write the power1_cap file of the cards,
      a limit stays inside what the chip itself says, and each limit asks an administrator for
      the password
    '';
  };

  options.programs.sysdeck = {
    enable = lib.mkEnableOption "the sysdeck terminal dashboard (the `sysdeck` command)";

    package = lib.mkOption {
      type = lib.types.package;
      default = defaultPackage;
      defaultText = lib.literalExpression "pkgs.callPackage ./package.nix { inherit (components) crates panels; }";
      description = "The sysdeck package that provides the `sysdeck` command.";
    };

    font = lib.mkOption {
      type = lib.types.listOf lib.types.package;
      default = [ (pkgs.callPackage ./icon-font.nix { }) ];
      defaultText = lib.literalExpression "[ (pkgs.callPackage ./icon-font.nix { }) ]";
      example = lib.literalExpression "[ pkgs.nerd-fonts.jetbrains-mono ]";
      description = ''
        The fonts installed so the icons of the modules are drawn. The default is the font of our
        own (`tools/icon-font`, SIL OFL), with just those icons. Put any Nerd Font here instead,
        or `[ ]` to install none (and bring your own, or use `ascii_icons`).
      '';
    };


    window.enable = lib.mkEnableOption ''
      `sysdeck-window` and its menu entries, sysdeck and sysdeck Terminal (it also installs the
      `sysdeck` command, which the window runs)
    '';

  };

  config = lib.mkMerge [
    (lib.mkIf (tui.enable || tui.window.enable) {
      environment.systemPackages = [ tui.package ];
      # The icons of the modules are Nerd Font symbols. This font has only those, so a terminal
      # that does not draw them with its own font finds them here, and the window of sysdeck
      # always does.
      fonts.packages = tui.font;
    })

    (lib.mkIf tui.window.enable {
      environment.systemPackages = [ (pkgs.callPackage ./window.nix { }) ];
    })

    (lib.mkIf (cfg.enable || signals.enable || priority.enable || power.enable || fans.enable || gpu.enable || config.services.sysdeckd.zfs.enable
      || cfg.sysctl.enable || cfg.logind.enable) {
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
