{ pkgs ? import <nixpkgs> { } }:

# Not a virtual machine: it evaluates the options of `nix/settings/` and looks at the files they
# render, and checks that a value out of the bounds of `sysdeck_core::config` is refused.
#   nix-build nix/tests/settings-eval.nix
let
  inherit (pkgs) lib;
  nixosWith = extra: settings: import (pkgs.path + "/nixos") {
    configuration = { ... }: {
      imports = [ ../module.nix extra ];
      boot.loader.grub.enable = false;
      fileSystems."/" = { device = "x"; fsType = "ext4"; };
      system.stateVersion = "25.11";
      programs.sysdeck.settings = { enable = true; } // settings;
    };
  };
  nixosOf = nixosWith { };
  etc = settings: (nixosOf settings).config.environment.etc;

  # With the program in the configuration, the rendered file is run through `sysdeck --check-config`
  # while it is built (the program is not built here: only the build script is read).
  scriptOf = extra: settings:
    (((nixosWith extra settings).config.environment.etc)."sysdeck/config.toml".source).buildCommand;
  withProgram = { programs.sysdeck.enable = true; };

  good = etc {
    profile = "nord";
    disabled = [ "dns" ];
    clipboard = { entries = 100; images = false; text_limit_kib = 256; };
    printing.show_titles = true;
    bar_indicators = { place = "left"; vpn = false; };
    notifications = { timeout = 10; sticky_timeout = 0; };
    wallpaper = { kind = "gradient"; colors = [ "base" "accent" ]; image = "/home/me/a.png"; };
    wm = {
      bind."mod+Return" = [ "terminal" ];
      touchpad.accel-speed = -0.25;
      rules = [ { title = "Data Grip"; actions = [ "float" ]; workspace = 2; } ];
      policy.screenCapture = false;
    };
  };

  # What has to be refused: each of these is outside what the program accepts.
  refused = [
    { clipboard.entries = 5; }
    { clipboard.shown = 31; }
    { clipboard.image_limit_mib = 65; }
    { terminal.scrollback = 99; }
    { notifications.timeout = 0; }
    { notifications.timeout = 61; }
    { notifications.sticky_timeout = 3601; }
    { bar_tray.overlay_percent = 19; }
    { wallpaper.kind = "video"; }
    { wallpaper.colors = [ "base" ]; }
    { wallpaper.colors = [ "base" "accent" "text" "bad" ]; }
    { wallpaper.colors = [ "base" "pink" ]; }
    { wallpaper.image = "relative.png"; }
    { wallpaper.image = "/a/../b.png"; }
    { wallpaper.fit = "zoom"; }
    { session_power.mains.lid = "reboot"; }
    { disabled = [ "settings" ]; }
    { profile = "Not An Id"; }
    { power_profiles = [ { name = "empty"; } ]; }
    { power_profiles = [ { name = "a"; charge = "full"; } { name = "a"; charge = "full"; } ]; }
    { pinned_apps = [ "firefox" ]; }
    { favorite_apps = [ { name = "x"; program = "../bin/x"; } ]; }
    { app_gpu."desktop:firefox.desktop" = "01:00.0"; }
    { wm.bind."mod+x" = [ "reboot" ]; }
    { wm.keyboard.repeat = { rate = 101; }; }
  ];
  isRefused = settings:
    !(builtins.tryEval (builtins.deepSeq
      (builtins.mapAttrs (_: f: toString f.source) (etc settings))
      (nixosOf settings).config.assertions)).success
    || lib.any (a: !a.assertion) (nixosOf settings).config.assertions;
  accepted = lib.filter (s: !(isRefused s)) refused;
in
assert lib.assertMsg (lib.hasInfix "--check-config ./config.toml" (scriptOf withProgram { })) "the rendered config.toml is not checked by sysdeck itself";
assert lib.assertMsg (!(lib.hasInfix "--check-config" (scriptOf withProgram { check = false; }))) "check = false still checks";
assert lib.assertMsg (!(lib.hasInfix "--check-config" (scriptOf { } { }))) "the program is checked although it is not in the configuration";
assert lib.assertMsg (accepted == [ ]) "accepted although out of bounds: ${builtins.toJSON accepted}";
pkgs.runCommand "sysdeck-settings-eval" { } ''
  grep -q '^profile = "nord"' ${good."sysdeck/config.toml".source}
  grep -q '^disabled = \["dns"\]' ${good."sysdeck/config.toml".source}
  grep -q '^entries = 100' ${good."sysdeck/config.toml".source}
  grep -q '^vpn = false' ${good."sysdeck/config.toml".source}
  grep -q '^sticky_timeout = 0' ${good."sysdeck/config.toml".source}
  grep -qx '\[notifications\]' ${good."sysdeck/config.toml".source}
  grep -qx '\[printing\]' ${good."sysdeck/config.toml".source}
  grep -q '^show_titles = true' ${good."sysdeck/config.toml".source}
  grep -qx '\[wallpaper\]' ${good."sysdeck/config.toml".source}
  grep -q '^image = "/home/me/a.png"' ${good."sysdeck/config.toml".source}
  grep -qx 'bind mod+Return terminal' ${good."sysdeck/wm.conf".source}
  grep -qx 'touchpad accel-speed -0.250' ${good."sysdeck/wm.conf".source}
  grep -qx 'title="Data Grip" float workspace 2' ${good."sysdeck/wm-rules.conf".source}
  grep -qx 'screen-capture off' ${good."sysdeck/wm-policy.conf".source}
  test "${good."sysdeck/wm-policy.conf".mode}" = 0644
  touch $out
''
