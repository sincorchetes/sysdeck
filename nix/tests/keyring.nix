{ pkgs
  # Where the programs are: a folder with `sysdeck-keyringd`, shared with the virtual machine.
  # Built in the shell of the repository with `cargo build --release -p sysdeck-keyringd -p sysdeck-owners
  # -p sysdeck-keyring-login` and `cargo build --release -p sysdeck-keyringd --example door-call` (the owner
  # of these tests, installed as `/opt/owner/sysdeck`), and copied there.
  # The folder is outside the store, so the test is run with its `driver` (not `nix build` of
  # the test), outside the sandbox:
  #   nix build --impure -o /tmp/keyring-driver --expr \
  #     '(import ./nix/tests/keyring.nix { pkgs = import <nixpkgs> { }; }).driver'
  #   /tmp/keyring-driver/bin/nixos-test-driver
, binDir ? "/home/sincorchetes/Projects/sysdeck-vmbin"
}:

# Boots NixOS with a real logind, a real session bus and a session of `alice`, installs the user
# unit and the activation file of `packaging/user/` as they are, and drives `sysdeck-keyringd`
# with `busctl`: what the private bus of the unit tests could not say (the sandbox of the unit,
# the real `Lock` signal of logind, the delay inhibitor, what a message carries).
let
  bin = "/opt/sysdeck";
  probes = import ./keyring-probes.nix { inherit pkgs bin; };
  files = pkgs.runCommand "sysdeck-keyringd-files" { } ''
    mkdir -p $out/lib/systemd/user $out/share/dbus-1/services
    ${probes.install}
    sed 's|@BINDIR@|${bin}|g' ${../../packaging/user/sysdeck-keyringd.service.in} \
      > $out/lib/systemd/user/sysdeck-keyringd.service
    sed 's|@BINDIR@|${bin}|g' ${../../packaging/user/org.sysdeck.Keyring1.service.in} \
      > $out/share/dbus-1/services/org.sysdeck.Keyring1.service
  '';
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-keyring";

  nodes.machine = { config, pkgs, ... }: {
    users.users.alice = {
      isNormalUser = true;
      uid = 1000;
      password = "secret-of-alice";
    };
    # What a desktop has: logind asks polkit before it gives an inhibitor to a service of the user.
    security.polkit.enable = true;
    systemd.packages = [ files ];
    systemd.user.sockets = probes.sockets;
    systemd.services.sysdeck-bin = probes.copy;
    services.dbus.packages = [ files ];
    # Locks after one minute unused, so the test can wait for it.
    systemd.user.services.sysdeck-keyringd = {
      overrideStrategy = "asDropin";
      environment.SYSDECK_KEYRING_IDLE_MINUTES = "1";
    };
    # A session of logind for alice, as a login would make it.
    systemd.services.session = {
      wantedBy = [ "multi-user.target" ];
      after = [ "systemd-user-sessions.service" ];
      # A graphical session, the only kind logind will lock.
      environment.XDG_SESSION_TYPE = "wayland";
      serviceConfig = {
        User = "alice";
        PAMName = "login";
        ExecStart = "${pkgs.coreutils}/bin/sleep infinity";
      };
    };
    environment.systemPackages = [ pkgs.systemd ];
    virtualisation.sharedDirectories.bin = { source = binDir; target = "/mnt/bin"; };
  };

  testScript = ''
    import re

    ENV = "XDG_RUNTIME_DIR=/run/user/1000"
    CALL = (
        "/opt/owner/sysdeck --user call org.sysdeck.Keyring1 /org/sysdeck/Keyring1 org.sysdeck.Keyring1"
    )

    def alice(command):
        return machine.succeed(f'su alice -s /run/current-system/sw/bin/bash -c "{ENV} {command}"')

    def alice_status(command):
        return machine.execute(f'su alice -s /run/current-system/sw/bin/bash -c "{ENV} {command} 2>&1"')

    def status():
        return alice(f"{CALL} Status").strip()

    machine.wait_for_unit("multi-user.target")
    # Only the programs of sysdeck may call the keyring, and they are told by their name and by
    # being root's: `busctl` and the helper of the login are installed so, as the packages do.
    machine.succeed("mkdir -p /opt/owner && chmod 755 /opt/owner && install -m755 /mnt/bin/door-call /opt/owner/sysdeck && install -m755 /mnt/bin/sysdeck-keyring-login /opt/owner/sysdeck-keyring-login")
    machine.wait_until_succeeds("loginctl list-sessions | grep -q alice", timeout=60)
    machine.wait_for_unit("user@1000.service")

    # Started by the bus, the first time somebody asks.
    assert status() == "bb false false", status()
    machine.succeed("systemctl --user -M alice@ is-active sysdeck-keyringd.service")

    # The folder is the user's alone, and the process keeps its memory to itself.
    folder = "/home/alice/.local/state/sysdeck/keyring"
    assert machine.succeed(f"stat -c %a {folder}").strip() == "700"
    pid = alice("systemctl --user show -p MainPID --value sysdeck-keyringd.service").strip()
    owner = machine.succeed(f"stat -c %U /proc/{pid}/environ").strip()
    assert owner == "root", f"it is not dumpable: /proc/{pid}/environ is of {owner}"
    assert "0 0" in machine.succeed(f"awk '/Max core file size/ {{print $5, $6}}' /proc/{pid}/limits")
    # Its door is the user's alone (N-01): the folder systemd made for it, and the socket in it.
    assert machine.succeed("stat -c %a /run/user/1000/sysdeck-keyring").strip() == "700"
    assert machine.succeed("stat -c %F /run/user/1000/sysdeck-keyring/door.sock").strip() == "socket"

    # What the bus carries holds no secret: the passwords are in pipes. The monitor sees every
    # message of the session bus while the calls are made.
    machine.succeed(
        f'su alice -s /run/current-system/sw/bin/bash -c "{ENV} nohup busctl --user monitor --json=short > /tmp/monitor.log 2>&1 &"'
    )
    machine.sleep(1)
    alice(f"{CALL} Create h 3 3< <(printf %s 'hunter2-of-alice')")
    assert status() == "bb true true", status()
    alice(f"{CALL} Add ssa{{ss}}hh password bank 1 user ana 3 4 3< <(printf %s 's3cret-of-bank') 4< <(printf %s 'a note')")
    alice(f"{CALL} Add ssa{{ss}}hh totp mail 0 3 4 3< <(printf %s 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ') 4</dev/null")
    listing = alice(f"{CALL} List")
    assert "bank" in listing and "mail" in listing, listing
    assert "s3cret-of-bank" not in listing

    ids = re.findall(r'"([0-9a-f]{32})"', listing)
    assert len(ids) == 2, listing
    # The code of the one-time entry: six digits, and the seconds it lasts.
    codes = [alice_status(f"{CALL} Code s {i}") for i in ids]
    assert any(
        status_code == 0 and re.match(r'su "[0-9]{6}" [0-9]+', out.strip())
        for status_code, out in codes
    ), codes

    machine.sleep(1)
    machine.succeed("pkill -u alice busctl || true")
    monitor = machine.succeed("cat /tmp/monitor.log")
    for secret in ("hunter2-of-alice", "s3cret-of-bank", "GEZDGNBVGY3TQOJQ"):
        assert secret not in monitor, f"{secret} went through the bus"
    # The owner's calls do not go through the bus at all: it came in at the door (N-01).
    assert "Create" not in monitor and "List" not in monitor, "an owner called on the bus"

    # The file is the user's alone and is not readable text.
    assert machine.succeed(f"stat -c %a {folder}/main.vault").strip() == "600"
    assert machine.succeed(f"grep -c s3cret-of-bank {folder}/main.vault || true").strip() == "0"

    # It waits for the machine to sleep, so the key is wiped before.
    inhibitors = machine.succeed("systemd-inhibit --list --no-pager")
    assert "sysdeck-keyringd" in inhibitors and "sleep" in inhibitors, inhibitors

    # Locking the session of the user wipes the key.
    session = machine.succeed("loginctl list-sessions --no-legend | awk '/alice/ {print $1; exit}'").strip()
    machine.succeed(f"loginctl lock-session {session}")
    machine.wait_until_succeeds(f"su alice -s /run/current-system/sw/bin/bash -c \"{ENV} {CALL} Status\" | grep -q 'true false'", timeout=20)
    code, out = alice_status(f"{CALL} List")
    assert code != 0 and "keyring is locked" in out, out

    # A wrong password opens nothing, the right one does.
    code, out = alice_status(f"{CALL} Unlock h 3 3< <(printf %s 'not-the-password')")
    assert code != 0 and "opens nothing" in out, out
    alice(f"{CALL} Unlock h 3 3< <(printf %s 'hunter2-of-alice')")
    assert status() == "bb true true", status()

    # `sysdeck-keyringd lock`, the command a key of the window manager runs.
    alice("/mnt/bin/sysdeck-keyringd lock")
    assert status() == "bb true false", status()

    # Unused for a minute, it locks by itself; a nudge postpones it.
    alice(f"{CALL} Unlock h 3 3< <(printf %s 'hunter2-of-alice')")
    machine.sleep(40)
    alice(f"{CALL} Touch")
    machine.sleep(40)
    assert status() == "bb true true", "the nudge postponed it"
    machine.wait_until_succeeds(f"su alice -s /run/current-system/sw/bin/bash -c \"{ENV} {CALL} Status\" | grep -q 'true false'", timeout=90)

    # The helper that the login manager starts as the user: the password of the login on its
    # input, the keyring opened with it, and nothing of it in the journal.
    alice(f"{CALL} Lock")
    alice(f"{CALL} Unlock h 3 3< <(printf %s 'hunter2-of-alice')")
    alice(f"{CALL} SetLoginSlot h 3 3< <(printf %s 'the-login-password')")
    alice(f"{CALL} Lock")
    helper = "/opt/owner/sysdeck-keyring-login"
    alice(f"printf %s 'the-login-password' | env {ENV} {helper}")
    assert status() == "bb true true", status()
    # A login password that changed: it opens nothing and is remembered. Writing it into the slot
    # asks the user in the window of the keyring first (S-05 of the audit of 2026-12-30, tested with
    # the window by `the_box_is_told_when_the_password_of_the_login_changed`); this machine has no
    # window, so the next opening, with the previous password, opens and writes nothing, and the new
    # one still opens nothing.
    alice(f"{CALL} Lock")
    code, out = alice_status(f"printf %s 'the-new-login-password' | env {ENV} {helper}")
    assert code != 0 and "did not open" in out, out
    assert status() == "bb true false", status()
    alice(f"{CALL} Unlock h 3 3< <(printf %s 'the-login-password')")
    alice(f"{CALL} Lock")
    code, out = alice_status(f"printf %s 'the-new-login-password' | env {ENV} {helper}")
    assert code != 0 and "did not open" in out, out
    alice(f"printf %s 'the-login-password' | env {ENV} {helper}")
    assert status() == "bb true true", status()
    # Nothing on the input is refused, and so is a terminal.
    code, out = alice_status(f"env {ENV} {helper} < /dev/null")
    assert code != 0 and "no password" in out, out

    # What the journal says is what was done, never a secret.
    journal = machine.succeed("journalctl _UID=1000 --no-pager")
    for secret in ("hunter2-of-alice", "s3cret-of-bank", "the-login-password", "the-new-login-password"):
        assert secret not in journal, f"{secret} is in the journal"
    assert "unlocks" in journal and "locks" in journal
  '';
}
