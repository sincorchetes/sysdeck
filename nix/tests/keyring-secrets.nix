{ pkgs
  # Where the programs are: a folder with `sysdeck-keyringd` and `sysdeck-keyring-prompt`, shared
  # with the virtual machine. Built in the shell of the repository with
  # `cargo build -p sysdeck-keyringd -p sysdeck-keyring-prompt` and copied there. The folder is
  # outside the store, so the test is run with its `driver` (not `nix build` of the test):
  #   nix build --impure -o /tmp/secrets-driver --expr \
  #     '(import ./nix/tests/keyring-secrets.nix { pkgs = import <nixpkgs> { }; }).driver'
  #   /tmp/secrets-driver/bin/nixos-test-driver
, binDir ? "/home/sincorchetes/Projects/sysdeck-vmbin"
}:

# The Secret Service (`org.freedesktop.secrets`) of the keyring against libsecret itself:
# `secret-tool` stores, looks up and clears a secret, on a real session bus, with the real service
# and the window that asks the user (`sysdeck-keyring-prompt` on a headless sway, `wtype` as the
# keyboard). It checks that nothing is served until the user turns it on, that a program is asked
# the first time and not again once it is told *always*, that *never* is kept, that another binary
# (a copy at another path, or one whose bytes changed) is another program, and that no secret is
# in the journal or in the file of the vault.
let
  bin = "/mnt/bin";
  files = pkgs.runCommand "sysdeck-keyring-files" { } ''
    mkdir -p $out/lib/systemd/user $out/share/dbus-1/services
    sed 's|@BINDIR@|${bin}|g' ${../../packaging/user/sysdeck-keyringd.service.in} \
      > $out/lib/systemd/user/sysdeck-keyringd.service
    for f in org.sysdeck.Keyring1 org.sysdeck.KeyringPrompt1; do
      sed 's|@BINDIR@|${bin}|g' ${../../packaging/user}/$f.service.in > $out/share/dbus-1/services/$f.service
    done
  '';
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-keyring-secrets";

  nodes.machine = { config, pkgs, ... }: {
    users.users.alice = {
      isNormalUser = true;
      uid = 1000;
      password = "secret-of-alice";
    };
    systemd.packages = [ files ];
    services.dbus.packages = [ files ];
    security.polkit.enable = true;
    environment.systemPackages = [ pkgs.systemd pkgs.wtype pkgs.grim pkgs.dbus pkgs.libsecret ];
    systemd.services.session = {
      wantedBy = [ "multi-user.target" ];
      after = [ "systemd-user-sessions.service" ];
      environment = {
        XDG_SESSION_TYPE = "wayland";
        WLR_BACKENDS = "headless";
        WLR_RENDERER = "pixman";
        WLR_LIBINPUT_NO_DEVICES = "1";
      };
      path = [ config.system.path ];
      serviceConfig = {
        User = "alice";
        PAMName = "login";
        ExecStart = "${pkgs.sway}/bin/sway --unsupported-gpu -c ${pkgs.writeText "sway.conf" ""}";
      };
    };
    virtualisation.memorySize = 2048;
    virtualisation.sharedDirectories.bin = { source = binDir; target = bin; };
  };

  testScript = ''
    ENV = "export XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-1;"
    KEYRING = "busctl --user --timeout=90 call org.sysdeck.Keyring1 /org/sysdeck/Keyring1 org.sysdeck.Keyring1"
    SH = "/run/current-system/sw/bin/bash"
    TOOL = "/run/current-system/sw/bin/secret-tool"

    def alice(command):
        return machine.succeed(f'su alice -s {SH} -c "{ENV} {command}"')

    def alice_status(command):
        return machine.execute(f'su alice -s {SH} -c "{ENV} {command} 2>&1"')

    LAST = [""]

    def background(command, log):
        LAST[0] = log
        machine.succeed(f'su alice -s {SH} -c "{ENV} {command} > {log} 2>&1 &"')

    def type_line(text):
        # A program that types brings a keymap of its own, and the first key that comes with it
        # is lost if it is sent at once: wait a moment (-s) before the text, then the text and
        # Enter in one go.
        alice(f"wtype -s 400 '{text}' -k Return")

    def answer(digit):
        type_line(digit)

    def picture(name):
        alice(f"grim /tmp/{name}.png")
        machine.copy_from_machine(f"/tmp/{name}.png")

    def wait_for_question():
        try:
            machine.wait_until_succeeds("pgrep -u alice -f sysdeck-keyring-prompt", timeout=30)
        except Exception:
            # What the program said and what the service did, for whoever reads the failure.
            print(machine.succeed(f"cat {LAST[0]}; journalctl _UID=1000 --no-pager | tail -30"))
            raise
        machine.sleep(3)

    machine.wait_for_unit("multi-user.target")
    machine.wait_until_succeeds("test -S /run/user/1000/wayland-1", timeout=60)
    alice("dbus-update-activation-environment --systemd WAYLAND_DISPLAY=wayland-1")

    # A keyring that is open, made the way the panel makes it.
    alice(f"{KEYRING} Create h 3 3< <(printf %s 'hunter2-of-alice')")

    # Off by default: nothing owns the name, and a program that asks is told so.
    names = alice("busctl --user list --no-legend")
    assert "org.freedesktop.secrets" not in names, names
    code, out = alice_status(f"printf %s x | {TOOL} store --label=Nope user nobody")
    assert code != 0, out

    # The variable alone is not enough: the sandbox of the unit puts the service in a user
    # namespace from which the programs of the user cannot be told apart, and the service says
    # so and does not serve a Secret Service that would deny everybody.
    alice("systemctl --user set-environment SYSDECK_KEYRING_SECRET_SERVICE=1")
    alice("systemctl --user restart sysdeck-keyringd.service")
    alice(f"{KEYRING} Status")
    machine.wait_until_succeeds("journalctl _UID=1000 --no-pager | grep -q 'cannot tell the programs'", timeout=30)
    assert "org.freedesktop.secrets" not in alice("busctl --user list --no-legend")
    alice("systemctl --user unset-environment SYSDECK_KEYRING_SECRET_SERVICE")

    # Turned on, as the user does it: the drop-in of `packaging/user/`.
    dropin = "/home/alice/.config/systemd/user/sysdeck-keyringd.service.d"
    machine.succeed(f"mkdir -p {dropin} && chown -R alice:users /home/alice/.config")
    machine.succeed(f"cp ${../../packaging/user/sysdeck-keyringd-secret-service.conf} {dropin}/secret-service.conf")
    alice("systemctl --user daemon-reload")
    alice("systemctl --user restart sysdeck-keyringd.service")
    alice(f"{KEYRING} Status")
    kpid = alice("systemctl --user show -p MainPID --value sysdeck-keyringd.service").strip()
    # With the drop-in the service is in the user namespace of the machine, and what is left of
    # the sandbox is still there.
    assert machine.succeed(f"cat /proc/{kpid}/uid_map").split() == ["0", "0", "4294967295"]
    assert "NoNewPrivs:\t1" in machine.succeed(f"grep NoNewPrivs /proc/{kpid}/status")
    assert "Seccomp:\t2" in machine.succeed(f"grep -w Seccomp /proc/{kpid}/status")
    machine.wait_until_succeeds(f'su alice -s {SH} -c "{ENV} busctl --user list --no-legend" | grep -q org.freedesktop.secrets', timeout=30)
    alice(f"{KEYRING} Unlock h 3 3< <(printf %s 'hunter2-of-alice')")

    # The first time, libsecret is asked about by the window; "always" (2, Enter).
    background(f"printf %s 's3cret-of-mail' | {TOOL} store --label=Mail user ana server imap", "/tmp/store.log")
    wait_for_question()
    picture("question")
    answer("2")
    machine.wait_until_succeeds("! pgrep -u alice -x secret-tool", timeout=30)
    assert machine.succeed("cat /tmp/store.log").strip() == "", machine.succeed("cat /tmp/store.log")

    # Told always: it reads and clears with no question.
    value = alice(f"{TOOL} lookup user ana server imap")
    assert value == "s3cret-of-mail", repr(value)
    alice(f"{TOOL} clear user ana server imap")
    code, out = alice_status(f"{TOOL} lookup user ana server imap")
    assert code != 0 and out.strip() == "", (code, out)

    # What is stored is a password of the vault, and the panel and the file say nothing of it.
    alice(f"printf %s 's3cret-of-bank' | {TOOL} store --label=Bank user bob")
    listing = alice(f"{KEYRING} List")
    assert "Bank" in listing and "s3cret-of-bank" not in listing, listing
    vault = "/home/alice/.local/state/sysdeck/keyring/main.vault"
    assert machine.succeed(f"grep -c s3cret-of-bank {vault} || true").strip() == "0"

    # Another binary is another program: a copy at another path is asked about, and "never" (3)
    # is kept, so the next call is denied with no window.
    machine.succeed(f"cp {TOOL} /tmp/other-tool && chmod 755 /tmp/other-tool")
    background("/tmp/other-tool lookup user bob", "/tmp/other.log")
    wait_for_question()
    picture("other-tool")
    answer("3")
    machine.wait_until_succeeds("! pgrep -u alice -x other-tool", timeout=30)
    code, out = alice_status("timeout 8 /tmp/other-tool lookup user bob")
    assert code == 1, f"never is kept, nobody is asked again: {code} {out}"

    # A binary whose bytes changed under the same name is a new program that asks again.
    machine.succeed("printf x >> /tmp/other-tool")
    background("/tmp/other-tool lookup user bob", "/tmp/changed.log")
    wait_for_question()
    answer("1")
    machine.wait_until_succeeds("! pgrep -u alice -x other-tool", timeout=30)
    assert machine.succeed("cat /tmp/changed.log").strip() == "s3cret-of-bank"

    # Closing the question (Escape) denies that call and keeps nothing.
    machine.succeed("printf y >> /tmp/other-tool")
    background("/tmp/other-tool lookup user bob", "/tmp/closed.log")
    wait_for_question()
    alice("wtype x -k Escape")
    machine.wait_until_succeeds("! pgrep -u alice -x other-tool", timeout=30)
    assert "s3cret-of-bank" not in machine.succeed("cat /tmp/closed.log")

    # The keyring locks: the next read opens it by asking for the password, and then goes on.
    alice(f"{KEYRING} Lock")
    background(f"{TOOL} lookup user bob", "/tmp/locked.log")
    wait_for_question()
    picture("password")
    type_line('hunter2-of-alice')
    machine.wait_until_succeeds("grep -q s3cret-of-bank /tmp/locked.log", timeout=30)

    # No secret in the journal, and the journal says what was done.
    journal = machine.succeed("journalctl _UID=1000 --no-pager")
    for secret in ("hunter2-of-alice", "s3cret-of-mail", "s3cret-of-bank"):
        assert secret not in journal, f"{secret} is in the journal"
    assert "the Secret Service is served" in journal, journal
    assert "is told always" in journal and "is told never" in journal
  '';
}
