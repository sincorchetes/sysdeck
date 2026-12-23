# The script of `nix/tests/backups-guest.nix`. The variables UUID_A, UUID_B, PIN and IMAGES are given
# above it by the test. Each experiment says what it saw as `FINDING <key>: <what>`; an assertion is
# only a thing that the design relies on and that the experiment is there to prove.
import json
import shlex
import time

failures = []


def sh(cmd):
    status, out = machine.execute(cmd + " 2>&1")
    return status, out.strip()


def finding(key, value):
    print(f"FINDING {key}: {value}")


def attempt(name, body):
    try:
        body()
        print(f"PASS {name}")
    except Exception as error:
        print(f"FAIL {name}: {str(error)[:1500]}")
        failures.append(name)


def as_user(user, cmd):
    return f"su {user} -s /bin/sh -c " + shlex.quote(cmd)


def probe(user, args):
    """One freeze or thaw by the client of sysdeck, as that user: `FREEZE <uuid> ok 1` or `... error X`."""
    _, out = sh(as_user(user, "sysdeck-libvirt-rpc-probe " + args))
    print(f"--- {user}: probe {args} -> {out}")
    return out.split("\n")[-1]


def qga(command, arguments=None):
    body = {"execute": command}
    if arguments:
        body["arguments"] = arguments
    return sh("virsh qemu-agent-command g1 " + shlex.quote(json.dumps(body)))


def fs_status():
    status, out = qga("guest-fsfreeze-status")
    return json.loads(out)["return"] if status == 0 else f"no answer: {out[:120]}"


def serial_count(text):
    """How many times the guest said `text` on its serial port."""
    _, out = sh(f"grep -a -c '{text}' /run/g1.serial")
    return int(out.split("\n")[-1] or 0)


def disk_state(window=5):
    """The data disk of the guest, by the heartbeat that the guest writes on it every second and says on its
    serial port: `writing` if it beat in the last `window` seconds, `stuck` if it did not (the disk is
    frozen). No command reaches the guest for this, which a frozen guest would not take anyway."""
    before = serial_count("SYSDECK-GUEST: beat")
    time.sleep(window)
    beats = serial_count("SYSDECK-GUEST: beat") - before
    return "writing" if beats >= 2 else f"stuck ({beats} beats)"


def wait_thawed(limit):
    started = time.time()
    while time.time() - started < limit:
        if fs_status() == "thawed":
            return round(time.time() - started, 1)
        time.sleep(1)
    return None


def start_guest():
    sh("virsh destroy g1")
    machine.succeed("virsh start g1")
    machine.wait_until_succeeds("virsh qemu-agent-command g1 '{\"execute\":\"guest-ping\"}'", timeout=240)


def client(mode):
    """The cycle: the connection of one volume, as the user of the runs, in the background."""
    machine.succeed("rm -f /tmp/thaw-now /tmp/client.log")
    machine.succeed(as_user("sysdeck-backup", f"python3 /etc/guest-client.py {mode} > /tmp/client.log 2>&1 &"))


def client_says(word, timeout=60):
    machine.wait_until_succeeds(f"grep -q {word} /tmp/client.log", timeout=timeout)
    return machine.succeed("cat /tmp/client.log").strip()


machine.start()
machine.wait_for_unit("multi-user.target")
machine.wait_for_unit("libvirtd.socket")
machine.wait_for_unit("sysdeck-backup-guest-run.socket")

# --- the disks: the volume of the run, the data disk of the guest, and the guest ---------------------
machine.succeed("pvcreate -ff -y /dev/vdb && vgcreate vg0 /dev/vdb && lvcreate -L 300M -n images vg0")
machine.succeed(f"mkfs.ext4 -q /dev/vg0/images && mkdir -p {IMAGES} && mount /dev/vg0/images {IMAGES}")
machine.succeed(f"truncate -s 64M {IMAGES}/guest.img && mkfs.ext4 -q -F {IMAGES}/guest.img && cp {IMAGES}/guest.img {IMAGES}/other.img")
kind = "kvm" if machine.execute("test -w /dev/kvm")[0] == 0 else "qemu"
finding("guest_type", kind)
for name in ("g1", "g2"):
    machine.succeed(f"sed 's/@TYPE@/{kind}/' /etc/{name}.xml > /tmp/{name}.xml && virsh define /tmp/{name}.xml")
machine.succeed("virsh start g1")
try:
    machine.wait_until_succeeds("virsh qemu-agent-command g1 '{\"execute\":\"guest-ping\"}'", timeout=240)
