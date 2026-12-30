{ pkgs, window ? "sysdeck-window", compositor ? "cage", extraScript ? "", outputs ? 1, kernelParams ? [ ] }:

# Boots NixOS with the login manager of sysdeck in a virtual machine, types a user and a
# password on its screen and checks that the session starts as that user and that the screen
# comes back when it ends. With the real PAM and as root, it also checks what
# `docs/design/security-audit.md` could not see otherwise: root is refused the same way whatever
# its password (M16), what a session says is the user's in the journal (M14), and a session that
# is ended from outside, or that outlives the login manager, is closed in PAM (M15). Run it with:
#   nix build --impure --expr 'import ./nix/tests/login.nix { pkgs = import <nixpkgs> { }; }'
# `window` is the program that draws the greeter: `login-software.nix` runs it all with `sysdeck-softwindow`.
# `compositor` is the one that shows it: `login-kiosk.nix` runs it all with `sysdeck-kiosk`, which also checks
# what the kiosk adds (the limits of its unit, what the greeter was and was not given, the change of console).
let
  # A session that only writes down who runs it, and says one line where a session says what goes
  # wrong.
  marker = pkgs.writeShellScript "marker-session" ''
    id -un > /tmp/session-user
    echo line-of-the-session >&2
    exec sleep 1000
  '';
  session = pkgs.runCommand "marker-wayland-session" { passthru.providedSessions = [ "marker" ]; } ''
    mkdir -p $out/share/wayland-sessions
    printf '[Desktop Entry]\nName=Marker\nType=Application\nExec=${marker}\n' \
      > $out/share/wayland-sessions/marker.desktop
  '';
