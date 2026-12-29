{ pkgs }:

# The whole cycle of `login.nix` with the greeter shown by `sysdeck-kiosk` instead of `cage`, and drawn by
# `sysdeck-softwindow`: PAM, the session, the screen coming back, the sandbox of the greeter, text that
# can be read on the screen. On top of it, what the kiosk adds (`docs/design/kiosk.md`, "The loop"):
#   - the unit has the limits of the audit: descriptors, memory and tasks (F2, F3);
#   - the compositor is the kiosk and not `cage`, and the window it started was given its socket and
#     not the card or a device of input (S3);
#   - a change of console and back: the kiosk lets the devices go, takes them again, shows the screen
#     again, and says no error.
# It runs on the virtual card of qemu and with the logind of the machine, which is what the first real
# try cannot be repeated with. Run it with:
#   nix build --impure --no-link --expr 'import ./nix/tests/login-kiosk.nix { pkgs = import <nixpkgs> { }; }'
import ./login.nix {
  inherit pkgs;
  window = "sysdeck-softwindow";
  compositor = "sysdeck-kiosk";
  # The card is said by its PCI address, as a machine with two GPUs says it (the address is the one of the virtual card
  # of qemu in this machine): the kiosk opens it through the link, which logind follows.
  card = "/dev/dri/by-path/pci-0000:00:05.0-card";
  # Two screens: the kiosk shows the same greeter on both.
  outputs = 2;
  # qemu says that its second head is disconnected when no window shows it, so the kernel is told to treat it as
  # connected, with a mode that is not the size of the first (1280x800), which also makes the kiosk scale.
  kernelParams = [ "video=Virtual-2:1024x768e" ];
  extraScript = ''
    # The limits of the unit.
    unit = machine.succeed("systemctl show sysdeck-greeter.service -p LimitNOFILE -p MemoryMax -p TasksMax")
    for wanted in ("LimitNOFILE=1024", "MemoryMax=1073741824", "TasksMax=64"):
        assert wanted in unit, (wanted, unit)

    # Both screens of the card are driven (a connector is `enabled` when a CRTC shows something on it), and
    # the kiosk says that it shows the greeter on two of them.
    print(machine.succeed("grep -H . /sys/class/drm/card*-Virtual-*/status /sys/class/drm/card*-Virtual-*/enabled"))
    assert machine.succeed("cat /sys/class/drm/card*-Virtual-*/enabled | grep -c '^enabled$'").strip() == "2"
    machine.succeed("journalctl -b --no-pager | grep -F '2 screen(s) show the greeter, the picture is 1280x800'")

    # The kiosk was started with the card that the configuration says.
    assert "--card /dev/dri/by-path/pci-0000:00:05.0-card" in machine.succeed("ps -u sysdeck-greeter -o args= | grep -F sysdeck-kiosk")

    # The kiosk shows the greeter, not cage, and the window is its child.
    machine.fail("pgrep -x cage")
    kiosk = machine.succeed("pgrep -u sysdeck-greeter -x sysdeck-kiosk").split()[0]
    window = machine.succeed("pgrep -u sysdeck-greeter -x sysdeck-softwin").split()[0]

    # Of descriptors from the fourth on (the first three are the console and the journal), the kiosk has the
    # card and the keys; the window has neither (it has the socket that the kiosk made
    # for it, and nothing that opens a device).
    def targets(pid):
        return machine.succeed(f"ls -l /proc/{pid}/fd | awk 'NR > 1 && $9 + 0 > 2 {{print $NF}}'")

    kiosk_fds, window_fds = targets(kiosk), targets(window)
    print(kiosk_fds, window_fds)
    assert "/dev/dri/card" in kiosk_fds, kiosk_fds
    assert "/dev/input/event" in kiosk_fds, kiosk_fds
    for device in ("/dev/dri", "/dev/input"):
        assert device not in window_fds, (device, window_fds)
    assert window_fds.count("socket:") == 1, window_fds
    assert int(machine.succeed(f"ls /proc/{kiosk}/fd | wc -l")) < 256

    # A change of console and back. The kiosk hands the devices back when the seat takes them away and
    # opens them again when it returns, shows the whole screen again, and is the same process.
    assert machine.succeed("fgconsole").strip() == "1"
    # The keys are held for a second and a half, as a person holds them: the console goes while they are down,
    # and their release goes to the console that has the keyboard then. The login that is typed after all this
    # (below) is what shows that the kiosk did not keep Control and Alt down for the greeter.
    machine.send_monitor_command("sendkey ctrl-alt-f2 1500")
    machine.wait_until_succeeds("test $(fgconsole) = 2", timeout=30)
    machine.sleep(3)
    machine.succeed("systemctl is-active sysdeck-greeter.service")
    machine.send_key("ctrl-alt-f1")
    machine.wait_until_succeeds("test $(fgconsole) = 1", timeout=30)
    machine.sleep(5)
    machine.screenshot("back")
    machine.wait_for_text("(?i)user|login|name")
    assert machine.succeed("pgrep -u sysdeck-greeter -x sysdeck-kiosk").split()[0] == kiosk
    machine.succeed("systemctl is-active sysdeck-greeter.service")

    # Screens that come and go while the greeter runs (the kernel is told that a connector is off or on, as a
    # plug does). The kiosk makes the wall again and the client is the same process throughout.
    def said(words):
        return int(machine.succeed(f"journalctl -b --no-pager | grep -cF '{words}' || true"))

    def after(words, was):
        machine.wait_until_succeeds(f"test $(journalctl -b --no-pager | grep -cF '{words}') -gt {was}", timeout=40)

    def connector(name, state):
        machine.succeed(f"echo {state} > /sys/class/drm/card0-{name}/status")

    # Switched off and on again, the second connector lists the mode that the kernel was told to force (1024x768)
    # before the 5120x2160 of the card, so it is the smaller of the two from then on.
    alone = "1 screen(s) show the greeter, the picture is 1280x800"
    both = "2 screen(s) show the greeter, the picture is 1024x768"
    window = machine.succeed("pgrep -u sysdeck-greeter -x sysdeck-softwin").split()[0]
    descriptors = int(machine.succeed(f"ls /proc/{kiosk}/fd | wc -l"))

    for _ in range(2):
        # The second screen goes: the picture is the size of the one that is left (it grows, and the window
        # is told), and the client is the same process.
        was = said(alone)
        connector("Virtual-2", "off")
        after(alone, was)
        # It comes back: the picture is the size of the smaller of the two (it shrinks, and the window is told).
        was = said(both)
        connector("Virtual-2", "on")
        after(both, was)
        machine.succeed(f"kill -0 {kiosk} {window}")
    # None is left: it is said, and the greeter goes on.
    none = said("no screen is connected")
    connector("Virtual-1", "off")
    connector("Virtual-2", "off")
    after("no screen is connected", none)
    machine.succeed(f"kill -0 {kiosk} {window}")
    # They all come back.
    was = said(both)
    connector("Virtual-1", "on")
    connector("Virtual-2", "on")
    after(both, was)
    machine.sleep(5)
    machine.screenshot("replugged")
    machine.wait_for_text("(?i)user|login|name")
    assert machine.succeed("pgrep -u sysdeck-greeter -x sysdeck-kiosk").split()[0] == kiosk
    assert machine.succeed("pgrep -u sysdeck-greeter -x sysdeck-softwin").split()[0] == window
    # Nothing was left open by the screens that went (F2): the kiosk holds the descriptors it held.
    assert int(machine.succeed(f"ls /proc/{kiosk}/fd | wc -l")) == descriptors
    machine.succeed("systemctl is-active sysdeck-greeter.service")
    # What the kiosk says on `stderr` with no `info` is a warning or an error of its own, and it said none.
    machine.fail("journalctl -b --no-pager | grep 'sysdeck-kiosk:'")
  '';
}
