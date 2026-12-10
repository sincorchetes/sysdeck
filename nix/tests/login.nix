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
