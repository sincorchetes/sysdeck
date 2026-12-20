{ pkgs ? import <nixpkgs> { } }:

# A machine that has ZFS and **no LVM** (docs/design/backups.md, "ZFS, B4"): no `services.lvm.enable`, no
# volume, one dataset. What is looked at is that nothing of LVM is needed and nothing of it makes noise:
# a run on the dataset ends well, the sweep of the unit that ends it is clean (the classes of LVM answer
# with what there is, which is nothing), and a volume that is asked for is refused.
#   nix-build nix/tests/backups-zfs-only.nix
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-zfs-only";

  nodes.machine = { pkgs, ... }: {
    imports = [ ../module.nix ];
    virtualisation.emptyDiskImages = [ 512 ];
    virtualisation.memorySize = 2048;
    boot.supportedFilesystems = [ "zfs" ];
    boot.zfs.forceImportRoot = false;
    networking.hostId = "8425e349";
    services.sysdeckd.backups = {
      enable = true;
      zfs = {
        enable = true;
        datasets."tank/data" = "/data";
      };
    };
    environment.systemPackages = with pkgs; [ util-linux socat ];
    users.users.alice.isNormalUser = true;
    security.polkit.extraConfig = ''
      polkit.addRule(function(action, subject) {
        if (action.id == "org.sysdeck.backups.run" && subject.user == "alice") {
          return polkit.Result.YES;
        }
      });
    '';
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
            print(f"FAIL {name}: {str(error)[:1500]}")
            _, log = sh("journalctl -b -o short-monotonic --no-pager -u 'sysdeck-backup*' | tail -n 60")
            print("DIAGNOSTIC " + log.replace("\n", " | "))
            failures.append(name)

    def bus(user, method, signature, *args):
        return sh(f"runuser -u {user} -- busctl --system call org.sysdeck.Backups1 /org/sysdeck/Backups1 "
                  f"org.sysdeck.Backups1 {method} {signature} " + " ".join(args))

    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.succeed("modprobe zfs && zpool create -f tank /dev/vdb && zfs create tank/data && echo hi > /tank/data/f && sync")
    finding("lvm", sh("systemctl is-enabled lvm2-monitor.service; which lvs; ls /dev/mapper 2>&1 | head -3")[1].replace("\n", " | "))

    def a_run_and_its_sweep():
        machine.wait_for_unit("sysdeck-backup-run-zfs-snapshot.socket")
        status, out = bus("alice", "RunSourceNow", "sb", "zfs:tank/data", "false")
        finding("run-now", out)
        assert status == 0 and out.startswith('s "started '), out
        machine.wait_until_succeeds("journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service' | grep -q ' ended '", timeout=120)
        _, log = sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service'")
        finding("cycle-log", log.replace("\n", " | "))
        assert "ended Done" in log and "left 0" in log, log
        machine.wait_until_succeeds("journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service' | grep -q 'sweep:'", timeout=60)
        _, log = sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-cycle@*.service'")
        sweeps = [l for l in log.splitlines() if "sweep" in l]
        finding("sweeps", " | ".join(sweeps))
        assert sweeps and all("nothing was touched" not in l and "no dataset was read" not in l for l in sweeps), sweeps
        _, state = sh("systemctl show -p Result -p ExecStopPost 'sysdeck-backup-cycle@*.service' | head -5; systemctl list-units --all --plain --no-legend --state=failed 'sysdeck-backup-cycle@*'")
        finding("units-after", state.replace("\n", " | "))
        _, failed = sh("systemctl list-units --all --plain --no-legend --state=failed 'sysdeck-backup-*'")
        assert failed == "", f"a unit failed: {failed}"
    attempt("1. a run on a dataset and the sweep that ends it are clean with no LVM in the machine", a_run_and_its_sweep)

    def the_service_sweep_and_a_volume():
        status, out = bus("alice", "Sweep", "b", "false")
        finding("sweep-by-the-service", out)
        assert status == 0, out
        status, out = bus("alice", "RunSourceNow", "sb", "vg0/data", "false")
        assert status != 0 and "not on the list" in out, out
        _, listed = sh("cat /etc/sysdeck/backup-volumes")
        assert listed == "zfs:tank/data /data", listed
    attempt("2. the sweep asked by the service is clean and a volume is not on the list", the_service_sweep_and_a_volume)

    assert not failures, f"failed: {failures}"
  '';
}
