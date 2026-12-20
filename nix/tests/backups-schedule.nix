{ pkgs ? import <nixpkgs> { } }:

# The calendar of the system backups, for real (docs/design/backups.md, "The schedule"): the module with a
# repository, the real units and timers, a real copy through the driver and the class that copies, and
# `Status` as the bus says it.
#
# Time is not waited for: the records of the volume are written with the ages that the experiment needs
# (a copy 25 hours old is due, one 60 hours old is late), and the service that the timer starts is started
# by hand, which is what the timer does. One experiment lets the real timer fire, with a short calendar.
#
#   - the units are the ones loaded: `ConditionACPower=true`, no capability, the two timers are active;
#   - a volume that was never copied is `new` and due; a pass copies it and it is `current`, due in a day;
#   - a pass right after another asks nobody anything;
#   - a copy that is 25 hours old is due and is made again;
#   - a disk that is away (the folder empty) is skipped, ends 0, is `offline`, and is `late` only past
#     the age that is allowed; when it comes back the copy is made;
#   - another repository in its place ends 1, the unit is `failed`, the volume is `pin-error`, no run is
#     asked, and the retry is held back;
#   - a run that fails holds the next try back for six hours, not one: an hour after, nothing is asked;
#   - the timer starts the service by itself.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps.
#   nix-build nix/tests/backups-schedule.nix
let
  # The tool of the custody wants a terminal: `expect` gives it one, reads the recovery key off the
  # screen as a person reads the paper, and types back the two groups that it is asked for.
  setupExp = pkgs.writeText "setup.exp" ''
    set timeout 240
    log_user 0
    spawn sysdeck-backup-custody setup --owner [lindex $argv 0]
    set key ""
    expect {
      -re {([0-9A-Z]{5}-[0-9A-Z]{5}-[0-9A-Z]{5}-[0-9A-Z]{5}-[0-9A-Z]{5}-[0-9A-Z]{5}-[0-9A-Z]{5}-[0-9A-Z]{5})} {
        set key $expect_out(1,string)
        set f [open /tmp/recovery w]
        puts -nonewline $f $key
        close $f
        exp_continue
      }
      -re {Type group ([0-9]) of the recovery key: } {
        send "[lindex [split $key -] [expr {$expect_out(1,string) - 1}]]\r"
        exp_continue
      }
      eof
    }
    set out $expect_out(buffer)
    if {$key ne ""} { regsub -all $key $out "<recovery key>" out }
    puts $out
    catch wait result
    exit [lindex $result 3]
  '';
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-schedule";

  nodes.machine = { pkgs, config, ... }: {
    imports = [ ../module.nix ];
    virtualisation.emptyDiskImages = [ 1024 ];
    virtualisation.memorySize = 3072;
    virtualisation.diskSize = 3072;
    boot.kernelModules = [ "dm_mod" "dm_snapshot" "xfs" "ext4" ];
    services.lvm.enable = true;
    services.sysdeckd.backups = {
      enable = true;
      volumes = { "vg0/data" = "/data"; };
      repository = "/var/lib/sysdeck-backup-repository";
    };
    # `carol` may read the status: no agent is there to ask a password.
    users.users.carol.isNormalUser = true;
    security.polkit.extraConfig = ''
      polkit.addRule(function(action, subject) {
        if (action.id == "org.sysdeck.backups.read" && subject.user == "carol") {
          return polkit.Result.YES;
        }
      });
    '';
    environment.systemPackages = [ config.programs.sysdeck.package ] ++ (with pkgs; [
      lvm2 xfsprogs util-linux socat restic expect
    ]);
  };

  testScript = ''
    import json, re

    failures = []
    REPO = "/var/lib/sysdeck-backup-repository"
    AWAY = "/var/lib/sysdeck-backup-repository.away"
    STATE = "/var/lib/sysdeck-backup"
    RECORD = "/etc/sysdeck/backup-recovery-confirmed"
    KEY = "/tmp/k"
    HOUR = 3600
    RESTIC = f"restic --no-cache -r {REPO} --password-file {KEY}"
    UNIT = "sysdeck-backup-scheduled.service"

    def sh(cmd):
        status, out = machine.execute(cmd + " 2>&1")
        return status, out.strip()

    def finding(key, value):
        print(f"FINDING {key}: {value}")

    def attempt(name, body):
        try:
            body()
            print(f"PASS {name}")
        except Exception as error:
            print(f"FAIL {name}: {str(error)[:1500]}")
            _, log = sh("journalctl -b -o short-monotonic --no-pager -u 'sysdeck-backup*' | tail -n 60")
            print("DIAGNOSTIC " + log.replace("\n", " | "))
            failures.append(name)

    def snapshots():
        return json.loads(machine.succeed(f"{RESTIC} snapshots --json 2>/dev/null") or "[]")

    def runs():
        """How many runs have said how they ended."""
        _, n = sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service' | grep -c ' ended '")
        return int(n.split()[-1]) if n.split() else 0

    def now():
        return int(machine.succeed("date +%s").strip())

    def put(ok=None, failed=None, last=None, since=None):
        """The record of the volume, as it would be after the time that is asked: each is an age in seconds
        (`last` is an age and the word of how it ended)."""
        t = now()
        at = lambda age: "-" if age is None else str(t - age)
        stamp = "-" if last is None else str(t - last[0])
        how = "-" if last is None else last[1]
        line = f"state since={at(since)} ok={at(ok)} failed={at(failed)} last={stamp} outcome={how}"
        machine.succeed(f"install -d -o sysdeck-backup -g sysdeck-backup -m 0755 {STATE}")
        machine.succeed(f"runuser -u sysdeck-backup -- sh -c \"umask 077; echo '{line}' > {STATE}/vg0~data\"")

    def due_for_a_day_and_an_hour():
        put(ok=25 * HOUR, since=26 * HOUR, last=(25 * HOUR, "done"))

    def record():
        return machine.succeed(f"cat {STATE}/vg0~data").strip()

    def calendar():
        """The line of the volume in `Status`, as a person with the right to read gets it from the bus."""
        status, out = sh("runuser -u carol -- busctl --system call org.sysdeck.Backups1 /org/sysdeck/Backups1 "
                         "org.sysdeck.Backups1 Status b false")
        assert status == 0, out
        mine = re.findall(r'"(calendar vg0/data [^"]*)"', out)
        assert len(mine) == 1, out
        return dict(w.split("=", 1) for w in mine[0].split()[2:])

    def pass_lines():
        _, n = sh(f"journalctl -b -o cat --no-pager -u {UNIT} | grep -c '^pass:'")
        return int(n.split()[-1]) if n.split() else 0

    def a_pass():
        """The service as the timer starts it: how it ended for systemd, and what its last pass said. A
        service that is started often is held by the limit of starts of systemd, which a timer once an
        hour never meets: it is reset here, and a pass that did not run is not taken for the last one."""
        machine.execute(f"systemctl reset-failed {UNIT}")
        before = pass_lines()
        status, _ = sh(f"systemctl start {UNIT}")
        assert pass_lines() == before + 1, "the service did not make a pass"
        _, said = sh(f"journalctl -b -o cat --no-pager -u {UNIT} | grep '^pass:' | tail -n 1")
        return status, said

    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.succeed("pvcreate -ff -y /dev/vdb && vgcreate vg0 /dev/vdb && lvcreate -L 300M -n data vg0 && mkfs.xfs -q /dev/vg0/data")
    machine.succeed("mkdir -p /mnt/data && mount /dev/vg0/data /mnt/data && "
                    "dd if=/dev/urandom of=/mnt/data/big bs=1M count=20 2>/dev/null && echo hello > /mnt/data/note && sync")

    # --- 0. the key is put in custody and the repository exists ----------------------------------------------
    def custody():
        uid = machine.succeed("id -u sysdeck-backup-capture").strip()
        gid = machine.succeed("id -g sysdeck-backup-capture").strip()
        status, out = sh(f"expect -f ${setupExp} {uid}:{gid}")
        assert status == 0 and "recovery key: confirmed" in out, out
        machine.succeed(f"systemd-creds decrypt --name=repokey /etc/sysdeck/backup-repository-key.cred {KEY} && chmod 0400 {KEY} && chown sysdeck-backup-capture {KEY}")
        machine.wait_for_unit("sysdeck-backup-run-capture.socket")
    attempt("0. the key is in custody and the repository is made", custody)
    RESTIC = f"runuser -u sysdeck-backup-capture -- {RESTIC}"

    # --- 1. the units and the timers that are loaded ------------------------------------------------------------
    def loaded():
        _, unit = sh(f"systemctl cat {UNIT}")
        assert "ConditionACPower=true" in unit and "User=sysdeck-backup" in unit, unit
        _, caps = sh(f"systemctl show -p CapabilityBoundingSet --value {UNIT}")
        assert caps == "", f"the calendar holds no capability: {caps!r}"
        # `hourly` and `weekly` are shown as systemd normalizes them.
        for timer, calendar_ in [("sysdeck-backup-scheduled.timer", "*-*-* *:00:00"), ("sysdeck-backup-maintain.timer", "Mon *-*-* 00:00:00")]:
            assert machine.succeed(f"systemctl is-active {timer}").strip() == "active", timer
            _, shown = sh(f"systemctl show -p TimersCalendar -p Persistent -p Triggers {timer}")
            finding(timer, shown.replace("\n", " | "))
            assert calendar_ in shown and "Persistent=yes" in shown, shown
        _, listed = sh("systemctl list-timers --no-pager --all")
        assert "sysdeck-backup-scheduled.timer" in listed and "sysdeck-backup-maintain.timer" in listed, listed
    attempt("1. the service has the condition and no capability, and the two timers are active", loaded)

    # --- 2. a volume nobody has seen is new and due; the first pass copies it --------------------------------
    def first_pass():
        mine = calendar()
        finding("before", str(mine))
        assert (mine["state"], mine["next"], mine["late"]) == ("new", "now", "no"), mine
        before = runs()
        status, said = a_pass()
        finding("first pass", said)
        assert status == 0 and "1 done" in said and "0 failed" in said, (status, said)
        assert runs() == before + 1 and len(snapshots()) == 1
        mine = calendar()
        finding("after", record() + " -> " + str(mine))
        assert (mine["state"], mine["late"]) == ("current", "no"), mine
        assert 86000 < int(mine["next"]) <= 86400, "due in a day"
        assert "outcome=done" in record()
        assert machine.succeed(f"systemctl show -p Result --value {UNIT}").strip() == "success"
    attempt("2. a volume never copied is new and due, a pass copies it, and then it is current and due in a day", first_pass)

    # --- 3. a pass right after another asks nobody anything -----------------------------------------------------
    def nothing_to_do():
        before, copies = runs(), len(snapshots())
        status, said = a_pass()
        finding("second pass", said)
        assert status == 0 and "1 not due" in said and "0 done" in said, said
        assert runs() == before and len(snapshots()) == copies, "no run was asked"
    attempt("3. a pass right after a copy asks nobody anything", nothing_to_do)

    # --- 4. the time passes: a copy that is 25 hours old is made again ----------------------------------------
    def a_day_later():
        due_for_a_day_and_an_hour()
        assert calendar()["next"] == "now"
        status, said = a_pass()
        assert status == 0 and "1 done" in said, said
        assert len(snapshots()) == 2
        assert calendar()["state"] == "current"
    attempt("4. a copy as old as the interval is due and is made again", a_day_later)

    # --- 5. a disk that is away is skipped, is late only in time, and the copy is made when it is back ------
    def disk_away():
        machine.succeed(f"mv {REPO} {AWAY} && install -d -o sysdeck-backup-capture -g sysdeck-backup-capture -m 0700 {REPO}")
        due_for_a_day_and_an_hour()
        before = runs()
        status, said = a_pass()
        finding("disk away", said + " -> " + record())
        assert status == 0 and "1 offline" in said and "0 failed" in said, (status, said)
        assert runs() == before, "no run was asked of a disk that is not there"
        mine = calendar()
        assert (mine["state"], mine["late"], mine["failed"]) == ("offline", "no", "-"), mine
        assert machine.succeed(f"systemctl is-failed {UNIT} || true").strip() != "failed", "away is not a failure"
        # Sixty hours without a good copy, twelve over the forty-eight that are allowed.
        put(ok=60 * HOUR, since=61 * HOUR, last=(HOUR, "offline"))
        status, said = a_pass()
        assert status == 0 and "1 offline" in said, said
        mine = calendar()
        finding("late and away", str(mine))
        assert mine["state"] == "offline" and 12 * HOUR <= int(mine["late"]) < 12 * HOUR + 600, mine
        # The disk is back.
        machine.succeed(f"rmdir {REPO} && mv {AWAY} {REPO}")
        status, said = a_pass()
        assert status == 0 and "1 done" in said, said
        mine = calendar()
        assert (mine["state"], mine["late"]) == ("current", "no"), mine
        assert len(snapshots()) == 3
    attempt("5. a disk that is away is offline, late only past the age, and is copied when it is back", disk_away)

    # --- 6. another repository in its place is an error, and the retry is held back ----------------------------
    def another_repository():
        machine.succeed(f"mv {REPO} {AWAY} && install -d -o sysdeck-backup-capture -g sysdeck-backup-capture -m 0700 {REPO}")
        machine.succeed("echo another > /tmp/other && chown sysdeck-backup-capture /tmp/other && "
                        f"runuser -u sysdeck-backup-capture -- restic --no-cache -r {REPO} --password-file /tmp/other init >/dev/null 2>&1")
        due_for_a_day_and_an_hour()
        before = runs()
        status, said = a_pass()
        finding("another repository", said + " -> " + record())
        assert status != 0 and "1 failed" in said, (status, said)
        assert machine.succeed(f"systemctl is-failed {UNIT} || true").strip() == "failed"
        assert runs() == before, "no run was asked"
        mine = calendar()
        assert mine["state"] == "pin-error" and mine["failed"] != "-", mine
        assert "outcome=wrong" in record()
        # An hour later nothing is asked again: held for six hours.
        status, said = a_pass()
        assert status == 0 and "1 not due" in said, said
        machine.succeed(f"rm -rf {REPO} && mv {AWAY} {REPO}")
        put(ok=26 * HOUR, failed=7 * HOUR, since=27 * HOUR, last=(7 * HOUR, "wrong"))
        status, said = a_pass()
        assert status == 0 and "1 done" in said, said
        assert calendar()["state"] == "current"
    attempt("6. another repository ends 1 and is pin-error, no run is asked, the retry is held back", another_repository)

    # --- 7. a run that fails holds the next try back for six hours, not one --------------------------------------
    def failing():
        machine.succeed(f"mv {RECORD} /tmp/recovery-confirmed")
        due_for_a_day_and_an_hour()
        before = runs()
        status, said = a_pass()
        finding("a run that fails", said + " -> " + record())
        assert status != 0 and "1 failed" in said, (status, said)
        assert runs() == before + 1, "the run was asked and ended badly"
        mine = calendar()
        assert mine["state"] == "failing" and mine["failed"] != "-", mine
        for age, held in [(0, True), (HOUR, True), (5 * HOUR, True), (7 * HOUR, False)]:
            put(ok=26 * HOUR, failed=age or 1, since=27 * HOUR, last=(age or 1, "failed"))
            before = runs()
            status, said = a_pass()
            asked = runs() > before
            finding(f"failed {age // HOUR} hours ago", said)
            assert asked != held, (age, said)
            assert ("1 not due" in said) == held, (age, said)
        machine.succeed(f"mv /tmp/recovery-confirmed {RECORD}")
        put(ok=26 * HOUR, failed=7 * HOUR, since=27 * HOUR, last=(7 * HOUR, "failed"))
        status, said = a_pass()
        assert status == 0 and "1 done" in said, said
        assert calendar()["state"] == "current"
    attempt("7. a run that failed holds the next try back for six hours and not one", failing)

    # --- 8. the timer starts the service by itself ------------------------------------------------------------------------
    def the_timer():
        machine.succeed("mkdir -p /run/systemd/system/sysdeck-backup-scheduled.timer.d")
        machine.succeed("printf '[Timer]\\nOnCalendar=\\nOnCalendar=*:*:0/15\\nRandomizedDelaySec=0\\nPersistent=false\\n' "
                        "> /run/systemd/system/sysdeck-backup-scheduled.timer.d/short.conf")
        machine.succeed(f"systemctl reset-failed {UNIT}; systemctl daemon-reload && systemctl restart sysdeck-backup-scheduled.timer")
        due_for_a_day_and_an_hour()
        copies = len(snapshots())
        passes = f"journalctl -b -o cat --no-pager -u {UNIT} | grep -c '1 done'"
        _, seen = sh(passes)
        # Nobody starts the service here: the timer does.
        machine.wait_until_succeeds(f"test $({passes}) -gt {seen.split()[-1]}", timeout=120)
        assert len(snapshots()) == copies + 1, "the timer started a pass that made the copy"
        machine.succeed("rm -rf /run/systemd/system/sysdeck-backup-scheduled.timer.d && systemctl daemon-reload && systemctl stop sysdeck-backup-scheduled.timer")
    attempt("8. the real timer starts the service and the copy that is due is made", the_timer)

    assert not failures, f"failed: {failures}"
  '';
}
