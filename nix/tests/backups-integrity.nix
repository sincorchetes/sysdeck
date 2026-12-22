{ pkgs ? import <nixpkgs> { } }:

# What the integrity runs do when the destination goes away, and what a check of a share of the data finds
# (docs/design/backups.md, "The LVM exit condition" and "Retention, integrity and alarms"), with the real unit
# of maintenance on a repository that lives on a device that the test can pull:
#   - the repository is on a device-mapper device with a delay, so that a prune lasts; once retention has
#     forgotten and the prune has begun, the device is made to fail every request (the cable pulled): the
#     round must not end well, the file system is put right and the device comes back, and then every snapshot
#     that is left is read whole by `restic`, and the next round is clean and takes whatever was left;
#   - one pack is damaged in the middle: a round that reads half of the data finds it some times and not
#     others (a sampling, never a statement about all the data), and a round that reads all of it, every time.
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps.
#   nix-build nix/tests/backups-integrity.nix
let
  inherit (import ./fixtures/backups-history.nix { inherit pkgs; }) gen setupExp;
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-integrity";

  nodes.machine = { pkgs, config, ... }: {
    imports = [ ../module.nix ];
    virtualisation.emptyDiskImages = [ 1024 1536 ];
    virtualisation.memorySize = 3072;
    virtualisation.diskSize = 4096;
    boot.kernelModules = [ "dm_mod" "dm_snapshot" "dm_delay" "xfs" "ext4" ];
    services.lvm.enable = true;
    services.sysdeckd.backups = {
      enable = true;
      volumes = { "vg0/data" = "/data"; };
      repository = "/mnt/disk/repo";
      retention = { last = 3; checkPercent = 100; };
    };
    environment.systemPackages = [ config.programs.sysdeck.package ] ++ (with pkgs; [
      lvm2 xfsprogs e2fsprogs util-linux socat restic python3 procps expect
    ]);
  };

  testScript = ''
    import json

    failures = []
    REPO = "/mnt/disk/repo"
    AS = "runuser -u sysdeck-backup-capture --"
    RESTIC = f"{AS} restic --no-cache -r {REPO} --password-file /tmp/k"
    POLICY = "/etc/sysdeck/backup-retention"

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

    def said_by_the_round():
        _, said = sh("journalctl -b -o cat --no-pager -u sysdeck-backup-maintain.service | grep -E '^(incomplete|retention|prune|check):|not ready|failed:|policy|pinned'")
        lines = said.splitlines()
        starts = [i for i, l in enumerate(lines) if l.startswith("incomplete:")]
        return "\n".join(lines[starts[-1]:] if starts else lines)

    def round_():
        status, _ = sh("systemctl start sysdeck-backup-maintain.service")
        return status, said_by_the_round()

    def device(table):
        machine.succeed(f"dmsetup suspend --noflush repo && dmsetup load repo --table '{table}' && dmsetup resume repo")

    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.succeed("pvcreate -ff -y /dev/vdb && vgcreate vg0 /dev/vdb && lvcreate -L 440M -n data vg0 && mkfs.xfs -q /dev/vg0/data")
    machine.succeed("mkdir -p /mnt/data && mount /dev/vg0/data /mnt/data")
    sectors = machine.succeed("blockdev --getsz /dev/vdc").strip()
    PLAIN = f"0 {sectors} linear /dev/vdc 0"
    SLOW = f"0 {sectors} delay /dev/vdc 0 200"
    GONE = f"0 {sectors} error"
    machine.succeed(f"dmsetup create repo --table '{PLAIN}' && mkfs.ext4 -q /dev/mapper/repo && mkdir -p /mnt/disk && mount /dev/mapper/repo /mnt/disk")

    def history():
        uid = machine.succeed("id -u sysdeck-backup-capture").strip()
        gid = machine.succeed("id -g sysdeck-backup-capture").strip()
        machine.succeed(f"expect -f ${setupExp} {uid}:{gid}")
        machine.succeed("systemd-creds decrypt --name=repokey /etc/sysdeck/backup-repository-key.cred /tmp/k && chown sysdeck-backup-capture /tmp/k && chmod 0400 /tmp/k")
        machine.succeed("mkdir -p /srv/tree && python3 ${gen} /srv/tree 12000 1 first && chown -R sysdeck-backup-capture /srv/tree")
        for n in range(6):
            if n:
                machine.succeed(f"python3 ${gen} /srv/tree 12000 {n + 1} change && chown -R sysdeck-backup-capture /srv/tree")
            machine.succeed(f"{RESTIC} backup /srv/tree >/dev/null 2>&1")
        assert len(snapshots()) == 6
        finding("history", sh(f"du -sm {REPO} | cut -f1")[1] + " MiB, 6 snapshots")
    attempt("1. a repository on a device that can be pulled, with a history of six snapshots", history)

    def a_share_of_the_data():
        # One data pack, damaged in the middle.
        pack = machine.succeed(f"find {REPO}/data -type f -size +1M | head -n 1").strip()
        machine.succeed(f"cp -p {pack} /tmp/pack.orig")
        machine.succeed(f"dd if=/dev/urandom of={pack} bs=4k count=2 seek=40 conv=notrunc 2>/dev/null")
        machine.succeed("rm -f " + POLICY + " && printf 'last=10\\ncheck_percent=50\\n' > " + POLICY)
        found = 0
        rounds = 14
        for _ in range(rounds):
            status, said = round_()
            assert "check: errors=" in said, f"the round did not reach its check: {said}"
            if "check: errors=0" not in said:
                found += 1
        finding("half-of-the-data", f"{found} of {rounds} rounds found the damaged pack")
        assert 0 < found < rounds, f"a share of the data is a sampling: it found it {found} times of {rounds}"
        machine.succeed("rm -f " + POLICY + " && printf 'last=10\\ncheck_percent=100\\n' > " + POLICY)
        for _ in range(3):
            status, said = round_()
            assert "check: errors=" in said and "check: errors=0" not in said, f"a full read must find it every time: {said}"
        finding("all-of-the-data", "3 of 3 rounds found it")
        machine.succeed("rm -f " + POLICY + " && printf 'last=3\\ncheck_percent=100\\n' > " + POLICY)
        machine.succeed(f"cat /tmp/pack.orig > {pack}")
        status, out = sh(f"{RESTIC} check --read-data")
        assert status == 0, "the pack is put back whole: " + out
    attempt("2. a check of half the data finds a damaged pack some times, all of it every time", a_share_of_the_data)

    def the_cable_pulled_in_a_prune():
        device(SLOW)
        prunes = lambda: int(sh("journalctl -b -o cat --no-pager -u sysdeck-backup-maintain.service | grep -c '^prune:'")[1] or 0)
        prunes_before = prunes()
        finding("marker-before-the-pull", sh(f"ls -li {REPO}/sysdeck-marker; wc -c {REPO}/sysdeck-marker")[1].replace("\n", " | "))
        # Retention has forgotten (three snapshot files are gone) and the prune has begun: the cable is pulled in the
        # same shell that sees it, so that no round trip of the test is in the way.
        machine.succeed(
            "systemctl start --no-block sysdeck-backup-maintain.service; "
            f"timeout 900 sh -c \"until [ \$(ls {REPO}/snapshots | wc -l) -le 3 ]; do sleep 0.05; done\" && "
            f"dmsetup suspend --noflush repo && dmsetup load repo --table '{GONE}' && dmsetup resume repo"
        )
        _, said = sh("journalctl -b -o cat --no-pager -u sysdeck-backup-maintain.service")
        assert prunes() == prunes_before, "the prune had ended before the cable was pulled: " + said
        machine.wait_until_succeeds("systemctl show -p ActiveState --value sysdeck-backup-maintain.service | grep -qE '^(inactive|failed)$'", timeout=300)
        _, result = sh("systemctl show -p Result,ExecMainStatus sysdeck-backup-maintain.service | tr '\\n' ' '")
        finding("round-with-the-cable-pulled", result + " | " + said_by_the_round().replace("\n", " | "))
        assert "Result=success" not in result, result
        # It says what it was (the destination went away), not "the repository is damaged", and it leaves
        # the round as cut in the middle, which is for somebody to look at and not a round held back.
        last_failure = sh("journalctl -b -o cat --no-pager -u sysdeck-backup-maintain.service | grep -E '^failed:' | tail -n 1")[1]
        finding("what-the-round-said", last_failure)
        assert last_failure == "failed: the destination went away in the middle of the round", last_failure
        recorded = machine.succeed("cat /var/lib/sysdeck-backup-maintain/last").strip()
        finding("record-after-the-pull", recorded)
        assert recorded.endswith("how=interrupted check=- restore=-"), recorded
        # The cable back: the file system is put right as after a real cut, and the device runs again.
        sh("umount -l /mnt/disk")
        device(PLAIN)
        status, out = sh("e2fsck -fy /dev/mapper/repo")
        finding("fsck-after-the-pull", f"{status} " + out.replace("\n", " | ")[-300:])
        assert status in (0, 1), out
        machine.succeed("mount /dev/mapper/repo /mnt/disk")
        finding("marker-after-the-pull", sh(f"ls -li {REPO}/sysdeck-marker; wc -c {REPO}/sysdeck-marker")[1].replace("\n", " | "))
        listed = snapshots()
        finding("snapshots-after-the-pull", len(listed))
        status, out = sh(f"{RESTIC} check --read-data")
        finding("check-after-the-pull", f"{status} " + out.replace("\n", " | ")[-400:])
        assert status == 0 and "no errors were found" in out, out
        # The next round puts the rest right: clean, and nothing temporary is left.
        status, said = round_()
        finding("round-after-the-pull", said.replace("\n", " | "))
        assert status == 0 and "check: errors=0" in said, (status, said)
        assert machine.succeed(f"find {REPO}/data -name '*-tmp-' | wc -l").strip() == "0"
        assert len(snapshots()) == 3, len(snapshots())
        status, out = sh(f"{RESTIC} check --read-data")
        assert status == 0 and "no errors were found" in out, out
    attempt("3. the destination pulled in the middle of a prune: no snapshot is lost, the next round is clean", the_cable_pulled_in_a_prune)

    assert not failures, f"failed: {failures}"
  '';
}
