{ pkgs }:

# Runs `sysdeck-wm` on the screen of a virtual machine, lets it lock and types on the lock
# screen: a wrong password keeps it locked and the right one unlocks. Run it with:
#   nix build --impure --expr 'import ./nix/tests/lock.nix { pkgs = import <nixpkgs> { }; }'
pkgs.testers.runNixOSTest {
  name = "sysdeck-lock";

  nodes.machine = { pkgs, ... }: {
    imports = [
      ../module.nix
      (import ./wm-on-tty.nix {
        user = "alice";
        program = { config, pkgs }: pkgs.writeShellScript "wm" ''
          export SYSDECK_WM_LOCK_AFTER=5
          exec ${config.system.path}/bin/sysdeck-wm foot
        '';
      })
    ];
    programs.sysdeck.wm.enable = true;
    environment.systemPackages = [ pkgs.foot ];
    users.users.alice = {
      isNormalUser = true;
      password = "secret-of-alice";
    };
    hardware.graphics.enable = true;
    virtualisation.memorySize = 2048;
    virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci" ];
  };

  testScript = ''
    locker = "pgrep -u alice -f bin/sysdeck-lock"

    machine.wait_until_succeeds(locker)
    machine.sleep(8)
    machine.screenshot("locked")

    machine.send_chars("not-the-password\n")
    machine.sleep(6)
    machine.succeed(locker)
    machine.screenshot("wrong")

    machine.send_chars("secret-of-alice\n")
    machine.wait_until_fails(locker, timeout=30)
    machine.sleep(3)
    machine.screenshot("unlocked")
  '';
}
