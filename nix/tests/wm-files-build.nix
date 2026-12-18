{ pkgs ? import <nixpkgs> { } }:

# Builds `sysdeck-wm` for real (the compositor, from the fork of smithay: long) and, through the
# module, runs `sysdeck-wm --check` on the three files that `programs.sysdeck.settings.wm` renders.
# Building the files is the check; a file that the program refuses fails the build.
#   nix-build nix/tests/wm-files-build.nix
let
  nixos = import (pkgs.path + "/nixos") {
    configuration = { ... }: {
      imports = [ ../module.nix ];
      boot.loader.grub.enable = false;
      fileSystems."/" = { device = "x"; fsType = "ext4"; };
      system.stateVersion = "25.11";
      programs.sysdeck = {
        wm.enable = true;
        settings = {
          enable = true;
          check = false;
          wm = {
            bind."mod+Return" = [ "terminal" ];
            bind."mod+p" = [ "exec" "sysdeck-keyring-search" ];
            unbind = [ "mod+c" ];
            keyboard = { layout = "us,es"; options = "grp:alt_shift_toggle"; repeat = { rate = 30; delay = 400; }; };
            touchpad = { tap = true; accel-speed = -0.25; };
            focusFollowsMouse = true;
            primarySelection = false;
            workspaceOutputs = { "3" = "DP-1"; "10" = "HDMI-A-1"; };
            rules = [ { title = "Data Grip"; actions = [ "float" ]; workspace = 2; } { app = "steam_app_*"; actions = [ "tearing" "fullscreen" ]; } ];
            policy.screenCapture = false;
          };
        };
      };
    };
  };
  etc = nixos.config.environment.etc;
in
pkgs.runCommand "sysdeck-wm-files-built" { } ''
  grep -qx 'bind mod+Return terminal' ${etc."sysdeck/wm.conf".source}
  grep -q 'workspace 2' ${etc."sysdeck/wm-rules.conf".source}
  grep -qx 'workspace 3 output DP-1' ${etc."sysdeck/wm.conf".source}
  grep -qx 'primary-selection off' ${etc."sysdeck/wm.conf".source}
  grep -qx 'screen-capture off' ${etc."sysdeck/wm-policy.conf".source}
  touch $out
''