except Exception:
    # What the guest said on its serial port, from its first line (a guest that panics says it there).
    _, serial = sh("grep -a -n -E 'panic|Run /init|SYSDECK|modprobe|mount:|critical|vport|vda|No init' /run/g1.serial | head -40")
    for line in serial.split("\n"):
        print("SERIAL " + line)
    _, tail = sh("tail -n 25 /run/g1.serial")
    for line in tail.split("\n"):
        print("SERIAL-END " + line)
    raise
finding("agent_answers", fs_status())


def pin_subcommand():
    _, out = sh(as_user("sysdeck-backup-guest", f"sysdeck-backup-guest-run pin {UUID_A}"))
    assert out.split("\n")[-1] == PIN, f"{out!r} is not {PIN}"


attempt("pin: the subcommand prints what the module computed", pin_subcommand)


# --- the unit, end to end --------------------------------------------------------------------------
def unit_freezes_and_thaws():
    client("thaw")
    log = client_says("REPLY1")
    finding("unit_freeze_reply", log.replace("\n", " | "))
    assert "REPLY1 ready 1" in log, log
    assert fs_status() == "frozen", fs_status()
    assert disk_state().startswith("stuck"), "the guest says frozen and its disk still beats"
    machine.succeed("touch /tmp/thaw-now")
    log = client_says("REPLY2")
    assert "REPLY2 thawed" in log, log
    assert fs_status() == "thawed", fs_status()
    assert disk_state() == "writing", "the guest is still frozen after the thaw of the unit"
    _, last = sh("cat /var/lib/sysdeck-backup-guest/last")
    finding("unit_record", last.replace("\n", " | "))
    assert f"{UUID_A} frozen" in last, last


attempt("unit: freeze leaves the guest frozen and thaw thaws it", unit_freezes_and_thaws)


def watchdog():
    client("quiet")
    client_says("REPLY1")
    assert fs_status() == "frozen"
    took = wait_thawed(60)
    log = client_says("REPLY2", timeout=60)
    finding("watchdog_seconds_until_thawed", took)
    finding("watchdog_reply", log.replace("\n", " | "))
    assert took is not None and 20 <= took <= 45, took
    assert "REPLY2 deadline" in log, log
    _, last = sh("cat /var/lib/sysdeck-backup-guest/last")
    assert "crash_timed_out" in last, last


attempt("unit: a cycle that says nothing is thawed by the watchdog at 30 s", watchdog)


def connection_closes():
    client("close")
    client_says("REPLY1")
    took = wait_thawed(20)
    finding("closed_connection_seconds_until_thawed", took)
    assert took is not None and took <= 15, took
    _, last = sh("cat /var/lib/sysdeck-backup-guest/last")
    assert "crash_failed" in last, last


attempt("unit: a connection that closes thaws the guest", connection_closes)

# --- polkit: which machine, for which user -------------------------------------------------------------
def polkit_by_machine():
    inside = probe("sysdeck-backup-guest", f"freeze {UUID_A}")
    finding("polkit_machine_of_the_profile", inside)
    probe("sysdeck-backup-guest", f"thaw {UUID_A}")
    outside = probe("sysdeck-backup-guest", f"freeze {UUID_B}")
    finding("polkit_machine_outside_the_profile", outside)
    other = probe("alice", f"freeze {UUID_A}")
    finding("polkit_other_user", other)
    assert "ok 1" in inside, inside
    assert "Denied" in outside, outside
    assert "Denied" in other, other


attempt("polkit: the machine of the profile is allowed, another one and another user are not", polkit_by_machine)


# --- libvirt: doubles --------------------------------------------------------------------------------
def doubles():
    steps = []
    for command in ("freeze", "freeze", "thaw", "thaw"):
        steps.append(f"{command}: {probe('root', command + ' ' + UUID_A)} (the guest says {fs_status()})")
    for step in steps:
        finding("double", step)
    assert fs_status() == "thawed"


attempt("libvirt: a second freeze, a thaw and a second thaw leave the guest thawed", doubles)


# --- the agent and the host that goes ---------------------------------------------------------------
def libvirtd_goes():
    probe("root", f"freeze {UUID_A}")
    sh("systemctl stop libvirtd.service libvirtd.socket libvirtd-ro.socket libvirtd-admin.socket")
    time.sleep(40)
    sh("systemctl start libvirtd.socket libvirtd-ro.socket libvirtd-admin.socket libvirtd.service")
    machine.wait_until_succeeds("virsh list --all", timeout=60)
    time.sleep(3)
    finding("libvirtd_away_40s_while_frozen", f"the guest says {fs_status()}")
    probe("root", f"thaw {UUID_A}")


