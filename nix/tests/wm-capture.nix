{ pkgs }:

# Seeing the screen on the bare screen of a virtual machine (docs/design/screencast.md): the
# recorder started by its key, and the portal asked over D-Bus, with the window to choose and the
# stream of PipeWire. The card of the machine is the one of the test: whatever it can draw into.
# Run it with:
#   nix build --impure --expr 'import ./nix/tests/wm-capture.nix { pkgs = import <nixpkgs> { }; }'
pkgs.testers.runNixOSTest {
  name = "sysdeck-wm-capture";

  nodes.machine = { config, pkgs, ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck.wm.enable = true;
    environment.systemPackages = [ pkgs.foot pkgs.ffmpeg pkgs.pipewire ];
    users.users.alice = {
      isNormalUser = true;
      password = "secret-of-alice";
    };
    services.pipewire = {
      enable = true;
      # What a recorder asks for sound through: the monitor of the output by default.
      pulse.enable = true;
    };
    # A session of logind on the first console, as a login screen would make it.
    systemd.services.wm = {
      wantedBy = [ "multi-user.target" ];
      after = [ "systemd-user-sessions.service" "getty@tty1.service" ];
      conflicts = [ "getty@tty1.service" ];
      environment.XDG_SESSION_TYPE = "wayland";
      environment.XDG_CURRENT_DESKTOP = "sysdeck";
      # A plain terminal: this test is of the capture.
      environment.SYSDECK_WM_TERMINAL = "foot";
      # The portal gets its pictures through the channel of pixels, as it must on NVIDIA, where
      # the buffer of the card cannot be read; the recorder, which has no channel, does not.
      environment.SYSDECK_CAPTURE_REMOTE = "1";
      path = [ config.system.path ];
      serviceConfig = {
        User = "alice";
        PAMName = "login";
        WorkingDirectory = "/home/alice";
        TTYPath = "/dev/tty1";
        TTYReset = true;
        StandardInput = "tty-fail";
        StandardOutput = "journal";
        StandardError = "journal";
        ExecStartPre = "+${pkgs.kbd}/bin/chvt 1";
        ExecStart = "${config.system.path}/bin/sysdeck-wm foot";
      };
    };
    hardware.graphics.enable = true;
    fonts.packages = [ pkgs.dejavu_fonts ];
    virtualisation.memorySize = 3072;
    virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci -device virtio-mouse-pci" ];
  };

  testScript = ''
    as_alice = "su alice -c '{}'"
    runtime = "XDG_RUNTIME_DIR=/run/user/$(id -u alice)"
    portal = "pgrep -u alice -f bin/xdg-desktop-portal-sysdeck"
    recorder = "pgrep -u alice -f bin/sysdeck-record"

    def alice(command):
        return as_alice.format(f"{runtime} {command}")

    def journal():
        print(machine.execute("journalctl --no-pager | grep -i 'sysdeck\\|portal' | tail -n 60")[1])
        print(machine.execute("ls -l /dev/dri")[1])
        print(machine.execute("ls -la /run/user/$(id -u alice)/sysdeck-wm/*/")[1])
        print(machine.execute("ps -u alice -o pid,etime,args | grep -i 'record\\|shot\\|ffmpeg'")[1])

    try:
        machine.wait_until_succeeds("journalctl -t sysdeck-wm | grep -q listening", timeout=90)
        machine.wait_until_succeeds("pgrep -u alice -x foot", timeout=30)
        # The compositor starts the portal, which takes its name on the bus of the session.
        machine.wait_until_succeeds(portal, timeout=30)
        machine.wait_until_succeeds(
            alice(
                "busctl --user list | "
                "grep -q org.freedesktop.impl.portal.desktop.sysdeck"
            ),
            timeout=30,
        )
    finally:
        journal()
    machine.sleep(5)
    machine.screenshot("start")

    # The recorder: Ctrl+Print starts it, the same key stops it, and what it keeps is a video of
    # the screen and not of nothing.
    machine.send_key("ctrl-print")
    try:
        machine.wait_until_succeeds(recorder, timeout=30)
        machine.wait_until_succeeds("ls /home/alice/Videos/sysdeck-*.mp4", timeout=30)
        # The compositor says that the screen is seen, which the bar shows.
        machine.wait_until_succeeds(
            "ls /run/user/$(id -u alice)/sysdeck-wm/*/capture", timeout=30
        )
        machine.sleep(5)
        # Pausing: the key says so with a file, the recording stops being written, and the same
        # key goes on with it.
        machine.send_key("ctrl-pause")
        machine.wait_until_succeeds("ls /run/user/$(id -u alice)/sysdeck-wm/*/record-pause", timeout=30)
        machine.sleep(4)
        machine.send_key("ctrl-pause")
        machine.wait_until_fails("ls /run/user/$(id -u alice)/sysdeck-wm/*/record-pause", timeout=30)
        machine.sleep(4)
    finally:
        journal()
    machine.send_key("ctrl-print")
    machine.wait_until_fails(recorder, timeout=60)
    # The compositor sees the connection of the recorder go before the next key is taken.
    machine.sleep(2)
    # One video, with no piece of it left beside it; shorter than the time it took, which
    # had the pause in it (13 seconds or so, of which 4 were not recorded).
    machine.fail("ls -a /home/alice/Videos | grep -q part")
    paused_length = float(
        machine.succeed(
            "ffprobe -v error -show_entries format=duration -of csv=p=0 /home/alice/Videos/sysdeck-*.mp4"
        )
    )
    print("the length with a pause:", paused_length)
    assert paused_length < 12.0, paused_length
    # And that it is not any more.
    machine.wait_until_fails("ls /run/user/$(id -u alice)/sysdeck-wm/*/capture", timeout=30)
    video = machine.succeed("ls /home/alice/Videos/sysdeck-*.mp4").strip()
    shape = machine.succeed(
        f"ffprobe -v error -select_streams v:0 -show_entries stream=codec_name,width,height "
        f"-of csv=p=0 {video}"
    ).strip()
    print("the video:", shape)
    assert shape.startswith("h264,"), shape
    # What was drawn into the buffer of the card is what the screen shows: not zeros.
    first = machine.succeed(
        f"ffmpeg -v error -i {video} -frames:v 1 -f rawvideo -pix_fmt rgb24 - | tr -d '\\000' | wc -c"
    )
    assert int(first) > 1000, first
    # Nothing is left to say that it still records.
    machine.fail("ls /run/user/$(id -u alice)/sysdeck-wm/*/record-stop")

    # With Shift, the sound too: what the machine plays, by default, which here is the monitor of
    # an output that plays nowhere. The video has a track of sound besides the one of pictures.
    # Something is played to the output by default before it starts, so that there is an output
    # and what is recorded of it is not silence.
    machine.execute(
        alice(
            "ffmpeg -loglevel error -re -f lavfi -i \"sine=frequency=440:duration=20\" "
            "-f pulse sysdeck-test-tone > /tmp/tone.log 2>&1 &"
        )
    )
    machine.sleep(3)
    machine.send_key("ctrl-shift-print")
    try:
        machine.wait_until_succeeds(recorder, timeout=30)
        machine.wait_until_succeeds("test $(ls /home/alice/Videos/sysdeck-*.mp4 | wc -l) -eq 2", timeout=30)
        machine.sleep(6)
    finally:
        print(machine.execute("cat /tmp/tone.log")[1])
        journal()
    machine.send_key("ctrl-print")
    machine.wait_until_fails(recorder, timeout=60)
    # The compositor sees the connection of the recorder go before the next key is taken.
    machine.sleep(2)
    loud = machine.succeed("ls -t /home/alice/Videos/sysdeck-*.mp4 | head -n 1").strip()
    tracks = machine.succeed(
        f"ffprobe -v error -show_entries stream=codec_type,codec_name -of csv=p=0 {loud}"
    )
    print("the tracks:", tracks)
    assert "aac,audio" in tracks and "h264,video" in tracks, tracks
    # And the track is what was played, not silence: a tone of that loudness is far above -60 dB.
    levels = machine.succeed(f"ffmpeg -hide_banner -i {loud} -vn -af volumedetect -f null - 2>&1")
    print(levels)
    mean = float(levels.split("mean_volume:")[1].split("dB")[0])
    assert mean > -50.0, mean

    # A part of the screen: Ctrl+Super+Print (Alt, nested) shows the screen to drag over, the part dragged is
    # what is recorded, and the same key as before stops it.
    machine.send_key("ctrl-meta_l-print")
    machine.sleep(4)
    machine.screenshot("dragging")
    # The pointer of the virtual machine does not always reach the window that waits for the drag
    # the first time (it is only a machine's mouse), so the drag is tried again if nothing started.
    for attempt in range(3):
        machine.send_monitor_command("mouse_move -3000 -3000")
        machine.send_monitor_command("mouse_move 100 100")
        machine.sleep(1)
        machine.send_monitor_command("mouse_button 1")
        machine.send_monitor_command("mouse_move 300 200")
        machine.sleep(1)
        machine.send_monitor_command("mouse_button 0")
        machine.sleep(3)
        if machine.execute(recorder)[0] == 0:
            break
        print(f"the drag {attempt} started nothing")
    try:
        machine.wait_until_succeeds(recorder, timeout=30)
        machine.wait_until_succeeds("test $(ls /home/alice/Videos/sysdeck-*.mp4 | wc -l) -eq 3", timeout=30)
        machine.sleep(4)
    finally:
        journal()
    machine.send_key("ctrl-print")
    machine.wait_until_fails(recorder, timeout=60)
    # The compositor sees the connection of the recorder go before the next key is taken.
    machine.sleep(2)
    part = machine.succeed("ls -t /home/alice/Videos/sysdeck-*.mp4 | head -n 1").strip()
    size = machine.succeed(
        f"ffprobe -v error -select_streams v:0 -show_entries stream=width,height -of csv=p=0 {part}"
    ).strip()
    print("the part:", size)
    width, height = (int(side) for side in size.split(","))
    # Smaller than the screen, and more than a click.
    assert 20 < width < 1280 and 20 < height < 800, size

    # A window: Super+r (Alt, nested) records the one that has the focus and nothing around it,
    # and the same key stops it. With a second terminal the window is not the whole screen.
    machine.send_key("meta_l-ret")
    machine.wait_until_succeeds("test $(pgrep -u alice -x foot | wc -l) -eq 2", timeout=30)
    # The pointer over the window, which the recording draws on it.
    machine.send_monitor_command("mouse_move 100 100")
    machine.sleep(4)
    machine.send_key("meta_l-r")
    try:
        machine.wait_until_succeeds(recorder, timeout=30)
        machine.wait_until_succeeds("test $(ls /home/alice/Videos/sysdeck-*.mp4 | wc -l) -eq 4", timeout=30)
        machine.sleep(4)
        # A third terminal makes the one recorded smaller: the recording goes on.
        machine.send_key("meta_l-ret")
        machine.wait_until_succeeds("test $(pgrep -u alice -x foot | wc -l) -eq 3", timeout=30)
        machine.sleep(4)
        machine.succeed(recorder)
    finally:
        journal()
    machine.send_key("meta_l-r")
    machine.wait_until_fails(recorder, timeout=60)
    # The compositor sees the connection of the recorder go before the next key is taken.
    machine.sleep(2)
    window = machine.succeed("ls -t /home/alice/Videos/sysdeck-*.mp4 | head -n 1").strip()
    size = machine.succeed(
        f"ffprobe -v error -select_streams v:0 -show_entries stream=width,height -of csv=p=0 {window}"
    ).strip()
    print("the window:", size)
    width, height = (int(side) for side in size.split(","))
    # The size of the window, which is not that of the screen, and what it shows is not empty.
    assert 100 < width < 1000 and 100 < height <= 800, size
    drawn = machine.succeed(
        f"ffmpeg -v error -i {window} -frames:v 1 -f rawvideo -pix_fmt rgb24 - | tr -d '\\000' | wc -c"
    )
    assert int(drawn) > 1000, drawn

    # The portal, as `xdg-desktop-portal` asks it: a session, what it wants, and the start,
    # which waits for the user to choose in the window of ours.
    request = "/org/freedesktop/portal/desktop/request/test/1"
    session = "/org/freedesktop/portal/desktop/session/test/1"
    name = "org.freedesktop.impl.portal.desktop.sysdeck"
    cast = "org.freedesktop.impl.portal.ScreenCast"
    call = f"busctl --user call {name} /org/freedesktop/portal/desktop {cast}"
    machine.succeed(alice(f"{call} CreateSession 'oosa{{sv}}' {request} {session} test.app 0")).startswith("ua{sv} 0")
    machine.succeed(alice(f"{call} SelectSources 'oosa{{sv}}' {request}2 {session} test.app 0"))
    machine.execute(
        alice(f"{call} Start 'oossa{{sv}}' {request}3 {session} test.app \"\" 0 > /tmp/started 2>&1 &")
    )
    # The window to choose is there, over everything. Nothing waits in it until the user points
    # at one: an Enter by itself shares nothing, and `1` and then Enter share the first screen.
    machine.sleep(5)
    machine.screenshot("choosing")
    machine.send_key("ret")
    machine.sleep(2)
    machine.fail("grep -q streams /tmp/started")
    machine.send_key("1")
    machine.send_key("ret")
    try:
        machine.wait_until_succeeds("grep -q streams /tmp/started", timeout=60)
    finally:
        print(machine.execute("cat /tmp/started")[1])
        journal()
    started = machine.succeed("cat /tmp/started")
    assert started.startswith("ua{sv} 0 "), started
    # A node of PipeWire that programs can read, as the portal said.
    machine.succeed(alice("pw-dump | grep -q sysdeck-screen"))
    machine.fail("journalctl --no-pager | grep -i 'pixels of a picture were not given'")
    machine.screenshot("shared")

    # A screenshot, as the frontend asks for it: the same window asks which screen, and what
    # comes back is the address of a PNG among the pictures of the user.
    shot = "org.freedesktop.impl.portal.Screenshot"
    machine.execute(
        alice(
            f"busctl --user call {name} /org/freedesktop/portal/desktop {shot} Screenshot "
            f"'ossa{{sv}}' {request}4 test.app \"\" 0 > /tmp/shot 2>&1 &"
        )
    )
    machine.sleep(5)
    machine.screenshot("choosing-picture")
    machine.send_key("1")
    machine.send_key("ret")
    try:
        machine.wait_until_succeeds("grep -q uri /tmp/shot", timeout=60)
    finally:
        print(machine.execute("cat /tmp/shot")[1])
        journal()
    taken = machine.succeed("cat /tmp/shot")
    assert taken.startswith("ua{sv} 0 "), taken
    path = machine.succeed("grep -o 'file://[^\"]*' /tmp/shot").strip()[len("file://"):]
    assert path.startswith("/home/alice/Pictures/Screenshots/screenshot-"), path
    machine.succeed(f"od -An -c -N 8 {path} | grep -q 'P   N   G'")
    machine.succeed(f"test $(stat -c %s {path}) -gt 1000")

    # Closing the session ends the stream.
    machine.succeed(alice(f"busctl --user call {name} {session} org.freedesktop.impl.portal.Session Close"))
    machine.wait_until_fails(alice("pw-dump | grep -q sysdeck-screen"), timeout=30)

    # A window, through the portal: the program says it may be a screen or a window, the list
    # has the screen first and then the windows, and the second item is a window.
    other = "/org/freedesktop/portal/desktop/session/test/2"
    machine.succeed(alice(f"{call} CreateSession 'oosa{{sv}}' {request}4 {other} test.app 0"))
    machine.succeed(alice(f"{call} SelectSources 'oosa{{sv}}' {request}5 {other} test.app 1 types u 3"))
    machine.execute(
        alice(f"{call} Start 'oossa{{sv}}' {request}6 {other} test.app \"\" 0 > /tmp/started2 2>&1 &")
    )
    machine.sleep(5)
    machine.screenshot("choosing-a-window")
    machine.send_key("2")
    machine.send_key("ret")
    try:
        machine.wait_until_succeeds("grep -q streams /tmp/started2", timeout=60)
    finally:
        print(machine.execute("cat /tmp/started2")[1])
        journal()
    # `source_type` 2 is a window.
    machine.succeed("grep -q 'source_type\" u 2' /tmp/started2")
    machine.succeed(alice("pw-dump | grep -q sysdeck-screen"))
    machine.succeed(alice(f"busctl --user call {name} {other} org.freedesktop.impl.portal.Session Close"))
    machine.wait_until_fails(alice("pw-dump | grep -q sysdeck-screen"), timeout=30)

    # Several at once: the program says it may be many, the user marks the screen and a window
    # with Space, and Enter shares both, each with a node of PipeWire of its own.
    many = "/org/freedesktop/portal/desktop/session/test/3"
    machine.succeed(alice(f"{call} CreateSession 'oosa{{sv}}' {request}7 {many} test.app 0"))
    machine.succeed(
        alice(f"{call} SelectSources 'oosa{{sv}}' {request}8 {many} test.app 2 types u 3 multiple b true")
    )
    machine.execute(
        alice(f"{call} Start 'oossa{{sv}}' {request}9 {many} test.app \"\" 0 > /tmp/started3 2>&1 &")
    )
    machine.sleep(5)
    machine.screenshot("choosing-several")
    machine.send_key("1")
    machine.send_key("spc")
    machine.send_key("2")
    machine.send_key("spc")
    machine.send_key("ret")
    try:
        machine.wait_until_succeeds("grep -q streams /tmp/started3", timeout=60)
    finally:
        print(machine.execute("cat /tmp/started3")[1])
        journal()
    # Two streams, a screen and a window.
    machine.succeed("grep -q 'a(ua{sv}) 2 ' /tmp/started3")
    machine.succeed("grep -q 'source_type\" u 1' /tmp/started3")
    machine.succeed("grep -q 'source_type\" u 2' /tmp/started3")
    machine.succeed(alice("pw-dump | grep -q sysdeck-screen"))
    machine.succeed(alice(f"busctl --user call {name} {many} org.freedesktop.impl.portal.Session Close"))
    machine.wait_until_fails(alice("pw-dump | grep -q sysdeck-screen"), timeout=30)

    # The list of windows goes on growing once the portal is running (the capturer holds the list
    # of the toolkit for as long as it lives; dropped, it would ask the compositor to stop). A
    # terminal opened now, long after the portal started, is on the list: it is the last item,
    # after the screen and the windows there were.
    windows = int(machine.succeed("pgrep -u alice -x foot | wc -l"))
    machine.send_key("meta_l-ret")
    machine.wait_until_succeeds(f"test $(pgrep -u alice -x foot | wc -l) -eq {windows + 1}", timeout=30)
    machine.sleep(8)
    later = "/org/freedesktop/portal/desktop/session/test/4"
    machine.succeed(alice(f"{call} CreateSession 'oosa{{sv}}' {request}10 {later} test.app 0"))
    machine.succeed(alice(f"{call} SelectSources 'oosa{{sv}}' {request}11 {later} test.app 1 types u 3"))
    machine.execute(
        alice(f"{call} Start 'oossa{{sv}}' {request}12 {later} test.app \"\" 0 > /tmp/started4 2>&1 &")
    )
    machine.sleep(5)
    machine.screenshot("choosing-the-new-window")
    machine.send_key(str(windows + 2))
    machine.send_key("ret")
    try:
        machine.wait_until_succeeds("grep -q streams /tmp/started4", timeout=60)
    finally:
        print(machine.execute("cat /tmp/started4")[1])
        journal()
    machine.succeed("grep -q 'source_type\" u 2' /tmp/started4")
    machine.succeed(alice(f"busctl --user call {name} {later} org.freedesktop.impl.portal.Session Close"))
    machine.wait_until_fails(alice("pw-dump | grep -q sysdeck-screen"), timeout=30)
  '';
}
