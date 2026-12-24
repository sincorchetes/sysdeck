{ config, lib, pkgs, ... }:

# The clipboard history of the session (docs/design/clipboard.md): `sysdeck-clipboardd`, a user
# service that keeps what was copied in memory only, and `sysdeck-clipboard-search`, the box that
# finds an entry and puts it back. The unit is the one of `packaging/user/`, with the folder of the
# programs filled in. The session of `sysdeck-wm` starts it (`Wants=` of its target); other sessions
# do not, since it needs the compositor of sysdeck.
let
  tui = config.programs.sysdeck;
  cfg = tui.clipboard;
  prompt = pkgs.callPackage ./keyring-prompt-package.nix { };

  # A template has an `@` in its name, which a name in the store cannot have.
  probeTemplate = builtins.path {
    path = ../packaging/user + "/sysdeck-owners-clipboardd@.service.in";
    name = "sysdeck-owners-clipboardd-template.service.in";
  };

  unit = pkgs.runCommand "sysdeck-clipboardd-unit" { } ''
    mkdir -p $out/lib/systemd/user
    sed 's|@BINDIR@|${tui.package}/bin|g' ${../packaging/user/sysdeck-clipboardd.service.in} \
      > $out/lib/systemd/user/sysdeck-clipboardd.service
    # The probe that tells which program calls it, as a unit of the user manager (`sysdeck-owners`).
    sed 's|@BINDIR@|${tui.package}/bin|g' ${probeTemplate} \
      > $out/lib/systemd/user/sysdeck-owners-clipboardd@.service
    cp ${../packaging/user/sysdeck-owners-clipboardd.socket} $out/lib/systemd/user/sysdeck-owners-clipboardd.socket
  '';
in
{
  options.programs.sysdeck.clipboard.enable = lib.mkOption {
    type = lib.types.bool;
    default = tui.wm.session.enable;
    defaultText = lib.literalExpression "config.programs.sysdeck.wm.session.enable";
    description = ''
      The clipboard history of the session of `sysdeck-wm` and its search box
      (`sysdeck-clipboard-search`). How much it keeps is `programs.sysdeck.settings.clipboard`.
    '';
  };

  config = lib.mkIf cfg.enable {
    systemd.packages = [ unit ];
    # A unit of a package is not enabled by itself on NixOS.
    systemd.user.sockets.sysdeck-owners-clipboardd.wantedBy = [ "sockets.target" ];
    # `sysdeck-clipboard-search` is in the package of the keyring's window, which it shares.
    environment.systemPackages = [ prompt ];
  };
}
