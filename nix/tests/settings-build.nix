{ pkgs ? import <nixpkgs> { } }:

# Builds the program (`nix-build` compiles the workspace: long) and runs `sysdeck --check-config`
# for real: on the `config.toml` the module renders (which the module itself checks at build time,
# so building the file is the check), and on files that it must refuse.
#   nix-build nix/tests/settings-build.nix
let
  nixos = import (pkgs.path + "/nixos") {
    configuration = { ... }: {
      imports = [ ../module.nix ];
      boot.loader.grub.enable = false;
      fileSystems."/" = { device = "x"; fsType = "ext4"; };
      system.stateVersion = "25.11";
      programs.sysdeck = {
        enable = true;
        settings = {
          enable = true;
          profile = "nord";
          disabled = [ "dns" ];
          folded = true;
          pinned_apps = [ "firefox.desktop" ];
          power_profiles = [ { name = "quiet"; system = "power-save"; } ];
          session_power.mains.lid = "nothing";
          bar_tray = { overlay_percent = 40; position = "left"; };
          bar_indicators = { place = "center"; vpn = false; };
          terminal.scrollback = 2000;
          clipboard = { entries = 100; images = false; };
          notifications = { timeout = 10; sticky_timeout = 0; };
          wallpaper = { kind = "image"; image = "/home/me/a.png"; fit = "tile"; };
        };
      };
    };
  };
  sysdeck = nixos.config.programs.sysdeck.package;
  rendered = nixos.config.environment.etc."sysdeck/config.toml".source;
  refused = [
    ''disabled = ["settings"]''
    ''colour = "red"''
    "[terminal]\nscrollback = 99"
    "[bar_tray]\noverlay_percent = 9000"
    "[notifications]\ntimeout = 0"
    "[wallpaper]\nkind = \"video\""
    "[wallpaper]\nimage = \"relative.png\""
    "not toml ["
  ];
in
pkgs.runCommand "sysdeck-settings-build" { } ''
  ${sysdeck}/bin/sysdeck --check-config ${rendered}
  i=0
  ${pkgs.lib.concatMapStringsSep "\n" (text: ''
    i=$((i + 1))
    printf '%b\n' ${pkgs.lib.escapeShellArg text} > bad-$i.toml
    if ${sysdeck}/bin/sysdeck --check-config bad-$i.toml; then
      echo "accepted: ${pkgs.lib.escape [ "\"" ] text}" >&2
      exit 1
    fi
  '') refused}
  touch $out
''
