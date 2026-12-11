{ pkgs }:

# `sysdeck-wm` on the bare screen of a virtual machine: windows, typing, the pointer, another
# console and back, the lock and leaving. Run it with:
#   nix build --impure --expr 'import ./nix/tests/wm.nix { pkgs = import <nixpkgs> { }; }'
pkgs.testers.runNixOSTest {
  name = "sysdeck-wm";

  nodes.machine = { config, pkgs, ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck.wm.enable = true;
    environment.systemPackages = [ pkgs.foot ];
    users.users.alice = {
      isNormalUser = true;
      password = "secret-of-alice";
    };
    # A session of logind on the first console, as a login screen would make it.
    systemd.services.wm = {
      wantedBy = [ "multi-user.target" ];
      after = [ "systemd-user-sessions.service" "getty@tty1.service" ];
      conflicts = [ "getty@tty1.service" ];
      environment.XDG_SESSION_TYPE = "wayland";
      # A plain terminal: this test is of the compositor.
      environment.SYSDECK_WM_TERMINAL = "foot";
      path = [ config.system.path ];
      serviceConfig = {
        User = "alice";
        PAMName = "login";
        WorkingDirectory = "/home/alice";
        TTYPath = "/dev/tty1";
        TTYReset = true;
        StandardInput = "tty-fail";
        StandardOutput = "journal";
        StandardError = "journal";
        ExecStartPre = "+${pkgs.kbd}/bin/chvt 1";
        ExecStart = "${config.system.path}/bin/sysdeck-wm foot";
      };
    };
    hardware.graphics.enable = true;
    fonts.packages = [ pkgs.dejavu_fonts ];
    virtualisation.memorySize = 2048;
    # A mouse that says how far it moves, besides the tablet of the test machines.
    virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci -device virtio-mouse-pci" ];
  };

  testScript = ''
    wm = "pgrep -u alice -f bin/sysdeck-wm"
    locker = "pgrep -u alice -f bin/sysdeck-lock"

    try:
        machine.wait_until_succeeds("journalctl -t sysdeck-wm | grep -q listening", timeout=90)
        machine.wait_until_succeeds("pgrep -u alice -x foot", timeout=30)
    finally:
        # What it said, which is all there is to see if it did not start.
        print(machine.execute("journalctl -t sysdeck-wm --no-pager | tail -n 40")[1])
    machine.sleep(8)
    machine.screenshot("one")

    # Super+Return opens a second terminal, and what is typed reaches it.
    machine.send_key("meta_l-ret")
    machine.wait_until_succeeds("test $(pgrep -u alice -x foot | wc -l) -eq 2")
    machine.sleep(5)
    machine.send_chars("touch /tmp/typed\n")
    machine.wait_for_file("/tmp/typed")
    machine.screenshot("two")

    # The mouse goes to the first terminal and a click gives it the focus.
    machine.send_monitor_command("mouse_move -250 100")
    machine.sleep(1)
    machine.send_monitor_command("mouse_button 1")
    machine.send_monitor_command("mouse_button 0")
    machine.sleep(2)
    machine.screenshot("clicked")

    machine.send_key("ctrl-alt-f2")
    machine.wait_until_succeeds("test $(fgconsole) -eq 2")
    machine.sleep(3)
    machine.send_key("ctrl-alt-f1")
    machine.wait_until_succeeds("test $(fgconsole) -eq 1")
    machine.sleep(5)
    machine.screenshot("back")
    machine.send_chars("touch /tmp/typed-after\n")
    machine.wait_for_file("/tmp/typed-after")

    machine.send_key("meta_l-shift-x")
    machine.wait_until_succeeds(locker)
    machine.sleep(6)
    machine.screenshot("locked")
    machine.send_chars("secret-of-alice\n")
    machine.wait_until_fails(locker, timeout=30)

    machine.send_key("meta_l-shift-e")
    machine.wait_until_fails(wm, timeout=30)
  '';
}
