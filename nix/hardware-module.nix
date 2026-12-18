{ config, lib, pkgs, ... }:

# The services that write a few /sys files through the group a udev rule gives them, with no
# capability: `sysdeck-powerd`, `sysdeck-fand` and `sysdeck-gpud`. Their units, with the
# `ReadWritePaths` that open /sys again and every other line of hardening, are the templates of
# `packaging/systemd` (`service-lib.nix`); what is here is the udev rules that give each user its files.
let
  cfg = config.services.sysdeckd;
  inherit (import ./service-lib.nix { inherit pkgs; }) serviceOf;
  bin = "${cfg.package}/bin";
  power = cfg.power;
  powerUser = "sysdeck-power";

  fans = cfg.fans;
  fansUser = "sysdeck-fan";

  gpu = cfg.gpu;
  gpuUser = "sysdeck-gpu";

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
    (lib.mkIf power.enable (lib.mkMerge [
      (serviceOf {
        unit = "sysdeck-powerd";
        bus = "org.sysdeck.Power1";
        user = powerUser;
        description = "sysdeck service that applies power profiles";
        inherit bin;
      })
      {
        # Gives the group of the service write access to the files of `powerFiles`, when the
        # processors and the platform profile appear (and again when they change).
        services.udev.extraRules = ''
          ACTION=="add|change", SUBSYSTEM=="cpu", RUN+="${powerPermissions}"
          ACTION=="add|change", SUBSYSTEM=="platform-profile", RUN+="${powerPermissions}"
          ACTION=="add|change", SUBSYSTEM=="usb", ENV{DEVTYPE}=="usb_device", RUN+="${savingPermissions}"
          ACTION=="add|change", SUBSYSTEM=="scsi_host", RUN+="${savingPermissions}"
          ACTION=="add|change", SUBSYSTEM=="power_supply", RUN+="${chargePermissions}"
        '';
      }
    ]))

    (lib.mkIf fans.enable (lib.mkMerge [
      (serviceOf {
        unit = "sysdeck-fand";
        bus = "org.sysdeck.Fans1";
        user = fansUser;
        description = "sysdeck service that controls fans";
        inherit bin;
      })
      {
        # Gives the group of the service write access to the files of `fanFiles`, when the
        # chips appear (and again when they change).
        services.udev.extraRules = ''
          ACTION=="add|change", SUBSYSTEM=="hwmon", RUN+="${fanPermissions}"
        '';
      }
    ]))

    (lib.mkIf gpu.enable (lib.mkMerge [
      (serviceOf {
        unit = "sysdeck-gpud";
        bus = "org.sysdeck.Gpu1";
        user = gpuUser;
        description = "sysdeck service that limits the power of graphics cards";
        inherit bin;
      })
      {
        # Gives the group of the service write access to `power1_cap` of the chips of display
        # controllers, when the chips appear (and again when they change).
        services.udev.extraRules = ''
          ACTION=="add|change", SUBSYSTEM=="hwmon", RUN+="${gpuPermissions}"
        '';
      }
    ]))
  ];
}
