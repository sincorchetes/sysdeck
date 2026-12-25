{ config, lib, pkgs, ... }:

# The keyring of the user: its service (a user unit, started by D-Bus on the first request) and
# the window in which it asks for the password. The units and activation files are the ones of
# `packaging/user/`, with the folder of the programs filled in.
let
  tui = config.programs.sysdeck;
  cfg = tui.keyring;
  prompt = pkgs.callPackage ./keyring-prompt-package.nix { };

  # A template has an `@` in its name, which a name in the store cannot have.
  probeTemplate = file: builtins.path {
    path = ../packaging/user + "/${file}";
    name = builtins.replaceStrings [ "@" ] [ "-template" ] file;
  };
  ownersProbe = probeTemplate "sysdeck-owners-keyringd@.service.in";
  programsProbe = probeTemplate "sysdeck-owners-keyringd-programs@.service.in";

  files = pkgs.runCommand "sysdeck-keyring-files" { } ''
    mkdir -p $out/lib/systemd/user $out/share/dbus-1/services
    sed 's|@BINDIR@|${tui.package}/bin|g' ${../packaging/user/sysdeck-keyringd.service.in} \
      > $out/lib/systemd/user/sysdeck-keyringd.service
    # The probes that tell which program calls it and which program a caller of the Secret Service
    # is, as units of the user manager (`sysdeck-owners`).
    sed 's|@BINDIR@|${tui.package}/bin|g' ${ownersProbe} \
      > $out/lib/systemd/user/sysdeck-owners-keyringd@.service
    sed 's|@BINDIR@|${tui.package}/bin|g' ${programsProbe} \
      > $out/lib/systemd/user/sysdeck-owners-keyringd-programs@.service
    cp ${../packaging/user/sysdeck-owners-keyringd.socket} $out/lib/systemd/user/sysdeck-owners-keyringd.socket
    cp ${../packaging/user/sysdeck-owners-keyringd-programs.socket} $out/lib/systemd/user/sysdeck-owners-keyringd-programs.socket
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

  options.programs.sysdeck.keyring.idleMinutes = lib.mkOption {
    type = lib.types.ints.unsigned;
    default = 15;
    description = "Minutes unused before the keyring locks by itself; 0 is never (`SYSDECK_KEYRING_IDLE_MINUTES`).";
  };

  options.programs.sysdeck.keyring.secretService.enable = lib.mkEnableOption ''
    the freedesktop Secret Service (`org.freedesktop.secrets`) of the keyring, so that other programs
    of the user can ask for secrets. Every program is asked about the first time, and the keyring never
    takes the name from another keyring that has it (docs/design/keyring.md, "Stage 7"). Off by
    default: it gives secrets to other programs
  '';

  config = lib.mkIf cfg.enable {
    systemd.user.services.sysdeck-keyringd = {
      overrideStrategy = "asDropin";
      environment = {
        SYSDECK_KEYRING_IDLE_MINUTES = toString cfg.idleMinutes;
      } // lib.optionalAttrs cfg.secretService.enable { SYSDECK_KEYRING_SECRET_SERVICE = "1"; };
    };
    systemd.packages = [ files ];
    # A unit of a package is not enabled by itself on NixOS.
    systemd.user.sockets.sysdeck-owners-keyringd.wantedBy = [ "sockets.target" ];
    systemd.user.sockets.sysdeck-owners-keyringd-programs.wantedBy = [ "sockets.target" ];
    # The session bus reads `share/dbus-1/services` of these packages.
    services.dbus.packages = [ files ];
    # `sysdeck-keyring-search`, to bind to a key of the window manager, is in the same package.
    environment.systemPackages = [ prompt ];
  };
}
