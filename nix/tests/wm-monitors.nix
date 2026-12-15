{ pkgs }:

# `sysdeck-wm` with a second monitor plugged and unplugged while it runs: it goes to the right,
# with its bar and its lock, and nothing is lost when it leaves. Run it with:
#   nix build --impure --expr 'import ./nix/tests/wm-monitors.nix { pkgs = import <nixpkgs> { }; }'
pkgs.testers.runNixOSTest {
  name = "sysdeck-wm-monitors";

  nodes.machine = { config, pkgs, ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck.wm.enable = true;
    environment.systemPackages = [ pkgs.foot pkgs.wayland-utils pkgs.libnotify pkgs.file ];
    users.users.alice = {
      isNormalUser = true;
      password = "secret-of-alice";
    };
    # A session of logind on the first console, as a login screen would make it.
    systemd.services.wm = {
      wantedBy = [ "multi-user.target" ];
      after = [ "systemd-user-sessions.service" "getty@tty1.service" ];
      conflicts = [ "getty@tty1.service" ];
      environment.XDG_SESSION_TYPE = "wayland";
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
    virtualisation.memorySize = 2048;
    # The second one has another size than the first, so a window tells which it is on.
    boot.kernelParams = [ "video=Virtual-2:1024x768" ];
    virtualisation.qemu.options = [
      "-vga none -device virtio-gpu-pci,id=gpu0,max_outputs=2 -device virtio-mouse-pci"
    ];
  };

  testScript = ''
    import os

    wm = "pgrep -u alice -f bin/sysdeck-wm"
    locker = "pgrep -u alice -f bin/sysdeck-lock"
    second = "/sys/class/drm/card0-Virtual-2/"
    outputs = (
        "su alice -c 'XDG_RUNTIME_DIR=/run/user/$(id -u) WAYLAND_DISPLAY=wayland-1 "
        "wayland-info -i wl_output'"
    )

    def cable(state: str) -> None:
        machine.succeed(f"echo {state} > {second}status")
        # A real cable makes the kernel say the card changed; forcing a virtual one does not.
        machine.succeed("udevadm trigger --action=change --name-match=/dev/dri/card0")

    def plug(state: str) -> None:
        cable(state)
        wanted = "enabled" if state == "on" else "disabled"
        try:
            machine.wait_until_succeeds(f"grep -qx {wanted} {second}enabled", timeout=20)
        except Exception:
            print(machine.execute(f"head {second}status {second}enabled {second}modes")[1])
            raise
        machine.sleep(5)

    def look(name: str) -> None:
        machine.screenshot(name)
        out = os.environ.get("out", ".")
        machine.send_monitor_command(f"screendump {out}/{name}-second.ppm gpu0 1")
        machine.sleep(1)

    def columns(file: str) -> int:
        """The width of the terminal that has the keyboard."""
        machine.send_chars(f"stty size > /tmp/{file}\n")
        machine.wait_until_succeeds(f"grep -q ' ' /tmp/{file}", timeout=20)
        return int(machine.succeed(f"cat /tmp/{file}").split()[1])

    try:
        machine.wait_until_succeeds("journalctl -t sysdeck-wm | grep -q listening", timeout=90)
        machine.wait_until_succeeds("pgrep -u alice -x foot", timeout=30)
        machine.sleep(8)
        alone = columns("alone")

        # With nothing said the rate is the highest of the size in use; a rate chosen is kept.
        seen = "/run/user/$(id -u alice)/sysdeck-wm/wayland-1/seen"
        def in_use() -> tuple[str, int, list[int]]:
            lines = machine.succeed(f"cat {seen}").splitlines()
            start = next(i for i, l in enumerate(lines) if l.startswith("monitor Virtual-1 "))
            now = next(w for w in lines[start].split() if w.startswith("now="))[4:]
            size, rate = now.split("@")
            rest = lines[start + 1:]
            end = next((i for i, l in enumerate(rest) if l.startswith("monitor ")), len(rest))
            same = [int(l.split()[1].split("@")[1]) for l in rest[:end]
                    if l.split()[1].startswith(size + "@")]
            return size, int(rate), same
        size, rate, same = in_use()
        assert rate == max(same), f"{rate} is not the highest of {same}"
        lowest = min(same)
        if lowest != rate:
            machine.succeed(
                f"su alice -c 'mkdir -p ~/.config/sysdeck && "
                f"echo monitor Virtual-1 on size={size} rate={lowest} > ~/.config/sysdeck/monitors'"
            )
            machine.wait_until_succeeds(f"grep -q 'now={size}@{lowest}' {seen}", timeout=20)
            machine.sleep(3)
            machine.succeed("su alice -c 'rm ~/.config/sysdeck/monitors'")
            machine.wait_until_succeeds(f"grep -q 'now={size}@{rate}' {seen}", timeout=20)
            machine.sleep(3)

        # Super+Ctrl+plus makes things larger on this screen, and it is remembered.
        saved = "/home/alice/.config/sysdeck/monitors"
        for percent in [125, 150, 175, 200]:
            machine.send_key("meta_l-ctrl-equal")
            machine.wait_until_succeeds(f"grep -q 'Virtual-1 on .*scale={percent}' {saved}", timeout=20)
            machine.sleep(2)
        machine.sleep(3)
        large = columns("large")
        # About half: the width of a letter is rounded to whole pixels.
        assert alone * 2 / 5 < large < alone * 3 / 5, f"{large} is not half of {alone}"
        notify = (
            "su alice -c 'XDG_RUNTIME_DIR=/run/user/$(id -u) "
            "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus "
            "notify-send -t 4000 Twice \"as large\"'"
        )
        machine.succeed(notify)
        machine.sleep(2)
        machine.screenshot("scaled")
        # A picture of the screen has its pixels, whatever the scale.
        machine.send_key("shift-print")
        shots = "/home/alice/Pictures/Screenshots"
        machine.wait_until_succeeds(f"file {shots}/*.png | grep -q '1280 x 800'", timeout=30)
        machine.send_key("print")
        machine.sleep(4)
        machine.screenshot("scaled-choosing")
        machine.send_key("esc")
        machine.sleep(2)
        machine.send_key("meta_l-shift-x")
        machine.wait_until_succeeds(locker)
        machine.sleep(6)
        machine.screenshot("scaled-locked")
        machine.send_chars("secret-of-alice\n")
        machine.wait_until_fails(locker, timeout=30)
        machine.sleep(3)
        machine.send_key("meta_l-ctrl-0")
        machine.sleep(4)
        assert columns("automatic") == alone

        plug("on")
        look("plugged")
        assert machine.succeed(outputs).count("interface: 'wl_output'") == 2
        # Nothing moved: the terminal is still on the first one, as wide as it was.
        assert columns("kept") == alone

        # Workspace 2 is on the second screen: a terminal opened there is narrower.
        machine.send_key("meta_l-2")
        machine.send_key("meta_l-ret")
        machine.wait_until_succeeds("test $(pgrep -u alice -x foot | wc -l) -eq 2")
        machine.sleep(5)
        there = columns("there")
        assert there < alone, f"{there} >= {alone}"
        look("one-on-each")

        # The pointer takes the keyboard with it when it crosses. It started on the first one.
        machine.send_monitor_command("mouse_move 3000 0")
        machine.sleep(2)
        assert columns("crossed") == there
        machine.send_monitor_command("mouse_move -3000 0")
        machine.sleep(2)
        assert columns("left") == alone
        machine.send_monitor_command("mouse_move 3000 0")
        machine.sleep(2)
        assert columns("right") == there

        # Both are locked, and one password unlocks both.
        machine.send_key("meta_l-shift-x")
        machine.wait_until_succeeds(locker)
        machine.sleep(6)
        look("locked")
        machine.send_chars("secret-of-alice\n")
        machine.wait_until_fails(locker, timeout=30)
        machine.sleep(3)

        # Unplugged: its window stays in workspace 2, which the first screen can show.
        plug("off")
        look("unplugged")
        assert machine.succeed(outputs).count("interface: 'wl_output'") == 1
        machine.succeed("pgrep -u alice -f bin/sysdeck-bar")
        machine.succeed("pgrep -u alice -f bin/sysdeck-notifyd")
        assert columns("alone-again") == alone
        machine.send_key("meta_l-2")
        machine.sleep(2)
        assert columns("brought") == alone
        look("brought")

        # Plugged while locked: nothing of the windows shows there.
        machine.send_key("meta_l-shift-x")
        machine.wait_until_succeeds(locker)
        machine.sleep(4)
        plug("on")
        look("plugged-locked")
        machine.send_chars("secret-of-alice\n")
        machine.wait_until_fails(locker, timeout=30)
        machine.sleep(3)

        # And once more, from another console.
        machine.send_key("ctrl-alt-f2")
        machine.wait_until_succeeds("test $(fgconsole) -eq 2")
        cable("off")
        machine.sleep(3)
        machine.send_key("ctrl-alt-f1")
        machine.wait_until_succeeds("test $(fgconsole) -eq 1")
        machine.sleep(5)
        assert machine.succeed(outputs).count("interface: 'wl_output'") == 1
        look("back")

        # sysdeck lists both in its Display panel, and puts the second one on the left.
        plug("on")
        machine.send_chars("sysdeck\n")
        machine.sleep(4)
        # Display comes right after Session, which powers the machine off: a wrong count here
        # is not harmless.
        for _ in range(13):
            machine.send_key("down")
        machine.send_key("ret")
        machine.sleep(2)
        look("panel")
        # The rows are on, size, rate, scale, rotation and place: five down to reach the place.
        for key in ["down", "ret", "down", "down", "down", "down", "down", "right", "ret", "y"]:
            machine.send_key(key)
            machine.sleep(1)
        machine.sleep(3)
        look("trial")
        machine.send_key("y")
        machine.wait_until_succeeds(f"grep -q 'Virtual-2 on .*side=left' {saved}", timeout=20)
        machine.wait_until_succeeds(outputs + " | grep -q 'x: -1024'", timeout=20)
        machine.sleep(3)
        look("left")
        machine.send_key("q")
        machine.sleep(2)

        # The second screen mirrors the first, which is of another size: both are still driven,
        # the compositor lives and the mirror is not in the row of screens.
        machine.succeed(f"su alice -c 'echo monitor Virtual-2 on side=same > {saved}'")
        machine.wait_until_succeeds(outputs + " | grep -q 'x: -100000'", timeout=20)
        machine.sleep(5)
        assert machine.succeed(outputs).count("interface: 'wl_output'") == 2
        machine.succeed("pgrep -u alice -f bin/sysdeck-wm")
        look("mirror")
        machine.succeed(f"su alice -c 'echo monitor Virtual-2 on side=left > {saved}'")
        machine.wait_until_succeeds(outputs + " | grep -q 'x: -1024'", timeout=20)
        machine.sleep(3)

        # The key of the projector goes round the ways of using two screens: the same on both,
        # only the second, only the first, and each beside the other again.
        ways = [
            ("duplicate", "Virtual-2 on .*side=same", 2),
            ("second-only", "Virtual-1 off", 1),
            ("first-only", "Virtual-2 off", 1),
            ("extend", "Virtual-2 on", 2),
        ]
        for way, written, wanted in ways:
            machine.send_key("meta_l-o")
            machine.wait_until_succeeds(f"grep -q '{written}' {saved}", timeout=20)
            machine.sleep(5)
            assert machine.succeed(outputs).count("interface: 'wl_output'") == wanted, way
            machine.succeed("pgrep -u alice -f bin/sysdeck-wm")
            look(f"project-{way}")

        # A change on trial that nobody keeps is forgotten by the compositor itself.
        count = outputs + " | grep -c \"interface: 'wl_output'\""
        session = "/run/user/$(id -u alice)/sysdeck-wm/wayland-1"
        machine.succeed(f"su alice -c 'echo monitor Virtual-2 off > /tmp/t' && cp /tmp/t {session}/trial")
        machine.wait_until_succeeds(f"test $({count}) -eq 1", timeout=15)
        machine.wait_until_succeeds(f"test $({count}) -eq 2", timeout=40)

        # The first screen can be turned off while there is another, and comes back without it.
        machine.succeed(f"su alice -c 'echo monitor Virtual-1 off > {saved}'")
        machine.wait_until_succeeds(f"test $({count}) -eq 1", timeout=20)
        machine.succeed("grep -qx disabled /sys/class/drm/card0-Virtual-1/enabled")
        look("only-second")
        cable("off")
        machine.wait_until_succeeds("grep -qx enabled /sys/class/drm/card0-Virtual-1/enabled", timeout=20)
        machine.sleep(3)
        look("first-again")

        # The lock is about to come: a monitor with no backlight is drawn darker (the session
        # service asks with a file) until a key. A black veil of seven parts in ten leaves three
        # in ten of the light, whatever is on the screen.
        out = os.environ.get("out", ".")
        def light() -> int:
            machine.send_monitor_command(f"screendump {out}/dim.ppm gpu0 0")
            machine.sleep(2)
            data = open(f"{out}/dim.ppm", "rb").read()
            # `P6`, the size, the depth, and then the pixels.
            start = 0
            for _ in range(3):
                start = data.index(b"\n", start) + 1
            return sum(data[start:])
        def ask(request: int) -> None:
            # Copied whole, as `trial` is: a file made by root and given to alice afterwards
            # is closed before it is hers, and the compositor cannot read it then.
            machine.succeed(f"su alice -c 'echo {request} > /tmp/dim' && cp /tmp/dim {session}/dim")
        def ratio_is(low: float, high: float) -> None:
            for _ in range(10):
                if low < light() / bright < high:
                    return
                machine.sleep(1)
            raise Exception(f"the light is {light() / bright}, not between {low} and {high}")
        bright = light()
        assert bright > 0
        ask(1234)
        ratio_is(0.2, 0.4)
        machine.send_key("shift")
        ratio_is(0.9, 1.1)
        # The same request again, as every change in the folder brings: it is not obeyed twice.
        ask(1234)
        machine.sleep(3)
        ratio_is(0.9, 1.1)
        ask(1235)
        ratio_is(0.2, 0.4)
        machine.succeed(f"rm {session}/dim")
        ratio_is(0.9, 1.1)
        machine.succeed(wm)
    finally:
        print(machine.execute("journalctl -t sysdeck-wm --no-pager | tail -n 40")[1])
  '';
}
