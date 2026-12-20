# The machine of the tests of the Btrfs classes of the system backups (docs/design/backups.md, "Btrfs, X4").
# A machine with Btrfs and no LVM, three file systems that are made by the test with the UUIDs that the
# configuration names, and the stalls that only the tests have. Used as `nodes.machine = import ...`.
{ pkgs, ... }:

let
  main = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
  tiny = "0b2f6c1e-3a47-4c52-9d8e-5a1f7e6b4c33";
  readonly = "7c9d1e2a-5b3f-4a68-8e1d-2f4b6a8c0d11";
  raid = "5e0c7a31-9d42-4b86-a1f3-6c2d8e4b9a07";
in
{
  imports = [ ../../module.nix ];
  # The big one, a small one that has no room for a run, one that is made read-only, and two that are one
  # file system (raid1).
  virtualisation.emptyDiskImages = [ 1024 200 1024 512 512 ];
  virtualisation.memorySize = 2048;
  boot.supportedFilesystems = [ "btrfs" ];
  services.sysdeckd.backups = {
    enable = true;
    btrfs = {
      enable = true;
      subvolumes = {
        "${main}/@home" = "/home";
        "${main}/@work/data" = "/data";
        "${main}/@parent" = "/parent";
        "${main}/@mixed" = "/mixed";
        "${main}/plain" = "/plain";
        "${main}/dir" = "/dir";
        "${main}/@gone" = "/gone";
        "${tiny}/@data" = "/tiny";
        "${readonly}/@ro" = "/ro";
        "${raid}/@r" = "/r";
      };
    };
  };
  environment.systemPackages = with pkgs; [ util-linux socat btrfs-progs strace ];

  users.users.alice.isNormalUser = true;
  users.users.bob.isNormalUser = true;
  security.polkit.extraConfig = ''
    polkit.addRule(function(action, subject) {
      if (action.id == "org.sysdeck.backups.run" && subject.user == "alice") {
        return polkit.Result.YES;
      }
    });
  '';

  # Only the tests. The class that mounts waits, when it is asked to unmount while a mount of ours is there
  # and /run/stall-unmount exists, so that a run can be stopped with its snapshot and its mount (the top
  # level that the run reads the subvolume through before it begins does not stall: it is the mount of a
  # snapshot that does); the class
  # that makes snapshots waits while /run/stall-snapshot exists, so that its capabilities can be read.
  # Both run under the sandbox of the unit.
  systemd.services."sysdeck-backup-run-btrfs-mount@".serviceConfig.ExecStartPre =
    pkgs.writeShellScript "stall-unmount" ''
      if [ -e /run/stall-unmount ] && ${pkgs.gnugrep}/bin/grep -qE "/run/sysdeck-backup-mnt/[0-9a-f]{16} " /proc/self/mountinfo; then
        ${pkgs.coreutils}/bin/sleep 25
      fi
      exit 0
    '';
  systemd.services."sysdeck-backup-run-btrfs-snapshot@".serviceConfig.ExecStartPre =
    pkgs.writeShellScript "stall-snapshot" ''
      if [ -e /run/stall-snapshot ]; then ${pkgs.coreutils}/bin/sleep 12; fi
      exit 0
    '';
}
