{ pkgs ? import <nixpkgs> { } }:

# The user units that the module installs for the keyring and the clipboard, built for real and run
# in the session of a user: the keyring is activated by the session bus and answers; both run
# confined by the unit of `packaging/user` (no effective capability, no new privileges, a closed list of system
# calls, only local sockets), which is read from the running process and not only from the file. The
# clipboard needs the compositor of sysdeck, which a machine without one does not have: it must end
# by itself, with an error, and never because the filter of system calls killed it.
#   nix-build nix/tests/session-units.nix
pkgs.testers.runNixOSTest {
  name = "sysdeck-session-units";

  nodes.machine = { config, pkgs, ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck = {
      enable = true;
      keyring.enable = true;
      clipboard.enable = true;
    };
    users.users.alice = { isNormalUser = true; uid = 1000; };
    security.polkit.enable = true;
    # A session of logind for alice, as a login would make it (the user manager and the session bus).
    systemd.services.session = {
      wantedBy = [ "multi-user.target" ];
      after = [ "systemd-user-sessions.service" ];
      environment.XDG_SESSION_TYPE = "wayland";
      serviceConfig = {
        User = "alice";
        PAMName = "login";
        ExecStart = "${pkgs.coreutils}/bin/sleep infinity";
      };
    };
    environment.systemPackages = [ pkgs.python3 ];
    virtualisation.memorySize = 2048;
  };

  testScript = ''
    import shlex
    ENV = "XDG_RUNTIME_DIR=/run/user/1000"
    alice = lambda cmd: machine.succeed("su alice -s /run/current-system/sw/bin/bash -c " + shlex.quote(f"{ENV} {cmd}"))
    alice_status = lambda cmd: machine.execute("su alice -s /run/current-system/sw/bin/bash -c " + shlex.quote(f"{ENV} {cmd} 2>&1"))

    # Each part is tried and the failures are told together at the end, so one finding does not hide
    # the others.
    failures = []

    def attempt(name, body):
        try:
            body()
            print(f"PASS {name}")
        except Exception as error:
            print(f"FAIL {name}: {str(error)[:600]}")
            failures.append(name)

    machine.wait_for_unit("multi-user.target")
    machine.wait_until_succeeds("loginctl list-sessions | grep -q alice", timeout=60)
    machine.wait_for_unit("user@1000.service")

    def units_are_the_packaging():
        for unit in ("sysdeck-keyringd", "sysdeck-clipboardd"):
            text = alice(f"systemctl --user cat {unit}.service")
            assert "/nix/store/" in text and f"/bin/{unit}" in text, text
            assert "@BINDIR@" not in text, text
            for line in ("NoNewPrivileges=true", "RestrictAddressFamilies=AF_UNIX", "MemoryDenyWriteExecute=true"):
                assert line in text, (unit, line)

    def confined(unit):
        pid = alice(f"systemctl --user show -p MainPID --value {unit}.service").strip()
        assert pid not in ("", "0"), f"{unit} is not running"
        status = machine.succeed(f"cat /proc/{pid}/status")
        fields = dict(line.split(":", 1) for line in status.splitlines() if ":" in line)
        assert fields["NoNewPrivs"].strip() == "1", status
        assert int(fields["CapEff"].strip(), 16) == 0, status
        assert fields["Seccomp"].strip() == "2", status
        assert "0 0" in machine.succeed(f"awk '/Max core file size/ {{print $5, $6}}' /proc/{pid}/limits")
        # Only local sockets, enforced by the filter of system calls that was just seen.
        families = alice(f"systemctl --user show -p RestrictAddressFamilies --value {unit}.service").strip()
        assert families == "AF_UNIX", families

    def keyring_runs_confined():
        # Only the programs of sysdeck may call it, told by their name and by being root's.
        machine.succeed("mkdir -p /opt/owner && chmod 755 /opt/owner && install -m755 $(readlink -f $(command -v busctl)) /opt/owner/sysdeck")
        out = alice("/opt/owner/sysdeck --user call org.sysdeck.Keyring1 /org/sysdeck/Keyring1 org.sysdeck.Keyring1 Status").strip()
        assert out == "bb false false", out
        machine.succeed("systemctl --user -M alice@ is-active sysdeck-keyringd.service")
        confined("sysdeck-keyringd")
        env = alice("systemctl --user show -p Environment --value sysdeck-keyringd.service")
        assert "SYSDECK_KEYRING_IDLE_MINUTES=15" in env, env

    def clipboard_runs_confined_or_ends_by_itself():
        # It needs the compositor of sysdeck, which this machine does not have: it may end with an
        # error of its own, but never killed by its filter of system calls.
        alice_status("systemctl --user start sysdeck-clipboardd.service")
        machine.sleep(2)
        result = alice("systemctl --user show -p Result,ExecMainStatus,ExecMainCode sysdeck-clipboardd.service")
        journal = machine.succeed("journalctl _UID=1000 -u user@1000.service --no-pager | grep -i clipboardd || true")
        print(result, journal)
        assert "status=218" not in journal and "CAPABILITIES" not in journal, journal
        assert "SIGSYS" not in journal and "core-dump" not in journal, journal
        # Its door was made, before it confined itself, in the folder that systemd made for it.
        said = machine.succeed("journalctl _UID=1000 --no-pager | grep -F 'sysdeck-clipboardd: the owners come in at' || true")
        assert "/run/user/1000/sysdeck-clipboard/door.sock" in said, said

    def clipboard_probe_is_a_unit_of_the_session():
        # The clipboard lives in a namespace of its own, so the probe that reads /proc is a unit of
        # the user manager behind a socket that only the user can open, and it works for the clipboard.
        assert alice("systemctl --user is-active sysdeck-owners-clipboardd.socket").strip() == "active"
        sock = "/run/user/1000/sysdeck-owners/clipboardd.sock"
        assert machine.succeed(f"stat -c '%a %U' {sock}").strip() == "600 alice"
        assert machine.succeed("stat -c %a /run/user/1000/sysdeck-owners").strip() == "700"
        text = alice("systemctl --user cat sysdeck-clipboardd.service")
        for line in ("ProtectSystem=strict", "ProtectHome=read-only", "PrivateTmp=true", "Requires=sysdeck-owners-clipboardd.socket", "RuntimeDirectory=sysdeck-clipboard", "RuntimeDirectoryMode=0700"):
            assert line in text, (line, text)
        probe = alice("systemctl --user cat sysdeck-owners-clipboardd@.service")
        assert "/nix/store/" in probe and "--client sysdeck-clipboardd 0 sysdeck sysdeck-window" in probe, probe
        assert "@BINDIR@" not in probe, probe
        closed = [l for l in probe.splitlines() if l.startswith(("Protect", "Private", "ReadWritePaths", "ReadOnlyPaths", "InaccessiblePaths"))]
        assert not closed, f"the probe must see /proc as the user does: {closed}"
        # The clipboard connected to it when it started (a connection is a process of the unit), and was
        # not refused; a program that is not the clipboard is closed on.
        said = alice(
            "python3 -c \"import socket; s=socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET); "
            "s.connect('" + sock + "'); s.settimeout(10); print(len(s.recv(16)))\""
        ).strip()
        assert said == "0", said
        machine.wait_until_succeeds("journalctl _UID=1000 --no-pager | grep -q 'refused, the other end is not sysdeck-clipboardd'", timeout=30)
        journal = machine.succeed("journalctl _UID=1000 --no-pager")
        # Without a compositor the clipboard ends with a failure at once (`lasting.rs`), so its own
        # connection can find it gone ("could not be told"): what is counted is the programs that were
        # looked at and found not to be of sysdeck, and the only one is the stranger.
        refused = journal.count("refused, the other end is not sysdeck-clipboardd: /")
        assert refused == 1, f"only the stranger is refused, not the clipboard: {refused}"
        assert "python3" in journal.split("refused, the other end is not sysdeck-clipboardd: /")[1].split("\n")[0], journal
        started = journal.count("tells which program calls the clipboard (one connection)")
        assert started >= 2, f"the clipboard and the stranger each had a connection: {started}"

    def keyring_probes_are_units_of_the_session():
        # The keyring lives in a namespace of its own: the two probes that read /proc (the owners, and
        # the programs of the Secret Service, which waits longer for it) are units of the user manager
        # behind sockets that only the user can open, and each works for the keyring alone.
        text = alice("systemctl --user cat sysdeck-keyringd.service")
        for line in ("ProtectSystem=strict", "ProtectHome=read-only", "PrivateTmp=true", "StateDirectory=sysdeck/keyring"):
            assert line in text, (line, text)
        assert "Requires=sysdeck-owners-keyringd.socket sysdeck-owners-keyringd-programs.socket" in text, text
        for name, names in (("keyringd", "sysdeck sysdeck-window sysdeck-keyring-login sysdeck-keyring-search"), ("keyringd-programs", "")):
            assert alice(f"systemctl --user is-active sysdeck-owners-{name}.socket").strip() == "active"
            sock = f"/run/user/1000/sysdeck-owners/{name}.sock"
            assert machine.succeed(f"stat -c '%a %U' {sock}").strip() == "600 alice"
            probe = alice(f"systemctl --user cat sysdeck-owners-{name}@.service")
            assert "/nix/store/" in probe and f"--client sysdeck-keyringd 0 {names}".strip() in probe, probe
            assert "@BINDIR@" not in probe, probe
            closed = [l for l in probe.splitlines() if l.startswith(("Protect", "Private", "ReadWritePaths", "ReadOnlyPaths", "InaccessiblePaths"))]
            assert not closed, f"the probe must see /proc as the user does: {closed}"

    attempt("the units are the ones of the packaging", units_are_the_packaging)
    attempt("the keyring is activated by the session bus and runs confined", keyring_runs_confined)
    attempt("the clipboard starts confined and ends by itself without a compositor", clipboard_runs_confined_or_ends_by_itself)
    attempt("the probe of the clipboard is a unit of the session that serves only the clipboard", clipboard_probe_is_a_unit_of_the_session)
    attempt("the probes of the keyring are units of the session", keyring_probes_are_units_of_the_session)

    if failures:
        print(machine.succeed("journalctl _UID=1000 -u user@1000.service --no-pager | grep -i 'capabilit' || true"))
    assert not failures, failures
  '';
}
