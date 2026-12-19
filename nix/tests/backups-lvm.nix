{ pkgs ? import <nixpkgs> { } }:

# The real commands under the snapshot layer (docs/design/backups.md, "Snapshot runs"): the run of
# `sysdeck-backup-snap` and its sweep, driven through `sysdeck-backup-lvm` against a real kernel,
# real LVM (classic and thin), real XFS and ext4 and a real mount. The probe stands in for the copy
# (`cp -a`, then it holds the snapshot mounted and watched for as long as the test wants); the
# units and their capabilities are a later step, so everything here runs as root.
#
#   - the whole run on each of the four kinds of volume: the copy is the origin, and nothing of
#     ours is left (no snapshot, no mount, no journal, no lock);
#   - a run killed with SIGKILL in the middle of the copy: the sweep leaves it alone while it lives
#     and takes the mount and the snapshot once it is dead, with the origin intact;
#   - names that look like ours and are not (no tag, other name) are shown and never touched;
#   - a classic snapshot that overflows is seen as invalid, the run stops, and nothing is left;
#   - a thin pool driven to the abort threshold by another volume: the run stops, our snapshot goes,
#     and the other volume still writes;
#   - a power cut (the virtual machine killed with no shutdown) in the middle of a run: after the
#     start, with `/run` empty, the sweep goes by name and tag alone.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps.
#   nix-build nix/tests/backups-lvm.nix
let
  probe = pkgs.callPackage ../package.nix { crates = [ "sysdeck-backup-lvm" ]; };
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-lvm";

  nodes.machine = { pkgs, ... }: {
    virtualisation.emptyDiskImages = [ 1024 ];
    virtualisation.memorySize = 2048;
    boot.kernelModules = [ "dm_mod" "dm_snapshot" "dm_thin_pool" "xfs" "ext4" ];
    services.lvm.enable = true;
    services.lvm.boot.thin.enable = true;
    environment.systemPackages = [ probe ] ++ (with pkgs; [
      lvm2 thin-provisioning-tools xfsprogs e2fsprogs util-linux coreutils diffutils
    ]);
  };

  testScript = ''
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
            print(f"FAIL {name}: {str(error)[:1200]}")
            failures.append(name)

    def probe(args):
        """One run of the probe, as root; the status and everything it printed."""
        return sh("sysdeck-backup-lvm-probe " + args)

    def left():
        """What of ours is on the machine: tagged volumes, mounts of ours, journals."""
        _, snaps = sh("lvs --noheadings -o lv_name @sysdeck_backup")
        _, mounts = sh("grep /run/sysdeck-backup /proc/self/mountinfo")
        _, states = sh("ls /run/sysdeck-backup/ 2>/dev/null | grep -E '[.](state|state[.]new)$'")
        return snaps.split(), mounts.splitlines(), states.split()

    def nothing_left():
        snaps, mounts, states = left()
        assert not snaps and not mounts and not states, f"left: {snaps} {mounts} {states}"

    def start_run(tag, args):
        """A run in the background, which says STALLED once the snapshot is mounted and watched."""
        machine.succeed(f"(sysdeck-backup-lvm-probe run {args} > /tmp/{tag}.log 2>&1 & echo $! > /tmp/{tag}.pid) >/dev/null 2>&1")
        try:
            machine.wait_until_succeeds(f"grep -q -E 'STALLED|^END' /tmp/{tag}.log", timeout=60)
        except Exception:
            print(f"DIAGNOSTIC {tag}: " + sh(f"cat /tmp/{tag}.log")[1].replace("\n", " | "))
            raise
        out = sh(f"cat /tmp/{tag}.log")[1]
        assert "STALLED" in out, f"the run ended before it was mounted: {out}"

    def kill_run(tag):
        machine.succeed(f"kill -9 $(cat /tmp/{tag}.pid)")
        machine.sleep(1)

    machine.start()
    machine.wait_for_unit("multi-user.target")

    # --- the disks: two classic volumes, and a thin pool with two thin volumes -----------------
    machine.succeed("pvcreate -ff -y /dev/vdb && vgcreate vg0 /dev/vdb")
    machine.succeed("lvcreate -L 96M -n ext vg0 && mkfs.ext4 -q /dev/vg0/ext")
    machine.succeed("lvcreate -L 320M -n xfs vg0 && mkfs.xfs -q /dev/vg0/xfs")
    machine.succeed("lvcreate --type thin-pool -L 160M --poolmetadatasize 8M -n pool vg0 >/dev/null")
    machine.succeed("lvcreate -V 320M -T vg0/pool -n tx >/dev/null && mkfs.xfs -q /dev/vg0/tx")
    machine.succeed("lvcreate -V 320M -T vg0/pool -n te >/dev/null && mkfs.ext4 -q /dev/vg0/te")
    VOLUMES = ["ext", "xfs", "tx", "te"]
    for vol in VOLUMES:
        machine.succeed(f"mkdir -p /mnt/o-{vol} && mount /dev/vg0/{vol} /mnt/o-{vol}")
        machine.succeed(
            f"cd /mnt/o-{vol} && mkdir -p sub/deeper && dd if=/dev/urandom of=data bs=1M count=3 2>/dev/null"
            " && echo hello > sub/deeper/note && ln -s sub/deeper/note link && chmod 640 sub/deeper/note"
        )
    finding("versions", sh("lvm version | tr '\\n' ' '; uname -r")[1])
    machine.succeed("sync")

    # --- 1. the whole run, on each kind of volume --------------------------------------------------
    def whole_run():
        for vol in VOLUMES:
            # Written just before and not synced: the snapshot must have it all.
            machine.succeed(f"dd if=/dev/urandom of=/mnt/o-{vol}/fresh bs=1M count=4 2>/dev/null")
            machine.succeed(f"rm -rf /var/out/{vol} && mkdir -p /var/out/{vol}")
            status, out = probe(f"run vg0 {vol} --copy-to /var/out/{vol} --verbose")
            finding(f"whole-run {vol}", out.replace("\n", " | ")[:400])
            assert status == 0 and "END Done" in out, f"{vol}: {status} {out}"
            machine.succeed(f"diff -r /mnt/o-{vol} /var/out/{vol}")
            nothing_left()
            assert sh("ls /run/sysdeck-backup/*.lock")[0] != 0, "a lock file was left by a run that ended"
    attempt("1. the whole run on ext4, XFS, thin XFS and thin ext4", whole_run)

    # --- 2. a run killed in the middle, and the sweep --------------------------------------------
    def killed_and_swept():
        for vol in ["xfs", "ext", "tx"]:
            before = sh(f"md5sum /mnt/o-{vol}/data")[1]
            start_run("killed", f"vg0 {vol} --stall-ms 600000 --run-id 00000000000000a1 --verbose")
            snaps, mounts, states = left()
            finding(f"killed-run-state {vol}", f"snapshots {snaps}, mounts {len(mounts)}, journals {states}")
            assert len(snaps) == 1 and len(mounts) == 1 and len(states) == 1, (snaps, mounts, states)
            status, out = probe("sweep --verbose")
            assert status == 1 and "REMOVED 0" in out and "Live" in out, f"a live run was swept: {out}"
            assert len(left()[0]) == 1 and len(left()[1]) == 1, "the sweep touched a run that is alive"
            kill_run("killed")
            status, out = probe("sweep --verbose")
            finding(f"sweep-after-kill {vol}", out.replace("\n", " | ")[:400])
            assert status == 0 and "REMOVED 1" in out and "UNMOUNTED 1" in out and "JOURNALS 1" in out, out
            nothing_left()
            assert sh(f"md5sum /mnt/o-{vol}/data")[1] == before, "the origin changed"
            machine.succeed(f"touch /mnt/o-{vol}/still-writable && rm /mnt/o-{vol}/still-writable")
            machine.succeed("rm -f /run/sysdeck-backup/*.lock")
        status, out = probe("sweep")
        assert status == 0 and "REMOVED 0" in out, "a second sweep had something to do: " + out
    attempt("2. a run killed with SIGKILL: left alone while alive, swept once dead", killed_and_swept)

    # --- 3. what looks like ours and is not -----------------------------------------------------
    def lookalikes():
        machine.succeed("lvcreate -s -L 24M -n sysdeck-bak-mine vg0/ext >/dev/null")
        machine.succeed("lvcreate -s -L 24M -n byhand --addtag sysdeck_backup vg0/ext >/dev/null")
        machine.succeed("lvcreate -s -L 24M -n sysdeck-bak-20270115T080000Z-00000000000000ff vg0/ext >/dev/null")
        machine.succeed("lvcreate -s -L 24M -n plain vg0/ext >/dev/null")
        status, out = probe("sweep --verbose")
        finding("sweep-lookalikes", out.replace("\n", " | ")[:500])
        assert "REMOVED 0" in out, out
        for name in ["sysdeck-bak-mine", "byhand", "sysdeck-bak-20270115T080000Z-00000000000000ff", "plain"]:
            machine.succeed(f"lvs vg0/{name} >/dev/null")
        assert out.count("LvmName") >= 3 and "plain" not in out.split("LOOKALIKES")[1], out
        machine.succeed("lvremove -f vg0/sysdeck-bak-mine vg0/byhand vg0/sysdeck-bak-20270115T080000Z-00000000000000ff vg0/plain >/dev/null")
    attempt("3. names that look like ours are shown and never touched", lookalikes)

    # --- 4. a classic snapshot that overflows ---------------------------------------------------------
    def classic_overflow():
        start_run("over", "vg0 xfs --floor-mib 8 --stall-ms 30000 --verbose")
        _, size = sh("lvs --noheadings --units b --nosuffix -o lv_size @sysdeck_backup")
        finding("classic-snapshot-size", f"{size} bytes for a 320 MiB origin (10 percent, with a floor of 8 MiB set for the test: the default floor of 2 GiB makes any origin under 2 GiB get a snapshot as big as itself)")
        assert 30 << 20 <= int(size) <= 40 << 20, size
        # More than the snapshot can hold is written to the origin: every first write copies a block.
        machine.succeed("dd if=/dev/urandom of=/mnt/o-xfs/storm bs=1M count=90 oflag=direct 2>/dev/null")
        try:
            machine.wait_until_succeeds("grep -q '^END' /tmp/over.log", timeout=60)
        except Exception:
            print("DIAGNOSTIC " + sh("cat /tmp/over.log; echo ---; lvs -a -o lv_name,lv_attr,snap_percent,lv_size vg0; echo ---; ps -o pid,stat,args -C sysdeck-backup-lvm-probe; ps -eo pid,stat,args | grep -E ' D' ; dmesg | tail -15")[1].replace("\n", " | "))
            raise
        out = sh("cat /tmp/over.log")[1]
        finding("classic-overflow", out.replace("\n", " | ")[:500])
        assert "END Aborted" in out and "Space(Invalid)" in out, out
        nothing_left()
        machine.succeed("rm /mnt/o-xfs/storm && touch /mnt/o-xfs/ok && rm /mnt/o-xfs/ok")
    attempt("4. a classic snapshot that overflows: the run stops and nothing is left", classic_overflow)

    # --- 5. a thin pool driven to the abort threshold ----------------------------------------------------
    def thin_threshold():
        machine.succeed("lvcreate -V 320M -T vg0/pool -n other >/dev/null")
        # The pool has the volumes of the earlier runs in it: it is made larger so that it is well
        # under the line a snapshot is admitted at (80 percent), and the write below is worked out
        # from what is there, to end past the abort line (92) and short of full.
        machine.succeed("lvextend -L +80M vg0/pool >/dev/null")
        _, before = sh("lvs --noheadings --units m --nosuffix -o lv_size,data_percent,metadata_percent vg0/pool")
        finding("thin-pool-before", before)
        size, used_percent = [float(x) for x in before.split()[:2]]
        assert used_percent < 70, before
        megabytes = int(size * 0.945 - size * used_percent / 100)
        start_run("pool", "vg0 tx --stall-ms 60000 --verbose")
        # Another volume of the pool fills it past the abort line.
        machine.succeed(f"dd if=/dev/urandom of=/dev/vg0/other bs=1M count={megabytes} conv=fsync 2>/dev/null")
        machine.wait_until_succeeds("grep -q '^END' /tmp/pool.log", timeout=60)
        out = sh("cat /tmp/pool.log")[1]
        _, after = sh("lvs --noheadings -o data_percent,metadata_percent vg0/pool")
        finding("thin-abort", out.replace("\n", " | ")[:500] + f" | pool now {after}")
        assert "END Aborted" in out and "Space(ThinData)" in out, out
        nothing_left()
        # The other volumes of the pool still write.
        machine.succeed("dd if=/dev/urandom of=/dev/vg0/other bs=1M count=2 seek=200 conv=fsync 2>/dev/null")
        machine.succeed("touch /mnt/o-tx/ok && rm /mnt/o-tx/ok")
        machine.succeed("lvremove -f vg0/other >/dev/null")
    attempt("5. a thin pool at the abort line: the run stops, the other volumes still write", thin_threshold)

    # --- 6. a power cut in the middle of a run -------------------------------------------------------------
    def power_cut():
        machine.succeed("sync")
        sums = {vol: sh(f"md5sum /mnt/o-{vol}/data")[1] for vol in ["xfs", "ext"]}
        start_run("cut", "vg0 xfs --stall-ms 600000 --verbose")
        snaps, mounts, states = left()
        assert len(snaps) == 1 and len(mounts) == 1, (snaps, mounts)
        machine.crash()
        machine.start()
        machine.wait_for_unit("multi-user.target")
        machine.succeed("vgchange -ay vg0 >/dev/null")
        assert sh("ls /run/sysdeck-backup")[0] != 0, "/run survived the power cut"
        snaps, mounts, states = left()
        finding("after-power-cut", f"snapshots {snaps}, mounts {len(mounts)}, journals {states}")
        assert len(snaps) == 1 and not mounts and not states, (snaps, mounts, states)
        status, out = probe("sweep --verbose")
        finding("sweep-after-power-cut", out.replace("\n", " | ")[:400])
        assert status == 0 and "REMOVED 1" in out, out
        assert not left()[0], "the snapshot is still there"
        for vol in ["xfs", "ext"]:
            machine.succeed(f"mkdir -p /mnt/o-{vol} && mount /dev/vg0/{vol} /mnt/o-{vol}")
            assert sh(f"md5sum /mnt/o-{vol}/data")[1] == sums[vol], f"{vol} changed across the power cut"
    attempt("6. a power cut in the middle of a run: the sweep takes the snapshot by name and tag", power_cut)

    assert not failures, f"failed: {failures}"
  '';
}
