{ pkgs ? import <nixpkgs> { } }:

# The custody of the key, for real (docs/design/backups.md, "The tool of the custody"): the real
# `systemd-creds`, a virtual TPM2, the real units that load a sealed credential, and `restic` as the
# reader that has no code of ours.
#
#   - with a TPM2 the key is sealed to it and to register 7 of its PCRs; the unit of the round of
#     maintenance gets the key through `LoadCredentialEncrypted=`; the user of the repository cannot
#     open the credential, nor read the file;
#   - the recovery key, as it was shown, opens the repository with `restic`, and is the way back when
#     the register changes and the TPM no longer opens the credential;
#   - a setup that is not confirmed (three wrong tries) leaves no unit able to start, and running it
#     again confirms it with the same key and repository;
#   - a repository that has its key in a file is moved: the file is the last thing that goes.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps.
#   nix-build nix/tests/backups-custody.nix
let
  # The tool wants a terminal: `expect` gives it one, reads the recovery key off the screen as a person
  # reads the paper and types back what it is asked, or types it wrong. The key goes to /tmp/recovery and
  # is kept out of the log.
  custodyExp = pkgs.writeText "custody.exp" ''
    set timeout 240
    log_user 0
    set verb [lindex $argv 0]
    set owner [lindex $argv 1]
    set mode [lindex $argv 2]
    if {$verb eq "seal"} {
      spawn sysdeck-backup-custody seal --owner $owner
    } else {
      spawn sysdeck-backup-custody setup --owner $owner
    }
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
        if {$mode eq "wrong"} {
          send "00000\r"
        } else {
          send "[lindex [split $key -] [expr {$expect_out(1,string) - 1}]]\r"
        }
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
  name = "sysdeck-backups-custody";

  nodes.machine = { pkgs, config, ... }: {
    imports = [ ../module.nix ];
    virtualisation.tpm.enable = true;
    virtualisation.memorySize = 2048;
    security.tpm2.enable = true;
    services.lvm.enable = true;
    services.sysdeckd.backups = {
      enable = true;
      volumes = { "vg0/data" = "/data"; };
      repository = "/var/lib/sysdeck-backup-repository";
      retention = { last = 3; };
    };
    environment.systemPackages = [ config.programs.sysdeck.package ] ++ (with pkgs; [
      restic expect tpm2-tools
    ]);
  };

  testScript = ''
    failures = []
    REPO = "/var/lib/sysdeck-backup-repository"
    CRED = "/etc/sysdeck/backup-repository-key.cred"
    PLAIN = "/etc/sysdeck/backup-repository-key"
    RECORD = "/etc/sysdeck/backup-recovery-confirmed"
    AS = "runuser -u sysdeck-backup-capture --"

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
            _, log = sh("journalctl -b -o short-monotonic --no-pager -u 'sysdeck-backup*' | tail -n 40")
            print("DIAGNOSTIC " + log.replace("\n", " | "))
            failures.append(name)

    def tpm_usable():
        """What the tool asks: the driver and the libraries, whatever the firmware says."""
        lines = [l.strip() for l in sh("systemd-creds has-tpm2")[1].splitlines()]
        return "+driver" in lines and "+libraries" in lines

    def owner():
        uid = machine.succeed("id -u sysdeck-backup-capture").strip()
        gid = machine.succeed("id -g sysdeck-backup-capture").strip()
        return f"{uid}:{gid}"

    def custody(verb, mode="right"):
        return sh(f"expect -f ${custodyExp} {verb} {owner()} {mode}")

    def round_ok():
        """One round of the real unit, as systemd runs it, with the credential that systemd opens."""
        status, _ = sh("systemctl start sysdeck-backup-maintain.service")
        _, said = sh("journalctl -b -o cat --no-pager -u sysdeck-backup-maintain.service | tail -n 8")
        return status, said

    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("sysdeck-backup-run-capture.socket")
    finding("versions", sh("systemctl --version | head -1; systemd-creds has-tpm2; ls /dev/tpm*")[1].replace("\n", " | "))

    # --- 1. nothing is in custody: no program of the backups starts ---------------------------------------------
    def nothing_yet():
        _, said = sh("sysdeck-backup-custody status")
        finding("status-before", said.replace("\n", " | "))
        assert sh("sysdeck-backup-custody status")[0] == 1
        assert round_ok()[0] != 0, "the round starts with no pin and no recovery key"
    attempt("1. with nothing in custody the status says so and no unit starts", nothing_yet)

    # --- 2. a setup that is not confirmed: three wrong tries -------------------------------------------------------
    def not_confirmed():
        status, out = custody("setup", "wrong")
        finding("setup-with-wrong-answers", out.replace("\n", " | ")[:300])
        assert status != 0 and "not confirmed" in out, out
        assert sh(f"test -e {CRED} && test -e {REPO}/config && test -e /etc/sysdeck/backup-repository-pin")[0] == 0, \
            "the key is sealed and the repository is made: it can be run again"
        assert sh(f"test -e {RECORD}")[0] != 0, "but nothing says it was confirmed"
        assert round_ok()[0] != 0, "so no unit starts"
        _, journal = sh("journalctl -b -o cat --no-pager -u sysdeck-backup-maintain.service | tail -n 12")
        assert "Recovery" in journal, journal
    attempt("2. a setup that is not confirmed leaves everything sealed and made, and no unit starts", not_confirmed)

    # --- 3. run again: the same key and repository, now confirmed, with the TPM ------------------------------------
    def confirmed():
        before = machine.succeed("cat /etc/sysdeck/backup-repository-pin").strip()
        status, out = custody("setup")
        finding("setup", out.replace("\n", " | ")[:300])
        assert status == 0 and "recovery key: confirmed" in out, out
        assert before in out, "the same repository"
        _, said = sh("sysdeck-backup-custody status")
        finding("status-after", said.replace("\n", " | "))
        assert sh("sysdeck-backup-custody status")[0] == 0, said
        has_tpm = tpm_usable()
        finding("tpm2", "yes" if has_tpm else "no: the key of the host was used")
        assert ("sealed: tpm2 pcrs=7" in said) if has_tpm else ("sealed: host" in said), said
        status, said = round_ok()
        finding("round", said.replace("\n", " | ")[-300:])
        assert status == 0 and "check: errors=0" in said, said
        # What the user of the repository can and cannot do with the credential.
        assert sh(f"{AS} cat {CRED}")[0] != 0, "the file is root's"
        assert sh(f"{AS} systemd-creds decrypt --name=repokey {CRED} -")[0] != 0, "and it cannot be opened by that user"
        assert sh(f"test -e {PLAIN}")[0] != 0, "no key was ever a file"
    attempt("3. run again it is confirmed with the same repository, sealed to the TPM, and the round starts", confirmed)

    # --- 4. the recovery key, as it was shown, opens the repository ------------------------------------------------
    def recovery_opens():
        status, out = sh(f"restic --no-cache -r {REPO} --password-file /tmp/recovery cat config")
        assert status == 0, out
        machine.succeed(f"systemd-creds decrypt --name=repokey {CRED} /tmp/key && chmod 0400 /tmp/key")
        status, out = sh(f"restic --no-cache -r {REPO} --password-file /tmp/key check")
        assert status == 0 and "no errors were found" in out, out
        _, keys = sh(f"restic --no-cache -r {REPO} --password-file /tmp/key key list")
        finding("keys-of-the-repository", keys.replace("\n", " | "))
        # The first try of the setup that was not confirmed also added one: a key that nobody has.
        assert len([l for l in keys.splitlines() if l.strip().startswith(("*", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "a", "b", "c", "d", "e", "f"))]) >= 3, keys
    attempt("4. restic opens the repository with the key and with the recovery key as shown", recovery_opens)

    # --- 5. the register changes: the credential no longer opens, and the recovery key is the way back --------------
    def register_changes():
        if not tpm_usable():
            finding("pcr-change", "not tried: no TPM2 in this machine")
            return
        assert sh(f"systemd-creds decrypt --name=repokey {CRED} -")[0] == 0, "it opens before"
        status, out = sh("tpm2_pcrextend 7:sha256=0000000000000000000000000000000000000000000000000000000000000001")
        finding("pcr-extend", f"{status}: {out[:200]}")
        assert status == 0, out
        status, out = sh(f"systemd-creds decrypt --name=repokey {CRED} -")
        finding("credential-after-the-change", f"{status}")
        assert status != 0, "the sealed credential does not open once register 7 is not what it was"
        assert round_ok()[0] != 0, "so the unit cannot get its key"
        status, out = sh(f"restic --no-cache -r {REPO} --password-file /tmp/recovery check")
        assert status == 0 and "no errors were found" in out, "the recovery key is the way back: " + out
    attempt("5. when register 7 changes the credential no longer opens and the recovery key still does", register_changes)

    # --- 6. a repository that has its key in a file is moved: the file goes last ---------------------------------
    def moved():
        machine.succeed("rm -rf /var/lib/sysdeck-backup-repository /etc/sysdeck/backup-repository-pin " + f"{CRED} /etc/sysdeck/backup-key-sealing {RECORD}")
        machine.succeed(f"install -m 0600 /dev/stdin {PLAIN} <<< 'an old key that was a file, not a real one'")
        machine.succeed(f"restic init --quiet -r {REPO} --password-file {PLAIN} && chown -R sysdeck-backup-capture {REPO}")
        _, said = sh("sysdeck-backup-custody status")
        assert "a key in a plain file is still there" in said, said
        status, out = custody("seal")
        finding("seal", out.replace("\n", " | ")[:300])
        assert status == 0 and "recovery key: confirmed" in out, out
        assert sh(f"test -e {PLAIN}")[0] != 0, "the plain key is gone"
        assert sh("sysdeck-backup-custody status")[0] == 0
        machine.succeed(f"systemd-creds decrypt --name=repokey {CRED} /tmp/key2")
        assert machine.succeed("cat /tmp/key2").strip() == "an old key that was a file, not a real one", "the sealed key is the old one"
        status, out = sh(f"restic --no-cache -r {REPO} --password-file /tmp/recovery cat config")
        assert status == 0, out
        status, said = round_ok()
        assert status == 0, said
    attempt("6. a repository that has its key in a file is moved, and the file is the last thing that goes", moved)

    assert not failures, f"failed: {failures}"
  '';
}
