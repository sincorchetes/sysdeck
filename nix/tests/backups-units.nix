{ pkgs ? import <nixpkgs> { } }:

# The units of the system backups, as the module installs them, running for real (docs/design/backups.md,
# "The service and the unit of the run"): `sysdeck-backupd` on the system bus, the three sockets, the run
# and the two classes with `CAP_SYS_ADMIN` and the sandbox of their templates, on a real kernel with real
# LVM (classic and thin). A run is still a trial (it copies nothing): what is tried here is the plumbing.
#
#   - a whole run through the real flow, backupd -> socket -> cycle -> the classes, on a classic and on a
#     thin volume, and nothing of it is left;
#   - the class that makes snapshots under the file-system sandbox of its unit: it writes the three
#     folders of LVM and a `/tmp` of its own, and no other place it tries; a run under it archives the
#     metadata and leaves the backup of the group current;
#   - a volume that is not on the list of root's is refused by the service, and by the class even when
#     it is asked directly; the classes refuse each other's verbs; whoever is not in the group cannot
#     connect;
#   - the real denials of polkit: a user with a rule for `run`, one with a rule for `read`, one with none;
#   - a run killed (SIGKILL) and stopped (SIGTERM) in the middle, with the snapshot made and not yet
#     mounted: `ExecStopPost=` sweeps, and nothing is left but what is said.
# The middle of a run is made to last by a drop-in that only this test has: the class that mounts waits
# while a file exists. Nothing of the sort is in the units.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps.
#   nix-build nix/tests/backups-units.nix
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-units";

  nodes.machine = { pkgs, ... }: {
    imports = [ ../module.nix ];
    virtualisation.emptyDiskImages = [ 1024 ];
    virtualisation.memorySize = 2048;
    boot.kernelModules = [ "dm_mod" "dm_snapshot" "dm_thin_pool" "xfs" "ext4" ];
    services.lvm.enable = true;
    services.lvm.boot.thin.enable = true;
    services.sysdeckd.backups = {
      enable = true;
      volumes = { "vg0/data" = "/data"; "vg0/tdata" = "/tdata"; };
    };
    environment.systemPackages = with pkgs; [
      lvm2 thin-provisioning-tools xfsprogs e2fsprogs util-linux socat
    ];

    users.users.alice.isNormalUser = true;
    users.users.bob.isNormalUser = true;
    users.users.carol.isNormalUser = true;
    # alice may start runs, carol may read, bob may do nothing: no agent is there to ask a password.
    security.polkit.extraConfig = ''
      polkit.addRule(function(action, subject) {
        if (action.id == "org.sysdeck.backups.run" && subject.user == "alice") {
          return polkit.Result.YES;
        }
        if (action.id == "org.sysdeck.backups.read" && subject.user == "carol") {
          return polkit.Result.YES;
        }
      });
    '';

    # Only this test: the class that mounts waits while /run/stall-mount exists, so that a run can be
    # stopped when its snapshot is made and not yet mounted. It runs under the sandbox of the unit.
    systemd.services."sysdeck-backup-run-mount@".serviceConfig.ExecStartPre =
      pkgs.writeShellScript "stall-mount" ''
        if [ -e /run/stall-mount ]; then ${pkgs.coreutils}/bin/sleep 25; fi
        exit 0
      '';
    # Only this test: while /run/probe-snapshot exists, the class that makes snapshots first tries to
    # write a file in each of these places, under the sandbox of its unit, and says in the journal
    # which it could. A file of the kernel is written with what it already says.
    systemd.services."sysdeck-backup-run-snapshot@".serviceConfig.ExecStartPre =
      pkgs.writeShellScript "probe-snapshot" ''
        [ -e /run/probe-snapshot ] || exit 0
        for d in /etc /etc/lvm /etc/sysdeck /run /run/lvm /run/sysdeck-backup-mnt /root /home /var/lib /usr \
            /dev /dev/shm /tmp /var/tmp /etc/lvm/archive /etc/lvm/backup /run/lock/lvm; do
          if ${pkgs.coreutils}/bin/touch $d/snapshot-class-probe 2>/dev/null; then echo "PROBE $d yes" >&2; else echo "PROBE $d no" >&2; fi
        done
        for f in /proc/sys/vm/swappiness /sys/kernel/mm/ksm/run; do
          if { ${pkgs.coreutils}/bin/cat $f > $f; } 2>/dev/null; then echo "PROBE $f yes" >&2; else echo "PROBE $f no" >&2; fi
        done
        exit 0
      '';
  };

  testScript = ''
    import shlex

    failures = []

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

    def bus(user, method, signature="", *args):
        """A call to the service as `user`: the exit status and what busctl said."""
        words = " ".join(shlex.quote(a) for a in args)
        return sh(f"runuser -u {user} -- busctl --system call org.sysdeck.Backups1 /org/sysdeck/Backups1 "
                  f"org.sysdeck.Backups1 {method} {signature} {words}")

    def ended():
        """How many runs have said how they ended, in the journal of the instances."""
        _, n = sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service' | grep -c ' ended '")
        return int(n.split()[-1]) if n.split() else 0

    def cycle_log():
        return sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service'")[1]

    def left():
        """What of ours is on the machine: tagged volumes, mounts of ours, journals."""
        _, snaps = sh("lvs --noheadings -o lv_name @sysdeck_backup")
        _, mounts = sh("grep /run/sysdeck-backup-mnt /proc/self/mountinfo")
        _, states = sh("ls /run/sysdeck-backup/ | grep -E '[.]state$'")
        return snaps.split(), mounts.splitlines(), states.split()

    def nothing_left():
        snaps, mounts, states = left()
        assert not snaps and not mounts and not states, f"left: {snaps} {mounts} {states}"

    machine.start()
    machine.wait_for_unit("multi-user.target")

    # --- the disks ------------------------------------------------------------------------------
    machine.succeed("pvcreate -ff -y /dev/vdb && vgcreate vg0 /dev/vdb")
    machine.succeed("lvcreate -L 320M -n data vg0 && mkfs.xfs -q /dev/vg0/data")
    machine.succeed("lvcreate -L 96M -n other vg0 && mkfs.ext4 -q /dev/vg0/other")
    machine.succeed("lvcreate --type thin-pool -L 160M --poolmetadatasize 8M -n pool vg0 >/dev/null")
    machine.succeed("lvcreate -V 320M -T vg0/pool -n tdata >/dev/null && mkfs.xfs -q /dev/vg0/tdata")
    machine.succeed("mkdir -p /mnt/data /mnt/tdata && mount /dev/vg0/data /mnt/data && mount /dev/vg0/tdata /mnt/tdata")
    machine.succeed("dd if=/dev/urandom of=/mnt/data/f bs=1M count=3 2>/dev/null && dd if=/dev/urandom of=/mnt/tdata/f bs=1M count=3 2>/dev/null && sync")
    finding("versions", sh("lvm version | tr '\\n' ' '; uname -r; systemctl --version | head -1")[1])

    # --- 1. the units as they are --------------------------------------------------------------
    def the_units_are_there():
        for socket in ["sysdeck-backup-cycle", "sysdeck-backup-run-snapshot", "sysdeck-backup-run-mount"]:
            machine.wait_for_unit(f"{socket}.socket")
        _, stat = sh("stat -c '%n %U:%G %a' /run/sysdeck-backup-cycle.sock /run/sysdeck-backup-snapshot.sock "
                     "/run/sysdeck-backup-mount.sock /run/sysdeck-backup /run/sysdeck-backup-mnt /etc/sysdeck/backup-volumes")
        finding("sockets-folders-and-list", stat.replace("\n", " | "))
        for line in stat.splitlines():
            name, owner, mode = line.split()
            want = {
                "/run/sysdeck-backup-cycle.sock": ("root:sysdeck-backup", "660"),
                "/run/sysdeck-backup-snapshot.sock": ("root:sysdeck-backup-class", "660"),
                "/run/sysdeck-backup-mount.sock": ("root:sysdeck-backup-class", "660"),
                "/run/sysdeck-backup": ("sysdeck-backup:sysdeck-backup", "750"),
                "/run/sysdeck-backup-mnt": ("root:root", "700"),
                "/etc/sysdeck/backup-volumes": ("root:root", "644"),
            }[name]
            assert (owner, mode) == want, f"{name}: {owner} {mode}, wanted {want}"
        assert sh("test -L /etc/sysdeck/backup-volumes")[0] != 0, "the list is a link: the class does not follow one"
        _, listed = sh("cat /etc/sysdeck/backup-volumes")
        assert listed == "vg0/data /data\nvg0/tdata /tdata", listed
    attempt("1. the sockets, the folders and the list of volumes are as the module says", the_units_are_there)

    # --- 2. a whole run, classic and thin -------------------------------------------------------
    def whole_runs():
        for volume in ["vg0/data", "vg0/tdata"]:
            before = ended()
            status, out = bus("alice", "RunNow", "sb", volume, "false")
            finding(f"run-now {volume}", out)
            assert status == 0 and out.startswith('s "started '), out
            machine.wait_until_succeeds(f"test $(journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service' | grep -c ' ended ') -gt {before}", timeout=120)
            line = [l for l in cycle_log().splitlines() if " ended " in l][-1]
            finding(f"run-ended {volume}", line)
            assert "ended Done" in line and "left 0" in line, line
            nothing_left()
            assert sh("ls /run/sysdeck-backup | grep -E '[.]lock$'")[0] != 0, "a lock file is left by a run that ended"
    attempt("2. a whole run through the real units, on a classic and on a thin volume", whole_runs)

    # --- 2b. what the class that makes snapshots may write (M10 of the security audit) ---------------
    def the_snapshot_class_is_strict():
        lvm = ["/run/lock/lvm", "/etc/lvm/archive", "/etc/lvm/backup"]
        show = lambda prop: sh(f"systemctl show -p {prop} --value sysdeck-backup-run-snapshot@probe.service")[1]
        props = {p: show(p) for p in ["ProtectSystem", "ReadWritePaths", "ReadOnlyPaths", "ProtectHome", "PrivateTmp",
                                      "ProtectKernelModules", "ProtectKernelLogs", "RestrictNamespaces", "MountAPIVFS"]}
        finding("snapshot-class-sandbox", str(props))
        assert props["ProtectSystem"] == "strict", props
        assert props["ReadWritePaths"].split() == lvm, props
        assert props["ReadOnlyPaths"].split() == ["/run", "/dev", "/sys", "/proc/sys", "-/proc/sysrq-trigger"], props
        assert props["ProtectHome"] == "yes" and props["PrivateTmp"] == "yes" and props["MountAPIVFS"] == "no", props
        _, folders = sh("stat -c '%n %U:%G %a' " + " ".join(lvm))
        finding("folders-of-lvm", folders.replace("\n", " | "))
        assert folders.splitlines() == [f"{d} root:root 700" for d in lvm], folders

        # A run under it keeps the copies of the metadata as LVM does outside: the snapshot made and the
        # snapshot removed are two changes of the group, each archived, and the backup is the group as it is.
        archives = lambda: int(sh("ls /etc/lvm/archive | wc -l")[1])
        before, runs = archives(), ended()
        status, out = bus("alice", "RunNow", "sb", "vg0/data", "false")
        assert status == 0, out
        machine.wait_until_succeeds(f"test $(journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service' | grep -c ' ended ') -gt {runs}", timeout=120)
        line = [l for l in cycle_log().splitlines() if " ended " in l][-1]
        assert "ended Done" in line and "left 0" in line, line
        _, backup = sh("grep -m1 seqno /etc/lvm/backup/vg0 | tr -dc 0-9")
        _, group = sh("vgs --noheadings -o vg_seqno vg0 | tr -dc 0-9")
        finding("metadata-after-a-run", f"archives {before} -> {archives()}; seqno of the backup {backup}, of the group {group}")
        assert archives() >= before + 2 and backup == group, (before, archives(), backup, group)
        nothing_left()

        # What it can write, tried by the unit itself: the three folders of LVM and a /tmp of its own.
        ask = lambda line: sh(f"printf '{line}\\n' | runuser -u sysdeck-backup -- socat -t 5 - UNIX-CONNECT:/run/sysdeck-backup-snapshot.sock")
        machine.succeed("touch /run/probe-snapshot")
        status, out = ask("list")
        machine.succeed("rm -f /run/probe-snapshot")
        assert out.startswith("OK"), out
        machine.succeed("journalctl --sync")
        _, said = sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-run-snapshot@*.service' | grep '^PROBE '")
        could = {l.split()[1]: l.split()[2] for l in said.splitlines()}
        finding("snapshot-class-writes", ", ".join(f"{k} {v}" for k, v in could.items()))
        assert len(could) == 19, could
        private = ["/tmp", "/var/tmp"]
        for place, answer in could.items():
            assert answer == ("yes" if place in lvm + private else "no"), f"{place}: {answer}"
        _, host = sh("find /etc /root /home /var /usr /run /dev /tmp -name snapshot-class-probe")
        finding("snapshot-class-writes-on-the-host", host.replace("\n", ", "))
        assert sorted(host.split()) == sorted(d + "/snapshot-class-probe" for d in lvm), host
        machine.succeed("rm -f " + " ".join(d + "/snapshot-class-probe" for d in lvm))
    attempt("2b. the class that makes snapshots writes the folders of LVM and nothing else", the_snapshot_class_is_strict)

    # --- 3. the list of root's -----------------------------------------------------------------------
    def the_list():
        before = ended()
        status, out = bus("alice", "RunNow", "sb", "vg0/other", "false")
        finding("run-now-not-on-the-list", out)
        assert status != 0 and "not on the list" in out, out
        machine.sleep(2)
        assert ended() == before, "a run was started for a volume that is not on the list"
        nothing_left()
        uuid = lambda lv: sh(f"lvs --noheadings -o lv_uuid vg0/{lv}")[1].replace(" ", "")
        ask = lambda user, sock, line: sh(
            f"printf '{line}\\n' | runuser -u {user} -- socat -t 5 - UNIX-CONNECT:/run/sysdeck-backup-{sock}.sock")
        # The class itself, asked directly by the user of the backups: the list is its own.
        status, out = ask("sysdeck-backup", "snapshot", f"inspect vg=vg0 lv=other uuid={uuid('other')}")
        finding("class-asked-for-an-unlisted-volume", out)
        assert out == "ERR failed", out
        status, out = ask("sysdeck-backup", "snapshot", f"inspect vg=vg0 lv=data uuid={uuid('data')}")
        finding("class-asked-for-a-listed-volume", out)
        assert out.startswith("OK vg=vg0 lv=data uuid=") and "fs=xfs layer=classic" in out, out
        status, out = ask("sysdeck-backup", "snapshot", f"inspect vg=vg0 lv=tdata uuid={uuid('tdata')}")
        assert "layer=thin" in out and "data=" in out, out
        # Each class serves its own verbs only.
        status, out = ask("sysdeck-backup", "snapshot", "unmount at=/run/sysdeck-backup-mnt/x")
        assert out == "ERR failed", out
        status, out = ask("sysdeck-backup", "mount", "list")
        assert out == "ERR failed", out
        # And only the group of the classes may connect at all: not a person, and not the user of the service
        # on the bus (M12 of security-audit.md), which is in the group of the runs and reaches their socket.
        for user in ["alice", "bob", "sysdeck-backupd"]:
            for sock in ["snapshot", "mount"]:
                status, out = ask(user, sock, "list")
                finding(f"class-{sock}-asked-by-{user}", out[:120])
                assert "ermission denied" in out, out
        finding("groups", sh("id sysdeck-backupd; id sysdeck-backup")[1].replace("\n", " | "))
        status, out = sh("runuser -u sysdeck-backupd -- socat -t 5 - UNIX-CONNECT:/run/sysdeck-backup-cycle.sock < /dev/null")
        assert out == "ERR refused", f"the service reaches the socket of the runs, which refuses what is no request: {out}"
        # The instance that refused it failed, and a failed unit stays: it is taken away, so that what is done
        # later to the runs by a pattern of their name finds only runs.
        machine.wait_until_succeeds("test -z \"$(systemctl list-units --plain --no-legend --state=activating,active,deactivating 'sysdeck-backup-cycle@*')\"", timeout=60)
        machine.succeed("systemctl reset-failed 'sysdeck-backup-cycle@*.service'")
        status, out = sh("runuser -u alice -- socat -t 5 - UNIX-CONNECT:/run/sysdeck-backup-cycle.sock < /dev/null")
        assert "ermission denied" in out, out
        nothing_left()
    attempt("3. a volume that is not on the list is refused by the service and by the class", the_list)

    # --- 4. polkit ---------------------------------------------------------------------------------
    def polkit():
        asks = {
            ("alice", "RunNow"): ("sb", ["vg0/data", "false"], True),
            ("alice", "Sweep"): ("b", ["false"], True),
            ("alice", "Status"): ("b", ["false"], False),
            ("carol", "Status"): ("b", ["false"], True),
            ("carol", "RunNow"): ("sb", ["vg0/data", "false"], False),
            ("carol", "Sweep"): ("b", ["false"], False),
            ("bob", "Status"): ("b", ["false"], False),
            ("bob", "RunNow"): ("sb", ["vg0/data", "false"], False),
            ("bob", "Sweep"): ("b", ["false"], False),
        }
        before = ended()
        for (user, method), (signature, args, allowed) in asks.items():
            status, out = bus(user, method, signature, *args)
            finding(f"polkit {user} {method}", f"allowed={allowed}: " + out[:150])
            if allowed:
                assert status == 0, f"{user} {method}: {out}"
            else:
                assert status != 0 and ("ccess denied" in out or "uthoriz" in out or "uthentication is required" in out), f"{user} {method}: {out}"
        machine.wait_until_succeeds(f"test $(journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service' | grep -c ' ended ') -gt {before}", timeout=120)
        # The service has no way to the classes: the sweep it is asked for is made by the driver of the runs.
        swept = bus("alice", "Sweep", "b", "false")[1]
        finding("sweep-asked-on-the-bus", swept)
        assert swept.startswith('s "removed=0 unmounted=0 kept=0 failed=0'), swept
        assert "sweep asked: removed=" in cycle_log(), "the driver made it"
        # A sweep asked while a run goes is an instance of the driver too, and the sweep that follows every
        # instance may meet what the live run holds: then that instance ends failed, as a run that ends beside
        # another does, and stays. It is taken away, so that 5a and 5b find only their run.
        finding("instances-left-failed", sh("systemctl list-units --plain --no-legend --state=failed 'sysdeck-backup-cycle@*'")[1] or "(none)")
        machine.succeed("systemctl reset-failed 'sysdeck-backup-cycle@*.service'")
        # A name that cannot be a volume is refused before polkit is asked: not "access denied".
        status, out = bus("bob", "RunNow", "sb", "../etc", "false")
        finding("polkit bob an-invalid-name", out)
        assert status != 0 and "ccess denied" not in out and "vg/lv" in out, out
        # What polkit said is in the journal of the service, the refusals too.
        _, noted = sh("journalctl -b -o cat --no-pager -u sysdeck-backupd.service")
        finding("journal-of-the-service", noted.replace("\n", " | ")[:700])
        assert "refused" in noted, noted
        carol = bus("carol", "Status", "b", "false")[1]
        assert "volume vg0/data" in carol and "volume vg0/tdata" in carol, carol
        nothing_left()
    attempt("4. polkit: the user with a rule, the one with another and the one with none", polkit)

    # --- 5. a run stopped in the middle ----------------------------------------------------------------
    def in_the_middle(how, label):
        machine.succeed("touch /run/stall-mount")
        status, out = bus("alice", "RunNow", "sb", "vg0/data", "false")
        assert status == 0, out
        # The snapshot is made and the class that mounts is waiting: the middle of the run.
        machine.wait_until_succeeds("lvs --noheadings -o lv_name @sysdeck_backup | grep -q sysdeck-bak", timeout=60)
        machine.wait_until_succeeds("systemctl list-units --all --plain --no-legend --state=activating 'sysdeck-backup-run-mount@*' | grep -q .", timeout=30)
        machine.sleep(1)
        unit = sh("systemctl list-units --all --plain --no-legend --state=activating 'sysdeck-backup-run-mount@*' | awk '{print $1; exit}'")[1]
        pid = sh(f"systemctl show -p ControlPID --value {unit}")[1]
        _, raw = sh(f"grep -E '^(CapBnd|CapEff|CapAmb|NoNewPrivs|Seccomp):' /proc/{pid}/status")
        caps = {l.split(":")[0]: l.split(":")[1].strip() for l in raw.splitlines()}
        finding(f"class-that-mounts-while-it-waits {label}", f"pid {pid}: {caps}")
        sys_admin = "%016x" % (1 << 21)
        assert caps["CapBnd"] == sys_admin and caps["CapEff"] == sys_admin, caps
        assert int(caps["CapAmb"], 16) == 0 and caps["NoNewPrivs"] == "1", caps
        journals = len([f for f in sh("ls /run/sysdeck-backup")[1].split() if f.endswith(".state")])
        assert journals == 1, "the journal of the run names what it made"
        # The service, which is not the user of the run, reads its journal and tries its lock.
        modes = set(sh("stat -c '%U:%G %a' /run/sysdeck-backup/*")[1].splitlines())
        assert modes == {"sysdeck-backup:sysdeck-backup 640"}, modes
        standing = bus("carol", "Status", "b", "false")[1]
        finding(f"status-in-the-middle {label}", standing[-120:])
        assert standing.count(" alive") == 1 and " unknown" not in standing, standing
        machine.succeed(how)
        machine.wait_until_succeeds("test -z \"$(lvs --noheadings -o lv_name @sysdeck_backup)\"", timeout=60)
        finding(f"swept-after {label}", cycle_log().splitlines()[-1] if cycle_log() else "")
        assert "sweep: removed=1" in cycle_log(), cycle_log()
        snaps, mounts, states = left()
        assert not snaps and not states, (snaps, mounts, states)
        _, remains = sh("ls -A /run/sysdeck-backup")
        finding(f"what-is-left-in-the-state-folder {label}", remains.replace("\n", " | ") or "(nothing)")
        assert remains == "", f"the sweep left {remains}: the lock of the run goes with it"
        # The class that was waiting finds its snapshot gone and leaves nothing mounted.
        machine.succeed("rm -f /run/stall-mount")
        machine.wait_until_succeeds("test -z \"$(systemctl list-units --all --plain --no-legend 'sysdeck-backup-run-mount@*' | grep -E 'activating|running')\"", timeout=60)
        assert not left()[1], left()[1]

    attempt("5a. a run killed with SIGKILL in the middle is swept", lambda: in_the_middle(
        "systemctl kill -s KILL --kill-whom=main 'sysdeck-backup-cycle@*.service'", "SIGKILL"))
    attempt("5b. a run stopped with SIGTERM in the middle is swept", lambda: in_the_middle(
        "systemctl stop 'sysdeck-backup-cycle@*.service'", "SIGTERM"))

    # --- the end ---------------------------------------------------------------------------------------------
    nothing_left()
    assert not failures, f"failed: {failures}"
  '';
}
