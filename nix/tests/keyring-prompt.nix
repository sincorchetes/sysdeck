{ pkgs
  # Where the programs are: a folder with `sysdeck-keyringd` and `sysdeck-keyring-prompt`, shared
  # with the virtual machine. Built in the shell of the repository with
  # `cargo build --release -p sysdeck-keyringd -p sysdeck-owners -p sysdeck-keyring-prompt` and
  # `cargo build --release -p sysdeck-keyringd --example door-call` (the owner of these tests), and copied there
  # (optimized, as they are installed: the keyring reads the whole file of the window that asks while
  # the window waits 5 s for it, and a build that is not optimized is too big for that). The folder is
  # outside the store, so the test is run with its `driver` (not `nix build` of the test):
  #   nix build --impure -o /tmp/prompt-driver --expr \
  #     '(import ./nix/tests/keyring-prompt.nix { pkgs = import <nixpkgs> { }; }).driver'
  #   /tmp/prompt-driver/bin/nixos-test-driver
, binDir ? "/home/sincorchetes/Projects/sysdeck-vmbin"
}:

# The window in which the keyring asks for its password, on a real compositor that has the
# layer shell (sway, with no screen: a headless one), asked for through the real service and the
# real bus: a new keyring, a wrong password and a right one, and closing the question. `wtype`
# types on the keyboard of the compositor, as a person would. The pictures are in the outputs.
let
  bin = "/opt/sysdeck";
  probes = import ./keyring-probes.nix { inherit pkgs bin; };
  files = pkgs.runCommand "sysdeck-keyring-files" { } ''
    mkdir -p $out/lib/systemd/user $out/share/dbus-1/services
    ${probes.install}
    for f in sysdeck-keyringd.service; do
      sed 's|@BINDIR@|${bin}|g' ${../../packaging/user}/$f.in > $out/lib/systemd/user/$f
    done
    for f in org.sysdeck.Keyring1 org.sysdeck.KeyringPrompt1; do
      sed 's|@BINDIR@|${bin}|g' ${../../packaging/user}/$f.service.in > $out/share/dbus-1/services/$f.service
    done
  '';
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-keyring-prompt";

  nodes.machine = { config, pkgs, ... }: {
    users.users.alice = {
      isNormalUser = true;
      uid = 1000;
      password = "secret-of-alice";
    };
    systemd.packages = [ files ];
    systemd.user.sockets = probes.sockets;
    systemd.services.sysdeck-bin = probes.copy;
    services.dbus.packages = [ files ];
    security.polkit.enable = true;
    environment.systemPackages = [ pkgs.systemd pkgs.wtype pkgs.grim pkgs.dbus ];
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
    virtualisation.sharedDirectories.bin = { source = binDir; target = "/mnt/bin"; };
  };

  testScript = ''
    ENV = "XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-1"
    CALL = "/opt/owner/sysdeck --user --timeout=90 call org.sysdeck.Keyring1 /org/sysdeck/Keyring1 org.sysdeck.Keyring1"
    SH = "/run/current-system/sw/bin/bash"

    def alice(command):
        return machine.succeed(f'su alice -s {SH} -c "{ENV} {command}"')

    def status():
        return alice(f"{CALL} Status").strip()

    def type_text(text):
        alice(f"wtype '{text}'")

    def type_line(text):
        # In one go: a key sent by a program of its own comes with a keymap of its own.
        alice(f"wtype '{text}' -k Return")

    def picture(name):
        alice(f"grim /tmp/{name}.png")
        machine.copy_from_machine(f"/tmp/{name}.png")

    def prompt_is_up():
        return machine.execute("pgrep -u alice -x sysdeck-keyring-p")[0] == 0

    machine.wait_for_unit("multi-user.target")
    # Only the programs of sysdeck may call the keyring, told by their name and by being root's.
    machine.succeed("mkdir -p /opt/owner && chmod 755 /opt/owner && install -m755 /mnt/bin/door-call /opt/owner/sysdeck")
    machine.wait_until_succeeds("test -S /run/user/1000/wayland-1", timeout=60)
    # What a session does so that what the bus starts finds the screen.
    alice("dbus-update-activation-environment --systemd WAYLAND_DISPLAY=wayland-1")
    assert status() == "bb false false", status()

    # A new keyring: the password is asked twice, and the two have to be the same.
    machine.succeed(f'su alice -s {SH} -c "{ENV} {CALL} UnlockWithPrompt > /tmp/call.log 2>&1 &"')
    machine.wait_until_succeeds("pgrep -u alice -f sysdeck-keyring-prompt", timeout=30)
    machine.sleep(3)
    picture("new")
    type_line("hunter2-of-alice")
    machine.sleep(2)
    picture("again")
    type_line("hunter2-of-alic")
    machine.sleep(2)
    picture("different")
    # Nothing was made: the two were not the same.
    assert status() == "bb false false", status()
    type_line("hunter2-of-alice")
    machine.sleep(1)
    type_line("hunter2-of-alice")
    machine.wait_until_succeeds(f"su alice -s {SH} -c \"{ENV} {CALL} Status\" | grep -q 'true true'", timeout=30)
    assert machine.succeed("cat /tmp/call.log").strip() == "", machine.succeed("cat /tmp/call.log")

    # A locked keyring: a wrong password says so and asks again, the right one opens it.
    alice(f"{CALL} Lock")
    assert status() == "bb true false", status()
    machine.succeed(f'su alice -s {SH} -c "{ENV} {CALL} UnlockWithPrompt > /tmp/call2.log 2>&1 &"')
    machine.sleep(4)
    picture("unlock")
    type_line("not-the-password")
    machine.sleep(3)
    picture("wrong")
    assert status() == "bb true false", status()
    type_line("hunter2-of-alice")
    machine.wait_until_succeeds(f"su alice -s {SH} -c \"{ENV} {CALL} Status\" | grep -q 'true true'", timeout=30)

    # Closing the question leaves it locked and says so to whoever asked.
    alice(f"{CALL} Lock")
    machine.succeed(f'su alice -s {SH} -c "{ENV} {CALL} UnlockWithPrompt > /tmp/call3.log 2>&1 &"')
    machine.sleep(4)
    alice("wtype x -k Escape")
    machine.wait_until_succeeds("grep -q 'closed' /tmp/call3.log", timeout=30)
    assert status() == "bb true false", status()

    # The password never went through a message of the bus: it was in a pipe.
    journal = machine.succeed("journalctl _UID=1000 --no-pager")
    assert "hunter2-of-alice" not in journal and "not-the-password" not in journal
  '';
}
