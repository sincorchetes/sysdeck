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

  unit = pkgs.runCommand "sysdeck-clipboardd-unit" { } ''
    mkdir -p $out/lib/systemd/user
    sed 's|@BINDIR@|${tui.package}/bin|g' ${../packaging/user/sysdeck-clipboardd.service.in} \
      > $out/lib/systemd/user/sysdeck-clipboardd.service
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
    # `sysdeck-clipboard-search` is in the package of the keyring's window, which it shares.
    environment.systemPackages = [ prompt ];
  };
}
