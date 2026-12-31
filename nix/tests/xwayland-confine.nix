{ pkgs }:

# `xwayland-satellite` and its X server confined with Landlock (`docs/design/xwayland-confine.md`),
# in a virtual machine: `programs.sysdeck.wm.xwayland.confine.enable` with the compositor on the
# screen, as `xwayland-sockets.nix` runs it. What this shows:
#   - X still works under it: the first X program starts the satellite, `xdpyinfo` answers, and a
#     killed satellite is started again (confined again);
#   - the satellite and the X server hold the folder of their own as their runtime directory, and
#     what they make there is not among the sockets of the session;
#   - the journal says it confined, and says nothing was refused to X;
#   - the program that confines, run as the user, writes only where it was left a place, with the
#     paths and flags that the module gives it.
# What it does not show: a card with a driver other than the virtual one, nor what a game needs.
#   nix build --impure -L --expr 'import ./nix/tests/xwayland-confine.nix { pkgs = import <nixpkgs> { }; }'
pkgs.testers.runNixOSTest {
  name = "sysdeck-xwayland-confine";

  nodes.machine = { config, pkgs, ... }: {
    imports = [
      ../module.nix
      (import ./wm-on-tty.nix {
        user = "alice";
        program = { config, pkgs }: pkgs.writeShellScript "wm" ''
          export RUST_LOG=xwayland_satellite=debug
          exec ${config.system.path}/bin/sysdeck-wm foot
        '';
      })
    ];
    programs.sysdeck.wm.enable = true;
    programs.sysdeck.wm.xwayland.confine = {
      enable = true;
      extraFolders = [ "/home/alice/extra-cache" ];
    };
    # Where the extra folder is, as the module asks it to be there when X starts.
    systemd.tmpfiles.rules = [ "d /home/alice/extra-cache 0700 alice users -" ];
    environment.systemPackages = [
      pkgs.foot
      pkgs.xdpyinfo
      config.programs.sysdeck.package
    ];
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
    alice_status = lambda cmd: machine.execute("su alice -s /run/current-system/sw/bin/bash -c " + shlex.quote(cmd + " 2>&1"))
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
    # A kernel without Landlock would run X unconfined and say so: this test needs it.
    assert "landlock" in machine.succeed("cat /sys/kernel/security/lsm"), "the kernel of the machine has no Landlock"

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
    assert lock_of_wm, "sysdeck-wm did not offer a display"
    number = lock_of_wm.removeprefix("/tmp/.X").removesuffix("-lock")
    uid = machine.succeed("id -u alice").strip()
    runtime = f"/run/user/{uid}"
    private = runtime + "/sysdeck-xwayland"
    # The program that the module gives the compositor, read from the wrapper of `sysdeck-wm`.
    script = machine.succeed("grep -o '/nix/store/[^\" ]*xwayland-satellite-confined' /run/current-system/sw/bin/sysdeck-wm | head -n 1").strip()
    print("program of the compositor for X: " + script)

    def the_module_gives_the_compositor_the_program_that_confines():
        assert script, "SYSDECK_WM_XWAYLAND is not the confined one"
        text = machine.succeed("cat " + script)
        print(text)
        assert "sysdeck-xwayland-confine" in text and "xwayland-satellite" in text, text
        assert "--folder /home/alice/extra-cache" in text, text

    def x_works_and_the_satellite_runs_in_place_of_the_program_that_confines():
        out = alice(f"DISPLAY=:{number} xdpyinfo | head -n 3")
        assert f":{number}" in out, out
        machine.wait_until_succeeds(satellite, timeout=30)
        machine.succeed(xserver)
        pid = machine.succeed(satellite).split()[0]
        # `exec` took the place of the program: it is the satellite, not a parent that waits.
        assert "confine" not in machine.succeed(f"tr '\\0' ' ' < /proc/{pid}/cmdline"), pid

    def the_satellite_and_the_x_server_have_the_folder_of_their_own_as_runtime_directory():
        # The satellite is given the whole path to the socket of the compositor; it gives the X server
        # the name of its own socket (`xwls-N`), which is looked for in the same folder.
        for name, finder, display in (
            ("satellite", satellite, f"WAYLAND_DISPLAY={runtime}/"),
            ("Xwayland", xserver, "WAYLAND_DISPLAY=xwls-"),
        ):
            pid = machine.succeed(finder).split()[0]
            env = machine.succeed(f"tr '\\0' '\\n' < /proc/{pid}/environ")
            assert f"XDG_RUNTIME_DIR={private}" in env.split("\n"), f"{name}: {env}"
            assert display in env, f"{name}: {display} not in {env}"
        print(machine.succeed(f"ls -la {private}"))
        assert machine.succeed(f"stat -c '%U %a' {private}").strip() == "alice 700"
        # Its sockets are there, and none is among the sockets of the session.
        assert "xwls-" in machine.succeed(f"ls {private}")
        machine.fail(f"ls {runtime} | grep -E '^xwls|server-.*xkm'")

    def the_journal_says_it_confined_and_nothing_was_refused_to_x():
        log = machine.succeed(journal)
        assert "sysdeck-xwayland-confine: it can write only in its own folder, the cache of Mesa and the devices of the card" in log, "no line of the program that confines"
        assert "no Landlock" not in log
        lines = [line for line in log.split("\n") if ("xwayland" in line.lower() or "xkbcomp" in line.lower())]
        refused = [line for line in lines if "ermission denied" in line or "EACCES" in line]
        print("lines of X that mention a refusal: " + str(refused))
        assert not refused, refused

    def the_program_that_confines_writes_only_where_it_was_left_a_place():
        program = (
            "sysdeck-xwayland-confine --folder /home/alice/extra-cache sh -c "
            + shlex.quote(
                "echo $XDG_RUNTIME_DIR; "
                f"echo in > {private}/own && echo own=written || echo own=refused; "
                "echo in > /home/alice/extra-cache/file && echo extra=written || echo extra=refused; "
                "echo in > $HOME/file && echo home=written || echo home=refused; "
                f"echo in > {runtime}/file && echo session=written || echo session=refused; "
                "echo in > /tmp/file && echo tmp=written || echo tmp=refused"
            )
        )
        status, out = alice_status(
            f"XDG_RUNTIME_DIR={runtime} WAYLAND_DISPLAY=wayland-0 HOME=/home/alice {program}"
        )
        print(out)
        assert status == 0, out
        for line in ("own=written", "extra=written", "home=refused", "session=refused", "tmp=refused"):
            assert line in out.split("\n"), (line, out)
        machine.fail("ls /home/alice/file /tmp/file " + runtime + "/file")

    def a_satellite_that_was_killed_is_started_again_confined():
        machine.succeed("pkill -KILL -u alice -f '(^|/)[x]wayland-satellite( |$)'")
        machine.wait_until_fails(satellite, timeout=15)
        machine.sleep(3)
        machine.wait_until_succeeds(f"su alice -s /run/current-system/sw/bin/bash -c 'DISPLAY=:{number} xdpyinfo >/dev/null'", timeout=60)
        machine.wait_until_succeeds(satellite, timeout=30)
        pid = machine.succeed(satellite).split()[0]
        assert f"XDG_RUNTIME_DIR={private}" in machine.succeed(f"tr '\\0' '\\n' < /proc/{pid}/environ").split("\n")
        log = machine.succeed(journal)
        assert log.count("sysdeck-xwayland-confine: it can write only") >= 2, "the second satellite was not confined"

    attempt("the module gives the compositor the program that confines", the_module_gives_the_compositor_the_program_that_confines)
    attempt("X works and the satellite runs in place of the program that confines", x_works_and_the_satellite_runs_in_place_of_the_program_that_confines)
    attempt("the satellite and the X server have the folder of their own as runtime directory", the_satellite_and_the_x_server_have_the_folder_of_their_own_as_runtime_directory)
    attempt("the journal says it confined and nothing was refused to X", the_journal_says_it_confined_and_nothing_was_refused_to_x)
    attempt("the program that confines writes only where it was left a place", the_program_that_confines_writes_only_where_it_was_left_a_place)
    attempt("a satellite that was killed is started again confined", a_satellite_that_was_killed_is_started_again_confined)

    if failures:
        print(machine.execute(journal + " | grep -v -E 'virtiofsd|kernel:' | tail -n 150")[1])
    assert not failures, failures
  '';
}
