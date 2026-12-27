{ pkgs }:

# The keyboard reaches the menu of the bar: log in on the screen of sysdeck, open the menu of an
# indicator with the mouse, and see that what is typed goes to the menu and not to the terminal, and
# that Escape closes it and gives the keyboard back. Nothing else tests the keys of a client of ours
# on `sysdeck-wm` but the window of the password (`wm-session.nix`). Run it with:
#   nix build --impure --expr 'import ./nix/tests/wm-bar-keys.nix { pkgs = import <nixpkgs> { }; }'
pkgs.testers.runNixOSTest {
  name = "sysdeck-wm-bar-keys";

  nodes.machine = { pkgs, ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck.login.enable = true;
    programs.sysdeck.wm.session.enable = true;
    users.users.alice = {
      isNormalUser = true;
      password = "secret-of-alice";
    };
    # A sound server, so that the bar has an indicator of sound with a menu.
    services.pipewire = {
      enable = true;
      pulse.enable = true;
    };
    virtualisation.memorySize = 2048;
    # A mouse that says how far it moves, to click on the bar.
    virtualisation.qemu.options = [
      "-vga none -device virtio-gpu-pci -device virtio-mouse-pci"
      "-audiodev none,id=snd0 -device intel-hda -device hda-duplex,audiodev=snd0"
    ];
  };

  testScript = ''
    greeter = "pgrep -u sysdeck-greeter -x sysdeck-greeter"
    machine.wait_until_succeeds(greeter)
    machine.sleep(10)
    machine.send_chars("alice\n")
    machine.sleep(3)
    machine.send_chars("secret-of-alice\n")
    machine.sleep(5)
    # The only session of this machine.
    machine.send_chars("\n")

    try:
        machine.wait_until_succeeds("pgrep -u alice -f 'sysdeck-window --terminal'", timeout=60)
        machine.sleep(8)
        machine.succeed("pgrep -u alice -f bin/sysdeck-bar")
        machine.screenshot("bar")
        # The keyboard is in the terminal.
        machine.send_chars("touch /tmp/before-menu\n")
        machine.wait_for_file("/tmp/before-menu", timeout=20)

        # The menu of the indicator of sound, opened with the left button where the bar draws it. The mouse
        # accelerates, so a place is not reached by counting from anywhere: from the corner at the top
        # right, which is exact, 98 units to the left is the icon (measured).
        machine.send_monitor_command("mouse_move 3000 -3000")
        machine.sleep(1)
        machine.send_monitor_command("mouse_move 0 6")
        machine.send_monitor_command("mouse_move -98 0")
        machine.sleep(1)
        machine.send_monitor_command("mouse_button 1")
        machine.send_monitor_command("mouse_button 0")
        machine.sleep(3)
        machine.screenshot("menu-open")

        # An open menu has the keyboard to itself: what is typed does not reach the terminal.
        machine.send_chars("touch /tmp/typed-in-menu\n")
        machine.sleep(2)
        machine.fail("test -e /tmp/typed-in-menu")

        # The arrows move over the entries; Escape closes the menu and the keyboard is back where it was.
        machine.send_key("down")
        machine.send_key("down")
        machine.sleep(1)
        machine.screenshot("menu-after-down")
        machine.send_key("esc")
        machine.sleep(2)
        machine.screenshot("menu-closed")
        machine.send_chars("touch /tmp/after-menu\n")
        machine.wait_for_file("/tmp/after-menu", timeout=20)
    finally:
        print(machine.execute("journalctl -t sysdeck-wm --no-pager | tail -n 40")[1])
  '';
}
