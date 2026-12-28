{ pkgs ? import <nixpkgs> { } }:

# The restore, for real (docs/design/backups.md, "Restore, the class"): a real copy of a tree that has a
# little of everything that a restore must not bring back, and then the class that gives a restore to a
# person, started by its socket, with the one capability that it holds, `CAP_CHOWN`, giving a tree to a
# user that is not the one that runs it. What is looked at is the disk afterwards:
#
#   - the folder is the person's and shut, the files are theirs, there is no setuid and no write for
#     everybody, the links that leave are not there, the FIFO is not there, the contents are the volume's;
#   - another user can neither list the folder of the person nor enter the folder of the run;
#   - the process has `CAP_CHOWN` and nothing else, and no new privileges;
#   - root, a group of the system and an id that was not confirmed are refused and make nothing;
#   - a restore killed in the middle leaves its folder in `.work`, which the next restore takes, and the
#     repository still checks.
#
# The client keeps its end open until it has the reply (`socat` with `ignoreeof`): the class takes the end of the
# connection for the other end giving up, which is how a restore is cancelled.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps.
#   nix-build nix/tests/backups-restore.nix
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
  name = "sysdeck-backups-restore";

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
    # A person who is given a restore, and one who is not.
    users.users.alice.isNormalUser = true;
    users.users.bob.isNormalUser = true;
    environment.systemPackages = [ config.programs.sysdeck.package ] ++ (with pkgs; [
      lvm2 xfsprogs util-linux socat restic expect procps
    ]);
  };

  testScript = ''
    import json, re

    failures = []
    REPO = "/var/lib/sysdeck-backup-repository"
    ROOT = "/var/lib/sysdeck-backup-restore"
    KEY = "/tmp/k"
    SOCKET = "/run/sysdeck-backup-restore.sock"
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

    def run_cycle(lv):
        _, out = sh(f"printf 'cycle vg=vg0 lv={lv}\\n' | runuser -u sysdeck-backup -- "
                    "socat -t 900 - UNIX-CONNECT:/run/sysdeck-backup-cycle.sock")
        return out.splitlines()

    def ask(run, uid, gid, snapshot=None, ident=None, path="/"):
        """A request to the class, as the service of the bus would send it: the reply, line by line."""
        line = (f"restore run={run:016x} snapshot={snapshot or state['snapshot']} id={ident or state['tree']} "
                f"uid={uid} gid={gid} path={path}")
        _, out = sh(f"printf '%s\\n' '{line}' | runuser -u sysdeck-backupd -- socat -t 900 -,ignoreeof UNIX-CONNECT:{SOCKET}")
        return out.splitlines()[-1] if out else out

    def ids(user):
        uid = machine.succeed(f"id -u {user}").strip()
        gid = machine.succeed(f"id -g {user}").strip()
        return int(uid), int(gid)

    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.succeed("pvcreate -ff -y /dev/vdb && vgcreate vg0 /dev/vdb && lvcreate -L 320M -n data vg0 && mkfs.xfs -q /dev/vg0/data")
    machine.succeed("mkdir -p /mnt/data && mount /dev/vg0/data /mnt/data")
    # A tree with what a restore must keep, and what it must not bring back.
    machine.succeed(
        "cd /mnt/data && mkdir -p top/sub && echo hello > top/a && chmod 4755 top/a && "
        "echo bee > top/sub/b && chmod 2750 top/sub && echo open > top/open && chmod 666 top/open && "
        "ln -s a top/ok && ln -s /etc/shadow top/abs && ln -s ../../../../../escape top/sub/up && "
        "mkfifo top/fifo && dd if=/dev/urandom of=big bs=1M count=100 2>/dev/null && sync")

    # --- 0. the key is in custody, a real copy is made, and its ids are read ----------------------------------
    def a_copy():
        uid = machine.succeed("id -u sysdeck-backup-capture").strip()
        gid = machine.succeed("id -g sysdeck-backup-capture").strip()
        status, out = sh(f"expect -f ${setupExp} {uid}:{gid}")
        assert status == 0 and "recovery key: confirmed" in out, out
        machine.succeed(f"systemd-creds decrypt --name=repokey /etc/sysdeck/backup-repository-key.cred {KEY} && chmod 0400 {KEY} && chown sysdeck-backup-capture {KEY}")
        machine.wait_for_unit("sysdeck-backup-run-restore.socket")
        lines = run_cycle("data")
        assert lines[-1].startswith("END state=done copied=1 snapshot="), lines
        state["snapshot"] = lines[-1].split("snapshot=")[1]
        listed = json.loads(machine.succeed(f"{RESTIC} snapshots --json 2>/dev/null"))
        state["tree"] = [s["tree"] for s in listed if s["id"] == state["snapshot"]][0]
        finding("ids", f"snapshot {state['snapshot'][:12]}, tree {state['tree'][:12]}")
        _, tree = sh("cd /mnt/data && find . -type f -exec sha256sum {} + | sort -k2")
        state["sums"] = tree
    attempt("0. the key is in custody and a real copy of the tree is made", a_copy)

    # --- 1. a restore for a person, with the process looked at while it gives ------------------------------
    def to_alice():
        uid, gid = ids("alice")
        machine.succeed(f"(printf 'restore run={1:016x} snapshot={state['snapshot']} id={state['tree']} uid={uid} gid={gid} path=/\\n' | "
                        f"runuser -u sysdeck-backupd -- socat -t 900 -,ignoreeof UNIX-CONNECT:{SOCKET} > /tmp/reply 2>/tmp/reply.err &)")
        caught = ""
        for _ in range(2000):
            _, pid = machine.execute("pgrep -f '/sysdeck-backup-restorer$' | head -n 1")
            if pid.strip():
                _, caught = machine.execute(f"grep -E '^(Uid|CapBnd|CapEff|CapPrm|CapAmb|NoNewPrivs|Seccomp):' /proc/{pid.strip()}/status")
                if caught:
                    break
        machine.wait_until_succeeds("grep -qE '^(OK|ERR) ' /tmp/reply", timeout=300)
        said = machine.succeed("cat /tmp/reply").strip().splitlines()
        reply, progress = said[-1], said[:-1]
        last = progress[-1] if progress else "(none: it took less than a second)"
        finding("progress", f"{len(progress)} lines, the last: {last}")
        counted = [tuple(int(n) for n in re.findall(r"=(\d+)", l)) for l in progress]
        assert all(l.startswith("PROGRESS files=") for l in progress) and counted == sorted(counted), progress
        _, said = sh("journalctl -b -o cat --no-pager -u 'sysdeck-backup-run-restore@*.service' | tail -n 8")
        finding("class log", said.replace("\n", " | "))
        finding("reply", reply)
        assert re.match(r"^OK folders=\d+ files=\d+ ", reply), f"the class said: {reply}"
        finding("process", caught.strip().replace("\n", " | ") or "(not caught)")
        if caught:
            fields = {l.split(":")[0]: l.split(":")[1].strip() for l in caught.splitlines()}
            chown = "%016x" % 1
            assert fields["CapBnd"] == chown and fields["CapAmb"] == chown, fields
            assert fields["NoNewPrivs"] == "1" and fields["Seccomp"] == "2", fields
        mine = f"{ROOT}/{uid}/{1:016x}"
        _, stat = sh(f"stat -c '%U:%G %a' {mine} {ROOT} {ROOT}/{uid}")
        finding("owners", stat.replace("\n", " | "))
        class_owns = "sysdeck-backup-capture:sysdeck-backup-capture 711"
        assert stat.splitlines() == ["alice:users 700", class_owns, class_owns], stat
        _, strangers = sh(f"find {mine} -not -user alice")
        assert strangers == "", f"everything inside is theirs: {strangers}"
        _, special = sh(f"find {mine} -perm /7002 -not -type l")
        assert special == "", f"no setuid, setgid, sticky or write for everybody: {special}"
        top = f"{mine}/restored/data/top"
        assert machine.succeed(f"stat -c %a {top}/a").strip() == "755"
        assert machine.succeed(f"stat -c %a {top}/sub").strip() == "750"
        assert machine.succeed(f"stat -c %a {top}/open").strip() == "664"
        assert machine.succeed(f"readlink {top}/ok").strip() == "a"
        for gone in ["abs", "sub/up", "fifo"]:
            assert sh(f"test -e {top}/{gone} -o -L {top}/{gone}")[0] != 0, f"{gone} must not come back"
        _, sums = sh(f"cd {mine}/restored/data && find . -type f -exec sha256sum {{}} + | sort -k2")
        assert sums == state["sums"], "what is written is what the volume held"
        assert sh(f"runuser -u alice -- cat {top}/a")[1] == "hello", "the person reads it"
        assert sh(f"runuser -u alice -- sh -c 'echo mine >> {top}/a'")[0] == 0, "and it is theirs to change"
        assert sh(f"runuser -u bob -- ls {mine}")[0] != 0, "another user does not enter the folder of the run"
        assert sh(f"runuser -u bob -- ls {ROOT}/{uid}")[0] != 0, "nor list the folder of the person"
        assert sh(f"runuser -u bob -- ls {ROOT}")[0] != 0
        assert sh(f"ls {ROOT}/.work")[1] == "", "no work is left"
        state["alice"] = (uid, gid)
    attempt("1. a restore is given to a person with CAP_CHOWN alone: theirs, shut, whole and without what must not come back", to_alice)

    # --- 2. who it is not given to ---------------------------------------------------------------------------------
    def refusals():
        uid, gid = state["alice"]
        before = sh(f"find {ROOT} | sort")[1]
        capture_uid = int(machine.succeed("id -u sysdeck-backup-capture").strip())
        for who, request in [("root", (0, gid)), ("a group of the system", (uid, 0)),
                             ("the user of the class", (capture_uid, gid)), ("nobody", (65534, 65534))]:
            reply = ask(0x20 + request[0] % 7, *request)
            finding(f"refusal {who}", reply)
            assert reply == "ERR refused", (who, reply)
        assert sh(f"find {ROOT} | sort")[1] == before, "a refused request makes nothing"
    attempt("2. root, a group of the system, the user of the class and a system account are refused and nothing is made", refusals)

    # --- 3. what was not confirmed ------------------------------------------------------------------------------------
    def not_confirmed():
        uid, gid = state["alice"]
        before = sh(f"find {ROOT} | sort")[1]
        reply = ask(0x30, uid, gid, ident="0" * 64)
        finding("an id that was not confirmed", reply)
        assert reply == "ERR changed", reply
        reply = ask(0x31, uid, gid, snapshot="f" * 64)
        assert reply == "ERR missing", reply
        assert sh(f"find {ROOT} | sort")[1] == before, "and nothing is left, not even a folder of work"
    attempt("3. an id that was not confirmed is Changed, a snapshot that is not there is Missing, and both leave nothing", not_confirmed)

    # --- 4. a restore killed in the middle: the next one takes what it left, and the repository checks ---------
    def killed():
        uid, gid = ids("bob")
        machine.succeed(f"(printf 'restore run={0x40:016x} snapshot={state['snapshot']} id={state['tree']} uid={uid} gid={gid} path=/\\n' | "
                        f"runuser -u sysdeck-backupd -- socat -t 900 -,ignoreeof UNIX-CONNECT:{SOCKET} > /tmp/killed 2>/tmp/killed.err &)")
        machine.wait_until_succeeds("systemctl list-units --plain --no-legend --state=running 'sysdeck-backup-run-restore@*' | grep -q .", timeout=120)
        unit = machine.succeed("systemctl list-units --plain --no-legend --state=running 'sysdeck-backup-run-restore@*' | awk '{print $1; exit}'").strip()
        machine.succeed(f"timeout 180 sh -c 'until find {ROOT}/.work -name \".sysdeck-restore-*\" | grep -q .; do sleep 0.01; done; systemctl kill -s KILL --kill-whom=main {unit}'")
        machine.wait_until_succeeds("test -z \"$(pgrep -f '/sysdeck-backup-restorer$')\"", timeout=60)
        left = sh(f"find {ROOT}/.work -mindepth 1 -maxdepth 1")[1]
        finding("left by the kill", left or "(nothing)")
        assert f"{0x40:016x}" in left, "a killed restore leaves its folder of work"
        assert sh(f"test -e {ROOT}/{uid}")[0] != 0, "and nothing for the person"
        alice, gid_a = state["alice"]
        reply = ask(0x41, alice, gid_a)
        assert reply.startswith("OK "), reply
        assert sh(f"ls -A {ROOT}/.work")[1] == "", "the next restore took what the other left"
        status, out = sh(f"{RESTIC} check --read-data")
        finding("restic check", out.splitlines()[-1] if out else "")
        assert status == 0 and "no errors were found" in out, out
    attempt("4. a restore killed in the middle leaves its work, which the next restore takes, and the repository checks", killed)

    assert not failures, f"failed: {failures}"
  '';
}
