{ pkgs }:

# The whole way in a virtual machine: log in on the screen of sysdeck, land in `sysdeck-wm`,
# lock, unlock, leave and see the login screen again. Run it with:
#   nix build --impure --expr 'import ./nix/tests/wm-session.nix { pkgs = import <nixpkgs> { }; }'
pkgs.testers.runNixOSTest {
  name = "sysdeck-wm-session";

  nodes.machine = {
    imports = [ ../module.nix ];
    programs.sysdeck.login.enable = true;
    programs.sysdeck.wm.session.enable = true;
    users.users.alice = {
      isNormalUser = true;
      password = "secret-of-alice";
    };
    virtualisation.memorySize = 2048;
    virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci" ];
  };

  testScript = ''
    greeter = "pgrep -u sysdeck-greeter -x sysdeck-greeter"
    locker = "pgrep -u alice -f bin/sysdeck-lock"
    user = "systemctl --user -M alice@ "

    machine.wait_until_succeeds(greeter)
    machine.sleep(10)
    machine.send_chars("alice\n")
    machine.sleep(3)
    machine.send_chars("secret-of-alice\n")
    machine.sleep(5)
    # The only session of this machine.
    machine.send_chars("\n")

    try:
        machine.wait_until_succeeds("pgrep -u alice -x foot")
        machine.sleep(8)
        machine.screenshot("session")
        machine.send_chars("touch /tmp/in-session\n")
        machine.wait_for_file("/tmp/in-session")
        # The services of the user know where the compositor is.
        machine.succeed(user + "show-environment | grep -q '^WAYLAND_DISPLAY=wayland-'")
        machine.succeed(user + "is-active graphical-session.target")
    finally:
        print(machine.execute("journalctl -t sysdeck-wm --no-pager | tail -n 40")[1])

    machine.send_key("meta_l-shift-x")
    machine.wait_until_succeeds(locker)
    machine.sleep(6)
    machine.send_chars("secret-of-alice\n")
    machine.wait_until_fails(locker)

    machine.send_key("meta_l-shift-e")
    machine.wait_until_succeeds(greeter)
    machine.wait_until_fails(user + "is-active graphical-session.target")
    machine.sleep(10)
    machine.screenshot("again")
  '';
}
