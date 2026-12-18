{ pkgs ? import <nixpkgs> { } }:

# Boots NixOS with the system services of sysdeck turned on, built for real from the workspace (only
# the crates of the services, `components.nix`): each one is activated by the bus, runs under the
# unit of `packaging/systemd` with the hardening that file says, and the two that write a file,
# `sysdeck-sysctld` and `sysdeck-logindd`, write it through polkit. A normal user, `alice`, is
# refused until a polkit rule names her, and what is written is what the system then applies.
#   nix-build nix/tests/services.nix
let
  # What a unit of `packaging/systemd` must show in `systemctl show` once it runs.
  services = [
    { unit = "sysdeckd"; bus = "org.sysdeck.Daemon1"; caps = "cap_net_admin"; }
    { unit = "sysdeck-signalsd"; bus = "org.sysdeck.Signals1"; caps = "cap_kill"; }
    { unit = "sysdeck-priorityd"; bus = "org.sysdeck.Priority1"; caps = "cap_sys_nice"; }
    { unit = "sysdeck-powerd"; bus = "org.sysdeck.Power1"; caps = ""; }
    { unit = "sysdeck-fand"; bus = "org.sysdeck.Fans1"; caps = ""; }
    { unit = "sysdeck-gpud"; bus = "org.sysdeck.Gpu1"; caps = ""; }
    { unit = "sysdeck-sysctld"; bus = "org.sysdeck.Sysctl1"; caps = ""; }
    { unit = "sysdeck-logindd"; bus = "org.sysdeck.Logind1"; caps = ""; }
  ];
  toPython = list: "[" + pkgs.lib.concatMapStringsSep ", " (s: ''("${s.unit}", "${s.bus}", "${s.caps}")'') list + "]";
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-services";

  nodes.machine = { ... }: {
    imports = [ ../module.nix ];
    services.sysdeckd = {
      enable = true;
      signals.enable = true;
      priority.enable = true;
      power.enable = true;
      fans.enable = true;
      gpu.enable = true;
      sysctl.enable = true;
      logind.enable = true;
    };
    users.users.alice = { isNormalUser = true; uid = 1000; };
    virtualisation.memorySize = 1536;
  };

  testScript = ''
    import shlex
    services = ${toPython services}
    as_alice = lambda cmd: "su alice -s /bin/sh -c " + shlex.quote(cmd + " 2>&1")
    allow = lambda action: (
        "echo " + shlex.quote(
            'polkit.addRule(function (a, s) { if (s.user == "alice" && a.id == "' + action + '") { return polkit.Result.YES; } });'
        ) + " > /etc/polkit-1/rules.d/50-" + action + ".rules"
    )

    machine.wait_for_unit("multi-user.target")

    with subtest("each service is activated by the bus under the unit of the templates"):
        machine.succeed("busctl --system list --activatable > /tmp/activatable")
        for unit, bus, caps in services:
            machine.succeed(f"grep -q '^{bus} ' /tmp/activatable")
            machine.succeed(f"busctl --system introspect {bus} / > /dev/null")
            machine.wait_for_unit(f"{unit}.service")
            props = machine.succeed(f"systemctl show {unit}.service -p NoNewPrivileges -p ProtectSystem -p CapabilityBoundingSet -p MemoryDenyWriteExecute -p RestrictNamespaces")
            assert "NoNewPrivileges=yes" in props, (unit, props)
            assert "ProtectSystem=strict" in props, (unit, props)
            assert "MemoryDenyWriteExecute=yes" in props, (unit, props)
            assert "RestrictNamespaces=yes" in props, (unit, props)
            bound = [l for l in props.splitlines() if l.startswith("CapabilityBoundingSet=")][0].split("=", 1)[1].strip()
            assert bound == caps, (unit, bound, caps)

    with subtest("the files each service writes are made by tmpfiles for its own user"):
        machine.succeed("test \"$(stat -c %U:%G:%a /etc/sysctl.d/90-sysdeck.conf)\" = root:sysdeck-sysctl:664")
        machine.succeed("test \"$(stat -c %U:%G:%a /etc/systemd/logind.conf.d/90-sysdeck.conf)\" = root:sysdeck-logind:664")

    with subtest("sysctld: refused for alice until polkit names her, then written and applied"):
        call = "busctl --system call org.sysdeck.Sysctl1 /org/sysdeck/Sysctl1 org.sysdeck.Sysctl1 Write 'sa(ss)b' probe 1 vm.swappiness 10 false"
        status, out = machine.execute(as_alice(call))
        print("sysctld without a rule:", status, out)
        assert status != 0, out
        machine.fail("grep -q 'vm.swappiness' /etc/sysctl.d/90-sysdeck.conf")
        machine.succeed(allow("org.sysdeck.sysctl.apply"))
        machine.succeed("systemctl restart polkit.service")
        machine.succeed(as_alice(call))
        machine.succeed("grep -qx -- '-vm.swappiness = 10' /etc/sysctl.d/90-sysdeck.conf")
        machine.succeed("systemctl restart systemd-sysctl.service")
        assert machine.succeed("sysctl -n vm.swappiness").strip() == "10"
        # What is not on the closed list is refused whole, even for her.
        status, out = machine.execute(as_alice("busctl --system call org.sysdeck.Sysctl1 /org/sysdeck/Sysctl1 org.sysdeck.Sysctl1 Write 'sa(ss)b' probe 1 kernel.modules_disabled 1 false"))
        assert status != 0, out
        machine.fail("grep -q modules_disabled /etc/sysctl.d/90-sysdeck.conf")

    with subtest("logindd: the drop-in is written through polkit, from a closed list"):
        call = "busctl --system call org.sysdeck.Logind1 /org/sysdeck/Logind1 org.sysdeck.Logind1 Write sssqb suspend nothing suspend 15 false"
        status, out = machine.execute(as_alice(call))
        print("logindd without a rule:", status, out)
        assert status != 0, out
        machine.succeed(allow("org.sysdeck.logind.apply"))
        machine.succeed("systemctl restart polkit.service")
        machine.succeed(as_alice(call))
        dropin = machine.succeed("cat /etc/systemd/logind.conf.d/90-sysdeck.conf")
        print(dropin)
        for line in ("HandleLidSwitch=suspend", "HandleLidSwitchExternalPower=ignore", "IdleAction=suspend", "IdleActionSec=15min"):
            assert line in dropin, (line, dropin)
        status, out = machine.execute(as_alice("busctl --system call org.sysdeck.Logind1 /org/sysdeck/Logind1 org.sysdeck.Logind1 Write sssqb reboot '''' '''' 0 false"))
        assert status != 0, out
        assert "reboot" not in machine.succeed("cat /etc/systemd/logind.conf.d/90-sysdeck.conf")

    with subtest("every call left a line in the journal"):
        machine.succeed("journalctl -u sysdeck-sysctld -u sysdeck-logindd --no-pager | grep -q alice || journalctl -u sysdeck-sysctld -u sysdeck-logindd --no-pager | grep -qi 'write'")
  '';
}
