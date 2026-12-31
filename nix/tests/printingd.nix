{ pkgs ? import <nixpkgs> { }
  # Where the owner of these tests is: a folder with `door-call`, shared with the virtual machine,
  # built in the shell of the repository with `cargo build --release -p sysdeck-core --example
  # door-call` and copied there (it comes in at the door of the service as `/opt/owner/sysdeck`).
  # The folder is outside the store, so the test is run with its `driver`, outside the sandbox:
  #   nix build --impure -o /tmp/printingd-driver --expr \
  #     '(import ./nix/tests/printingd.nix { }).driver'
  #   /tmp/printingd-driver/bin/nixos-test-driver
, binDir ? "/home/sincorchetes/Projects/sysdeck-vmbin"
}:

# `sysdeck-printingd` against a real cupsd, in the session of a user: the unit of `packaging/user`
# confined as it says, the owners-only methods at its door, the subscription `dbus:` that cupsd
# keeps for it, and that the notifier wakes it up (the pace of a quiet service is 60 s, so a signal
# that comes in seconds did not come from the clock), also after cupsd is restarted. A queue on
# `file:///dev/null` stands for a printer.
pkgs.testers.runNixOSTest {
  name = "sysdeck-printingd";

  nodes.machine = { config, pkgs, ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck = {
      enable = true;
      printing = { enable = true; discovery.enable = false; };
    };
    services.printing.extraFilesConf = "FileDevice Yes";
    users.users.alice = { isNormalUser = true; uid = 1000; };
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
    environment.etc."subscriptions.test".text = ''
      {
        NAME "the subscriptions of cupsd"
        OPERATION Get-Subscriptions
        GROUP operation-attributes-tag
        ATTR charset attributes-charset utf-8
        ATTR language attributes-natural-language en
        ATTR uri printer-uri ipp://localhost/
        ATTR name requesting-user-name root
      }
    '';
    environment.systemPackages = [ pkgs.glib ];
    virtualisation.memorySize = 2048;
    virtualisation.sharedDirectories.bin = { source = binDir; target = "/mnt/bin"; };
  };

  testScript = ''
    import re
    import shlex
    ENV = "XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus"
    alice = lambda cmd: machine.succeed("su alice -s /run/current-system/sw/bin/bash -c " + shlex.quote(f"export {ENV}; {cmd}"))
    alice_status = lambda cmd: machine.execute("su alice -s /run/current-system/sw/bin/bash -c " + shlex.quote(f"export {ENV}; {cmd} 2>&1"))

    # The program the service lets in at its door as one of sysdeck: its name and being root's decide
    # it. It makes one call, as `busctl call` would.
    OWNER = "/opt/owner/sysdeck"
    CALL = f"{OWNER} --user call org.sysdeck.Printing1 /org/sysdeck/Printing1 org.sysdeck.Printing1"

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

    def subscriptions():
        return machine.succeed("ipptool -tv ipp://localhost/ /etc/subscriptions.test || true")

    def signals_after(action, name):
        """Runs `action` while a monitor listens, and waits for a signal for at most 15 s."""
        log = f"/tmp/{name}.log"
        alice(f"rm -f {log}; systemd-run --user --unit=monitor-{name} sh -c \"timeout 20 busctl --user monitor --match 'type=signal,interface=org.sysdeck.Printing1' > {log} 2>&1\"; sleep 1")
        action()
        try:
            machine.wait_until_succeeds(f"grep -q JobsChanged {log}", timeout=15)
        except Exception:
            print(machine.succeed(f"cat {log} || true"))
            raise

    machine.wait_for_unit("multi-user.target")
    # cupsd starts when something asks it, by its socket.
    machine.wait_for_unit("cups.socket")
    machine.succeed("lpstat -r")
    machine.wait_until_succeeds("loginctl list-sessions | grep -q alice", timeout=60)
    machine.wait_for_unit("user@1000.service")
    machine.succeed("mkdir -p /opt/owner /opt/other && chmod 755 /opt/owner /opt/other && install -m755 /mnt/bin/door-call " + OWNER)
    # The same program under a name that is not one of sysdeck: the door does not let it in.
    machine.succeed("install -m755 /mnt/bin/door-call /opt/other/caller")
    machine.succeed("lpadmin -p vm -E -v file:///dev/null -m drv:///sample.drv/generic.ppd")
    machine.succeed("lpadmin -d vm")

    def the_unit_is_the_packaging():
        text = alice("systemctl --user cat sysdeck-printingd.service")
        assert "/nix/store/" in text and "/bin/sysdeck-printingd" in text and "@BINDIR@" not in text, text
        for line in ("NoNewPrivileges=true", "RestrictAddressFamilies=AF_UNIX", "MemoryDenyWriteExecute=true"):
            assert line in text, line
        wanted = alice("systemctl --user show -p WantedBy --value sysdeck-printingd.service")
        assert "graphical-session.target" in wanted, wanted
        # It lives in a namespace of its own, so the probe that reads /proc is a unit of the user manager
        # behind a socket that only the user can open, and it works for this service alone.
        for line in ("ProtectSystem=strict", "ProtectHome=read-only", "PrivateTmp=true", "Requires=sysdeck-owners-printingd.socket", "RuntimeDirectory=sysdeck-printing", "RuntimeDirectoryMode=0700"):
            assert line in text, (line, text)
        assert alice("systemctl --user is-active sysdeck-owners-printingd.socket").strip() == "active"
        sock = "/run/user/1000/sysdeck-owners/printingd.sock"
        assert machine.succeed(f"stat -c '%a %U' {sock}").strip() == "600 alice"
        probe = alice("systemctl --user cat sysdeck-owners-printingd@.service")
        assert "/nix/store/" in probe and "--client sysdeck-printingd 0 sysdeck sysdeck-window sysdeck-bar sysdeck-printing-jobs" in probe, probe
        assert "@BINDIR@" not in probe, probe
        closed = [l for l in probe.splitlines() if l.startswith(("Protect", "Private", "ReadWritePaths", "ReadOnlyPaths", "InaccessiblePaths"))]
        assert not closed, f"the probe must see /proc as the user does: {closed}"

    def it_starts_confined_and_reads_cups():
        alice("systemctl --user start sysdeck-printingd.service")
        pid = alice("systemctl --user show -p MainPID --value sysdeck-printingd.service").strip()
        assert pid not in ("", "0"), "it is not running"
        fields = dict(l.split(":", 1) for l in machine.succeed(f"cat /proc/{pid}/status").splitlines() if ":" in l)
        assert fields["NoNewPrivs"].strip() == "1" and int(fields["CapEff"].strip(), 16) == 0, fields
        assert fields["Seccomp"].strip() == "2", fields
        # The door is a folder of the user alone, made before the service confined itself.
        assert machine.succeed("stat -c %a /run/user/1000/sysdeck-printing").strip() == "700"
        journal = machine.succeed("journalctl _UID=1000 -u user@1000.service --no-pager | grep printingd || true")
        assert "the owners come in at /run/user/1000/sysdeck-printing/door.sock" in journal, journal
        # The answer comes from cupsd: Landlock, which writes nowhere, must not have shut the socket.
        printers = alice(f"{CALL} ListPrinters")
        assert '"vm"' in printers, printers
        # What the panel shows and pins of a printer, read from the service and not from cupsd:
        # the name, the default, the address of the device and the uuid cupsd gave it.
        details = alice(f"{CALL} ListPrinterDetails")
        assert '"vm"' in details and "file:///dev/null" in details and "urn:uuid:" in details, details

    def only_programs_of_sysdeck_may_ask():
        out = alice_status("busctl --user call org.sysdeck.Printing1 /org/sysdeck/Printing1 org.sysdeck.Printing1 Status")
        # On the bus every call is told that the owners come in at the door.
        assert out[0] != 0 and "door" in out[1], out
        # At the door, a program that is not one of sysdeck is not let in.
        out = alice_status("/opt/other/caller --user call org.sysdeck.Printing1 /org/sysdeck/Printing1 org.sysdeck.Printing1 Status")
        assert out[0] != 0, out
        assert alice(f"{CALL} Status").strip(), "an owner is refused"

    def cupsd_keeps_the_subscription():
        machine.wait_until_succeeds("ipptool -tv ipp://localhost/ /etc/subscriptions.test | grep -q 'dbus:'", timeout=30)
        text = subscriptions()
        for event in ("job-created", "job-state-changed", "printer-state-changed"):
            assert event in text, text

    def the_notifier_wakes_it_up():
        signals_after(lambda: machine.succeed("su alice -s /run/current-system/sw/bin/bash -c 'echo hi | lp -d vm'"), "first")

    def and_still_after_cupsd_restarts():
        machine.succeed("systemctl restart cups.service")
        machine.wait_until_succeeds("lpstat -r")
        machine.wait_until_succeeds("ipptool -tv ipp://localhost/ /etc/subscriptions.test | grep -q 'dbus:'", timeout=90)
        signals_after(lambda: machine.succeed("su alice -s /run/current-system/sw/bin/bash -c 'echo hi | lp -d vm'"), "second")
        journal = machine.succeed("journalctl _UID=1000 -u user@1000.service --no-pager | grep printingd || true")
        assert "the notifier of CUPS is not heard" not in journal, journal

    def the_actions_and_their_errors_are_the_ones_the_panel_expects():
        # What the panel sends and reads (`sysdeck-printing`, `queue.rs`), said by the real service:
        # a job that waits on a printer that is paused, asked at the door by the owner, which prints the
        # name of an error.
        machine.succeed("cupsdisable vm")
        machine.succeed("su alice -s /run/current-system/sw/bin/bash -c 'echo hi | lp -d vm'")
        gd = lambda method, *args: alice_status(f"{CALL} {method} " + ("sus " if args else "") + " ".join(args))
        def waiting():
            _, text = gd("ListJobs")
            return re.findall(r'\((\d+), "(urn:uuid:[^"]+)", "vm", "[^"]*", "(\w+)"', text)
        state_of = lambda job: ([r for r in waiting() if r[0] == job] or [(0, 0, "gone")])[0][2]
        found = []
        for _ in range(20):
            found = [row for row in waiting() if row[2] in ("pending", "held")]
            if found:
                break
            machine.sleep(1)
        assert found, gd("ListJobs")
        job, uuid, _ = max(found, key=lambda row: int(row[0]))  # the one just queued
        status, text = gd("Hold", "vm", job, "urn:uuid:not-this-one")
        assert status != 0 and "org.sysdeck.Printing1.Error.Changed" in text, text
        status, text = gd("Cancel", "vm", "99999", uuid)
        assert status != 0 and "org.sysdeck.Printing1.Error.Missing" in text, text
        assert gd("Hold", "vm", job, uuid)[0] == 0
        # The answer of an action is cupsd's; the list changes when the service has read it again
        # (it is woken at once and tells `JobsChanged`), so each state is waited for.
        def becomes(wanted):
            for _ in range(15):
                if state_of(job) == wanted:
                    return
                machine.sleep(1)
            raise AssertionError((wanted, state_of(job), gd("ListJobs")))
        becomes("held")
        assert gd("Release", "vm", job, uuid)[0] == 0
        becomes("pending")
        assert gd("Cancel", "vm", job, uuid)[0] == 0
        becomes("canceled")
        machine.succeed("cupsenable vm")

    def it_ends_by_itself_and_cancels_the_subscription():
        alice("systemctl --user stop sysdeck-printingd.service")
        text = subscriptions()
        assert "dbus:" not in text, text

    attempt("the unit is the one of the packaging", the_unit_is_the_packaging)
    attempt("it starts confined and reads cupsd", it_starts_confined_and_reads_cups)
    attempt("only the programs of sysdeck may ask", only_programs_of_sysdeck_may_ask)
    attempt("cupsd keeps a dbus: subscription for it", cupsd_keeps_the_subscription)
    attempt("the notifier wakes it up in seconds", the_notifier_wakes_it_up)
    attempt("and it still does after cupsd restarts", and_still_after_cupsd_restarts)
    attempt("the actions and their errors are the ones the panel expects", the_actions_and_their_errors_are_the_ones_the_panel_expects)
    attempt("it cancels its subscription when it stops", it_ends_by_itself_and_cancels_the_subscription)

    if failures:
        print(machine.succeed("journalctl _UID=1000 -u user@1000.service --no-pager | grep -i 'printingd' || true"))
    assert not failures, failures
  '';
}