in
pkgs.testers.runNixOSTest {
  name = if compositor == "sysdeck-kiosk" then "sysdeck-login-kiosk"
    else if window == "sysdeck-window" then "sysdeck-login" else "sysdeck-login-${window}";
  # Reading the screen is how the test sees that the text of the greeter was drawn.
  enableOCR = window == "sysdeck-softwindow";

  nodes.machine = {
    imports = [ ../module.nix ];
    programs.sysdeck.login.enable = true;
    programs.sysdeck.login.window = window;
    programs.sysdeck.login.compositor = compositor;
    services.displayManager.sessionPackages = [ session ];
    users.users.alice = {
      isNormalUser = true;
      password = "secret-of-alice";
      # A group besides her own, so that a session that dropped to her uid without her groups shows.
      extraGroups = [ "marker-group" ];
    };
    users.groups.marker-group = { };
    virtualisation.memorySize = 2048;
    boot.kernelParams = kernelParams;
    virtualisation.qemu.options = [
      "-vga none -device virtio-gpu-pci${pkgs.lib.optionalString (outputs > 1) ",max_outputs=${toString outputs}"}"
    ];
  };

  testScript = ''
    greeter = "pgrep -u sysdeck-greeter -x sysdeck-greeter"

    machine.wait_for_unit("sysdeck-entryd.service")
    machine.wait_until_succeeds(greeter)
    machine.sleep(10)
    machine.screenshot("greeter")
    ${pkgs.lib.optionalString (window == "sysdeck-softwindow") ''
      # The greeter is drawn by the program that draws with the CPU and not by the one that uses the
      # GPU (the name of a process is cut at fifteen letters, so it is looked for by its command),
      # and what it shows is text that can be read.
      machine.succeed("pgrep -u sysdeck-greeter -f sysdeck-softwindow")
      machine.fail("pgrep -x sysdeck-window")
      machine.wait_for_text("(?i)user|login|name")
    ''}

    # The sandbox of the login screen (`packaging/login/units`, the same lines in the module): the process
    # of the greeter has no capability and cannot get one, and what the sandbox does not allow has not
    # killed it (a unit that is not restarted, `Restart=no`, would just be gone, and the text console
    # would be back: it is still there).
    pid = machine.succeed(greeter).split()[0]
    fields = dict(
        line.split(":", 1) for line in machine.succeed(f"cat /proc/{pid}/status").splitlines() if ":" in line
    )
    assert fields["NoNewPrivs"].strip() == "1", fields
    assert int(fields["CapEff"].strip(), 16) == 0, fields
    assert int(fields["CapBnd"].strip(), 16) == 0, fields
    # The filter of system calls is on (2 is a filter) and says EPERM, it does not kill.
    assert fields["Seccomp"].strip() == "2", fields
    # `systemctl show` says the number of EPERM, which is 1.
    errno = machine.succeed("systemctl show sysdeck-greeter.service -p SystemCallErrorNumber")
    assert errno.strip() == "SystemCallErrorNumber=1", errno
    unit = machine.succeed("systemctl show sysdeck-greeter.service -p UMask -p RestrictNamespaces -p LockPersonality -p ProtectKernelModules -p RestrictAddressFamilies")
    for wanted in ("UMask=0077", "RestrictNamespaces=yes", "LockPersonality=yes", "ProtectKernelModules=yes", "AF_NETLINK"):
        assert wanted in unit, (wanted, unit)
    unit = machine.succeed("systemctl show sysdeck-greeter.service -p ProtectSystem -p PrivateTmp -p ProtectProc -p ProtectKernelTunables -p ProtectControlGroups -p ReadWritePaths")
    for wanted in ("ProtectSystem=strict", "PrivateTmp=yes", "ProtectProc=invisible", "ProtectKernelTunables=yes", "ProtectControlGroups=yes", "ReadWritePaths=/run/user"):
        assert wanted in unit, (wanted, unit)
    # What the file system looks like from inside the process of the greeter: its state and the runtime
    # directory, where its compositor makes the Wayland socket, are writable; the system is not, and
    # /tmp is its own.
    uid = machine.succeed("id -u sysdeck-greeter").strip()
    ${pkgs.lib.optionalString (compositor == "cage") ''
      machine.succeed(f"ls /run/user/{uid} | grep -q wayland")
    ''}
    machine.succeed("touch /tmp/host-marker")
    inside = f"nsenter -t {pid} -m -- "
    machine.succeed(inside + "touch /var/lib/sysdeck-greeter/.probe")
    machine.succeed(inside + f"touch /run/user/{uid}/.probe")
    machine.fail(inside + "touch /etc/.probe")
    # /run is read-only too, which the unit has to say by hand (`ReadOnlyPaths=/run`): with the
    # options that hide the settings of the kernel, systemd would leave it writable.
    machine.fail(inside + "touch /run/.probe")
    machine.fail(inside + "touch /run/systemd/.probe")
    machine.fail(inside + "touch /var/.probe")
    machine.fail(inside + "test -e /tmp/host-marker")
    machine.succeed("systemctl is-active sysdeck-greeter.service")
    machine.fail("journalctl -u sysdeck-greeter.service -b | grep -E 'SIGSYS|code=killed|status=31'")
    # A call that the filter refused is an error in the journal, not a death: the test says them (it
    # does not fail on them, a program may try a call and go without) so that they can be read.
    print(machine.succeed("journalctl -u sysdeck-greeter.service -b | grep -iE 'not permitted|EPERM' || echo 'no call was refused'"))

    # The login screen offers no X server: its compositor was built with none, so nothing listens
    # where X programs connect (the socket with no file is one that every user of the machine
    # can reach), and the window looks for no clipboard.
    def no_x_server():
        machine.fail("grep -a X11-unix /proc/net/unix")
        machine.fail("pgrep -x Xwayland")
        machine.fail("journalctl -b --no-pager | grep -i 'Starting Xwayland'")
        machine.fail("journalctl -b --no-pager | grep 'there is no clipboard'")

    no_x_server()

    ${extraScript}

    def lines(words):
        return int(machine.succeed(f"journalctl -b --no-pager | grep -c '{words}' || true"))

    def refused(user, password):
        """Types a user and a password that are not let in. Says how long the answer took, from the
        password on, and the line of the journal that says it."""
        words = f"login of .{user}.: refused"
        before = lines(words)
        machine.send_chars(user + "\n")
        machine.sleep(3)
        start = float(machine.succeed("date +%s.%N"))
        machine.send_chars(password + "\n")
        machine.wait_until_succeeds(f"test $(journalctl -b --no-pager | grep -c '{words}') -gt {before}", timeout=30)
        line = machine.succeed(f"journalctl -b -o short-unix --no-pager | grep '{words}' | tail -1")
        machine.sleep(3)
        return float(line.split()[0]) - start, line.split(": ", 1)[1].strip()

    def log_in():
        machine.succeed("rm -f /tmp/session-user")
        machine.send_chars("alice\n")
        machine.sleep(3)
        machine.send_chars("secret-of-alice\n")
        machine.sleep(5)
        machine.screenshot("sessions")
        machine.send_chars("\n")
        machine.wait_for_file("/tmp/session-user")
        assert machine.succeed("cat /tmp/session-user").strip() == "alice"
        machine.wait_until_succeeds("loginctl list-sessions --no-legend | grep -w alice | grep -qw seat0")

    def session_of_alice():
        return machine.succeed("loginctl list-sessions --no-legend | grep -w alice | grep -w seat0").split()[0]

    def greeter_is_back():
        machine.wait_until_succeeds(greeter)
        machine.sleep(10)

    CLOSED = "pam_unix(sysdeck-entry:session): session closed for user alice"

    # Root is not let in, and the screen cannot be used to find its password (M16): a right one
    # and a wrong one are refused at the same step, with the same code of PAM, which is the one
    # of a wrong password of anybody, and after the delay of a failure. What the screen is told
    # comes from that code alone (`Refusal::event`). The two passwords are as long as each
    # other, since typing them is in the time that is measured.
    machine.succeed("echo 'root:secret-of-root' | chpasswd")
    wrong, wrong_line = refused("root", "eecret-of-root")
    right, right_line = refused("root", "secret-of-root")
    other, other_line = refused("alice", "wrong-of-alice")
    print(f"root with a wrong password: {wrong:.2f} s, with the right one: {right:.2f} s, alice with a wrong one: {other:.2f} s")
    told = 'login of "root": refused at authentication (PAM code 7)'
    assert wrong_line == told and right_line == told, (wrong_line, right_line)
    assert other_line == 'login of "alice": refused at authentication (PAM code 7)', other_line
    # The delay of a failure is 2 s, which PAM makes longer or shorter by up to a quarter.
    for seconds in (wrong, right, other):
        assert 1.4 < seconds < 4.0, (wrong, right, other)
    machine.fail("loginctl list-sessions --no-legend | grep -w root")

    # Guessing is slowed down, and nobody is locked out (L9). Those three were one conversation,
    # which ended with nobody logged in: the worker says so with a number of its own, which the
    # supervisor does not take for a failure of the worker. After two such conversations the next
    # ones wait before they are served, longer each time; nine more wrong passwords are three
    # more conversations.
    WAITING = "ended with nobody logged in: waiting"
    machine.succeed("journalctl -b --no-pager | grep -q 'the connection ended with nobody logged in'")
    machine.fail("journalctl -b --no-pager | grep 'the worker ended with'")
    assert lines(WAITING) == 0
    for _ in range(9):
        seconds, line = refused("alice", "wrong-of-alice")
        assert line == 'login of "alice": refused at authentication (PAM code 7)', line
    assert lines(WAITING) >= 1, "no conversation was made to wait"
    machine.fail("journalctl -b --no-pager | grep 'the worker ended with'")
    print(machine.succeed(f"journalctl -b --no-pager | grep '{WAITING}'"))
    # The longest of those waits is over, and the right password still lets alice in: no account
    # was locked. A login that works forgets the ones that did not.
    machine.sleep(12)
    waited = lines(WAITING)

    log_in()

    # What the session says goes to the journal as the user's, in a stream of its own, and not
    # as a line of the login manager, which is root's (M14).
    uid = machine.succeed("id -u alice").strip()
    machine.wait_until_succeeds(f"journalctl -b _UID={uid} _TRANSPORT=stdout -o cat --no-pager | grep -qx line-of-the-session")
    entry = machine.succeed(f"journalctl -b _UID={uid} _TRANSPORT=stdout -o json --no-pager | grep line-of-the-session")
    assert "marker-session" in entry, entry
    machine.fail("journalctl -b _UID=0 --no-pager | grep line-of-the-session")
    machine.fail("journalctl -b -u sysdeck-entryd.service --no-pager | grep line-of-the-session")
    marker = machine.succeed("pgrep -u alice -x sleep").split()[0]
    for descriptor in (1, 2):
        assert machine.succeed(f"readlink /proc/{marker}/fd/{descriptor}").startswith("socket:")
    # What `sysdeck-session-exec` promises before it runs the session (`run::verify`, and the
    # roots of it that only run as root, which mutants cannot try): the real, effective, saved and
    # file ids are all hers, her groups are hers and no other, nothing is left to become root
    # again with, and no descriptor of the login manager is inherited (S-14).
    status = dict(
        line.split(":", 1) for line in machine.succeed(f"cat /proc/{marker}/status").splitlines() if ":" in line
    )
    gid = machine.succeed("id -g alice").strip()
    assert status["Uid"].split() == [uid] * 4, status["Uid"]
    assert status["Gid"].split() == [gid] * 4, status["Gid"]
    groups = set(status["Groups"].split())
    assert groups == set(machine.succeed("id -G alice").split()), (groups, status)
    assert machine.succeed("getent group marker-group").split(":")[2] in groups, groups
    for capabilities in ("CapPrm", "CapEff", "CapAmb"):
        assert int(status[capabilities].strip(), 16) == 0, (capabilities, status[capabilities])
    # The one capability that is left inheritable is `pam_systemd`'s: since systemd 254 it gives a
    # session of a user CAP_WAKE_ALARM (35), and it is in the set when the session drops. With
    # nothing permitted it gives the session nothing.
    assert int(status["CapInh"].strip(), 16) & ~(1 << 35) == 0, status["CapInh"]
    descriptors = sorted(int(fd) for fd in machine.succeed(f"ls /proc/{marker}/fd").split())
    assert descriptors == [0, 1, 2], descriptors

    # A session that is ended from outside is closed in PAM all the same (M15): logind tells the
    # processes of the session to end, the worker is one of them (`pam_systemd` put it there), and
    # it closes the session instead of dying with it.
    closed = lines(CLOSED)
    machine.succeed(f"loginctl terminate-session {session_of_alice()}")
    machine.wait_until_succeeds(f"test $(journalctl -b --no-pager | grep -c '{CLOSED}') -gt {closed}", timeout=30)
    machine.wait_until_fails("loginctl list-sessions --no-legend | grep -w alice | grep -w seat0", timeout=30)
    machine.fail("pgrep -u alice -x sleep")
    greeter_is_back()

    # A session that ends by itself, and the screen comes back.
    log_in()
    closed = lines(CLOSED)
    machine.succeed("pkill -u alice -x sleep")
    machine.wait_until_succeeds(f"test $(journalctl -b --no-pager | grep -c '{CLOSED}') -gt {closed}", timeout=30)
    greeter_is_back()
    machine.screenshot("again")

    # Stopping the login manager, as an update of the package does, does not end a session that
    # is open (`KillMode=process`: the worker is told nothing), and the worker that is left
    # closes it in PAM when it ends.
    log_in()
    session = session_of_alice()
    machine.succeed("systemctl stop sysdeck-entryd.service")
    machine.sleep(5)
    machine.succeed(f"loginctl list-sessions --no-legend | grep -w alice | grep -w seat0 | grep -qw {session}")
    machine.succeed("pgrep -u alice -x sleep")
    machine.succeed("pgrep -x sysdeck-entry-w")
    closed = lines(CLOSED)
    machine.succeed("pkill -u alice -x sleep")
    machine.wait_until_succeeds(f"test $(journalctl -b --no-pager | grep -c '{CLOSED}') -gt {closed}", timeout=30)
    machine.wait_until_fails(f"loginctl list-sessions --no-legend | grep -w alice | grep -qw {session}", timeout=30)
    machine.wait_until_fails("pgrep -x sysdeck-entry-w", timeout=30)
    # Three logins that worked since: none of them was made to wait.
    assert lines(WAITING) == waited, machine.succeed(f"journalctl -b --no-pager | grep '{WAITING}'")
    no_x_server()
  '';
}
