{ pkgs }:

# The first try of the kiosk on a machine (`tools/kiosk-try.sh`, `sysdeck-kiosk-try`) run as it will be: by a
# user who logged in at a text console, with the logind of the machine and a virtual card. The test types
# the command at the console, types into the window that the kiosk shows, and reads what was kept:
#   - the window is on the screen (read from it) and what is typed arrives;
#   - the summary says that the kiosk showed the screen and that nothing it started held the card or a
#     device of input (S3), and the folder has what the script promises;
#   - run as root, or from a graphical session, the command refuses.
# Run it with:
#   nix build --impure --no-link --expr 'import ./nix/tests/kiosk-try.nix { pkgs = import <nixpkgs> { }; }'
pkgs.testers.runNixOSTest {
  name = "sysdeck-kiosk-try";
  enableOCR = true;

  nodes.machine = { lib, ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck.kiosk.enable = true;
    users.users.alice = {
      isNormalUser = true;
      password = "x";
    };
    # A user at the text console, as the person who tries it will be.
    services.getty.autologinUser = "alice";
    fonts.enableDefaultPackages = lib.mkDefault true;
    hardware.graphics.enable = true;
    virtualisation.memorySize = 2048;
    virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci" ];
  };

  testScript = ''
    machine.wait_for_unit("multi-user.target")
    machine.wait_until_succeeds("loginctl list-sessions --no-legend | grep -w alice | grep -w seat0")

    # It does not run where it should not: as root (the backdoor shell is root's), and with a graphical session.
    machine.fail("sysdeck-kiosk-try --seconds 5")
    refused = machine.fail("sysdeck-kiosk-try --seconds 5 2>&1")
    assert "as your user" in refused, refused
    graphical = machine.fail("su alice -c 'WAYLAND_DISPLAY=wayland-1 sysdeck-kiosk-try --seconds 5 2>&1'")
    assert "text console" in graphical, graphical

    # As alice, at her console.
    machine.send_chars("SYSDECK_KIOSK_TRY_OUT=/tmp/try sysdeck-kiosk-try --seconds 40\n")
    machine.wait_for_text("shell in the window", timeout=120)
    machine.send_chars("echo typed-in-the-window\n")
    machine.wait_for_text("typed-in-the-window", timeout=60)
    machine.screenshot("window")
    machine.wait_for_file("/tmp/try/summary.txt", timeout=180)
    # The file is there as soon as `tar` starts writing it: it is looked at when it can be read to its end.
    machine.wait_until_succeeds("tar tzf /tmp/try.tar.gz > /dev/null")

    summary = machine.succeed("cat /tmp/try/summary.txt")
    print(summary)
    assert "no leak" in summary, summary
    assert "LEAK" not in summary, summary
    assert "info: output Virtual-1" in summary, summary
    assert "card: /dev/dri/card0" in summary, summary

    # What the script promised is in the folder, and the samples have the descriptors of the kiosk.
    for name in ("system.txt", "kiosk.log", "samples.txt", "journal.txt", "client-fds.txt"):
        machine.succeed(f"test -s /tmp/try/{name}")
    # Alice is not in the group of the journal: the summary says what to run to get what she could not read.
    machine.succeed("test -e /tmp/try/journal-relevant.txt")
    if "could not be read as your user" in summary:
        assert "journalctl -b --since" in summary, summary
    machine.succeed("grep -E '/dev/dri/card0' /tmp/try/samples.txt")
    machine.succeed("grep -E '^-- [0-9]+ sysdeck-kiosk' /tmp/try/samples.txt")
    machine.succeed("grep -E '^-- [0-9]+ sysdeck-softwin' /tmp/try/samples.txt")
    machine.succeed("tar tzf /tmp/try.tar.gz | grep -q summary.txt")
    # The greeter's own descriptors, written by the shell that stood for it, have no card and no input device.
    machine.fail("grep -E '/dev/(dri|input)' /tmp/try/client-fds.txt")
    # What the kiosk said as a warning or an error is nothing.
    machine.fail("grep 'sysdeck-kiosk:' /tmp/try/kiosk.log")
  '';
}
