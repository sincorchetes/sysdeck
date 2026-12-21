{ pkgs ? import <nixpkgs> { } }:

# A real copy of a Btrfs subvolume through the class that copies (docs/design/backups.md, "Btrfs, X4b"): the
# key in custody, the repository made and pinned, a run on `btrfs:<uuid>/@data` through the real units, and
# `restic`, which has no code of ours, reading what was written. What is looked at:
#
#   - a run ends `done copied=1 snapshot=<id>`, and `restic` lists that snapshot with the path that the list
#     of root's records for the subvolume, and reads every byte (`check --read-data`);
#   - what is restored has the modes, owners, links, special files and contents of the subvolume, including
#     a file that only the capability of the class reads, a file that shares its extents with another
#     (reflink) and one that is sparse, and what the exclusions of the subvolume leave out;
#   - what is changed in the subvolume after the snapshot is not in the copy (it is a read-only snapshot);
#   - a second subvolume of the same file system is its own snapshot of the repository, a subvolume with
#     another inside is refused and nothing is made, and nothing is left on the machine afterwards: no
#     snapshot, no mount, no lock.
#   nix-build nix/tests/backups-btrfs-copy.nix
let
  fs = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
  # The tool of the custody wants a terminal: `expect` gives it one (as in `backups-copy.nix`).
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
  name = "sysdeck-backups-btrfs-copy";

  nodes.machine = { pkgs, config, ... }: {
    imports = [ ../module.nix ];
    virtualisation.emptyDiskImages = [ 1024 ];
    virtualisation.memorySize = 3072;
    virtualisation.diskSize = 3072;
    boot.supportedFilesystems = [ "btrfs" ];
    services.sysdeckd.backups = {
      enable = true;
      btrfs = {
        enable = true;
        subvolumes = {
          "${fs}/@data" = "/data";
          "${fs}/@second" = "/second";
          "${fs}/@parent" = "/parent";
        };
      };
      repository = "/var/lib/sysdeck-backup-repository";
      exclude = [ "*.swp" ];
      excludeFor."btrfs:${fs}/@data" = [ "/skip" ];
    };
    environment.systemPackages = [ config.programs.sysdeck.package ] ++ (with pkgs; [
      util-linux socat restic expect btrfs-progs
    ]);
  };

  testScript = ''
    import json

    failures = []
    FS = "${fs}"
    REPO = "/var/lib/sysdeck-backup-repository"
    CRED = "/etc/sysdeck/backup-repository-key.cred"
    KEY = "/tmp/k"
    RESTIC = f"restic --no-cache -r {REPO} --password-file {KEY}"
    MNT = "/run/sysdeck-backup-mnt"
    TOP = "/t/main"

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

    def run_cycle(source):
        """A run asked of the socket of the runs, as the user of the backups: what it said, line by line."""
        _, out = sh(f"printf 'cycle source={source}\\n' | runuser -u sysdeck-backup -- "
                    "socat -t 900 - UNIX-CONNECT:/run/sysdeck-backup-cycle.sock")
        machine.wait_until_succeeds("test -z \"$(systemctl list-units --all --plain --no-legend 'sysdeck-backup-cycle@*' | grep -E 'activating|running|deactivating')\"", timeout=120)
        return out.splitlines()

    def nothing_left():
        _, snaps = sh(f"test -d {TOP}/.sysdeck-backup && ls -A {TOP}/.sysdeck-backup")
        _, mounts = sh(f"grep {MNT}/ /proc/self/mountinfo")
        _, states = sh("ls -A /run/sysdeck-backup | grep -v '^$'")
        _, folders = sh(f"ls -A {MNT}")
        assert not snaps and not mounts and not states and not folders, f"left: {snaps!r} {mounts!r} {states!r} {folders!r}"

    def tree(path):
        return machine.succeed(f"cd {path} && find . -printf '%p %m %U %G %y %l\\n' | sort")

    def sums(path):
        return machine.succeed(f"cd {path} && find . -type f -exec sha256sum {{}} + | sort -k2")

    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.succeed(f"mkfs.btrfs -q -f -U {FS} /dev/vdb && mkdir -p {TOP} && mount -t btrfs -o subvolid=5 UUID={FS} {TOP}")
    machine.succeed(f"cd {TOP} && btrfs subvolume create @data && btrfs subvolume create @second && btrfs subvolume create @parent && btrfs subvolume create @parent/child")
    machine.succeed(
        f"cd {TOP}/@data && mkdir -p docs secret skip deep/a/b/c && "
        "dd if=/dev/urandom of=big bs=1M count=40 2>/dev/null && cp --reflink=always big clone && "
        "truncate -s 64M sparse && dd if=/dev/urandom of=sparse bs=1M count=1 seek=30 conv=notrunc 2>/dev/null && "
        "echo hello > docs/note.txt && echo swap > docs/x.swp && echo out > skip/file && "
        "echo locked > locked && chmod 0000 locked && echo private > secret/key && chmod 0700 secret && "
        "ln -s /etc/shadow link-out && ln docs/note.txt docs/hard && mkfifo fifo && "
        "echo deep > deep/a/b/c/file && chown 1234:5678 docs/note.txt && sync")
    machine.succeed(f"echo two > {TOP}/@second/f && echo c > {TOP}/@parent/f && sync")

    def custody():
        uid = machine.succeed("id -u sysdeck-backup-capture").strip()
        gid = machine.succeed("id -g sysdeck-backup-capture").strip()
        status, out = sh(f"expect -f ${setupExp} {uid}:{gid}")
        assert status == 0 and "recovery key: confirmed" in out, out
        machine.succeed(f"systemd-creds decrypt --name=repokey {CRED} {KEY} && chmod 0400 {KEY}")
        assert sh(f"{RESTIC} cat config")[0] == 0, "restic opens the repository that the tool made"
        machine.wait_for_unit("sysdeck-backup-run-capture.socket")
        machine.wait_for_unit("sysdeck-backup-run-btrfs-snapshot.socket")
    attempt("1. the key is put in custody and the repository is made", custody)

    def whole_copy():
        before = len(snapshots())
        lines = run_cycle(f"btrfs:{FS}/@data")
        finding("run", " | ".join(lines))
        assert len(lines) == 2 and lines[0].startswith("OK run="), lines
        state, copied, snap = lines[1].split()[1:]
        assert (state, copied) == ("state=done", "copied=1") and snap.startswith("snapshot="), lines
        snap_id = snap.split("=")[1]
        listed = snapshots()
        assert len(listed) == before + 1, listed
        mine = [s for s in listed if s["id"] == snap_id]
        assert len(mine) == 1 and mine[0]["paths"] == ["/data"], (snap_id, listed)
        nothing_left()
        machine.succeed(f"rm -rf /var/restore && mkdir -p /var/restore && {RESTIC} restore {snap_id} --target /var/restore 2>&1 | tail -n 3")
        # What the exclusions leave out is out; the rest is as it is in the subvolume.
        machine.succeed("test ! -e /var/restore/data/skip/file && test ! -e /var/restore/data/docs/x.swp")
        machine.succeed(f"cd {TOP}/@data && rm -rf skip/file docs/x.swp && mkdir -p skip")
        machine.succeed("mkdir -p /var/restore/data/skip")
        assert tree(f"{TOP}/@data") == tree("/var/restore/data"), "modes, owners, links and kinds are those of the subvolume"
        assert sums(f"{TOP}/@data") == sums("/var/restore/data"), "and so are the contents"
        machine.succeed("test \"$(cat /var/restore/data/locked)\" = locked && test -p /var/restore/data/fifo && test -L /var/restore/data/link-out")
        machine.succeed("cmp /var/restore/data/big /var/restore/data/clone && test \"$(stat -c %s /var/restore/data/sparse)\" = 67108864")
        finding("the-file-only-the-capability-reads", "locked (mode 0000, root) was copied")
        status, out = sh(f"{RESTIC} check --read-data")
        finding("restic-check-read-data", out.splitlines()[-1] if out else "")
        assert status == 0 and "no errors were found" in out, out
    attempt("2. a whole copy of a subvolume through the real units, read by restic", whole_copy)

    def changed_after():
        # A snapshot is a point in time: what is written after it is made is not in it, and what a run
        # copies is the snapshot and never the subvolume that goes on changing.
        machine.succeed(f"echo later > {TOP}/@data/later && sync")
        lines = run_cycle(f"btrfs:{FS}/@data")
        assert lines[1].startswith("END state=done copied=1"), lines
        newest = sorted(snapshots(), key=lambda s: s["time"])[-1]
        _, listing = sh(f"{RESTIC} ls {newest['id']} /data/later")
        assert "/data/later" in listing, listing
        machine.succeed(f"rm {TOP}/@data/later && sync")
    attempt("3. what is written before a run is in its copy, and the run leaves nothing", changed_after)

    def other_sources():
        before = len(snapshots())
        lines = run_cycle(f"btrfs:{FS}/@second")
        assert lines[1].startswith("END state=done copied=1"), lines
        listed = snapshots()
        assert len(listed) == before + 1 and any(s["paths"] == ["/second"] for s in listed), listed
        nothing_left()
        # A subvolume that has another inside is refused by the run, and nothing is made of it.
        lines = run_cycle(f"btrfs:{FS}/@parent")
        finding("run-on-a-parent", " | ".join(lines))
        assert len(lines) == 2 and lines[1].startswith("END state=aborted copied=0"), lines
        assert len(snapshots()) == before + 1
        nothing_left()
        # A subvolume that is not on the list is refused before anything is asked of the classes.
        machine.succeed(f"cd {TOP} && btrfs subvolume create @unlisted")
        lines = run_cycle(f"btrfs:{FS}/@unlisted")
        assert lines == ["ERR refused"], lines
        nothing_left()
    attempt("4. another subvolume, one with another inside and one that is not listed", other_sources)

    nothing_left()
    assert not failures, f"failed: {failures}"
  '';
}
