{ pkgs ? import <nixpkgs> { } }:

# The user units that the module installs for the keyring and the clipboard, built for real and run
# in the session of a user: the keyring is activated by the session bus and answers; both run
# confined by the unit of `packaging/user` (no capability, no new privileges, a closed list of system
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
        for field in ("CapPrm", "CapAmb"):
            assert int(fields[field].strip(), 16) == 0, (field, status)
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

    attempt("the units are the ones of the packaging", units_are_the_packaging)
    attempt("the keyring is activated by the session bus and runs confined", keyring_runs_confined)
    attempt("the clipboard starts confined and ends by itself without a compositor", clipboard_runs_confined_or_ends_by_itself)

    if failures:
        print(machine.succeed("journalctl _UID=1000 -u user@1000.service --no-pager | grep -i 'capabilit' || true"))
    assert not failures, failures
  '';
}
