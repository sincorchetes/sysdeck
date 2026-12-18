{ config, lib, pkgs, ... }:

# The services that write a few /sys files through the group a udev rule gives them, with no
# capability: `sysdeck-powerd`, `sysdeck-fand` and `sysdeck-gpud`.
let
  cfg = config.services.sysdeckd;
  inherit (import ./service-lib.nix { inherit pkgs; }) dbusFilesOf sandbox;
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
in
{
  config = lib.mkMerge [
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