attempt("agent: what a frozen guest does when libvirtd is away for 40 s", libvirtd_goes)


def wait_control(limit=30):
    """The guest says that it reads its control channel: what is sent before is lost."""
    for _ in range(limit):
        if serial_count("SYSDECK-GUEST: control open") >= 1:
            return
        time.sleep(1)
    raise AssertionError("the guest does not read its control channel")


def agent_dies(signal):
    """The agent is told to die while the guest is frozen. `qemu-ga` ignores SIGTERM then, by design (it
    would leave the disks frozen with nobody to thaw them), so what is tried is what comes of each."""
    start_guest()
    wait_control()
    # The control: the disk that is not frozen beats, so that "stuck" below means something.
    assert disk_state() == "writing", "the disk of the guest does not beat when it is not frozen"
    died_before = serial_count("qemu-ga ended")
    probe("root", f"freeze {UUID_A}")
    sh(f"python3 /etc/guest-control.py {signal}")
    time.sleep(5)
    died = serial_count("qemu-ga ended") - died_before
    finding(f"agent_{signal}_did_it_die", f"{died} time(s)")
    if signal == "kill":
        assert died >= 1, "the agent was not killed: the control channel does not work"
    finding(f"agent_{signal}_while_frozen", f"the agent says {fs_status()}; the disk: {disk_state()}")
    finding(f"agent_{signal}_then_libvirt_thaw", probe("root", f"thaw {UUID_A}"))
    first = disk_state(window=8)
    finding(f"agent_{signal}_after_the_thaw", f"status {fs_status()}; the disk: {first}")
    if first != "writing":
        finding(f"agent_{signal}_second_thaw", probe("root", f"thaw {UUID_A}"))
        finding(f"agent_{signal}_after_the_second_thaw", f"status {fs_status()}; the disk: {disk_state(window=8)}")
    assert first == "writing", "the guest is still frozen after the thaw that libvirt said was done"


attempt("agent: SIGTERM while the guest is frozen", lambda: agent_dies("term"))
attempt("agent: SIGKILL while the guest is frozen", lambda: agent_dies("kill"))
start_guest()


# --- what a snapshot costs with a lot of dirty data on the host ----------------------------------------
def timed(cmd):
    out = machine.succeed(f"s=$(date +%s%N); {cmd} >/dev/null 2>&1; e=$(date +%s%N); echo $(( (e - s) / 1000000 ))")
    return int(out.strip().split("\n")[-1])


def dirty(path, mib):
    machine.succeed(f"dd if=/dev/zero of={path}/dirty bs=1M count={mib} 2>/dev/null")


def snapshots(tag):
    """One snapshot of each kind, timed and taken away, so that nothing of it holds the space."""
    cost = {
        "btrfs": timed(f"btrfs subvolume snapshot -r /mnt/b/sv /mnt/b/{tag}"),
        "lvm": timed(f"lvcreate -s -L 40M -n {tag} vg0/images"),
        "zfs": timed(f"zfs snapshot tank/d@{tag}"),
    }
    machine.succeed(f"btrfs subvolume delete /mnt/b/{tag} >/dev/null && lvremove -f vg0/{tag} >/dev/null && zfs destroy tank/d@{tag}")
    return f"btrfs {cost['btrfs']} ms, lvm {cost['lvm']} ms, zfs {cost['zfs']} ms"


def costs():
    machine.succeed("mkfs.btrfs -q -f /dev/vdc && mkdir -p /mnt/b && mount /dev/vdc /mnt/b && btrfs subvolume create /mnt/b/sv")
    machine.succeed("zpool create -f tank /dev/vdd && zfs create tank/d")
    for index in range(3):
        machine.succeed("sync")
        finding(f"cost_clean_{index}", snapshots(f"c{index}"))
        dirty("/mnt/b/sv", 300)
        dirty(IMAGES, 80)
        dirty("/tank/d", 200)
        finding(f"cost_dirty_{index}", snapshots(f"d{index}"))
        machine.succeed(f"rm -f /mnt/b/sv/dirty {IMAGES}/dirty /tank/d/dirty && sync")


attempt("cost: a snapshot of each kind, clean and with dirty data", costs)

assert not failures, f"failed: {failures}"
