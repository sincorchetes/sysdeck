# A NixOS machine for trying `sysdeck-wm` on a real NVIDIA card passed through to it, with the
# open kernel modules (docs/design/compositor.md). The card is the only one it has: no emulated
# screen. It is controlled with the guest agent of QEMU, with no network login at all.
{ config, lib, pkgs, ... }:

{
  imports = [ ../module.nix ];

  programs.sysdeck.wm.enable = true;
  # The confinement of X11 programs is what this machine is for: it needs a real card to show
  # what the driver of NVIDIA asks for (docs/design/xwayland-confine.md).
  programs.sysdeck.wm.xwayland.confine.enable = true;

  # The driver of NVIDIA is not free software, only its kernel modules are open source.
  nixpkgs.config.allowUnfreePredicate = pkg:
    builtins.elem (lib.getName pkg) [ "nvidia-x11" "nvidia-settings" "nvidia-persistenced" ];

  boot.loader.systemd-boot.enable = true;
  boot.loader.efi.canTouchEfiVariables = false;
  boot.initrd.availableKernelModules = [ "virtio_pci" "virtio_blk" "ahci" ];
  boot.kernelParams = [
    "console=ttyS0,115200"
    "nvidia-drm.modeset=1"
    "nvidia-drm.fbdev=1"
  ];
  # Nothing may be plugged into the card, so a screen is made up: an EDID of 1080p60 on a
  # connector forced on. A bare `video=...@60e` mode was refused by the driver of NVIDIA
  # ("User-defined mode not supported"), it only takes modes that an EDID lists.
  hardware.display = {
    edid.modelines."FHD_60" = "148.50 1920 2008 2052 2200 1080 1084 1089 1125 +hsync +vsync";
    outputs."HDMI-A-1" = { edid = "FHD_60.bin"; mode = "e"; };
  };
  fileSystems."/" = { device = "/dev/disk/by-label/nixos"; fsType = "ext4"; autoResize = true; };
  hardware.enableRedistributableFirmware = true;
  hardware.graphics.enable = true;

  # `videoDrivers` is what makes NixOS load the driver, there is no X server in this machine.
  services.xserver.videoDrivers = [ "nvidia" ];
  hardware.nvidia = {
    open = true;
    modesetting.enable = true;
    package = config.boot.kernelPackages.nvidiaPackages.stable;
  };

  services.qemuGuest.enable = true;
  # No user has a password: nobody logs in, the machine is driven by the guest agent.
  users.users.alice = { isNormalUser = true; extraGroups = [ "video" "render" "input" "ydotool" ]; };
  networking.hostName = "nvidiaguest";

  environment.systemPackages = with pkgs; [
    foot rio ffmpeg pipewire ydotool libdrm mesa-demos vulkan-tools xdpyinfo pciutils kbd
  ];
  programs.ydotool.enable = true;
  services.pipewire = { enable = true; pulse.enable = true; };
  fonts.packages = [ pkgs.dejavu_fonts ];

  # A session of logind on the first console, as a login screen would make it.
  systemd.services.wm = {
    wantedBy = [ "multi-user.target" ];
    after = [ "systemd-user-sessions.service" "getty@tty1.service" ];
    conflicts = [ "getty@tty1.service" ];
    environment = {
      XDG_SESSION_TYPE = "wayland";
      XDG_CURRENT_DESKTOP = "sysdeck";
      SYSDECK_WM_TERMINAL = "foot";
      SYSDECK_WM_TIMINGS = "1";
    };
    path = [ config.system.path ];
    serviceConfig = {
      User = "alice";
      PAMName = "login";
      WorkingDirectory = "/home/alice";
      TTYPath = "/dev/tty1";
      TTYReset = true;
      StandardInput = "tty-fail";
      StandardOutput = "journal";
      StandardError = "journal";
      ExecStartPre = "+${pkgs.kbd}/bin/chvt 1";
      ExecStart = "${config.system.path}/bin/sysdeck-wm foot";
    };
  };

  system.stateVersion = "26.05";
}
