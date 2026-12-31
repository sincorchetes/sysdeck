{ pkgs
  # Where `door-call` is, the owner that asks the clipboard history at its door: a folder shared
  # with the virtual machine, built in the shell of the repository with
  # `cargo build --release -p sysdeck-core --example door-call` and copied there.
, binDir ? "/home/sincorchetes/Projects/sysdeck-vmbin"
}:

# The whole way in a virtual machine: log in on the screen of sysdeck, land in `sysdeck-wm`,
# lock, unlock, leave and see the login screen again. The folder of `door-call` is outside the
# store, so the test is run with its `driver`, outside the sandbox:
#   nix build --impure -o /tmp/wm-session-driver --expr \
#     '(import ./nix/tests/wm-session.nix { pkgs = import <nixpkgs> { }; }).driver'
#   /tmp/wm-session-driver/bin/nixos-test-driver
pkgs.testers.runNixOSTest {
  name = "sysdeck-wm-session";

  nodes.machine = { pkgs, ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck.login.enable = true;
    programs.sysdeck.wm.session.enable = true;
    # `pkexec` only to have something that asks for a password: NixOS leaves it out of a
    # machine with no desktop, and the module does not turn it on.
    security.polkit.enablePkexecWrapper = true;
    users.users.alice = {
      isNormalUser = true;
      # An administrator, whose password polkit asks for.
      extraGroups = [ "wheel" ];
      password = "secret-of-alice";
    };
    # foot only to be an application that the launcher finds.
    environment.systemPackages = [ pkgs.wl-clipboard pkgs.foot pkgs.libnotify pkgs.file pkgs.xterm pkgs.xdpyinfo pkgs.wayland-utils pkgs.weston pkgs.dbus ];
    # A sound card that plays nowhere, for the volume keys.
    services.pipewire = {
      enable = true;
      pulse.enable = true;
    };
    virtualisation.memorySize = 2048;
    # A mouse that says how far it moves, to click on the bar.
    virtualisation.qemu.options = [
      "-vga none -device virtio-gpu-pci -device virtio-mouse-pci"
      "-audiodev none,id=snd0 -device intel-hda -device hda-duplex,audiodev=snd0"
    ];
    virtualisation.sharedDirectories.bin = { source = binDir; target = "/mnt/bin"; };
  };

  testScript = ''
    greeter = "pgrep -u sysdeck-greeter -x sysdeck-greeter"
    # The icons of sysdeck come with the module, not with what the user happens to have.
    machine.succeed("fc-list | grep -qi 'Sysdeck Icons'")
    locker = "pgrep -u alice -f bin/sysdeck-lock"
    user = "systemctl --user -M alice@ "

    machine.wait_until_succeeds(greeter)
    machine.sleep(10)
    machine.send_chars("alice\n")
    machine.sleep(3)
    machine.send_chars("secret-of-alice\n")
    machine.sleep(5)
    # The only session of this machine.
    machine.send_chars("\n")

    try:
        machine.wait_until_succeeds("pgrep -u alice -f 'sysdeck-window --terminal'", timeout=60)
        machine.sleep(8)
        machine.screenshot("session")
        machine.send_chars("touch /tmp/in-session\n")
        machine.wait_for_file("/tmp/in-session")
        # The services of the user know where the compositor is.
        machine.succeed(user + "show-environment | grep -q '^WAYLAND_DISPLAY=wayland-'")
        machine.succeed(user + "is-active graphical-session.target")
    finally:
        print(machine.execute("journalctl -t sysdeck-wm --no-pager | tail -n 40")[1])

    # The bar: on another workspace, a click on the first button comes back to the terminal.
    machine.succeed("pgrep -u alice -f bin/sysdeck-bar")
    machine.send_key("meta_l-2")
    machine.sleep(2)
    machine.screenshot("second")
    machine.send_monitor_command("mouse_move -3000 -3000")
    machine.sleep(1)
    machine.send_monitor_command("mouse_move 8 8")
    machine.sleep(1)
    machine.send_monitor_command("mouse_button 1")
    machine.send_monitor_command("mouse_button 0")
    machine.sleep(2)
    machine.screenshot("first")
    machine.send_chars("touch /tmp/back-by-the-bar\n")
    machine.wait_for_file("/tmp/back-by-the-bar", timeout=20)

    # A program with no window sets the clipboard, and the terminal pastes it.
    runtime = "XDG_RUNTIME_DIR=/run/user/$(id -u) WAYLAND_DISPLAY=wayland-1"
    machine.succeed(f"su alice -c '{runtime} wl-copy touch /tmp/pasted >/dev/null 2>&1'")
    machine.succeed(f"su alice -c '{runtime} wl-paste' | grep -qx 'touch /tmp/pasted'")
    machine.send_key("ctrl-shift-v")
    machine.sleep(1)
    machine.send_chars("\n")
    machine.wait_for_file("/tmp/pasted", timeout=20)
    machine.screenshot("pasted")

    # `sysdeck-clipboardd` follows the selection through `wlr-data-control` (the toolkit's
    # `data_control`) and keeps it. It is asked as one of sysdeck's own programs, at its door:
    # `door-call` named `sysdeck`, in a folder that only root writes.
    machine.succeed("mkdir -p /opt/owner && chmod 755 /opt/owner && install -m755 /mnt/bin/door-call /opt/owner/sysdeck")
    # The door is a folder of the user alone, and a program that only speaks D-Bus is told that
    # the owners come in there.
    machine.wait_until_succeeds("stat -c %a /run/user/$(id -u alice)/sysdeck-clipboard | grep -qx 700", timeout=30)
    refused = machine.fail(
        f"su alice -c '{runtime} busctl --user call org.sysdeck.Clipboard1 "
        "/org/sysdeck/Clipboard1 org.sysdeck.Clipboard1 List u 10' 2>&1"
    )
    assert "door" in refused, refused
    history = (
        f"su alice -c '{runtime} /opt/owner/sysdeck --user call org.sysdeck.Clipboard1 "
        "/org/sysdeck/Clipboard1 org.sysdeck.Clipboard1 List u 10'"
    )
    machine.wait_until_succeeds(f"{history} | grep -F 'touch /tmp/pasted'", timeout=30)
    # An image is kept as one, with its size.
    machine.succeed(
        "echo iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg== "
        "| base64 -d > /tmp/one-pixel.png && chmod 644 /tmp/one-pixel.png"
    )
    machine.succeed(f"su alice -c '{runtime} wl-copy --type image/png < /tmp/one-pixel.png >/dev/null 2>&1'")
    machine.wait_until_succeeds(f"{history} | grep -F IMAGE", timeout=30)
    # The text that was there before is still there.
    machine.succeed(f"{history} | grep -F 'touch /tmp/pasted'")

    # What ordinary programs expect is announced.
    announced = machine.succeed(f"su alice -c '{runtime} wayland-info'")
    for wanted in [
        "zwp_primary_selection_device_manager_v1",
        "xdg_activation_v1",
        "zxdg_exporter_v2",
        "zwp_pointer_gestures_v1",
        "wp_single_pixel_buffer_manager_v1",
        "wp_alpha_modifier_v1",
        "wp_content_type_manager_v1",
        "wp_color_manager_v1",
        "wp_commit_timing_manager_v1",
        "zwp_tablet_manager_v2",
        "wp_drm_lease_device_v1",
    ]:
        assert wanted in announced, wanted
    # A clipboard manager reads and sets the selection of the middle button too.
    machine.succeed(f"su alice -c '{runtime} timeout 10 wl-copy --primary middle >/dev/null 2>&1'")
    machine.wait_until_succeeds(
        f"su alice -c '{runtime} timeout 10 wl-paste --primary' | grep -qx middle", timeout=30
    )
    # ...and the clipboard keeper is told of it, but does not keep it: it changes with every text
    # that is selected.
    machine.sleep(3)
    machine.fail(f"{history} | grep -F middle")

    # The pointer takes the shapes of the cursor theme: over the terminal, that of text.
    machine.succeed(f"su alice -c '{runtime} wayland-info' | grep -q wp_cursor_shape_manager_v1")
    machine.send_monitor_command("mouse_move 3000 3000")
    machine.sleep(1)
    machine.send_monitor_command("mouse_move -500 -300")
    machine.sleep(2)
    machine.screenshot("pointer")

    # A program is told when each of its pictures reached the screen.
    machine.succeed(f"su alice -c '{runtime} wayland-info' | grep -q wp_fifo_manager_v1")
    machine.execute(
        f"su alice -c '{runtime} timeout 5 stdbuf -oL weston-presentation-shm "
        "> /tmp/presented 2>&1'"
    )
    print(machine.execute("head -n 20 /tmp/presented")[1])
    machine.succeed("grep -q p2p /tmp/presented")
    machine.sleep(2)

    # Super+D opens the launcher and closes it again; what is chosen in it starts.
    launcher = "pgrep -u alice -f 'sysdeck-window --apps'"
    machine.send_key("meta_l-d")
    machine.wait_until_succeeds(launcher, timeout=30)
    machine.sleep(5)
    machine.send_key("meta_l-d")
    machine.wait_until_fails(launcher, timeout=30)
    machine.send_key("meta_l-d")
    machine.wait_until_succeeds(launcher, timeout=30)
    machine.sleep(5)
    machine.send_chars("foot")
    machine.sleep(2)
    machine.screenshot("launcher")
    machine.send_chars("\n")
    machine.wait_until_succeeds("pgrep -u alice -x foot", timeout=30)
    machine.wait_until_fails(launcher, timeout=30)
    machine.sleep(3)
    machine.screenshot("launched")

    # Super+F fills the screen with the focused window and gives it back; a program can ask.
    machine.send_key("meta_l-f")
    machine.sleep(2)
    machine.screenshot("fullscreen")
    machine.send_key("meta_l-f")
    machine.sleep(2)
    machine.screenshot("tiled-again")
    machine.send_chars("foot --fullscreen\n")
    machine.sleep(3)
    machine.screenshot("asked-fullscreen")
    machine.send_chars("exit\n")
    machine.sleep(2)

    # The volume keys change the volume of the user.
    sound = "su alice -c 'XDG_RUNTIME_DIR=/run/user/$(id -u) wpctl "
    machine.wait_until_succeeds(sound + "set-volume @DEFAULT_AUDIO_SINK@ 40%'", timeout=30)
    volume = sound + "get-volume @DEFAULT_AUDIO_SINK@'"
    machine.send_key("volumeup")
    machine.wait_until_succeeds(volume + " | grep -q 'Volume: 0.45'", timeout=20)
    machine.send_key("volumedown")
    machine.wait_until_succeeds(volume + " | grep -q 'Volume: 0.40'", timeout=20)
    machine.send_key("audiomute")
    machine.wait_until_succeeds(volume + " | grep -q MUTED", timeout=20)
    # The key also told what it did, with a bar.
    machine.screenshot("volume-notice")

    # A notification of any program, in the colors chosen for sysdeck, until it is clicked.
    machine.succeed("pgrep -u alice -f bin/sysdeck-notifyd")
    machine.succeed(
        "su alice -c 'mkdir -p ~/.config/sysdeck && "
        "printf \"profile = \\\"gruvbox\\\"\\n\" > ~/.config/sysdeck/config.toml'"
    )
    desktop = (
        "su alice -c 'DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus "
    )
    # What the notifications say to their programs is kept, to see the click.
    machine.succeed(
        desktop + "dbus-monitor --session \"type='signal',interface='org.freedesktop.Notifications'\" "
        "> /tmp/signals 2>&1 &'"
    )
    machine.sleep(2)
    # With the action of clicking, which is what lets a click bring its program forward.
    machine.succeed(
        desktop + "notify-send -a mail -t 0 -A default=Open \"New message 🎉\" \"Lunch at two? 🍕\" "
        ">/dev/null 2>&1 &'"
    )
    machine.succeed(
        desktop + "notify-send -a power -u critical -A default=Open \"Battery low\" \"Plug it in\" "
        ">/dev/null 2>&1 &'"
    )
    machine.sleep(3)
    machine.screenshot("notifications")
    machine.send_monitor_command("mouse_move 3000 -3000")
    machine.sleep(1)
    machine.send_monitor_command("mouse_move -60 40")
    machine.sleep(1)
    machine.send_monitor_command("mouse_button 1")
    machine.send_monitor_command("mouse_button 0")
    machine.sleep(2)
    machine.screenshot("one-closed")
    # The click was told to the program, with what lets it come forward, before the action.
    machine.wait_until_succeeds("grep -q ActivationToken /tmp/signals", timeout=20)
    machine.succeed("grep -q ActionInvoked /tmp/signals")

    # A player that starts a song is shown in the bar (that it goes when the player stops is
    # tried by the unit tests: each `busctl` is a player of its own).
    machine.sleep(5)
    machine.succeed(
        desktop + "busctl --user emit /org/mpris/MediaPlayer2 "
        "org.freedesktop.DBus.Properties PropertiesChanged \"sa{sv}as\" "
        "org.mpris.MediaPlayer2.Player 2 PlaybackStatus s Playing "
        "Metadata a{sv} 2 xesam:title s \"Bar song\" xesam:artist as 1 Band 0'"
    )
    machine.sleep(2)
    machine.screenshot("playing")

    # Other colors are worn at once by the bar and the windows, and by the next lock.
    machine.succeed(
        "su alice -c 'printf \"profile = \\\"latte\\\"\\n\" > ~/.config/sysdeck/config.toml'"
    )
    machine.sleep(3)
    machine.screenshot("latte")
    machine.send_key("meta_l-shift-x")
    machine.wait_until_succeeds(locker)
    machine.sleep(6)
    machine.screenshot("latte-locked")
    machine.send_chars("secret-of-alice\n")
    machine.wait_until_fails(locker)

    # Print drags out an area, with Shift the whole screen and with Super the focused window.
    shots = "/home/alice/Pictures/Screenshots"
    count = lambda n: machine.wait_until_succeeds(
        f"test $(ls {shots}/*.png 2>/dev/null | wc -l) -eq {n}", timeout=30
    )
    machine.send_key("shift-print")
    count(1)
    machine.sleep(2)
    machine.send_key("meta_l-print")
    count(2)
    machine.sleep(2)
    machine.send_key("print")
    machine.wait_until_succeeds("pgrep -u alice -f bin/sysdeck-shot", timeout=20)
    machine.sleep(3)
    machine.send_monitor_command("mouse_move -3000 -3000")
    machine.sleep(1)
    machine.send_monitor_command("mouse_move 150 100")
    machine.sleep(1)
    machine.send_monitor_command("mouse_button 1")
    machine.sleep(1)
    machine.send_monitor_command("mouse_move 200 150")
    machine.sleep(2)
    machine.screenshot("selecting")
    machine.send_monitor_command("mouse_button 0")
    count(3)
    machine.wait_until_fails("pgrep -u alice -f bin/sysdeck-shot", timeout=20)
    print(machine.succeed(f"cd {shots} && file *.png"))
    machine.succeed(f"su alice -c '{runtime} wl-paste --list-types' | grep -qx image/png")
    machine.succeed(f"su alice -c '{runtime} wl-paste' > /tmp/pasted.png && head -c 4 /tmp/pasted.png | grep -q PNG")
    machine.sleep(2)
    machine.screenshot("shot-saved")
    for number, name in enumerate(machine.succeed(f"ls -tr {shots}").split()):
        machine.succeed(f"cp {shots}/{name} /tmp/shot-{number}.png")
        machine.copy_from_machine(f"/tmp/shot-{number}.png", "")

    # The keyboard is back where it was once the area is chosen.
    machine.send_chars("touch /tmp/after-shot\n")
    machine.wait_for_file("/tmp/after-shot", timeout=20)

    # An X11 program finds a display, gets a window of ours and the keyboard.
    machine.send_chars("xdpyinfo > /tmp/xinfo\n")
    machine.wait_until_succeeds("grep -q dimensions /tmp/xinfo", timeout=30)
    machine.succeed(user + "show-environment | grep -q '^DISPLAY=:'")
    machine.send_chars("xterm >/tmp/xterm.log 2>&1 &\n")
    try:
        # By its command line: the program may be wrapped under another name.
        machine.wait_until_succeeds("pgrep -u alice -f '(^|/)xterm( |$)'", timeout=30)
    finally:
        print(machine.execute("cat /tmp/xterm.log; pgrep -u alice -af xterm")[1])
    machine.sleep(5)
    machine.send_chars("touch /tmp/in-xterm\n")
    machine.wait_for_file("/tmp/in-xterm", timeout=30)
    machine.screenshot("x11")
    machine.send_chars("exit\n")
    machine.wait_until_fails("pgrep -u alice -f '(^|/)xterm( |$)'", timeout=30)

    # What needs a password is asked for in a window of ours.
    machine.succeed("pgrep -u alice -f bin/sysdeck-polkit")
    machine.send_chars("pkexec touch /root/by-polkit\n")
    machine.sleep(4)
    machine.send_chars("not-it\n")
    machine.sleep(5)
    machine.screenshot("polkit")
    machine.fail("test -e /root/by-polkit")
    machine.send_chars("secret-of-alice\n")
    machine.wait_for_file("/root/by-polkit", timeout=30)
    machine.sleep(2)
    machine.screenshot("polkit-done")
    # The keyboard is back where it was.
    machine.send_chars("touch /tmp/after-polkit\n")
    machine.wait_for_file("/tmp/after-polkit", timeout=20)

    machine.send_key("meta_l-shift-x")
    machine.wait_until_succeeds(locker)
    machine.sleep(6)
    machine.send_chars("secret-of-alice\n")
    machine.wait_until_fails(locker)

    # logind can ask for the lock and is told of it; it cannot ask to unlock.
    machine.succeed(user + "is-active sysdeck-wm-sessiond.service")
    # Its unit is the template of `packaging/user` with the folder filled in, plus the drop-in of the
    # minutes, and what its sandbox does not allow has not killed it (a system call that is not allowed
    # ends the process with SIGSYS, and `Restart=` would start it again with nobody the wiser).
    sessiond = "sysdeck-wm-sessiond.service"
    # `systemctl cat` cannot go through `-M`, so as the user, in the bus of the user.
    unit = machine.succeed(
        "su alice -s /run/current-system/sw/bin/bash -c "
        "'XDG_RUNTIME_DIR=/run/user/$(id -u) systemctl --user cat " + sessiond + "'"
    )
    assert "/nix/store/" in unit and "/bin/sysdeck-sessiond" in unit and "@BINDIR@" not in unit, unit
    for line in ("NoNewPrivileges=true", "RestrictAddressFamilies=AF_UNIX", "MemoryDenyWriteExecute=true", "SystemCallFilter=@system-service", "ProtectSystem=strict", "ProtectHome=read-only", "PrivateTmp=true"):
        assert line in unit, (line, unit)
    environment = machine.succeed(user + "show -p Environment --value " + sessiond)
    assert "SYSDECK_SESSIOND_LOCK_MINUTES=10" in environment, environment
    pid = machine.succeed(user + "show -p MainPID --value " + sessiond).strip()
    assert pid not in ("", "0"), "sysdeck-sessiond is not running"
    fields = dict(
        line.split(":", 1) for line in machine.succeed(f"cat /proc/{pid}/status").splitlines() if ":" in line
    )
    assert fields["NoNewPrivs"].strip() == "1", fields
    assert int(fields["CapEff"].strip(), 16) == 0, fields
    assert fields["Seccomp"].strip() == "2", fields
    # It runs in a mount namespace of its own (the closed file system), not in the one of the machine,
    # and still locks, answers logind and sets what it must, as the rest of this test shows.
    assert machine.succeed(f"readlink /proc/{pid}/ns/mnt") != machine.succeed("readlink /proc/1/ns/mnt")
    restarts = machine.succeed(user + "show -p NRestarts --value " + sessiond).strip()
    assert restarts == "0", f"sysdeck-sessiond was restarted {restarts} times"
    session = machine.succeed(
        "loginctl list-sessions --no-legend | awk '$3 == \"alice\" && $4 == \"seat0\" {print $1}'"
    ).strip()
    hint = f"loginctl show-session {session} -p LockedHint --value"
    machine.succeed(hint + " | grep -qx no")
    machine.succeed(f"loginctl lock-session {session}")
    machine.wait_until_succeeds(hint + " | grep -qx yes")
    machine.succeed(f"loginctl unlock-session {session}")
    machine.sleep(5)
    machine.succeed(locker)
    machine.succeed(hint + " | grep -qx yes")
    machine.send_chars("secret-of-alice\n")
    machine.wait_until_succeeds(hint + " | grep -qx no")

    # One minute with nobody there locks it.
    machine.succeed(
        "su alice -c 'mkdir -p ~/.config/sysdeck && "
        "printf \"[session_power.mains]\\nlock_minutes = 1\\n\" > ~/.config/sysdeck/config.toml'"
    )
    machine.sleep(30)
    machine.fail(locker)
    machine.wait_until_succeeds(hint + " | grep -qx yes", timeout=120)
    machine.send_chars("secret-of-alice\n")
    machine.wait_until_succeeds(hint + " | grep -qx no")

    # Asking logind, being told and locking by idleness went through its filter of system calls.
    machine.succeed(user + "show -p NRestarts --value " + sessiond + " | grep -qx 0")
    # Nor did the closed file system of its unit refuse what it writes (it asks the compositor to dim
    # by a file in the runtime folder of the compositor: found by the line "the compositor was not
    # asked to dim: Read-only file system" in this test, which passed all the same).
    machine.fail("journalctl -t sysdeck-sessiond --no-pager | grep -i 'read-only file system'")
    machine.fail("journalctl --no-pager | grep -i 'not asked to dim'")

    machine.send_key("meta_l-shift-e")
    machine.wait_until_succeeds(greeter)
    machine.wait_until_fails(user + "is-active graphical-session.target")
    machine.sleep(10)
    machine.screenshot("again")
  '';
}
