{ pkgs }:

# Who may talk to the X server that `xwayland-satellite` starts: the user, and nobody else.
#
# `sysdeck-wm` only holds the listening sockets of the display and lends them to the satellite
# (`docs/design/compositor.md`, "On demand"), so who may connect is decided by the X server, not
# by us. The abstract socket has no file permissions at all: any process of the machine can open
# it, and X programs try it before the file. This test starts a satellite for `alice` on a
# headless `weston` and asks, as `bob`, to be let in by the abstract socket and by the file.
#
#   nix build --impure -L --expr '(import ./nix/tests/xwayland-acl.nix { pkgs = import <nixpkgs> { }; })'
pkgs.testers.runNixOSTest {
  name = "sysdeck-xwayland-acl";

  nodes.machine = { pkgs, ... }: {
    users.users.alice = { isNormalUser = true; uid = 1000; };
    users.users.bob = { isNormalUser = true; uid = 1001; };
    environment.systemPackages = with pkgs; [
      weston
      xwayland
      xwayland-satellite
      xhost
      xdpyinfo
    ];
    # The runtime folder of alice, as logind makes it.
    systemd.tmpfiles.rules = [ "d /run/user/1000 0700 alice users -" ];
  };

  testScript = ''
    machine.wait_for_unit("multi-user.target")
    alice = "su alice -s /bin/sh -c"
    env = "XDG_RUNTIME_DIR=/run/user/1000"

    machine.succeed(f"{alice} '{env} weston --backend=headless --socket=wl-test >/tmp/weston.log 2>&1 &'")
    machine.wait_until_succeeds("test -S /run/user/1000/wl-test")
    machine.succeed(f"{alice} '{env} WAYLAND_DISPLAY=wl-test xwayland-satellite :7 >/tmp/satellite.log 2>&1 &'")
    machine.wait_until_succeeds("test -S /tmp/.X11-unix/X7")

    # Alice gets in, and the access list says why.
    machine.wait_until_succeeds(f"{alice} 'DISPLAY=:7 xdpyinfo >/dev/null'")
    print("access list of alice:\n" + machine.succeed(f"{alice} 'DISPLAY=:7 xhost'"))
    print("sockets:\n" + machine.succeed("ls -l /tmp/.X11-unix; ss -xlp | grep X7 || true"))

    # Bob does not, by the abstract socket (libxcb tries it first) and by the file.
    bob = "su bob -s /bin/sh -c"
    status, out = machine.execute(f"{bob} 'DISPLAY=:7 xdpyinfo' 2>&1")
    print("bob, abstract first, status " + str(status) + ":\n" + out)
    assert status != 0, "bob was let in to the X server of alice"
    status, out = machine.execute(f"{bob} 'DISPLAY=unix:7 xdpyinfo' 2>&1")
    print("bob, file, status " + str(status) + ":\n" + out)
    assert status != 0, "bob was let in to the X server of alice by the file"
  '';
}
