{ config, lib, pkgs, ... }:

# The Finder (docs/design/finder.md): `sysdeck-finder-scan`, a program that a timer of the user manager
# runs at low priority to make the index of the names of the files in the home. The units are the ones of
# `packaging/user/`, with the folder of the programs and the interval filled in. The panel reads the index
# that it leaves; nothing else is installed.
let
  tui = config.programs.sysdeck;
  cfg = tui.finder;

  units = pkgs.runCommand "sysdeck-finder-scan-units" { } ''
    mkdir -p $out/lib/systemd/user
    sed 's|@BINDIR@|${tui.package}/bin|g' ${../packaging/user/sysdeck-finder-scan.service.in} \
      > $out/lib/systemd/user/sysdeck-finder-scan.service
    sed 's|@INTERVAL@|${cfg.interval}|g' ${../packaging/user/sysdeck-finder-scan.timer.in} \
      > $out/lib/systemd/user/sysdeck-finder-scan.timer
  '';
in
{
  options.programs.sysdeck.finder = {
    enable = lib.mkEnableOption ''
      the index of the Finder: a program that makes the index of the names of the files in the home of
      each user every `interval`, at the lowest priority and only on mains power. It reads the home and
      can write only in `~/.local/state/sysdeck/finder` (Landlock)
    '';

    interval = lib.mkOption {
      type = lib.types.strMatching "[1-9][0-9]*(min|h)";
      default = "30min";
      example = "2h";
      description = ''
        How long after a pass ends the next one starts, in minutes (`min`) or hours (`h`). A pass reads
        the whole home, so it is not short: a million and a half of names took ten to thirty seconds at
        low priority on the machine where it was measured (`docs/design/finder.md`).
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    systemd.packages = [ units ];
    # A unit of a package is not enabled by itself on NixOS.
    systemd.user.timers.sysdeck-finder-scan.wantedBy = [ "timers.target" ];
  };
}
