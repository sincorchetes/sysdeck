import shlex

# What the tests of the Btrfs classes share (docs/design/backups.md, "Btrfs, X4"). It is read by
# `builtins.readFile` into the script of a test, which has `machine`.
failures = []
FS = "d850e6f5-459f-44da-b3be-9a0168fd2c10"
TINY = "0b2f6c1e-3a47-4c52-9d8e-5a1f7e6b4c33"
RO = "7c9d1e2a-5b3f-4a68-8e1d-2f4b6a8c0d11"
RAID = "5e0c7a31-9d42-4b86-a1f3-6c2d8e4b9a07"
NAME = "sysdeck-bak-20270115T080000Z-00000000000000ab"
OTHER = "sysdeck-bak-20270115T080000Z-00000000000000cd"
MNT = "/run/sysdeck-backup-mnt"
RUN = "00000000000000ab"
TOP = f"{MNT}/{RUN}-top"
AT = f"{MNT}/{RUN}"
OUR_DIR = ".sysdeck-backup"
# Where the test itself sees the top level of each file system, which is no business of the classes.
SEEN = {FS: "/t/main", TINY: "/t/tiny", RO: "/t/ro", RAID: "/t/raid"}


def sh(cmd):
    status, out = machine.execute(cmd + " 2>&1")
    return status, out.strip()


def finding(key, value):
    print(f"FINDING {key}: {value}")


def sweep_by_hand():
    """What a failed experiment left: our mounts, our snapshots and the files of the runs."""
    sh(f"for m in $(grep ' {MNT}/' /proc/self/mountinfo | cut -d' ' -f5 | sort -r); do umount $m; done")
    for seen in SEEN.values():
        sh(f"test -d {seen}/{OUR_DIR} && for s in {seen}/{OUR_DIR}/*; do btrfs subvolume delete $s; done")
    sh(f"rm -rf {MNT}/* /run/sysdeck-backup/*")


def attempt(name, body):
    try:
        body()
        print(f"PASS {name}")
    except Exception as error:
        print(f"FAIL {name}: {str(error)[:1500]}")
        _, log = sh("journalctl -b -o short-monotonic --no-pager -u 'sysdeck-backup*' | tail -n 60")
        print("DIAGNOSTIC " + log.replace("\n", " | "))
        failures.append(name)
        # What this failure left must not decide the next experiment.
        sh("rm -f /run/stall-snapshot /run/stall-unmount; systemctl stop 'sysdeck-backup-cycle@*' 'sysdeck-backup-run-btrfs-*@*' || true")
        sweep_by_hand()


def bus(user, method, signature="", *args):
    words = " ".join(shlex.quote(a) for a in args)
    return sh(f"runuser -u {user} -- busctl --system call org.sysdeck.Backups1 /org/sysdeck/Backups1 "
              f"org.sysdeck.Backups1 {method} {signature} {words}")


def ask(sock, line, user="sysdeck-backup"):
    """One line to a class, as `user`: what it answered."""
    return sh(f"printf '{line}\\n' | runuser -u {user} -- socat -t 20 - UNIX-CONNECT:/run/sysdeck-backup-btrfs-{sock}.sock")[1]


def fields(reply):
    """`key=value` words of the first line of a reply."""
    return dict(w.split("=", 1) for w in reply.splitlines()[0].split()[1:] if "=" in w)


def cycle_log():
    return sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service'")[1]


def ended():
    return len([l for l in cycle_log().splitlines() if " ended " in l])


def settle():
    """A run is over when its unit has ended, after the sweep: the next one must not meet it."""
    machine.wait_until_succeeds("test -z \"$(systemctl list-units --all --plain --no-legend 'sysdeck-backup-cycle@*' | grep -E 'activating|running|deactivating')\"", timeout=120)


def run_on(source, user="alice"):
    """A run through the bus, waited for to its end: the line it ended with."""
    before = ended()
    status, out = bus(user, "RunSourceNow", "sb", source, "false")
    assert status == 0 and out.startswith('s "started '), out
    machine.wait_until_succeeds(
        f"test $(journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service' | grep -c ' ended ') -gt {before}", timeout=120)
    settle()
    return [l for l in cycle_log().splitlines() if " ended " in l][-1]


def snapshots():
    """What of ours the file systems have: the names in our folder, as the test sees them."""
    found = []
    for fs, seen in SEEN.items():
        _, out = sh(f"test -d {seen}/{OUR_DIR} && ls -A {seen}/{OUR_DIR}")
        found += [f"{fs}/{n}" for n in out.split() if n]
    return found


def our_mounts():
    return sh(f"grep {MNT}/ /proc/self/mountinfo")[1].splitlines()


def nothing_left():
    settle()
    snaps, mounts = snapshots(), our_mounts()
    _, states = sh("ls -A /run/sysdeck-backup")
    _, folders = sh(f"ls -A {MNT}")
    assert not snaps and not mounts and not states and not folders, f"left: {snaps} {mounts} {states!r} {folders!r}"


def top_of_the_class(fs=FS):
    """The class that mounts mounts the top level of `fs` where a run of ours would."""
    out = ask("mount", f"bmounttop fs={fs} at={TOP}")
    assert out == "OK", out


def make_the_machine():
    """The three file systems with the UUIDs that the configuration names, and what the tests look at."""
    machine.start()
    machine.wait_for_unit("multi-user.target")
    for dev, fs in [("vdb", FS), ("vdc", TINY), ("vdd", RO)]:
        machine.succeed(f"mkfs.btrfs -q -f -U {fs} /dev/{dev}")
    machine.succeed(f"mkfs.btrfs -q -f -d raid1 -m raid1 -U {RAID} /dev/vde /dev/vdf")
    machine.succeed("mkdir -p /t/main /t/tiny /t/ro /t/raid")
    for fs, seen in SEEN.items():
        machine.succeed(f"mount -t btrfs -o subvolid=5 UUID={fs} {seen}")
    machine.succeed("cd /t/main && btrfs subvolume create @home && btrfs subvolume create @work "
                    "&& btrfs subvolume create @work/data && btrfs subvolume create @parent "
                    "&& btrfs subvolume create @parent/child && btrfs subvolume create @mixed "
                    "&& btrfs subvolume create plain && mkdir dir")
    machine.succeed("echo hello > /t/main/@home/hello && dd if=/dev/urandom of=/t/main/@home/big bs=1M count=3 2>/dev/null "
                    "&& echo data > /t/main/@work/data/f && echo p > /t/main/plain/f && sync")
    machine.succeed("cd /t/tiny && btrfs subvolume create @data && echo t > @data/f")
    machine.succeed("cd /t/ro && btrfs subvolume create @ro && echo r > @ro/f && sync")
    machine.succeed("cd /t/raid && btrfs subvolume create @r && echo r > @r/f && sync")
    machine.succeed("mount -o remount,ro /t/ro")
    finding("versions", sh("btrfs --version; uname -r; systemctl --version | head -1")[1].replace("\n", " | "))
