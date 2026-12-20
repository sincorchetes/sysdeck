{ pkgs ? import <nixpkgs> { } }:

# The edges of the two classes of Btrfs of the system backups (docs/design/backups.md, "Btrfs, X4"), on real
# file systems, after `backups-btrfs.nix` has shown that a run works:
#
#   - what is refused for real: a subvolume with another inside, one with another Btrfs mounted inside, a
#     folder that is not a subvolume, a file system with no room, one that is read-only, one that is not there;
#   - the capabilities of the two units while they work;
#   - a run killed (SIGKILL) and stopped (SIGTERM) with its snapshot and its mounts, swept without touching
#     what is somebody else's;
#   - a subvolume made again, which has another UUID, and a snapshot made again, which has another identity;
#   - what each unit needs of the devices and of the network, by taking it away.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps.
#   nix-build nix/tests/backups-btrfs-edge.nix
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-btrfs-edge";

  nodes.machine = import ./fixtures/btrfs-node.nix;

  testScript = ''
    ${builtins.readFile ./fixtures/btrfs-lib.py}

    make_the_machine()
    uuid_of = lambda path: sh(f"btrfs subvolume show {path} | sed -n 's/^\\s*UUID:\\s*//p'")[1]
    id_of = lambda path: sh(f"btrfs subvolume show {path} | sed -n 's/^\\s*Subvolume ID:\\s*//p'")[1]

    # --- 5. what is refused for real ----------------------------------------------------------------
    def refusals():
        # A Btrfs mounted inside a place where a subvolume is mounted: its snapshot would hold an empty folder.
        machine.succeed("mkdir -p /mixed && mount -t btrfs -o subvol=@mixed UUID=" + FS + " /mixed && mkdir /mixed/inner "
                        "&& mount -t btrfs -o subvolid=5 UUID=" + TINY + " /mixed/inner")
        try:
            for sub, cause in [("@parent", "NestedSubvolumes"), ("@mixed", "MountedInside"), ("plain", None)]:
                line = run_on(f"btrfs:{FS}/{sub}")
                finding(f"run-ended {sub}", line)
                if cause:
                    assert "ended Aborted" in line and cause in line and "left 0" in line, line
                else:
                    assert "ended Done" in line, line
                nothing_left()
        finally:
            sh("umount /mixed/inner /mixed")
        # A folder that is listed and is not a subvolume, and a subvolume that is not there: the run is refused
        # before it begins, and nothing is left.
        for source in [f"btrfs:{FS}/dir", f"btrfs:{FS}/@gone"]:
            status, out = bus("alice", "RunSourceNow", "sb", source, "false")
            finding(f"run-on {source}", out)
            assert status != 0 and "refused it" in out, out
            nothing_left()
        for source, cause in [(f"btrfs:{TINY}/@data", "NoSpace")]:
            line = run_on(source)
            finding(f"run-ended {source}", line)
            assert "ended Aborted" in line and cause in line and "left 0" in line, line
            nothing_left()
        # A file system that somebody has mounted read-only is not mounted by us: the mounts of one file
        # system share its superblock, and a read-write one made it read-write for them all (found here,
        # "Btrfs, X4"). The run does not begin, and the file system is as it was.
        status, out = bus("alice", "RunSourceNow", "sb", f"btrfs:{RO}/@ro", "false")
        finding("run-on-a-file-system-mounted-read-only", out)
        assert status != 0 and "did not begin" in out, out
        assert sh("touch /t/ro/x")[0] != 0, "the file system of somebody else was made writable"
        assert sh("grep ' /t/ro ' /proc/self/mountinfo | sed 's/.* - btrfs [^ ]* //'")[1].startswith("ro,"), "the file system is not read-only any more"
        nothing_left()
        finding("room-of-the-small-fs", sh("btrfs filesystem usage -b /t/tiny | grep -E 'Free|Device size'")[1].replace("\n", " | "))
        finding("sweep-with-a-listed-subvolume-that-is-not-there", [l for l in cycle_log().splitlines() if "sweep: btrfs" in l][-1])
    attempt("5. a subvolume with another inside, one with a Btrfs mounted inside, no room, read-only, not there", refusals)

    # --- 6. the units while they work ------------------------------------------------------------------
    def capabilities():
        sys_admin = "%016x" % (1 << 21)
        for flag, glob in [("snapshot", "sysdeck-backup-run-btrfs-snapshot@*"), ("unmount", "sysdeck-backup-run-btrfs-mount@*")]:
            machine.succeed(f"touch /run/stall-{flag}")
            status, out = bus("alice", "RunSourceNow", "sb", f"btrfs:{FS}/@home", "false")
            assert status == 0, out
            machine.wait_until_succeeds(f"systemctl list-units --all --plain --no-legend --state=activating '{glob}' | grep -q .", timeout=60)
            machine.sleep(1)
            name = sh(f"systemctl list-units --all --plain --no-legend --state=activating '{glob}' | awk '{{print $1; exit}}'")[1]
            pid = sh(f"systemctl show -p ControlPID --value {name}")[1]
            _, raw = sh(f"grep -E '^(CapBnd|CapEff|CapAmb|NoNewPrivs|Seccomp):' /proc/{pid}/status")
            caps = {l.split(":")[0]: l.split(":")[1].strip() for l in raw.splitlines()}
            finding(f"class-{flag}-while-it-waits", f"pid {pid}: {caps}")
            assert caps["CapBnd"] == sys_admin and caps["CapEff"] == sys_admin, caps
            assert int(caps["CapAmb"], 16) == 0 and caps["NoNewPrivs"] == "1" and caps["Seccomp"] == "2", caps
            assert sh(f"ps -o user= -p {pid}")[1] == "root"
            machine.succeed(f"rm -f /run/stall-{flag}")
            machine.wait_until_succeeds("test -z \"$(systemctl list-units --all --plain --no-legend 'sysdeck-backup-cycle@*' | grep -E 'activating|running')\"", timeout=120)
            assert "ended Done" in [l for l in cycle_log().splitlines() if " ended " in l][-1]
        nothing_left()
    attempt("6. each unit holds CAP_SYS_ADMIN and nothing else while it works", capabilities)

    # --- 7. a run stopped in the middle, with its snapshot and its mounts ----------------------------
    def in_the_middle(how, label):
        machine.succeed("touch /run/stall-unmount")
        # What is somebody else's, which the sweep must not touch: a snapshot in our folder that is not in
        # our shape, a snapshot of ours that belongs to a run that is alive, and a mount that is not a run's.
        machine.succeed(f"btrfs subvolume snapshot -r /t/main/plain /t/main/{OUR_DIR}/mine && mkdir -p /elsewhere "
                        f"&& mount -t btrfs -o ro,subvolid=5 UUID={TINY} /elsewhere")
        status, out = bus("alice", "RunSourceNow", "sb", f"btrfs:{FS}/@home", "false")
        assert status == 0, out
        machine.wait_until_succeeds(f"test -n \"$(ls {'/t/main/' + OUR_DIR} | grep sysdeck-bak)\"", timeout=60)
        machine.wait_until_succeeds(f"grep -q {MNT}/ /proc/self/mountinfo", timeout=60)
        machine.wait_until_succeeds("systemctl list-units --all --plain --no-legend --state=activating 'sysdeck-backup-run-btrfs-mount@*' | grep -q .", timeout=30)
        snap = snapshots()
        assert len(snap) == 2, snap  # ours and `mine`
        finding(f"in-the-middle {label}", f"{snap} mounts={our_mounts()}")
        assert our_mounts()
        unit = sh("systemctl list-units --all --plain --no-legend --state=activating,running 'sysdeck-backup-cycle@*' | awk '{print $1; exit}'")[1]
        assert unit, "the run is not there"
        machine.succeed(how.format(unit=unit) + "; rm -f /run/stall-unmount")
        machine.wait_until_succeeds(f"test -z \"$(ls /t/main/{OUR_DIR} | grep sysdeck-bak)\"", timeout=120)
        machine.wait_until_succeeds("journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service' | grep -q 'sweep: btrfs removed=1'", timeout=120)
        finding(f"swept-after {label}", [l for l in cycle_log().splitlines() if "btrfs removed" in l][-1])
        assert not our_mounts(), our_mounts()
        _, remains = sh("ls -A /run/sysdeck-backup")
        _, folders = sh(f"ls -A {MNT}")
        assert remains == "" and folders == "", (remains, folders)
        assert sh(f"test -d /t/main/{OUR_DIR}/mine")[0] == 0, "a snapshot of somebody else was deleted"
        assert sh("mountpoint -q /elsewhere")[0] == 0, "a mount of somebody else was let go"
        machine.succeed(f"btrfs subvolume delete /t/main/{OUR_DIR}/mine && umount /elsewhere")
        machine.wait_until_succeeds("test -z \"$(systemctl list-units --all --plain --no-legend 'sysdeck-backup-run-btrfs-mount@*' | grep -E 'activating|running')\"", timeout=60)
        nothing_left()

    attempt("7a. a run killed with SIGKILL with its mounts is swept, and what is not ours is not touched", lambda: in_the_middle(
        "systemctl kill -s KILL --kill-whom=main {unit}", "SIGKILL"))
    attempt("7b. a run stopped with SIGTERM with its mounts is swept", lambda: in_the_middle(
        "systemctl stop {unit}", "SIGTERM"))

    # --- 8. a subvolume and a snapshot made again ---------------------------------------------------
    def made_again():
        top_of_the_class()
        before = uuid_of("/t/main/@home")
        seen = fields(ask("snapshot", f"binspect top={TOP} fs={FS} subvolume=@home"))
        machine.succeed("cd /t/main && btrfs subvolume delete @home && btrfs subvolume create @home && echo new > @home/hello && sync")
        after = uuid_of("/t/main/@home")
        finding("uuids", f"before {before} after {after}")
        assert before != after
        # The pin that was seen names nothing of the new one: no snapshot is made.
        out = ask("snapshot", f"bcreate top={TOP} fs={FS} subvolume=@home id={seen['id']} uuid={before} name={NAME}")
        assert out == "ERR failed", out
        assert snapshots() == []
        now = fields(ask("snapshot", f"binspect top={TOP} fs={FS} subvolume=@home"))
        assert now["uuid"] == after
        made = fields(ask("snapshot", f"bcreate top={TOP} fs={FS} subvolume=@home id={now['id']} uuid={after} name={NAME}"))
        old = made
        # The snapshot is made again under the same name: the identity of the first names nothing of the second.
        ref = lambda s: f"fs={FS} name={NAME} id={s['id']} uuid={s['uuid']} parent={s['parent']} top={TOP}"
        machine.succeed(f"btrfs subvolume delete /t/main/{OUR_DIR}/{NAME}")
        fresh = fields(ask("snapshot", f"bcreate top={TOP} fs={FS} subvolume=@home id={now['id']} uuid={after} name={NAME}"))
        assert fresh["uuid"] != old["uuid"]
        assert ask("snapshot", f"bdestroy {ref(old)}") == "ERR failed"
        assert ask("mount", f"bmountsnap {ref(old)} at={AT}") == "ERR failed"
        assert not our_mounts() or our_mounts() == [m for m in our_mounts() if TOP in m]
        assert sh(f"test -d /t/main/{OUR_DIR}/{NAME}")[0] == 0, "the new snapshot was touched"
        assert ask("snapshot", f"bdestroy {ref(fresh)}") == "OK"
        assert ask("mount", f"bunmount at={TOP}") == "OK"
        nothing_left()
    attempt("8. a subvolume made again has another UUID, and the old identity names nothing of the new", made_again)

    # --- 9. what each unit needs, by taking it away --------------------------------------------------
    def with_dropin(unit, lines, body):
        folder = f"/run/systemd/system/{unit}@.service.d"
        machine.succeed(f"mkdir -p {folder} && printf '[Service]\\n{lines}\\n' > {folder}/measure.conf && systemctl daemon-reload")
        try:
            return body()
        finally:
            sh(f"rm -rf {folder}; systemctl daemon-reload")
            sweep_by_hand()

    def a_pass():
        """Every verb of a run once, each class as it is: what each answered, the first word of it."""
        said = {}
        said["bmounttop"] = ask("mount", f"bmounttop fs={FS} at={TOP}")
        seen = ask("snapshot", f"binspect top={TOP} fs={FS} subvolume=@home")
        said["binspect"] = seen
        if not seen.startswith("OK"):
            return {k: v.splitlines()[0][:12] for k, v in said.items()}
        s = fields(seen)
        made = ask("snapshot", f"bcreate top={TOP} fs={FS} subvolume=@home id={s['id']} uuid={s['uuid']} name={NAME}")
        said["bcreate"] = made
        if made.startswith("OK"):
            m = fields(made)
            ref = f"fs={FS} name={NAME} id={m['id']} uuid={m['uuid']} parent={m['parent']} top={TOP}"
            said["bmountsnap"] = ask("mount", f"bmountsnap {ref} at={AT}")
            said["bunmount"] = ask("mount", f"bunmount at={AT}")
            said["bdestroy"] = ask("snapshot", f"bdestroy {ref}")
        said["bunmount top"] = ask("mount", f"bunmount at={TOP}")
        return {k: v.splitlines()[0][:12] for k, v in said.items()}

    def what_is_needed():
        # The units as they are: no /dev/btrfs-control in either, no device at all and a network namespace of
        # its own in the one that makes snapshots. Then the boundaries, by giving each what it must not have
        # and taking from the other what it needs: what fails there is what the units are held to.
        everything = a_pass()
        finding("both-units-as-they-are", everything)
        assert all(v.startswith("OK") for v in everything.values()), everything
        snap, mount = "sysdeck-backup-run-btrfs-snapshot", "sysdeck-backup-run-btrfs-mount"
        for label, unit, lines, fails in [
            ("snapshot-with-no-family-of-addresses-but-AF_UNIX-away", snap, "RestrictAddressFamilies=~AF_UNIX", False),
            ("mount-with-AF_UNIX-away", mount, "RestrictAddressFamilies=~AF_UNIX", False),
            ("mount-without-block-devices", mount, "DeviceAllow=\\nDeviceAllow=char-rtc r", True),
            ("mount-with-a-network-namespace-of-its-own", mount, "PrivateNetwork=yes", True),
            ("mount-with-a-private-tmp", mount, "PrivateTmp=yes", True),
        ]:
            said = with_dropin(unit, lines, a_pass)
            finding(label, said)
            assert all(v.startswith("OK") for v in said.values()) != fails, (label, said)
    attempt("9. what each unit needs of the devices and of the network, and what the one that mounts cannot have", what_is_needed)


    # --- 10. a file system of two disks -------------------------------------------------------------
    def two_disks():
        line = run_on(f"btrfs:{RAID}/@r")
        finding("run-ended raid1", line)
        assert "ended Done" in line and "left 0" in line, line
        nothing_left()
        # The units have no /dev/btrfs-control, and mount a file system of two disks, which the system had
        # registered when it came up.
        # A disk that is not there, and somebody has mounted the file system degraded: a second mount of it,
        # which is the one that a run makes, does not take the option, and the run does not begin. Nothing is
        # made, nothing is left, and the file system of the other is as it was.
        machine.succeed(f"umount /t/raid && wipefs -a /dev/vdf >/dev/null && mount -t btrfs -o degraded UUID={RAID} /t/raid")
        try:
            status, out = bus("alice", "RunSourceNow", "sb", f"btrfs:{RAID}/@r", "false")
            finding("run-on-raid1-with-a-disk-away", out)
            assert status != 0 and "did not begin" in out, out
            assert sh("touch /t/raid/x")[0] == 0 and sh("rm /t/raid/x")[0] == 0, "the file system of the other changed"
            nothing_left()
        finally:
            sh("umount /t/raid")
    attempt("10. a file system of two disks: a run, and a disk away", two_disks)

    assert not failures, f"failed: {failures}"
  '';
}
