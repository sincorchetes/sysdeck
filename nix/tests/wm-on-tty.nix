# `sysdeck-wm` on the bare screen of a virtual machine, as `user`, on tty1, with a session of logind
# that gives it the card and the keys, as `wm.nix` runs it. `program` is a function of the `config`
# and the `pkgs` of the machine (an import cannot read `config`) that gives what the unit starts; the
# folder of the programs of the system is in its PATH. Until 2026-12-31 these tests ran the compositor
# nested in cage, which sysdeck does not support any more.
{ user, program }:
{ config, pkgs, ... }:
{
  systemd.services.wm = {
    wantedBy = [ "multi-user.target" ];
    after = [ "systemd-user-sessions.service" "getty@tty1.service" ];
    conflicts = [ "getty@tty1.service" ];
    environment.XDG_SESSION_TYPE = "wayland";
    path = [ config.system.path ];
    serviceConfig = {
      User = user;
      PAMName = "login";
      WorkingDirectory = "/home/${user}";
      TTYPath = "/dev/tty1";
      TTYReset = true;
      StandardInput = "tty-fail";
      StandardOutput = "journal";
      StandardError = "journal";
      ExecStartPre = "+${pkgs.kbd}/bin/chvt 1";
      ExecStart = program { inherit config pkgs; };
    };
  };
}
