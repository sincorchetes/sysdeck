{ pkgs ? import <nixpkgs> { }
  # Where the owner of these tests is: a folder with `door-call`, shared with the virtual machine,
  # built in the shell of the repository with `cargo build --release -p sysdeck-core --example
  # door-call` and copied there (it comes in at the door of the service as `/opt/owner/sysdeck`).
  # The folder is outside the store, so the test is run with its `driver`, outside the sandbox:
  #   nix build --impure -o /tmp/backups-watch-driver --expr \
  #     '(import ./nix/tests/backups-watch.nix { }).driver'
  #   /tmp/backups-watch-driver/bin/nixos-test-driver
, binDir ? "/home/sincorchetes/Projects/sysdeck-vmbin"
}:

# `sysdeck-backup-watch` in the session of a user, in front of the **real** service of the system
# (docs/design/backups.md, "State and alarms"): the unit of `packaging/user` confined as it says, the
# owners-only methods at its door, the one call it makes on the system bus, and the notices it tells
# when the records of the calendar say a backup is late or fails, each at most once in a day and with
# no name in it. The states are made by writing the records that the runs leave, and the notices are
# heard by a notification server of the test on the session bus. The bar itself is not here (it needs
# a compositor): what it reads is `Status`, which this tries.
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-watch";

  nodes.machine = { config, pkgs, ... }: {
    imports = [ ../module.nix ];
    services.lvm.enable = true;
    services.sysdeckd.backups = {
      enable = true;
      volumes = { "vg0/data" = "/data"; "vg0/home" = "/home"; };
    };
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
    # What `sysdeck-notifyd` is to the user, in the test: it keeps each notice that is told.
    environment.etc."fake-notify.py".text = ''
      import asyncio, json
      from dbus_next import BusType
      from dbus_next.aio import MessageBus
      from dbus_next.service import ServiceInterface, method


      class Notifications(ServiceInterface):
          def __init__(self):
              super().__init__("org.freedesktop.Notifications")

          @method()
          def Notify(self, app: "s", replaces: "u", icon: "s", summary: "s", body: "s", actions: "as", hints: "a{sv}", timeout: "i") -> "u":
              with open("/tmp/notices", "a") as notices:
                  notices.write(json.dumps([app, summary, body]) + "\n")
              return 1

          @method()
          def GetCapabilities(self) -> "as":
              return ["body"]


      async def main():
          bus = await MessageBus(bus_type=BusType.SESSION).connect()
          bus.export("/org/freedesktop/Notifications", Notifications())
          await bus.request_name("org.freedesktop.Notifications")
          await asyncio.get_event_loop().create_future()


      asyncio.run(main())
    '';
    environment.systemPackages = [
      pkgs.glib
      (pkgs.python3.withPackages (p: [ p.dbus-next ]))
    ];
    virtualisation.memorySize = 2048;
    virtualisation.sharedDirectories.bin = { source = binDir; target = "/mnt/bin"; };
  };

  testScript = ''
    import json
    import shlex

    ENV = "XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus"
    alice = lambda cmd: machine.succeed("su alice -s /run/current-system/sw/bin/bash -c " + shlex.quote(f"export {ENV}; {cmd}"))
    alice_status = lambda cmd: machine.execute("su alice -s /run/current-system/sw/bin/bash -c " + shlex.quote(f"export {ENV}; {cmd} 2>&1"))
    # The program the service lets in at its door as one of sysdeck: its name and being root's decide
    # it. It makes one call, as `busctl call` would.
    OWNER = "/opt/owner/sysdeck"
    STATUS = f"{OWNER} --user call org.sysdeck.BackupWatch1 /org/sysdeck/BackupWatch1 org.sysdeck.BackupWatch1 Status"
    HISTORY = "/var/lib/sysdeck-backup"
    H = 3600

    failures = []

    def attempt(name, body):
        try:
            body()
            print(f"PASS {name}")
        except Exception as error:
            print(f"FAIL {name}: {str(error)[:900]}")
            failures.append(name)

    def finding(key, value):
        print(f"FINDING {key}: {value}")

    def now():
        return int(machine.succeed("date +%s"))

    def record(volume, ok=None, failed=None, last=None, outcome="-", since=None):
        """What a run leaves for a volume, as the calendar reads it: `ok` and the like are seconds ago. It is
        the user's of the runs and its group reads it, which the service on the bus is in and is not that user."""
        at = now()
        ago = lambda s: "-" if s is None else str(at - s)
        text = f"state since={ago(since if since is not None else (ok or last))} ok={ago(ok)} failed={ago(failed)} last={ago(last)} outcome={outcome}\n"
        machine.succeed(f"mkdir -p {HISTORY} && printf '{text}' > {HISTORY}/{volume} && chown sysdeck-backup:sysdeck-backup {HISTORY}/{volume} && chmod 640 {HISTORY}/{volume}")

    def status():
        """What the service says: reachable, health, running, has an age, the age, the five counts and the maintenance."""
        out = alice(f"{STATUS}").split()
        assert out[0] == "b(ybbtuuuuuy)", out
        reachable, health, running, has_age, age, sources, late, failing, offline, never, maintenance = out[1:]
        return {
            "reachable": reachable == "true", "health": int(health), "running": running == "true",
            "age": int(age) if has_age == "true" else None, "sources": int(sources), "late": int(late),
            "failing": int(failing), "offline": int(offline), "never": int(never), "maintenance": int(maintenance),
        }

    def asks_again():
        """A fresh reading: the service of the system keeps a summary for five seconds."""
        machine.sleep(6)
        alice("systemctl --user restart sysdeck-backup-watch.service")
        machine.wait_until_succeeds(f"su alice -s /run/current-system/sw/bin/bash -c {shlex.quote(f'export {ENV}; {STATUS} > /dev/null')}", timeout=60)

    def notices():
        text = machine.succeed("cat /tmp/notices 2>/dev/null || true")
        return [json.loads(line) for line in text.splitlines()]

    machine.wait_for_unit("multi-user.target")
    machine.wait_until_succeeds("loginctl list-sessions | grep -q alice", timeout=60)
    machine.wait_for_unit("user@1000.service")
    machine.succeed("mkdir -p /opt/owner /opt/other && chmod 755 /opt/owner /opt/other && install -m755 /mnt/bin/door-call " + OWNER)
    # The same program under a name that is not one of sysdeck: the door does not let it in.
    machine.succeed("install -m755 /mnt/bin/door-call /opt/other/caller")
    machine.succeed("rm -f /tmp/notices; touch /tmp/notices; chown alice /tmp/notices")
    alice("systemd-run --user --unit=fake-notify python3 /etc/fake-notify.py")
    machine.wait_until_succeeds(f"su alice -s /run/current-system/sw/bin/bash -c {shlex.quote(f'export {ENV}; busctl --user list | grep -q org.freedesktop.Notifications')}", timeout=30)

    def the_unit_is_the_packaging():
        text = alice("systemctl --user cat sysdeck-backup-watch.service")
        assert "/nix/store/" in text and "/bin/sysdeck-backup-watch" in text and "@BINDIR@" not in text, text
        for line in ("NoNewPrivileges=true", "RestrictAddressFamilies=AF_UNIX", "MemoryDenyWriteExecute=true"):
            assert line in text, line
        wanted = alice("systemctl --user show -p WantedBy --value sysdeck-backup-watch.service")
        assert "graphical-session.target" in wanted, wanted
        # It lives in a namespace of its own, so the probe that reads /proc is a unit of the user manager
        # behind a socket that only the user can open, and it works for this service alone.
        for line in ("ProtectSystem=strict", "ProtectHome=read-only", "PrivateTmp=true", "StateDirectory=sysdeck", "StateDirectoryMode=0700", "Requires=sysdeck-owners-backup-watch.socket"):
            assert line in text, (line, text)
        assert alice("systemctl --user is-active sysdeck-owners-backup-watch.socket").strip() == "active"
        sock = "/run/user/1000/sysdeck-owners/backup-watch.sock"
        assert machine.succeed(f"stat -c '%a %U' {sock}").strip() == "600 alice"
        probe = alice("systemctl --user cat sysdeck-owners-backup-watch@.service")
        assert "/nix/store/" in probe and "--client sysdeck-backup-watch 0 sysdeck sysdeck-window sysdeck-bar" in probe, probe
        assert "@BINDIR@" not in probe, probe
        closed = [l for l in probe.splitlines() if l.startswith(("Protect", "Private", "ReadWritePaths", "ReadOnlyPaths", "InaccessiblePaths"))]
        assert not closed, f"the probe must see /proc as the user does: {closed}"
    attempt("1. the unit is the packaging, with the folder of the programs filled in", the_unit_is_the_packaging)

    def it_starts_confined_and_writes_only_its_folder():
        record("vg0~data", ok=2 * H, last=2 * H, outcome="done")
        record("vg0~home", ok=5 * H, last=5 * H, outcome="done")
        alice("systemctl --user start sysdeck-backup-watch.service")
        machine.wait_until_succeeds(f"su alice -s /run/current-system/sw/bin/bash -c {shlex.quote(f'export {ENV}; {STATUS} > /dev/null')}", timeout=60)
        pid = alice("systemctl --user show -p MainPID --value sysdeck-backup-watch.service").strip()
        assert pid not in ("", "0"), "it is not running"
        fields = dict(l.split(":", 1) for l in machine.succeed(f"cat /proc/{pid}/status").splitlines() if ":" in l)
        assert fields["NoNewPrivs"].strip() == "1" and int(fields["CapEff"].strip(), 16) == 0, fields
        assert fields["Seccomp"].strip() == "2", fields
        journal = machine.succeed("journalctl _UID=1000 --no-pager | grep sysdeck-backup-watch || true")
        finding("confined", [l for l in journal.splitlines() if "write" in l][-1:])
        assert "it can write only in its own folder" in journal, journal
        # The door is a folder of the user alone, made before the service confined itself.
        assert "the owners come in at /run/user/1000/sysdeck-backup-watch/door.sock" in journal, journal
        assert machine.succeed("stat -c %a /run/user/1000/sysdeck-backup-watch").strip() == "700"
        folder = machine.succeed("stat -c '%a %U' /home/alice/.local/state/sysdeck").strip()
        assert folder == "700 alice", folder
    attempt("2. it starts confined, reads the real service, and has a folder of its own that only it enters", it_starts_confined_and_writes_only_its_folder)

    def only_programs_of_sysdeck_may_ask():
        out = alice_status("busctl --user call org.sysdeck.BackupWatch1 /org/sysdeck/BackupWatch1 org.sysdeck.BackupWatch1 Status")
        # On the bus every call is told that the owners come in at the door.
        assert out[0] != 0 and "door" in out[1], out
        # At the door, a program that is not one of sysdeck is not let in.
        out = alice_status("/opt/other/caller --user call org.sysdeck.BackupWatch1 /org/sysdeck/BackupWatch1 org.sysdeck.BackupWatch1 Status")
        assert out[0] != 0, out
        assert alice(STATUS).strip(), "an owner is refused"
    attempt("3. only the programs of sysdeck may ask it", only_programs_of_sysdeck_may_ask)

    def it_says_how_they_stand_from_the_records():
        said = status()
        finding("fine", said)
        # The oldest good copy is the one of five hours ago, and nothing is late, away or failing.
        assert said["reachable"] and said["health"] == 1 and not said["running"], said
        assert said["sources"] == 2 and said["late"] == 0 and said["failing"] == 0 and said["never"] == 0, said
        assert said["age"] is not None and 5 * H <= said["age"] <= 5 * H + 120, said
        assert notices() == [], "all is well and nothing is told"
    attempt("4. the summary is the one of the calendar, and all being well nothing is told", it_says_how_they_stand_from_the_records)

    def it_asks_only_summary_of_the_system():
        machine.succeed("rm -f /tmp/system-bus.log; systemd-run --unit=system-monitor -p RuntimeMaxSec=25 -p StandardOutput=file:/tmp/system-bus.log -p StandardError=file:/tmp/system-bus.log busctl --system monitor --match 'type=method_call,destination=org.sysdeck.Backups1'; sleep 1")
        asks_again()
        machine.sleep(3)
        log = machine.succeed("cat /tmp/system-bus.log")
        members = sorted({w.split("=", 1)[1] for l in log.splitlines() for w in l.split() if w.startswith("Member=")} - {"Hello"})
        finding("the-calls-it-makes-on-the-system-bus", members)
        assert members == ["Summary"], (members, log)
    attempt("5. on the system bus it calls Summary and nothing else", it_asks_only_summary_of_the_system)

    def a_late_backup_is_told_once_and_says_no_name():
        record("vg0~data", ok=60 * H, last=60 * H, outcome="done")
        asks_again()
        said = status()
        finding("late", said)
        assert said["health"] == 2 and said["late"] == 1 and said["failing"] == 0, said
        machine.wait_until_succeeds("grep -q 'Backup late' /tmp/notices", timeout=30)
        told = notices()
        assert len(told) == 1, told
        app, title, body = told[0]
        assert (app, title) == ("sysdeck-backup-watch", "Backup late") and "A backup is late" in body and "hours old" in body, told
        assert "vg0" not in body and "data" not in body, "a name is in the notice"
        kept = machine.succeed("cat /home/alice/.local/state/sysdeck/told; stat -c '%a' /home/alice/.local/state/sysdeck/told")
        assert kept.startswith("late ") and kept.strip().endswith("600"), kept
        # Asked again, and again after the service starts anew, it tells nothing within the day.
        asks_again()
        asks_again()
        assert len(notices()) == 1, notices()
    attempt("6. a late backup is told once, with no name, and not again within the day, also after a restart", a_late_backup_is_told_once_and_says_no_name)

    def a_failure_is_told_apart_and_has_its_own_day():
        record("vg0~home", ok=5 * H, failed=H, last=H, outcome="failed")
        asks_again()
        said = status()
        finding("failing", said)
        assert said["health"] == 3 and said["failing"] == 1 and said["late"] == 1, said
        machine.wait_until_succeeds("grep -q 'Backup problem' /tmp/notices", timeout=30)
        titles = [n[1] for n in notices()]
        assert titles == ["Backup late", "Backup problem"], titles
        body = notices()[1][2]
        assert body.startswith("A backup failed") and "vg0" not in body, body
        kept = machine.succeed("cat /home/alice/.local/state/sysdeck/told")
        assert "failing " in kept and "late " in kept, kept
    attempt("7. a backup that fails is told apart, once, with its own day", a_failure_is_told_apart_and_has_its_own_day)

    def a_service_of_the_system_that_does_not_answer_is_not_known_and_is_found_again():
        machine.succeed("mkdir -p /run/systemd/system/sysdeck-backupd.service.d && printf '[Service]\nExecStart=\nExecStart=/run/current-system/sw/bin/false\n' > /run/systemd/system/sysdeck-backupd.service.d/broken.conf && systemctl daemon-reload && systemctl stop sysdeck-backupd.service")
        machine.sleep(6)
        alice("systemctl --user restart sysdeck-backup-watch.service")
        machine.wait_until_succeeds(f"su alice -s /run/current-system/sw/bin/bash -c {shlex.quote(f'export {ENV}; {STATUS} > /dev/null')}", timeout=60)
        said = status()
        for _ in range(20):
            if not said["reachable"]:
                break
            machine.sleep(2)
            said = status()
        finding("not-known", said)
        assert not said["reachable"], said
        machine.succeed("rm -r /run/systemd/system/sysdeck-backupd.service.d && systemctl daemon-reload")
        asks_again()
        assert status()["reachable"], "it did not find the service again"
    attempt("8. a service of the system that does not answer is not known, and is found again", a_service_of_the_system_that_does_not_answer_is_not_known_and_is_found_again)

    MAINTAINED = "/var/lib/sysdeck-backup-maintain/last"

    def maintained(how, check="-", restore="-", text=None, ago=0):
        """What the round of maintenance leaves: a line in the folder of its unit, readable by all."""
        line = text if text is not None else f"maintained at={now() - ago} how={how} check={check} restore={restore}\n"
        machine.succeed(f"mkdir -p /var/lib/sysdeck-backup-maintain && chmod 755 /var/lib/sysdeck-backup-maintain && printf '{line}' > {MAINTAINED} && chmod 644 {MAINTAINED}")

    def the_maintenance_reaches_the_user():
        # Every source has copied, so that what is seen is the maintenance's.
        record("vg0~data", ok=2 * H, last=2 * H, outcome="done")
        record("vg0~home", ok=5 * H, last=5 * H, outcome="done")
        before = len(notices())
        asks_again()
        said = status()
        assert said["health"] == 1 and said["maintenance"] == 0, said
        # A round that found the data bad: an error with no source failing, told apart, once, no name.
        maintained("attention", check="failed")
        asks_again()
        said = status()
        finding("maintenance-failed", said)
        assert said["health"] == 3 and said["maintenance"] == 3 and said["failing"] == 0, said
        machine.wait_until_succeeds("grep -q 'Backup check problem' /tmp/notices", timeout=30)
        told = notices()[before:]
        assert [n[1] for n in told] == ["Backup check problem"], told
        assert "may not be restorable" in told[0][2] and "vg0" not in told[0][2], told
        assert "integrity " in machine.succeed("cat /home/alice/.local/state/sysdeck/told")
        asks_again()
        asks_again()
        assert len(notices()) == before + 1, "told once within the day, also after a restart"
        # A round that was cut is a warning of the bar and is not told.
        maintained("interrupted")
        asks_again()
        said = status()
        assert said["health"] == 2 and said["maintenance"] == 2 and said["late"] == 0, said
        assert len(notices()) == before + 1, "a cable that was pulled is not damage"
        # A round that was held back says nothing, and one that went well says that all is well.
        maintained("later")
        asks_again()
        said = status()
        assert said["health"] == 1 and said["maintenance"] == 0, said
        maintained("well", check="ok", restore="ok")
        asks_again()
        said = status()
        assert said["health"] == 1 and said["maintenance"] == 1, said
        # What was left and cannot be read is a failure, and is not a way to put text on the bus.
        maintained("x", text="not a record, /etc/shadow\\n")
        asks_again()
        said = status()
        assert said["health"] == 3 and said["maintenance"] == 3, said
        machine.succeed(f"rm -f {MAINTAINED}")
    attempt("9. the word of the maintenance: a check that found the data bad is told once and an error, a cut round is a warning and not told", the_maintenance_reaches_the_user)

    PIN = "/etc/sysdeck/backup-repository-pin"
    D = 24 * H

    def a_maintenance_that_stopped_is_told_once_and_a_warning():
        record("vg0~data", ok=2 * H, last=2 * H, outcome="done")
        record("vg0~home", ok=5 * H, last=5 * H, outcome="done")
        machine.succeed(f"rm -f {MAINTAINED} {PIN}")
        before = len(notices())
        # Nothing was ever set up (no round, no pin): nothing is expected.
        asks_again()
        assert status()["maintenance"] == 0 and status()["health"] == 1, status()
        # The repository was pinned three weeks ago and no round ever came: the timer never ran.
        machine.succeed(f"mkdir -p /etc/sysdeck && echo aaaa > {PIN} && touch -d '21 days ago' {PIN}")
        asks_again()
        said = status()
        finding("maintenance-stale", said)
        assert said["maintenance"] == 4 and said["health"] == 2 and said["failing"] == 0, said
        machine.wait_until_succeeds("grep -q 'Backup checks stopped' /tmp/notices", timeout=30)
        told = notices()[before:]
        assert [n[1] for n in told] == ["Backup checks stopped"], told
        assert "two weeks" in told[0][2] and "vg0" not in told[0][2], told
        assert "stale " in machine.succeed("cat /home/alice/.local/state/sysdeck/told")
        asks_again()
        assert len(notices()) == before + 1, "told once within the day"
        # A repository that was set up yesterday is not late for a round that has not come.
        machine.succeed(f"touch -d '1 day ago' {PIN}")
        asks_again()
        assert status()["maintenance"] == 0, status()
        # A round that went well three weeks ago is as stopped as none.
        maintained("well", check="ok", restore="ok", ago=21 * D)
        asks_again()
        assert status()["maintenance"] == 4, status()
        # One of this week is not, and a failed one is never hidden by its age.
        maintained("well", check="ok", restore="ok", ago=6 * D)
        asks_again()
        assert status()["maintenance"] == 1 and status()["health"] == 1, status()
        maintained("attention", check="failed", ago=60 * D)
        asks_again()
        said = status()
        assert said["maintenance"] == 3 and said["health"] == 3, said
        machine.succeed(f"rm -f {MAINTAINED} {PIN}")
    attempt("10. the maintenance that stopped: counted from the pin when no round ran, told once, a warning, and never in the place of a failure", a_maintenance_that_stopped_is_told_once_and_a_warning)

    assert not failures, f"failed: {failures}"
  '';
}
