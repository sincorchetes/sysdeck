{ pkgs }:

# What `xwayland-satellite` and the `Xwayland` it starts touch, measured: the first step of confining
# them with Landlock, which has no mode that only records (docs/design/xwayland-confine.md). The
# compositor runs on the screen as in `xwayland-sockets.nix`, with the satellite under `strace -f`
# (`tools/xwayland-trace`), some X programs are used, and the summary of what was written, connected
# to, run and read is printed and kept (`machine.copy_from_machine`, so `nix build -o result` has it).
# A virtual machine has no real card (the satellite says that glamor is not available), so what a
# card, Mesa and Vulkan need is for `tools/xwayland-trace/tracer.sh` on real hardware to add.
#   nix build --impure -L -o /tmp/xwl-trace --expr 'import ./nix/tests/xwayland-trace.nix { pkgs = import <nixpkgs> { }; }'
pkgs.testers.runNixOSTest {
  name = "sysdeck-xwayland-trace";

  nodes.machine = { pkgs, ... }: {
    imports = [
      ../module.nix
      (import ./wm-on-tty.nix {
        user = "alice";
        program = { config, pkgs }: pkgs.writeShellScript "wm" ''
          export PATH=${pkgs.strace}/bin:$PATH
          export SYSDECK_XWAYLAND_REAL=${pkgs.lib.getExe config.programs.sysdeck.wm.xwayland.package}
          export SYSDECK_XWAYLAND_TRACE_DIR=/tmp/xwl-trace
          # What `tools/xwayland-trace/tracer.sh` is, in the store.
          export SYSDECK_WM_XWAYLAND=${../../tools/xwayland-trace/tracer.sh}
          exec ${config.system.path}/bin/sysdeck-wm foot
        '';
      })
    ];
    programs.sysdeck.wm.enable = true;
    environment.systemPackages = [ pkgs.foot pkgs.xdpyinfo pkgs.xprop pkgs.xterm pkgs.strace pkgs.python3 ];
    environment.etc."xwayland-trace/summarize.py".source = ../../tools/xwayland-trace/summarize.py;
    users.users.alice = {
      isNormalUser = true;
      password = "secret-of-alice";
    };
    hardware.graphics.enable = true;
    virtualisation.memorySize = 2048;
    virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci" ];
  };

  testScript = ''
    import shlex
    alice = lambda cmd: machine.succeed("su alice -s /run/current-system/sw/bin/bash -c " + shlex.quote(cmd))

    machine.wait_for_unit("multi-user.target")

    def lock_of_the_compositor():
        for lock in machine.succeed("ls /tmp/.X*-lock 2>/dev/null || true").split():
            pid = machine.succeed(f"cat {lock}").strip()
            command = machine.succeed(f"tr '\\0' ' ' < /proc/{pid}/cmdline 2>/dev/null || true")
            if "sysdeck-wm" in command:
                return lock
        return None

    lock = None
    for _ in range(90):
        lock = lock_of_the_compositor()
        if lock:
            break
        machine.sleep(1)
    assert lock, "sysdeck-wm did not offer a display"
    number = lock.removeprefix("/tmp/.X").removesuffix("-lock")

    # What X programs do: ask, draw a window (shared memory, fonts), and ask for the clipboard.
    alice(f"DISPLAY=:{number} xdpyinfo >/dev/null")
    alice(f"DISPLAY=:{number} xprop -root >/dev/null")
    alice(f"DISPLAY=:{number} xterm -e true || true")
    alice(f"(DISPLAY=:{number} xterm >/dev/null 2>&1 & sleep 6; kill $! 2>/dev/null; true)")
    machine.sleep(2)

    out = machine.succeed("python3 /etc/xwayland-trace/summarize.py /tmp/xwl-trace")
    print(out)
    machine.succeed("cat > /tmp/xwl-summary.txt <<'XEOF'\n" + out + "\nXEOF")
    machine.succeed("tar czf /tmp/xwl-traces.tgz -C /tmp xwl-trace")
    machine.copy_from_machine("/tmp/xwl-summary.txt")
    machine.copy_from_machine("/tmp/xwl-traces.tgz")

    # What has to be in it for the measurement to mean something.
    assert "xwayland-satellite" in out and "Xwayland" in out, "the satellite and the X server were not both run"
    assert any(line.strip().startswith("connect /run/user/") for line in out.splitlines()), \
        "no connection to the socket of the compositor was seen"
  '';
}
