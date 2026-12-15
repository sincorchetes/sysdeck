{ pkgs }:

# `sysdeck-wm` with two graphics cards (two virtual ones, each with a monitor), asked to drive
# both with `SYSDECK_WM_CARDS=all`: each monitor is a screen, they are told apart by the name of
# the card, and one that is unplugged leaves the other. Run it with:
#   nix build --impure --expr 'import ./nix/tests/wm-cards.nix { pkgs = import <nixpkgs> { }; }'
pkgs.testers.runNixOSTest {
  name = "sysdeck-wm-cards";

  nodes.machine = { config, pkgs, ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck.wm.enable = true;
    environment.systemPackages = [ pkgs.foot pkgs.wayland-utils ];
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
      environment.SYSDECK_WM_TERMINAL = "foot";
      environment.SYSDECK_WM_CARDS = "all";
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
    virtualisation.qemu.options = [
      "-vga none -device virtio-gpu-pci,id=gpu0 -device virtio-gpu-pci,id=gpu1 -device virtio-mouse-pci"
    ];
  };

  testScript = ''
    wm = "pgrep -u alice -f bin/sysdeck-wm"
    seen = "/run/user/$(id -u alice)/sysdeck-wm/wayland-1/seen"
    outputs = (
        "su alice -c 'XDG_RUNTIME_DIR=/run/user/$(id -u) WAYLAND_DISPLAY=wayland-1 "
        "wayland-info -i wl_output'"
    )
    count = outputs + " | grep -c \"interface: 'wl_output'\""

    def journal() -> None:
        print(machine.execute("journalctl -t sysdeck-wm --no-pager | tail -40")[1])
        print(machine.execute(f"cat {seen}")[1])
        print(machine.execute(outputs + " | grep -E 'name|description|logical_position'")[1])
        print(machine.execute("ls /sys/class/drm; cat /sys/class/drm/card*-*/status")[1])

    try:
        machine.wait_until_succeeds("journalctl -t sysdeck-wm | grep -q listening", timeout=90)
        machine.wait_until_succeeds("pgrep -u alice -x foot", timeout=30)
        machine.sleep(8)
        # Two cards, so two cards' monitors, told apart by the name of the card.
        assert len(machine.succeed("ls /dev/dri/card*").split()) == 2
        machine.wait_until_succeeds(f"test $({count}) -eq 2", timeout=30)
        machine.wait_until_succeeds(f"grep -q '^monitor Virtual-1 ' {seen}", timeout=20)
        machine.wait_until_succeeds(f"grep -q '^monitor card1-Virtual-2 ' {seen}", timeout=20)
        machine.succeed(wm)
        machine.screenshot("two-cards")

        # The monitor of the second card mirrors the first of the first card: it takes a mode of
        # its size (the first is asked for 1024x768, which the second has), and is kept far to the
        # left. With the wish gone, it goes back to its own.
        mine = "~/.config/sysdeck/monitors"
        machine.succeed(
            "su alice -c 'mkdir -p ~/.config/sysdeck && "
            f"printf \"monitor Virtual-1 on size=1024x768\\nmonitor card1-Virtual-2 on side=same\\n\" > {mine}'"
        )
        machine.wait_until_succeeds(
            f"grep -q '^monitor card1-Virtual-2 on .*now=1024x768@' {seen}", timeout=30
        )
        machine.wait_until_succeeds(outputs + " | grep -q 'x: -100000'", timeout=20)
        machine.succeed(wm)
        machine.screenshot("mirror-across-cards")
        machine.succeed(f"su alice -c 'rm {mine}'")
        machine.wait_until_succeeds(
            f"grep -q '^monitor card1-Virtual-2 on .*now=1280x800@' {seen}", timeout=30
        )
        machine.sleep(3)

        # A cable pulled out of one of the cards leaves the other card's monitor.
        machine.succeed("echo off > /sys/class/drm/card1-Virtual-2/status")
        machine.succeed("udevadm trigger --action=change --name-match=/dev/dri/card1")
        machine.wait_until_succeeds(f"test $({count}) -eq 1", timeout=30)
        machine.succeed(wm)
        machine.screenshot("one-card-left")
        machine.succeed("echo on > /sys/class/drm/card1-Virtual-2/status")
        machine.succeed("udevadm trigger --action=change --name-match=/dev/dri/card1")
        machine.wait_until_succeeds(f"test $({count}) -eq 2", timeout=30)
        machine.succeed(wm)
    finally:
        journal()
  '';
}
