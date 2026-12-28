{ pkgs ? import <nixpkgs> { } }:

# The two classes of Btrfs of the system backups, running for real (docs/design/backups.md, "Btrfs, X4"):
# the units as the module installs them, `CAP_SYS_ADMIN` and the devices that each needs, a kernel with Btrfs and
# real file systems. What the model and the fakes could not say is what is looked at here:
#
#   - that a top level that the class that mounts mounted is seen, and written to, by the class that makes
#     snapshots, whose namespace is made when its call begins;
#   - the real output of `btrfs subvolume show`, `snapshot -r`, `delete` and `filesystem usage`, through the
#     classes, and the marker, the identity and the lookalike of a snapshot;
#   - the class that mounts: read-only, its options, only under its folder, busy and gone;
#   - a whole run through the bus on a subvolume, and nothing left of it.
# The refusals, the capabilities, the runs that are killed and a subvolume made again are in
# `backups-btrfs-edge.nix`, the time of a delete with quotas in `backups-btrfs-quotas.nix`.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps.
#   nix-build nix/tests/backups-btrfs.nix
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-btrfs";

  nodes.machine = import ./fixtures/btrfs-node.nix;

  testScript = ''
    ${builtins.readFile ./fixtures/btrfs-lib.py}

    make_the_machine()
    id_of = lambda path: sh(f"btrfs subvolume show {path} | sed -n 's/^\\s*Subvolume ID:\\s*//p'")[1]
    uuid_of = lambda path: sh(f"btrfs subvolume show {path} | sed -n 's/^\\s*UUID:\\s*//p'")[1]

    # --- 1. the units as they are ----------------------------------------------------------------
    def the_units_are_there():
        for socket in ["sysdeck-backup-run-btrfs-snapshot", "sysdeck-backup-run-btrfs-mount"]:
            machine.wait_for_unit(f"{socket}.socket")
        _, stat = sh("stat -c '%n %U:%G %a' /run/sysdeck-backup-btrfs-snapshot.sock /run/sysdeck-backup-btrfs-mount.sock")
        finding("sockets", stat.replace("\n", " | "))
        for line in stat.splitlines():
            name, owner, mode = line.split()
            assert (owner, mode) == ("root:sysdeck-backup-class", "660"), line
        _, listed = sh("cat /etc/sysdeck/backup-volumes")
        finding("list", listed.replace("\n", " | "))
        assert f"btrfs:{FS}/@home /home" in listed and f"btrfs:{TINY}/@data /tiny" in listed, listed
        _, tools = sh("systemctl cat sysdeck-backup-run-btrfs-mount@.service | grep ExecStart=")
        bin_dir = tools.split("--bin-dir ")[1].split()[0]
        finding("tools", sh(f"ls -l {bin_dir}")[1].replace("\n", " | "))
        for tool in ["btrfs", "mount", "umount"]:
            assert sh(f"test -x {bin_dir}/{tool}")[0] == 0, f"{tool} is not in {bin_dir}"
        _, snap = sh("systemctl show -p PrivateDevices -p PrivateNetwork -p DevicePolicy -p DeviceAllow sysdeck-backup-run-btrfs-snapshot@x.service")
        _, mount = sh("systemctl show -p PrivateDevices -p DevicePolicy -p DeviceAllow sysdeck-backup-run-btrfs-mount@x.service")
        finding("devices", f"{snap} || {mount}".replace("\n", " | "))
        # The unit that makes snapshots has no device at all, and the one that mounts has the disks it opens;
        # neither has the control node of Btrfs (measured in `backups-btrfs-edge.nix`).
        assert "PrivateDevices=no" in snap and "DevicePolicy=closed" in snap and "PrivateNetwork=yes" in snap and "DeviceAllow=block" not in snap, snap
        assert "btrfs-control" not in snap + mount and "block-" in mount and "PrivateDevices=no" in mount, mount
    attempt("1. the sockets, the list and the tools are as the module says", the_units_are_there)

    # --- 2. the class that makes snapshots, asked directly -----------------------------------------
    def snapshot_class():
        top_of_the_class()
        # The class that makes snapshots is a unit of its own, with its own namespace, made when the call
        # begins: what it reads here is the top level that the other class mounted.
        out = ask("snapshot", f"binspect top={TOP} fs={FS} subvolume=@home")
        finding("inspect-plain", out)
        assert out.startswith("OK id="), out
        seen = fields(out)
        assert seen["uuid"] == uuid_of("/t/main/@home") and seen["id"] == id_of("/t/main/@home"), (seen, out)
        assert seen["writable"] == "1" and seen["nested"] == "0" and seen["inside"] == "0" and seen["missing"] == "0", out
        for sub, want in [("@work/data", "OK id="), ("plain", "OK id="), ("@parent", "nested=1"), ("@gone", "ERR gone")]:
            out = ask("snapshot", f"binspect top={TOP} fs={FS} subvolume={sub}")
            finding(f"inspect {sub}", out)
            assert want in out, out
        for bad in [f"binspect top={TOP} fs={FS} subvolume=@other",             # not on the list
                    f"binspect top={TOP} fs={TINY} subvolume=@data",           # the top level is of another file system
                    f"binspect top=/t/main fs={FS} subvolume=@home",           # not a place of a run
                    f"binspect top={MNT}/nothing-top fs={FS} subvolume=@home"]:
            out = ask("snapshot", bad)
            finding("inspect-refused", f"{bad} -> {out}")
            assert out in ("ERR failed", "ERR gone"), (bad, out)
        # A snapshot: read-only, in our folder, with the identity that was asked for.
        made = ask("snapshot", f"bcreate top={TOP} fs={FS} subvolume=@home id={seen['id']} uuid={seen['uuid']} name={NAME}")
        finding("create", made)
        assert made.startswith(f"OK fs={FS} name={NAME} id="), made
        snap = fields(made)
        assert snap["parent"] == seen["uuid"], made
        path = f"/t/main/{OUR_DIR}/{NAME}"
        _, ro = sh(f"btrfs property get -ts {path} ro")
        finding("snapshot-ro", ro)
        assert ro == "ro=true", ro
        assert uuid_of(path) == snap["uuid"] and id_of(path) == snap["id"]
        assert sh(f"stat -c '%a %U' /t/main/{OUR_DIR}")[1] == "700 root", "our folder is root's and private"
        # What it will not do: another pin, the same name twice, a subvolume that is not listed.
        for bad in [f"bcreate top={TOP} fs={FS} subvolume=@home id={seen['id']} uuid={uuid_of('/t/main/plain')} name={OTHER}",
                    f"bcreate top={TOP} fs={FS} subvolume=@home id=1 uuid={seen['uuid']} name={OTHER}",
                    f"bcreate top={TOP} fs={FS} subvolume=@home id={seen['id']} uuid={seen['uuid']} name={NAME}",
                    f"bcreate top={TOP} fs={FS} subvolume=@other id={seen['id']} uuid={seen['uuid']} name={OTHER}"]:
            out = ask("snapshot", bad)
            assert out in ("ERR failed", "ERR busy", "ERR gone"), (bad, out)
        assert snapshots() == [f"{FS}/{NAME}"], snapshots()
        ours = ask("snapshot", f"bours top={TOP} fs={FS}")
        finding("ours", ours.replace("\n", " | "))
        assert ours == f"OK count=1\nSNAP fs={FS} name={NAME} id={snap['id']} uuid={snap['uuid']} parent={seen['uuid']}", ours
        # Lookalikes: a snapshot in our folder that is not in our shape, and a subvolume that has our shape
        # and no parent: neither is ours.
        machine.succeed(f"btrfs subvolume snapshot -r /t/main/@home /t/main/{OUR_DIR}/mine")
        machine.succeed(f"btrfs subvolume create /t/main/{OUR_DIR}/{OTHER}")
        listed = ask("snapshot", f"bours top={TOP} fs={FS}")
        finding("ours-with-lookalikes", listed.replace("\n", " | "))
        assert listed.splitlines()[0] == "OK count=1", listed
        look = fields(f"x id={id_of(f'/t/main/{OUR_DIR}/{OTHER}')} uuid={uuid_of(f'/t/main/{OUR_DIR}/{OTHER}')}")
        bad = ask("snapshot", f"bdestroy fs={FS} name={OTHER} id={look['id']} uuid={look['uuid']} parent={seen['uuid']} top={TOP}")
        finding("destroy-a-lookalike", bad)
        assert bad in ("ERR gone", "ERR failed"), bad
        assert sh(f"test -d /t/main/{OUR_DIR}/{OTHER}")[0] == 0 and sh(f"test -d /t/main/{OUR_DIR}/mine")[0] == 0, "a snapshot that is not ours was deleted"
        # The identity that was seen: another uuid is not the snapshot, and then the real one goes.
        wrong = f"bdestroy fs={FS} name={NAME} id={snap['id']} uuid={seen['uuid']} parent={seen['uuid']} top={TOP}"
        assert ask("snapshot", wrong) == "ERR failed"
        assert sh(f"test -d {path}")[0] == 0, "the snapshot was touched"
        right = f"bdestroy fs={FS} name={NAME} id={snap['id']} uuid={snap['uuid']} parent={seen['uuid']} top={TOP}"
        out = ask("snapshot", right)
        finding("destroy", out)
        assert out == "OK", out
        assert sh(f"test -e {path}")[0] != 0
        assert ask("snapshot", right) == "ERR gone"
        machine.succeed(f"btrfs subvolume delete /t/main/{OUR_DIR}/mine /t/main/{OUR_DIR}/{OTHER}")
        # Each class serves its own verbs only, and only the group of the backups may connect.
        assert ask("snapshot", f"bmounttop fs={FS} at={MNT}/00000000000000ef-top") == "ERR failed"
        assert ask("mount", f"binspect top={TOP} fs={FS} subvolume=@home") == "ERR failed"
        for user in ["alice", "bob"]:
            assert "ermission denied" in ask("snapshot", f"bours top={TOP} fs={FS}", user=user)
        assert ask("mount", f"bunmount at={TOP}") == "OK"
        nothing_left()
    attempt("2. the class that makes snapshots: the identity, the marker, the lookalike, read-only", snapshot_class)

    # --- 3. the class that mounts, asked directly ----------------------------------------------------
    def mount_class():
        top_of_the_class()
        seen = fields(ask("snapshot", f"binspect top={TOP} fs={FS} subvolume=@home"))
        made = ask("snapshot", f"bcreate top={TOP} fs={FS} subvolume=@home id={seen['id']} uuid={seen['uuid']} name={NAME}")
        snap = fields(made)
        ref = f"fs={FS} name={NAME} id={snap['id']} uuid={snap['uuid']} parent={seen['uuid']} top={TOP}"
        out = ask("mount", f"bmountsnap {ref} at={AT}")
        finding("mount", out)
        assert out == "OK", out
        _, info = sh(f"grep ' {AT} ' /proc/self/mountinfo")
        finding("mountinfo", info)
        assert " - btrfs " in info, info
        _, options = sh(f"findmnt -n -o OPTIONS {AT}")
        finding("mount-options", options)
        for want in ["ro", "nosuid", "nodev", "noexec"]:
            assert want in options.split(","), options
        assert sh(f"cat {AT}/hello")[1] == "hello"
        assert sh(f"touch {AT}/new")[0] != 0, "a snapshot is read-only"
        rows = ask("mount", f"bmounted dir={MNT}")
        finding("mounted", rows.replace("\n", " | "))
        assert rows.splitlines()[0] == "OK count=2" and f"MNT run={RUN} top=1 at={TOP}" in rows and f"MNT run={RUN} top=0 at={AT}" in rows, rows
        # What it will not do: mount anywhere else, mount a snapshot that is not the one that was seen,
        # unmount what is not its own.
        for bad in ["at=/mnt/x", f"at={MNT}/a/b", f"at={MNT}", "at=/", f"at={MNT}/../etc", f"at={MNT}/{RUN}-tops"]:
            assert ask("mount", f"bmountsnap {ref} {bad}") == "ERR failed", bad
        other = ref.replace(f"uuid={snap['uuid']}", f"uuid={seen['uuid']}")
        assert ask("mount", f"bmountsnap {other} at={MNT}/00000000000000cd") == "ERR failed"
        assert sh(f"test -e {MNT}/00000000000000cd")[0] != 0, "a refused mount made a folder"
        assert ask("mount", f"bmountsnap {ref} at={AT}") in ("ERR busy", "ERR failed"), "the place is there already"
        for bad in ["at=/proc", "at=/", f"at={MNT}/../run", "at=/t/main"]:
            assert ask("mount", f"bunmount {bad}") == "ERR failed", bad
        assert sh("mountpoint -q /proc")[0] == 0 and sh("mountpoint -q /t/main")[0] == 0
        # A process that has its working directory in the mount keeps it busy.
        machine.succeed(f"nohup sh -c 'cd {AT} && exec sleep 60' >/dev/null 2>&1 &")
        machine.sleep(1)
        out = ask("mount", f"bunmount at={AT}")
        finding("unmount-while-busy", out)
        assert out == "ERR busy", out
        machine.succeed("pkill -x sleep; sleep 1")
        assert ask("mount", f"bunmount at={AT}") == "OK"
        assert sh(f"test -e {AT}")[0] != 0, "the folder goes with the mount"
        assert ask("mount", f"bunmount at={AT}") == "ERR gone"
        machine.succeed(f"mkdir {MNT}/00000000000000ef")
        assert ask("mount", f"bunmount at={MNT}/00000000000000ef") == "ERR gone"
        assert sh(f"test -e {MNT}/00000000000000ef")[0] != 0
        destroy = f"bdestroy fs={FS} name={NAME} id={snap['id']} uuid={snap['uuid']} parent={seen['uuid']} top={TOP}"
        assert ask("snapshot", destroy) == "OK"
        assert ask("mount", f"bunmount at={TOP}") == "OK"
        nothing_left()
    attempt("3. the class that mounts: read-only, its options, only under its folder, busy and gone", mount_class)

    # --- 4. a whole run -----------------------------------------------------------------------------
    def whole_run():
        # A request that a class refuses ends its unit with 1, as in ZFS: the experiments before left those.
        machine.succeed("systemctl reset-failed")
        line = run_on(f"btrfs:{FS}/@home")
        finding("run-ended @home", line)
        assert "ended Done" in line and "left 0" in line, line
        nothing_left()
        line = run_on(f"btrfs:{FS}/@work/data")
        finding("run-ended @work/data", line)
        assert "ended Done" in line and "left 0" in line, line
        nothing_left()
        finding("records-after-a-trial-run", sh("ls -A /var/lib/sysdeck-backup || echo none")[1].replace("\n", " | "))
        # The sweep that ends each run reads every file system of the list but one: the one that somebody has
        # mounted read-only is not mounted by us, which leaves it unread and the sweep unclean (the unit of the
        # run ends with 1, as it does for a dataset that is listed and is not there).
        sweeps = [l for l in cycle_log().splitlines() if "sweep: btrfs" in l]
        finding("sweeps-after-two-good-runs", " | ".join(sweeps))
        assert len(sweeps) == 2 and all("kept=0 unread=1" in l for l in sweeps), sweeps
        status, out = bus("alice", "RunNow", "sb", f"btrfs:{FS}/@home", "false")
        assert status != 0 and "vg/lv" in out, out
        status, out = bus("alice", "RunSourceNow", "sb", f"btrfs:{FS}/@other", "false")
        assert status != 0 and "not on the list" in out, out
        status, out = bus("bob", "RunSourceNow", "sb", f"btrfs:{FS}/@home", "false")
        assert status != 0 and ("ccess denied" in out or "uthoriz" in out or "uthentication" in out), out
        status, out = bus("alice", "RunSourceNow", "sb", f"btrfs:{FS}/@gone", "false")
        finding("run-on-a-subvolume-that-does-not-exist", out)
        assert status != 0 and "refused it" in out, out
        nothing_left()
    attempt("4. a whole run on a subvolume through the bus, and nothing is left", whole_run)

    assert not failures, f"failed: {failures}"
  '';
}
