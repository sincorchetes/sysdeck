{ pkgs ? import <nixpkgs> { } }:

# The second battery of the backups record (docs/design/backups.md, step 9): what the sandbox of
# the units that will run `sysdeck-backup-lvm` really allows and really needs, measured on a real
# kernel before any unit of ours is written on an assumption. `systemd-run -p` gives a transient
# unit with exactly the properties under test, so each experiment is a line, not a rebuild.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps. It asserts only
# what the harness itself needs (a snapshot made for an experiment is removed, nothing of ours is
# left at the end); what the sandbox allows is the finding, not a pass or a fail.
#   nix-build nix/tests/backups-sandbox.nix
let
  probe = pkgs.callPackage ../package.nix { crates = [ "sysdeck-backup-lvm" ]; };
  argEcho = pkgs.writeShellScript "arg-echo" ''
    printf %s "$1" > /tmp/arg
  '';
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-sandbox";

  nodes.machine = { pkgs, ... }: {
    virtualisation.emptyDiskImages = [ 1024 ];
    virtualisation.memorySize = 2048;
    boot.kernelModules = [ "dm_mod" "dm_snapshot" "dm_thin_pool" "xfs" "ext4" ];
    services.lvm.enable = true;
    services.lvm.boot.thin.enable = true;
    environment.systemPackages = [ probe ] ++ (with pkgs; [
      lvm2 thin-provisioning-tools xfsprogs e2fsprogs util-linux coreutils diffutils
    ]);
    users.users.sysdeck-backup = { isSystemUser = true; group = "sysdeck-backup"; };
    users.groups.sysdeck-backup = { };
    # A template whose instance name goes to the program as one argument, and to nothing else.
    systemd.services."arg@" = {
      serviceConfig.ExecStart = "${argEcho} %I";
      serviceConfig.Type = "oneshot";
    };
  };

  testScript = ''
    import shlex

    failures = []

    def sh(cmd):
        status, out = machine.execute("timeout -s KILL 150 " + SHELL + " -c " + shlex.quote(cmd + " 2>&1"))
        return status, out.strip()

    def finding(key, value):
        print(f"FINDING {key}: {value}")

    def attempt(name, body):
        try:
            body()
            print(f"PASS {name}")
        except Exception as error:
            print(f"FAIL {name}: {str(error)[:1200]}")
            failures.append(name)

    SHELL = "/run/current-system/sw/bin/sh"

    def unit(props, script):
        """A script in a transient unit with exactly these properties; the status and what it said."""
        flags = " ".join("-p " + shlex.quote(p) for p in props + ["RuntimeMaxSec=40"])
        return sh(f"systemd-run --wait --collect --pipe -q -E PATH=/run/current-system/sw/bin {flags} -- {SHELL} -c {shlex.quote(script)}")

    def brief(status, out):
        return f"exit {status}: " + out.replace("\n", " | ")[-170:]

    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.succeed("pvcreate -ff -y /dev/vdb && vgcreate vg0 /dev/vdb")
    machine.succeed("lvcreate -L 320M -n xfs vg0 && mkfs.xfs -q /dev/vg0/xfs")
    machine.succeed("lvcreate --type thin-pool -L 160M --poolmetadatasize 8M -n pool vg0 >/dev/null")
    machine.succeed("lvcreate -V 320M -T vg0/pool -n tx >/dev/null && mkfs.xfs -q /dev/vg0/tx")
    machine.succeed("mkdir -p /mnt/o && mount /dev/vg0/xfs /mnt/o && echo secret > /mnt/o/f && chmod 600 /mnt/o/f && sync")
    machine.succeed("install -d -m 0700 /run/sysdeck-backup-mnt && install -d -m 0700 -o sysdeck-backup /run/sysdeck-backup")
    finding("versions", sh("lvm version | tr '\\n' ' '; uname -r; systemctl --version | head -1")[1])

    SNAP = "lvcreate -s -pr -L 32M -n sandbox-s --addtag sysdeck_backup vg0/xfs"
    MOUNT_OPTIONS = "ro,nouuid,norecovery,nosuid,nodev,noexec"
    DEV = "/dev/mapper/vg0-sandbox--s"

    def scrub():
        """What an experiment may leave: its volumes, and the device-mapper devices that a
        removal with no capability leaves behind (found by this battery)."""
        sh("umount /run/sysdeck-backup-mnt/p1; rmdir /run/sysdeck-backup-mnt/p1")
        sh("for n in s c d f t; do lvremove -f vg0/sandbox-$n; done")
        sh("for d in $(dmsetup ls | cut -f1 | grep sandbox | sort); do dmsetup remove --force $d; done; lvchange --refresh vg0/xfs vg0/tx")

    def make_snapshot():
        scrub()
        machine.succeed(SNAP + " >/dev/null")

    def drop_snapshot():
        scrub()

    # --- 1. which capabilities each command needs -------------------------------------------------
    CAPSETS = [
        "",
        "CAP_SYS_ADMIN",
        "CAP_SYS_ADMIN CAP_DAC_OVERRIDE",
        "CAP_SYS_ADMIN CAP_IPC_LOCK",
        "CAP_SYS_ADMIN CAP_SYS_RAWIO",
        "CAP_SYS_ADMIN CAP_MKNOD",
        "CAP_SYS_ADMIN CAP_SYS_RESOURCE",
        "CAP_SYS_ADMIN CAP_CHOWN CAP_FOWNER",
    ]

    def capabilities():
        reads = "lvs --noheadings -o lv_name vg0 && vgs --noheadings -o vg_free vg0 && blkid -o value -s TYPE /dev/mapper/vg0-xfs"
        for caps in CAPSETS:
            status, out = unit([f"CapabilityBoundingSet={caps}", "NoNewPrivileges=true"], reads)
            finding(f"caps-read [{caps or 'none'}]", brief(status, out))
        for caps in CAPSETS[:3]:
            scrub()
            status, out = unit([f"CapabilityBoundingSet={caps}", "NoNewPrivileges=true"], SNAP.replace("sandbox-s", "sandbox-c"))
            finding(f"caps-lvcreate [{caps or 'none'}]", brief(status, out))
            finding(f"caps-lvcreate-left [{caps or 'none'}]", sh("lvs --noheadings -o lv_name @sysdeck_backup | tr -s ' '; dmsetup ls | grep -c sandbox")[1].replace("\n", " | "))
        # A thin snapshot is made skip-activation: this is the only snapshot that is ever activated.
        thin = "lvcreate -s -pr -n sandbox-t --addtag sysdeck_backup vg0/tx"
        for caps in CAPSETS[:3]:
            scrub()
            machine.succeed(thin + " >/dev/null")
            status, out = unit([f"CapabilityBoundingSet={caps}", "NoNewPrivileges=true"], "lvchange -ay -K vg0/sandbox-t")
            finding(f"caps-lvchange-thin [{caps or 'none'}]", brief(status, out))
            finding(f"caps-lvchange-thin-active [{caps or 'none'}]", sh("lvs --noheadings -o lv_attr vg0/sandbox-t")[1])
        # A classic snapshot is never activated by hand: with no terminal, lvchange asks and waits.
        make_snapshot()
        status, out = unit(["CapabilityBoundingSet=CAP_SYS_ADMIN", "NoNewPrivileges=true"], "lvchange -ay -K vg0/sandbox-s")
        finding("caps-lvchange-classic [CAP_SYS_ADMIN]", brief(status, out))
        for caps in CAPSETS[:3]:
            make_snapshot()
            status, out = unit([f"CapabilityBoundingSet={caps}", "NoNewPrivileges=true"], "lvremove -f vg0/sandbox-s")
            listed_status, _ = sh("lvs --noheadings vg0/sandbox-s")
            _, devices = sh("dmsetup ls | grep sandbox | tr '\\t' ' ' | tr '\\n' ','")
            finding(f"caps-lvremove [{caps or 'none'}]", brief(status, out) + f" || volume still listed: {listed_status == 0}; device-mapper still has: {devices}")
        make_snapshot()
        mount = f"mkdir -p /run/sysdeck-backup-mnt/p1 && mount -t xfs -o {MOUNT_OPTIONS} {DEV} /run/sysdeck-backup-mnt/p1"
        for caps in CAPSETS[:4]:
            status, out = unit([f"CapabilityBoundingSet={caps}", "NoNewPrivileges=true", "MountFlags=shared"], mount)
            finding(f"caps-mount [{caps or 'none'}]", brief(status, out))
            sh("umount /run/sysdeck-backup-mnt/p1")
        drop_snapshot()
    attempt("1. capabilities of each command", capabilities)

    # --- 2. device policy ------------------------------------------------------------------------
    def devices():
        scrub()
        _, majors = sh("grep -E 'device-mapper|virtblk' /proc/devices | tr '\\n' ' '")
        finding("device-majors", majors)
        base = ["CapabilityBoundingSet=CAP_SYS_ADMIN", "NoNewPrivileges=true", "DevicePolicy=closed"]
        sets = [
            ["DeviceAllow=/dev/mapper/control rw"],
            ["DeviceAllow=/dev/mapper/control rw", "DeviceAllow=/dev/vdb rw"],
            ["DeviceAllow=/dev/mapper/control rw", "DeviceAllow=block-device-mapper rw", "DeviceAllow=block-virtblk rw"],
        ]
        reads = "lvs --noheadings -o lv_name vg0 && vgs --noheadings -o vg_free vg0 && blkid -o value -s TYPE /dev/mapper/vg0-xfs"
        for allow in sets:
            status, out = unit(base + allow, reads)
            finding(f"devices-read [{' + '.join(a.split('=')[1] for a in allow)}]", brief(status, out))
        for allow in sets:
            status, out = unit(base + allow, SNAP.replace("sandbox-s", "sandbox-d") + " && lvremove -f vg0/sandbox-d")
            finding(f"devices-snapshot [{' + '.join(a.split('=')[1] for a in allow)}]", brief(status, out))
            scrub()
        status, out = unit(["CapabilityBoundingSet=CAP_SYS_ADMIN", "PrivateDevices=true"], "lvs vg0")
        finding("private-devices-read", brief(status, out))
    attempt("2. which devices the class needs", devices)

    # --- 3. address families, IPC and system calls -------------------------------------------------
    def families_and_calls():
        scrub()
        snap = SNAP.replace("sandbox-s", "sandbox-f") + " && lvremove -f vg0/sandbox-f"
        for label, props in [
            ("AF_UNIX", ["RestrictAddressFamilies=AF_UNIX"]),
            ("AF_NETLINK", ["RestrictAddressFamilies=AF_NETLINK"]),
            ("PrivateIPC", ["PrivateIPC=true", "RestrictAddressFamilies=AF_NETLINK"]),
            ("PrivateNetwork", ["PrivateNetwork=true"]),
        ]:
            base = ["CapabilityBoundingSet=CAP_SYS_ADMIN", "NoNewPrivileges=true"]
            status, out = unit(base + props, snap)
            finding(f"families-snapshot [{label}]", brief(status, out))
            scrub()
        for label, filt in [
            ("@system-service", ["SystemCallFilter=@system-service"]),
            ("@system-service minus @privileged", ["SystemCallFilter=@system-service", "SystemCallFilter=~@privileged"]),
            ("@system-service minus @resources", ["SystemCallFilter=@system-service", "SystemCallFilter=~@resources"]),
            ("@system-service @mount", ["SystemCallFilter=@system-service @mount"]),
        ]:
            base = ["CapabilityBoundingSet=CAP_SYS_ADMIN", "NoNewPrivileges=true", "SystemCallErrorNumber=EPERM", "RestrictAddressFamilies=AF_NETLINK"]
            status, out = unit(base + filt, snap)
            finding(f"syscalls-snapshot [{label}]", brief(status, out))
            scrub()
        make_snapshot()
        mount = f"mkdir -p /run/sysdeck-backup-mnt/p1 && mount -t xfs -o {MOUNT_OPTIONS} {DEV} /run/sysdeck-backup-mnt/p1 && umount /run/sysdeck-backup-mnt/p1"
        for label, filt in [
            ("@system-service", ["SystemCallFilter=@system-service"]),
            ("@system-service @mount", ["SystemCallFilter=@system-service @mount"]),
        ]:
            base = ["CapabilityBoundingSet=CAP_SYS_ADMIN", "NoNewPrivileges=true", "SystemCallErrorNumber=EPERM", "MountFlags=shared"]
            status, out = unit(base + filt, mount)
            finding(f"syscalls-mount [{label}]", brief(status, out))
            sh("umount /run/sysdeck-backup-mnt/p1")
        drop_snapshot()
    attempt("3. address families, IPC and system calls", families_and_calls)

    # --- 4. does a mount made by a unit reach the host, and the other unit? --------------------------
    def propagation():
        make_snapshot()
        mount = f"mkdir -p /run/sysdeck-backup-mnt/p1 && mount -t xfs -o {MOUNT_OPTIONS} {DEV} /run/sysdeck-backup-mnt/p1"
        sandbox = [
            "CapabilityBoundingSet=CAP_SYS_ADMIN", "NoNewPrivileges=true", "ProtectSystem=strict",
            "ReadWritePaths=/run/sysdeck-backup-mnt", "ProtectHome=true", "PrivateTmp=true",
            "ProtectKernelTunables=true", "ProtectProc=invisible",
        ]
        for label, extra in [("sandbox, default flags", []), ("sandbox, MountFlags=shared", ["MountFlags=shared"]), ("no namespace at all", None)]:
            if extra is None:
                props = ["CapabilityBoundingSet=CAP_SYS_ADMIN", "NoNewPrivileges=true"]
            else:
                props = sandbox + extra
            status, out = unit(props, mount)
            seen_by_host, _ = sh("grep -q ' /run/sysdeck-backup-mnt/p1 ' /proc/self/mountinfo")
            finding(f"mount-reaches-host [{label}]", f"mount {brief(status, out)}; mounted on the host after the unit ended: {seen_by_host == 0}")
            sh("umount /run/sysdeck-backup-mnt/p1")
        # What works: a mount unit with no mount namespace at all, hardened in every other way.
        bare = ["CapabilityBoundingSet=CAP_SYS_ADMIN", "NoNewPrivileges=true"]
        hardened = bare + [
            "SystemCallFilter=@system-service @mount", "SystemCallErrorNumber=EPERM", "RestrictAddressFamilies=AF_UNIX",
            "DevicePolicy=closed", "DeviceAllow=/dev/mapper/control rw", "DeviceAllow=block-device-mapper rw",
            "DeviceAllow=block-virtblk rw", "LockPersonality=true", "MemoryDenyWriteExecute=true",
            "RestrictRealtime=true", "RestrictSUIDSGID=true", "SystemCallArchitectures=native", "ProtectClock=true",
            "ProtectHostname=true", "LimitCORE=0", "IPAddressDeny=any",
        ]
        status, out = unit(hardened, mount)
        seen_by_host, _ = sh("grep -q ' /run/sysdeck-backup-mnt/p1 ' /proc/self/mountinfo")
        finding("mount-class-hardened-without-a-namespace", f"mount {brief(status, out)}; on the host: {seen_by_host == 0}")
        reader = [
            "User=sysdeck-backup", "AmbientCapabilities=CAP_DAC_READ_SEARCH", "CapabilityBoundingSet=CAP_DAC_READ_SEARCH",
            "NoNewPrivileges=true", "ProtectSystem=strict", "PrivateTmp=true",
        ]
        status, out = unit(reader + ["BindReadOnlyPaths=/run/sysdeck-backup-mnt/p1"], "cat /run/sysdeck-backup-mnt/p1/f")
        finding("reader-sees-the-mount [bind of the mount point]", brief(status, out))
        status, out = unit(reader + ["BindReadOnlyPaths=/run/sysdeck-backup-mnt"], "cat /run/sysdeck-backup-mnt/p1/f")
        finding("reader-sees-the-mount [bind of the parent folder]", brief(status, out))
        status, out = unit(["User=sysdeck-backup", "NoNewPrivileges=true", "BindReadOnlyPaths=/run/sysdeck-backup-mnt/p1"], "cat /run/sysdeck-backup-mnt/p1/f")
        finding("reader-without-dac-read-search", brief(status, out))
        status, out = unit(reader + ["BindReadOnlyPaths=/run/sysdeck-backup-mnt/p1"], "echo x > /run/sysdeck-backup-mnt/p1/new")
        finding("reader-cannot-write-the-snapshot", brief(status, out))
        # The reader is alive while the host unmounts and removes.
        holder = " ".join("-p " + shlex.quote(p) for p in reader + ["BindReadOnlyPaths=/run/sysdeck-backup-mnt/p1"])
        machine.succeed(f"systemd-run --unit=holder -E PATH=/run/current-system/sw/bin {holder} -- {SHELL} -c 'sleep 600' >/dev/null 2>&1")
        machine.sleep(1)
        status, out = sh("umount /run/sysdeck-backup-mnt/p1")
        finding("host-unmount-while-a-reader-lives", brief(status, out))
        status, out = sh("lvremove -f vg0/sandbox-s")
        finding("host-lvremove-while-a-reader-lives", brief(status, out))
        _, held = sh("cat /proc/$(systemctl show holder -p MainPID --value)/mountinfo | grep -c sandbox")
        finding("the-reader-still-holds-the-mount", f"mounts of the snapshot in the reader's namespace: {held}")
        machine.succeed("systemctl stop holder")
        machine.sleep(1)
        status, out = sh("lvremove -f vg0/sandbox-s")
        finding("host-lvremove-after-the-reader-ended", brief(status, out))
        scrub()
        # A reader that was started before the mount: does it see a mount made after?
        make_snapshot()
        parent = " ".join("-p " + shlex.quote(p) for p in reader + ["BindReadOnlyPaths=/run/sysdeck-backup-mnt"])
        machine.succeed(f"systemd-run --unit=early -E PATH=/run/current-system/sw/bin {parent} -- {SHELL} -c 'sleep 600' >/dev/null 2>&1")
        machine.sleep(1)
        status, out = unit(hardened, mount)
        _, early = sh("ls /proc/$(systemctl show early -p MainPID --value)/root/run/sysdeck-backup-mnt/p1/")
        finding("reader-started-before-the-mount-sees-it", f"{early!r}")
        # And the host drops the mount while that reader (which bound the parent folder) lives.
        status, out = sh("umount /run/sysdeck-backup-mnt/p1")
        _, held = sh("grep -c sandbox /proc/$(systemctl show early -p MainPID --value)/mountinfo")
        _, still = sh("ls /proc/$(systemctl show early -p MainPID --value)/root/run/sysdeck-backup-mnt/p1/")
        status, out = sh("lvremove -f vg0/sandbox-s")
        finding("parent-bound-reader-after-the-host-unmount", f"copies of the mount in its namespace: {held}; it lists {still!r}; lvremove {brief(status, out)}")
        machine.succeed("systemctl stop early")
        scrub()
    attempt("4. mount propagation between units", propagation)

    # --- 5. ExecStopPost: SIGTERM, SIGKILL, the end of the time, and the sandbox it runs in ------------
    def stop_post():
        machine.succeed("printf '#!/bin/sh\\n{ echo \"result=$SERVICE_RESULT code=$EXIT_CODE status=$EXIT_STATUS user=$(id -u)\"; grep CapEff /proc/self/status; sysdeck-backup-lvm-probe sweep --mount-root /run/sysdeck-backup-mnt; } > /tmp/post.log 2>&1\\n' > /tmp/post.sh && chmod +x /tmp/post.sh")
        run = "sysdeck-backup-lvm-probe run vg0 xfs --stall-ms 600000 --run-id 00000000000000c1 --mount-root /run/sysdeck-backup-mnt"

        def one(label, props, ender, command=None):
            sh("rm -f /tmp/post.log")
            machine.succeed(
                "systemd-run --unit=cyc -E PATH=/run/current-system/sw/bin " + " ".join("-p " + shlex.quote(p) for p in props)
                + " -p ExecStopPost=/tmp/post.sh -- " + (command or run) + " >/dev/null 2>&1"
            )
            machine.wait_until_succeeds("systemctl show cyc -p ActiveState | grep -q active", timeout=30)
            machine.sleep(3)
            assert command or sh("lvs --noheadings @sysdeck_backup")[1], "the run made no snapshot"
            ender()
            machine.wait_until_succeeds("test -s /tmp/post.log", timeout=60)
            machine.sleep(1)
            _, log = sh("cat /tmp/post.log")
            _, left = sh("lvs --noheadings @sysdeck_backup; grep -c /run/sysdeck-backup-mnt /proc/self/mountinfo")
            finding(f"stop-post [{label}]", log.replace("\n", " | ")[:600] + f" || left: {left.replace(chr(10), ' ')}")
            sh("systemctl reset-failed cyc; systemctl stop cyc")
            sh("lvremove -f @sysdeck_backup; umount /run/sysdeck-backup-mnt/*; rm -f /run/sysdeck-backup/*")

        one("SIGTERM (systemctl stop)", ["Type=exec"], lambda: machine.succeed("systemctl stop cyc"))
        one("SIGKILL of the main process", ["Type=exec"], lambda: machine.succeed("systemctl kill -s KILL --kill-whom=main cyc"))
        one("RuntimeMaxSec", ["Type=exec", "RuntimeMaxSec=6"], lambda: machine.sleep(8))
        one("no capabilities for the unit", ["Type=exec", "CapabilityBoundingSet="], lambda: machine.succeed("systemctl kill -s KILL --kill-whom=main cyc"), command="sleep 600")
    attempt("5. ExecStopPost on every way a run can end", stop_post)

    # --- 6. LoadCredential ---------------------------------------------------------------------------
    def credential():
        machine.succeed("install -m 0600 /dev/null /root/repo-key && echo hunter2 > /root/repo-key")
        for label, props in [
            ("as the service user", ["User=sysdeck-backup"]),
            ("as root", []),
        ]:
            status, out = unit(props + ["LoadCredential=repokey:/root/repo-key", "PrivateTmp=true"],
                               "cat $CREDENTIALS_DIRECTORY/repokey; stat -c '%U %a' $CREDENTIALS_DIRECTORY $CREDENTIALS_DIRECTORY/repokey")
            finding(f"credential [{label}]", brief(status, out))
        status, out = unit(["User=sysdeck-backup"], "cat /root/repo-key")
        finding("credential-source-without-it", brief(status, out))
        status, out = unit(["User=sysdeck-backup", "LoadCredential=repokey:/root/repo-key"], "ls -la $CREDENTIALS_DIRECTORY; cat /proc/self/mountinfo | grep -c credentials")
        finding("credential-directory", brief(status, out))
    attempt("6. a credential given to a unit", credential)

    # --- 7. the instance name of a template -------------------------------------------------------------
    def instance_name():
        for text in ["00000000000000a1", "a b;touch /tmp/pwned", "$(touch /tmp/pwned)", "../../etc/passwd"]:
            name = sh(f"systemd-escape --template=arg@.service {shlex.quote(text)}")[1]
            sh("rm -f /tmp/arg /tmp/pwned")
            status, out = sh(f"systemctl start {shlex.quote(name)}")
            _, got = sh("cat /tmp/arg")
            _, pwned = sh("ls /tmp/pwned")
            finding(f"instance [{text}]", f"unit {name!r}: start {brief(status, out)}; the program got {got!r}; command ran: {'pwned' in pwned and 'No such' not in pwned}")
        status, out = sh("systemctl start 'arg@a/b.service'")
        finding("instance-with-a-slash-unescaped", brief(status, out))
    attempt("7. the instance name of a template unit", instance_name)

    # --- 8. the file-system sandbox of the class that makes snapshots (M10 of the security audit) ---------
    def file_system():
        scrub()
        _, config = sh("lvmconfig --typeconfig full backup/backup backup/archive backup/backup_dir backup/archive_dir global/locking_dir global/run_dir")
        finding("fs-lvm-config", config.replace("\n", " ") + " || " + sh("systemctl --version | head -n 1")[1])
        _, folders = sh("ls -ld /etc/lvm /etc/lvm/* /run/lock/lvm /run/lvm /run/lvm/* | tr -s ' ' | cut -d' ' -f1,3,4,9-")
        finding("fs-lvm-folders-before", folders.replace("\n", ", "))

        def metadata():
            _, said = sh("ls /etc/lvm/archive | wc -l; grep -m1 seqno /etc/lvm/backup/vg0 | tr -d ' \\t'; vgs --noheadings -o vg_seqno vg0 | tr -d ' '")
            return "archives, the backup, the group: " + said.replace("\n", ", ")

        def wide(status, out):
            return f"exit {status}: " + out.replace("\n", " | ")[-420:]

        base = ["CapabilityBoundingSet=CAP_SYS_ADMIN", "NoNewPrivileges=true"]
        commands = [
            ("read", "lvs --noheadings -o lv_name vg0 && vgs --noheadings -o vg_free vg0 && blkid -o value -s TYPE /dev/mapper/vg0-xfs"),
            ("classic", SNAP.replace("sandbox-s", "sandbox-f") + " && lvremove -f vg0/sandbox-f"),
            ("thin", "lvcreate -s -pr -n sandbox-t --addtag sysdeck_backup vg0/tx && lvchange -ay -K vg0/sandbox-t && lvremove -f vg0/sandbox-t"),
        ]
        LOCKS, RUN, ARCHIVE, BACKUP = "/run/lock/lvm", "/run/lvm", "/etc/lvm/archive", "/etc/lvm/backup"

        def strict(*paths):
            return ["ProtectSystem=strict"] + (["ReadWritePaths=" + " ".join(paths)] if paths else [])

        # What `ProtectKernelTunables=` would close, named by hand: the option itself opens `/run` (found here).
        KERNEL = "ReadOnlyPaths=/dev /sys /proc/sys -/proc/sysrq-trigger"
        whole = strict(LOCKS, ARCHIVE, BACKUP) + [
            KERNEL, "ProtectHome=true", "PrivateTmp=true", "ProtectKernelModules=true",
            "ProtectKernelLogs=true", "RestrictNamespaces=true",
            "UMask=0077", "RestrictAddressFamilies=AF_UNIX", "IPAddressDeny=any",
            "SystemCallFilter=@system-service", "SystemCallErrorNumber=EPERM", "DevicePolicy=closed",
            "DeviceAllow=/dev/mapper/control rw", "DeviceAllow=block-device-mapper rw", "DeviceAllow=block-virtblk rw",
            "LockPersonality=true", "MemoryDenyWriteExecute=true", "RestrictRealtime=true", "RestrictSUIDSGID=true",
            "SystemCallArchitectures=native", "ProtectClock=true", "ProtectHostname=true", "LimitCORE=0",
        ]
        sets = [
            ("no sandbox", []),
            ("strict, nothing writable", strict()),
            ("strict + locks", strict(LOCKS)),
            ("strict + archive + backup", strict(ARCHIVE, BACKUP)),
            ("strict + locks + backup", strict(LOCKS, BACKUP)),
            ("strict + locks + archive", strict(LOCKS, ARCHIVE)),
            ("strict + locks + archive + backup", strict(LOCKS, ARCHIVE, BACKUP)),
            ("strict + locks + archive + backup + run", strict(LOCKS, ARCHIVE, BACKUP, RUN)),
            ("ProtectHome", ["ProtectHome=true"]),
            ("PrivateTmp", ["PrivateTmp=true"]),
            ("ProtectKernelTunables", ["ProtectKernelTunables=true"]),
            ("ProtectKernelModules", ["ProtectKernelModules=true"]),
            ("ProtectKernelLogs", ["ProtectKernelLogs=true"]),
            ("ProtectControlGroups", ["ProtectControlGroups=true"]),
            ("ProtectProc=invisible", ["ProtectProc=invisible"]),
            ("RestrictNamespaces", ["RestrictNamespaces=true"]),
            (KERNEL, [KERNEL]),
            ("the whole unit", whole),
        ]
        for label, props in sets:
            for name, script in commands:
                status, out = unit(base + props, script)
                finding(f"fs-{name} [{label}]", wide(status, out) + " || " + metadata())
                scrub()

        # The folders of the metadata on a machine where LVM never wrote one: an entry with `-` is skipped.
        sh("mv /etc/lvm/archive /etc/lvm/archive.away; mv /etc/lvm/backup /etc/lvm/backup.away")
        status, out = unit(base + strict(LOCKS, "-" + ARCHIVE, "-" + BACKUP), commands[1][1])
        finding("fs-classic [strict, the folders of the metadata are not there]", wide(status, out) + " || " + sh("ls -d /etc/lvm/archive /etc/lvm/backup")[1].replace("\n", ", "))
        sh("rmdir /etc/lvm/archive /etc/lvm/backup; mv /etc/lvm/archive.away /etc/lvm/archive; mv /etc/lvm/backup.away /etc/lvm/backup")
        scrub()

        # What the whole unit may write: each place by itself, as the root of the class.
        # A file of the kernel is written with what it already says, so nothing changes if it can be.
        places = ["/etc", "/etc/lvm", ARCHIVE, BACKUP, LOCKS, RUN, "/run", "/root", "/home", "/var/lib", "/usr", "/boot", "/tmp", "/var/tmp", "/dev", "/dev/shm"]
        kernel = ["/proc/sys/vm/swappiness", "/sys/kernel/mm/ksm/run"]
        probe = ("for d in " + " ".join(places) + "; do if touch $d/sandbox-probe 2>/dev/null; then echo \"$d yes\"; else echo \"$d no\"; fi; done; "
                 "for f in " + " ".join(kernel) + "; do if { cat $f > $f; } 2>/dev/null; then echo \"$f yes\"; else echo \"$f no\"; fi; done")
        narrow = strict(LOCKS, ARCHIVE, BACKUP) + ["ProtectHome=true", "PrivateTmp=true"]
        singles = [(" + ".join(p), narrow + p) for p in [
            ["ProtectKernelTunables=true"], ["ProtectKernelModules=true"], ["ProtectKernelLogs=true"],
            ["ProtectControlGroups=true"], ["ProtectProc=invisible"], ["RestrictNamespaces=true"], ["MountAPIVFS=true"],
            ["ProtectKernelTunables=true", "ReadOnlyPaths=/run /dev"], [KERNEL],
        ]]
        for label, props in [("no sandbox", []), ("strict, home and tmp", narrow)] + singles + [("the whole unit", whole)]:
            status, out = unit(base + props, probe)
            finding(f"fs-writes [{label}]", out.replace("\n", ", "))
            _, on_host = sh("for d in " + " ".join(places) + "; do test -e $d/sandbox-probe && echo $d; done")
            finding(f"fs-writes-that-reached-the-host [{label}]", on_host.replace("\n", ", ") or "(none)")
            sh("rm -f " + " ".join(p + "/sandbox-probe" for p in places))
    attempt("8. the file-system sandbox of the class that makes snapshots", file_system)

    snaps = sh("lvs --noheadings @sysdeck_backup")[1]
    assert not snaps, f"left: {snaps}"
    assert not failures, f"failed: {failures}"
  '';
}
