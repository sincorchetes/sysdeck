{ pkgs }:

# What the system services of sysdeck share. The unit, the D-Bus policy and the activation file of a
# service are the templates of `packaging/` with the folder of the programs filled in, so the
# hardening (capabilities, system calls, the sandbox) is written once, in `packaging/systemd`, for
# the packages of every distribution and for NixOS. Nothing of it is repeated in Nix.
rec {
  # What every service has in the system: its user and group, its unit, its policy and its
  # activation file. A bus-activated unit has no `wantedBy`: the bus starts it.
  serviceOf = { unit, bus, user, description, bin }:
    let files = filesFromTemplates { inherit unit bus user bin; }; in
    {
      users.users.${user} = { isSystemUser = true; group = user; inherit description; };
      users.groups.${user} = { };
      systemd.packages = [ files ];
      services.dbus.packages = [ files ];
    };

  # `unit` is the name of the unit and of its template; `bus`, the name on the system bus; `user`,
  # the user it runs as; `bin`, the folder of the programs. The result goes in `systemd.packages`
  # and `services.dbus.packages`.
  filesFromTemplates = { unit, bus, user, bin }: pkgs.runCommand "${unit}-files" { } ''
    mkdir -p $out/lib/systemd/system $out/share/dbus-1/system.d $out/share/dbus-1/system-services
    sed 's|@LIBEXECDIR@|${bin}|g' ${../packaging/systemd}/${unit}.service.in \
      > $out/lib/systemd/system/${unit}.service
    sed -e 's|@BUS@|${bus}|g' -e 's|@USER@|${user}|g' ${../packaging/dbus/bus.conf.in} \
      > $out/share/dbus-1/system.d/${bus}.conf
    sed -e 's|@BUS@|${bus}|g' -e 's|@USER@|${user}|g' -e 's|@LIBEXECDIR@|${bin}|g' \
        -e 's|@UNIT@|${unit}|g' ${../packaging/dbus/bus.service.in} \
      > $out/share/dbus-1/system-services/${bus}.service
  '';
}
