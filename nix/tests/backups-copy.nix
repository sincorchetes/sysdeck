{ pkgs ? import <nixpkgs> { } }:

# The whole copy, for real (docs/design/backups.md, "The unit of the class that copies"): the module with a
# repository, `sysdeck-backup-custody` sealing the key and making and pinning it, a run through the real units on a real kernel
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
#   - what a copy leaves out: the fixed list at the root of the volume and what the module says, with the same
#     names below the root kept; a list that is wrong stops the copy, says one word and writes nothing.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps.
#   nix-build nix/tests/backups-copy.nix
let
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
      exclude = [ "*.swp" ];
      excludeFor."vg0/data" = [ "/skip" ];
    };
    # `sysdeck-backup-custody`, which root runs once, is among the programs of the package.
    environment.systemPackages = [ config.programs.sysdeck.package ] ++ (with pkgs; [
      lvm2 thin-provisioning-tools xfsprogs e2fsprogs util-linux socat restic expect
    ]);
  };

  testScript = ''
    import json

    failures = []
    REPO = "/var/lib/sysdeck-backup-repository"
    CRED = "/etc/sysdeck/backup-repository-key.cred"
    RECORD = "/etc/sysdeck/backup-recovery-confirmed"
    KEY = "/tmp/k"  # the key as systemd gives it to a unit, read by restic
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

    # --- 1. the key is put in custody: sealed, the repository made with it, pinned, the recovery key confirmed --
    def custody():
        uid = machine.succeed("id -u sysdeck-backup-capture").strip()
        gid = machine.succeed("id -g sysdeck-backup-capture").strip()
        # Before it, no program of the backups starts: there is no pin and no recovery key.
        assert sh("systemctl start sysdeck-backup-maintain.service")[0] != 0
        status, out = sh(f"expect -f ${setupExp} {uid}:{gid}")
        finding("setup", out.replace("\n", " | ")[:400])
        assert status == 0 and "recovery key: confirmed" in out, out
        _, said = sh("sysdeck-backup-custody status")
        finding("status", said.replace("\n", " | "))
        assert sh("sysdeck-backup-custody status")[0] == 0, said
        assert "sealed: host" in said or "sealed: tpm2" in said, said
        pinned = machine.succeed(f"cat {PIN}").strip()
        _, stat = sh(f"stat -c '%n %U:%G %a' {REPO} {REPO}/config {REPO}/sysdeck-marker {PIN} {CRED} {RECORD}")
        finding("owners", stat.replace("\n", " | "))
        want = {
            REPO: ("sysdeck-backup-capture:sysdeck-backup-capture", "700"),
            f"{REPO}/config": ("sysdeck-backup-capture:sysdeck-backup-capture", "644"),
            f"{REPO}/sysdeck-marker": ("sysdeck-backup-capture:sysdeck-backup-capture", "600"),
            PIN: ("root:root", "644"),
            CRED: ("root:root", "600"),
            RECORD: ("root:root", "644"),
        }
        for line in stat.splitlines():
            name, owner, mode = line.split()
            assert (owner, mode) == want[name], f"{name}: {owner} {mode}"
        assert pinned in machine.succeed(f"cat {RECORD}")
        assert sh("test -e /etc/sysdeck/backup-repository-key")[0] != 0, "no key was ever a file"
        # The key, opened as systemd opens it for a unit; restic reads the repository with it, and with
        # the recovery key as it was shown.
        machine.succeed(f"systemd-creds decrypt --name=repokey {CRED} {KEY} && chmod 0400 {KEY}")
        assert sh(f"{RESTIC} cat config")[0] == 0, "restic opens the repository that the tool made"
        status, out = sh(f"restic --no-cache -r {REPO} --password-file /tmp/recovery cat config")
        assert status == 0, f"the recovery key opens it, as it was shown: {out}"
        status, out = sh(f"expect -f ${setupExp} {uid}:{gid}")
        assert status != 0 and "already there" in out, out
        machine.wait_for_unit("sysdeck-backup-run-capture.socket")
    attempt("1. the key is put in custody, sealed, and the recovery key confirmed; nothing is done twice", custody)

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
        # The class does not start: the recovery key was confirmed for the repository that was pinned, and the
        # pin is another now. The run had its room and its mount; it is the class that said no.
        _, said = sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service'")
        assert 'cause Some("Copy(Failed)")' in said, said
        _, refused = sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-run-capture@*.service'")
        assert "not ready: Recovery" in refused, refused
        assert len(snapshots()) == before, "nothing was written to a repository that is not the pinned one"
        nothing_left()
    attempt("4. a repository that is not the pinned one is refused and nothing is written", not_the_pinned_one)

    # --- 5. a run killed in the middle of the copy ---------------------------------------------------------------
    def killed_in_the_copy():
        before = len(snapshots())
        machine.succeed("cd /mnt/data && rm -f a b && dd if=/dev/urandom of=c bs=1M count=230 2>/dev/null && sync")
        machine.succeed("(printf 'cycle vg=vg0 lv=data\\n' | runuser -u sysdeck-backup -- socat -t 900 - "
                        "UNIX-CONNECT:/run/sysdeck-backup-cycle.sock > /tmp/killed.out 2>&1 &)")
        # The run is killed the moment the copy has begun to write a pack, which is a temporary file until
        # it is whole: in the same shell, so that no round trip of the test is in the way.
        machine.wait_until_succeeds("systemctl list-units --plain --no-legend --state=running 'sysdeck-backup-cycle@*' | grep -q .", timeout=120)
        unit = machine.succeed("systemctl list-units --plain --no-legend --state=running 'sysdeck-backup-cycle@*' | awk '{print $1; exit}'").strip()
        machine.succeed(f"timeout 180 sh -c 'until find {REPO}/data -name \"*-tmp-\" | grep -q .; do sleep 0.01; done; systemctl kill -s KILL --kill-whom=main {unit}'")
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

    # --- 6. what a copy leaves out ---------------------------------------------------------------------------------
    EXCLUDE = "/etc/sysdeck/backup-exclude"

    def excluded_paths():
        machine.succeed("cd /mnt/data && rm -f c && mkdir -p nix/store tmp var/cache var/tmp sub/tmp sub/var/cache skip sub/skip && "
                        "for f in nix/store/n tmp/t var/cache/c var/tmp/v sub/tmp/kept sub/var/cache/kept2 notes.swp skip/s "
                        "sub/skip/kept3 sub/y.swp keep.txt; do echo x > $f; done && sync")
        assert machine.succeed(f"cat {EXCLUDE}") == "*: *.swp\nvg0/data: /skip\n"
        before = len(snapshots())
        lines = run_cycle("data")
        finding("run-with-exclusions", " | ".join(lines))
        assert lines[-1].startswith("END state=done copied=1"), lines
        snap = lines[-1].split("snapshot=")[1]
        _, listing = sh(f"{RESTIC} ls {snap}")
        seen = set(listing.splitlines())
        gone = ["/data/nix/store/n", "/data/tmp/t", "/data/var/cache/c", "/data/var/tmp/v",
                "/data/notes.swp", "/data/sub/y.swp", "/data/skip/s"]
        kept = ["/data/sub/tmp/kept", "/data/sub/var/cache/kept2", "/data/sub/skip/kept3", "/data/keep.txt"]
        finding("left-out", ", ".join(p for p in gone if p not in seen))
        finding("kept", ", ".join(p for p in kept if p in seen))
        assert not [p for p in gone if p in seen], [p for p in gone if p in seen]
        assert all(p in seen for p in kept), [p for p in kept if p not in seen]
        assert len(snapshots()) == before + 1
        _, said = sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-run-capture@*.service' | grep '^excluded:' | tail -n 1")
        assert said == "excluded: 4 built-in, 2 listed", said
        nothing_left()
    attempt("6. a copy leaves out the fixed list and what the module says, and keeps the same names below the root", excluded_paths)

    # --- 7. a list that is wrong stops the copy ----------------------------------------------------------------------
    def a_wrong_list():
        original = machine.succeed(f"cat {EXCLUDE}")
        machine.succeed(f"cp {EXCLUDE} /tmp/exclude.good && printf 'a secret name\\n' > {EXCLUDE}")
        before = len(snapshots())
        lines = run_cycle("data")
        machine.succeed(f"cp /tmp/exclude.good {EXCLUDE}")
        finding("run-with-a-wrong-list", " | ".join(lines))
        assert lines[-1] == "END state=aborted copied=0", lines
        _, refused = sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-run-capture@*.service'")
        assert "not ready: Exclude" in refused, refused
        _, everywhere = sh("journalctl -b -o cat --no-pager")
        assert "a secret name" not in everywhere, "what the list says is not repeated"
        assert len(snapshots()) == before, "nothing was written"
        nothing_left()
        lines = run_cycle("data")
        assert lines[-1].startswith("END state=done copied=1"), lines
        assert machine.succeed(f"cat {EXCLUDE}") == original
    attempt("7. a list that is wrong stops the copy, says one word and writes nothing; the right one copies again", a_wrong_list)

    # --- the end ---------------------------------------------------------------------------------------------------------
    nothing_left()
    assert not failures, f"failed: {failures}"
  '';
}
