{ pkgs ? import <nixpkgs> { } }:

# The whole copy, for real (docs/design/backups.md, "The unit of the class that copies"): the module with a
# repository, `sysdeck-backup-init` making and pinning it, a run through the real units on a real kernel
# with real LVM (classic and thin), the class that copies with its own user and its one capability, and
# `restic`, which has no code of ours, reading what was written.
#
#   - init makes the repository, gives it to the user of the class, pins its id, and cannot be run twice;
#   - a run ends `done copied=1 snapshot=<id>`, and `restic` lists that snapshot with the recorded path, checks
#     the whole repository reading all the data, and restores a tree equal to the volume in content, modes,
#     owners, links and the file that only the capability can read;
#   - the class while it copies has the one capability and nothing else, and a repository that is not the
#     pinned one is refused with nothing written;
#   - a run killed in the middle of a copy: the class ends by itself, no snapshot appears, the sweep leaves
#     nothing, and the repository still checks.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps.
#   nix-build nix/tests/backups-copy.nix
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-copy";

  nodes.machine = { pkgs, config, ... }: {
    imports = [ ../module.nix ];
    virtualisation.emptyDiskImages = [ 1024 ];
    virtualisation.memorySize = 3072;
    virtualisation.diskSize = 3072;
    boot.kernelModules = [ "dm_mod" "dm_snapshot" "dm_thin_pool" "xfs" "ext4" ];
    services.lvm.enable = true;
    services.lvm.boot.thin.enable = true;
    services.sysdeckd.backups = {
      enable = true;
      volumes = { "vg0/data" = "/data"; "vg0/tdata" = "/tdata"; };
      repository = "/var/lib/sysdeck-backup-repository";
    };
    # `sysdeck-backup-init`, which root runs once, is among the programs of the package.
    environment.systemPackages = [ config.programs.sysdeck.package ] ++ (with pkgs; [
      lvm2 thin-provisioning-tools xfsprogs e2fsprogs util-linux socat restic
    ]);
  };

  testScript = ''
    import json

    failures = []
    REPO = "/var/lib/sysdeck-backup-repository"
    KEY = "/etc/sysdeck/backup-repository-key"
    PIN = "/etc/sysdeck/backup-repository-pin"
    RESTIC = f"restic --no-cache -r {REPO} --password-file {KEY}"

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

    def run_cycle(lv):
        """A run asked of the socket of the runs, as the user of the backups: what it said, line by line."""
        _, out = sh(f"printf 'cycle vg=vg0 lv={lv}\\n' | runuser -u sysdeck-backup -- "
                    "socat -t 900 - UNIX-CONNECT:/run/sysdeck-backup-cycle.sock")
        return out.splitlines()

    def left():
        _, snaps = sh("lvs --noheadings -o lv_name @sysdeck_backup")
        _, mounts = sh("grep /run/sysdeck-backup-mnt /proc/self/mountinfo")
        _, states = sh("ls /run/sysdeck-backup/ | grep -E '[.]state$'")
        return snaps.split(), mounts.splitlines(), states.split()

    def nothing_left():
        snaps, mounts, states = left()
        assert not snaps and not mounts and not states, f"left: {snaps} {mounts} {states}"

    def tree(path):
        """Every entry with its mode, owner, kind and link: what a copy must keep."""
        return machine.succeed(f"cd {path} && find . -printf '%p %m %U %G %y %l\\n' | sort")

    def sums(path):
        return machine.succeed(f"cd {path} && find . -type f -exec sha256sum {{}} + | sort -k2")

    machine.start()
    machine.wait_for_unit("multi-user.target")

    # --- the disks and what is on them ------------------------------------------------------------
    machine.succeed("pvcreate -ff -y /dev/vdb && vgcreate vg0 /dev/vdb")
    machine.succeed("lvcreate -L 320M -n data vg0 && mkfs.xfs -q /dev/vg0/data")
    machine.succeed("lvcreate --type thin-pool -L 100M --poolmetadatasize 8M -n pool vg0 >/dev/null")
    machine.succeed("lvcreate -V 320M -T vg0/pool -n tdata >/dev/null && mkfs.xfs -q /dev/vg0/tdata")
    machine.succeed("mkdir -p /mnt/data /mnt/tdata && mount /dev/vg0/data /mnt/data && mount /dev/vg0/tdata /mnt/tdata")
    machine.succeed(
        "cd /mnt/data && mkdir -p docs secret deep/a/b/c && "
        "dd if=/dev/urandom of=big bs=1M count=140 2>/dev/null && "
        "echo hello > docs/note.txt && echo locked > locked && chmod 0000 locked && "
        "echo private > secret/key && chmod 0700 secret && "
        "ln -s /etc/shadow link-out && ln docs/note.txt docs/hard && mkfifo fifo && "
        "echo deep > deep/a/b/c/file && chown 1234:5678 docs/note.txt && sync")
    machine.succeed("cd /mnt/tdata && dd if=/dev/urandom of=f bs=1M count=3 2>/dev/null && sync")
    machine.succeed("install -m 0600 /dev/stdin /etc/sysdeck/backup-repository-key <<< 'a key for the test, not a real one'")

    # --- 1. the repository is made, given and pinned ---------------------------------------------------
    def init():
        uid = machine.succeed("id -u sysdeck-backup-capture").strip()
        gid = machine.succeed("id -g sysdeck-backup-capture").strip()
        status, out = sh(f"sysdeck-backup-init init --owner {uid}:{gid}")
        finding("init", out)
        assert status == 0 and out.startswith("pinned "), out
        pinned = out.split()[1]
        assert machine.succeed(f"cat {PIN}").strip() == pinned
        _, stat = sh(f"stat -c '%n %U:%G %a' {REPO} {REPO}/config {REPO}/sysdeck-marker {PIN} {KEY}")
        finding("owners", stat.replace("\n", " | "))
        want = {
            REPO: ("sysdeck-backup-capture:sysdeck-backup-capture", "700"),
            f"{REPO}/config": ("sysdeck-backup-capture:sysdeck-backup-capture", "644"),
            f"{REPO}/sysdeck-marker": ("sysdeck-backup-capture:sysdeck-backup-capture", "600"),
            PIN: ("root:root", "644"),
            KEY: ("root:root", "600"),
        }
        for line in stat.splitlines():
            name, owner, mode = line.split()
            assert (owner, mode) == want[name], f"{name}: {owner} {mode}"
        status, out = sh("sysdeck-backup-init init")
        assert status == 1 and "nothing was changed" in out, out
        assert sh(f"{RESTIC} cat config")[0] == 0, "restic opens the repository that the tool made"
        machine.wait_for_unit("sysdeck-backup-run-capture.socket")
    attempt("1. init makes the repository, gives it to the class, pins it and does not do it twice", init)

    # --- 2. a whole copy, classic and thin, read by restic -----------------------------------------------
    def whole_copies():
        for lv, mnt, recorded in [("data", "/mnt/data", "/data"), ("tdata", "/mnt/tdata", "/tdata")]:
            before = len(snapshots())
            lines = run_cycle(lv)
            finding(f"run {lv}", " | ".join(lines))
            assert len(lines) == 2 and lines[0].startswith("OK run="), lines
            state, copied, snap = lines[1].split()[1:]
            assert (state, copied) == ("state=done", "copied=1") and snap.startswith("snapshot="), lines
            snap_id = snap.split("=")[1]
            listed = snapshots()
            assert len(listed) == before + 1, listed
            mine = [s for s in listed if s["id"] == snap_id]
            assert len(mine) == 1 and mine[0]["paths"] == [recorded], (snap_id, listed)
            nothing_left()
            machine.succeed(f"rm -rf /var/restore && mkdir -p /var/restore && {RESTIC} restore {snap_id} --target /var/restore 2>&1 | tail -n 3")
            if lv == "data":
                assert tree(mnt) == tree(f"/var/restore{recorded}"), "modes, owners, links and sizes are those of the volume"
                assert sums(mnt) == sums(f"/var/restore{recorded}"), "and so are the contents"
                machine.succeed(f"test \"$(cat /var/restore{recorded}/locked)\" = locked")
                finding("the-file-only-the-capability-reads", "locked (mode 0000, root) was copied")
                machine.succeed(f"test -p /var/restore{recorded}/fifo && test -L /var/restore{recorded}/link-out")
            else:
                assert sums(mnt) == sums(f"/var/restore{recorded}")
        status, out = sh(f"{RESTIC} check --read-data")
        finding("restic-check-read-data", out.splitlines()[-1] if out else "")
        assert status == 0 and "no errors were found" in out, out
    attempt("2. a whole copy through the real units on a classic and a thin volume, read by restic", whole_copies)

    # --- 3. what the class that copies is while it copies ----------------------------------------------------
    def the_class_while_it_copies():
        machine.succeed("cd /mnt/data && rm -f big && dd if=/dev/urandom of=a bs=1M count=140 2>/dev/null && dd if=/dev/urandom of=b bs=1M count=80 2>/dev/null && sync")
        machine.succeed("(printf 'cycle vg=vg0 lv=data\\n' | runuser -u sysdeck-backup -- socat -t 900 - "
                        "UNIX-CONNECT:/run/sysdeck-backup-cycle.sock > /tmp/long.out 2>&1 &)")
        machine.wait_until_succeeds("pgrep -f '/sysdeck-backup-capture$'", timeout=120)
        pid = machine.succeed("pgrep -f '/sysdeck-backup-capture$' | head -n 1").strip()
        _, raw = sh(f"grep -E '^(Uid|CapBnd|CapEff|CapPrm|CapAmb|NoNewPrivs|Seccomp):' /proc/{pid}/status")
        caps = {l.split(":")[0]: l.split(":")[1].strip() for l in raw.splitlines()}
        _, mem = sh(f"grep -E '^(VmHWM|VmRSS):' /proc/{pid}/status")
        uid = machine.succeed("id -u sysdeck-backup-capture").strip()
        gid = machine.succeed("id -g sysdeck-backup-capture").strip()
        # As the user of the class, inside its namespaces: it writes nowhere, and it has no network.
        _, bad = sh(f"nsenter -t {pid} -m -n -S {uid} -G {gid} -- sh -c 'touch /etc/x /var/lib/x /run/x /tmp/x /mnt/data/x 2>&1; ls /sys/class/net'")
        # The run is let to end before anything is asserted, so that a failure does not leave it going.
        machine.wait_until_succeeds("grep -q 'END state=done copied=1' /tmp/long.out", timeout=600)
        finding("class-that-copies-while-it-copies", f"pid {pid}: {caps}")
        finding("memory-while-copying", mem.replace("\n", " "))
        finding("what-the-class-sees", bad.replace("\n", " | ")[:400])
        read_search = "%016x" % (1 << 2)
        assert caps["CapBnd"] == read_search and caps["CapEff"] == read_search and caps["CapAmb"] == read_search, caps
        assert caps["NoNewPrivs"] == "1" and caps["Seccomp"] == "2", caps
        assert caps["Uid"].split()[0] == uid, caps
        # Four places refuse; the private /tmp of the unit is its own, and is writable by it (finding).
        assert bad.count("cannot touch") == 4 and "/tmp/x" not in bad and bad.splitlines()[-1] == "lo", bad
        nothing_left()
    attempt("3. while it copies the class has the one capability, no new privileges and a filter, and writes nowhere", the_class_while_it_copies)

    # --- 4. a repository that is not the pinned one -------------------------------------------------------------
    def not_the_pinned_one():
        before = len(snapshots())
        original = machine.succeed(f"cat {PIN}")
        machine.succeed(f"printf '%s\\n' {'2' * 64} > {PIN}")
        lines = run_cycle("data")
        machine.succeed(f"printf '%s' '{original}' > {PIN}")
        finding("run-with-another-pin", " | ".join(lines))
        assert lines[-1] == "END state=aborted copied=0", lines
        # Refused by the class that copies, not for another reason (the run had its room and its mount).
        _, said = sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service'")
        assert "cause Some(Copy(Refused))" in said, said
        assert len(snapshots()) == before, "nothing was written to a repository that is not the pinned one"
        nothing_left()
    attempt("4. a repository that is not the pinned one is refused and nothing is written", not_the_pinned_one)

    # --- 5. a run killed in the middle of the copy ---------------------------------------------------------------
    def killed_in_the_copy():
        before = len(snapshots())
        machine.succeed("cd /mnt/data && rm -f a b && dd if=/dev/urandom of=c bs=1M count=230 2>/dev/null && sync")
        machine.succeed("(printf 'cycle vg=vg0 lv=data\\n' | runuser -u sysdeck-backup -- socat -t 900 - "
                        "UNIX-CONNECT:/run/sysdeck-backup-cycle.sock > /tmp/killed.out 2>&1 &)")
        machine.wait_until_succeeds("pgrep -f '/sysdeck-backup-capture$'", timeout=120)
        machine.sleep(1)
        unit = machine.succeed("systemctl list-units --plain --no-legend --state=running 'sysdeck-backup-cycle@*' | awk '{print $1; exit}'").strip()
        assert unit, "the run is going"
        machine.succeed(f"systemctl kill -s KILL --kill-whom=main {unit}")
        # The leash is cut: the class ends by itself, and the unit of the run sweeps.
        machine.wait_until_succeeds("test -z \"$(pgrep -f '/sysdeck-backup-capture$')\"", timeout=60)
        machine.wait_until_succeeds("test -z \"$(lvs --noheadings -o lv_name @sysdeck_backup)\"", timeout=120)
        finding("class-after-the-leash-is-cut", sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-run-capture@*.service' | tail -n 4")[1].replace("\n", " | "))
        assert len(snapshots()) == before, "a copy that did not finish is not a snapshot"
        nothing_left()
        status, out = sh(f"{RESTIC} check --read-data")
        finding("restic-check-after-the-kill", out.splitlines()[-1] if out else "")
        assert status == 0, out
    attempt("5. a run killed in the middle of the copy: the class ends, no snapshot, nothing left, the repository checks", killed_in_the_copy)

    # --- the end ---------------------------------------------------------------------------------------------------------
    nothing_left()
    assert not failures, f"failed: {failures}"
  '';
}
