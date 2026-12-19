{ pkgs ? import <nixpkgs> { } }:

# The round of maintenance, for real, on a repository with a history (docs/design/backups.md, "The round of
# maintenance"): the module with a repository and a retention, the real unit with no capability, and `restic` as
# the reader that has no code of ours.
#
#   - a repository with eight snapshots of a tree of 20 000 files that changes between them: one round keeps
#     the last three, takes what the others owned, reads **all** the data and finds it whole; the peak memory
#     of the unit is measured here (the number that `MemoryMax=` of the two units is set from);
#   - the process of the round has no capability at all;
#   - a snapshot noted as incomplete is forgotten before retention counts it;
#   - a round started while a copy holds the repository does nothing and the unit does not fail; a copy that
#     is killed leaves a temporary pack, which the next round takes, and the repository still checks.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps.
#   nix-build nix/tests/backups-maintain.nix
let
  gen = pkgs.writeText "gen.py" ''
    import os, random, sys
    root, count, seed, first = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4] == "first"
    rng = random.Random(seed)
    def put(n):
        d = os.path.join(root, "d%03d" % (n % 200))
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, "f%06d" % n), "wb") as f:
            f.write(os.urandom(rng.randint(1024, 16384)))
    if first:
        for n in range(count):
            put(n)
    else:
        for n in rng.sample(range(count), count // 10):
            put(n)
        for n in range(count + seed * 1000, count + seed * 1000 + count // 40):
            put(n)
  '';
  # The tool of the custody wants a terminal: `expect` gives it one, reads the recovery key off the
  # screen as a person reads the paper, and types back the two groups that it is asked for. The key
  # goes to /tmp/recovery and is kept out of the log.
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
  name = "sysdeck-backups-maintain";

  nodes.machine = { pkgs, config, ... }: {
    imports = [ ../module.nix ];
    virtualisation.emptyDiskImages = [ 1024 ];
    virtualisation.memorySize = 3072;
    virtualisation.diskSize = 4096;
    boot.kernelModules = [ "dm_mod" "dm_snapshot" "xfs" "ext4" ];
    services.lvm.enable = true;
    services.sysdeckd.backups = {
      enable = true;
      volumes = { "vg0/data" = "/data"; };
      repository = "/var/lib/sysdeck-backup-repository";
      retention = { last = 3; checkPercent = 100; };
    };
    environment.systemPackages = [ config.programs.sysdeck.package ] ++ (with pkgs; [
      lvm2 xfsprogs util-linux socat restic python3 procps expect
    ]);
  };

  testScript = ''
    import json

    failures = []
    REPO = "/var/lib/sysdeck-backup-repository"
    AS = "runuser -u sysdeck-backup-capture --"
    RESTIC = f"{AS} restic --no-cache -r {REPO} --password-file /tmp/k"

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

    def round_(watch=False):
        """One round of the real unit: its exit status as systemd saw it, and what the last round said.
        With `watch` the process of the round is looked at while it runs."""
        caps = ""
        if watch:
            machine.succeed("systemctl start --no-block sysdeck-backup-maintain.service")
            for _ in range(400):
                _, pid = machine.execute("pgrep -f '/sysdeck-backup-maintain$' | head -n 1")
                if pid.strip():
                    _, caps = machine.execute(f"grep -E '^(Uid|CapBnd|CapEff|CapPrm|CapAmb|NoNewPrivs|Seccomp):' /proc/{pid.strip()}/status")
                    if caps:
                        break
            machine.wait_until_succeeds("systemctl show -p ActiveState --value sysdeck-backup-maintain.service | grep -qE '^(inactive|failed)$'", timeout=900)
            status = int(machine.succeed("systemctl show -p ExecMainStatus --value sysdeck-backup-maintain.service").strip() or 0)
            result = machine.succeed("systemctl show -p Result --value sysdeck-backup-maintain.service").strip()
            status = 0 if result == "success" else status or 1
        else:
            status, _ = sh("systemctl start sysdeck-backup-maintain.service")
        _, said = sh("journalctl -b -o cat --no-pager -u sysdeck-backup-maintain.service | grep -E '^(incomplete|retention|prune|check):|not ready|failed:|policy|pinned' ")
        lines = said.splitlines()
        starts = [i for i, l in enumerate(lines) if l.startswith("incomplete:")]
        mine = lines[starts[-1]:] if starts else lines
        return status, "\n".join(mine), caps


    def leftovers():
        return machine.succeed(f"find {REPO}/data -name '*-tmp-' | wc -l").strip()

    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.succeed("pvcreate -ff -y /dev/vdb && vgcreate vg0 /dev/vdb && lvcreate -L 440M -n data vg0 && mkfs.xfs -q /dev/vg0/data")
    machine.succeed("mkdir -p /mnt/data && mount /dev/vg0/data /mnt/data")

    # --- 1. the repository, and a history of eight snapshots of a tree that changes ------------------------
    def history():
        uid = machine.succeed("id -u sysdeck-backup-capture").strip()
        gid = machine.succeed("id -g sysdeck-backup-capture").strip()
        machine.succeed(f"expect -f ${setupExp} {uid}:{gid}")
        # The key as systemd opens it for a unit, for restic (as the user of the repository) to read.
        machine.succeed("systemd-creds decrypt --name=repokey /etc/sysdeck/backup-repository-key.cred /tmp/k && chown sysdeck-backup-capture /tmp/k && chmod 0400 /tmp/k")
        machine.succeed("mkdir -p /srv/tree && python3 ${gen} /srv/tree 20000 1 first && chown -R sysdeck-backup-capture /srv/tree")
        for n in range(8):
            if n:
                machine.succeed(f"python3 ${gen} /srv/tree 20000 {n + 1} change && chown -R sysdeck-backup-capture /srv/tree")
            machine.succeed(f"{RESTIC} backup /srv/tree >/dev/null 2>&1")
        assert len(snapshots()) == 8
        _, size = sh(f"du -sm {REPO} | cut -f1")
        _, files = sh("find /srv/tree -type f | wc -l")
        finding("history", f"8 snapshots, {files} files in the tree, repository {size} MiB")
        assert sh(f"{RESTIC} check")[0] == 0
    attempt("1. a repository with a history of eight snapshots", history)

    # --- 2. one round: keeps the last three, frees the rest, reads all the data -----------------------------------
    def the_round():
        before = int(machine.succeed(f"du -sm {REPO} | cut -f1").strip())
        status, said, caps = round_(watch=True)
        finding("round", said.replace("\n", " | "))
        assert status == 0, (status, said)
        assert "retention: forgotten=5" in said and "check: errors=0 warnings=0" in said, said
        after = int(machine.succeed(f"du -sm {REPO} | cut -f1").strip())
        finding("space", f"{before} MiB before, {after} MiB after")
        assert after < before, (before, after)
        assert len(snapshots()) == 3
        status, out = sh(f"{RESTIC} check --read-data")
        assert status == 0 and "no errors were found" in out, out
        assert leftovers() == "0"
        _, peak = sh("journalctl -b -o cat --no-pager -u sysdeck-backup-maintain.service | grep -o '[0-9.]*[KMG] memory peak' | tail -n 1")
        finding("memory-peak-of-the-round", peak)
        finding("process-of-the-round", caps.strip().replace("\n", " | ") or "(not caught)")
        assert caps, "the process of the round was not caught while it ran"
        if caps:
            zero = "0000000000000000"
            fields = {l.split(":")[0]: l.split(":")[1].strip() for l in caps.splitlines()}
            assert fields["CapEff"] == zero and fields["CapBnd"] == zero and fields["CapAmb"] == zero, fields
            assert fields["NoNewPrivs"] == "1" and fields["Seccomp"] == "2", fields
    attempt("2. a round keeps the last three, frees the rest, reads all the data and has no capability", the_round)

    # --- 3. a snapshot noted as incomplete is forgotten ----------------------------------------------------------------
    def incomplete():
        listed = snapshots()
        noted = listed[0]["id"]
        machine.succeed(f"{AS} sh -c 'umask 077; echo {noted} > {REPO}/sysdeck-incomplete'")
        status, said, _ = round_()
        finding("round-with-an-incomplete-one", said.replace("\n", " | "))
        assert status == 0 and "incomplete: forgotten=1 gone=0 kept=0" in said, said
        left = [s["id"] for s in snapshots()]
        assert noted not in left and len(left) == 2, left
        assert sh(f"test -e {REPO}/sysdeck-incomplete")[0] != 0, "the list is gone with its last entry"
        assert sh(f"{RESTIC} check")[0] == 0
    attempt("3. a snapshot noted as incomplete is forgotten before retention counts it", incomplete)

    # --- 4. a round while something holds the repository -----------------------------------------------------------
    def held():
        before = len(snapshots())
        # What a copy does while it writes: it holds the lock of the runs, shared.
        machine.succeed(f"({AS} flock -s {REPO}/sysdeck-lock sleep 300 >/dev/null 2>&1 &)")
        machine.wait_until_succeeds(f"lslocks -n -o PATH | grep -q {REPO}/sysdeck-lock", timeout=30)
        status, said, _ = round_()
        finding("round-while-the-repository-is-held", said.replace("\n", " | "))
        assert status == 0, "75 is not a failure of the unit"
        assert "retention: stopped by a guard: Locked" in said and "prune: not run" in said, said
        assert len(snapshots()) == before, "nothing was forgotten while a run held the repository"
        _, result = sh("systemctl show -p Result --value sysdeck-backup-maintain.service")
        finding("result-of-the-unit-after-a-round-that-found-it-held", result)
        assert result == "success", result
        machine.execute("pkill -x sleep; pkill -x flock")
        status, said, _ = round_()
        assert status == 0 and "retention: forgotten=0" in said and "check: errors=0" in said, said
    attempt("4. a round while something holds the repository does nothing and the unit does not fail", held)

    # --- 5. a copy that is killed in the middle leaves a temporary pack, which the next round takes -------------
    def cut():
        machine.execute("pkill -x sleep; pkill -x flock")  # whatever step 4 left
        before = len(snapshots())
        status, out = sh("cd /mnt/data && (dd if=/dev/urandom of=c bs=1M count=230 && dd if=/dev/urandom of=d bs=1M count=80 && sync); s=$?; df -m /mnt/data; exit $s")
        assert status == 0, out
        machine.succeed("(printf 'cycle vg=vg0 lv=data\\n' | runuser -u sysdeck-backup -- socat -t 900 - "
                        "UNIX-CONNECT:/run/sysdeck-backup-cycle.sock > /tmp/long.out 2>&1 &)")
        # The run is killed the moment the copy has begun to write a pack, which is a temporary file until
        # it is whole: in the same shell, so that no round trip of the test is in the way.
        machine.wait_until_succeeds("systemctl list-units --plain --no-legend --state=running 'sysdeck-backup-cycle@*' | grep -q .", timeout=120)
        unit = machine.succeed("systemctl list-units --plain --no-legend --state=running 'sysdeck-backup-cycle@*' | awk '{print $1; exit}'").strip()
        machine.succeed(f"timeout 180 sh -c 'until find {REPO}/data -name \"*-tmp-\" | grep -q .; do sleep 0.01; done; systemctl kill -s KILL --kill-whom=main {unit}'")
        machine.wait_until_succeeds("test -z \"$(pgrep -f '/sysdeck-backup-capture$')\"", timeout=60)
        machine.wait_until_succeeds("test -z \"$(lvs --noheadings -o lv_name @sysdeck_backup)\"", timeout=120)
        cut = leftovers()
        finding("temporary-packs-of-the-cut-copy", cut)
        assert int(cut) >= 1, "a copy killed in the middle leaves its temporary pack"
        status, said, _ = round_()
        finding("round-after-the-cut", said.replace("\n", " | "))
        assert status == 0 and "check: errors=0" in said, said
        assert leftovers() == "0", "the round takes what the cut copy left"
        assert len(snapshots()) == before
        status, out = sh(f"{RESTIC} check --read-data")
        assert status == 0 and "no errors were found" in out, out
    attempt("5. a copy killed in the middle leaves a temporary pack that the next round takes", cut)

    # --- the end -------------------------------------------------------------------------------------------------------------
    assert not failures, f"failed: {failures}"
  '';
}
