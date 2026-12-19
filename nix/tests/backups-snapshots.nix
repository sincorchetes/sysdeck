{ pkgs ? import <nixpkgs> { } }:

# The first battery of the backups record (docs/design/backups.md, "LVM exit condition"): what the
# tools that hold up a consistent copy really do, on a real kernel, before any code of ours is
# written on top of an assumption. It uses no program of sysdeck: LVM (classic and thin), `fsfreeze`,
# XFS and ext4 on loop-free virtual disks, and `rustic` (the program of the same library the
# repository crate links, an older version: its behavior with locks, a missing destination and a
# killed run is what is looked at).
#
# Each experiment prints `FINDING <key>: <what was seen>`, which `docs/design/backups.md` records,
# and asserts only what must hold for the design to be safe: a frozen file system can always be
# thawed, a snapshot can always be removed, nothing of ours is left behind.
#   nix-build nix/tests/backups-snapshots.nix
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-snapshots";

  nodes.machine = { pkgs, ... }: {
    virtualisation.emptyDiskImages = [ 1024 ];
    virtualisation.memorySize = 2048;
    boot.kernelModules = [ "dm_mod" "dm_snapshot" "dm_thin_pool" "xfs" "ext4" ];
    services.lvm.enable = true;
    services.lvm.boot.thin.enable = true;
    environment.systemPackages = with pkgs; [
      lvm2 thin-provisioning-tools xfsprogs e2fsprogs util-linux psmisc rustic
    ];
  };

  testScript = ''

    failures = []
    findings = []

    def sh(cmd):
        """Runs a command as root; the status and what it said."""
        status, out = machine.execute(cmd + " 2>&1")
        return status, out.strip()

    def finding(key, value):
        findings.append((key, value))
        print(f"FINDING {key}: {value}")

    def attempt(name, body):
        try:
            body()
            print(f"PASS {name}")
        except Exception as error:
            print(f"FAIL {name}: {str(error)[:800]}")
            failures.append(name)

    def writer_is_blocked(mount):
        """Starts a write in the background and says whether it is stuck, in the uninterruptible
        state of a frozen file system (a `timeout` cannot kill it: it ends when the thaw comes).
        The caller thaws; `writer_finished` then waits for the writer."""
        machine.succeed(f"(touch {mount}/probe-write-blocked >/dev/null 2>&1 & echo $! > /tmp/probe.pid)")
        machine.sleep(1)
        _, state = sh("ps -o stat= -p $(cat /tmp/probe.pid)")
        finding(f"state-of-a-writer-on-a-frozen-fs {mount}", repr(state))
        return state.startswith("D")

    def writer_finished():
        status, _ = sh("for i in $(seq 1 50); do kill -0 $(cat /tmp/probe.pid) 2>/dev/null || exit 0; sleep 0.2; done; exit 1")
        return status == 0

    def thawed(mount):
        """True if a write to the mount returns at once."""
        status, _ = sh(f"timeout 5 touch {mount}/probe-write")
        return status == 0

    def nothing_left(also=()):
        """Only the volumes the test made itself are in the group."""
        _, out = sh("lvs --noheadings -o lv_name vg")
        names = sorted(n for n in out.split() if n)
        left = [n for n in names if n not in ("ext", "xfs", "pool", "tv", "txfs") and n not in also]
        assert not left, f"left behind: {left}"

    machine.start()
    machine.wait_for_unit("multi-user.target")

    # --- the disks -------------------------------------------------------------------------
    machine.succeed("pvcreate -ff -y /dev/vdb && vgcreate vg /dev/vdb")
    machine.succeed("lvcreate -L 96M -n ext vg && mkfs.ext4 -q /dev/vg/ext")
    machine.succeed("lvcreate -L 320M -n xfs vg && mkfs.xfs -q /dev/vg/xfs")
    machine.succeed("mkdir -p /mnt/ext /mnt/xfs /mnt/snap && mount /dev/vg/ext /mnt/ext && mount /dev/vg/xfs /mnt/xfs")
    finding("versions", sh("lvm version | tr '\\n' ' '; uname -r")[1])

    # --- 1. does making a snapshot freeze the origin? ---------------------------------------
    # A file is written and not synced; the snapshot is taken at once. If the snapshot has the
    # whole file, the origin was flushed (frozen) by the snapshot; if it does not, the snapshot
    # is only crash-consistent.
    def dirty_before_snapshot(name, mount, options):
        seen = []
        for _ in range(6):
            machine.succeed(f"rm -f {mount}/dirty; dd if=/dev/urandom of={mount}/dirty bs=1M count=6 2>/dev/null")
            machine.succeed(f"lvcreate -s -L 24M -n s vg/{name} >/dev/null")
            status, out = sh(f"mount -o {options} /dev/vg/s /mnt/snap")
            if status != 0:
                seen.append(f"mount failed: {out[:120]}")
            else:
                _, size = sh("stat -c %s /mnt/snap/dirty")
                seen.append(size)
                machine.succeed("umount /mnt/snap")
            machine.succeed("lvremove -f vg/s >/dev/null")
        return seen

    def freeze_by_snapshot():
        for name, mount, options in [("ext", "/mnt/ext", "ro"), ("xfs", "/mnt/xfs", "ro,nouuid")]:
            seen = dirty_before_snapshot(name, mount, options)
            finding(f"snapshot-without-freeze {name}", f"sizes of a 6 MiB file written just before: {seen}")
        nothing_left()
    attempt("1. a snapshot without a freeze: what is in it", freeze_by_snapshot)

    # --- 2. a snapshot while an explicit freeze holds the file system --------------------------
    def snapshot_of_a_frozen_fs():
        for name, mount, options in [("ext", "/mnt/ext", "ro"), ("xfs", "/mnt/xfs", "ro,nouuid")]:
            machine.succeed(f"rm -f {mount}/dirty; dd if=/dev/urandom of={mount}/dirty bs=1M count=6 2>/dev/null")
            machine.succeed(f"fsfreeze -f {mount}")
            try:
                status, out = sh("timeout 20 lvcreate -s -L 24M -n s vg/" + name)
                finding(f"snapshot-of-a-frozen-fs {name}", f"exit {status} in at most 20 s: {out[:160]}")
            finally:
                machine.succeed(f"fsfreeze -u {mount}")
            sh("lvremove -f vg/s")
            assert thawed(mount), f"{mount} is still frozen"
        nothing_left()
    attempt("2. a snapshot made while the fs is frozen by us, and the thaw", snapshot_of_a_frozen_fs)

    # --- 3. the freeze itself: under load, a process that holds the mount, the thaw ------------
    def freeze_under_load():
        for name, mount in [("ext", "/mnt/ext"), ("xfs", "/mnt/xfs")]:
            machine.succeed(f"(cd {mount} && while true; do dd if=/dev/zero of=load bs=64k count=64 conv=fsync 2>/dev/null; done) >/dev/null 2>&1 & echo $! > /tmp/load.pid")
            machine.succeed(f"(cd {mount} && sleep 600) >/dev/null 2>&1 & echo $! > /tmp/holder.pid")
            _, took = sh(f"bash -c 'time -p timeout 15 fsfreeze -f {mount}' 2>&1 | grep real")
            finding(f"freeze-under-load {name}", f"fsfreeze -f took: {took}")
            blocked = writer_is_blocked(mount)
            finding(f"freeze-blocks-writers {name}", str(blocked))
            machine.succeed(f"fsfreeze -u {mount}")
            machine.succeed("kill $(cat /tmp/load.pid) $(cat /tmp/holder.pid); wait; true")
            assert thawed(mount)
            assert writer_finished(), "the blocked writer did not finish after the thaw"
            assert blocked, "the freeze did not stop a writer"
    attempt("3. a freeze under write load, with a process holding the mount", freeze_under_load)

    # --- 4. the freezer dies: the freeze stays (so the thaw must come from somewhere else) ---
    def freeze_outlives_its_process():
        machine.succeed("fsfreeze -f /mnt/ext")
        still = writer_is_blocked("/mnt/ext")
        finding("freeze-outlives-the-freezer", f"after fsfreeze exited, a write blocks: {still}")
        machine.succeed("fsfreeze -u /mnt/ext")
        assert thawed("/mnt/ext")
        assert writer_finished(), "the blocked writer did not finish after the thaw"
        assert still, "the freeze went away with its process, which the design does not assume"
    attempt("4. the freeze stays after the process that made it is gone", freeze_outlives_its_process)

    # --- 5. a snapshot that fails after the freeze: the thaw is still possible ---------------
    def failed_snapshot_after_freeze():
        # LVM does not refuse a snapshot that is larger than the origin: it makes it smaller.
        status, out = sh("lvcreate -s -L 900G -n toobig vg/xfs")
        finding("snapshot-larger-than-the-origin", f"exit {status}: {out[:160]}")
        sh("lvremove -f vg/toobig")
        # A snapshot that really fails (the name is taken) while the file system is frozen.
        machine.succeed("fsfreeze -f /mnt/xfs")
        status, out = sh("lvcreate -s -L 24M -n ext vg/xfs")
        finding("snapshot-fails-after-freeze", f"exit {status}: {out[:140]}")
        machine.succeed("fsfreeze -u /mnt/xfs")
        assert status != 0, "the snapshot with a name that is taken was made"
        assert thawed("/mnt/xfs")
        nothing_left()
    attempt("5. a snapshot that fails while frozen, then the thaw", failed_snapshot_after_freeze)

    # --- 6. the ways to mount a snapshot read-only -------------------------------------------
    def mounts_of_a_snapshot():
        for name, mount, tries in [
            ("xfs", "/mnt/xfs", ["ro", "ro,nouuid", "ro,norecovery,nouuid"]),
            ("ext", "/mnt/ext", ["ro", "ro,noload", "ro,noload,nosuid,nodev,noexec"]),
        ]:
            for perm in ("rw", "r"):
                machine.succeed(f"dd if=/dev/urandom of={mount}/data bs=1M count=2 2>/dev/null")
                machine.succeed(f"lvcreate -s -p {perm} -L 24M -n s vg/{name} >/dev/null")
                for options in tries:
                    status, out = sh(f"mount -o {options} /dev/vg/s /mnt/snap")
                    finding(f"mount {name} snapshot -p {perm} -o {options}", f"exit {status} {out[:110]}")
                    if status == 0:
                        sh("umount /mnt/snap")
                machine.succeed("lvremove -f vg/s >/dev/null")
        nothing_left()
    attempt("6. mounting a snapshot read-only: which options work", mounts_of_a_snapshot)

    # --- 7. a private mount namespace: it goes away with the process, and the snapshot after it -
    def private_namespace():
        machine.succeed("lvcreate -s -L 24M -n s vg/xfs >/dev/null")
        machine.succeed("(unshare -m sh -c 'mount -o ro,nouuid /dev/vg/s /mnt/snap && echo in > /tmp/ns.up && sleep 8' >/dev/null 2>&1 &) ; sleep 2")
        machine.succeed("test -f /tmp/ns.up")
        visible = sh("findmnt /mnt/snap")[0] == 0
        finding("namespace-mount-visible-to-the-host", str(visible))
        status, out = sh("lvremove -f vg/s")
        finding("lvremove-while-a-namespace-has-it-mounted", f"exit {status}: {out[:140]}")
        machine.sleep(8)
        status2, out2 = sh("lvremove -f vg/s")
        finding("lvremove-after-the-namespace-is-gone", f"exit {status2}: {out2[:100]}")
        sh("lvremove -f vg/s")
        nothing_left()
        assert not visible, "a mount made in a private namespace is visible to the host"
    attempt("7. a private mount namespace, and removing the snapshot", private_namespace)

    # --- 8. a classic snapshot that overflows ------------------------------------------------
    def classic_overflow():
        machine.succeed("lvcreate -s -L 4M -n s vg/ext >/dev/null")
        machine.succeed("dd if=/dev/urandom of=/mnt/ext/storm bs=1M count=30 conv=fsync 2>/dev/null")
        machine.sleep(2)
        _, report = sh("lvs --reportformat json -o lv_name,lv_attr,snap_percent,lv_snapshot_invalid,data_percent vg/s")
        finding("classic-overflow-lvs-json", report.replace("\n", " ")[:300])
        status, out = sh("dd if=/dev/vg/s of=/dev/null bs=1M count=4")
        finding("classic-overflow-read-of-the-snapshot", f"exit {status}: {out[-120:]}")
        status, out = sh("mount -o ro /dev/vg/s /mnt/snap")
        finding("classic-overflow-mount", f"exit {status}: {out[:120]}")
        status, out = sh("lvremove -f vg/s")
        finding("classic-overflow-lvremove", f"exit {status}: {out[:120]}")
        machine.succeed("rm -f /mnt/ext/storm")
        assert status == 0, "an invalid snapshot could not be removed"
        nothing_left()
    attempt("8. a classic snapshot that fills up: how it shows and that it can be removed", classic_overflow)

    # --- 9. thin: a pool, a thin volume, a thin snapshot, the tag, the activation ---------------
    def thin_snapshot():
        machine.succeed("lvcreate --type thin-pool -L 160M --poolmetadatasize 8M -n pool vg >/dev/null")
        machine.succeed("lvcreate -V 320M -T vg/pool -n tv >/dev/null && mkfs.xfs -q /dev/vg/tv")
        machine.succeed("mkdir -p /mnt/tv && mount /dev/vg/tv /mnt/tv && dd if=/dev/urandom of=/mnt/tv/data bs=1M count=6 2>/dev/null")
        status, out = sh("lvcreate -s -n tsnap --addtag sysdeck_backup vg/tv")
        finding("thin-snapshot-create", f"exit {status}: {out[:140]}")
        _, attrs = sh("lvs --noheadings -o lv_name,lv_attr,lv_tags vg/tsnap")
        finding("thin-snapshot-attrs", attrs)
        status, out = sh("mount -o ro,nouuid /dev/vg/tsnap /mnt/snap")
        finding("thin-snapshot-mount-without-activation", f"exit {status}: {out[:100]}")
        status, out = sh("lvchange -ay -K vg/tsnap")
        finding("thin-snapshot-activate-with-K", f"exit {status}: {out[:100]}")
        status, out = sh("mount -o ro,nouuid /dev/vg/tsnap /mnt/snap")
        finding("thin-snapshot-mount-after-activation", f"exit {status}: {out[:100]}")
        _, size = sh("stat -c %s /mnt/snap/data")
        finding("thin-snapshot-has-the-file", size)
        sh("umount /mnt/snap")
        _, tagged = sh("lvs --noheadings -o lv_name @sysdeck_backup")
        finding("select-by-tag", tagged)
        _, pool = sh("lvs --reportformat json -o lv_name,data_percent,metadata_percent vg/pool")
        finding("thin-pool-usage-json", pool.replace("\n", " ")[:260])
        assert "tsnap" in tagged
        status, out = sh("lvremove -f vg/tsnap")
        assert status == 0, out
        nothing_left()
    attempt("9. a thin snapshot: tag, activation, mount, usage, removal", thin_snapshot)

    # --- 10. a thin pool that fills ---------------------------------------------------------------
    def thin_full():
        sh("lvchange --errorwhenfull n vg/pool")
        status, out = sh("timeout 20 dd if=/dev/urandom of=/mnt/tv/fill bs=1M count=260 conv=fsync")
        finding("thin-pool-full-default-policy", f"dd exit {status} (124 means it waited for space for 20 s): {out[-100:]}")
        sh("pkill dd; true")
        _, pool = sh("lvs --noheadings -o data_percent,metadata_percent vg/pool")
        finding("thin-pool-usage-when-full", pool)
        sh("lvchange --errorwhenfull y vg/pool")
        status, out = sh("timeout 20 dd if=/dev/urandom of=/mnt/tv/fill2 bs=1M count=260 conv=fsync")
        finding("thin-pool-full-errorwhenfull", f"dd exit {status}: {out[-100:]}")
        sh("rm -f /mnt/tv/fill /mnt/tv/fill2; sync")
        status, out = sh("lvextend -L +24M vg/pool")
        finding("thin-pool-extend-after-full", f"exit {status}: {out[:100]}")
    attempt("10. a thin pool that fills: what the writers see", thin_full)

    # --- 11. rustic: locks, a destination that is not there, a killed run ----------------------------
    def rustic():
        env = "RUSTIC_PASSWORD=pw RUSTIC_NO_PROGRESS=true"
        R = f"{env} rustic -r /srv/repo --no-cache"
        finding("rustic-version", sh("rustic --version")[1])
        machine.succeed("mkdir -p /srv/data && dd if=/dev/urandom of=/srv/data/big bs=1M count=24 2>/dev/null && echo hello > /srv/data/small")
        status, out = sh(f"{env} rustic -r /srv/nowhere --no-cache snapshots")
        finding("rustic-missing-repository", f"exit {status}: {out[-160:]}")
        machine.succeed("mkdir -p /srv/empty")
        status, out = sh(f"{env} rustic -r /srv/empty --no-cache snapshots")
        finding("rustic-empty-directory-in-place-of-the-repository", f"exit {status}: {out[-160:]}")
        status, out = sh(f"{R} init")
        finding("rustic-init", f"exit {status}: {out[-120:]}")
        assert status == 0, out
        status, out = sh(f"{R} backup /srv/data --as-path /data")
        finding("rustic-backup", f"exit {status}: {out[-120:]}")
        assert status == 0, out
        status, out = sh(f"{R} check --read-data")
        finding("rustic-check-read-data", f"exit {status}: {out[-100:]}")
        assert status == 0, out
        status, out = sh(f"{env} rustic -r /srv/repo --no-cache --password wrong snapshots")
        finding("rustic-wrong-password", f"exit {status}: {out[-120:]}")
        # A backup that is slow (its data comes in slowly through stdin), so that it can be caught
        # in the middle: killed with -9, it must leave no snapshot, and the next run must work.
        slow = "for i in 1 2 3 4 5 6 7 8; do head -c 262144 /dev/urandom; sleep 1; done"
        machine.succeed(f"(({slow}) | {R} backup --stdin-filename slow.bin - >/tmp/killed.log 2>&1 & echo $! > /tmp/rustic.pid)")
        machine.sleep(3)
        _, locks = sh("ls /srv/repo/locks")
        finding("rustic-locks-during-a-backup", f"files in locks/ while a backup runs: {locks!r}")
        status, out = sh(f"{R} forget --keep-last 1 --prune")
        finding("rustic-prune-during-a-backup", f"exit {status}: {out[-200:]}")
        sh("kill -9 $(cat /tmp/rustic.pid); sleep 1")
        _, snaps = sh(f"{R} snapshots")
        finding("rustic-snapshots-after-a-kill", snaps[-200:].replace("\n", " | "))
        assert "total: 1 snapshot(s)" in snaps, "a run that was killed left a snapshot: " + snaps[-300:]
        _, locks = sh("ls /srv/repo/locks")
        finding("rustic-locks-after-a-kill", repr(locks))
        status, out = sh(f"{R} backup /srv/data --as-path /data")
        finding("rustic-backup-after-a-kill", f"exit {status}: {out[-120:]}")
        status, out = sh(f"{R} check")
        finding("rustic-check-after-a-kill", f"exit {status}: {out[-120:]}")
        # What comes out of a snapshot mount: the read-only copy is what is backed up.
        machine.succeed("lvcreate -s -L 24M -n s vg/xfs >/dev/null && mount -o ro,nouuid /dev/vg/s /mnt/snap")
        status, out = sh(f"{R} backup /mnt/snap --as-path /xfs")
        finding("rustic-backup-of-a-read-only-snapshot", f"exit {status}: {out[-120:]}")
        sh("umount /mnt/snap; lvremove -f vg/s")
        nothing_left()
    attempt("11. rustic: missing destination, locks, a killed run, a read-only source", rustic)

    # --- the end: nothing frozen, nothing left ------------------------------------------------------
    def clean_end():
        for mount in ("/mnt/ext", "/mnt/xfs"):
            assert thawed(mount), f"{mount} is frozen at the end"
        sh("umount /mnt/snap; umount /mnt/tv")
        _, mounts = sh("grep -c '/dev/mapper/vg-s' /proc/mounts")
        assert mounts in ("0", ""), f"a snapshot is still mounted: {mounts}"
    attempt("12. nothing is frozen and no snapshot is mounted at the end", clean_end)

    print("=== FINDINGS ===")
    for key, value in findings:
        print(f"{key}: {value}")
    assert not failures, "FAILED: " + ", ".join(failures)
  '';
}
