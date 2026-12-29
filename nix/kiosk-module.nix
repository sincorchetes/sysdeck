{ config, lib, pkgs, ... }:

# The kiosk compositor of the login screen (docs/design/kiosk.md). So far only the prototype of its
# scanout, which measures what a picture costs on a card, so this installs the program and a command
# that takes the measurements of the plan "to measure on real hardware". It starts nothing.
let
  cfg = config.programs.sysdeck.kiosk;

  # The six runs of one card (three scenarios, each with and without the mapping kept), the output
  # saved to a file in the folder where it is run.
  measure = pkgs.writeShellApplication {
    name = "sysdeck-kiosk-measure";
    runtimeInputs = [ cfg.package pkgs.coreutils ];
    text = ''
      card=''${1:-/dev/dri/card0}
      seconds=''${2:-20}
      out=kiosk-$(basename "$card").txt

      if [ -n "''${WAYLAND_DISPLAY:-}''${DISPLAY:-}" ]; then
        echo "sysdeck-kiosk-measure: run it from a console (Ctrl+Alt+F3) with no graphical session open:" >&2
        echo "the program needs the card to itself, and a compositor that holds it makes it fail." >&2
        exit 1
      fi

      {
        for scenario in blink cursor full; do
          for keep in "" --keep-mapping; do
            echo "== $scenario $keep"
            # shellcheck disable=SC2086
            sysdeck-kiosk --card "$card" --scenario "$scenario" --seconds "$seconds" $keep
          done
        done
      } 2>&1 | tee "$out"
      echo "saved in $out" >&2
    '';
  };

  # The first try on a machine: `tools/kiosk-try.sh`, with the programs that this configuration has. The
  # window is the one of the login package, which is where the greeter that the kiosk is to show comes from.
  try = pkgs.writeShellApplication {
    name = "sysdeck-kiosk-try";
    runtimeInputs = [
      cfg.package
      pkgs.coreutils
      pkgs.findutils
      pkgs.gawk
      pkgs.gnugrep
      pkgs.gnused
      pkgs.gnutar
      pkgs.gzip
      pkgs.procps
      pkgs.systemd
      pkgs.util-linux
    ];
    text = ''
      export SYSDECK_KIOSK=${cfg.package}/bin/sysdeck-kiosk
      export SYSDECK_SOFTWINDOW=${config.programs.sysdeck.login.package}/libexec/sysdeck-login/sysdeck-softwindow
      ${builtins.readFile ../tools/kiosk-try.sh}
    '';
  };
in
{
  options.programs.sysdeck.kiosk = {
    enable = lib.mkEnableOption ''
      `sysdeck-kiosk`, `sysdeck-kiosk-measure` and `sysdeck-kiosk-try` for every user. The first measures
      what a picture costs on a card; the second is the first try of the compositor of the login screen on
      a machine, from a text console, which keeps what it says in a folder to send back
      (docs/design/kiosk.md). Neither is a login screen
    '';

    package = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./kiosk-package.nix { revision = config.programs.sysdeck.revision; };
      defaultText = lib.literalExpression "pkgs.callPackage ./kiosk-package.nix { revision = config.programs.sysdeck.revision; }";
      description = "The package with `sysdeck-kiosk`.";
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package measure try ];
  };
}
