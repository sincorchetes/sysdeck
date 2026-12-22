{ pkgs ? import <nixpkgs> { } }:

# The metadata of a thin pool at its abort line (docs/design/backups.md, "The LVM exit condition"): the
# data of a pool filling was driven in `backups-lvm.nix`; the metadata, which can fill with the data fine,
# had only a unit test of the judgment (`limits.rs`: warn at 80, abort at 88). Here a real pool is given the
# smallest metadata LVM allows and its metadata is filled the way a history of snapshots fills it (a snapshot
# and one write to the origin copy a few nodes of the tree each time), while a run of the real commands
# holds its own snapshot: the run must end `Aborted` with `Space(ThinMeta)`, nothing of ours is left, and the
# other volumes of the pool still write.
#   nix-build nix/tests/backups-lvm-thin-meta.nix
let
  probe = pkgs.callPackage ../package.nix { crates = [ "sysdeck-backup-lvm" ]; };
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-lvm-thin-meta";

  nodes.machine = { pkgs, ... }: {
    virtualisation.emptyDiskImages = [ 1024 ];
    virtualisation.memorySize = 2048;
    boot.kernelModules = [ "dm_mod" "dm_snapshot" "dm_thin_pool" "xfs" ];
    services.lvm.enable = true;
    services.lvm.boot.thin.enable = true;
    environment.systemPackages = [ probe ] ++ (with pkgs; [
      lvm2 thin-provisioning-tools xfsprogs util-linux coreutils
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

    def pool():
        """Data and metadata use of the pool, in percent (the warnings of LVM are on the other stream)."""
        _, out = machine.execute("lvs --noheadings -o data_percent,metadata_percent vg0/pool 2>/dev/null")
        data, meta = [float(x) for x in out.split()]
        return data, meta

    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.succeed("pvcreate -ff -y /dev/vdb && vgcreate vg0 /dev/vdb")
    # The least metadata LVM makes (2 MiB) and the least chunk (64 KiB): the tree is small and fills soon.
    machine.succeed("lvcreate --type thin-pool -L 600M --poolmetadatasize 2M --chunksize 64k -n pool vg0 >/dev/null")
    machine.succeed("lvcreate -V 320M -T vg0/pool -n tm >/dev/null && mkfs.xfs -q /dev/vg0/tm")
    machine.succeed("lvcreate -V 400M -T vg0/pool -n wr >/dev/null")
    machine.succeed("mkdir -p /mnt/o-tm && mount /dev/vg0/tm /mnt/o-tm && dd if=/dev/urandom of=/mnt/o-tm/data bs=1M count=3 2>/dev/null && sync")
    # Mappings spread over the volume, so that its tree has leaves to copy.
    machine.succeed("dd if=/dev/urandom of=/dev/vg0/wr bs=64k count=3000 oflag=direct 2>/dev/null")
    finding("pool-before", pool())

    # LVM itself refuses a new thin volume (a snapshot is one) once the metadata is at 75 percent, a line
    # before ours (warn 80, abort 88), and `--config` does not lift it. So the pressure of the test is what
    # another tenant of the pool does: snapshots up to that line, and then writes into those snapshots (a
    # snapshot is a volume that can be written, and each first write copies a few nodes of the tree).
    made = []

    def grow_to(target):
        while pool()[1] < min(target, 74.0):
            n = len(made) + 1
            assert n < 900, f"the metadata did not fill: {pool()}"
            machine.succeed(f"lvcreate -s -n s{n} vg0/wr >/dev/null 2>&1")
            made.append(f"s{n}")
            machine.succeed(f"dd if=/dev/urandom of=/dev/vg0/wr bs=64k count=1 seek={(n * 97) % 3000} oflag=direct conv=notrunc 2>/dev/null")
        written = 0
        while pool()[1] < target:
            assert written < len(made), f"the metadata did not fill: {pool()}"
            name = made[written]
            written += 1
            machine.succeed(f"lvchange -ay -K vg0/{name} >/dev/null 2>&1; dd if=/dev/urandom of=/dev/vg0/{name} bs=64k count=1 seek={(written * 31) % 3000} oflag=direct conv=notrunc 2>/dev/null")

    def ours():
        return machine.execute("lvs --noheadings -o lv_name @sysdeck_backup 2>/dev/null")[1].split()

    def metadata_at_the_abort_line():
        machine.succeed("(sysdeck-backup-lvm-probe run vg0 tm --stall-ms 150000 --verbose > /tmp/run.log 2>&1 & echo $! > /tmp/run.pid) >/dev/null 2>&1")
        machine.wait_until_succeeds("grep -q STALLED /tmp/run.log", timeout=60)
        grow_to(90.0)
        data, meta = pool()
        finding("metadata-driven", f"{len(made)} snapshots of the other tenant, data {data}%, metadata {meta}%")
        assert data < 70, f"it is the metadata that is full here, not the data: {data}"
        try:
            machine.wait_until_succeeds("grep -q '^END' /tmp/run.log", timeout=90)
        except Exception:
            print("DIAGNOSTIC " + sh("cat /tmp/run.log")[1].replace("\n", " | "))
            raise
        out = sh("cat /tmp/run.log")[1]
        finding("thin-metadata-abort", out.replace("\n", " | ")[:500])
        assert "END Aborted" in out and "Space(ThinMeta)" in out, out
        _, mounts = sh("grep /run/sysdeck-backup /proc/self/mountinfo")
        assert not ours() and not mounts, f"left: {ours()} {mounts}"
        # The origin and the other volumes of the pool still write, and the pool is not in trouble.
        machine.succeed("touch /mnt/o-tm/ok && rm /mnt/o-tm/ok && sync")
        machine.succeed("dd if=/dev/urandom of=/dev/vg0/wr bs=64k count=1 seek=2999 oflag=direct conv=notrunc 2>/dev/null")
        _, health = machine.execute("lvs --noheadings -o lv_health_status,lv_attr vg0/pool 2>/dev/null")
        finding("pool-after", f"{pool()} {health.strip()}")
        assert "needs_check" not in health, health
    attempt("1. the metadata of a thin pool at the abort line: the run stops, our snapshot goes, the others write", metadata_at_the_abort_line)

    def a_run_is_not_admitted_over_the_line():
        status, out = sh("sysdeck-backup-lvm-probe run vg0 tm --verbose")
        finding("run-over-the-line", out.replace("\n", " | ")[:400])
        assert status != 0 and "END Done" not in out and "Refused(PoolMeta)" in out, (status, out)
        assert not ours(), "a snapshot was made over the line"
    attempt("2. a run asked while the metadata is over the line is refused, with its own word", a_run_is_not_admitted_over_the_line)

    def between_the_two_lines():
        # What the other tenant made is taken away, which gives the metadata back; then it is brought to the
        # band between our line of admission (70) and the line of LVM (75): LVM would still make the snapshot,
        # so it is only our refusal that stops the run there.
        for name in list(made):
            machine.succeed(f"lvremove -f vg0/{name} >/dev/null 2>&1")
        made.clear()
        finding("metadata-after-removing-them", pool())
        grow_to(72.0)
        finding("in-the-band", pool())
        assert 70.0 < pool()[1] < 75.0, pool()
        status, out = sh("sysdeck-backup-lvm-probe run vg0 tm --verbose")
        finding("run-in-the-band", f"{status} " + out.replace("\n", " | ")[:500])
        assert status != 0 and "END Done" not in out, (status, out)
        _, mounts = sh("grep /run/sysdeck-backup /proc/self/mountinfo")
        assert not ours() and not mounts, f"left: {ours()} {mounts}"
        machine.succeed("touch /mnt/o-tm/ok && rm /mnt/o-tm/ok && sync")
    attempt("3. between our line of admission (70) and the one of LVM (75): the run is refused by us, first", between_the_two_lines)

    assert not failures, f"failed: {failures}"
  '';
}
