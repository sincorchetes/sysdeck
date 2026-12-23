{ pkgs }:

# Boots NixOS with the login manager of sysdeck in a virtual machine, types a user and a
# password on its screen and checks that the session starts as that user and that the screen
# comes back when it ends. Run it with:
#   nix build --impure --expr 'import ./nix/tests/login.nix { pkgs = import <nixpkgs> { }; }'
let
  # A session that only writes down who runs it.
  marker = pkgs.writeShellScript "marker-session" ''
    id -un > /tmp/session-user
    exec sleep 1000
  '';
  session = pkgs.runCommand "marker-wayland-session" { passthru.providedSessions = [ "marker" ]; } ''
    mkdir -p $out/share/wayland-sessions
    printf '[Desktop Entry]\nName=Marker\nType=Application\nExec=${marker}\n' \
      > $out/share/wayland-sessions/marker.desktop
  '';
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-login";

  nodes.machine = {
    imports = [ ../module.nix ];
    programs.sysdeck.login.enable = true;
    services.displayManager.sessionPackages = [ session ];
    users.users.alice = {
      isNormalUser = true;
      password = "secret-of-alice";
    };
    virtualisation.memorySize = 2048;
    virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci" ];
  };

  testScript = ''
    greeter = "pgrep -u sysdeck-greeter -x sysdeck-greeter"

    machine.wait_for_unit("sysdeck-entryd.service")
    machine.wait_until_succeeds(greeter)
    machine.sleep(10)
    machine.screenshot("greeter")

    # The sandbox of the login screen (`packaging/login/units`, the same lines in the module): the process
    # of the greeter has no capability and cannot get one, and what the sandbox does not allow has not
    # killed it (a unit that is not restarted, `Restart=no`, would just be gone, and the text console
    # would be back: it is still there).
    pid = machine.succeed(greeter).split()[0]
    fields = dict(
        line.split(":", 1) for line in machine.succeed(f"cat /proc/{pid}/status").splitlines() if ":" in line
    )
    assert fields["NoNewPrivs"].strip() == "1", fields
    assert int(fields["CapEff"].strip(), 16) == 0, fields
    assert int(fields["CapBnd"].strip(), 16) == 0, fields
    # The filter of system calls is on (2 is a filter) and says EPERM, it does not kill.
    assert fields["Seccomp"].strip() == "2", fields
    # `systemctl show` says the number of EPERM, which is 1.
    errno = machine.succeed("systemctl show sysdeck-greeter.service -p SystemCallErrorNumber")
    assert errno.strip() == "SystemCallErrorNumber=1", errno
    unit = machine.succeed("systemctl show sysdeck-greeter.service -p UMask -p RestrictNamespaces -p LockPersonality -p ProtectKernelModules -p RestrictAddressFamilies")
    for wanted in ("UMask=0077", "RestrictNamespaces=yes", "LockPersonality=yes", "ProtectKernelModules=yes", "AF_NETLINK"):
        assert wanted in unit, (wanted, unit)
    unit = machine.succeed("systemctl show sysdeck-greeter.service -p ProtectSystem -p PrivateTmp -p ProtectProc -p ProtectKernelTunables -p ProtectControlGroups -p ReadWritePaths")
    for wanted in ("ProtectSystem=strict", "PrivateTmp=yes", "ProtectProc=invisible", "ProtectKernelTunables=yes", "ProtectControlGroups=yes", "ReadWritePaths=/run/user"):
        assert wanted in unit, (wanted, unit)
    # What the file system looks like from inside the process of the greeter: its state and the runtime
    # directory, where its compositor makes the Wayland socket, are writable; the system is not, and
    # /tmp is its own.
    uid = machine.succeed("id -u sysdeck-greeter").strip()
    machine.succeed(f"ls /run/user/{uid} | grep -q wayland")
    machine.succeed("touch /tmp/host-marker")
    inside = f"nsenter -t {pid} -m -- "
    machine.succeed(inside + "touch /var/lib/sysdeck-greeter/.probe")
    machine.succeed(inside + f"touch /run/user/{uid}/.probe")
    machine.fail(inside + "touch /etc/.probe")
    machine.fail(inside + "touch /var/.probe")
    machine.fail(inside + "test -e /tmp/host-marker")
    machine.succeed("systemctl is-active sysdeck-greeter.service")
    machine.fail("journalctl -u sysdeck-greeter.service -b | grep -E 'SIGSYS|code=killed|status=31'")
    # A call that the filter refused is an error in the journal, not a death: the test says them (it
    # does not fail on them, a program may try a call and go without) so that they can be read.
    print(machine.succeed("journalctl -u sysdeck-greeter.service -b | grep -iE 'not permitted|EPERM' || echo 'no call was refused'"))

    machine.send_chars("alice\n")
    machine.sleep(3)
    machine.send_chars("secret-of-alice\n")
    machine.sleep(5)
    machine.screenshot("sessions")
    machine.send_chars("\n")

    machine.wait_for_file("/tmp/session-user")
    assert machine.succeed("cat /tmp/session-user").strip() == "alice"
    machine.succeed("loginctl list-sessions --no-legend | grep -w alice")

    machine.succeed("pkill -u alice -x sleep")
    machine.wait_until_succeeds(greeter)
    machine.sleep(10)
    machine.screenshot("again")
  '';
}
