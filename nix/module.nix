{ config, lib, pkgs, ... }:

let
  cfg = config.services.sysdeckd;
  signals = cfg.signals;
  tui = config.programs.sysdeck;
  # One package holds every program, so the services and the dashboard are built once.
  defaultPackage = pkgs.callPackage ./package.nix { };
  session = pkgs.callPackage ./session.nix {
    niri = config.programs.niri.package;
    sysdeck = tui.package;
  };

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

  # The service that applies a power profile. It has a user of its own and NO capability:
  # a udev rule gives the group of that user write access to the few files a profile sets,
  # and to nothing else.
  power = cfg.power;
  powerDaemon = lib.getExe' cfg.package "sysdeck-powerd";
  powerBusName = "org.sysdeck.Power1";
  powerUser = "sysdeck-power";

  # The service that holds a fan at a speed, for a while at a time. A user of its own and NO
  # capability: a udev rule gives its group write access to the `pwmN` files of the fans.
  fans = cfg.fans;
  fansDaemon = lib.getExe' cfg.package "sysdeck-fand";
  fansBusName = "org.sysdeck.Fans1";
  fansUser = "sysdeck-fan";

  # The files of a fan (the same as `sysdeck_core::fan::sysfs`: `pwmN` and `pwmN_enable`, N up
  # to 16). Nothing else of a chip is given.
  fanFiles = [
    "/sys/class/hwmon/hwmon*/pwm[0-9]"
    "/sys/class/hwmon/hwmon*/pwm[0-9][0-9]"
    "/sys/class/hwmon/hwmon*/pwm[0-9]_enable"
    "/sys/class/hwmon/hwmon*/pwm[0-9][0-9]_enable"
  ];
  fanPermissions = pkgs.writeShellScript "sysdeck-fan-permissions" ''
    for file in ${lib.concatStringsSep " " fanFiles}; do
      [ -e "$file" ] || continue
      ${pkgs.coreutils}/bin/chgrp ${fansUser} "$file"
      ${pkgs.coreutils}/bin/chmod g+w "$file"
    done
  '';

  # The service that limits the power of a graphics card. A user of its own and NO capability:
  # a udev rule gives its group write access to the `power1_cap` file of the chips that belong
  # to a display controller (PCI class 0x03), and to nothing else.
  gpu = cfg.gpu;
  gpuDaemon = lib.getExe' cfg.package "sysdeck-gpud";
  gpuBusName = "org.sysdeck.Gpu1";
  gpuUser = "sysdeck-gpu";
  gpuPermissions = pkgs.writeShellScript "sysdeck-gpu-permissions" ''
    for chip in /sys/class/hwmon/hwmon*; do
      file="$chip/power1_cap"
      [ -e "$file" ] || continue
      class=$(${pkgs.coreutils}/bin/cat "$chip/device/class" 2>/dev/null) || continue
      case "$class" in
        0x03*)
          ${pkgs.coreutils}/bin/chgrp ${gpuUser} "$file"
          ${pkgs.coreutils}/bin/chmod g+w "$file"
          ;;
      esac
    done
  '';

  # The files a profile sets (the same list as `sysdeck_core::power_profile::sysfs`). They are
  # root's by default; the rule below makes them writable by the group of the service.
  powerFiles = [
    "/sys/devices/system/cpu/cpu[0-9]*/cpufreq/scaling_governor"
    "/sys/devices/system/cpu/cpu[0-9]*/cpufreq/energy_performance_preference"
    "/sys/devices/system/cpu/cpufreq/boost"
    "/sys/devices/system/cpu/intel_pstate/no_turbo"
    "/sys/class/platform-profile/platform-profile-*/profile"
    "/sys/firmware/acpi/platform_profile"
  ];
  powerPermissions = pkgs.writeShellScript "sysdeck-power-permissions" ''
    for file in ${lib.concatStringsSep " " powerFiles}; do
      [ -e "$file" ] || continue
      ${pkgs.coreutils}/bin/chgrp ${powerUser} "$file"
      ${pkgs.coreutils}/bin/chmod g+w "$file"
    done
  '';

  # The files of the savings (the same places as `sysdeck_core::power_saving::files`): the
  # `power/control` of USB devices (not of their interfaces) and the SATA link power policy of
  # each host. The service decides which of them it writes (it leaves keyboards and mice
  # alone); the rule only makes those files writable for its group.
  savingPermissions = pkgs.writeShellScript "sysdeck-saving-permissions" ''
    for device in /sys/bus/usb/devices/*; do
      case "$device" in *:*) continue ;; esac
      file="$device/power/control"
      [ -e "$file" ] || continue
      ${pkgs.coreutils}/bin/chgrp ${powerUser} "$file"
      ${pkgs.coreutils}/bin/chmod g+w "$file"
    done
    for file in /sys/class/scsi_host/host*/link_power_management_policy; do
      [ -e "$file" ] || continue
      ${pkgs.coreutils}/bin/chgrp ${powerUser} "$file"
      ${pkgs.coreutils}/bin/chmod g+w "$file"
    done
  '';

  # The files that say how a battery is charged (the same as `sysdeck_core::battery_charge`): the
  # end threshold and the behaviour of each battery. Only supplies of type Battery are given.
  chargePermissions = pkgs.writeShellScript "sysdeck-charge-permissions" ''
    for supply in /sys/class/power_supply/*; do
      [ "$(${pkgs.coreutils}/bin/cat "$supply/type" 2>/dev/null)" = "Battery" ] || continue
      for name in charge_control_end_threshold charge_behaviour; do
        file="$supply/$name"
        [ -e "$file" ] || continue
        ${pkgs.coreutils}/bin/chgrp ${powerUser} "$file"
        ${pkgs.coreutils}/bin/chmod g+w "$file"
      done
    done
  '';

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
  imports = [ ./login-module.nix ./wm-module.nix ];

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
      defaultText = lib.literalExpression "pkgs.callPackage ./package.nix { }";
      description = "The sysdeck package that provides the `sysdeck` command.";
    };

    window.enable = lib.mkEnableOption ''
      `sysdeck-window` and its menu entries, sysdeck and sysdeck Terminal (it also installs the
      `sysdeck` command, which the window runs)
    '';

    desktop.enable = lib.mkEnableOption ''
      the "sysdeck desktop" session in the login screen: niri with sysdeck's keys (it also enables
      niri and the window)
    '';
  };

  config = lib.mkMerge [
    (lib.mkIf (tui.enable || tui.window.enable || tui.desktop.enable) {
      environment.systemPackages = [ tui.package ];
      # The icons of the modules are Nerd Font symbols. This font has only those, so a terminal
      # that does not draw them with its own font finds them here, and the window of sysdeck
      # always does.
      fonts.packages = [ pkgs.nerd-fonts.symbols-only ];
    })

    (lib.mkIf (tui.window.enable || tui.desktop.enable) {
      environment.systemPackages = [ (pkgs.callPackage ./window.nix { }) ];
    })

    (lib.mkIf tui.desktop.enable {
      programs.niri.enable = true;
      # The user units of the session service and the screen lock come with the session.
      services.displayManager.sessionPackages = [ session ];
      systemd.packages = [ session ];
      # Where the session service learns of the lid and the battery.
      services.upower.enable = true;
      # What X11 programs, Steam among them, need under niri.
      environment.systemPackages = [ pkgs.xwayland-satellite ];
      security.pam.services.swaylock = { };
    })

    # niri's own advice for NVIDIA: without it the driver keeps video memory it no longer uses.
    (lib.mkIf (tui.desktop.enable && lib.elem "nvidia" config.services.xserver.videoDrivers) {
      environment.etc."nvidia/nvidia-application-profiles-rc.d/50-sysdeck-niri.json".text =
        builtins.toJSON {
          rules = [{
            pattern = { feature = "procname"; matches = "niri"; };
            profile = "Limit Free Buffer Pool On Wayland Compositors";
          }];
          profiles = [{
            name = "Limit Free Buffer Pool On Wayland Compositors";
            settings = [{ key = "GLVidHeapReuseRatio"; value = 0; }];
          }];
        };
    })

    (lib.mkIf (cfg.enable || signals.enable || priority.enable || power.enable || fans.enable || gpu.enable) {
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

    (lib.mkIf power.enable {
      users.users.${powerUser} = {
        isSystemUser = true;
        group = powerUser;
        description = "sysdeck service that applies power profiles";
      };
      users.groups.${powerUser} = { };

      # Gives the group of the service write access to the files of `powerFiles`, when the
      # processors and the platform profile appear (and again when they change).
      services.udev.extraRules = ''
        ACTION=="add|change", SUBSYSTEM=="cpu", RUN+="${powerPermissions}"
        ACTION=="add|change", SUBSYSTEM=="platform-profile", RUN+="${powerPermissions}"
        ACTION=="add|change", SUBSYSTEM=="usb", ENV{DEVTYPE}=="usb_device", RUN+="${savingPermissions}"
        ACTION=="add|change", SUBSYSTEM=="scsi_host", RUN+="${savingPermissions}"
        ACTION=="add|change", SUBSYSTEM=="power_supply", RUN+="${chargePermissions}"
      '';

      services.dbus.packages = [
        (dbusFilesOf {
          name = "sysdeck-powerd";
          bus = powerBusName;
          serviceUser = powerUser;
          exec = powerDaemon;
          unit = "sysdeck-powerd";
        })
      ];

      systemd.services.sysdeck-powerd = {
        description = "sysdeck service that applies power profiles";
        serviceConfig = sandbox // {
          Type = "dbus";
          BusName = powerBusName;
          ExecStart = powerDaemon;
          Restart = "on-failure";
          User = powerUser;

          # No capability at all: the files are the group's, by the udev rule above. The
          # sandbox makes /sys read-only, so only the places of those files are opened again
          # (a place that does not exist on this machine is skipped).
          CapabilityBoundingSet = [ "" ];
          ProtectKernelTunables = false;
          ReadWritePaths = [
            "-/sys/devices/system/cpu"
            "-/sys/class/platform-profile"
            "-/sys/firmware/acpi"
            # The USB devices and SATA hosts of the savings: `/sys/bus/usb/devices` and
            # `/sys/class/scsi_host` are links into here. Only the files the udev rule gave
            # to the group can be written, whatever is open.
            "-/sys/devices"
          ];
          RestrictAddressFamilies = [ "AF_UNIX" ];
        };
      };
    })

    (lib.mkIf fans.enable {
      users.users.${fansUser} = {
        isSystemUser = true;
        group = fansUser;
        description = "sysdeck service that controls fans";
      };
      users.groups.${fansUser} = { };

      # Gives the group of the service write access to the files of `fanFiles`, when the
      # chips appear (and again when they change).
      services.udev.extraRules = ''
        ACTION=="add|change", SUBSYSTEM=="hwmon", RUN+="${fanPermissions}"
      '';

      services.dbus.packages = [
        (dbusFilesOf {
          name = "sysdeck-fand";
          bus = fansBusName;
          serviceUser = fansUser;
          exec = fansDaemon;
          unit = "sysdeck-fand";
        })
      ];

      systemd.services.sysdeck-fand = {
        description = "sysdeck service that controls fans";
        serviceConfig = sandbox // {
          Type = "dbus";
          BusName = fansBusName;
          ExecStart = fansDaemon;
          # However the service ends (stopped, crashed, killed), every fan it took goes back to
          # what its chip was doing, so a fan is never left at a speed chosen by hand.
          ExecStopPost = "${fansDaemon} --restore";
          Restart = "on-failure";
          User = fansUser;
          # Where it writes down what each chip did before, to give it back even after a restart.
          RuntimeDirectory = "sysdeck-fan";
          RuntimeDirectoryMode = "0700";

          # No capability at all: the files are the group's, by the udev rule above. The
          # sandbox makes /sys read-only, so only the places of those files are opened again.
          CapabilityBoundingSet = [ "" ];
          ProtectKernelTunables = false;
          ReadWritePaths = [
            "-/sys/class/hwmon"
            "-/sys/devices"
          ];
          RestrictAddressFamilies = [ "AF_UNIX" ];
        };
      };
    })

    (lib.mkIf gpu.enable {
      users.users.${gpuUser} = {
        isSystemUser = true;
        group = gpuUser;
        description = "sysdeck service that limits the power of graphics cards";
      };
      users.groups.${gpuUser} = { };

      # Gives the group of the service write access to `power1_cap` of the chips of display
      # controllers, when the chips appear (and again when they change).
      services.udev.extraRules = ''
        ACTION=="add|change", SUBSYSTEM=="hwmon", RUN+="${gpuPermissions}"
      '';

      services.dbus.packages = [
        (dbusFilesOf {
          name = "sysdeck-gpud";
          bus = gpuBusName;
          serviceUser = gpuUser;
          exec = gpuDaemon;
          unit = "sysdeck-gpud";
        })
      ];

      systemd.services.sysdeck-gpud = {
        description = "sysdeck service that limits the power of graphics cards";
        serviceConfig = sandbox // {
          Type = "dbus";
          BusName = gpuBusName;
          ExecStart = gpuDaemon;
          Restart = "on-failure";
          User = gpuUser;

          # No capability at all: the files are the group's, by the udev rule above. The
          # sandbox makes /sys read-only, so only the places of those files are opened again.
          CapabilityBoundingSet = [ "" ];
          ProtectKernelTunables = false;
          ReadWritePaths = [
            "-/sys/class/hwmon"
            "-/sys/devices"
          ];
          RestrictAddressFamilies = [ "AF_UNIX" ];
        };
      };
    })
  ];
}
