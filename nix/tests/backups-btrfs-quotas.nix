{ pkgs ? import <nixpkgs> { } }:

# The time of the steps of a run on a file system with **quota groups** and a subvolume with a great
# number of files that is changed after the snapshot (docs/design/backups.md, "Btrfs, X4"): what a snapshot
# costs to make, to mount and to delete when every extent that the two share has to be accounted. The
# classes give a command 30 seconds to read and make a snapshot and 120 to delete one, and the unit ends
# at 180: here is what they take. It is its own test because it is slow and the others are not:
#
#   nix-build nix/tests/backups-btrfs-quotas.nix
#
# Each measure prints `FINDING <key>: <seconds>`, which the record keeps.
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-btrfs-quotas";

  nodes.machine = import ./fixtures/btrfs-node.nix;

  testScript = ''
    import time

    ${builtins.readFile ./fixtures/btrfs-lib.py}

    FILES = 30000
    make_the_machine()

    def timed(label, body):
        began = time.monotonic()
        result = body()
        seconds = time.monotonic() - began
        finding(label, f"{seconds:.1f} s")
        return result, seconds

    def with_quotas():
        machine.succeed("btrfs quota enable /t/main && btrfs quota rescan -w /t/main")
        # A lot of small files and some big ones, in a subvolume that has a nested folder tree.
        machine.succeed("cd /t/main/@home && mkdir -p a b c d e && for d in a b c d e; do "
                        f"seq {FILES // 5} | sed 's/$/.f/' | (cd $d && xargs touch); done")
        machine.succeed("cd /t/main/@home && for n in 1 2 3 4 5 6 7 8; do dd if=/dev/urandom of=big$n bs=1M count=40 2>/dev/null; done && sync")
        machine.succeed("btrfs quota rescan -w /t/main")
        finding("files", sh("find /t/main/@home -type f | wc -l")[1])
        finding("qgroups", sh("btrfs qgroup show /t/main | head -5")[1].replace("\n", " | "))

        top_of_the_class()
        seen = fields(ask("snapshot", f"binspect top={TOP} fs={FS} subvolume=@home"))
        made, took = timed("snapshot-made", lambda: ask("snapshot", f"bcreate top={TOP} fs={FS} subvolume=@home id={seen['id']} uuid={seen['uuid']} name={NAME}"))
        assert made.startswith("OK"), made
        assert took < 30, f"the class gives a snapshot 30 s: {took}"
        snap = fields(made)
        # What is changed after the snapshot is shared no more: every extent has to be accounted twice.
        machine.succeed("cd /t/main/@home && for n in 1 2 3 4 5 6 7 8; do dd if=/dev/urandom of=big$n bs=1M count=20 conv=notrunc 2>/dev/null; done "
                        "&& for d in a b c d e; do (cd $d && ls | head -3000 | xargs rm -f); done && sync")
        ref = f"fs={FS} name={NAME} id={snap['id']} uuid={snap['uuid']} parent={snap['parent']} top={TOP}"
        out, took = timed("snapshot-mounted", lambda: ask("mount", f"bmountsnap {ref} at={AT}"))
        assert out == "OK" and took < 120, (out, took)
        out, took = timed("snapshot-unmounted", lambda: ask("mount", f"bunmount at={AT}"))
        assert out == "OK" and took < 120, (out, took)
        out, took = timed("snapshot-deleted", lambda: ask("snapshot", f"bdestroy {ref}"))
        assert out == "OK", out
        assert took < 120, f"the class gives a delete 120 s and the unit 180: {took}"
        _, took = timed("deleted-for-good (subvolume sync)", lambda: sh("btrfs subvolume sync /t/main"))
        finding("sync-after-delete", f"{took:.1f} s: the cleaner works after the call, which has not waited for it")
        out, took = timed("top-unmounted", lambda: ask("mount", f"bunmount at={TOP}"))
        assert out == "OK" and took < 120, (out, took)
        nothing_left()

    def whole_run():
        # The same through the bus, with the churn of the files already there: how long a trial run takes.
        line, took = timed("whole-run", lambda: run_on(f"btrfs:{FS}/@home"))
        assert "ended Done" in line and "left 0" in line, line
        assert took < 170, f"a run has to fit in what it is given: {took}"
        nothing_left()

    attempt("1. a snapshot, its mount and its delete on a file system with quota groups", with_quotas)
    attempt("2. a whole run on it", whole_run)
    assert not failures, f"failed: {failures}"
  '';
}
