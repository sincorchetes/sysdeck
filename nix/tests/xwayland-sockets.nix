{ pkgs }:

# X programs through the sockets that `sysdeck-wm` holds (`docs/design/compositor.md`, "On demand"),
# in a virtual machine: the compositor runs on its screen, offers a display, and starts
# `xwayland-satellite` only when the first X program connects, lending it the sockets. What this
# shows, that `xwayland-acl.nix` (a satellite started by hand) could not:
#   - the folder of the sockets is as X programs expect and the files are what `xsockets.rs` makes;
#   - nothing runs before the first X program, and then the satellite is started with `-listenfd`;
#   - another user is let in neither by the abstract socket nor by the file;
#   - a satellite that is killed is started again by the next X program;
#   - what the satellite says of the scale (`RUST_LOG`), for the measurement of HiDPI.
#   nix build --impure -L --expr 'import ./nix/tests/xwayland-sockets.nix { pkgs = import <nixpkgs> { }; }'
pkgs.testers.runNixOSTest {
  name = "sysdeck-xwayland-sockets";

  nodes.machine = { pkgs, ... }: {
    imports = [
      ../module.nix
      (import ./wm-on-tty.nix {
        user = "alice";
        program = { config, pkgs }: pkgs.writeShellScript "wm" ''
          # What the satellite says of the scale and of what it starts goes to the journal.
          export RUST_LOG=xwayland_satellite=debug
          exec ${config.system.path}/bin/sysdeck-wm foot
        '';
      })
    ];
    programs.sysdeck.wm.enable = true;
    environment.systemPackages = [ pkgs.foot pkgs.xdpyinfo pkgs.xprop pkgs.xhost ];
    users.users.alice = {
      isNormalUser = true;
      password = "secret-of-alice";
    };
    users.users.bob = { isNormalUser = true; uid = 1001; };
    hardware.graphics.enable = true;
    virtualisation.memorySize = 2048;
    virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci" ];
  };

  testScript = ''
    import shlex
    alice = lambda cmd: machine.succeed("su alice -s /run/current-system/sw/bin/bash -c " + shlex.quote(cmd))
    alice_status = lambda cmd: machine.execute("su alice -s /run/current-system/sw/bin/bash -c " + shlex.quote(cmd + " 2>&1"))
    bob_status = lambda cmd: machine.execute("su bob -s /run/current-system/sw/bin/bash -c " + shlex.quote(cmd + " 2>&1"))
    satellite = "pgrep -u alice -f '(^|/)[x]wayland-satellite( |$)'"
    xserver = "pgrep -u alice -x Xwayland"
    journal = "journalctl --no-pager"

    failures = []

    def attempt(name, body):
        try:
            body()
            print(f"PASS {name}")
        except Exception as error:
            print(f"FAIL {name}: {str(error)[:800]}")
            failures.append(name)

    machine.wait_for_unit("multi-user.target")
    # Another X server may hold a display too (the cage that hosted the compositor until 2026-12-31 did):
    # the display of the compositor under test is the one whose lock holds its process.
    def lock_of_the_compositor():
        for lock in machine.succeed("ls /tmp/.X*-lock 2>/dev/null || true").split():
            pid = machine.succeed(f"cat {lock}").strip()
            command = machine.succeed(f"tr '\\0' ' ' < /proc/{pid}/cmdline 2>/dev/null || true")
            if "sysdeck-wm" in command:
                return lock
        return None

    lock_of_wm = None
    for _ in range(90):
        lock_of_wm = lock_of_the_compositor()
        if lock_of_wm:
            break
        machine.sleep(1)
    print(machine.succeed("ls -la /tmp/.X11-unix; ls -l /tmp/.X*-lock; ps -eo pid,user,args | grep -E 'sysdeck-wm|[X]wayland' | head"))
    assert lock_of_wm, "sysdeck-wm did not offer a display"
    number = lock_of_wm.removeprefix("/tmp/.X").removesuffix("-lock")
    display = "X" + number
    print("display offered by sysdeck-wm: :" + number)

    def the_folder_and_the_files_are_what_x_programs_expect():
        # The folder passes the rule of xsockets/safety.rs: root.s or the user.s, and sticky if anybody can write.
        got = machine.succeed("stat -c '%U %a' /tmp/.X11-unix").strip()
        owner, mode = got.split()
        assert owner in ("root", "alice"), got
        assert not (int(mode, 8) & 0o022) or (int(mode, 8) & 0o1000), got
        print("the folder of the sockets is: " + got)
        got = machine.succeed(f"stat -c '%U %a' /tmp/.X11-unix/{display}").strip()
        assert got == "alice 600", got
        got = machine.succeed(f"stat -c '%U %a' /tmp/.X{number}-lock").strip()
        assert got == "alice 444", got
        pid = machine.succeed(f"cat /tmp/.X{number}-lock").strip()
        assert machine.succeed(f"readlink /proc/{pid}/exe").strip().endswith("sysdeck-wm") or "sysdeck-wm" in machine.succeed(f"cat /proc/{pid}/cmdline | tr '\\0' ' '"), pid

    def nothing_runs_before_the_first_x_program():
        machine.fail(satellite)
        machine.fail(xserver)

    def the_first_x_program_starts_the_satellite_with_the_sockets():
        out = alice(f"DISPLAY=:{number} xdpyinfo | head -n 3")
        print(out)
        assert f":{number}" in out, out
        machine.wait_until_succeeds(satellite, timeout=30)
        pid = machine.succeed(satellite).split()[0]
        cmdline = machine.succeed(f"tr '\\0' ' ' < /proc/{pid}/cmdline")
        assert f":{number}" in cmdline and cmdline.count("-listenfd") == 2, cmdline
        machine.succeed(xserver)

    def another_user_is_let_in_neither_by_the_abstract_socket_nor_by_the_file():
        status, out = bob_status(f"DISPLAY=:{number} xdpyinfo")
        print("bob, abstract first, status " + str(status) + ":\n" + out)
        assert status != 0, "bob was let in to the X server of alice"
        status, out = bob_status(f"DISPLAY=unix:{number} xdpyinfo")
        print("bob, file, status " + str(status) + ":\n" + out)
        assert status != 0, "bob was let in to the X server of alice by the file"

    def a_satellite_that_was_killed_is_started_again_by_the_next_x_program():
        machine.succeed("pkill -KILL -u alice -f '(^|/)[x]wayland-satellite( |$)'")
        machine.wait_until_fails(satellite, timeout=15)
        # The compositor waits a second before it listens again.
        machine.sleep(3)
        machine.wait_until_succeeds(f"su alice -s /run/current-system/sw/bin/bash -c 'DISPLAY=:{number} xdpyinfo >/dev/null'", timeout=60)
        machine.wait_until_succeeds(satellite, timeout=30)

    def what_the_satellite_says_of_the_scale_is_in_the_journal():
        log = machine.succeed(journal + " | grep -i -E 'xwayland-satellite|scale' || true")
        print("scale and start lines of the satellite:\n" + log[-3000:])
        assert "Starting xwayland-satellite version" in log, "the satellite did not log (RUST_LOG does not reach it?)"

    attempt("the folder and the files are what X programs expect", the_folder_and_the_files_are_what_x_programs_expect)
    attempt("nothing runs before the first X program", nothing_runs_before_the_first_x_program)
    attempt("the first X program starts the satellite with the sockets", the_first_x_program_starts_the_satellite_with_the_sockets)
    attempt("another user is let in neither by the abstract socket nor by the file", another_user_is_let_in_neither_by_the_abstract_socket_nor_by_the_file)
    attempt("a satellite that was killed is started again by the next X program", a_satellite_that_was_killed_is_started_again_by_the_next_x_program)
    attempt("what the satellite says of the scale is in the journal", what_the_satellite_says_of_the_scale_is_in_the_journal)

    if failures:
        print(machine.execute(journal + " | grep -v -E 'virtiofsd|kernel:' | tail -n 120")[1])
    assert not failures, failures
  '';
}
