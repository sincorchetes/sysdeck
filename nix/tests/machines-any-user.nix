{ pkgs ? import <nixpkgs> { } }:

# `programs.sysdeck.machines.anyUserMayCall`, both states, with a normal user, `alice`, who is not in
# the group `libvirtd`. Off (the default): the bus itself refuses her call to `libvirt-dbus`, cleanly.
# On: the bus lets the call through and polkit decides: what libvirt marks as a read is allowed, what
# changes something is refused for her until a polkit rule says otherwise. No program of sysdeck is
# needed.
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

    with subtest("on: a change is refused for her by polkit, not by the bus"):
        status, out = on.execute(as_alice(define))
        print("ON alice define:", status, out)
        assert status != 0, "alice defined a machine without any authorization"

    with subtest("on: a rule of polkit is what lets her, and only for what it names"):
        rule = 'polkit.addRule(function (a, s) { if (s.user == "alice" && a.id == "org.libvirt.api.connect.write") { return polkit.Result.YES; } });'
        on.succeed("echo " + shlex.quote(rule) + " > /etc/polkit-1/rules.d/50-alice.rules")
        status, out = on.execute(as_alice(define))
        print("ON alice define with the rule:", status, out)
        assert status == 0, out
  '';
}
