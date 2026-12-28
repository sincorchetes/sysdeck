{ pkgs }:

# The indicators of the bar on the bare screen of a virtual machine (docs/design/bar-indicators.md):
# the bar with its icons, the list of windows the compositor writes, and recording asked for
# by the bar with the words of `record-request` (the screen, a window, a part, pausing, stopping),
# which the compositor reads, checks and does. Run it with:
#   nix build --impure --option build-dir ~/.cache/sysdeck-nix-build \
#     --expr 'import ./nix/tests/wm-indicators.nix { pkgs = import <nixpkgs> { }; }'
pkgs.testers.runNixOSTest {
  name = "sysdeck-wm-indicators";

  nodes.machine = { config, pkgs, ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck.wm.enable = true;
    environment.systemPackages = [ pkgs.foot pkgs.ffmpeg pkgs.pipewire ];
    users.users.alice = {
      isNormalUser = true;
      password = "[REDACTED:API key param]";
    };
    # What the sound indicator reads.
    services.pipewire = {
      enable = true;
      pulse.enable = true;
    };
    # A session of logind on the first console, as a login screen would make it.
    systemd.services.wm = {
      wantedBy = [ "multi-user.target" ];
      after = [ "systemd-user-sessions.service" "getty@tty1.service" ];
      conflicts = [ "getty@tty1.service" ];
      environment.XDG_SESSION_TYPE = "wayland";
      environment.XDG_CURRENT_DESKTOP = "sysdeck";
      environment.SYSDECK_WM_TERMINAL = "foot";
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
    recorder = "pgrep -u alice -f bin/sysdeck-record"
    folder = "/run/user/$(id -u alice)/sysdeck-wm/*"

    def alice(command):
        return as_alice.format(f"{runtime} {command}")

    def journal():
        print(machine.execute("journalctl --no-pager | grep -i 'sysdeck' | tail -n 60")[1])
        print(machine.execute(f"ls -la {folder}/")[1])
        print(machine.execute("ps -u alice -o pid,etime,args | grep -i 'record\\|bar\\|ffmpeg'")[1])

    def ask(words):
        """What the bar does: one of the words, written whole into the folder of the session."""
        # Written by root and given to the user, as a file of the user's own, so that the shell
        # has no quotes inside quotes; the compositor reads it as the user.
        machine.succeed(
            f"d=$(ls -d {folder}); printf %s '{words}' > $d/.asked && "
            "chown alice $d/.asked && chmod 600 $d/.asked && mv $d/.asked $d/record-request"
        )

    # A recording that a file asks for is confirmed on the screen (M2 of the security audit): any
    # program of the user can write that file. The box starts on "do not record".
    box = "pgrep -u alice -f bin/sysdeck-confirm"

    def box_is_there():
        machine.wait_until_succeeds(box, timeout=30)
        # The program is there before its box is drawn and has the keyboard.
        machine.sleep(8)

    def say_yes():
        box_is_there()
        machine.send_key("down")
        machine.send_key("ret")
        machine.wait_until_fails(box, timeout=30)

    def videos():
        return int(machine.succeed("ls /home/alice/Videos 2>/dev/null | grep -c mp4 || true").strip() or 0)

    try:
        machine.wait_until_succeeds("journalctl -t sysdeck-wm | grep -q listening", timeout=90)
        machine.wait_until_succeeds("pgrep -u alice -x foot", timeout=30)
        machine.wait_until_succeeds("pgrep -u alice -x sysdeck-bar", timeout=30)
    finally:
        journal()
    machine.sleep(5)
    machine.screenshot("bar")
    # Which fonts draw the glyphs of the indicators (the dot of recording is `f111`, the
    # speaker `f028`), and what the bar says on its own.
    print("dot:", machine.execute("fc-list ':charset=f111' family")[1])
    print("speaker:", machine.execute("fc-list ':charset=f028' family")[1])
    print(machine.execute("journalctl --no-pager -t sysdeck-bar | tail -n 30")[1])
    print(machine.execute(f"ls -la {folder}/")[1])

    # The compositor lists its windows for the bar: the identifier and the title of each, in a
    # file that only the user can read.
    try:
        machine.wait_until_succeeds(f"grep -q alice@machine {folder}/windows", timeout=30)
    finally:
        journal()
        print(machine.execute(f"cat -A {folder}/windows")[1])
    print(machine.succeed(f"cat -A {folder}/windows"))
    machine.succeed(f"test $(stat -c %a {folder}/windows) -eq 600")
    window_id = machine.succeed(f"head -n 1 {folder}/windows | cut -f1").strip()
    assert window_id and " " not in window_id, window_id

    # The screen, asked for as the menu asks: the recorder starts, says since when it records, and
    # the request is forgotten. Pausing and going on, and then stopping it.
    # Enter alone is no, and so is Escape: nothing is recorded, and the request is forgotten.
    for key in ["ret", "esc"]:
        ask("screen")
        box_is_there()
        machine.screenshot(f"asking-{key}")
        machine.fail(recorder)
        machine.send_key(key)
        machine.wait_until_fails(box, timeout=30)
        machine.sleep(2)
        machine.fail(recorder)
        machine.fail(f"ls {folder}/record-request")
    assert videos() == 0, videos()
    # One question at a time: a second request while the first waits makes no second box.
    ask("screen")
    box_is_there()
    ask("screen")
    machine.sleep(2)
    machine.succeed("test $(pgrep -u alice -f bin/sysdeck-confirm | wc -l) -eq 1")
    machine.send_key("down")
    machine.send_key("ret")
    machine.wait_until_fails(box, timeout=30)
    try:
        machine.wait_until_succeeds(recorder, timeout=30)
        machine.wait_until_succeeds(f"test -s {folder}/recording", timeout=30)
        machine.wait_until_fails(f"ls {folder}/record-request", timeout=30)
        machine.sleep(4)
        machine.screenshot("recording")
        # Asking to begin while it records is not another recording, and is not even asked about.
        ask("area")
        machine.sleep(3)
        machine.fail(box)
        machine.succeed("test $(pgrep -u alice -f bin/sysdeck-record | wc -l) -eq 1")
        ask("pause")
        machine.wait_until_succeeds(f"ls {folder}/record-pause", timeout=30)
        ask("pause")
        machine.wait_until_fails(f"ls {folder}/record-pause", timeout=30)
        machine.sleep(2)
    finally:
        journal()
    ask("stop")
    machine.wait_until_fails(recorder, timeout=60)
    machine.wait_until_fails(f"ls {folder}/recording", timeout=30)
    machine.sleep(2)
    assert videos() == 1, videos()
    shape = machine.succeed(
        "ffprobe -v error -select_streams v:0 -show_entries stream=codec_name,width,height "
        "-of csv=p=0 /home/alice/Videos/sysdeck-*.mp4"
    ).strip()
    print("the screen:", shape)
    assert shape.startswith("h264,"), shape

    # A window named by its identifier, with a second terminal so that it is not the whole screen.
    machine.send_key("meta_l-ret")
    machine.wait_until_succeeds("test $(pgrep -u alice -x foot | wc -l) -eq 2", timeout=30)
    machine.wait_until_succeeds(f"test $(wc -l < {folder}/windows) -eq 2", timeout=30)
    ask(f"window @{window_id}")
    say_yes()
    try:
        machine.wait_until_succeeds(recorder, timeout=30)
        machine.wait_until_succeeds("test $(ls /home/alice/Videos/*.mp4 | wc -l) -eq 2", timeout=30)
        machine.sleep(4)
    finally:
        journal()
    ask("stop")
    machine.wait_until_fails(recorder, timeout=60)
    machine.sleep(2)
    named = machine.succeed("ls -t /home/alice/Videos/sysdeck-*.mp4 | head -n 1").strip()
    size = machine.succeed(
        f"ffprobe -v error -select_streams v:0 -show_entries stream=width,height -of csv=p=0 {named}"
    ).strip()
    print("the window:", size)
    width, height = (int(side) for side in size.split(","))
    assert 100 < width < 1000 and 100 < height <= 800, size

    # A window that is not there, a screen that is not there and what is not a request start
    # nothing, and the request is forgotten all the same.
    for words in ["window @nothing-has-this-name", "screen @NO-SUCH-1", "screen; reboot", "window @"]:
        ask(words)
        machine.sleep(3)
        machine.fail(box)
        machine.fail(recorder)
        machine.fail(f"ls {folder}/record-request")

    # A screen named by the compositor's own list of screens.
    screen = machine.succeed(f"awk '$1 == \"monitor\" {{print $2; exit}}' {folder}/seen").strip()
    print("the screen:", screen)
    ask(f"screen @{screen}")
    say_yes()
    try:
        machine.wait_until_succeeds(recorder, timeout=30)
        machine.wait_until_succeeds("test $(ls /home/alice/Videos/*.mp4 | wc -l) -eq 3", timeout=30)
        machine.sleep(3)
    finally:
        journal()
    ask("stop")
    machine.wait_until_fails(recorder, timeout=60)
    machine.sleep(2)

    # A part of the screen: the compositor shows the screen to drag over, as with the key.
    ask("area")
    say_yes()
    machine.sleep(4)
    machine.screenshot("choosing-a-part")
    machine.send_key("esc")
    machine.sleep(2)
    machine.fail(recorder)
    machine.screenshot("end")
  '';
}
