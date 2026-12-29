# The script that starts the compositor of the login screen on NixOS (`login-module.nix`): the one of
# the other distributions (`packaging/login/greeter-compositor`) with the programs of this configuration written
# in, and, for the kiosk, the line that starts it in place of cage's.
{ lib, pkgs, cfg, libexec, kioskPackage }:
let
  kiosk = cfg.compositor == "sysdeck-kiosk";

  # cage with no Xwayland. Built with it, cage listens for X programs on a socket that any user of
  # the machine can connect to (an abstract one), and starts an X server as the user of the login
  # screen for the first that does. The package takes its wlroots under a name that has the
  # version in it.
  wlrootsOfCage = lib.findFirst (lib.hasPrefix "wlroots") null
    (lib.attrNames (lib.functionArgs pkgs.cage.override));
  cage = assert wlrootsOfCage != null; pkgs.cage.override {
    ${wlrootsOfCage} = pkgs.${wlrootsOfCage}.override { enableXWayland = false; };
  };

  # The line that starts the compositor, as the script of the other distributions has it, and what it is
  # with the kiosk: the kiosk starts the program itself, with a socket of its own (`--serve`), on the card
  # that was said if one was, and the program is not given an X server it would not find.
  cageLine = "exec /usr/bin/cage -s -m last -- env -u DISPLAY @LIBEXEC@/sysdeck-window --greeter";
  kioskLine = "exec ${kioskPackage}/bin/sysdeck-kiosk --serve "
    + lib.optionalString (cfg.card != null) "--card ${lib.escapeShellArg cfg.card} "
    + "-- env -u DISPLAY ${libexec}/${cfg.window} --greeter";
in
# The longer match goes first, and what a match is replaced with is not looked at again, so the line of the
# kiosk is written whole.
pkgs.writeTextFile {
  name = "sysdeck-greeter-compositor";
  executable = true;
  text = builtins.replaceStrings
    ([ "/usr/bin/cage" "@LIBEXEC@/sysdeck-window" "@LIBEXEC@/sysdeck-kiosk" "@LIBEXEC@" ]
      ++ lib.optional kiosk cageLine)
    ([ "${cage}/bin/cage" "${libexec}/${cfg.window}" "${kioskPackage}/bin/sysdeck-kiosk" libexec ]
      ++ lib.optional kiosk kioskLine)
    (builtins.readFile ../packaging/login/greeter-compositor);
}
