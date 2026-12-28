{ pkgs ? import <nixpkgs> { } }:

# The two classes of ZFS of the system backups, running for real (docs/design/backups.md, "ZFS, B3b" and
# "ZFS, B4"): the units as the module installs them, `CAP_SYS_ADMIN` and `/dev/zfs`, a kernel with ZFS and
# real pools. What the model and the fakes could not say is what is looked at here:
#
#   - what `mount -t zfs` does from a unit with no namespace (and that `mount.zfs` is found), read-only
#     and with the options that the class chooses, seen from the host;
#   - the real output of `zfs holds -p`, of `zfs snapshot -o` (the marker) and of `zfs get`;
#   - a whole run through the bus on a dataset, and nothing left of it;
#   - what is refused for real: a volume (zvol), `canmount=off`, an encrypted dataset with its key not
#     loaded, a pool with no room, a dataset that is listed and does not exist;
#   - a snapshot with the same name and another guid, a foreign hold, a lookalike, a place that is not under
#     the folder of the mounts;
#   - a run killed (SIGKILL) and stopped (SIGTERM) with its snapshot, its hold and its mount, swept without
#     touching what is somebody else's;
#   - the capabilities and the devices of the two units while they work.
# The middle of a run is made to last by drop-ins that only this test has.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps.
#   nix-build nix/tests/backups-zfs.nix
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-zfs";

  nodes.machine = { pkgs, ... }: {
    imports = [ ../module.nix ];
    virtualisation.emptyDiskImages = [ 1024 160 ];
    virtualisation.memorySize = 2048;
    boot.supportedFilesystems = [ "zfs" ];
    boot.zfs.forceImportRoot = false;
    networking.hostId = "8425e349";
    services.lvm.enable = true;
    services.sysdeckd.backups = {
      enable = true;
      zfs = {
        enable = true;
        datasets = {
          "tank/data" = "/data";
          "tank/off" = "/off";
          "tank/enc" = "/enc";
          "tank/vol" = "/vol";
          "tank/gone" = "/gone";
          "tiny/data" = "/tiny";
        };
      };
    };
    environment.systemPackages = with pkgs; [ util-linux socat ];
    # Only this test: a `zfs` that never answers and does not end when it is told to, for the
    # experiment of a command past its deadline. The unit is pointed at it by a drop-in that the
    # test writes and takes away.
    environment.etc."stand-in/bin/zfs".source = pkgs.writeShellScript "zfs-that-sleeps" ''
      trap "" TERM
      ${pkgs.coreutils}/bin/sleep 600 &
      wait
      ${pkgs.coreutils}/bin/sleep 600
    '';

    users.users.alice.isNormalUser = true;
    users.users.bob.isNormalUser = true;
    security.polkit.extraConfig = ''
      polkit.addRule(function(action, subject) {
        if (action.id == "org.sysdeck.backups.run" && subject.user == "alice") {
          return polkit.Result.YES;
        }
      });
    '';

    # Only this test. The class that mounts waits, when asked to unmount while a mount of ours is there
    # and /run/stall-unmount exists, so that a run can be stopped with its snapshot, its hold and its
    # mount. The class that makes snapshots waits while /run/stall-snapshot exists, so that its
    # capabilities can be read. Both run under the sandbox of the unit.
    systemd.services."sysdeck-backup-run-zfs-mount@".serviceConfig.ExecStartPre =
      pkgs.writeShellScript "stall-unmount" ''
        if [ -e /run/stall-unmount ] && ${pkgs.gnugrep}/bin/grep -q /run/sysdeck-backup-mnt /proc/self/mountinfo; then
          ${pkgs.coreutils}/bin/sleep 25
        fi
        exit 0
      '';
    systemd.services."sysdeck-backup-run-zfs-snapshot@".serviceConfig.ExecStartPre =
      pkgs.writeShellScript "stall-snapshot" ''
        if [ -e /run/stall-snapshot ]; then ${pkgs.coreutils}/bin/sleep 12; fi
        exit 0
      '';
  };

  testScript = ''
    import shlex
    import time

    failures = []
    NAME = "sysdeck-bak-20270115T080000Z-00000000000000ab"
    OTHER = "sysdeck-bak-20270115T080000Z-00000000000000cd"
    MNT = "/run/sysdeck-backup-mnt"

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
            # What this failure left must not decide the next experiment.
            sh("rm -f /run/stall-snapshot /run/stall-unmount; systemctl stop 'sysdeck-backup-cycle@*' 'sysdeck-backup-run-zfs-*@*' || true")

    def bus(user, method, signature="", *args):
        words = " ".join(shlex.quote(a) for a in args)
        return sh(f"runuser -u {user} -- busctl --system call org.sysdeck.Backups1 /org/sysdeck/Backups1 "
                  f"org.sysdeck.Backups1 {method} {signature} {words}")

    def ask(sock, line, user="sysdeck-backup"):
        """One line to a class, as `user`: what it answered."""
        return sh(f"printf '{line}\\n' | runuser -u {user} -- socat -t 20 - UNIX-CONNECT:/run/sysdeck-backup-zfs-{sock}.sock")[1]

    def ended():
        _, n = sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service' | grep -c ' ended '")
        return int(n.split()[-1]) if n.split() else 0

    def cycle_log():
        return sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service'")[1]

    def run_on(source, user="alice"):
        """A run through the bus, waited for to its end: the line it ended with."""
        before = ended()
        status, out = bus(user, "RunSourceNow", "sb", source, "false")
        assert status == 0 and out.startswith('s "started '), out
        machine.wait_until_succeeds(
            f"test $(journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service' | grep -c ' ended ') -gt {before}", timeout=120)
        return [l for l in cycle_log().splitlines() if " ended " in l][-1]

    def snapshots(dataset):
        """What of ours a dataset has: the snapshots that carry our marker."""
        _, out = sh(f"zfs list -H -t snapshot -d 1 -o name,org.sysdeck:backup {dataset} | grep -v '\\s-$'")
        return [l.split()[0] for l in out.splitlines() if l.strip()]

    def ours_everywhere():
        return [s for d in ["tank/data", "tank/off", "tank/enc", "tank/vol", "tiny/data"] for s in snapshots(d)]

    def our_mounts():
        return sh(f"grep {MNT}/ /proc/self/mountinfo")[1].splitlines()

    def nothing_left():
        snaps, mounts = ours_everywhere(), our_mounts()
        _, states = sh("ls -A /run/sysdeck-backup")
        _, folders = sh(f"ls -A {MNT}")
        assert not snaps and not mounts and not states and not folders, f"left: {snaps} {mounts} {states!r} {folders!r}"

    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.succeed("modprobe zfs && test -c /dev/zfs")
    machine.succeed("zpool create -f tank /dev/vdb && zpool create -f tiny /dev/vdc")
    machine.succeed("zfs create tank/data && zfs create -o canmount=off tank/off && zfs create -V 16M tank/vol")
    machine.succeed("echo -n 'a long passphrase' | zfs create -o encryption=on -o keyformat=passphrase tank/enc")
    machine.succeed("zfs unmount tank/enc && zfs unload-key tank/enc")
    machine.succeed("zfs create tiny/data")
    machine.succeed("echo hello > /tank/data/hello && dd if=/dev/urandom of=/tank/data/big bs=1M count=3 2>/dev/null && sync")
    finding("versions", sh("zfs version | tr '\\n' ' '; uname -r; systemctl --version | head -1")[1])
    guid = lambda dataset: sh(f"zfs get -H -p -o value guid {dataset}")[1]

    # --- 1. the units as they are ----------------------------------------------------------------
    def the_units_are_there():
        for socket in ["sysdeck-backup-run-zfs-snapshot", "sysdeck-backup-run-zfs-mount"]:
            machine.wait_for_unit(f"{socket}.socket")
        _, stat = sh("stat -c '%n %U:%G %a' /run/sysdeck-backup-zfs-snapshot.sock /run/sysdeck-backup-zfs-mount.sock")
        finding("sockets", stat.replace("\n", " | "))
        for line in stat.splitlines():
            name, owner, mode = line.split()
            assert (owner, mode) == ("root:sysdeck-backup-class", "660"), line
        _, listed = sh("cat /etc/sysdeck/backup-volumes")
        finding("list", listed.replace("\n", " | "))
        assert "zfs:tank/data /data" in listed and "zfs:tiny/data /tiny" in listed, listed
        # The folder of the tools: `zfs`, `mount` and `umount`, and the helper that `mount -t zfs` hands over to.
        _, tools = sh("systemctl cat sysdeck-backup-run-zfs-mount@.service | grep ExecStart=")
        bin_dir = tools.split("--bin-dir ")[1].split()[0]
        _, found = sh(f"ls -l {bin_dir}")
        finding("tools", found.replace("\n", " | "))
        for tool in ["zfs", "mount", "umount", "mount.zfs"]:
            assert sh(f"test -x {bin_dir}/{tool}")[0] == 0, f"{tool} is not in {bin_dir}"
        _, devices = sh("systemctl show -p DevicePolicy -p DeviceAllow sysdeck-backup-run-zfs-snapshot@x.service sysdeck-backup-run-zfs-mount@x.service")
        finding("devices", devices.replace("\n", " | "))
        assert devices.count("/dev/zfs rw") == 2 and "block-" not in devices, devices
    attempt("1. the sockets, the list and the tools are as the module says", the_units_are_there)

    # --- 2. the class that makes snapshots, asked directly --------------------------------------------
    def snapshot_class():
        g = guid("tank/data")
        out = ask("snapshot", "zinspect dataset=tank/data")
        finding("inspect-plain", out)
        assert out.startswith("OK filesystem=1 ") and f"guid={g} " in out and "canmount=on encrypted=0" in out, out
        for dataset, want in [("tank/vol", "OK filesystem=0 "), ("tank/off", "canmount=off"), ("tank/enc", "encrypted=1 key=0"), ("tiny/data", "OK filesystem=1 ")]:
            out = ask("snapshot", f"zinspect dataset={dataset}")
            finding(f"zfs-get {dataset}", sh(f"zfs get -H -p -o property,value type,guid,available,canmount,encryption,keystatus {dataset}")[1].replace("\n", " | ").replace("\t", "="))
            finding(f"inspect {dataset}", out)
            assert want in out, out
        assert ask("snapshot", "zinspect dataset=tank/other") == "ERR failed", "a dataset that is not on the list"
        assert ask("snapshot", "zinspect dataset=tank/gone") == "ERR failed", "a dataset that is listed and does not exist"
        created = ask("snapshot", f"zcreate dataset=tank/data name={NAME}")
        finding("create", created)
        assert created.startswith(f"OK dataset=tank/data name={NAME} guid="), created
        snap_guid = created.split("guid=")[1]
        _, marker = sh(f"zfs get -H -o value org.sysdeck:backup tank/data@{NAME}")
        finding("marker", marker)
        assert marker == "00000000000000ab", marker
        assert ask("snapshot", f"zcreate dataset=tank/other name={NAME}") == "ERR failed", "not on the list"
        assert ask("snapshot", f"zcreate dataset=tank/data name={NAME}") == "ERR failed", "the same name twice"
        out = ask("snapshot", f"zhold dataset=tank/data name={NAME} guid={snap_guid}")
        assert out == "OK" or out.startswith("OK"), out
        _, holds = sh(f"zfs holds -H -p tank/data@{NAME}")
        finding("holds-p", holds.replace("\t", " | "))
        assert "sysdeck-backup" in holds, holds
        out = ask("snapshot", "zours dataset=tank/data")
        finding("ours", out.replace("\n", " | "))
        assert out == f"OK count=1\nSNAP dataset=tank/data name={NAME} guid={snap_guid}", out
        # A snapshot with our name and another guid is not the one that was seen.
        assert ask("snapshot", f"zdestroy dataset=tank/data name={NAME} guid=1") == "ERR failed"
        assert sh(f"zfs list -H -t snapshot tank/data@{NAME}")[0] == 0, "the snapshot was touched"
        # Held by us: busy. Held by somebody else only: it is the hold of the other that stops it.
        assert ask("snapshot", f"zdestroy dataset=tank/data name={NAME} guid={snap_guid}") == "ERR busy"
        out = ask("snapshot", f"zrelease dataset=tank/data name={NAME} guid={snap_guid}")
        assert out.startswith("OK"), out
        assert ask("snapshot", f"zrelease dataset=tank/data name={NAME} guid={snap_guid}") == "ERR gone"
        machine.succeed(f"zfs hold somebody tank/data@{NAME}")
        out = ask("snapshot", f"zdestroy dataset=tank/data name={NAME} guid={snap_guid}")
        finding("destroy-with-a-foreign-hold", out)
        assert out in ("ERR failed", "ERR busy"), out
        assert sh(f"zfs list -H -t snapshot tank/data@{NAME}")[0] == 0, "the snapshot of a foreign hold was destroyed"
        machine.succeed(f"zfs release somebody tank/data@{NAME}")
        out = ask("snapshot", f"zdestroy dataset=tank/data name={NAME} guid={snap_guid}")
        assert out.startswith("OK"), out
        assert ask("snapshot", f"zdestroy dataset=tank/data name={NAME} guid={snap_guid}") == "ERR gone"
        # A lookalike: our name and no marker is not ours, and the class says it is not there.
        machine.succeed(f"zfs snapshot tank/data@{OTHER}")
        assert ask("snapshot", "zours dataset=tank/data") == "OK count=0"
        lookalike = sh(f"zfs get -H -p -o value guid tank/data@{OTHER}")[1]
        assert ask("snapshot", f"zdestroy dataset=tank/data name={OTHER} guid={lookalike}") == "ERR gone"
        assert sh(f"zfs list -H -t snapshot tank/data@{OTHER}")[0] == 0, "a snapshot that is not ours was destroyed"
        machine.succeed(f"zfs destroy tank/data@{OTHER}")
        # Each class serves its own verbs only, and only the group of the backups may connect.
        assert ask("snapshot", f"zunmount at={MNT}/x") == "ERR failed"
        assert ask("mount", "zours dataset=tank/data") == "ERR failed"
        for user in ["alice", "bob"]:
            out = ask("snapshot", "zours dataset=tank/data", user=user)
            assert "ermission denied" in out, out
        assert not ours_everywhere()
    attempt("2. the class that makes snapshots: the marker, the hold, the guid, the lookalike", snapshot_class)

    # --- 3. the class that mounts, asked directly ----------------------------------------------------
    def mount_class():
        created = ask("snapshot", f"zcreate dataset=tank/data name={NAME}")
        snap_guid = created.split("guid=")[1]
        ref = f"dataset=tank/data name={NAME} guid={snap_guid}"
        at = f"{MNT}/00ab"
        out = ask("mount", f"zmount {ref} at={at}")
        finding("mount", out)
        assert out == "OK", out
        _, info = sh(f"grep {at} /proc/self/mountinfo")
        finding("mountinfo", info)
        assert " - zfs " in info and "ro," in info.split(" - ")[0] + ",", info
        _, options = sh(f"findmnt -n -o OPTIONS {at}")
        finding("mount-options", options)
        for want in ["ro", "nosuid", "nodev", "noexec"]:
            assert want in options.split(","), options
        assert sh(f"cat {at}/hello")[1] == "hello"
        assert sh(f"touch {at}/new")[0] != 0, "a snapshot is read-only"
        # What it will not do: mount anywhere else, mount a snapshot that is not the one that was seen,
        # unmount what is not its own.
        for bad in ["at=/mnt/x", f"at={MNT}/a/b", f"at={MNT}", "at=/", f"at={MNT}/../etc"]:
            assert ask("mount", f"zmount {ref} {bad}") == "ERR failed", bad
        assert ask("mount", f"zmount dataset=tank/data name={NAME} guid=1 at={MNT}/00cd") == "ERR failed"
        assert ask("mount", f"zmount {ref} at={at}") == "ERR busy", "the place is there already"
        assert not sh(f"ls {MNT}/00cd")[0] == 0, "a refused mount made a folder"
        for bad in ["at=/proc", "at=/", f"at={MNT}/../run", "at=/tank/data"]:
            assert ask("mount", f"zunmount {bad}") == "ERR failed", bad
        assert sh("mountpoint -q /proc")[0] == 0 and sh("mountpoint -q /tank/data")[0] == 0
        # A process that has its working directory in the mount keeps it busy.
        machine.succeed(f"nohup sh -c 'cd {at} && exec sleep 60' >/dev/null 2>&1 &")
        machine.sleep(1)
        out = ask("mount", f"zunmount at={at}")
        finding("unmount-while-busy", out)
        assert out == "ERR busy", out
        assert our_mounts(), "a mount that is busy was not left"
        machine.succeed("pkill -x sleep; sleep 1")
        out = ask("mount", f"zunmount at={at}")
        assert out == "OK", out
        assert not our_mounts() and sh(f"test -e {at}")[0] != 0, "the folder goes with the mount"
        assert ask("mount", f"zunmount at={at}") == "ERR gone"
        # An empty folder that is not a mount is taken away and is gone.
        machine.succeed(f"mkdir {MNT}/00ef")
        assert ask("mount", f"zunmount at={MNT}/00ef") == "ERR gone"
        assert sh(f"test -e {MNT}/00ef")[0] != 0
        machine.succeed(f"zfs destroy tank/data@{NAME}")
        nothing_left()
    attempt("3. the class that mounts: read-only, its options, only under its folder, busy and gone", mount_class)

    # --- 4. a whole run -----------------------------------------------------------------------------
    def whole_run():
        line = run_on("zfs:tank/data")
        finding("run-ended tank/data", line)
        assert "ended Done" in line and "left 0" in line, line
        nothing_left()
        state = sh("ls -A /var/lib/sysdeck-backup || echo none")[1]
        finding("records-after-a-trial-run", state.replace("\n", " | "))
        # A volume is refused by the old method for a dataset, and the new one takes a dataset only if listed.
        status, out = bus("alice", "RunNow", "sb", "zfs:tank/data", "false")
        assert status != 0 and "vg/lv" in out, out
        status, out = bus("alice", "RunSourceNow", "sb", "zfs:tank/other", "false")
        assert status != 0 and "not on the list" in out, out
        status, out = bus("bob", "RunSourceNow", "sb", "zfs:tank/data", "false")
        assert status != 0 and ("ccess denied" in out or "uthoriz" in out or "uthentication" in out), out
        nothing_left()
    attempt("4. a whole run on a dataset through the bus, and nothing is left", whole_run)

    # --- 5. what is refused for real ----------------------------------------------------------------
    def refusals():
        for dataset, cause in [("tank/vol", "NotAFilesystem"), ("tank/off", "NotMountable"),
                               ("tank/enc", "KeyUnavailable"), ("tiny/data", "NoSpace")]:
            line = run_on(f"zfs:{dataset}")
            finding(f"run-ended {dataset}", line)
            assert "ended Aborted" in line and cause in line and "left 0" in line, line
            nothing_left()
        status, out = bus("alice", "RunSourceNow", "sb", "zfs:tank/gone", "false")
        finding("run-on-a-dataset-that-does-not-exist", out)
        assert status != 0 and "did not begin" in out, out
        nothing_left()
        finding("sweep-with-a-listed-dataset-that-is-not-there", [l for l in cycle_log().splitlines() if "sweep: zfs" in l][-1])
        _, free = sh("zfs get -H -p -o value available tiny/data")
        finding("room-of-the-small-pool", free)
    attempt("5. a volume, canmount=off, an encrypted dataset with no key, a pool with no room, a dataset that is not there", refusals)

    # --- 6. the units while they work ------------------------------------------------------------------
    def capabilities():
        sys_admin = "%016x" % (1 << 21)
        # The class that makes snapshots waits before its first call; the class that mounts waits when
        # asked to unmount a run that is on its way. Each is read while it waits.
        for flag, glob in [("snapshot", "sysdeck-backup-run-zfs-snapshot@*"), ("unmount", "sysdeck-backup-run-zfs-mount@*")]:
            machine.succeed(f"touch /run/stall-{flag}")
            status, out = bus("alice", "RunSourceNow", "sb", "zfs:tank/data", "false")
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
            # The run goes on when the wait is over and ends well.
            machine.wait_until_succeeds("test -z \"$(systemctl list-units --all --plain --no-legend 'sysdeck-backup-cycle@*' | grep -E 'activating|running')\"", timeout=120)
            assert "ended Done" in [l for l in cycle_log().splitlines() if " ended " in l][-1]
        nothing_left()
    attempt("6. each unit holds CAP_SYS_ADMIN and nothing else while it works", capabilities)

    # --- 7. a run stopped in the middle, with its snapshot, its hold and its mount -------------------
    def in_the_middle(how, label):
        machine.succeed("touch /run/stall-unmount")
        # What is somebody else's, which the sweep must not touch.
        machine.succeed("zfs snapshot tank/data@mine && zfs hold keepme tank/data@mine")
        status, out = bus("alice", "RunSourceNow", "sb", "zfs:tank/data", "false")
        assert status == 0, out
        machine.wait_until_succeeds("test -n \"$(zfs list -H -t snapshot -d 1 -o org.sysdeck:backup tank/data | grep -v '^-$')\"", timeout=60)
        machine.wait_until_succeeds(f"grep -q {MNT}/ /proc/self/mountinfo", timeout=60)
        machine.wait_until_succeeds("systemctl list-units --all --plain --no-legend --state=activating 'sysdeck-backup-run-zfs-mount@*' | grep -q .", timeout=30)
        snap = snapshots("tank/data")
        assert len(snap) == 1, snap
        _, holds = sh(f"zfs holds -H {snap[0]}")
        finding(f"in-the-middle {label}", f"{snap[0]} holds={holds.replace(chr(9), ' ')} mounts={our_mounts()}")
        assert "sysdeck-backup" in holds and our_mounts()
        unit = sh("systemctl list-units --all --plain --no-legend --state=activating,running 'sysdeck-backup-cycle@*' | awk '{print $1; exit}'")[1]
        assert unit, "the run is not there"
        machine.succeed(how.format(unit=unit) + "; rm -f /run/stall-unmount")
        machine.wait_until_succeeds("test -z \"$(zfs list -H -t snapshot -d 1 -o org.sysdeck:backup tank/data | grep -v '^-$')\"", timeout=90)
        machine.wait_until_succeeds("journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service' | grep -q 'sweep: zfs removed=1'", timeout=90)
        finding(f"swept-after {label}", [l for l in cycle_log().splitlines() if "zfs removed" in l][-1])
        assert not our_mounts(), our_mounts()
        _, remains = sh("ls -A /run/sysdeck-backup")
        _, folders = sh(f"ls -A {MNT}")
        assert remains == "" and folders == "", (remains, folders)
        # Only what was ours went: the snapshot and the hold of somebody else are as they were.
        assert sh("zfs list -H -t snapshot tank/data@mine")[0] == 0, "a snapshot of somebody else was destroyed"
        assert "keepme" in sh("zfs holds -H tank/data@mine")[1], "a hold of somebody else was released"
        machine.succeed("zfs release keepme tank/data@mine && zfs destroy tank/data@mine")
        machine.succeed("rm -f /run/stall-unmount")
        machine.wait_until_succeeds("test -z \"$(systemctl list-units --all --plain --no-legend 'sysdeck-backup-run-zfs-mount@*' | grep -E 'activating|running')\"", timeout=60)
        nothing_left()

    attempt("7a. a run killed with SIGKILL with its mount is swept, and what is not ours is not touched", lambda: in_the_middle(
        "systemctl kill -s KILL --kill-whom=main {unit}", "SIGKILL"))
    attempt("7b. a run stopped with SIGTERM with its mount is swept", lambda: in_the_middle(
        "systemctl stop {unit}", "SIGTERM"))

    # --- 8. a dataset that is made again ---------------------------------------------------------------
    def made_again():
        before = guid("tank/data")
        created = ask("snapshot", f"zcreate dataset=tank/data name={NAME}")
        old = created.split("guid=")[1]
        status, out = sh(f"( zfs release sysdeck-backup tank/data@{NAME}; zfs holds -H tank/data@{NAME}; zfs list -t all -r tank/data; zfs destroy -r tank/data && zfs create tank/data ) 2>&1 || true; zfs list -H tank/data")
        finding("recreate", out.replace("\n", " | "))
        assert status == 0, out
        after = guid("tank/data")
        finding("guids", f"before {before} after {after}")
        assert before != after
        out = ask("snapshot", "zinspect dataset=tank/data")
        assert f"guid={after} " in out, out
        # A snapshot with the same name on the new dataset has another guid: the old one does not name it.
        created = ask("snapshot", f"zcreate dataset=tank/data name={NAME}")
        new = created.split("guid=")[1]
        assert new != old
        assert ask("snapshot", f"zdestroy dataset=tank/data name={NAME} guid={old}") == "ERR failed"
        assert sh(f"zfs list -H -t snapshot tank/data@{NAME}")[0] == 0
        assert ask("mount", f"zmount dataset=tank/data name={NAME} guid={old} at={MNT}/00ab") == "ERR failed"
        assert not our_mounts()
        assert ask("snapshot", f"zdestroy dataset=tank/data name={NAME} guid={new}").startswith("OK")
        nothing_left()
    attempt("8. a dataset made again has another guid, and the old guid names nothing of the new", made_again)

    # --- a command past its deadline (L2 of docs/design/security-audit.md) ------------------------------------
    def past_its_deadline():
        # The class may not signal anybody (its filter of system calls), so it cannot end a command
        # that does not answer: it says so and ends, and systemd ends what is left of the unit,
        # with a kill ten seconds after a signal that was not heeded.
        unit = "sysdeck-backup-run-zfs-snapshot@"
        dropin = f"/run/systemd/system/{unit}.service.d"
        _, start = sh(f"systemctl cat {unit}.service | grep '^ExecStart='")
        tools = start.split("--bin-dir ")[1].split()[0]
        sh(f"mkdir -p {dropin} && printf '[Service]\\nExecStart=\\n{start.replace(tools, '/etc/stand-in/bin')}\\n' > {dropin}/stand-in.conf && systemctl daemon-reload")
        try:
            began = time.monotonic()
            _, out = sh("printf 'zinspect dataset=tank/data\\n' | runuser -u sysdeck-backup -- socat -t 90 - UNIX-CONNECT:/run/sysdeck-backup-zfs-snapshot.sock")
            took = time.monotonic() - began
            # The answer is written at the deadline of the command (30 s). The connection is only
            # closed once the command is gone, since it holds the socket too: the ten seconds
            # that systemd gives it after the signal it does not heed.
            finding("deadline-reply", f"{out!r}, and the connection closed after {took:.0f} s")
            assert out == "ERR timedout", out
            assert 35 < took < 60, took
            # The brackets keep the shell that runs this from being what is found.
            machine.wait_until_fails("pgrep -f '[z]fs-that-sleeps'", timeout=15)
            _, journal = sh(f"journalctl -b --no-pager -u '{unit}*' | grep -i 'timed out\\|killing\\|SIGKILL' | tail -4")
            finding("deadline-journal", journal.replace("\n", " | "))
            assert "illing" in journal, journal
            assert sh("systemctl list-units --no-legend 'sysdeck-backup-run-zfs-snapshot@*' | grep -c running || true")[1].strip() == "0"
        finally:
            sh(f"rm -rf {dropin} && systemctl daemon-reload")
        # The real tools are back: the class answers again.
        assert ask("snapshot", "zinspect dataset=tank/data").startswith("OK filesystem=1 ")

    attempt("9. a zfs that does not answer: the class says so, and systemd ends the command", past_its_deadline)

    # --- the end ----------------------------------------------------------------------------------------------
    nothing_left()
    assert not failures, f"failed: {failures}"
  '';
}
