# The two probes of the keyring (`sysdeck-owners`), as units of the user manager, for the virtual
# machines that install the unit of the keyring from `packaging/user/` with the programs in a folder
# of the host: the unit of the service `Requires=` their sockets. `bin` is where the programs are.
{ pkgs, bin }:

let
  # A template has an `@` in its name, which a name in the store cannot have.
  template = file: builtins.path {
    path = ../../packaging/user + "/${file}";
    name = builtins.replaceStrings [ "@" ] [ "-template" ] file;
  };
in
{
  # Shell for the `runCommand` that makes the package of units, after `$out/lib/systemd/user` exists.
  install = ''
    sed 's|@BINDIR@|${bin}|g' ${template "sysdeck-owners-keyringd@.service.in"} \
      > $out/lib/systemd/user/sysdeck-owners-keyringd@.service
    sed 's|@BINDIR@|${bin}|g' ${template "sysdeck-owners-keyringd-programs@.service.in"} \
      > $out/lib/systemd/user/sysdeck-owners-keyringd-programs@.service
    cp ${../../packaging/user/sysdeck-owners-keyringd.socket} $out/lib/systemd/user/sysdeck-owners-keyringd.socket
    cp ${../../packaging/user/sysdeck-owners-keyringd-programs.socket} $out/lib/systemd/user/sysdeck-owners-keyringd-programs.socket
  '';

  # The programs of the host, as a copy that is root's and that nobody else can write, before any
  # session: the probe lets a service in only if its file is kept by root, as an installed one is
  # (the folder of the host is the user's), and the units run the copy.
  copy = {
    wantedBy = [ "multi-user.target" ];
    before = [ "systemd-user-sessions.service" ];
    after = [ "local-fs.target" ];
    serviceConfig = { Type = "oneshot"; RemainAfterExit = true; };
    script = ''
      mkdir -p ${bin}
      cp -f /mnt/bin/* ${bin}/
      chown -R root:root ${bin}
      chmod -R go-w ${bin}
    '';
  };

  # A unit of a package is not enabled by itself on NixOS.
  sockets = {
    sysdeck-owners-keyringd.wantedBy = [ "sockets.target" ];
    sysdeck-owners-keyringd-programs.wantedBy = [ "sockets.target" ];
  };
}
