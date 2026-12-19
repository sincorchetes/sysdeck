{ pkgs ? import <nixpkgs> { } }:

# The third battery of the backups record (docs/design/backups.md, step 9, the capture class): what the
# library (`rustic_core`, through `sysdeck-backup-repo`) does when it is run the way the class that reads a
# snapshot will run it, before that class is written on an assumption. It uses no unit of sysdeck: a
# probe of the library (`sysdeck-backup-repo-probe`) run in transient units (`systemd-run -p`) with the
# properties the class is meant to have, over a read-only file system mounted where the snapshots are, and
# `restic` as the independent reader of what was written.
#
#   1. reading as a user with no right to the files: with nothing, and with `CAP_DAC_READ_SEARCH` alone;
#      and what the library does with a file it cannot read (does a backup lose files and say nothing?);
#   2. hostile contents: names, links, devices, sockets, hard links, sparse files, xattrs, ACLs, depth;
#   3. a backup killed at several moments: no snapshot, a repository that checks clean, a lock that is free;
#   4. time and memory, for a tree of a hundred thousand files, first, again, and a little changed;
#   5. whether a process with the same uid can read the memory of another, and one with another uid;
#   6. what the sandbox lets the unit write.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps, and asserts only what the
# design cannot do without.
#   nix-build nix/tests/backups-capture-battery.nix
let
  probe = pkgs.callPackage ../package.nix { crates = [ "sysdeck-backup-repo" ]; };

  # The tree that is backed up: what a snapshot of a disk holds that a program must not trust.
  fixtures = pkgs.writeShellScript "fixtures" ''
    set -eu
    t=$1/tree
    mkdir -p $t/plain $t/secret $t/locked-dir $t/special
    echo hello > $t/plain/hello; chmod 644 $t/plain/hello
    echo twin > $t/plain/hl1; ln $t/plain/hl1 $t/plain/hl2
    echo key > $t/secret/key; chmod 600 $t/secret/key; chmod 700 $t/secret
    echo closed > $t/locked; chmod 000 $t/locked
    echo inside > $t/locked-dir/inner; chmod 000 $t/locked-dir
    echo setuid > $t/setuid; chmod 4755 $t/setuid
    echo n > "$t/line$(printf '\nbreak')"
    : > "$t/$(printf 'a%.0s' $(seq 1 255))"
    : > "$t/$(printf '\377\376bytes')"
    : > "$t/tab$(printf '\t')name"
    : > "$t/-rf"
    ln -s /etc/shadow $t/special/link-out
    ln -s link-loop $t/special/link-loop
    ln -s ../plain/hello $t/special/link-rel
    ln -s does-not-exist $t/special/link-dangling
    mkfifo $t/special/fifo
    mknod $t/special/null c 1 3
    python3 -c "import socket; s = socket.socket(socket.AF_UNIX); s.bind('$t/special/sock')"
    truncate -s 1G $t/sparse
    printf x | dd of=$t/sparse bs=1 seek=500M conv=notrunc 2>/dev/null
    setfattr -n user.sysdeck -v marked $t/plain/hello
    setfacl -m u:nobody:r $t/plain/hello
    mkdir -p $t/deep/$(printf 'd/%.0s' $(seq 1 150))
    echo bottom > $t/deep/$(printf 'd/%.0s' $(seq 1 150))end
  '';

  # A big file and a good many small ones, for the backup that is killed.
  bigtree = pkgs.writeShellScript "bigtree" ''
    set -eu
    mkdir -p $1/big/small
    dd if=/dev/urandom of=$1/big/blob bs=1M count=200 2>/dev/null
    seq 1 20000 | xargs -P4 -n500 sh -c 'for n; do echo $n > '$1'/big/small/f$n; done' _
  '';

  # A hundred thousand small files, for the time and the memory.
  manytree = pkgs.writeShellScript "manytree" ''
    set -eu
    for d in $(seq 0 99); do mkdir -p $1/many/$d; done
    seq 1 100000 | xargs -P4 -n1000 sh -c 'for n; do echo $n > '$1'/many/$((n % 100))/f$n; done' _
  '';

  victim = pkgs.writeText "victim.py" ''
    import os, sys, time
    secret = bytearray(b"SECRET-k3yk3yk3yk3y")
    with open(sys.argv[1], "w") as pidfile:
        pidfile.write(str(os.getpid()))
    time.sleep(600)
  '';

  attacker = pkgs.writeText "attacker.py" ''
    import sys
    pid = sys.argv[1]

    def attempt(what, body):
        try:
            print(what, body())
        except Exception as error:
            print(what, "DENIED", type(error).__name__)

    def maps():
        return len(open(f"/proc/{pid}/maps").read().splitlines())

    def environ():
        return len(open(f"/proc/{pid}/environ", "rb").read())

    def memory():
        found = False
        with open(f"/proc/{pid}/mem", "rb", 0) as mem:
            for line in open(f"/proc/{pid}/maps").read().splitlines():
                parts = line.split()
                if "r" not in parts[1]:
                    continue
                low, high = [int(x, 16) for x in parts[0].split("-")]
                try:
                    mem.seek(low)
                    data = mem.read(high - low)
                except (OSError, OverflowError, ValueError):
                    continue
                if b"SECRET-k3yk3yk3yk3y" in data:
                    found = True
        return "FOUND THE SECRET" if found else "read, secret not found"

    attempt("maps", maps)
    attempt("environ", environ)
    attempt("mem", memory)
  '';
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-capture-battery";

  nodes.machine = { pkgs, ... }: {
    virtualisation.emptyDiskImages = [ 900 2048 ];
    virtualisation.memorySize = 3072;
    environment.systemPackages = [ probe ] ++ (with pkgs; [
      restic e2fsprogs util-linux coreutils findutils python3 acl attr diffutils
    ]);
    users.users.sysdeck-backup-capture = { isSystemUser = true; group = "sysdeck-backup-capture"; };
    users.groups.sysdeck-backup-capture = { };
    users.users.sysdeck-backup = { isSystemUser = true; group = "sysdeck-backup"; };
    users.groups.sysdeck-backup = { };
  };

  testScript = ''
    import json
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
            failures.append(name)

    PROBE = "sysdeck-backup-repo-probe"
    KEY = "$CREDENTIALS_DIRECTORY/repokey"
    ROOT_TREE = "/run/sysdeck-backup-mnt/src"
    OPEN_TREE = "/srv/src"

    def props(user="sysdeck-backup-capture", cap=True, rw=None, extra=()):
        """What the class that reads a snapshot is meant to have, one property at a time."""
        p = [
            f"User={user}", "NoNewPrivileges=true", "ProtectSystem=strict", "PrivateTmp=true", "LimitCORE=0",
            f"BindReadOnlyPaths={ROOT_TREE.rsplit('/', 1)[0]}", f"BindReadOnlyPaths={ROOT_TREE}:{OPEN_TREE}",
            "LoadCredential=repokey:/root/repo-key", "RuntimeMaxSec=900",
        ]
        p += ["AmbientCapabilities=CAP_DAC_READ_SEARCH", "CapabilityBoundingSet=CAP_DAC_READ_SEARCH"] if cap else ["CapabilityBoundingSet="]
        if rw:
            p.append(f"ReadWritePaths={rw}")
        return p + list(extra)

    def unit(script, **kw):
        flags = " ".join("-p " + shlex.quote(x) for x in props(**kw))
        return sh(f"systemd-run --wait --collect --pipe -q -E PATH=/run/current-system/sw/bin {flags} -- "
                  f"/run/current-system/sw/bin/sh -c {shlex.quote(script)}")

    def nodes(repo, snapshot):
        """The paths a snapshot holds, read by restic (which is not our code)."""
        status, out = sh(f"restic -r {repo} --password-file /root/repo-key ls --json {snapshot}")
        assert status == 0, out
        found = {}
        for line in out.splitlines():
            try:
                item = json.loads(line)
            except ValueError:
                continue
            if item.get("struct_type") == "node":
                found[item["path"]] = item["type"]
        return found

    def field(out, prefix):
        """The first line of what the probe said that starts with `prefix`."""
        return next((l for l in out.splitlines() if l.startswith(prefix)), f"({prefix} missing in {out[:80]!r})")

    def new_repo(name):
        machine.succeed(f"install -d -o sysdeck-backup-capture -g sysdeck-backup-capture -m 0700 /repos/{name}")
        status, out = unit(f"{PROBE} init /repos/{name} {KEY}", rw=f"/repos/{name}")
        assert status == 0 and "INIT ok" in out, out

    machine.start()
    machine.wait_for_unit("multi-user.target")
    finding("versions", sh("uname -r; restic version | head -1; python3 --version")[1].replace("\n", " | "))
    machine.succeed("install -m 0600 /dev/null /root/repo-key && echo 'correct horse battery staple' > /root/repo-key")

    # --- the disk that is backed up: made as root, then mounted read-only where snapshots are -----------
    machine.succeed("mkfs.ext4 -q -N 400000 /dev/vdb && mkfs.ext4 -q /dev/vdc")
    machine.succeed("mkdir -p /src-rw /repos && mount /dev/vdb /src-rw && mount /dev/vdc /repos")
    machine.succeed("${fixtures} /src-rw && ${bigtree} /src-rw")
    machine.succeed("sync && umount /src-rw")
    machine.succeed("install -d -m 0700 /run/sysdeck-backup-mnt && install -d -m 0755 /srv/src")
    machine.succeed(f"mkdir -p {ROOT_TREE} && mount -o ro /dev/vdb {ROOT_TREE}")
    finding("source", sh(f"findmnt -no OPTIONS {ROOT_TREE}; find {ROOT_TREE}/tree -printf . | wc -c")[1].replace("\n", " | "))

    # --- 1. reading ----------------------------------------------------------------------------------------
    WANTED_READABLE = [
        "/tree/plain/hello", "/tree/plain/hl1", "/tree/plain/hl2", "/tree/secret", "/tree/secret/key",
        "/tree/locked", "/tree/locked-dir", "/tree/locked-dir/inner", "/tree/setuid", "/tree/sparse",
        "/tree/deep", "/tree/special/link-out", "/tree/-rf",
    ]

    def reading():
        # (a) With nothing, where the folder of the mounts is root's alone: the user cannot even get in.
        new_repo("a")
        status, out = unit(f"{PROBE} backup /repos/a {KEY} {ROOT_TREE}/tree /tree", rw="/repos/a", cap=False)
        finding("read-as-nobody-in-the-real-layout", f"exit {status}: " + out.replace("\n", " | ")[:260])
        _, snaps = unit(f"{PROBE} snapshots /repos/a {KEY}", rw="/repos/a", cap=False)
        finding("snapshots-after-that", snaps.replace("\n", " | "))
        assert status != 0 and "COUNT 0" in snaps, "a backup that could not read anything made a snapshot"
        # (b) With nothing, where the folder is open: a tree that is partly unreadable for that user.
        new_repo("b")
        status, out = unit(f"{PROBE} backup /repos/b {KEY} {OPEN_TREE}/tree /tree", rw="/repos/b", cap=False)
        finding("read-as-nobody-in-an-open-folder", f"exit {status}: " + out.replace("\n", " | ")[:700])
        if status == 0:
            snap = [l.split()[1] for l in out.splitlines() if l.startswith("SNAPSHOT")][0]
            present = nodes("/repos/b", snap)
            missing = [p for p in WANTED_READABLE if p not in present]
            finding("a-backup-that-could-not-read-some-files", f"exit 0, {len(present)} entries, MISSING {missing}")
            finding("silent-loss-of-files", "YES: the library returns a snapshot with files missing and no error" if missing else "no: nothing was missing")
        # (c) With CAP_DAC_READ_SEARCH alone, the real layout.
        new_repo("c")
        status, out = unit(f"{PROBE} backup /repos/c {KEY} {ROOT_TREE}/tree /tree", rw="/repos/c")
        finding("read-with-dac-read-search", f"exit {status}: " + out.replace("\n", " | ")[:300])
        assert status == 0, out
        snap = [l.split()[1] for l in out.splitlines() if l.startswith("SNAPSHOT")][0]
        present = nodes("/repos/c", snap)
        missing = [p for p in WANTED_READABLE if p not in present]
        finding("with-the-capability-nothing-is-missing", f"{len(present)} entries, missing {missing}")
        assert "rustic_warnings=0 rustic_errors=0 other=0" in out, "the library said something while it read everything: " + out
        assert not missing, missing
        status, out = unit(f"{PROBE} check /repos/c {KEY} 100", rw="/repos/c")
        assert "errors=0" in out, out
    attempt("1. reading a snapshot as a user with and without CAP_DAC_READ_SEARCH", reading)

    # --- 2. hostile contents ---------------------------------------------------------------------------------------
    def hostile():
        snap = sh("restic -r /repos/c --password-file /root/repo-key snapshots --json | python3 -c 'import json,sys; print(json.load(sys.stdin)[0][\"id\"])'")[1]
        present = nodes("/repos/c", snap)
        total = int(sh(f"find {ROOT_TREE}/tree -printf . | wc -c")[1]) + 1
        finding("entries", f"{len(present)} in the snapshot, {total} on the disk (the folder itself counts)")
        types = {}
        for path, kind in present.items():
            types[kind] = types.get(kind, 0) + 1
        finding("types", types)
        for name in ["link-out", "link-loop", "link-rel", "link-dangling", "fifo", "null", "sock"]:
            finding(f"special {name}", present.get(f"/tree/special/{name}", "ABSENT"))
        assert present["/tree/special/link-out"] == "symlink", "a link that leads out was followed"
        _, size = sh("du -sk /repos/c | cut -f1")
        finding("repository-size-kib", f"{size} for a tree of a 1 GiB sparse file and a few small ones")
        assert int(size) < 20000, "the repository is far larger than a tree of small files and a sparse one"
        odd = [p for p in present if "\n" in p or "\t" in p or len(p.split("/")[-1]) >= 255 or "�" in p or "\\u" in p]
        finding("odd-names-in-the-snapshot", [repr(p)[:80] for p in odd])
        sh("rm -rf /repos/restore && mkdir /repos/restore")
        status, out = sh(f"restic -r /repos/c --password-file /root/repo-key restore {snap} --sparse --target /repos/restore --include /tree")
        finding("restic-restores-it", f"exit {status}: " + out.replace("\n", " | ")[-160:])
        _, same = sh("stat -c '%i' /repos/restore/tree/plain/hl1 /repos/restore/tree/plain/hl2 | sort -u | wc -l")
        finding("hard-links", "kept (one inode)" if same == "1" else f"not kept ({same} inodes)")
        _, sparse = sh("stat -c '%s apparent, %b blocks of %B' /repos/restore/tree/sparse")
        finding("sparse-file-restored", sparse)
        _, acl = sh("getfacl -p /repos/restore/tree/plain/hello | grep -c nobody; getfattr -n user.sysdeck --only-values /repos/restore/tree/plain/hello")
        finding("acl-and-xattr", acl.replace("\n", " | "))
        _, modes = sh("stat -c '%n %a %U' /repos/restore/tree/setuid /repos/restore/tree/secret /repos/restore/tree/locked")
        finding("modes-and-owners", modes.replace("\n", " | "))
        _, device = sh("stat -c '%F %t:%T' /repos/restore/tree/special/null /repos/restore/tree/special/fifo")
        finding("devices-and-pipes-restored", device.replace("\n", " | "))
        _, secret = sh("grep -rl 'root:' /repos/restore/tree 2>/dev/null | head -3")
        assert "link-out" not in secret and secret == "", f"the content of /etc/shadow is in the snapshot: {secret}"
        _, deep = sh("cat /repos/restore/tree/deep/$(printf 'd/%.0s' $(seq 1 150))end")
        assert deep == "bottom", deep
    attempt("2. hostile contents: names, links, devices, sparse, xattrs, ACLs, depth", hostile)

    # --- 3. a backup killed ----------------------------------------------------------------------------------------------
    def killed():
        new_repo("t")
        status, out = unit(f"{PROBE} backup /repos/t {KEY} {ROOT_TREE}/big /big", rw="/repos/t")
        assert status == 0, out
        millis = int([l.split()[1] for l in out.splitlines() if l.startswith("MILLIS")][0])
        finding("a-whole-backup-of-the-big-tree", f"{millis} ms, " + [l for l in out.splitlines() if l.startswith("PEAK")][0])
        new_repo("k")
        flags = " ".join("-p " + shlex.quote(x) for x in props(rw="/repos/k"))
        for fraction in [0.05, 0.2, 0.4, 0.6, 0.85]:
            delay = max(0.15, millis * fraction / 1000)
            machine.succeed(
                f"systemd-run --unit=bk -E PATH=/run/current-system/sw/bin {flags} -- /run/current-system/sw/bin/sh -c "
                + shlex.quote(f"{PROBE} backup /repos/k {KEY} {ROOT_TREE}/big /big") + " >/dev/null 2>&1"
            )
            sh(f"sleep {delay:.2f}")
            alive = sh("systemctl is-active bk")[1]
            sh("systemctl kill -s KILL --kill-whom=all bk")
            machine.wait_until_succeeds("test \"$(systemctl is-active bk)\" != active && test \"$(systemctl is-active bk)\" != activating", timeout=30)
            sh("systemctl reset-failed bk")
            _, snaps = unit(f"{PROBE} snapshots /repos/k {KEY}", rw="/repos/k")
            _, check = unit(f"{PROBE} check /repos/k {KEY} 100", rw="/repos/k")
            _, locks = sh("ls /repos/k/locks 2>/dev/null | wc -l")
            finding(f"killed-at-{int(fraction * 100)}-percent", f"after {delay:.2f}s ({alive} when killed): {field(snaps, "COUNT")}; {field(check, "CHECK")}; files in locks/: {locks}")
            assert "errors=0" in check, f"a killed backup left a repository that does not check: {check}"
            count = int(field(snaps, "COUNT").split()[1])
            assert count in (0, 1), f"{count} snapshots: more than the run that was not killed"
        # The repository is as good as new: a whole backup after all the kills.
        status, out = unit(f"{PROBE} backup /repos/k {KEY} {ROOT_TREE}/big /big", rw="/repos/k")
        assert status == 0, "the backup after the kills: " + out
        _, snaps = unit(f"{PROBE} snapshots /repos/k {KEY}", rw="/repos/k")
        _, check = unit(f"{PROBE} check /repos/k {KEY} 100", rw="/repos/k")
        finding("after-the-kills-a-whole-backup", f"{field(snaps, "COUNT")}; {field(check, "CHECK")}")
        assert "errors=0" in check
    attempt("3. a backup killed at several moments", killed)

    # --- 4. time and memory --------------------------------------------------------------------------------------------------
    def size():
        # The disk is made again as root (it is read-only where it is backed up) and mounted back.
        def on_the_disk(command):
            machine.succeed(f"umount {ROOT_TREE} && mount /dev/vdb /src-rw && {command} && sync && umount /src-rw && mount -o ro /dev/vdb {ROOT_TREE}")

        on_the_disk("${manytree} /src-rw")
        new_repo("m")
        finding("many-files", sh(f"find {ROOT_TREE}/many -printf . | wc -c")[1] + " entries")
        change = "for n in $(seq 1 1000); do echo changed > /src-rw/many/0/f$((n * 100)); done"
        for label in ["first", "again-unchanged", "a-thousand-changed"]:
            if label == "a-thousand-changed":
                on_the_disk(change)
            status, out = unit(f"{PROBE} backup /repos/m {KEY} {ROOT_TREE}/many /many", rw="/repos/m")
            assert status == 0, out
            took = [l for l in out.splitlines() if l.startswith(("MILLIS", "PEAK"))]
            finding(f"backup-{label}", " ".join(took))
        _, check = unit(f"{PROBE} check /repos/m {KEY}", rw="/repos/m")
        finding("check-structure", check.replace("\n", " | "))
        _, listing = unit(f"{PROBE} snapshots /repos/m {KEY}", rw="/repos/m")
        finding("snapshots", field(listing, "COUNT"))
        _, full = unit(f"{PROBE} check /repos/m {KEY} 100", rw="/repos/m")
        finding("check-reading-everything", full.replace("\n", " | "))
        assert "errors=0" in full
    attempt("4. time and memory for a tree of a hundred thousand files", size)

    # --- 5. can another process read the memory of the one that holds the key ----------------------------------------------------
    def memory_of_another():
        finding("yama-ptrace-scope", sh("cat /proc/sys/kernel/yama/ptrace_scope")[1])
        machine.succeed(
            "systemd-run --unit=victim -E PATH=/run/current-system/sw/bin -p User=sysdeck-backup-capture -p LimitCORE=0 "
            "-- /run/current-system/sw/bin/python3 ${victim} /tmp/victim.pid >/dev/null 2>&1"
        )
        try:
            machine.wait_until_succeeds("test -s /tmp/victim.pid", timeout=30)
        except Exception:
            print("DIAGNOSTIC " + sh("systemctl status victim --no-pager; journalctl -u victim --no-pager | tail -n 12")[1].replace("\n", " | "))
            raise
        pid = sh("cat /tmp/victim.pid")[1]
        runs = [
            ("the-same-uid", ["User=sysdeck-backup-capture"]),
            ("another-uid", ["User=sysdeck-backup"]),
            ("another-uid-with-ProtectProc-invisible", ["User=sysdeck-backup", "ProtectProc=invisible", "ProcSubset=pid"]),
            ("the-same-uid-with-ProtectProc-invisible", ["User=sysdeck-backup-capture", "ProtectProc=invisible", "ProcSubset=pid"]),
        ]
        results = {}
        for label, extra in runs:
            flags = " ".join("-p " + shlex.quote(x) for x in extra + ["NoNewPrivileges=true", "CapabilityBoundingSet="])
            _, out = sh(f"systemd-run --wait --collect --pipe -q -E PATH=/run/current-system/sw/bin {flags} -- /run/current-system/sw/bin/python3 ${attacker} {pid}")
            results[label] = out
            finding(f"read-the-memory-as {label}", out.replace("\n", " | "))
        sh("systemctl stop victim")
        assert "FOUND" not in results["another-uid"], "a process of another uid read the memory of the holder of the key"
        assert "FOUND" not in results["another-uid-with-ProtectProc-invisible"], results
    attempt("5. reading the memory of the process that holds the key", memory_of_another)

    # --- 6. what the sandbox lets the unit write ---------------------------------------------------------------------------------------
    def writes():
        status, out = unit("touch /repos/k/x && echo repo-ok; touch /etc/x || echo etc-denied; touch /var/x || echo var-denied; "
                           "touch /tmp/x && echo tmp-private; touch /run/sysdeck-backup-mnt/x || echo mnt-denied; touch /srv/src/x || echo src-denied", rw="/repos/k")
        finding("where-the-unit-can-write", out.replace("\n", " | "))
        assert "repo-ok" in out and "etc-denied" in out and "var-denied" in out and "src-denied" in out, out
        _, tmp = sh("ls /tmp/x 2>&1")
        assert "No such file" in tmp, "the private /tmp of the unit is the host's"
    attempt("6. what the sandbox lets the unit write", writes)

    assert not failures, f"failed: {failures}"
  '';
}
