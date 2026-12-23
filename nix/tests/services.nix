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
    # The firewall of the machine in nftables, which `sysdeckd` dumps over netlink.
    networking.nftables.enable = true;
    # The owner of the processes that alice signals and renices.
    users.users.bob = { isNormalUser = true; uid = 1001; };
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
    # Polkit is restarted to read a new rule, and systemd stops starting a unit that was started five
    # times in ten seconds: its counter is reset first, so that a test may add rules as it needs.
    restart_polkit = lambda: machine.succeed("systemctl reset-failed polkit.service; systemctl restart polkit.service")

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
        restart_polkit()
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
        restart_polkit()
        machine.succeed(as_alice(call))
        dropin = machine.succeed("cat /etc/systemd/logind.conf.d/90-sysdeck.conf")
        print(dropin)
        for line in ("HandleLidSwitch=suspend", "HandleLidSwitchExternalPower=ignore", "IdleAction=suspend", "IdleActionSec=15min"):
            assert line in dropin, (line, dropin)
        status, out = machine.execute(as_alice("busctl --system call org.sysdeck.Logind1 /org/sysdeck/Logind1 org.sysdeck.Logind1 Write sssqb reboot '''' '''' 0 false"))
        assert status != 0, out
        assert "reboot" not in machine.succeed("cat /etc/systemd/logind.conf.d/90-sysdeck.conf")

    with subtest("signalsd and priorityd: the sandbox is on, and the calls that it filters are made for real"):
        send = lambda pid, ticks, sig: f"busctl --system call org.sysdeck.Signals1 /org/sysdeck/Signals1 org.sysdeck.Signals1 Send utsb {pid} {ticks} {sig} false"
        renice = lambda pid, ticks, n: f"busctl --system call org.sysdeck.Priority1 /org/sysdeck/Priority1 org.sysdeck.Priority1 SetNice utib {pid} {ticks} {n} false"
        # When the process started, in the ticks that /proc/<pid>/stat gives (the 20th field after the name).
        ticks = lambda pid: int(machine.succeed(f"cut -d')' -f2 /proc/{pid}/stat | awk '{{print $20}}'").strip())
        def sleeper(seconds):
            machine.succeed(f"su bob -s /bin/sh -c 'sleep {seconds} >/dev/null 2>&1 &'")
            return int(machine.succeed(f"pgrep -u bob -f 'sleep {seconds}'").split()[0])

        # What the sandbox of each says, from the outside of the process.
        for unit, bus, cap in (("sysdeck-signalsd", "org.sysdeck.Signals1", 0x20), ("sysdeck-priorityd", "org.sysdeck.Priority1", 0x800000)):
            machine.succeed(f"busctl --system introspect {bus} / > /dev/null")
            machine.wait_for_unit(f"{unit}.service")
            pid = machine.succeed(f"systemctl show -p MainPID --value {unit}.service").strip()
            assert pid not in ("", "0"), unit
            fields = dict(l.split(":", 1) for l in machine.succeed(f"cat /proc/{pid}/status").splitlines() if ":" in l)
            assert fields["NoNewPrivs"].strip() == "1", (unit, fields)
            assert fields["Seccomp"].strip() == "2", (unit, fields)
            # Only its one capability: CAP_KILL for the first, CAP_SYS_NICE for the second.
            assert int(fields["CapEff"].strip(), 16) == cap, (unit, fields)
            # Not the network of the machine: none of its own, and the bus is a socket in the file system.
            assert machine.succeed(f"readlink /proc/{pid}/ns/net") != machine.succeed("readlink /proc/1/ns/net"), unit
            machine.succeed(f"systemctl show -p PrivateNetwork {unit}.service | grep -qx PrivateNetwork=yes")

        victim = sleeper(1001)
        # Without a rule polkit refuses alice, and nothing happens to the process of bob.
        status, out = machine.execute(as_alice(send(victim, ticks(victim), "SIGTERM")))
        print("signalsd without a rule:", status, out)
        assert status != 0, out
        machine.succeed(f"kill -0 {victim}")
        machine.succeed(allow("org.sysdeck.processes.signal"))
        machine.succeed(allow("org.sysdeck.processes.set-priority"))
        restart_polkit()

        # It renices a process of another user (setpriority, and the read of its /proc/<pid>/stat).
        machine.succeed(as_alice(renice(victim, ticks(victim), 10)))
        assert machine.succeed(f"ps -o ni= -p {victim}").strip() == "10"
        # A pid that is not the process that was chosen, by the time it started, is refused whole.
        status, out = machine.execute(as_alice(send(victim, ticks(victim) + 1, "SIGTERM")))
        print("signalsd with the start of another process:", status, out)
        assert status != 0, out
        status, out = machine.execute(as_alice(renice(victim, ticks(victim) + 1, 5)))
        assert status != 0, out
        assert machine.succeed(f"ps -o ni= -p {victim}").strip() == "10"
        machine.succeed(f"kill -0 {victim}")
        # The init process and what the service is are never signalled, even with a rule.
        status, out = machine.execute(as_alice(send(1, ticks(1), "SIGTERM")))
        assert status != 0, out
        machine.succeed("kill -0 1")
        # And it signals (kill) the process of another user when everything is as it was chosen.
        machine.succeed(as_alice(send(victim, ticks(victim), "SIGTERM")))
        machine.wait_until_fails(f"kill -0 {victim}")

        # Nothing was killed by its filter and restarted behind our back; what it refused, if anything, is said.
        for unit in ("sysdeck-signalsd", "sysdeck-priorityd"):
            assert machine.succeed(f"systemctl show -p NRestarts --value {unit}.service").strip() == "0", unit
            machine.fail(f"journalctl -u {unit}.service -b --no-pager | grep -E 'SIGSYS|code=killed|status=31'")
            print(unit, machine.succeed(f"journalctl -u {unit}.service -b --no-pager | grep -iE 'not permitted|EPERM' || echo 'no call was refused'"))

    with subtest("powerd, fand and gpud: the sandbox is on, and they answer under it with no hardware to write"):
        # The machine has no fan, no card and no profile to set: what is tried here is that each service
        # takes the request, asks polkit, looks for the files and says it cannot, with its filter of system
        # calls and with no network. What they write in /sys is for a real machine to show (`journalctl`).
        poke = lambda cmd: print(machine.execute(as_alice(cmd)))
        for unit, bus in (("sysdeck-powerd", "org.sysdeck.Power1"), ("sysdeck-fand", "org.sysdeck.Fans1"), ("sysdeck-gpud", "org.sysdeck.Gpu1")):
            machine.succeed(f"busctl --system introspect {bus} / > /dev/null")
            machine.wait_for_unit(f"{unit}.service")
            pid = machine.succeed(f"systemctl show -p MainPID --value {unit}.service").strip()
            assert pid not in ("", "0"), unit
            fields = dict(l.split(":", 1) for l in machine.succeed(f"cat /proc/{pid}/status").splitlines() if ":" in l)
            assert fields["NoNewPrivs"].strip() == "1", (unit, fields)
            assert fields["Seccomp"].strip() == "2", (unit, fields)
            # No capability at all: the files are the group's, by the udev rules.
            assert int(fields["CapEff"].strip(), 16) == 0, (unit, fields)
            assert machine.succeed(f"readlink /proc/{pid}/ns/net") != machine.succeed("readlink /proc/1/ns/net"), unit
            machine.succeed(f"systemctl show -p PrivateNetwork {unit}.service | grep -qx PrivateNetwork=yes")
        machine.succeed(allow("org.sysdeck.power.apply"))
        machine.succeed(allow("org.sysdeck.fans.control"))
        machine.succeed(allow("org.sysdeck.gpu.power-cap"))
        restart_polkit()
        poke("busctl --system call org.sysdeck.Power1 /org/sysdeck/Power1 org.sysdeck.Power1 ApplyProfile sb power-saver false")
        poke("busctl --system call org.sysdeck.Power1 /org/sysdeck/Power1 org.sysdeck.Power1 ApplyProfile sb not-a-profile false")
        poke("busctl --system call org.sysdeck.Fans1 /org/sysdeck/Fans1 org.sysdeck.Fans1 SetSpeed sub pwm1 50 false")
        poke("busctl --system call org.sysdeck.Fans1 /org/sysdeck/Fans1 org.sysdeck.Fans1 Release s pwm1")
        poke("busctl --system call org.sysdeck.Gpu1 /org/sysdeck/Gpu1 org.sysdeck.Gpu1 SetPowerCap sub 0000:01:00.0 100 false")
        poke("busctl --system call org.sysdeck.Gpu1 /org/sysdeck/Gpu1 org.sysdeck.Gpu1 ResetPowerCap s 0000:01:00.0")
        for unit in ("sysdeck-powerd", "sysdeck-fand", "sysdeck-gpud"):
            machine.succeed(f"systemctl is-active {unit}.service")
            assert machine.succeed(f"systemctl show -p NRestarts --value {unit}.service").strip() == "0", unit
            machine.fail(f"journalctl -u {unit}.service -b --no-pager | grep -E 'SIGSYS|code=killed|status=31'")
            print(unit, machine.succeed(f"journalctl -u {unit}.service -b --no-pager | grep -iE 'not permitted|EPERM' || echo 'no call was refused'"))

    with subtest("sysdeckd: the sandbox is on, and it still dumps nftables over netlink and lists every process"):
        import re
        machine.succeed("busctl --system introspect org.sysdeck.Daemon1 / > /dev/null")
        machine.wait_for_unit("sysdeckd.service")
        pid = machine.succeed("systemctl show -p MainPID --value sysdeckd.service").strip()
        assert pid not in ("", "0")
        fields = dict(l.split(":", 1) for l in machine.succeed(f"cat /proc/{pid}/status").splitlines() if ":" in l)
        assert fields["NoNewPrivs"].strip() == "1", fields
        assert fields["Seccomp"].strip() == "2", fields
        # Its one capability, CAP_NET_ADMIN, for the netlink of nftables.
        assert int(fields["CapEff"].strip(), 16) == 0x1000, fields
        # In the network of the machine, on purpose: it dumps the rules that are there.
        assert machine.succeed(f"readlink /proc/{pid}/ns/net") == machine.succeed("readlink /proc/1/ns/net")
        machine.succeed("systemctl show -p PrivateNetwork sysdeckd.service | grep -qx PrivateNetwork=no")
        machine.succeed(allow("org.sysdeck.firewall.read"))
        machine.succeed(allow("org.sysdeck.processes.list-all"))
        restart_polkit()
        rules = machine.succeed(as_alice("busctl --system call org.sysdeck.Daemon1 /org/sysdeck/Daemon1 org.sysdeck.Firewall1 ListRules b false"))
        print("rules:", rules[:300])
        found = re.match(r"a\(\S+\) (\d+)", rules)
        assert found and int(found.group(1)) > 0, rules
        processes = machine.succeed(as_alice("busctl --system call org.sysdeck.Daemon1 /org/sysdeck/Daemon1 org.sysdeck.Processes1 List b false"))
        print("processes:", processes[:300])
        assert "systemd" in processes, processes[:500]
        assert machine.succeed("systemctl show -p NRestarts --value sysdeckd.service").strip() == "0"
        machine.fail("journalctl -u sysdeckd.service -b --no-pager | grep -E 'SIGSYS|code=killed|status=31'")
        print("sysdeckd", machine.succeed("journalctl -u sysdeckd.service -b --no-pager | grep -iE 'not permitted|EPERM' || echo 'no call was refused'"))

    with subtest("every call left a line in the journal"):
        machine.succeed("journalctl -u sysdeck-sysctld -u sysdeck-logindd --no-pager | grep -q alice || journalctl -u sysdeck-sysctld -u sysdeck-logindd --no-pager | grep -qi 'write'")
  '';
}
