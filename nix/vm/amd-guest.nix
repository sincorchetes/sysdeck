# A NixOS machine for trying `sysdeck-wm` on a real graphics card passed through to it
# (docs/design/compositor.md). The card is the only one it has: no emulated screen. It is
# controlled with the guest agent of QEMU, with no network login at all.
{ config, lib, pkgs, ... }:

{
  imports = [ ../module.nix ];

  programs.sysdeck.wm.enable = true;

  # UEFI, not the BIOS of SeaBIOS: it runs the legacy ROM of the card (given to amdgpu, see
  # amd-guest.xml) and hangs on it, while OVMF ignores that ROM and amdgpu still reads it.
  boot.loader.systemd-boot.enable = true;
  boot.loader.efi.canTouchEfiVariables = false;
  boot.initrd.availableKernelModules = [ "virtio_pci" "virtio_blk" "ahci" ];
  boot.kernelModules = [ "amdgpu" ];
  boot.kernelParams = [
    "console=ttyS0,115200"
    # Nothing is plugged into the card: a connector is forced on so there is a screen to draw.
    "video=HDMI-A-1:1920x1080@60e"
  ];
  fileSystems."/" = { device = "/dev/disk/by-label/nixos"; fsType = "ext4"; autoResize = true; };
  hardware.enableRedistributableFirmware = true;
  hardware.graphics.enable = true;

  services.qemuGuest.enable = true;
  # No user has a password: nobody logs in, the machine is driven by the guest agent.
  users.users.alice = { isNormalUser = true; extraGroups = [ "video" "render" "input" "ydotool" ]; };
  networking.hostName = "amdguest";

  environment.systemPackages = with pkgs; [
    foot rio ffmpeg pipewire ydotool libdrm mesa-demos pciutils kbd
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
