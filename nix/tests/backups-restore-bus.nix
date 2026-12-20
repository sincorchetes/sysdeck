{ pkgs ? import <nixpkgs> { } }:

# The restore asked on the bus, for real (docs/design/backups.md, "Restore, the service"): the service of the
# system bus, `org.sysdeck.Backups1.Restore`, with the real polkit and no agent to ask a password, in front of the
# class that gives a restore. What is looked at:
#
#   - alice, who has a rule for `org.sysdeck.backups.read` and `org.sysdeck.backups.restore`, lists the snapshots,
#     lists a folder of one and restores it: the folder is hers, whose group the bus said, and shut;
#   - bob, with no rule, is refused by each of the three methods and nothing is made for him;
#   - root is not a person: refused before polkit is asked, with the name of the error, not "access denied";
#   - a restore that was not confirmed (another id) and a request that cannot be one come back as errors with
#     their own names, `Changed` and `Refused`;
#   - a second restore of the same person while one is going is `Busy`, and says so at once;
#   - the journal of the service says who asked and what it came to, and never a path.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps.
#   nix-build nix/tests/backups-restore-bus.nix
let
  # The tool of the custody wants a terminal: `expect` gives it one, reads the recovery key off the
  # screen as a person reads the paper, and types back the two groups that it is asked for.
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
  name = "sysdeck-backups-restore-bus";

  nodes.machine = { pkgs, config, ... }: {
    imports = [ ../module.nix ];
    virtualisation.emptyDiskImages = [ 1024 ];
    virtualisation.memorySize = 3072;
    virtualisation.diskSize = 3072;
    boot.kernelModules = [ "dm_mod" "dm_snapshot" "xfs" "ext4" ];
    services.lvm.enable = true;
    services.sysdeckd.backups = {
      enable = true;
      volumes = { "vg0/data" = "/data"; };
      repository = "/var/lib/sysdeck-backup-repository";
    };
    users.users.alice.isNormalUser = true;
    users.users.bob.isNormalUser = true;
    # alice may read and restore, bob may do nothing: no agent is there to ask a password.
    security.polkit.extraConfig = ''
      polkit.addRule(function(action, subject) {
        if ((action.id == "org.sysdeck.backups.read" || action.id == "org.sysdeck.backups.restore")
            && subject.user == "alice") {
          return polkit.Result.YES;
        }
      });
    '';
    environment.systemPackages = [ config.programs.sysdeck.package ] ++ (with pkgs; [
      lvm2 xfsprogs util-linux socat restic expect procps
    ]);
  };

  testScript = ''
    import json, shlex

    failures = []
    REPO = "/var/lib/sysdeck-backup-repository"
    ROOT = "/var/lib/sysdeck-backup-restore"
    KEY = "/tmp/k"
    RESTIC = f"runuser -u sysdeck-backup-capture -- restic --no-cache -r {REPO} --password-file {KEY}"
    state = {}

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
        """A call to the restore of the service as `user`: the exit status and what busctl said."""
        words = " ".join(shlex.quote(a) for a in args)
        return sh(f"runuser -u {user} -- busctl --system call org.sysdeck.Backups1 /org/sysdeck/Backups1 "
                  f"org.sysdeck.Backups1.Restore {method} {signature} {words}")

    def restore(user, snapshot=None, ident=None, path="/"):
        return bus(user, "Restore", "sssb", snapshot or state["snapshot"], path, ident or state["tree"], "false")

    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.succeed("pvcreate -ff -y /dev/vdb && vgcreate vg0 /dev/vdb && lvcreate -L 320M -n data vg0 && mkfs.xfs -q /dev/vg0/data")
    machine.succeed("mkdir -p /mnt/data && mount /dev/vg0/data /mnt/data")
    machine.succeed("cd /mnt/data && mkdir -p top && echo hello > top/a && chmod 4755 top/a && "
                    "dd if=/dev/urandom of=big bs=1M count=100 2>/dev/null && sync")

    # --- 0. the key is in custody and a real copy is made -----------------------------------------------------
    def a_copy():
        uid = machine.succeed("id -u sysdeck-backup-capture").strip()
        gid = machine.succeed("id -g sysdeck-backup-capture").strip()
        status, out = sh(f"expect -f ${setupExp} {uid}:{gid}")
        assert status == 0 and "recovery key: confirmed" in out, out
        machine.succeed(f"systemd-creds decrypt --name=repokey /etc/sysdeck/backup-repository-key.cred {KEY} && chmod 0400 {KEY} && chown sysdeck-backup-capture {KEY}")
        machine.wait_for_unit("sysdeck-backup-run-restore.socket")
        _, out = sh("printf 'cycle vg=vg0 lv=data\\n' | runuser -u sysdeck-backup -- "
                    "socat -t 900 - UNIX-CONNECT:/run/sysdeck-backup-cycle.sock")
        last = out.splitlines()[-1]
        assert last.startswith("END state=done copied=1 snapshot="), out
        state["snapshot"] = last.split("snapshot=")[1]
        listed = json.loads(machine.succeed(f"{RESTIC} snapshots --json 2>/dev/null"))
        state["tree"] = [s["tree"] for s in listed if s["id"] == state["snapshot"]][0]
    attempt("0. the key is in custody and a real copy of the volume is made", a_copy)

    # --- 1. alice reads the lists and restores ------------------------------------------------------------------
    def alice():
        status, out = bus("alice", "ListSnapshots", "b", "false")
        finding("alice ListSnapshots", out[:300])
        assert status == 0 and state["snapshot"] in out, out
        status, out = bus("alice", "ListTree", "ssb", state["snapshot"], "/", "false")
        finding("alice ListTree", out[:300])
        assert status == 0 and "data" in out, out
        status, out = restore("alice")
        finding("alice Restore", out[:400])
        assert status == 0 and "files" in out and "bytes" in out, out
        uid = machine.succeed("id -u alice").strip()
        folder = sh(f"ls -d {ROOT}/{uid}/*")[1]
        assert f"\"{folder}\"" in out, f"the reply says where the folder is: {out} / {folder}"
        _, stat = sh(f"stat -c '%U:%G %a' {folder}")
        finding("what alice was given", stat)
        assert stat == "alice:users 700", f"the person and the group that the bus said: {stat}"
        assert sh(f"find {ROOT}/{uid}/* -not -user alice")[1] == "", "everything inside is hers"
        assert sh(f"find {ROOT}/{uid}/* -perm /7002 -not -type l")[1] == "", "no special bit"
        assert sh(f"runuser -u bob -- ls {ROOT}/{uid}")[0] != 0
    attempt("1. alice lists the snapshots and a folder, restores it, and the folder is hers", alice)

    # --- 2. bob has no rule -------------------------------------------------------------------------------------
    def bob():
        uid = machine.succeed("id -u bob").strip()
        for method, signature, args in [("ListSnapshots", "b", ["false"]),
                                        ("ListTree", "ssb", [state["snapshot"], "/", "false"]),
                                        ("Restore", "sssb", [state["snapshot"], "/", state["tree"], "false"])]:
            status, out = bus("bob", method, signature, *args)
            finding(f"bob {method}", out[:200])
            assert status != 0 and ("ccess denied" in out or "uthoriz" in out or "uthentication is required" in out), out
        assert sh(f"test -e {ROOT}/{uid}")[0] != 0, "nothing was made for bob"
    attempt("2. bob, with no rule, is refused by each method and nothing is made", bob)

    # --- 3. root is not a person, and what is not a request --------------------------------------------------------
    def shapes():
        status, out = restore("root")
        finding("root Restore", out[:200])
        assert status != 0 and "a restore is for a person" in out, out
        status, out = restore("alice", ident="0" * 64)
        finding("an id that was not confirmed", out[:200])
        assert status != 0 and "not what was confirmed" in out, out
        status, out = restore("alice", path="relative")
        finding("a path that cannot be one", out[:200])
        assert status != 0 and "that is not a request that fits" in out, out
        status, out = restore("alice", snapshot="short")
        assert status != 0 and "64 lowercase hex" in out, out
    attempt("3. root is refused as not a person, an id that was not confirmed is Changed, a bad request is Refused", shapes)

    # --- 4. one restore at a time for a person -----------------------------------------------------------------------
    def busy():
        machine.succeed("rm -rf " + ROOT + "/$(id -u alice)")
        machine.succeed(f"(runuser -u alice -- busctl --system call org.sysdeck.Backups1 /org/sysdeck/Backups1 "
                        f"org.sysdeck.Backups1.Restore Restore sssb {state['snapshot']} / {state['tree']} false "
                        "> /tmp/first 2>&1 &)")
        machine.wait_until_succeeds("pgrep -f '/sysdeck-backup-restorer$'", timeout=120)
        status, out = restore("alice")
        finding("a second restore of alice", out[:200])
        assert status != 0 and "no place for one more" in out, out
        machine.wait_until_succeeds("grep -q 'files' /tmp/first", timeout=300)
        status, out = restore("alice")
        assert status == 0, "the place was given back: " + out
    attempt("4. a second restore of the same person while one goes is Busy, and the place comes back", busy)

    # --- 5. what the journal says -----------------------------------------------------------------------------------------
    def journal():
        _, noted = sh("journalctl -b -o cat --no-pager -u sysdeck-backupd.service")
        finding("journal-of-the-service", noted.replace("\n", " | ")[:900])
        assert "backups restore" in noted and "refused" in noted, noted
        assert "/mnt/data" not in noted and "/top" not in noted, "no path in the journal"
    attempt("5. the journal says what each request came to, and never a path", journal)

    assert not failures, f"failed: {failures}"
  '';
}
