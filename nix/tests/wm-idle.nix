{ pkgs }:

# How `sysdeck-wm` behaves at rest on the bare screen of a virtual machine (no card of any
# vendor): how long it takes to listen, what it costs while nothing happens, and the times of its
# frames. Run it with:
#   nix build --impure --expr 'import ./nix/tests/wm-idle.nix { pkgs = import <nixpkgs> { }; }'
pkgs.testers.runNixOSTest {
  name = "sysdeck-wm-idle";

  nodes.machine = { config, pkgs, ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck.wm.enable = true;
    environment.systemPackages = [ pkgs.foot pkgs.strace ];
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
      # A plain terminal: this test is of the compositor.
      environment.SYSDECK_WM_TERMINAL = "foot";
      environment.SYSDECK_WM_TIMINGS = "1";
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
    # A mouse that says how far it moves, besides the tablet of the test machines.
    virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci -device virtio-mouse-pci" ];
  };

  testScript = ''
    pgrep_wm = "pgrep -u alice -x .sysdeck-wm-wra"

    def ctx(pid):
        # Context switches of a process (voluntary and not) and the ticks of CPU it used.
        switches = machine.succeed(f"grep -h ctxt_switches /proc/{pid}/status | awk '{{s+=$2}} END{{print s}}'")
        ticks = machine.succeed(f"awk '{{print $14+$15}}' /proc/{pid}/stat")
        return int(switches), int(ticks)

    try:
        machine.wait_until_succeeds("journalctl -t sysdeck-wm | grep -q listening", timeout=90)
        machine.wait_until_succeeds("pgrep -u alice -x foot", timeout=30)
    finally:
        print(machine.execute("journalctl -t sysdeck-wm --no-pager | tail -n 20")[1])

    # How long the compositor took to be listening, from when its service started.
    print("START-UP:", machine.succeed(
        "started=$(systemctl show wm.service -p ExecMainStartTimestampMonotonic --value); "
        "listening=$(journalctl -t sysdeck-wm -o short-monotonic --no-pager | grep listening | "
        "sed -E 's/^\\[ *([0-9]+)\\.([0-9]+)\\].*/\\1\\2/' | head -1); "
        "echo started_us=$started listening_us=$listening"
    ).strip())

    # Let the first frames and the terminal settle, then watch it do nothing.
    machine.sleep(25)
    wm = machine.succeed(pgrep_wm).split()[0]
    foot = machine.succeed("pgrep -u alice -x foot").split()[0]
    before = {"wm": ctx(wm), "foot": ctx(foot)}
    threads_before = machine.succeed(
        f"for t in /proc/{wm}/task/*; do echo \"$(basename $t) $(cat $t/comm | tr ' ' _) "
        "$(grep -h ctxt_switches $t/status | awk '{s+=$2} END{print s}')\"; done"
    )
    window = 30
    machine.sleep(window)
    after = {"wm": ctx(wm), "foot": ctx(foot)}
    threads_after = machine.succeed(
        f"for t in /proc/{wm}/task/*; do echo \"$(basename $t) $(cat $t/comm | tr ' ' _) "
        "$(grep -h ctxt_switches $t/status | awk '{s+=$2} END{print s}')\"; done"
    )
    for name in ("wm", "foot"):
        wakeups = (after[name][0] - before[name][0]) / window
        cpu = (after[name][1] - before[name][1]) / window
        print(f"IDLE {name}: {wakeups:.1f} wakeups/s, {cpu:.2f}% cpu over {window} s")
    at_rest = (after["wm"][0] - before["wm"][0]) / window
    old = {l.split()[0]: int(l.split()[2]) for l in threads_before.splitlines()}
    for line in threads_after.splitlines():
        tid, comm, switches = line.split()
        if tid in old and (int(switches) - old[tid]) / window >= 0.5:
            print(f"IDLE thread {tid} {comm}: {(int(switches) - old[tid]) / window:.1f} wakeups/s")
    print("MEMORY wm:", machine.succeed(
        f"grep -E '^(Rss|Pss|Anonymous):' /proc/{wm}/smaps_rollup | tr -s ' ' | tr '\\n' ' '"
    ))

    # What the main thread does on each wake-up: which descriptors it reads and what they are.
    machine.succeed(
        f"timeout 4 strace -f -tt -p {wm} -e trace=read,recvmsg,epoll_wait,epoll_pwait,epoll_pwait2,"
        "ppoll,timerfd_settime,write,sendmsg,ioctl -o /tmp/strace.txt || true"
    )
    print("STRACE calls by kind:")
    print(machine.succeed(
        "awk '{print $3}' /tmp/strace.txt | cut -d'(' -f1 | sort | uniq -c | sort -rn | head -8"
    ))
    print("STRACE descriptors read, most often:")
    print(machine.succeed(
        "grep -E ' (read|recvmsg)[(]' /tmp/strace.txt | cut -d'(' -f2 | cut -d',' -f1 "
        "| sort | uniq -c | sort -rn | head -6"
    ))

    # What the machine itself was doing, to know the quiet was real.
    print("VM interrupts (top):", machine.succeed(
        "awk 'NR>1 {s=0; for(i=2;i<=NF && $i ~ /^[0-9]+$/;i++) s+=$i; print s, $1}' /proc/interrupts "
        "| sort -rn | head -3 | tr '\\n' ';'"
    ))

    # Leaving prints what the compositor measured of its own frames.
    machine.send_key("meta_l-shift-e")
    machine.wait_until_fails(f"{pgrep_wm}", timeout=30)
    print(machine.execute("journalctl -t sysdeck-wm --no-pager | grep -E 'frames |commits |handed |focused window'")[1])

    # With nothing on the screen and nobody asking, the compositor has nothing to wake for:
    # the heart of the program is 5 s, and the programs of the session do not ask it things.
    # (A client that asked 20 times a second, the portal, made it wake 40 times a second.)
    assert at_rest < 5, f"the compositor woke {at_rest:.1f} times a second at rest"
  '';
}
