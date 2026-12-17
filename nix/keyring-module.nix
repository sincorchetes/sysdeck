{ config, lib, pkgs, ... }:

# The keyring of the user: its service (a user unit, started by D-Bus on the first request) and
# the window in which it asks for the password. The units and activation files are the ones of
# `packaging/user/`, with the folder of the programs filled in.
let
  tui = config.programs.sysdeck;
  cfg = tui.keyring;
  prompt = pkgs.callPackage ./keyring-prompt-package.nix { };

  files = pkgs.runCommand "sysdeck-keyring-files" { } ''
    mkdir -p $out/lib/systemd/user $out/share/dbus-1/services
    sed 's|@BINDIR@|${tui.package}/bin|g' ${../packaging/user/sysdeck-keyringd.service.in} \
      > $out/lib/systemd/user/sysdeck-keyringd.service
    sed 's|@BINDIR@|${tui.package}/bin|g' ${../packaging/user/org.sysdeck.Keyring1.service.in} \
      > $out/share/dbus-1/services/org.sysdeck.Keyring1.service
    sed 's|@BINDIR@|${prompt}/bin|g' ${../packaging/user/org.sysdeck.KeyringPrompt1.service.in} \
      > $out/share/dbus-1/services/org.sysdeck.KeyringPrompt1.service
  '';
in
{
  options.programs.sysdeck.keyring.enable = lib.mkOption {
    type = lib.types.bool;
    default = tui.enable || tui.window.enable;
    defaultText = lib.literalExpression "config.programs.sysdeck.enable || config.programs.sysdeck.window.enable";
    description = "The keyring service of the user and its password window, for the keyring panel.";
  };

  config = lib.mkIf cfg.enable {
    systemd.packages = [ files ];
    # The session bus reads `share/dbus-1/services` of these packages.
    services.dbus.packages = [ files ];
    # `sysdeck-keyring-search`, to bind to a key of the window manager, is in the same package.
    environment.systemPackages = [ prompt ];
  };
}
