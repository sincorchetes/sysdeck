{ pkgs ? import <nixpkgs> { } }:

# `programs.sysdeck.machines.anyUserMayCall`, both states, with a normal user, `alice`, who is not in
# the group `libvirtd`. Off (the default): the bus itself refuses her call to `libvirt-dbus`, cleanly.
# On: the bus lets the call through. libvirtd then asks polkit (`access_drivers = [ "polkit" ]`, which
# the module sets with it; without it nothing is asked and every user may do anything): reads are
# allowed, changes refused. The test also records a FINDING: polkit judges the account of
# `libvirt-dbus`, not the caller. No program of sysdeck is needed.
#   nix-build nix/tests/machines-any-user.nix
let
  common = { ... }: {
    imports = [ ../module.nix ];
    users.users.alice = { isNormalUser = true; uid = 1000; };
    virtualisation.memorySize = 1536;
  };
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-machines-any-user";

  nodes.off = { ... }: {
    imports = [ common ];
    programs.sysdeck.machines.enable = true;
  };
  nodes.on = { ... }: {
    imports = [ common ];
    programs.sysdeck.machines = { enable = true; anyUserMayCall = true; };
  };

  testScript = ''
    read = "busctl --system call org.libvirt /org/libvirt/QEMU org.libvirt.Connect ListDomains u 0"
    import shlex
    xml = "<domain type='qemu'><name>probe</name><memory unit='MiB'>16</memory><os><type>hvm</type></os></domain>"
    define = "busctl --system call org.libvirt /org/libvirt/QEMU org.libvirt.Connect DomainDefineXML s " + shlex.quote(xml)
    as_alice = lambda cmd: "su alice -s /bin/sh -c " + shlex.quote(cmd + " 2>&1")

    start_all()
    for m in (off, on):
        m.wait_for_unit("multi-user.target")
        m.wait_for_unit("libvirtd.service")

    with subtest("off: root may call, a normal user is refused by the bus itself"):
        off.succeed(read)
        status, out = off.execute(as_alice(read))
        print("OFF alice read:", status, out)
        assert status != 0, "alice was let through"
        assert "denied" in out.lower() or "permission" in out.lower(), out

    with subtest("on: the bus lets alice through, a read is allowed by polkit"):
        status, out = on.execute(as_alice(read))
        print("ON alice read:", status, out)
        assert status == 0, out

    with subtest("on: a change is refused by polkit (the access driver), not by the bus"):
        status, out = on.execute(as_alice(define))
        print("ON alice define:", status, out)
        assert status != 0, "alice defined a machine without any authorization"
        assert "access denied" in out, out

    # FINDING: libvirt-dbus does not hand the identity of the caller to libvirt, so polkit judges
    # the account of the service (`libvirtdbus`), never `alice`. A rule for her does nothing...
    with subtest("on: a polkit rule for alice does not authorize her"):
        alice_rule = 'polkit.addRule(function (a, s) { if (s.user == "alice" && a.id.indexOf("org.libvirt.api.") == 0) { return polkit.Result.YES; } });'
        on.succeed("echo " + shlex.quote(alice_rule) + " > /etc/polkit-1/rules.d/50-alice.rules")
        on.succeed("systemctl restart polkit.service")
        status, out = on.execute(as_alice(define))
        print("ON alice define with a rule for alice:", status, out)
        assert status != 0, "a rule for the user worked: libvirt-dbus now forwards the caller, update machines.md"

    # ... and a rule for the account of the service is a rule for every local user.
    with subtest("on: a rule for the service account authorizes every user"):
        service_rule = 'polkit.addRule(function (a, s) { if (s.user == "libvirtdbus" && a.id.indexOf("org.libvirt.api.") == 0) { return polkit.Result.YES; } });'
        on.succeed("echo " + shlex.quote(service_rule) + " > /etc/polkit-1/rules.d/50-alice.rules")
        on.succeed("systemctl restart polkit.service")
        status, out = on.execute(as_alice(define))
        print("ON alice define with a rule for libvirtdbus:", status, out)
        assert status == 0, out
  '';
}
